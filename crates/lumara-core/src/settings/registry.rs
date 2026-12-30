//! The registry: every setting Lumara offers, defined once.
//!
//! Rules for adding a setting (CLAUDE.md §13):
//! - Only add settings whose behaviour is actually implemented. A toggle that
//!   does nothing is worse than no toggle. Later phases add their own settings
//!   (playback, subtitles, per-OS sections) when they build the feature.
//! - Give every setting a label *and* one-sentence help text in the i18n
//!   catalog. The help says what happens, not what the setting "is".
//! - Pick defaults per platform deliberately (e.g. the clock overlay is on by
//!   default on TVs, where there is no system clock in view, and off on phones).
//! - Ids are permanent once released.

use super::schema::{
    Capability, ChoiceOption, DefaultValue, PlatformFilter, ScopeMask, Section, SettingDef,
    SettingKind,
};
use crate::Platform;

/// Remote-driven platforms, for per-OS default overrides that apply to every TV.
const TV_PLATFORMS: [Platform; 5] = [
    Platform::WebOs,
    Platform::Tizen,
    Platform::AndroidTv,
    Platform::FireTvAndroid,
    Platform::FireTvVega,
];

/// Builds `[(platform, value); 5]` for every TV platform at compile time.
const fn on_all_tvs(value: DefaultValue) -> [(Platform, DefaultValue); 5] {
    [
        (TV_PLATFORMS[0], value),
        (TV_PLATFORMS[1], value),
        (TV_PLATFORMS[2], value),
        (TV_PLATFORMS[3], value),
        (TV_PLATFORMS[4], value),
    ]
}

const CLOCK_TV_DEFAULTS: [(Platform, DefaultValue); 5] = on_all_tvs(DefaultValue::Bool(true));
const ASK_PROFILE_TV_DEFAULTS: [(Platform, DefaultValue); 5] = on_all_tvs(DefaultValue::Bool(true));

/// Accent colors, in the order the menu shows them: from the brand's amber
/// around the color wheel, then a neutral one. All are light enough for the
/// dark text on filled buttons and to stand out on dark glass and OLED black
/// (tested below). A saved color stays valid if it's ever dropped from here.
///
/// The Companion plugin's dashboard page offers the same list for a server's
/// own accent (`configPage.html`); a test keeps the two in step.
pub const ACCENT_SWATCHES: &[&str] = &[
    "#F2B66D", // amber (default)
    "#E8C26A", // gold
    "#BFD66B", // lime
    "#7FCB82", // green
    "#8ED1B4", // mint
    "#5FC7C9", // teal
    "#7DB8E8", // sky
    "#8AA2F4", // blue
    "#B9A4E8", // lilac
    "#D78FE3", // orchid
    "#F5A3C7", // pink
    "#F0739F", // rose
    "#EE7070", // red
    "#F28C6D", // coral
    "#EDEBE6", // pearl
];

/// Two-letter codes of the languages `lumara_playback::tracks` can tell apart, in
/// the order of their English names.
/// Every language Lumara can look for, after a first entry of its own ("No
/// preference", "Off").
macro_rules! languages {
    ($id:literal, $label:literal) => {
        &[
            ChoiceOption {
                id: $id,
                label_key: $label,
            },
            ChoiceOption {
                id: "ar",
                label_key: "language.ar",
            },
            ChoiceOption {
                id: "zh",
                label_key: "language.zh",
            },
            ChoiceOption {
                id: "cs",
                label_key: "language.cs",
            },
            ChoiceOption {
                id: "da",
                label_key: "language.da",
            },
            ChoiceOption {
                id: "nl",
                label_key: "language.nl",
            },
            ChoiceOption {
                id: "en",
                label_key: "language.en",
            },
            ChoiceOption {
                id: "fi",
                label_key: "language.fi",
            },
            ChoiceOption {
                id: "fr",
                label_key: "language.fr",
            },
            ChoiceOption {
                id: "de",
                label_key: "language.de",
            },
            ChoiceOption {
                id: "el",
                label_key: "language.el",
            },
            ChoiceOption {
                id: "he",
                label_key: "language.he",
            },
            ChoiceOption {
                id: "hi",
                label_key: "language.hi",
            },
            ChoiceOption {
                id: "hu",
                label_key: "language.hu",
            },
            ChoiceOption {
                id: "id",
                label_key: "language.id",
            },
            ChoiceOption {
                id: "it",
                label_key: "language.it",
            },
            ChoiceOption {
                id: "ja",
                label_key: "language.ja",
            },
            ChoiceOption {
                id: "ko",
                label_key: "language.ko",
            },
            ChoiceOption {
                id: "no",
                label_key: "language.no",
            },
            ChoiceOption {
                id: "pl",
                label_key: "language.pl",
            },
            ChoiceOption {
                id: "pt",
                label_key: "language.pt",
            },
            ChoiceOption {
                id: "ro",
                label_key: "language.ro",
            },
            ChoiceOption {
                id: "ru",
                label_key: "language.ru",
            },
            ChoiceOption {
                id: "es",
                label_key: "language.es",
            },
            ChoiceOption {
                id: "sv",
                label_key: "language.sv",
            },
            ChoiceOption {
                id: "th",
                label_key: "language.th",
            },
            ChoiceOption {
                id: "tr",
                label_key: "language.tr",
            },
            ChoiceOption {
                id: "uk",
                label_key: "language.uk",
            },
            ChoiceOption {
                id: "vi",
                label_key: "language.vi",
            },
        ]
    };
}

const LANGUAGE_OPTIONS: &[ChoiceOption] = languages!("any", "language.any");
const SECOND_LANGUAGE_OPTIONS: &[ChoiceOption] = languages!("off", "language.off");
const SUBTITLE_MODE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "server",
        label_key: "settings.playback.subtitle_mode.server",
    },
    ChoiceOption {
        id: "always",
        label_key: "settings.playback.subtitle_mode.always",
    },
    ChoiceOption {
        id: "foreign",
        label_key: "settings.playback.subtitle_mode.foreign",
    },
    ChoiceOption {
        id: "forced",
        label_key: "settings.playback.subtitle_mode.forced",
    },
    ChoiceOption {
        id: "off",
        label_key: "settings.playback.subtitle_mode.off",
    },
];
const SUBTITLE_HDR_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "100",
        label_key: "settings.playback.subtitle_hdr_brightness.100",
    },
    ChoiceOption {
        id: "80",
        label_key: "settings.playback.subtitle_hdr_brightness.80",
    },
    ChoiceOption {
        id: "60",
        label_key: "settings.playback.subtitle_hdr_brightness.60",
    },
    ChoiceOption {
        id: "40",
        label_key: "settings.playback.subtitle_hdr_brightness.40",
    },
];
const STILL_WATCHING_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "off",
        label_key: "common.off",
    },
    ChoiceOption {
        id: "3",
        label_key: "settings.playback.still_watching.3",
    },
    ChoiceOption {
        id: "5",
        label_key: "settings.playback.still_watching.5",
    },
    ChoiceOption {
        id: "8",
        label_key: "settings.playback.still_watching.8",
    },
];
const RESUME_REWIND_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "0",
        label_key: "common.off",
    },
    ChoiceOption {
        id: "5",
        label_key: "settings.playback.resume_rewind.5",
    },
    ChoiceOption {
        id: "10",
        label_key: "settings.playback.resume_rewind.10",
    },
    ChoiceOption {
        id: "20",
        label_key: "settings.playback.resume_rewind.20",
    },
    ChoiceOption {
        id: "30",
        label_key: "settings.playback.resume_rewind.30",
    },
];
const DTS_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.tv.auto",
    },
    ChoiceOption {
        id: "on",
        label_key: "common.on",
    },
    ChoiceOption {
        id: "off",
        label_key: "common.off",
    },
];
const CONVERTED_PLAYER_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.tv.auto",
    },
    ChoiceOption {
        id: "tv",
        label_key: "settings.tv.converted_player.tv",
    },
    ChoiceOption {
        id: "page",
        label_key: "settings.tv.converted_player.page",
    },
];
const CONVERTED_FORMAT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.tv.auto",
    },
    ChoiceOption {
        id: "mp4",
        label_key: "settings.tv.converted_format.mp4",
    },
    ChoiceOption {
        id: "ts",
        label_key: "settings.tv.converted_format.ts",
    },
];
/// What a color button can do. The player's ones do nothing elsewhere.
const COLOR_KEY_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "none",
        label_key: "settings.tv.key.none",
    },
    ChoiceOption {
        id: "audio",
        label_key: "settings.tv.key.audio",
    },
    ChoiceOption {
        id: "subtitles",
        label_key: "settings.tv.key.subtitles",
    },
    ChoiceOption {
        id: "info",
        label_key: "settings.tv.key.info",
    },
    ChoiceOption {
        id: "bookmark",
        label_key: "settings.tv.key.bookmark",
    },
    ChoiceOption {
        id: "sleep",
        label_key: "settings.tv.key.sleep",
    },
    ChoiceOption {
        id: "search",
        label_key: "settings.tv.key.search",
    },
    ChoiceOption {
        id: "home",
        label_key: "settings.tv.key.home",
    },
];

