//! # Server configuration: playback, networking and backups (admins)
//!
//! The types and rules behind the Server screen's Playback, Networking and
//! Backups tabs, and the [`ConfigAdmin`] trait a server adapter implements to
//! provide them (reached through
//! [`MediaServer::config_admin`](crate::server::MediaServer::config_admin)).
//!
//! Jellyfin keeps these in three documents: the main server configuration
//! (`/System/Configuration`: resume rules, the remote streaming limit,
//! metadata language and how libraries are shown), `encoding` (transcoding)
//! and `network`. Each is saved whole, so [`ServerConfig`],
//! [`EncodingConfig`] and [`NetworkConfig`] carry the fields Lumara doesn't
//! edit in `extra`, like `AccountPolicy`. That's also how the standard
//! dashboard saves them (it posts back the object it read).
//!
//! **Hardware rules come from the standard dashboard.** Which decoders and
//! options each kind of hardware acceleration has follows jellyfin-web's
//! table (`src/apps/dashboard/features/playback/constants/codecs.ts` and
//! `routes/playback/transcoding.tsx`,
//! <https://github.com/jellyfin/jellyfin-web>), so Lumara never offers a
//! setting that server ignores for that hardware.
//!
//! **Networking can lock people out.** [`check_network`] refuses settings the
//! server can't run with (bad ports, HTTPS without a certificate, a malformed
//! address) and lists the changes that may cut this browser or others off,
//! so the UI can say so before saving. Network changes take effect after a
//! restart.
//!
//! **The certificate password stays hidden.** [`NetworkConfig`] keeps it in a
//! private field: screens can only ask whether one is set and replace it, and
//! `Debug` masks it.

use std::fmt;
use std::net::IpAddr;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::CoreResult;
use crate::http::BoxFuture;

/// The parts of Jellyfin's main `ServerConfiguration` the Server screen edits.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct ServerConfig {
    /// Default metadata language ("en").
    #[serde(default)]
    pub preferred_metadata_language: String,
    /// Default metadata country ("US").
    #[serde(default)]
    pub metadata_country_code: String,
    /// Stopping before this percentage doesn't save a resume point.
    #[serde(default)]
    pub min_resume_pct: i32,
    /// Stopping after this percentage marks it watched.
    #[serde(default)]
    pub max_resume_pct: i32,
    /// Titles shorter than this (seconds) never get a resume point.
    #[serde(default)]
    pub min_resume_duration_seconds: i32,
    /// Audiobooks: minutes in before a resume point is saved.
    #[serde(default)]
    pub min_audiobook_resume: i32,
    /// Audiobooks: minutes left at which it counts as finished.
    #[serde(default)]
    pub max_audiobook_resume: i32,
    /// Bit rate limit for streams outside the home network, bits per second
    /// (0 = none). Each user's own limit can be lower.
    #[serde(default)]
    pub remote_client_bitrate_limit: i64,
    /// Show specials inside the seasons they aired in.
    #[serde(default)]
    pub display_specials_within_seasons: bool,
    /// Group films that belong to a collection into it in library views.
    #[serde(default)]
    pub enable_grouping_movies_into_collections: bool,
    /// Same for shows.
    #[serde(default)]
    pub enable_grouping_shows_into_collections: bool,
    /// Everything else, sent back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

/// Hardware acceleration kinds, with the names the standard dashboard uses
/// (brand names, so they aren't translated).
pub const HW_KINDS: [(&str, &str); 8] = [
    ("none", ""),
    ("amf", "AMD AMF"),
    ("nvenc", "Nvidia NVENC"),
    ("qsv", "Intel Quick Sync (QSV)"),
    ("vaapi", "Video Acceleration API (VAAPI)"),
    ("rkmpp", "Rockchip MPP (RKMPP)"),
    ("videotoolbox", "Apple VideoToolbox"),
    ("v4l2m2m", "Video4Linux2 (V4L2)"),
];

