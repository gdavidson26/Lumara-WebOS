//! Subheadings inside a settings section.
//!
//! A section with twenty settings in one flat list takes a remote a long time
//! to get through and gives the eye nothing to hold on to. A longer section is
//! therefore split into a few named groups, in the order people look for
//! things. Short sections have none.
//!
//! The order here is the order on screen; the registry's own order only
//! matters where a section has no groups. A test keeps the two in step: every
//! setting of a grouped section is in exactly one group.

use super::{Section, SettingDef};

/// A few settings that belong together, under one subheading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Group {
    /// i18n key of the subheading.
    pub label_key: &'static str,
    /// The settings under it, in on-screen order.
    pub settings: &'static [&'static str],
}

const APPEARANCE: &[Group] = &[
    Group {
        label_key: "settings.group.colors",
        settings: &[
            "appearance.theme",
            "appearance.accent",
            "appearance.glass_intensity",
            "appearance.glass_tier",
            "appearance.backdrops",
        ],
    },
    Group {
        label_key: "settings.group.layout",
        settings: &[
            "appearance.text_size",
            "appearance.density",
            "appearance.clock",
            "appearance.clock_format",
        ],
    },
    Group {
        label_key: "settings.group.motion",
        settings: &["appearance.motion", "appearance.image_quality"],
    },
];

/// The list of rows comes last: it's as long as everything above it together.
const HOME: &[Group] = &[
    Group {
        label_key: "settings.group.start",
        settings: &["home.ask_profile"],
    },
    Group {
        label_key: "settings.group.banner",
        settings: &[
            "home.hero",
            "home.hero_count",
            "home.hero_mix",
            "home.hero_interval",
        ],
    },
    Group {
        label_key: "settings.group.posters",
        settings: &["home.card_style", "home.card_titles", "home.episode_art"],
    },
    Group {
        label_key: "settings.group.tags",
        settings: &[
            "home.tag_quality",
            "home.tag_hdr",
            "home.tag_rating",
            "home.tag_audio",
            "home.tag_position",
        ],
    },
    Group {
        label_key: "settings.group.rows",
        settings: &["home.play_at_once", "home.combine_resume", "home.rows"],
    },
];

const PLAYBACK: &[Group] = &[
    Group {
        label_key: "settings.group.picture",
        settings: &[
            "playback.max_bitrate",
            "playback.never_transcode_video",
            "playback.hdr_on_sdr",
            "playback.picture_fit",
            "playback.start_fullscreen",
        ],
    },
    Group {
        label_key: "settings.group.sound",
        settings: &[
            "playback.audio_language",
            "playback.prefer_direct_audio",
            "playback.audio_channels",
            "playback.volume",
        ],
    },
    Group {
        label_key: "settings.group.watching",
        settings: &[
            "playback.seek_step",
            "playback.seek_back",
            "playback.left_right",
            "playback.resume_rewind",
            "playback.controls_hide",
            "playback.rating_at_start",
            "playback.format_badges",
            "playback.pause_screen",
        ],
    },
    Group {
        label_key: "settings.group.skipping",
        settings: &[
            "playback.skip_segments",
            "playback.skip_recaps",
            "playback.skip_credits",
        ],
    },
    Group {
        label_key: "settings.group.next",
        settings: &[
            "playback.autoplay_next",
            "playback.up_next_at",
            "playback.still_watching",
        ],
    },
];

const SUBTITLES: &[Group] = &[
    Group {
        label_key: "settings.group.when",
        settings: &["playback.subtitle_mode", "playback.subtitle_language"],
    },
    Group {
        label_key: "settings.group.look",
        settings: &[
            "playback.subtitle_size",
            "playback.subtitle_font",
            "playback.subtitle_color",
            "playback.subtitle_background",
            "playback.styled_subtitles",
            // Last, because the preview is drawn right under it.
            "playback.subtitle_position",
        ],
    },
    Group {
        label_key: "settings.group.over_hdr",
        settings: &[
            "playback.subtitle_hdr_brightness",
            "playback.subtitle_hdr_color",
            "playback.subtitle_hdr_background",
        ],
    },
    Group {
        label_key: "settings.group.second_subtitles",
        settings: &[
            "playback.second_subtitle",
            "playback.second_subtitle_position",
        ],
    },
];