const THEME_OPTIONS: &[ChoiceOption] = &[
    // Follows the system's light/dark (Dark where the platform has no
    // preference, e.g. TVs). The default, so Lumara matches the device.
    ChoiceOption {
        id: "auto",
        label_key: "settings.appearance.theme.auto",
    },
    ChoiceOption {
        id: "dark",
        label_key: "settings.appearance.theme.dark",
    },
    ChoiceOption {
        id: "oled",
        label_key: "settings.appearance.theme.oled",
    },
    ChoiceOption {
        id: "light",
        label_key: "settings.appearance.theme.light",
    },
];

const GLASS_TIER_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.appearance.glass_tier.auto",
    },
    ChoiceOption {
        id: "a",
        label_key: "settings.appearance.glass_tier.a",
    },
    ChoiceOption {
        id: "b",
        label_key: "settings.appearance.glass_tier.b",
    },
    ChoiceOption {
        id: "c",
        label_key: "settings.appearance.glass_tier.c",
    },
];

const TEXT_SIZE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "small",
        label_key: "settings.appearance.text_size.small",
    },
    ChoiceOption {
        id: "standard",
        label_key: "settings.appearance.text_size.standard",
    },
    ChoiceOption {
        id: "large",
        label_key: "settings.appearance.text_size.large",
    },
    ChoiceOption {
        id: "largest",
        label_key: "settings.appearance.text_size.largest",
    },
];

/// When the names of the places in the top bar show.
const BAR_NAMES_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "selected",
        label_key: "settings.navigation.bar_names.selected",
    },
    ChoiceOption {
        id: "always",
        label_key: "settings.navigation.bar_names.always",
    },
];

const DENSITY_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "comfortable",
        label_key: "settings.appearance.density.comfortable",
    },
    ChoiceOption {
        id: "compact",
        label_key: "settings.appearance.density.compact",
    },
];

/// Motion levels. "auto" picks from the device's performance class
/// (CLAUDE.md §12, motion tiers). Store version 2 replaced the old
/// full/reduced/off values; see `SettingsStore::migrate`.
const MOTION_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.appearance.motion.auto",
    },
    ChoiceOption {
        id: "cinematic",
        label_key: "settings.appearance.motion.cinematic",
    },
    ChoiceOption {
        id: "standard",
        label_key: "settings.appearance.motion.standard",
    },
    ChoiceOption {
        id: "lite",
        label_key: "settings.appearance.motion.lite",
    },
    ChoiceOption {
        id: "off",
        label_key: "settings.appearance.motion.off",
    },
];

const IMAGE_QUALITY_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.appearance.image_quality.auto",
    },
    ChoiceOption {
        id: "saver",
        label_key: "settings.appearance.image_quality.saver",
    },
    ChoiceOption {
        id: "high",
        label_key: "settings.appearance.image_quality.high",
    },
    ChoiceOption {
        id: "original",
        label_key: "settings.appearance.image_quality.original",
    },
];

const BITRATE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.playback.max_bitrate.auto",
    },
    ChoiceOption {
        id: "120",
        label_key: "settings.playback.max_bitrate.120",
    },
    ChoiceOption {
        id: "60",
        label_key: "settings.playback.max_bitrate.60",
    },
    ChoiceOption {
        id: "40",
        label_key: "settings.playback.max_bitrate.40",
    },
    ChoiceOption {
        id: "20",
        label_key: "settings.playback.max_bitrate.20",
    },
    ChoiceOption {
        id: "10",
        label_key: "settings.playback.max_bitrate.10",
    },
    ChoiceOption {
        id: "6",
        label_key: "settings.playback.max_bitrate.6",
    },
    ChoiceOption {
        id: "3",
        label_key: "settings.playback.max_bitrate.3",
    },
];

const CHANNEL_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.playback.audio_channels.auto",
    },
    ChoiceOption {
        id: "2",
        label_key: "settings.playback.audio_channels.2",
    },
    ChoiceOption {
        id: "6",
        label_key: "settings.playback.audio_channels.6",
    },
    ChoiceOption {
        id: "8",
        label_key: "settings.playback.audio_channels.8",
    },
];

const HDR_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "device",
        label_key: "settings.playback.hdr_on_sdr.device",
    },
    ChoiceOption {
        id: "server",
        label_key: "settings.playback.hdr_on_sdr.server",
    },
];

const SEEK_STEP_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "5",
        label_key: "settings.playback.seek_step.5",
    },
    ChoiceOption {
        id: "10",
        label_key: "settings.playback.seek_step.10",
    },
    ChoiceOption {
        id: "15",
        label_key: "settings.playback.seek_step.15",
    },
    ChoiceOption {
        id: "30",
        label_key: "settings.playback.seek_step.30",
    },
];

const LEFT_RIGHT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "jump",
        label_key: "settings.playback.left_right.jump",
    },
    ChoiceOption {
        id: "buttons",
        label_key: "settings.playback.left_right.buttons",
    },
];

const SEEK_BACK_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "same",
        label_key: "settings.playback.seek_back.same",
    },
    ChoiceOption {
        id: "5",
        label_key: "settings.playback.seek_step.5",
    },
    ChoiceOption {
        id: "10",
        label_key: "settings.playback.seek_step.10",
    },
    ChoiceOption {
        id: "15",
        label_key: "settings.playback.seek_step.15",
    },
    ChoiceOption {
        id: "30",
        label_key: "settings.playback.seek_step.30",
    },
];

/// Recaps and credits follow the intro setting until someone wants otherwise.
const SKIP_ALSO_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "same",
        label_key: "settings.playback.skip_recaps.same",
    },
    ChoiceOption {
        id: "button",
        label_key: "settings.playback.skip_segments.button",
    },
    ChoiceOption {
        id: "auto",
        label_key: "settings.playback.skip_segments.auto",
    },
    ChoiceOption {
        id: "off",
        label_key: "settings.playback.skip_segments.off",
    },
];