/// One codec the server can decode in hardware, and which acceleration kinds
/// can decode it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HwCodec {
    /// FFmpeg's codec name, as stored in `HardwareDecodingCodecs`.
    pub id: &'static str,
    /// What the UI shows.
    pub label: &'static str,
    /// Acceleration kinds that decode it.
    pub kinds: &'static [&'static str],
}

const MOST: &[&str] = &["amf", "nvenc", "qsv", "vaapi", "rkmpp", "videotoolbox"];

/// Hardware decoders by codec (jellyfin-web `codecs.ts`).
pub const HW_CODECS: [HwCodec; 9] = [
    HwCodec {
        id: "h264",
        label: "H.264",
        kinds: &[
            "amf",
            "nvenc",
            "qsv",
            "vaapi",
            "rkmpp",
            "videotoolbox",
            "v4l2m2m",
        ],
    },
    HwCodec {
        id: "hevc",
        label: "HEVC",
        kinds: MOST,
    },
    HwCodec {
        id: "mpeg1video",
        label: "MPEG-1",
        kinds: &["rkmpp"],
    },
    HwCodec {
        id: "mpeg2video",
        label: "MPEG-2",
        kinds: &["amf", "nvenc", "qsv", "vaapi", "rkmpp"],
    },
    HwCodec {
        id: "mpeg4",
        label: "MPEG-4",
        kinds: &["nvenc", "rkmpp"],
    },
    HwCodec {
        id: "vc1",
        label: "VC-1",
        kinds: &["amf", "nvenc", "qsv", "vaapi"],
    },
    HwCodec {
        id: "vp8",
        label: "VP8",
        kinds: &["nvenc", "qsv", "vaapi", "rkmpp", "videotoolbox"],
    },
    HwCodec {
        id: "vp9",
        label: "VP9",
        kinds: MOST,
    },
    HwCodec {
        id: "av1",
        label: "AV1",
        kinds: MOST,
    },
];

/// Settings that only some acceleration kinds have.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HwFeature {
    /// Any real hardware acceleration (tone mapping on the GPU, hardware
    /// encoding, HEVC/AV1 encoding).
    Any,
    /// 10-bit HEVC and VP9 decoding.
    TenBit,
    /// HEVC RExt (4:2:2 / 4:4:4, 10 and 12 bit) decoding.
    HevcRext,
    /// The VAAPI device path.
    VaapiDevice,
    /// The QSV device.
    QsvDevice,
    /// Nvidia's enhanced NVDEC decoder.
    EnhancedNvdec,
    /// Prefer the system's own decoder (QSV).
    NativeDecoder,
    /// Intel low-power encoders (QSV, VAAPI).
    LowPower,
    /// Intel VPP tone mapping (QSV, VAAPI).
    VppTonemap,
    /// VideoToolbox tone mapping.
    VideoToolboxTonemap,
}

/// Whether acceleration kind `kind` has `feature` (jellyfin-web
/// `transcoding.tsx` and `codecs.ts`).
pub fn hw_has(kind: &str, feature: HwFeature) -> bool {
    let any = MOST.contains(&kind);
    match feature {
        HwFeature::Any => any,
        HwFeature::TenBit => ["amf", "nvenc", "qsv", "vaapi", "rkmpp"].contains(&kind),
        HwFeature::HevcRext => ["nvenc", "qsv", "vaapi"].contains(&kind),
        HwFeature::VaapiDevice => kind == "vaapi",
        HwFeature::QsvDevice | HwFeature::NativeDecoder => kind == "qsv",
        HwFeature::EnhancedNvdec => kind == "nvenc",
        HwFeature::LowPower | HwFeature::VppTonemap => kind == "qsv" || kind == "vaapi",
        HwFeature::VideoToolboxTonemap => kind == "videotoolbox",
    }
}

/// The hardware decoders acceleration kind `kind` offers.
pub fn hw_codecs(kind: &str) -> Vec<HwCodec> {
    HW_CODECS
        .into_iter()
        .filter(|c| c.kinds.contains(&kind))
        .collect()
}

