//! Lumara's icon set.
//!
//! One family, drawn for Lumara: 24-unit grid, 1.75 stroke, round caps and
//! joins, `currentColor`, so icons inherit text colour and focus states.
//! Filled shapes (play) are used only where an outline would read as thin
//! at 10 feet. Add new icons here, never inline in screens (CLAUDE.md §12a).

use dioxus::prelude::*;

/// Which icon to draw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// Chevron pointing left.
    Back,
    /// Chevron pointing right.
    ChevronRight,
    /// Chevron pointing up (move up in a list).
    ChevronUp,
    /// Chevron pointing down (move down in a list).
    ChevronDown,
    /// A folder (folders on the server's disk).
    Folder,
    /// Picture-in-picture: a screen with a small window in its corner.
    Pip,
    /// Play triangle.
    Play,
    /// Pause bars.
    Pause,
    /// Circular arrow anticlockwise (jump back).
    Rewind,
    /// Circular arrow clockwise (jump forward).
    Forward,
    /// Speech-bubble style subtitle box.
    Subtitles,
    /// Level meter: audio tracks.
    Audio,
    /// Speaker with sound waves: volume.
    Volume,
    /// Speaker with one wave: low volume.
    VolumeLow,
    /// Speaker with a cross: muted.
    Muted,
    /// "i" in a circle.
    Info,
    /// Four corners pointing out.
    Fullscreen,
    /// Play triangle with an end bar (next episode).
    Next,
    /// A frame with arrows pointing out to its sides (fill the screen).
    Fill,
    /// A frame with arrows pointing in from its sides (fit to the screen).
    Fit,
    /// A diagonal cross (remove, close).
    Close,
    /// A key pointing left with a cross in it (take back the last digit).
    Erase,
    /// A ribbon with a notch (bookmark).
    Bookmark,
    /// Three dots in a row (more actions).
    More,
    /// Heart outline (add to favorites).
    Heart,
    /// Filled heart (a favorite).
    HeartFilled,
    /// Tick.
    Check,
    /// Plus sign (add to...).
    Plus,
    /// Minus sign (remove from...).
    Minus,
    /// Bin (delete).
    Trash,
    /// Pencil (edit details).
    Pencil,
    /// Magnifying glass (identify / search).
    Search,
    /// Circular arrow (refresh details).
    Refresh,
    /// Crossed-out eye (hide).
    EyeOff,
    /// Shield (Spoiler Guard).
    Shield,
    /// Stacked frames (a collection).
    Stack,
    /// Lines with a play mark (a playlist).
    Playlist,
    /// An up and a down arrow (sort order).
    Sort,
    /// Three sliders (filters).
    Filter,
    /// Crossing arrows (shuffle).
    Shuffle,
    /// Dots in a grid (a letter jump / index).
    Grid,
    /// Three frames in a row (chapters).
    Chapters,
    /// A screen on a stand (live TV).
    Tv,
    /// A filled dot (record).
    Record,
    /// A page with two rings and a grid line (calendar).
    Calendar,
    /// An arrow down onto a tray (downloads).
    Download,
    /// A flag on a pole (report a problem).
    Flag,
    /// A compass (discover).
    Compass,
    /// A clock face (pending, waiting).
    Clock,
    /// A bell (notifications).
    Bell,
    /// Two stacked units (a media server).
    Server,
    /// A house (Home).
    Home,
    /// Three books, one leaning (the libraries).
    Library,
    /// A cog (settings).
    Settings,
    /// A tray that takes things in (requests).
    Inbox,
    /// A strip of film (a movie library).
    Film,
    /// Two joined notes (a music library).
    Music,
    /// A framed landscape (home videos and photos).
    Picture,
    /// A screen with an aerial (live TV).
    Antenna,
    /// A disc, half of it filled (how things look).
    Appearance,
    /// A play triangle in a ring (playback settings).
    PlayOutline,
    /// Arrows in four directions (moving around).
    Move,
    /// A keyboard (shortcuts).
    Keyboard,
    /// A person with open arms in a ring (accessibility).
    Person,
}