const CONTROLS_HIDE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "3",
        label_key: "settings.playback.controls_hide.3",
    },
    ChoiceOption {
        id: "5",
        label_key: "settings.playback.controls_hide.5",
    },
    ChoiceOption {
        id: "8",
        label_key: "settings.playback.controls_hide.8",
    },
];

const UP_NEXT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "credits",
        label_key: "settings.playback.up_next_at.credits",
    },
    ChoiceOption {
        id: "15",
        label_key: "settings.playback.up_next_at.15",
    },
    ChoiceOption {
        id: "30",
        label_key: "settings.playback.up_next_at.30",
    },
    ChoiceOption {
        id: "60",
        label_key: "settings.playback.up_next_at.60",
    },
    ChoiceOption {
        id: "90",
        label_key: "settings.playback.up_next_at.90",
    },
];

/// The same choices as without HDR, after "the same".
const SUBTITLE_HDR_COLOR_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "same",
        label_key: "settings.same_as_usual",
    },
    ChoiceOption {
        id: "white",
        label_key: "settings.playback.subtitle_color.white",
    },
    ChoiceOption {
        id: "yellow",
        label_key: "settings.playback.subtitle_color.yellow",
    },
    ChoiceOption {
        id: "cyan",
        label_key: "settings.playback.subtitle_color.cyan",
    },
    ChoiceOption {
        id: "green",
        label_key: "settings.playback.subtitle_color.green",
    },
];

const SUBTITLE_HDR_BG_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "same",
        label_key: "settings.same_as_usual",
    },
    ChoiceOption {
        id: "shadow",
        label_key: "settings.playback.subtitle_background.shadow",
    },
    ChoiceOption {
        id: "box",
        label_key: "settings.playback.subtitle_background.box",
    },
    ChoiceOption {
        id: "none",
        label_key: "settings.playback.subtitle_background.none",
    },
];

const SECOND_POSITION_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "above",
        label_key: "settings.playback.second_subtitle_position.above",
    },
    ChoiceOption {
        id: "top",
        label_key: "settings.playback.second_subtitle_position.top",
    },
];

const CLOCK_FORMAT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "auto",
        label_key: "settings.appearance.clock_format.auto",
    },
    ChoiceOption {
        id: "12",
        label_key: "settings.appearance.clock_format.12",
    },
    ChoiceOption {
        id: "24",
        label_key: "settings.appearance.clock_format.24",
    },
];

const SCREEN_EDGE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "small",
        label_key: "settings.tv.screen_edge.small",
    },
    ChoiceOption {
        id: "standard",
        label_key: "settings.tv.screen_edge.standard",
    },
    ChoiceOption {
        id: "large",
        label_key: "settings.tv.screen_edge.large",
    },
];

const KEY_REPEAT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "slow",
        label_key: "settings.tv.key_repeat.slow",
    },
    ChoiceOption {
        id: "standard",
        label_key: "settings.tv.key_repeat.standard",
    },
    ChoiceOption {
        id: "fast",
        label_key: "settings.tv.key_repeat.fast",
    },
];

const SKIP_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "button",
        label_key: "settings.playback.skip_segments.button",
    },
    ChoiceOption {
        id: "auto",
        label_key: "settings.playback.skip_segments.auto",
    },
    ChoiceOption {
        id: "off",
        label_key: "settings.playback.skip_segments.off",
    },
];

const SUBTITLE_SIZE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "small",
        label_key: "settings.playback.subtitle_size.small",
    },
    ChoiceOption {
        id: "medium",
        label_key: "settings.playback.subtitle_size.medium",
    },
    ChoiceOption {
        id: "large",
        label_key: "settings.playback.subtitle_size.large",
    },
    ChoiceOption {
        id: "xlarge",
        label_key: "settings.playback.subtitle_size.xlarge",
    },
];

const SUBTITLE_FONT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "default",
        label_key: "settings.playback.subtitle_font.default",
    },
    ChoiceOption {
        id: "serif",
        label_key: "settings.playback.subtitle_font.serif",
    },
    ChoiceOption {
        id: "mono",
        label_key: "settings.playback.subtitle_font.mono",
    },
];

// Fixed swatches with strong contrast on dark and bright pictures.
const SUBTITLE_COLOR_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "white",
        label_key: "settings.playback.subtitle_color.white",
    },
    ChoiceOption {
        id: "yellow",
        label_key: "settings.playback.subtitle_color.yellow",
    },
    ChoiceOption {
        id: "cyan",
        label_key: "settings.playback.subtitle_color.cyan",
    },
    ChoiceOption {
        id: "green",
        label_key: "settings.playback.subtitle_color.green",
    },
];

// Distance from the bottom of the picture (player/subtitles.rs POSITIONS).
const SUBTITLE_POSITION_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "lower",
        label_key: "settings.playback.subtitle_position.lower",
    },
    ChoiceOption {
        id: "standard",
        label_key: "settings.playback.subtitle_position.standard",
    },
    ChoiceOption {
        id: "higher",
        label_key: "settings.playback.subtitle_position.higher",
    },
    ChoiceOption {
        id: "highest",
        label_key: "settings.playback.subtitle_position.highest",
    },
];

const SUBTITLE_BG_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "shadow",
        label_key: "settings.playback.subtitle_background.shadow",
    },
    ChoiceOption {
        id: "box",
        label_key: "settings.playback.subtitle_background.box",
    },
    ChoiceOption {
        id: "none",
        label_key: "settings.playback.subtitle_background.none",
    },
];

const PICTURE_FIT_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "fit",
        label_key: "settings.playback.picture_fit.fit",
    },
    ChoiceOption {
        id: "fill",
        label_key: "settings.playback.picture_fit.fill",
    },
];

const TAG_POSITION_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "top",
        label_key: "settings.home.tag_position.top",
    },
    ChoiceOption {
        id: "bottom",
        label_key: "settings.home.tag_position.bottom",
    },
];

const EPISODE_ART_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "episode",
        label_key: "settings.home.episode_art.episode",
    },
    ChoiceOption {
        id: "show",
        label_key: "settings.home.episode_art.show",
    },
];

const CARD_STYLE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "poster",
        label_key: "settings.home.card_style.poster",
    },
    ChoiceOption {
        id: "landscape",
        label_key: "settings.home.card_style.landscape",
    },
    ChoiceOption {
        id: "compact",
        label_key: "settings.home.card_style.compact",
    },
];

const HERO_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "spotlight",
        label_key: "settings.home.hero.spotlight",
    },
    ChoiceOption {
        id: "off",
        label_key: "settings.home.hero.off",
    },
];

const HERO_MIX_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "mixed",
        label_key: "settings.home.hero_mix.mixed",
    },
    ChoiceOption {
        id: "newest",
        label_key: "settings.home.hero_mix.newest",
    },
    ChoiceOption {
        id: "random",
        label_key: "settings.home.hero_mix.random",
    },
];

const HERO_INTERVAL_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "6",
        label_key: "settings.home.hero_interval.6",
    },
    ChoiceOption {
        id: "8",
        label_key: "settings.home.hero_interval.8",
    },
    ChoiceOption {
        id: "12",
        label_key: "settings.home.hero_interval.12",
    },
    ChoiceOption {
        id: "20",
        label_key: "settings.home.hero_interval.20",
    },
];

const FOCUS_STYLE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "glow",
        label_key: "settings.accessibility.focus_style.glow",
    },
    ChoiceOption {
        id: "outline",
        label_key: "settings.accessibility.focus_style.outline",
    },
];