/// Tone mapping algorithms (Jellyfin's `TonemappingAlgorithm`; ffmpeg names).
pub const TONEMAP_ALGORITHMS: [(&str, &str); 8] = [
    ("none", ""),
    ("clip", "Clip"),
    ("linear", "Linear"),
    ("gamma", "Gamma"),
    ("reinhard", "Reinhard"),
    ("hable", "Hable"),
    ("mobius", "Möbius"),
    ("bt2390", "BT.2390"),
];

/// Tone mapping modes (GPU tone mapping only).
pub const TONEMAP_MODES: [&str; 5] = ["auto", "max", "rgb", "lum", "itp"];

/// Tone mapping output ranges.
pub const TONEMAP_RANGES: [&str; 3] = ["auto", "tv", "pc"];

/// x264/x265 presets, fastest last (Jellyfin's `EncoderPreset`).
pub const ENCODER_PRESETS: [&str; 11] = [
    "auto",
    "placebo",
    "veryslow",
    "slower",
    "slow",
    "medium",
    "fast",
    "faster",
    "veryfast",
    "superfast",
    "ultrafast",
];

/// Deinterlacing filters.
pub const DEINTERLACE_METHODS: [(&str, &str); 2] = [("yadif", "YADIF"), ("bwdif", "BWDIF")];

/// Stereo downmix algorithms (Jellyfin's `DownMixStereoAlgorithms`).
pub const DOWNMIX_ALGORITHMS: [&str; 5] =
    ["None", "Dave750", "NightmodeDialogue", "Rfc7845", "Ac4"];

