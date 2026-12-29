//! The Playback tab: how the server converts video and audio (hardware
//! acceleration, tone mapping, quality, server load, subtitles), when a
//! resume point is kept, and the streaming limit outside the home network.
//!
//! Two of Jellyfin's documents feed one form: `encoding` (transcoding) and
//! the main server configuration (resume rules and the limit). One save bar
//! saves whichever changed. The main configuration is saved over a fresh
//! copy with only this tab's fields changed, so the Libraries tab's settings
//! aren't overwritten with stale values.
//!
//! Hardware-specific rows follow the standard dashboard's rules
//! (`lumara_core::admin::config::hw_has`): a decoder or option only shows for
//! the kinds of hardware that have it. Lumara can't test the server's GPU, so
//! the help text says to check playback after changing the kind.

use dioxus::prelude::*;
use lumara_core::admin::config::{
    DEINTERLACE_METHODS, DOWNMIX_ALGORITHMS, ENCODER_PRESETS, EncodingConfig, HW_KINDS, HwFeature,
    ServerConfig, TONEMAP_ALGORITHMS, TONEMAP_MODES, TONEMAP_RANGES, hw_codecs, hw_has,
};

use super::folder_picker::FolderPicker;
use super::use_unsaved;
use crate::components::Button;
use crate::controls::{ChoiceField, ChoiceOption, NumberField, SaveBar, SwitchRow, draft_editor};
use crate::focus::TextField;
use crate::i18n::t;
use crate::session::use_connection;

/// Streaming limits offered outside the home network, in Mbit/s (0 = none).
const BITRATES: [i64; 15] = [0, 1, 2, 3, 4, 5, 8, 10, 15, 20, 30, 40, 60, 80, 120];

/// Which folder picker is open.
#[derive(Clone, Copy, PartialEq)]
enum Picker {
    Transcode,
    Fonts,
}

/// The two documents, as one draft.
#[derive(Clone, PartialEq)]
struct Draft {
    encoding: EncodingConfig,
    server: ServerConfig,
}

/// Choice options from `(value, label)` pairs where an empty label means
/// "use this key's text" (`admin.<prefix>.<value>`).
fn options(list: &[(&str, &str)], prefix: &str) -> Vec<ChoiceOption> {
    list.iter()
        .map(|(v, label)| {
            let text = if label.is_empty() {
                t(&format!("admin.{prefix}.{v}")).to_string()
            } else {
                (*label).to_string()
            };
            ChoiceOption::new(*v, text)
        })
        .collect()
}

/// Options whose labels all come from `admin.<prefix>.<value>`.
fn keyed(list: &[&str], prefix: &str) -> Vec<ChoiceOption> {
    list.iter()
        .map(|v| ChoiceOption::new(*v, t(&format!("admin.{prefix}.{v}"))))
        .collect()
}