/// Places the top bar can hold, in their usual order. `random` suggests
/// something to watch; `admin` is the Server screen, for admins only.
pub const BAR_PLACES: &[&str] = &[
    "home", "search", "library", "random", "discover", "requests", "settings", "admin",
];

/// Items of an ordered list that can be moved but not hidden. Without Home or
/// Settings in the bar there'd be no way to get back to either with a remote.
pub fn always_shown(setting: &str) -> &'static [&'static str] {
    match setting {
        "navigation.places" => &["home", "settings"],
        _ => &[],
    }
}

/// When a TV that's left alone shows the screen saver, in minutes.
const SCREENSAVER_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "off",
        label_key: "common.off",
    },
    ChoiceOption {
        id: "2",
        label_key: "settings.tv.screensaver.2",
    },
    ChoiceOption {
        id: "5",
        label_key: "settings.tv.screensaver.5",
    },
    ChoiceOption {
        id: "10",
        label_key: "settings.tv.screensaver.10",
    },
    ChoiceOption {
        id: "20",
        label_key: "settings.tv.screensaver.20",
    },
];

/// When a poster's title shows under it.
const CARD_TITLE_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "always",
        label_key: "settings.home.card_titles.always",
    },
    ChoiceOption {
        id: "selected",
        label_key: "settings.home.card_titles.selected",
    },
    ChoiceOption {
        id: "never",
        label_key: "settings.home.card_titles.never",
    },
];

/// Every home row Lumara knows how to build. Rows whose data source arrives
/// in a later phase simply don't render until then.
pub const HOME_ROWS: &[&str] = &[
    "continue_watching",
    "next_up",
    // Who in the household is watching what (Companion plugin, admin opt-in).
    "watching_now",
    "bookmarks",
    "recently_added_movies",
    "recently_added_shows",
    "recently_added_music",
    "favorites",
    "libraries",
    // Rows from MDBList/TMDB lists the admin added (Companion plugin), as one slot.
    "server_lists",
    "watchlist",
    "discover_trending",
    // On-device taste engine (lumara-taste). Each hides itself until there's
    // enough viewing to go on, and when recommendations are off.
    "taste_for_you",
    "taste_because",
    "taste_daypart",
];

/// How long the taste engine remembers what was watched.
const TASTE_KEEP_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "90",
        label_key: "settings.privacy.taste_keep.90",
    },
    ChoiceOption {
        id: "180",
        label_key: "settings.privacy.taste_keep.180",
    },
    ChoiceOption {
        id: "365",
        label_key: "settings.privacy.taste_keep.365",
    },
    ChoiceOption {
        id: "forever",
        label_key: "settings.privacy.taste_keep.forever",
    },
];

/// Calendar layouts.
const CALENDAR_VIEW_OPTIONS: &[ChoiceOption] = &[
    ChoiceOption {
        id: "agenda",
        label_key: "settings.requests.calendar_view.agenda",
    },
    ChoiceOption {
        id: "week",
        label_key: "settings.requests.calendar_view.week",
    },
    ChoiceOption {
        id: "month",
        label_key: "settings.requests.calendar_view.month",
    },
];