/// Jellyfin's transcoding settings (the `encoding` document).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct EncodingConfig {
    /// One of [`HW_KINDS`].
    #[serde(default = "none_word")]
    pub hardware_acceleration_type: String,
    /// VAAPI render device ("/dev/dri/renderD128").
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vaapi_device: Option<String>,
    /// QSV device (Linux only; empty = automatic).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub qsv_device: Option<String>,
    /// Codecs decoded in hardware (ids from [`HW_CODECS`]).
    #[serde(default)]
    pub hardware_decoding_codecs: Vec<String>,
    /// Decode 10-bit HEVC in hardware.
    #[serde(default)]
    pub enable_decoding_color_depth10_hevc: bool,
    /// Decode 10-bit VP9 in hardware.
    #[serde(default)]
    pub enable_decoding_color_depth10_vp9: bool,
    /// Decode 10-bit HEVC RExt in hardware.
    #[serde(default)]
    pub enable_decoding_color_depth10_hevc_rext: bool,
    /// Decode 12-bit HEVC RExt in hardware.
    #[serde(default)]
    pub enable_decoding_color_depth12_hevc_rext: bool,
    /// Nvidia's enhanced decoder.
    #[serde(default)]
    pub enable_enhanced_nvdec_decoder: bool,
    /// Prefer the operating system's own decoder (QSV: D3D11VA / VAAPI).
    #[serde(default)]
    pub prefer_system_native_hw_decoder: bool,
    /// Encode in hardware too, not just decode.
    #[serde(default)]
    pub enable_hardware_encoding: bool,
    /// Intel low-power H.264 encoder.
    #[serde(default)]
    pub enable_intel_low_power_h264_hw_encoder: bool,
    /// Intel low-power HEVC encoder.
    #[serde(default)]
    pub enable_intel_low_power_hevc_hw_encoder: bool,
    /// Allow converting to HEVC (for devices that ask for it).
    #[serde(default)]
    pub allow_hevc_encoding: bool,
    /// Allow converting to AV1.
    #[serde(default)]
    pub allow_av1_encoding: bool,
    /// Tone map HDR to SDR on the GPU (or on the CPU without acceleration,
    /// where this switch isn't shown and the algorithm decides).
    #[serde(default)]
    pub enable_tonemapping: bool,
    /// Intel VPP tone mapping.
    #[serde(default)]
    pub enable_vpp_tonemapping: bool,
    /// VideoToolbox tone mapping.
    #[serde(default)]
    pub enable_video_toolbox_tonemapping: bool,
    /// One of [`TONEMAP_ALGORITHMS`].
    #[serde(default)]
    pub tonemapping_algorithm: String,
    /// One of [`TONEMAP_MODES`].
    #[serde(default)]
    pub tonemapping_mode: String,
    /// One of [`TONEMAP_RANGES`].
    #[serde(default)]
    pub tonemapping_range: String,
    /// Desaturation strength (0 = off).
    #[serde(default)]
    pub tonemapping_desat: f64,
    /// Peak brightness of the source, in nits (100 = the usual).
    #[serde(default)]
    pub tonemapping_peak: f64,
    /// One of [`ENCODER_PRESETS`].
    #[serde(default)]
    pub encoder_preset: String,
    /// H.264 quality (CRF, lower = better and bigger; 0 to 51).
    #[serde(default)]
    pub h264_crf: i32,
    /// HEVC quality (CRF, 0 to 51).
    #[serde(default)]
    pub h265_crf: i32,
    /// Encoder threads (-1 = automatic, 0 = as many as possible).
    #[serde(default)]
    pub encoding_thread_count: i32,
    /// One of [`DEINTERLACE_METHODS`].
    #[serde(default)]
    pub deinterlace_method: String,
    /// Deinterlace to double the frame rate (smoother, more work).
    #[serde(default)]
    pub deinterlace_double_rate: bool,
    /// Pause converting when it's well ahead of playback.
    #[serde(default)]
    pub enable_throttling: bool,
    /// How far ahead (seconds) before throttling starts.
    #[serde(default)]
    pub throttle_delay_seconds: i32,
    /// Delete converted pieces once they've been played.
    #[serde(default)]
    pub enable_segment_deletion: bool,
    /// How long (seconds) played pieces are kept before deletion.
    #[serde(default)]
    pub segment_keep_seconds: i32,
    /// Where converted files are written, `None` = the server's cache folder.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub transcoding_temp_path: Option<String>,
    /// Extract subtitles from files while they play.
    #[serde(default)]
    pub enable_subtitle_extraction: bool,
    /// Use a fallback font for subtitles drawn by the server.
    #[serde(default)]
    pub enable_fallback_font: bool,
    /// Folder holding the fallback fonts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fallback_font_path: Option<String>,
    /// Variable bit rate for converted audio.
    #[serde(default)]
    pub enable_audio_vbr: bool,
    /// Volume boost when downmixing to stereo (1 to 3).
    #[serde(default)]
    pub down_mix_audio_boost: f64,
    /// One of [`DOWNMIX_ALGORITHMS`].
    #[serde(default)]
    pub down_mix_stereo_algorithm: String,
    /// The FFmpeg the server uses, for display only (it can't be changed
    /// from a client since Jellyfin 10.8.10).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub encoder_app_path_display: Option<String>,
    /// Everything else, sent back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

fn none_word() -> String {
    "none".into()
}