impl Icon {
    /// The icon's paths and how many of them (from the first) are filled.
    fn paths(self) -> (&'static [&'static str], usize) {
        match self {
            Icon::Back => (&["M14.5 5.5 8 12l6.5 6.5"], 0),
            Icon::ChevronRight => (&["M9.5 5.5 16 12l-6.5 6.5"], 0),
            Icon::ChevronUp => (&["M5.5 14.5 12 8l6.5 6.5"], 0),
            Icon::ChevronDown => (&["M5.5 9.5 12 16l6.5-6.5"], 0),
            Icon::Pip => (
                &[
                    "M20.5 11V7a2 2 0 0 0-2-2h-13a2 2 0 0 0-2 2v10a2 2 0 0 0 2 2h5",
                    "M14 14.5h6.5v5H14Z",
                ],
                0,
            ),
            Icon::Folder => (
                &[
                    "M3.5 7.5a2 2 0 0 1 2-2h3.6l2 2.2h7.4a2 2 0 0 1 2 2v7.8a2 2 0 0 1-2 2h-13a2 2 0 0 1-2-2Z",
                ],
                0,
            ),
            Icon::Play => (
                &["M8 5.6v12.8a.8.8 0 0 0 1.2.7l10-6.4a.8.8 0 0 0 0-1.4l-10-6.4A.8.8 0 0 0 8 5.6Z"],
                1,
            ),
            Icon::Pause => (&["M8.5 5.5v13", "M15.5 5.5v13"], 0),
            Icon::Rewind => (&["M4.5 12a7.5 7.5 0 1 0 2.2-5.3", "M4.5 4v3.5H8"], 0),
            Icon::Forward => (&["M19.5 12a7.5 7.5 0 1 1-2.2-5.3", "M19.5 4v3.5H16"], 0),
            Icon::Subtitles => (
                &[
                    "M4 6.5h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Z",
                    "M7 13.5h4",
                    "M13.5 13.5H17",
                    "M7 10.5h10",
                ],
                0,
            ),
            // Audio tracks: a level meter, so it can't be mistaken for the
            // speaker (volume) next to it.
            Icon::Audio => (&["M5.5 10v4", "M9.5 6.5v11", "M13.5 9v6", "M17.5 7.5v9"], 0),
            Icon::Volume => (
                &[
                    "M4 9.5h3.5L12 6v12l-4.5-3.5H4z",
                    "M15.5 9.5a3.5 3.5 0 0 1 0 5",
                    "M18 7a7 7 0 0 1 0 10",
                ],
                0,
            ),
            Icon::VolumeLow => (
                &[
                    "M4 9.5h3.5L12 6v12l-4.5-3.5H4z",
                    "M15.5 9.5a3.5 3.5 0 0 1 0 5",
                ],
                0,
            ),
            Icon::Muted => (
                &[
                    "M4 9.5h3.5L12 6v12l-4.5-3.5H4z",
                    "M15.5 9.5l5 5",
                    "M20.5 9.5l-5 5",
                ],
                0,
            ),
            Icon::Info => (
                &[
                    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z",
                    "M12 11v5.5",
                    "M12 7.75v.5",
                ],
                0,
            ),
            Icon::Fill => (
                &[
                    "M4 6.5h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Z",
                    "M6.5 12h11",
                    "M8.5 10 6.5 12l2 2",
                    "M15.5 10l2 2-2 2",
                ],
                0,
            ),
            Icon::Fit => (
                &[
                    "M4 6.5h16a1 1 0 0 1 1 1v9a1 1 0 0 1-1 1H4a1 1 0 0 1-1-1v-9a1 1 0 0 1 1-1Z",
                    "M6 12h4",
                    "M14 12h4",
                    "M8 10l2 2-2 2",
                    "M16 10l-2 2 2 2",
                ],
                0,
            ),
            Icon::Fullscreen => (&["M4 9V4h5", "M15 4h5v5", "M20 15v5h-5", "M9 20H4v-5"], 0),
            Icon::Close => (&["M6.5 6.5l11 11", "M17.5 6.5l-11 11"], 0),
            Icon::Erase => (
                &[
                    "M9 5.5h10a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2H9L3 12Z",
                    "M11.5 9.5l5 5",
                    "M16.5 9.5l-5 5",
                ],
                0,
            ),
            Icon::More => (
                &[
                    "M5.5 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8Z",
                    "M12 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8Z",
                    "M18.5 10.6a1.4 1.4 0 1 0 0 2.8 1.4 1.4 0 0 0 0-2.8Z",
                ],
                3,
            ),
            Icon::Heart => (
                &[
                    "M12 19.5s-7-4.35-7-9.6A3.9 3.9 0 0 1 12 7.6a3.9 3.9 0 0 1 7 2.3c0 5.25-7 9.6-7 9.6Z",
                ],
                0,
            ),
            Icon::HeartFilled => (
                &[
                    "M12 19.5s-7-4.35-7-9.6A3.9 3.9 0 0 1 12 7.6a3.9 3.9 0 0 1 7 2.3c0 5.25-7 9.6-7 9.6Z",
                ],
                1,
            ),
            Icon::Check => (&["M5.5 12.5l4 4 9-9"], 0),
            Icon::Plus => (&["M12 5.5v13", "M5.5 12h13"], 0),
            Icon::Minus => (&["M5.5 12h13"], 0),
            Icon::Trash => (
                &[
                    "M4.5 7h15",
                    "M9.5 7V5a1 1 0 0 1 1-1h3a1 1 0 0 1 1 1v2",
                    "M6.5 7l.9 11.6a1.5 1.5 0 0 0 1.5 1.4h6.2a1.5 1.5 0 0 0 1.5-1.4L17.5 7",
                ],
                0,
            ),
            Icon::Pencil => (
                &[
                    "M14.5 5.5l4 4",
                    "M4.5 19.5l1-4.5L15.8 4.7a1.4 1.4 0 0 1 2 0l1.5 1.5a1.4 1.4 0 0 1 0 2L9 18.5Z",
                ],
                0,
            ),
            Icon::Search => (
                &[
                    "M10.5 17a6.5 6.5 0 1 0 0-13 6.5 6.5 0 0 0 0 13Z",
                    "M15.5 15.5l4 4",
                ],
                0,
            ),
            Icon::Refresh => (&["M19 12a7 7 0 1 1-2.05-4.95", "M19 4.5V8h-3.5"], 0),
            Icon::EyeOff => (
                &[
                    "M3.5 12s3-6 8.5-6c1.6 0 3 .5 4.2 1.2",
                    "M20.5 12s-3 6-8.5 6c-1.6 0-3-.5-4.2-1.2",
                    "M4 4l16 16",
                ],
                0,
            ),
            Icon::Shield => (
                &["M12 3.5l7 2.6v5.4c0 4.4-3 7.6-7 9-4-1.4-7-4.6-7-9V6.1Z"],
                0,
            ),
            Icon::Stack => (&["M4.5 9.5h15v10h-15Z", "M6.5 6.5h11", "M8.5 3.5h7"], 0),
            Icon::Sort => (
                &[
                    "M8 19.5v-15",
                    "M4.5 8 8 4.5 11.5 8",
                    "M16 4.5v15",
                    "M12.5 16l3.5 3.5 3.5-3.5",
                ],
                0,
            ),
            Icon::Filter => (
                &[
                    // Each track stops short of its knob so the knob reads as a ring.
                    "M4.5 7h3",
                    "M10.5 7h9",
                    "M4.5 12h9",
                    "M16.5 12h3",
                    "M4.5 17h5",
                    "M12.5 17h7",
                    "M9 5.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z",
                    "M15 10.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z",
                    "M11 15.5a1.5 1.5 0 1 0 0 3 1.5 1.5 0 0 0 0-3Z",
                ],
                0,
            ),
            Icon::Shuffle => (
                &[
                    "M4.5 7.5h3c4 0 5 9 9 9h3",
                    "M4.5 16.5h3c1.6 0 2.7-1.5 3.6-3.3",
                    "M13 10.8c.9-1.8 2-3.3 3.5-3.3h3",
                    "M17 5l2.5 2.5L17 10",
                    "M17 14l2.5 2.5L17 19",
                ],
                0,
            ),
            Icon::Record => (&["M12 6.5a5.5 5.5 0 1 0 0 11 5.5 5.5 0 0 0 0-11Z"], 1),
            Icon::Tv => (&["M3.5 5.5h17v11h-17Z", "M8.5 20.5h7", "M12 16.5v4"], 0),
            Icon::Chapters => (
                &[
                    "M3.5 7h4.5v10H3.5Z",
                    "M9.75 7h4.5v10h-4.5Z",
                    "M16 7h4.5v10H16Z",
                ],
                0,
            ),
            Icon::Grid => (
                &[
                    "M5 5h4v4H5Z",
                    "M15 5h4v4h-4Z",
                    "M5 15h4v4H5Z",
                    "M15 15h4v4h-4Z",
                ],
                0,
            ),
            Icon::Playlist => (
                &[
                    "M15 14.5v5l4-2.5Z",
                    "M4.5 6.5h11",
                    "M4.5 11h11",
                    "M4.5 15.5h6",
                ],
                1,
            ),
            Icon::Bookmark => (
                &["M7 4.5h10a1 1 0 0 1 1 1v14l-6-4-6 4v-14a1 1 0 0 1 1-1Z"],
                0,
            ),
            Icon::Calendar => (
                &[
                    "M5 6h14a1 1 0 0 1 1 1v12a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1Z",
                    "M4 10.5h16",
                    "M8.5 4v4",
                    "M15.5 4v4",
                ],
                0,
            ),
            Icon::Download => (&["M12 4v10.5", "M7.5 10.5 12 15l4.5-4.5", "M5 19.5h14"], 0),
            Icon::Flag => (&["M6 20.5V4.5", "M6 5h11l-2 3.75L17 12.5H6"], 0),
            Icon::Compass => (
                &[
                    "M15.5 8.5l-2 5-5 2 2-5Z",
                    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z",
                ],
                1,
            ),
            Icon::Home => (
                &[
                    "M4 11.2 12 4.2l8 7",
                    "M6.2 9.6v9.9h11.6V9.6",
                    "M10 19.5v-5h4v5",
                ],
                0,
            ),
            Icon::Library => (
                &[
                    "M4 4.5h4.2v15H4Z",
                    "M8.2 7.5h4.2v12H8.2Z",
                    "M14.6 7.9l3.7-1 3.1 11.6-3.7 1Z",
                ],
                0,
            ),
            // Eight teeth around a hub, computed rather than drawn by hand.
            Icon::Settings => (
                &[
                    "M10.05 5.69L10.30 3.16L13.70 3.16L13.95 5.69L15.08 6.16L17.05 4.55L19.45 6.95L17.84 8.92L18.31 10.05L20.84 10.30L20.84 13.70L18.31 13.95L17.84 15.08L19.45 17.05L17.05 19.45L15.08 17.84L13.95 18.31L13.70 20.84L10.30 20.84L10.05 18.31L8.92 17.84L6.95 19.45L4.55 17.05L6.16 15.08L5.69 13.95L3.16 13.70L3.16 10.30L5.69 10.05L6.16 8.92L4.55 6.95L6.95 4.55L8.92 6.16Z",
                    "M12 14.8a2.8 2.8 0 1 0 0-5.6 2.8 2.8 0 0 0 0 5.6Z",
                ],
                0,
            ),
            Icon::Inbox => (
                &[
                    "M4 13.2 6.8 5h10.4L20 13.2v4.8a1.5 1.5 0 0 1-1.5 1.5h-13A1.5 1.5 0 0 1 4 18Z",
                    "M4 13.2h4.4l1.4 2.6h4.4l1.4-2.6H20",
                ],
                0,
            ),
            Icon::Film => (
                &[
                    "M4 5h16v14H4Z",
                    "M8 5v14",
                    "M16 5v14",
                    "M4 9.7h4",
                    "M4 14.3h4",
                    "M16 9.7h4",
                    "M16 14.3h4",
                ],
                0,
            ),
            Icon::Music => (
                &[
                    "M9 17.5V6.2l10-2v11.3",
                    "M6.5 20a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5Z",
                    "M16.5 18a2.5 2.5 0 1 0 0-5 2.5 2.5 0 0 0 0 5Z",
                ],
                0,
            ),
            Icon::Picture => (
                &[
                    "M4 5h16v14H4Z",
                    "M4 16l4.6-4.4 3.8 3.4 2.6-2.2 5 4",
                    "M15.5 9.2h.01",
                ],
                0,
            ),
            Icon::Antenna => (&["M3.5 8.5h17v11h-17Z", "M8 4l4 4.5L16 4"], 0),
            Icon::Clock => (
                &["M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z", "M12 7.5V12l3 2"],
                0,
            ),
            Icon::Bell => (
                &[
                    "M6 10a6 6 0 0 1 12 0c0 4.5 1.5 6 2 7H4c.5-1 2-2.5 2-7Z",
                    "M10 20a2 2 0 0 0 4 0",
                ],
                0,
            ),
            Icon::Server => (
                &[
                    "M5.8 4h12.4A1.8 1.8 0 0 1 20 5.8v2.9a1.8 1.8 0 0 1-1.8 1.8H5.8A1.8 1.8 0 0 1 4 8.7V5.8A1.8 1.8 0 0 1 5.8 4Z",
                    "M5.8 13.5h12.4a1.8 1.8 0 0 1 1.8 1.8v2.9a1.8 1.8 0 0 1-1.8 1.8H5.8A1.8 1.8 0 0 1 4 18.2v-2.9a1.8 1.8 0 0 1 1.8-1.8Z",
                    "M7.5 7.25h.01",
                    "M7.5 16.75h.01",
                ],
                0,
            ),
            Icon::Appearance => (
                &[
                    "M12 3a9 9 0 0 1 0 18Z",
                    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z",
                ],
                1,
            ),
            Icon::PlayOutline => (
                &[
                    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z",
                    "M10.2 8.8v6.4l5-3.2Z",
                ],
                0,
            ),
            Icon::Move => (
                &[
                    "M12 3.5v17",
                    "M3.5 12h17",
                    "M9.5 6 12 3.5 14.5 6",
                    "M9.5 18l2.5 2.5 2.5-2.5",
                    "M6 9.5 3.5 12 6 14.5",
                    "M18 9.5l2.5 2.5-2.5 2.5",
                ],
                0,
            ),
            Icon::Keyboard => (
                &[
                    "M4.5 6.5h15a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 16V8a1.5 1.5 0 0 1 1.5-1.5Z",
                    "M7 10h.01",
                    "M10.3 10h.01",
                    "M13.7 10h.01",
                    "M17 10h.01",
                    "M8.5 14h7",
                ],
                0,
            ),
            Icon::Person => (
                &[
                    "M12 21a9 9 0 1 0 0-18 9 9 0 0 0 0 18Z",
                    "M12 7.4h.01",
                    "M8 10.2l4 .9 4-.9",
                    "M12 11.1v2.4l-2 3.6",
                    "M12 13.5l2 3.6",
                ],
                0,
            ),
            Icon::Next => (
                &[
                    "M6 5.6v12.8a.8.8 0 0 0 1.2.7l9-6.4a.8.8 0 0 0 0-1.4l-9-6.4A.8.8 0 0 0 6 5.6Z",
                    "M18.5 5.5v13",
                ],
                1,
            ),
        }
    }
}

/// An icon at the current font size (1em square).
#[component]
pub fn IconView(icon: Icon, #[props(default)] label: Option<String>) -> Element {
    let (paths, filled) = icon.paths();
    let hidden = if label.is_none() { "true" } else { "false" };
    rsx! {
        svg {
            class: "lm-icon",
            view_box: "0 0 24 24",
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.75",
            stroke_linecap: "round",
            stroke_linejoin: "round",
            "aria-hidden": hidden,
            role: if label.is_some() { "img" } else { "presentation" },
            if let Some(l) = label.as_ref() { title { "{l}" } }
            for (i, d) in paths.iter().enumerate() {
                path {
                    key: "{i}",
                    d: "{d}",
                    // Only the first `filled` paths are filled (Next's bar stays a stroke).
                    fill: if i < filled { "currentColor" } else { "none" },
                }
            }
        }
    }
}