/// The registry itself, in on-screen order within each section.
static SETTINGS: &[SettingDef] = &[
    // ---------------------------------------------------------------- Appearance
    SettingDef {
        id: "appearance.theme",
        section: Section::Appearance,
        kind: SettingKind::Choice(THEME_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.theme",
        help_key: "settings.appearance.theme.help",
    },
    SettingDef {
        id: "appearance.accent",
        section: Section::Appearance,
        kind: SettingKind::Color(ACCENT_SWATCHES),
        default: DefaultValue::Color("#F2B66D"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.accent",
        help_key: "settings.appearance.accent.help",
    },
    SettingDef {
        id: "appearance.glass_intensity",
        section: Section::Appearance,
        kind: SettingKind::Range {
            min: 0,
            max: 100,
            step: 10,
            unit_key: Some("unit.percent"),
        },
        default: DefaultValue::Int(70),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.glass_intensity",
        help_key: "settings.appearance.glass_intensity.help",
    },
    SettingDef {
        id: "appearance.glass_tier",
        section: Section::Appearance,
        kind: SettingKind::Choice(GLASS_TIER_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        // Performance is a property of the device, not of a person.
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.appearance.glass_tier",
        help_key: "settings.appearance.glass_tier.help",
    },
    SettingDef {
        id: "appearance.text_size",
        section: Section::Appearance,
        kind: SettingKind::Choice(TEXT_SIZE_OPTIONS),
        default: DefaultValue::Choice("standard"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.text_size",
        help_key: "settings.appearance.text_size.help",
    },
    SettingDef {
        id: "appearance.density",
        section: Section::Appearance,
        kind: SettingKind::Choice(DENSITY_OPTIONS),
        default: DefaultValue::Choice("comfortable"),
        platform_defaults: &[(Platform::AndroidMobile, DefaultValue::Choice("compact"))],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.density",
        help_key: "settings.appearance.density.help",
    },
    SettingDef {
        id: "appearance.motion",
        section: Section::Appearance,
        kind: SettingKind::Choice(MOTION_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.motion",
        help_key: "settings.appearance.motion.help",
    },
    SettingDef {
        id: "appearance.image_quality",
        section: Section::Appearance,
        kind: SettingKind::Choice(IMAGE_QUALITY_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.image_quality",
        help_key: "settings.appearance.image_quality.help",
    },
    SettingDef {
        id: "appearance.backdrops",
        section: Section::Appearance,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.backdrops",
        help_key: "settings.appearance.backdrops.help",
    },
    SettingDef {
        id: "appearance.clock",
        section: Section::Appearance,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &CLOCK_TV_DEFAULTS,
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.clock",
        help_key: "settings.appearance.clock.help",
    },
    SettingDef {
        id: "appearance.clock_format",
        section: Section::Appearance,
        kind: SettingKind::Choice(CLOCK_FORMAT_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.appearance.clock_format",
        help_key: "settings.appearance.clock_format.help",
    },
    // ---------------------------------------------------------------- Playback
    SettingDef {
        id: "playback.max_bitrate",
        section: Section::Playback,
        kind: SettingKind::Choice(BITRATE_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.max_bitrate",
        help_key: "settings.playback.max_bitrate.help",
    },
    SettingDef {
        id: "playback.never_transcode_video",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.never_transcode_video",
        help_key: "settings.playback.never_transcode_video.help",
    },
    SettingDef {
        id: "playback.audio_channels",
        section: Section::Playback,
        kind: SettingKind::Choice(CHANNEL_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.audio_channels",
        help_key: "settings.playback.audio_channels.help",
    },
    SettingDef {
        id: "playback.hdr_on_sdr",
        section: Section::Playback,
        kind: SettingKind::Choice(HDR_OPTIONS),
        default: DefaultValue::Choice("device"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.hdr_on_sdr",
        help_key: "settings.playback.hdr_on_sdr.help",
    },
    SettingDef {
        id: "playback.audio_language",
        section: Section::Playback,
        kind: SettingKind::Choice(LANGUAGE_OPTIONS),
        default: DefaultValue::Choice("any"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.audio_language",
        help_key: "settings.playback.audio_language.help",
    },
    // Off, Lumara keeps to the track the file or the server marks as the default,
    // even when that means converting it.
    SettingDef {
        id: "playback.prefer_direct_audio",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.prefer_direct_audio",
        help_key: "settings.playback.prefer_direct_audio.help",
    },
    SettingDef {
        id: "playback.seek_step",
        section: Section::Playback,
        kind: SettingKind::Choice(SEEK_STEP_OPTIONS),
        default: DefaultValue::Choice("10"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.seek_step",
        help_key: "settings.playback.seek_step.help",
    },
    SettingDef {
        id: "playback.seek_back",
        section: Section::Playback,
        kind: SettingKind::Choice(SEEK_BACK_OPTIONS),
        default: DefaultValue::Choice("same"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.seek_back",
        help_key: "settings.playback.seek_back.help",
    },
    SettingDef {
        id: "playback.left_right",
        section: Section::Playback,
        kind: SettingKind::Choice(LEFT_RIGHT_OPTIONS),
        default: DefaultValue::Choice("jump"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.left_right",
        help_key: "settings.playback.left_right.help",
    },
    SettingDef {
        id: "playback.skip_segments",
        section: Section::Playback,
        kind: SettingKind::Choice(SKIP_OPTIONS),
        default: DefaultValue::Choice("button"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.skip_segments",
        help_key: "settings.playback.skip_segments.help",
    },
    SettingDef {
        id: "playback.skip_recaps",
        section: Section::Playback,
        kind: SettingKind::Choice(SKIP_ALSO_OPTIONS),
        default: DefaultValue::Choice("same"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.skip_recaps",
        help_key: "settings.playback.skip_recaps.help",
    },
    SettingDef {
        id: "playback.skip_credits",
        section: Section::Playback,
        kind: SettingKind::Choice(SKIP_ALSO_OPTIONS),
        default: DefaultValue::Choice("same"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.skip_credits",
        help_key: "settings.playback.skip_credits.help",
    },
    SettingDef {
        id: "playback.controls_hide",
        section: Section::Playback,
        kind: SettingKind::Choice(CONTROLS_HIDE_OPTIONS),
        default: DefaultValue::Choice("3"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.controls_hide",
        help_key: "settings.playback.controls_hide.help",
    },
    SettingDef {
        id: "playback.autoplay_next",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.autoplay_next",
        help_key: "settings.playback.autoplay_next.help",
    },
    SettingDef {
        id: "playback.up_next_at",
        section: Section::Playback,
        kind: SettingKind::Choice(UP_NEXT_OPTIONS),
        default: DefaultValue::Choice("credits"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.up_next_at",
        help_key: "settings.playback.up_next_at.help",
    },
    SettingDef {
        id: "playback.still_watching",
        section: Section::Playback,
        kind: SettingKind::Choice(STILL_WATCHING_OPTIONS),
        default: DefaultValue::Choice("5"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.still_watching",
        help_key: "settings.playback.still_watching.help",
    },
    SettingDef {
        id: "playback.resume_rewind",
        section: Section::Playback,
        kind: SettingKind::Choice(RESUME_REWIND_OPTIONS),
        default: DefaultValue::Choice("0"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.resume_rewind",
        help_key: "settings.playback.resume_rewind.help",
    },
    SettingDef {
        id: "playback.subtitle_mode",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_MODE_OPTIONS),
        default: DefaultValue::Choice("server"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_mode",
        help_key: "settings.playback.subtitle_mode.help",
    },
    SettingDef {
        id: "playback.subtitle_language",
        section: Section::Subtitles,
        kind: SettingKind::Choice(LANGUAGE_OPTIONS),
        default: DefaultValue::Choice("any"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_language",
        help_key: "settings.playback.subtitle_language.help",
    },
    SettingDef {
        id: "playback.second_subtitle",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SECOND_LANGUAGE_OPTIONS),
        default: DefaultValue::Choice("off"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.second_subtitle",
        help_key: "settings.playback.second_subtitle.help",
    },
    SettingDef {
        id: "playback.second_subtitle_position",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SECOND_POSITION_OPTIONS),
        default: DefaultValue::Choice("above"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.second_subtitle_position",
        help_key: "settings.playback.second_subtitle_position.help",
    },
    SettingDef {
        id: "playback.subtitle_size",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_SIZE_OPTIONS),
        default: DefaultValue::Choice("medium"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_size",
        help_key: "settings.playback.subtitle_size.help",
    },
    SettingDef {
        id: "playback.subtitle_background",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_BG_OPTIONS),
        default: DefaultValue::Choice("shadow"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_background",
        help_key: "settings.playback.subtitle_background.help",
    },
    SettingDef {
        id: "playback.subtitle_font",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_FONT_OPTIONS),
        default: DefaultValue::Choice("default"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_font",
        help_key: "settings.playback.subtitle_font.help",
    },
    SettingDef {
        id: "playback.subtitle_color",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_COLOR_OPTIONS),
        default: DefaultValue::Choice("white"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_color",
        help_key: "settings.playback.subtitle_color.help",
    },
    SettingDef {
        id: "playback.subtitle_position",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_POSITION_OPTIONS),
        default: DefaultValue::Choice("standard"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_position",
        help_key: "settings.playback.subtitle_position.help",
    },
    // White text over an HDR picture is drawn as bright as the sun in it, far
    // above the picture around it.
    SettingDef {
        id: "playback.subtitle_hdr_brightness",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_HDR_OPTIONS),
        default: DefaultValue::Choice("100"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_hdr_brightness",
        help_key: "settings.playback.subtitle_hdr_brightness.help",
    },
    SettingDef {
        id: "playback.subtitle_hdr_color",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_HDR_COLOR_OPTIONS),
        default: DefaultValue::Choice("same"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_hdr_color",
        help_key: "settings.playback.subtitle_hdr_color.help",
    },
    SettingDef {
        id: "playback.subtitle_hdr_background",
        section: Section::Subtitles,
        kind: SettingKind::Choice(SUBTITLE_HDR_BG_OPTIONS),
        default: DefaultValue::Choice("same"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.subtitle_hdr_background",
        help_key: "settings.playback.subtitle_hdr_background.help",
    },
    SettingDef {
        id: "playback.styled_subtitles",
        section: Section::Subtitles,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.styled_subtitles",
        help_key: "settings.playback.styled_subtitles.help",
    },
    // --- This TV
    // Only TVs stop a hidden app and take its video away; a browser tab just
    // keeps playing. Off by default: whoever switches back to Lumara may not
    // be the person who left it.
    SettingDef {
        id: "playback.continue_on_return",
        section: Section::Tv,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::WebOs, Platform::Tizen]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.continue_on_return",
        help_key: "settings.playback.continue_on_return.help",
    },
    // LG lists DTS from webOS 23 on, and many sets pass it to a soundbar
    // without saying so.
    SettingDef {
        id: "tv.dts",
        section: Section::Tv,
        kind: SettingKind::Choice(DTS_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::WebOs]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.dts",
        help_key: "settings.tv.dts.help",
    },
    SettingDef {
        id: "tv.converted_player",
        section: Section::Tv,
        kind: SettingKind::Choice(CONVERTED_PLAYER_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::WebOs]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.converted_player",
        help_key: "settings.tv.converted_player.help",
    },
    SettingDef {
        id: "tv.converted_format",
        section: Section::Tv,
        kind: SettingKind::Choice(CONVERTED_FORMAT_OPTIONS),
        default: DefaultValue::Choice("auto"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::WebOs]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.converted_format",
        help_key: "settings.tv.converted_format.help",
    },
    SettingDef {
        id: "tv.screensaver",
        section: Section::Tv,
        kind: SettingKind::Choice(SCREENSAVER_OPTIONS),
        default: DefaultValue::Choice("5"),
        platform_defaults: &[],
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.tv.screensaver",
        help_key: "settings.tv.screensaver.help",
    },
    SettingDef {
        id: "tv.screen_edge",
        section: Section::Tv,
        kind: SettingKind::Choice(SCREEN_EDGE_OPTIONS),
        default: DefaultValue::Choice("standard"),
        platform_defaults: &[],
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.tv.screen_edge",
        help_key: "settings.tv.screen_edge.help",
    },
    SettingDef {
        id: "tv.key_repeat",
        section: Section::Tv,
        kind: SettingKind::Choice(KEY_REPEAT_OPTIONS),
        default: DefaultValue::Choice("standard"),
        platform_defaults: &[],
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.tv.key_repeat",
        help_key: "settings.tv.key_repeat.help",
    },
    SettingDef {
        id: "tv.pointer_rows",
        section: Section::Tv,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::PointerRemote),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.pointer_rows",
        help_key: "settings.tv.pointer_rows.help",
    },
    SettingDef {
        id: "tv.key_red",
        section: Section::Tv,
        kind: SettingKind::Choice(COLOR_KEY_OPTIONS),
        default: DefaultValue::Choice("none"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ColorKeys),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.key_red",
        help_key: "settings.tv.key_red.help",
    },
    SettingDef {
        id: "tv.key_green",
        section: Section::Tv,
        kind: SettingKind::Choice(COLOR_KEY_OPTIONS),
        default: DefaultValue::Choice("audio"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ColorKeys),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.key_green",
        help_key: "settings.tv.key_green.help",
    },
    SettingDef {
        id: "tv.key_yellow",
        section: Section::Tv,
        kind: SettingKind::Choice(COLOR_KEY_OPTIONS),
        default: DefaultValue::Choice("subtitles"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ColorKeys),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.key_yellow",
        help_key: "settings.tv.key_yellow.help",
    },
    SettingDef {
        id: "tv.key_blue",
        section: Section::Tv,
        kind: SettingKind::Choice(COLOR_KEY_OPTIONS),
        default: DefaultValue::Choice("none"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ColorKeys),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.tv.key_blue",
        help_key: "settings.tv.key_blue.help",
    },
    SettingDef {
        id: "playback.pause_screen",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.pause_screen",
        help_key: "settings.playback.pause_screen.help",
    },
    SettingDef {
        id: "playback.rating_at_start",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.rating_at_start",
        help_key: "settings.playback.rating_at_start.help",
    },
    SettingDef {
        id: "playback.format_badges",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.format_badges",
        help_key: "settings.playback.format_badges.help",
    },
    SettingDef {
        id: "playback.picture_fit",
        section: Section::Playback,
        kind: SettingKind::Choice(PICTURE_FIT_OPTIONS),
        default: DefaultValue::Choice("fit"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.picture_fit",
        help_key: "settings.playback.picture_fit.help",
    },
    // The player's volume slider writes this, so the next video starts at the
    // same level. Desktop only: TVs and phones use their own volume keys
    // (system volume), and a page can't read or change that.
    SettingDef {
        id: "playback.volume",
        section: Section::Playback,
        kind: SettingKind::Range {
            min: 0,
            max: 100,
            step: 5,
            unit_key: Some("unit.percent"),
        },
        default: DefaultValue::Int(100),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.playback.volume",
        help_key: "settings.playback.volume.help",
    },
    SettingDef {
        id: "playback.start_fullscreen",
        section: Section::Playback,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        // TVs are always full screen.
        platforms: PlatformFilter::Only(&[Platform::Desktop, Platform::AndroidMobile]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.playback.start_fullscreen",
        help_key: "settings.playback.start_fullscreen.help",
    },
    // ---------------------------------------------------------------- Home
    // Per device: a TV is shared by the household, a phone or a browser tab
    // usually isn't (and would ask again on every reload).
    SettingDef {
        id: "home.ask_profile",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &ASK_PROFILE_TV_DEFAULTS,
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.home.ask_profile",
        help_key: "settings.home.ask_profile.help",
    },
    SettingDef {
        id: "home.rows",
        section: Section::Home,
        kind: SettingKind::OrderedList(HOME_ROWS),
        default: DefaultValue::List(&[
            "continue_watching",
            "next_up",
            "watching_now",
            "taste_for_you",
            "bookmarks",
            "recently_added_movies",
            "taste_because",
            "recently_added_shows",
            "taste_daypart",
            "server_lists",
            "libraries",
        ]),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.rows",
        help_key: "settings.home.rows.help",
    },
    SettingDef {
        id: "home.card_style",
        section: Section::Home,
        kind: SettingKind::Choice(CARD_STYLE_OPTIONS),
        default: DefaultValue::Choice("poster"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.card_style",
        help_key: "settings.home.card_style.help",
    },
    SettingDef {
        id: "home.card_titles",
        section: Section::Home,
        kind: SettingKind::Choice(CARD_TITLE_OPTIONS),
        default: DefaultValue::Choice("always"),
        platform_defaults: &[],
        // Across a room the poster says it already; up close there's no
        // reason to go without the text.
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.card_titles",
        help_key: "settings.home.card_titles.help",
    },
    SettingDef {
        id: "home.combine_resume",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        // One row less to pass with a remote.
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.combine_resume",
        help_key: "settings.home.combine_resume.help",
    },
    SettingDef {
        id: "home.play_at_once",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        // A mouse or a finger has the card's menu for the page.
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.play_at_once",
        help_key: "settings.home.play_at_once.help",
    },
    SettingDef {
        id: "home.hero",
        section: Section::Home,
        kind: SettingKind::Choice(HERO_OPTIONS),
        default: DefaultValue::Choice("spotlight"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.hero",
        help_key: "settings.home.hero.help",
    },
    SettingDef {
        id: "home.tag_quality",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.tag_quality",
        help_key: "settings.home.tag_quality.help",
    },
    SettingDef {
        id: "home.tag_hdr",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.tag_hdr",
        help_key: "settings.home.tag_hdr.help",
    },
    SettingDef {
        id: "home.tag_rating",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.tag_rating",
        help_key: "settings.home.tag_rating.help",
    },
    SettingDef {
        id: "home.tag_audio",
        section: Section::Home,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.tag_audio",
        help_key: "settings.home.tag_audio.help",
    },
    SettingDef {
        id: "home.tag_position",
        section: Section::Home,
        kind: SettingKind::Choice(TAG_POSITION_OPTIONS),
        default: DefaultValue::Choice("top"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.tag_position",
        help_key: "settings.home.tag_position.help",
    },
    SettingDef {
        id: "home.episode_art",
        section: Section::Home,
        kind: SettingKind::Choice(EPISODE_ART_OPTIONS),
        default: DefaultValue::Choice("episode"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.home.episode_art",
        help_key: "settings.home.episode_art.help",
    },
    SettingDef {
        id: "home.hero_count",
        section: Section::Home,
        kind: SettingKind::Range {
            min: 2,
            max: 10,
            step: 1,
            unit_key: Some("unit.titles"),
        },
        default: DefaultValue::Int(5),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.hero_count",
        help_key: "settings.home.hero_count.help",
    },
    SettingDef {
        id: "home.hero_mix",
        section: Section::Home,
        kind: SettingKind::Choice(HERO_MIX_OPTIONS),
        default: DefaultValue::Choice("mixed"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.hero_mix",
        help_key: "settings.home.hero_mix.help",
    },
    SettingDef {
        id: "home.hero_interval",
        section: Section::Home,
        kind: SettingKind::Choice(HERO_INTERVAL_OPTIONS),
        default: DefaultValue::Choice("8"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_SERVER_PROFILE,
        label_key: "settings.home.hero_interval",
        help_key: "settings.home.hero_interval.help",
    },
    // ---------------------------------------------------------------- Navigation
    SettingDef {
        id: "navigation.bar_names",
        section: Section::Navigation,
        kind: SettingKind::Choice(BAR_NAMES_OPTIONS),
        default: DefaultValue::Choice("selected"),
        platform_defaults: &[],
        // Phones don't have the room: they show the open place's name.
        platforms: PlatformFilter::Only(&[
            Platform::WebOs,
            Platform::Tizen,
            Platform::AndroidTv,
            Platform::FireTvAndroid,
            Platform::FireTvVega,
            Platform::Desktop,
        ]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.navigation.bar_names",
        help_key: "settings.navigation.bar_names.help",
    },
    SettingDef {
        id: "navigation.places",
        section: Section::Navigation,
        kind: SettingKind::OrderedList(BAR_PLACES),
        default: DefaultValue::List(BAR_PLACES),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.navigation.places",
        help_key: "settings.navigation.places.help",
    },
    SettingDef {
        id: "navigation.remember_position",
        section: Section::Navigation,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.navigation.remember_position",
        help_key: "settings.navigation.remember_position.help",
    },
    SettingDef {
        id: "navigation.wrap_rows",
        section: Section::Navigation,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::TvOnly,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.navigation.wrap_rows",
        help_key: "settings.navigation.wrap_rows.help",
    },
    SettingDef {
        id: "navigation.keyboard_shortcuts",
        section: Section::Navigation,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        // Browsers on computers (and tablets with keyboards, which report as
        // desktop). TVs and phones have no keyboard to speak of.
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.navigation.keyboard_shortcuts",
        help_key: "settings.navigation.keyboard_shortcuts.help",
    },
    // ---------------------------------------------------------------- Keyboard shortcuts
    // One binding per action, desktop only (see settings::keys for the format).
    SettingDef {
        id: "shortcuts.search",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("/"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.search",
        help_key: "settings.shortcuts.search.help",
    },
    SettingDef {
        id: "shortcuts.home",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("h"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.home",
        help_key: "settings.shortcuts.home.help",
    },
    SettingDef {
        id: "shortcuts.help",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("?"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.help",
        help_key: "settings.shortcuts.help.help",
    },
    SettingDef {
        id: "shortcuts.play_pause",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("k"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.play_pause",
        help_key: "settings.shortcuts.play_pause.help",
    },
    SettingDef {
        id: "shortcuts.jump_back",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("j"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.jump_back",
        help_key: "settings.shortcuts.jump_back.help",
    },
    SettingDef {
        id: "shortcuts.jump_forward",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("l"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.jump_forward",
        help_key: "settings.shortcuts.jump_forward.help",
    },
    SettingDef {
        id: "shortcuts.fullscreen",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("f"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.fullscreen",
        help_key: "settings.shortcuts.fullscreen.help",
    },
    SettingDef {
        id: "shortcuts.mute",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("m"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.mute",
        help_key: "settings.shortcuts.mute.help",
    },
    SettingDef {
        id: "shortcuts.volume_up",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        // 0 and 9 as in mpv; the arrows are reserved for focus and seeking,
        // and +/-/= already change the speed.
        default: DefaultValue::Key("0"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.volume_up",
        help_key: "settings.shortcuts.volume_up.help",
    },
    SettingDef {
        id: "shortcuts.volume_down",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("9"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.volume_down",
        help_key: "settings.shortcuts.volume_down.help",
    },
    SettingDef {
        id: "shortcuts.subtitles",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("c"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.subtitles",
        help_key: "settings.shortcuts.subtitles.help",
    },
    SettingDef {
        id: "shortcuts.audio",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("v"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.audio",
        help_key: "settings.shortcuts.audio.help",
    },
    SettingDef {
        id: "shortcuts.info",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("i"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.info",
        help_key: "settings.shortcuts.info.help",
    },
    SettingDef {
        id: "shortcuts.skip",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("o"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.skip",
        help_key: "settings.shortcuts.skip.help",
    },
    SettingDef {
        id: "shortcuts.next",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("n"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.next",
        help_key: "settings.shortcuts.next.help",
    },
    SettingDef {
        id: "shortcuts.speed_up",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("+"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.speed_up",
        help_key: "settings.shortcuts.speed_up.help",
    },
    SettingDef {
        id: "shortcuts.speed_down",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("-"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.speed_down",
        help_key: "settings.shortcuts.speed_down.help",
    },
    SettingDef {
        id: "shortcuts.speed_reset",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("="),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.speed_reset",
        help_key: "settings.shortcuts.speed_reset.help",
    },
    SettingDef {
        id: "shortcuts.fit",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("z"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.fit",
        help_key: "settings.shortcuts.fit.help",
    },
    SettingDef {
        id: "shortcuts.bookmark",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("b"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.bookmark",
        help_key: "settings.shortcuts.bookmark.help",
    },
    SettingDef {
        id: "shortcuts.pip",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("p"),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.pip",
        help_key: "settings.shortcuts.pip.help",
    },
    SettingDef {
        id: "shortcuts.frame_back",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key(","),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.frame_back",
        help_key: "settings.shortcuts.frame_back.help",
    },
    SettingDef {
        id: "shortcuts.frame_forward",
        section: Section::Shortcuts,
        kind: SettingKind::Key,
        default: DefaultValue::Key("."),
        platform_defaults: &[],
        platforms: PlatformFilter::Only(&[Platform::Desktop]),
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.shortcuts.frame_forward",
        help_key: "settings.shortcuts.frame_forward.help",
    },
    // ---------------------------------------------------------------- Requests
    SettingDef {
        id: "requests.search",
        section: Section::Requests,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerRequests),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.requests.search",
        help_key: "settings.requests.search.help",
    },
    SettingDef {
        id: "requests.hide_available",
        section: Section::Requests,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerRequests),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.requests.hide_available",
        help_key: "settings.requests.hide_available.help",
    },
    SettingDef {
        id: "requests.auto_request",
        section: Section::Requests,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerAutoRequest),
        // Kept on the server per person (the plugin acts on it), so it's the
        // same on every device: global scope only.
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.requests.auto_request",
        help_key: "settings.requests.auto_request.help",
    },
    SettingDef {
        id: "requests.calendar_view",
        section: Section::Requests,
        kind: SettingKind::Choice(CALENDAR_VIEW_OPTIONS),
        default: DefaultValue::Choice("agenda"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerRequests),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.requests.calendar_view",
        help_key: "settings.requests.calendar_view.help",
    },
    // ------------------------------------------------------- Notifications
    // In-app only (a quiet toast and the bell's list); never OS push.
    SettingDef {
        id: "notifications.new_media",
        section: Section::Notifications,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.notifications.new_media",
        help_key: "settings.notifications.new_media.help",
    },
    SettingDef {
        id: "notifications.requests",
        section: Section::Notifications,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerRequests),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.notifications.requests",
        help_key: "settings.notifications.requests.help",
    },
    SettingDef {
        id: "notifications.messages",
        section: Section::Notifications,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.notifications.messages",
        help_key: "settings.notifications.messages.help",
    },
    SettingDef {
        id: "notifications.admin",
        section: Section::Notifications,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerAdmin),
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.notifications.admin",
        help_key: "settings.notifications.admin.help",
    },
    SettingDef {
        id: "notifications.updates",
        section: Section::Notifications,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.notifications.updates",
        help_key: "settings.notifications.updates.help",
    },
    // ---------------------------------------------------------------- Privacy
    // The taste engine lives on the device only (CLAUDE.md §10). These are
    // per profile: two people sharing a TV each decide for themselves.
    SettingDef {
        id: "privacy.taste",
        section: Section::Privacy,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.privacy.taste",
        help_key: "settings.privacy.taste.help",
    },
    SettingDef {
        id: "privacy.taste_paused",
        section: Section::Privacy,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.privacy.taste_paused",
        help_key: "settings.privacy.taste_paused.help",
    },
    SettingDef {
        id: "privacy.taste_keep",
        section: Section::Privacy,
        kind: SettingKind::Choice(TASTE_KEEP_OPTIONS),
        default: DefaultValue::Choice("365"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.privacy.taste_keep",
        help_key: "settings.privacy.taste_keep.help",
    },
    // Settings sync goes only to the person's own server (the Companion
    // plugin keeps one document per user there). Device-only settings never
    // go, see `settings::sync::DEVICE_ONLY`; this switch is one of them.
    SettingDef {
        id: "privacy.sync_settings",
        section: Section::Privacy,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(true),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::ServerSettingsSync),
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.privacy.sync_settings",
        help_key: "settings.privacy.sync_settings.help",
    },
    // ---------------------------------------------------------------- About
    // Opt-in update checks (CLAUDE.md §10a): off by default, so nothing asks
    // for the newest version until the person wants it. Device-only.
    SettingDef {
        id: "about.check_updates",
        section: Section::About,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: Some(Capability::UpdateChecks),
        scopes: ScopeMask::GLOBAL,
        label_key: "settings.about.check_updates",
        help_key: "settings.about.check_updates.help",
    },
    // ---------------------------------------------------------------- Accessibility
    SettingDef {
        id: "accessibility.high_contrast",
        section: Section::Accessibility,
        kind: SettingKind::Toggle,
        default: DefaultValue::Bool(false),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.accessibility.high_contrast",
        help_key: "settings.accessibility.high_contrast.help",
    },
    SettingDef {
        id: "accessibility.focus_style",
        section: Section::Accessibility,
        kind: SettingKind::Choice(FOCUS_STYLE_OPTIONS),
        default: DefaultValue::Choice("glow"),
        platform_defaults: &[],
        platforms: PlatformFilter::All,
        requires: None,
        scopes: ScopeMask::GLOBAL_PROFILE,
        label_key: "settings.accessibility.focus_style",
        help_key: "settings.accessibility.focus_style.help",
    },
];

/// Every registered setting.
pub fn all() -> &'static [SettingDef] {
    SETTINGS
}

/// Looks a setting up by id.
pub fn find(id: &str) -> Option<&'static SettingDef> {
    SETTINGS.iter().find(|d| d.id == id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::settings::schema::CapabilitySet;

    #[test]
    fn ids_are_unique_and_dotted() {
        let mut ids: Vec<_> = all().iter().map(|d| d.id).collect();
        ids.sort_unstable();
        let before = ids.len();
        ids.dedup();
        assert_eq!(before, ids.len(), "duplicate setting id");
        for d in all() {
            // These two sections were split off Playback; ids are permanent
            // once released, so what moved keeps its name.
            let moved = matches!(d.section, Section::Subtitles | Section::Tv)
                && d.id.starts_with("playback.");
            assert!(
                moved || d.id.starts_with(d.section.id()),
                "{} must start with its section id",
                d.id
            );
        }
    }

    /// The schema rule from CLAUDE.md §13: every setting's default must be
    /// valid for every platform it is shown on, and it must appear somewhere.
    #[test]
    fn every_default_is_valid_on_every_platform() {
        let caps = CapabilitySet::new();
        for d in all() {
            let mut shown_somewhere = false;
            for p in Platform::ALL {
                if d.platforms.includes(p) {
                    shown_somewhere = true;
                    let v = d.default_for(p).to_value();
                    assert!(d.validate(&v), "{} has an invalid default on {:?}", d.id, p);
                }
            }
            assert!(shown_somewhere, "{} is not shown on any platform", d.id);
            let _ = d.is_visible(Platform::Desktop, &caps);
        }
    }

    #[test]
    fn global_scope_is_always_allowed() {
        for d in all() {
            assert!(
                d.scopes.allows(crate::settings::ScopeKind::Global),
                "{}",
                d.id
            );
        }
    }

    #[test]
    fn clock_defaults_on_for_tvs_off_for_phones() {
        let clock = find("appearance.clock").map(|d| {
            (
                d.default_for(Platform::WebOs),
                d.default_for(Platform::AndroidMobile),
            )
        });
        assert_eq!(
            clock,
            Some((DefaultValue::Bool(true), DefaultValue::Bool(false)))
        );
    }

    /// Recommendations are on by default (they never leave the device), not
    /// paused, remember a year, and their rows are in the default Home.
    #[test]
    fn taste_defaults() {
        let def = |id| find(id).map(|d| d.default_for(Platform::Desktop));
        assert_eq!(def("privacy.taste"), Some(DefaultValue::Bool(true)));
        assert_eq!(def("privacy.taste_paused"), Some(DefaultValue::Bool(false)));
        assert_eq!(def("privacy.taste_keep"), Some(DefaultValue::Choice("365")));
        let rows = match def("home.rows") {
            Some(DefaultValue::List(rows)) => rows,
            _ => &[],
        };
        for r in ["taste_for_you", "taste_because", "taste_daypart"] {
            assert!(rows.contains(&r) && HOME_ROWS.contains(&r), "{r}");
        }
    }

    #[test]
    fn accent_swatches_are_valid_hex() {
        for c in ACCENT_SWATCHES {
            assert!(crate::settings::schema::is_hex_color(c), "{c}");
        }
    }

    /// Relative luminance (WCAG 2.2) of a `#RRGGBB` color.
    fn luminance(hex: &str) -> f64 {
        let part = |i: usize| {
            let v = f64::from(u8::from_str_radix(&hex[i..i + 2], 16).unwrap()) / 255.0;
            if v <= 0.04045 {
                v / 12.92
            } else {
                ((v + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * part(1) + 0.7152 * part(3) + 0.0722 * part(5)
    }

    #[test]
    fn every_accent_carries_dark_text_and_shows_on_dark_glass() {
        let contrast = |a: f64, b: f64| (a.max(b) + 0.05) / (a.min(b) + 0.05);
        for c in ACCENT_SWATCHES {
            // The text on filled buttons, `.lm-button-primary` in lumara.css.
            assert!(contrast(luminance(c), luminance("#16130D")) >= 6.0, "{c}");
        }
        let mut seen = std::collections::BTreeSet::new();
        assert!(ACCENT_SWATCHES.iter().all(|c| seen.insert(c)));
    }

    #[test]
    fn the_plugin_offers_the_same_accents() {
        // Read, not embedded: the page is GPL and this crate isn't, and the
        // public Lumara Web source comes without the plugin.
        let page = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../plugins/jellyfin/Jellyfin.Plugin.LumaraCompanion/Configuration/configPage.html"
        );
        let Ok(page) = std::fs::read_to_string(page) else {
            return;
        };
        let list = page.split("id=\"lumaraBrandAccent\"").nth(1).unwrap();
        let list = list.split("</select>").next().unwrap();
        let offered: Vec<&str> = list
            .split("value=\"")
            .skip(1)
            .filter_map(|v| v.split('"').next())
            .filter(|v| !v.is_empty())
            .collect();
        assert_eq!(offered, ACCENT_SWATCHES);
    }
}