/// Jellyfin's network settings (the `network` document).
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct NetworkConfig {
    /// Path prefix the server answers under ("/jellyfin"), empty for none.
    #[serde(default)]
    pub base_url: String,
    /// Listen for HTTPS.
    #[serde(default)]
    pub enable_https: bool,
    /// Send people outside the home network to HTTPS.
    #[serde(default)]
    pub require_https: bool,
    /// PKCS #12 certificate file on the server.
    #[serde(default)]
    pub certificate_path: String,
    /// The certificate's password. Private: see the module notes.
    #[serde(default)]
    certificate_password: String,
    /// HTTP port on the server.
    #[serde(default)]
    pub internal_http_port: u32,
    /// HTTPS port on the server.
    #[serde(default)]
    pub internal_https_port: u32,
    /// HTTP port people outside reach (router forwarding).
    #[serde(default)]
    pub public_http_port: u32,
    /// HTTPS port people outside reach.
    #[serde(default)]
    pub public_https_port: u32,
    /// Allow connections from outside the home network.
    #[serde(default)]
    pub enable_remote_access: bool,
    /// Ask the router to forward ports (UPnP).
    #[serde(rename = "EnableUPnP", default)]
    pub enable_upnp: bool,
    /// Answer apps looking for servers on the network.
    #[serde(default)]
    pub auto_discovery: bool,
    /// Use IPv4.
    #[serde(rename = "EnableIPv4", default)]
    pub enable_ipv4: bool,
    /// Use IPv6.
    #[serde(rename = "EnableIPv6", default)]
    pub enable_ipv6: bool,
    /// Networks that count as home ("192.168.1.0/24"); empty = the server's
    /// own private networks.
    #[serde(default)]
    pub local_network_subnets: Vec<String>,
    /// Addresses the server listens on; empty = all.
    #[serde(default)]
    pub local_network_addresses: Vec<String>,
    /// Reverse proxies whose forwarded-for headers the server trusts.
    #[serde(default)]
    pub known_proxies: Vec<String>,
    /// Addresses allowed (or, with `is_remote_ip_filter_blacklist`, blocked)
    /// from outside the home network; empty = no filter.
    #[serde(rename = "RemoteIPFilter", default)]
    pub remote_ip_filter: Vec<String>,
    /// `remote_ip_filter` blocks instead of allows.
    #[serde(rename = "IsRemoteIPFilterBlacklist", default)]
    pub is_remote_ip_filter_blacklist: bool,
    /// Everything else, sent back unchanged.
    #[serde(flatten)]
    pub extra: Map<String, Value>,
}

impl fmt::Debug for NetworkConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Never print the certificate password (CLAUDE.md §9).
        f.debug_struct("NetworkConfig")
            .field("base_url", &self.base_url)
            .field("enable_https", &self.enable_https)
            .field("certificate_path", &self.certificate_path)
            .field(
                "certificate_password",
                &if self.certificate_password.is_empty() {
                    ""
                } else {
                    "***"
                },
            )
            .field("internal_http_port", &self.internal_http_port)
            .field("internal_https_port", &self.internal_https_port)
            .field("enable_remote_access", &self.enable_remote_access)
            .finish_non_exhaustive()
    }
}

impl NetworkConfig {
    /// A certificate password is saved.
    pub fn has_certificate_password(&self) -> bool {
        !self.certificate_password.is_empty()
    }

    /// Replaces the certificate password ("" removes it).
    pub fn set_certificate_password(&mut self, password: &str) {
        self.certificate_password = password.to_string();
    }
}

/// `"jellyfin/"` -> `"/jellyfin"`, `"/"` -> `""`: the form Jellyfin stores.
pub fn normalize_base_url(text: &str) -> String {
    let t = text.trim().trim_matches('/');
    if t.is_empty() {
        String::new()
    } else {
        format!("/{t}")
    }
}

/// An IP address or a network in CIDR form ("192.168.1.0/24", "fd00::/8").
pub fn valid_network(text: &str) -> bool {
    let (ip, prefix) = match text.split_once('/') {
        Some((a, p)) => (a, Some(p)),
        None => (text, None),
    };
    let Ok(addr) = ip.parse::<IpAddr>() else {
        return false;
    };
    match prefix {
        None => true,
        Some(p) => {
            let max = if addr.is_ipv4() { 32 } else { 128 };
            p.parse::<u8>().is_ok_and(|n| n <= max)
        }
    }
}