/// The Playback tab.
#[component]
pub(super) fn Playback() -> Element {
    let conn = use_connection();
    let mut original = use_signal(|| None::<Draft>);
    let mut draft = use_signal(|| None::<Draft>);
    let mut failed = use_signal(|| false);
    let mut busy = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let mut save = use_signal(|| None::<Draft>);
    let mut picker = use_signal(|| None::<Picker>);
    use_hook(move || {
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                failed.set(true);
                return;
            };
            match (c.encoding_config().await, c.server_config().await) {
                (Ok(encoding), Ok(server)) => {
                    let d = Draft { encoding, server };
                    original.set(Some(d.clone()));
                    draft.set(Some(d));
                }
                _ => failed.set(true),
            }
        });
    });
    use_effect(move || {
        let Some(next) = save() else { return };
        save.set(None);
        busy.set(true);
        message.set(None);
        spawn(async move {
            let Some(server) = conn.server() else { return };
            let Some(c) = server.config_admin() else {
                return;
            };
            let before = original.peek().clone();
            let mut saved = next.clone();
            let mut ok = true;
            if before.as_ref().map(|b| &b.encoding) != Some(&next.encoding) {
                ok &= c.save_encoding_config(&next.encoding).await.is_ok();
            }
            if ok && before.as_ref().map(|b| &b.server) != Some(&next.server) {
                let n = &next.server;
                let merged = match c.server_config().await {
                    Ok(mut fresh) => {
                        fresh.min_resume_pct = n.min_resume_pct;
                        fresh.max_resume_pct = n.max_resume_pct;
                        fresh.min_resume_duration_seconds = n.min_resume_duration_seconds;
                        fresh.min_audiobook_resume = n.min_audiobook_resume;
                        fresh.max_audiobook_resume = n.max_audiobook_resume;
                        fresh.remote_client_bitrate_limit = n.remote_client_bitrate_limit;
                        fresh
                    }
                    Err(_) => n.clone(),
                };
                ok &= c.save_server_config(&merged).await.is_ok();
                saved.server = merged;
            }
            if ok {
                original.set(Some(saved.clone()));
                draft.set(Some(saved));
                message.set(Some(t("admin.user_saved").to_string()));
            } else {
                message.set(Some(t("admin.change_failed").to_string()));
            }
            busy.set(false);
        });
    });
    let dirty = draft() != original();
    use_unsaved(dirty);
    if failed() {
        return rsx! { p { class: "lm-form-error", role: "alert", "{t(\"admin.load_failed\")}" } };
    }
    let Some(d) = draft() else {
        return rsx! { crate::fault::screens::Loading { } };
    };
    let edit = draft_editor(draft);
    let e = d.encoding.clone();
    let s = d.server.clone();
    macro_rules! enc_switch {
        ($id:literal, $label:literal, $help:expr, $field:ident) => {
            rsx! {
                SwitchRow { id: $id, label: t($label).to_string(), on: e.$field, help: $help,
                    onchange: move |v: bool| edit.call(Box::new(move |d| d.encoding.$field = v)) }
            }
        };
    }
    macro_rules! number {
        ($id:literal, $label:literal, $value:expr, $min:expr, $max:expr, $unit:expr, $help:expr, |$d:ident, $v:ident| $set:expr) => {
            rsx! {
                NumberField { id: $id, label: t($label).to_string(), value: $value as f64, min: $min as f64, max: $max as f64,
                    unit: $unit, help: $help,
                    onchange: move |$v: f64| edit.call(Box::new(move |$d| $set)) }
            }
        };
    }
    let none: Option<String> = None;
    let kind = e.hardware_acceleration_type.clone();
    let has = |f: HwFeature| hw_has(&kind, f);
    let codecs = hw_codecs(&kind);
    let tonemap_shown = kind == "none" || has(HwFeature::Any);
    let threads: Vec<ChoiceOption> = std::iter::once(ChoiceOption::new("-1", t("admin.pb_auto")))
        .chain((1..=16).map(|n| ChoiceOption::new(n.to_string(), n.to_string())))
        .chain(std::iter::once(ChoiceOption::new(
            "0",
            t("admin.pb_threads_max"),
        )))
        .collect();
    let bitrates: Vec<ChoiceOption> = BITRATES
        .iter()
        .map(|m| {
            let label = if *m == 0 {
                t("admin.no_limit").to_string()
            } else {
                t("admin.mbps").replace("{n}", &m.to_string())
            };
            ChoiceOption::new((m * 1_000_000).to_string(), label)
        })
        .collect();
    let seconds = Some(t("admin.unit_seconds").to_string());
    let minutes = Some(t("admin.unit_minutes").to_string());
    let percent = Some("%".to_string());
    let temp_path = e.transcoding_temp_path.clone().filter(|p| !p.is_empty());
    let font_path = e.fallback_font_path.clone().filter(|p| !p.is_empty());

    rsx! {
        div { class: "lm-admin-form lm-admin-user-editor",
            if let Some(m) = message() { p { class: "lm-hint", role: "status", "{m}" } }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_hardware\")}" }
                ChoiceField { id: "pb-hw", label: t("admin.pb_hw_kind").to_string(), options: options(&HW_KINDS, "pb_hw"),
                    value: kind.clone(), fallback: kind.clone(), help: t("admin.pb_hw_kind_help").to_string(),
                    onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.hardware_acceleration_type = v)) }
                if has(HwFeature::VaapiDevice) {
                    div { class: "lm-setting lm-setting-static",
                        TextField { id: "pb-vaapi", label: t("admin.pb_vaapi_device").to_string(), value: e.vaapi_device.clone().unwrap_or_default(),
                            maxlength: Some(200), oninput: move |v: String| edit.call(Box::new(move |d| d.encoding.vaapi_device = Some(v))) }
                    }
                }
                if has(HwFeature::QsvDevice) {
                    div { class: "lm-setting lm-setting-static",
                        TextField { id: "pb-qsv", label: t("admin.pb_qsv_device").to_string(), value: e.qsv_device.clone().unwrap_or_default(),
                            maxlength: Some(200), oninput: move |v: String| edit.call(Box::new(move |d| d.encoding.qsv_device = Some(v))) }
                        div { class: "lm-setting-help", "{t(\"admin.pb_qsv_device_help\")}" }
                    }
                }
                if !codecs.is_empty() {
                    div { class: "lm-setting lm-setting-static",
                        div { class: "lm-setting-label", "{t(\"admin.pb_decoders\")}" }
                        div { class: "lm-setting-help", "{t(\"admin.pb_decoders_help\")}" }
                    }
                    for c in codecs.iter().copied() {
                        SwitchRow { key: "{c.id}", id: format!("pb-dec-{}", c.id), label: c.label.to_string(),
                            on: e.hardware_decoding_codecs.iter().any(|x| x == c.id),
                            onchange: move |v: bool| edit.call(Box::new(move |d| {
                                let list = &mut d.encoding.hardware_decoding_codecs;
                                list.retain(|x| x != c.id);
                                if v { list.push(c.id.to_string()); }
                            })) }
                    }
                }
                if has(HwFeature::TenBit) {
                    {enc_switch!("pb-10bit-hevc", "admin.pb_10bit_hevc", none.clone(), enable_decoding_color_depth10_hevc)}
                    {enc_switch!("pb-10bit-vp9", "admin.pb_10bit_vp9", none.clone(), enable_decoding_color_depth10_vp9)}
                }
                if has(HwFeature::HevcRext) {
                    {enc_switch!("pb-rext10", "admin.pb_rext10", none.clone(), enable_decoding_color_depth10_hevc_rext)}
                    {enc_switch!("pb-rext12", "admin.pb_rext12", none.clone(), enable_decoding_color_depth12_hevc_rext)}
                }
                if has(HwFeature::EnhancedNvdec) {
                    {enc_switch!("pb-nvdec", "admin.pb_nvdec", Some(t("admin.pb_nvdec_help").to_string()), enable_enhanced_nvdec_decoder)}
                }
                if has(HwFeature::NativeDecoder) {
                    {enc_switch!("pb-native", "admin.pb_native_decoder", Some(t("admin.pb_native_decoder_help").to_string()), prefer_system_native_hw_decoder)}
                }
                if kind != "none" {
                    {enc_switch!("pb-hw-encode", "admin.pb_hw_encode", Some(t("admin.pb_hw_encode_help").to_string()), enable_hardware_encoding)}
                    if has(HwFeature::LowPower) && e.enable_hardware_encoding {
                        {enc_switch!("pb-lp-h264", "admin.pb_lp_h264", none.clone(), enable_intel_low_power_h264_hw_encoder)}
                        {enc_switch!("pb-lp-hevc", "admin.pb_lp_hevc", none.clone(), enable_intel_low_power_hevc_hw_encoder)}
                    }
                }
                {enc_switch!("pb-allow-hevc", "admin.pb_allow_hevc", Some(t("admin.pb_allow_hevc_help").to_string()), allow_hevc_encoding)}
                {enc_switch!("pb-allow-av1", "admin.pb_allow_av1", none.clone(), allow_av1_encoding)}
            }
            if tonemap_shown {
                section { class: "lm-admin-user-section",
                    h2 { class: "lm-row-title", "{t(\"admin.pb_tonemap\")}" }
                    p { class: "lm-hint", "{t(\"admin.pb_tonemap_help\")}" }
                    if has(HwFeature::VppTonemap) {
                        {enc_switch!("pb-vpp", "admin.pb_vpp", Some(t("admin.pb_vpp_help").to_string()), enable_vpp_tonemapping)}
                    }
                    if has(HwFeature::VideoToolboxTonemap) {
                        {enc_switch!("pb-vt-tonemap", "admin.pb_vt_tonemap", none.clone(), enable_video_toolbox_tonemapping)}
                    }
                    if has(HwFeature::Any) {
                        {enc_switch!("pb-tonemap", "admin.pb_tonemap_on", none.clone(), enable_tonemapping)}
                    }
                    ChoiceField { id: "pb-tm-algo", label: t("admin.pb_tm_algorithm").to_string(), options: options(&TONEMAP_ALGORITHMS, "pb_tm"),
                        value: e.tonemapping_algorithm.clone(), fallback: e.tonemapping_algorithm.clone(),
                        help: t("admin.pb_tm_algorithm_help").to_string(),
                        onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.tonemapping_algorithm = v)) }
                    if has(HwFeature::Any) {
                        ChoiceField { id: "pb-tm-mode", label: t("admin.pb_tm_mode").to_string(), options: keyed(&TONEMAP_MODES, "pb_tm_mode"),
                            value: e.tonemapping_mode.clone(), fallback: e.tonemapping_mode.clone(),
                            onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.tonemapping_mode = v)) }
                    }
                    ChoiceField { id: "pb-tm-range", label: t("admin.pb_tm_range").to_string(), options: keyed(&TONEMAP_RANGES, "pb_tm_range"),
                        value: e.tonemapping_range.clone(), fallback: e.tonemapping_range.clone(),
                        onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.tonemapping_range = v)) }
                    {number!("pb-tm-peak", "admin.pb_tm_peak", e.tonemapping_peak, 0, 10000, Some("nits".to_string()),
                        Some(t("admin.pb_tm_peak_help").to_string()), |d, v| d.encoding.tonemapping_peak = v)}
                    NumberField { id: "pb-tm-desat", label: t("admin.pb_tm_desat").to_string(), value: e.tonemapping_desat, min: 0.0, max: 10.0,
                        decimals: true, help: t("admin.pb_tm_desat_help").to_string(),
                        onchange: move |v: f64| edit.call(Box::new(move |d| d.encoding.tonemapping_desat = v)) }
                }
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_quality\")}" }
                ChoiceField { id: "pb-preset", label: t("admin.pb_preset").to_string(), options: keyed(&ENCODER_PRESETS, "pb_preset"),
                    value: e.encoder_preset.clone(), fallback: e.encoder_preset.clone(), help: t("admin.pb_preset_help").to_string(),
                    onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.encoder_preset = v)) }
                {number!("pb-crf264", "admin.pb_crf_h264", e.h264_crf, 0, 51, none.clone(), Some(t("admin.pb_crf_help").to_string()),
                    |d, v| d.encoding.h264_crf = v as i32)}
                {number!("pb-crf265", "admin.pb_crf_h265", e.h265_crf, 0, 51, none.clone(), none.clone(), |d, v| d.encoding.h265_crf = v as i32)}
                ChoiceField { id: "pb-threads", label: t("admin.pb_threads").to_string(), options: threads,
                    value: e.encoding_thread_count.to_string(), fallback: e.encoding_thread_count.to_string(),
                    help: t("admin.pb_threads_help").to_string(),
                    onchange: move |v: String| if let Ok(n) = v.parse::<i32>() { edit.call(Box::new(move |d| d.encoding.encoding_thread_count = n)) } }
                ChoiceField { id: "pb-deint", label: t("admin.pb_deinterlace").to_string(), options: options(&DEINTERLACE_METHODS, "pb_deint"),
                    value: e.deinterlace_method.clone(), fallback: e.deinterlace_method.clone(),
                    onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.deinterlace_method = v)) }
                {enc_switch!("pb-deint-double", "admin.pb_deint_double", Some(t("admin.pb_deint_double_help").to_string()), deinterlace_double_rate)}
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_load\")}" }
                {enc_switch!("pb-throttle", "admin.pb_throttle", Some(t("admin.pb_throttle_help").to_string()), enable_throttling)}
                if e.enable_throttling {
                    {number!("pb-throttle-delay", "admin.pb_throttle_delay", e.throttle_delay_seconds, 10, 3600, seconds.clone(),
                        none.clone(), |d, v| d.encoding.throttle_delay_seconds = v as i32)}
                }
                {enc_switch!("pb-segdel", "admin.pb_segment_delete", Some(t("admin.pb_segment_delete_help").to_string()), enable_segment_deletion)}
                if e.enable_segment_deletion {
                    {number!("pb-segkeep", "admin.pb_segment_keep", e.segment_keep_seconds, 60, 7200, seconds.clone(),
                        none.clone(), |d, v| d.encoding.segment_keep_seconds = v as i32)}
                }
                div { class: "lm-setting lm-setting-static",
                    div { class: "lm-setting-line",
                        span { class: "lm-setting-label", "{t(\"admin.pb_temp_path\")}" }
                    }
                    div { class: "lm-setting-help lm-admin-path",
                        match &temp_path { Some(p) => p.clone(), None => t("admin.pb_temp_default").to_string() }
                    }
                    div { class: "lm-form-actions",
                        Button { id: "pb-temp-pick", label: t("admin.pb_change_folder").to_string(), onactivate: move |_| picker.set(Some(Picker::Transcode)) }
                        if temp_path.is_some() {
                            Button { id: "pb-temp-reset", label: t("admin.pb_use_default").to_string(),
                                onactivate: move |_| edit.call(Box::new(|d| d.encoding.transcoding_temp_path = None)) }
                        }
                    }
                }
                if let Some(ff) = e.encoder_app_path_display.clone() {
                    div { class: "lm-setting lm-setting-static",
                        div { class: "lm-setting-label", "{t(\"admin.pb_ffmpeg\")}" }
                        div { class: "lm-setting-help lm-admin-path", "{ff}" }
                        div { class: "lm-setting-help", "{t(\"admin.pb_ffmpeg_help\")}" }
                    }
                }
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_audio_subs\")}" }
                {enc_switch!("pb-vbr", "admin.pb_vbr", none.clone(), enable_audio_vbr)}
                NumberField { id: "pb-boost", label: t("admin.pb_downmix_boost").to_string(), value: e.down_mix_audio_boost, min: 0.5, max: 3.0,
                    decimals: true, help: t("admin.pb_downmix_boost_help").to_string(),
                    onchange: move |v: f64| edit.call(Box::new(move |d| d.encoding.down_mix_audio_boost = v)) }
                ChoiceField { id: "pb-downmix", label: t("admin.pb_downmix").to_string(), options: keyed(&DOWNMIX_ALGORITHMS, "pb_downmix"),
                    value: e.down_mix_stereo_algorithm.clone(), fallback: e.down_mix_stereo_algorithm.clone(),
                    onchange: move |v: String| edit.call(Box::new(move |d| d.encoding.down_mix_stereo_algorithm = v)) }
                {enc_switch!("pb-sub-extract", "admin.pb_sub_extract", Some(t("admin.pb_sub_extract_help").to_string()), enable_subtitle_extraction)}
                {enc_switch!("pb-font", "admin.pb_fallback_font", Some(t("admin.pb_fallback_font_help").to_string()), enable_fallback_font)}
                if e.enable_fallback_font {
                    div { class: "lm-setting lm-setting-static",
                        div { class: "lm-setting-help lm-admin-path",
                            match &font_path { Some(p) => p.clone(), None => t("admin.pb_font_none").to_string() }
                        }
                        div { class: "lm-form-actions",
                            Button { id: "pb-font-pick", label: t("admin.pb_change_folder").to_string(), onactivate: move |_| picker.set(Some(Picker::Fonts)) }
                        }
                    }
                }
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_resume\")}" }
                p { class: "lm-hint", "{t(\"admin.pb_resume_help\")}" }
                {number!("pb-min-pct", "admin.pb_min_pct", s.min_resume_pct, 0, 50, percent.clone(),
                    Some(t("admin.pb_min_pct_help").to_string()), |d, v| d.server.min_resume_pct = v as i32)}
                {number!("pb-max-pct", "admin.pb_max_pct", s.max_resume_pct, 50, 100, percent.clone(),
                    Some(t("admin.pb_max_pct_help").to_string()), |d, v| d.server.max_resume_pct = v as i32)}
                {number!("pb-min-dur", "admin.pb_min_duration", s.min_resume_duration_seconds, 0, 7200, seconds.clone(),
                    Some(t("admin.pb_min_duration_help").to_string()), |d, v| d.server.min_resume_duration_seconds = v as i32)}
                {number!("pb-ab-min", "admin.pb_audiobook_min", s.min_audiobook_resume, 0, 120, minutes.clone(),
                    none.clone(), |d, v| d.server.min_audiobook_resume = v as i32)}
                {number!("pb-ab-max", "admin.pb_audiobook_max", s.max_audiobook_resume, 0, 120, minutes.clone(),
                    Some(t("admin.pb_audiobook_max_help").to_string()), |d, v| d.server.max_audiobook_resume = v as i32)}
            }
            section { class: "lm-admin-user-section",
                h2 { class: "lm-row-title", "{t(\"admin.pb_streaming\")}" }
                ChoiceField { id: "pb-remote-limit", label: t("admin.pb_remote_limit").to_string(), options: bitrates,
                    value: s.remote_client_bitrate_limit.to_string(), fallback: t("admin.custom").to_string(),
                    help: t("admin.pb_remote_limit_help").to_string(),
                    onchange: move |v: String| if let Ok(n) = v.parse::<i64>() { edit.call(Box::new(move |d| d.server.remote_client_bitrate_limit = n)) } }
            }
            if dirty {
                SaveBar { id: "pb", busy: busy(),
                    onsave: move |_| if let Some(d) = draft.peek().clone() { save.set(Some(d)) },
                    ondiscard: move |_| draft.set(original.peek().clone()) }
            }
            if let Some(which) = picker() {
                FolderPicker { scope: "pb-picker".to_string(),
                    title: t(if which == Picker::Transcode { "admin.pb_temp_path" } else { "admin.pb_font_folder" }).to_string(),
                    help: t(if which == Picker::Transcode { "admin.pb_temp_pick_help" } else { "admin.pb_font_pick_help" }).to_string(),
                    writable: which == Picker::Transcode,
                    start: if which == Picker::Transcode { temp_path.clone() } else { font_path.clone() },
                    onpick: move |p: String| {
                        picker.set(None);
                        edit.call(Box::new(move |d| if which == Picker::Transcode {
                            d.encoding.transcoding_temp_path = Some(p);
                        } else {
                            d.encoding.fallback_font_path = Some(p);
                        }));
                    },
                    onclose: move |_| picker.set(None) }
            }
        }
    }
}