const TV: &[Group] = &[
    Group {
        label_key: "settings.group.screen",
        settings: &["tv.screen_edge"],
    },
    Group {
        label_key: "settings.group.away",
        settings: &["tv.screensaver", "playback.continue_on_return"],
    },
    Group {
        label_key: "settings.group.remote",
        settings: &[
            "tv.key_repeat",
            "tv.pointer_rows",
            "tv.key_red",
            "tv.key_green",
            "tv.key_yellow",
            "tv.key_blue",
        ],
    },
    Group {
        label_key: "settings.group.trouble",
        settings: &["tv.dts", "tv.converted_player", "tv.converted_format"],
    },
];

const NAVIGATION: &[Group] = &[
    Group {
        label_key: "settings.group.moving",
        settings: &[
            "navigation.remember_position",
            "navigation.wrap_rows",
            "navigation.keyboard_shortcuts",
        ],
    },
    Group {
        label_key: "settings.group.bar",
        settings: &["navigation.bar_names", "navigation.places"],
    },
];

/// The groups of `section`, in on-screen order; empty for a short section.
pub fn groups(section: Section) -> &'static [Group] {
    match section {
        Section::Appearance => APPEARANCE,
        Section::Home => HOME,
        Section::Playback => PLAYBACK,
        Section::Subtitles => SUBTITLES,
        Section::Tv => TV,
        Section::Navigation => NAVIGATION,
        Section::Shortcuts
        | Section::Requests
        | Section::Notifications
        | Section::Privacy
        | Section::Accessibility
        | Section::About => &[],
    }
}

/// `defs` (one section's visible settings) under their subheadings. Groups this
/// device has nothing for are left out; a section without groups comes back as
/// one part without a heading.
pub fn grouped(
    section: Section,
    defs: &[&'static SettingDef],
) -> Vec<(Option<&'static str>, Vec<&'static SettingDef>)> {
    let groups = groups(section);
    if groups.is_empty() {
        return vec![(None, defs.to_vec())];
    }
    groups
        .iter()
        .filter_map(|g| {
            let of: Vec<_> = g
                .settings
                .iter()
                .filter_map(|id| defs.iter().copied().find(|d| d.id == *id))
                .collect();
            (!of.is_empty()).then_some((Some(g.label_key), of))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::{all, find};
    use super::*;

    #[test]
    fn every_setting_of_a_grouped_section_is_in_one_group() {
        for section in Section::ALL {
            let listed: Vec<&str> = groups(section)
                .iter()
                .flat_map(|g| g.settings.iter().copied())
                .collect();
            if listed.is_empty() {
                continue;
            }
            for d in all().iter().filter(|d| d.section == section) {
                let n = listed.iter().filter(|l| **l == d.id).count();
                assert_eq!(n, 1, "{} is in {n} groups of {section:?}", d.id);
            }
            for id in listed {
                let section_of = find(id).map(|d| d.section);
                assert_eq!(section_of, Some(section), "{id}");
            }
        }
    }

    #[test]
    fn groups_with_nothing_to_show_are_left_out() {
        let theme: Vec<_> = find("appearance.theme").into_iter().collect();
        let parts = grouped(Section::Appearance, &theme);
        assert_eq!(parts.len(), 1);
        assert_eq!(parts[0].0, Some("settings.group.colors"));
        // A short section keeps the registry's order, without a heading.
        let updates: Vec<_> = find("notifications.updates").into_iter().collect();
        // Compared by id: a definition as a whole has no equality.
        let ids = |defs: &[&SettingDef]| defs.iter().map(|d| d.id).collect::<Vec<_>>();
        let whole = grouped(Section::Notifications, &updates);
        assert_eq!(whole.len(), 1);
        assert_eq!(whole[0].0, None);
        assert_eq!(ids(&whole[0].1), ids(&updates));
    }
}