/// A proxy entry: an address, a network or a host name.
pub fn valid_proxy(text: &str) -> bool {
    valid_network(text)
        || (!text.is_empty()
            && text.len() <= 253
            && text
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.'))
}

/// Something the server can't run with; the UI refuses to save.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NetworkProblem {
    /// A port outside 1 to 65535 (which one: "http", "https", "public_http",
    /// "public_https").
    BadPort(&'static str),
    /// HTTP and HTTPS on the same port.
    SamePorts,
    /// HTTPS on without a certificate file.
    NoCertificate,
    /// The base URL has characters a path can't have.
    BadBaseUrl,
    /// A list entry that isn't an address or network.
    BadEntry(String),
}

/// A change that may cut this browser or other people off after the restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkRisk {
    /// The base URL changed: every app's saved address changes.
    BaseUrl,
    /// The HTTP port changed.
    HttpPort,
    /// The HTTPS port changed while this browser uses HTTPS.
    HttpsPort,
    /// HTTPS turned off while this browser uses it.
    HttpsOff,
    /// Remote access turned off.
    RemoteOff,
    /// The remote address filter changed.
    IpFilter,
    /// Which networks count as home changed.
    HomeNetworks,
    /// Which addresses the server listens on changed.
    ListenAddresses,
    /// IPv4 or IPv6 turned off.
    IpVersion,
}

/// Checks `new` against the saved `old`. `via_https` says whether this
/// browser reaches the server over HTTPS. Returns what must be fixed first
/// and what deserves a warning.
pub fn check_network(
    old: &NetworkConfig,
    new: &NetworkConfig,
    via_https: bool,
) -> (Vec<NetworkProblem>, Vec<NetworkRisk>) {
    let mut problems = Vec::new();
    let ports = [
        ("http", new.internal_http_port),
        ("https", new.internal_https_port),
        ("public_http", new.public_http_port),
        ("public_https", new.public_https_port),
    ];
    for (which, port) in ports {
        if !(1..=65535).contains(&port) {
            problems.push(NetworkProblem::BadPort(which));
        }
    }
    if new.internal_http_port == new.internal_https_port {
        problems.push(NetworkProblem::SamePorts);
    }
    if new.enable_https && new.certificate_path.trim().is_empty() {
        problems.push(NetworkProblem::NoCertificate);
    }
    if new
        .base_url
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '?' | '#' | '\\' | '%' | '"'))
    {
        problems.push(NetworkProblem::BadBaseUrl);
    }
    let lists = [
        &new.local_network_subnets,
        &new.local_network_addresses,
        &new.remote_ip_filter,
    ];
    for entry in lists.into_iter().flatten() {
        if !valid_network(entry) {
            problems.push(NetworkProblem::BadEntry(entry.clone()));
        }
    }
    for entry in &new.known_proxies {
        if !valid_proxy(entry) {
            problems.push(NetworkProblem::BadEntry(entry.clone()));
        }
    }

    let mut risks = Vec::new();
    let mut flag = |cond: bool, r: NetworkRisk| {
        if cond {
            risks.push(r);
        }
    };
    flag(
        normalize_base_url(&old.base_url) != normalize_base_url(&new.base_url),
        NetworkRisk::BaseUrl,
    );
    flag(
        old.internal_http_port != new.internal_http_port,
        NetworkRisk::HttpPort,
    );
    flag(
        via_https && old.internal_https_port != new.internal_https_port,
        NetworkRisk::HttpsPort,
    );
    flag(
        via_https && old.enable_https && !new.enable_https,
        NetworkRisk::HttpsOff,
    );
    flag(
        old.enable_remote_access && !new.enable_remote_access,
        NetworkRisk::RemoteOff,
    );
    flag(
        old.remote_ip_filter != new.remote_ip_filter
            || old.is_remote_ip_filter_blacklist != new.is_remote_ip_filter_blacklist,
        NetworkRisk::IpFilter,
    );
    flag(
        old.local_network_subnets != new.local_network_subnets,
        NetworkRisk::HomeNetworks,
    );
    flag(
        old.local_network_addresses != new.local_network_addresses,
        NetworkRisk::ListenAddresses,
    );
    flag(
        (old.enable_ipv4 && !new.enable_ipv4) || (old.enable_ipv6 && !new.enable_ipv6),
        NetworkRisk::IpVersion,
    );
    (problems, risks)
}

/// What a backup holds besides the database (which is always in it).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct BackupContents {
    /// Downloaded metadata and artwork.
    #[serde(default)]
    pub metadata: bool,
    /// Trickplay images.
    #[serde(default)]
    pub trickplay: bool,
    /// Extracted subtitles.
    #[serde(default)]
    pub subtitles: bool,
}

/// One backup archive on the server (Jellyfin 10.11+).
#[derive(Debug, Clone, PartialEq)]
pub struct Backup {
    /// The archive's full path on the server (what restoring names).
    pub path: String,
    /// When it was made, ISO 8601 UTC.
    pub created: String,
    /// The server version that made it.
    pub server_version: String,
    /// What it holds.
    pub contents: BackupContents,
}

impl Backup {
    /// The archive's file name, for display.
    pub fn file_name(&self) -> &str {
        self.path.rsplit(['/', '\\']).next().unwrap_or(&self.path)
    }
}

/// What an adapter provides for the Playback, Networking and Backups tabs.
/// Reached through `MediaServer::config_admin`; every call needs an admin
/// session.
pub trait ConfigAdmin {
    /// The main server configuration.
    fn server_config(&self) -> BoxFuture<'_, CoreResult<ServerConfig>>;
    /// Saves it whole.
    fn save_server_config<'a>(&'a self, c: &'a ServerConfig) -> BoxFuture<'a, CoreResult<()>>;
    /// Transcoding settings.
    fn encoding_config(&self) -> BoxFuture<'_, CoreResult<EncodingConfig>>;
    /// Saves them whole.
    fn save_encoding_config<'a>(&'a self, c: &'a EncodingConfig) -> BoxFuture<'a, CoreResult<()>>;
    /// Network settings.
    fn network_config(&self) -> BoxFuture<'_, CoreResult<NetworkConfig>>;
    /// Saves them whole (they apply after a restart).
    fn save_network_config<'a>(&'a self, c: &'a NetworkConfig) -> BoxFuture<'a, CoreResult<()>>;
    /// Backups on the server, newest first. `Unsupported` before 10.11.
    fn backups(&self) -> BoxFuture<'_, CoreResult<Vec<Backup>>>;
    /// Makes a backup now and returns it (can take a while).
    fn create_backup(&self, contents: BackupContents) -> BoxFuture<'_, CoreResult<Backup>>;
    /// Restores a backup. The server restarts to do it.
    fn restore_backup<'a>(&'a self, backup: &'a Backup) -> BoxFuture<'a, CoreResult<()>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn net() -> NetworkConfig {
        serde_json::from_value(serde_json::json!({
            "BaseUrl": "", "EnableHttps": false, "CertificatePath": "", "CertificatePassword": "hunter2",
            "InternalHttpPort": 8096, "InternalHttpsPort": 8920, "PublicHttpPort": 8096,
            "PublicHttpsPort": 8920, "EnableRemoteAccess": true, "EnableIPv4": true,
            "EnableUPnP": false, "RemoteIPFilter": [], "IsRemoteIPFilterBlacklist": false,
            "VirtualInterfaceNames": ["veth"]
        }))
        .unwrap_or_else(|e| panic!("{e}"))
    }

    #[test]
    fn hardware_table_matches_the_dashboard() {
        let ids = |k| hw_codecs(k).iter().map(|c| c.id).collect::<Vec<_>>();
        assert!(ids("none").is_empty());
        assert_eq!(ids("v4l2m2m"), vec!["h264"]);
        assert_eq!(
            ids("rkmpp"),
            vec![
                "h264",
                "hevc",
                "mpeg1video",
                "mpeg2video",
                "mpeg4",
                "vp8",
                "vp9",
                "av1"
            ]
        );
        assert!(!ids("videotoolbox").contains(&"vc1"));
        assert!(hw_has("vaapi", HwFeature::LowPower) && !hw_has("nvenc", HwFeature::LowPower));
        assert!(hw_has("rkmpp", HwFeature::TenBit) && !hw_has("rkmpp", HwFeature::HevcRext));
        assert!(!hw_has("v4l2m2m", HwFeature::Any) && !hw_has("none", HwFeature::Any));
    }

    #[test]
    fn encoding_keeps_unknown_fields_and_absent_paths() {
        let j = serde_json::json!({"HardwareAccelerationType": "qsv", "HlsAudioSeekStrategy": "TrimCopiedAudio",
            "EnableDecodingColorDepth10Hevc": true, "EncoderAppPathDisplay": "/usr/lib/jellyfin-ffmpeg/ffmpeg"});
        let e: EncodingConfig = serde_json::from_value(j).unwrap_or_else(|e| panic!("{e}"));
        assert!(e.enable_decoding_color_depth10_hevc);
        let back = serde_json::to_value(&e).unwrap_or_default();
        assert_eq!(back["HlsAudioSeekStrategy"], "TrimCopiedAudio");
        assert_eq!(back["EnableDecodingColorDepth10Hevc"], true);
        // Unset paths stay out rather than being sent as null or "".
        assert!(back.get("TranscodingTempPath").is_none());
    }

    #[test]
    fn certificate_password_is_hidden_but_round_trips() {
        let mut n = net();
        assert!(n.has_certificate_password());
        let shown = format!("{n:?}");
        assert!(!shown.contains("hunter2"), "{shown}");
        let back = serde_json::to_value(&n).unwrap_or_default();
        assert_eq!(back["CertificatePassword"], "hunter2");
        assert_eq!(back["VirtualInterfaceNames"][0], "veth");
        assert_eq!(back["EnableUPnP"], false);
        n.set_certificate_password("");
        assert!(!n.has_certificate_password());
    }

    #[test]
    fn base_url_and_addresses() {
        assert_eq!(normalize_base_url(" jellyfin/ "), "/jellyfin");
        assert_eq!(normalize_base_url("/"), "");
        assert!(valid_network("192.168.1.0/24"));
        assert!(valid_network("10.0.0.5"));
        assert!(valid_network("fd00::/8"));
        assert!(!valid_network("192.168.1.0/33"));
        assert!(!valid_network("home"));
        assert!(valid_proxy("proxy.lan"));
        assert!(!valid_proxy("a b"));
    }

    #[test]
    fn problems_block_and_risks_warn() {
        let old = net();
        let mut new = old.clone();
        assert_eq!(check_network(&old, &new, false), (vec![], vec![]));
        new.enable_https = true;
        new.internal_https_port = 8096;
        new.local_network_subnets = vec!["192.168.1.0/24".into(), "nope".into()];
        new.public_http_port = 0;
        let (p, r) = check_network(&old, &new, false);
        assert!(p.contains(&NetworkProblem::NoCertificate));
        assert!(p.contains(&NetworkProblem::SamePorts));
        assert!(p.contains(&NetworkProblem::BadPort("public_http")));
        assert!(p.contains(&NetworkProblem::BadEntry("nope".into())));
        assert!(r.contains(&NetworkRisk::HomeNetworks));
        // The HTTPS port only matters to a browser using HTTPS.
        assert!(!r.contains(&NetworkRisk::HttpsPort));
        let mut b = old.clone();
        b.base_url = "/jf".into();
        b.enable_remote_access = false;
        b.internal_https_port = 9443;
        let (p, r) = check_network(&old, &b, true);
        assert!(p.is_empty());
        assert_eq!(
            r,
            vec![
                NetworkRisk::BaseUrl,
                NetworkRisk::HttpsPort,
                NetworkRisk::RemoteOff
            ]
        );
    }

    #[test]
    fn backup_file_name() {
        let b = Backup {
            path: "C:\\jf\\data\\backups\\jellyfin-backup-20261118.zip".into(),
            created: String::new(),
            server_version: "12.2.0".into(),
            contents: BackupContents {
                metadata: false,
                trickplay: false,
                subtitles: false,
            },
        };
        assert_eq!(b.file_name(), "jellyfin-backup-20261118.zip");
    }
}
