//! Media building blocks: artwork, cards, and the screen backdrop.
//!
//! Every screen that shows a title uses these, so cards look and behave the
//! same everywhere (CLAUDE.md §12).

use dioxus::prelude::*;
use lumara_core::model::{ImageRef, ItemKind, Library, MediaItem};
use lumara_core::server::ImageSize;

use crate::app::Route;
use crate::artwork::{Screen, placeholder_data_url, request_width};
use crate::components::CardStyle;
use crate::focus::Focusable;
use crate::i18n::t;
use crate::icons::{Icon, IconView};
use crate::look::{PosterTags, look};
use crate::pictures::{Place, takes_turns, use_place};
use crate::session::Connection;
use crate::state::{AppState, use_app};

/// The image behind the whole screen. Cards set it when focused, so the room
/// takes on the colours of whatever you're looking at.
#[derive(Clone, Copy)]
pub struct Backdrop {
    /// Current backdrop image URL.
    pub url: Signal<Option<String>>,
}

/// Returns the backdrop handle from context.
pub fn use_backdrop() -> Backdrop {
    use_context::<Backdrop>()
}

/// Builds an image URL sized for an element `width_rem` wide.
///
/// Reads context directly (not a hook), so it's safe to call in loops.
pub fn sized_url(image: &ImageRef, width_rem: f64) -> Option<String> {
    let server = consume_context::<Connection>().server()?;
    let look = look();
    let look = look.read();
    let width = request_width(width_rem, Screen::current(), look.appearance.text_scale);
    let size = quality_size(width, 90, &look.appearance.image_quality);
    Some(server.image_url(image, size))
}

/// URL for art drawn across the whole screen (hero and title backdrops),
/// sized to the viewport times the pixel ratio (see
/// [`crate::artwork::full_width_request`]).
pub fn full_width_url(image: &ImageRef) -> Option<String> {
    let conn = consume_context::<Connection>();
    let app = consume_context::<AppState>();
    let server = conn.server()?;
    let quality = look().read().appearance.image_quality.clone();
    // The drift animation (`lm-drift` in the stylesheet) enlarges it a little.
    let drifts = app.motion_tier() >= crate::motion::MotionTier::Cinematic;
    let zoom = if drifts { 1.1 } else { 1.0 };
    let width = crate::artwork::full_width_request(Screen::current(), zoom);
    Some(server.image_url(image, quality_size(width, 90, &quality)))
}

/// Applies the image quality setting to a request.
///
/// - Automatic: exactly the drawn size at the given quality.
/// - Data saver: 60% of the size, quality 70 (about a third of the bytes).
/// - High: 25% larger, quality 95, for sharp art on very close screens.
/// - Original: the server's full-size image (the server never upscales).
pub fn quality_size(width: u32, quality: u8, setting: &str) -> ImageSize {
    match setting {
        "saver" => ImageSize {
            width: (width as f64 * 0.6).round() as u32,
            quality: 70,
        },
        "high" => ImageSize {
            width: (width as f64 * 1.25).round() as u32,
            quality: 95,
        },
        "original" => ImageSize {
            width: 7680,
            quality: 100,
        },
        _ => ImageSize { width, quality },
    }
}

/// How long one screen backdrop takes to turn into the next. Keep in step with
/// `.lm-backdrop-image` in the stylesheet.
const BACKDROP_FADE: std::time::Duration = std::time::Duration::from_millis(900);

/// How long the selection has to stay on a title before the screen takes on
/// its colors.
const BACKDROP_REST: std::time::Duration = std::time::Duration::from_millis(450);

/// Draws the picture behind the whole screen and fades from one to the next.
///
/// The old picture stays until the new one has arrived, and then they swap
/// together. Dropping the old one at once (as this used to) showed as a dark
/// flash on every change of the Home banner.
#[component]
pub fn ScreenBackdrop(url: Option<String>) -> Element {
    let app = use_app();
    // At most two: the one on show and the one on its way in.
    let mut layers = use_signal(Vec::<String>::new);
    let mut shown = use_signal(|| None::<String>);
    let arrived = move |u: String| {
        spawn(async move {
            // The browser has to draw it once while it's invisible, or there
            // is nothing to fade from.
            crate::time::sleep(std::time::Duration::from_millis(50)).await;
            if layers.peek().last() != Some(&u) {
                return;
            }
            shown.set(Some(u.clone()));
            crate::time::sleep(BACKDROP_FADE).await;
            if shown.peek().as_ref() == Some(&u) {
                // Whatever is older than the picture on show has faded out.
                let at = layers.peek().iter().position(|l| *l == u).unwrap_or(0);
                if at > 0 {
                    layers.write().drain(..at);
                }
            }
        });
    };
    // What the screen asks for, once it has stayed the same for a moment.
    // Fading the whole screen for every poster passed on the way took a third
    // of a 2020 LG's frames while the page scrolled, and fetched pictures
    // nobody stopped to look at.
    let mut settled = use_signal(|| None::<String>);
    let mut asked = use_signal(|| 0u32);
    use_effect(use_reactive!(|url| {
        let turn = asked.peek().wrapping_add(1);
        asked.set(turn);
        // Nothing to keep on show, or nothing to wait for.
        if url.is_none() || settled.peek().is_none() {
            if *settled.peek() != url {
                settled.set(url);
            }
            return;
        }
        spawn(async move {
            crate::time::sleep(BACKDROP_REST).await;
            if *asked.peek() == turn && *settled.peek() != url {
                settled.set(url);
            }
        });
    }));
    use_effect(move || {
        let old = shown.peek().clone();
        match settled.read().clone() {
            Some(u) => {
                // Back to the picture that was just leaving: it's loaded
                // already, so no load event will bring it in.
                let leaving = old.as_ref() != Some(&u) && layers.peek().contains(&u);
                let mut keep: Vec<String> = old.into_iter().filter(|o| *o != u).collect();
                keep.push(u.clone());
                if *layers.peek() != keep {
                    layers.set(keep);
                }
                if leaving {
                    arrived(u);
                }
            }
            None => {
                layers.set(Vec::new());
                shown.set(None);
            }
        }
    });
    // A TV gets it dimmed already: laying a half-transparent picture the size of
    // the screen over the page cost a 2020 LG a quarter of its frames.
    let brand = if app.form() == crate::form::FormFactor::Tv {
        crate::brand::page_plate()
    } else {
        crate::brand::splash_plate()
    };
    rsx! {
        div { class: "lm-backdrop",
            // Pages without artwork of their own carry the shapes of the
            // splash in their corners (Dark theme; hidden by the stylesheet
            // elsewhere).
            // Always in the page, so it can fade in and out.
            img { class: "lm-backdrop-brand", "data-shown": "{url.is_none()}", src: brand, alt: "", "aria-hidden": "true", draggable: "false" }
            for u in layers() {
                img {
                    key: "{u}",
                    class: "lm-backdrop-image",
                    "data-shown": "{shown.read().as_ref() == Some(&u)}",
                    src: "{u}",
                    alt: "",
                    "aria-hidden": "true",
                    draggable: "false",
                    decoding: "async",
                    onload: {
                        let u = u.clone();
                        move |_| arrived(u.clone())
                    },
                }
            }
        }
    }
}

/// A screen backdrop the server can't blur (Discover's pictures come from
/// TMDB): only where the device blurs it itself. Left sharp, it looks like a
/// second, shifted copy of the picture in front of it.
pub fn device_blurred(url: Option<String>) -> Option<String> {
    let live_blur = look().read().appearance.tier == crate::theme::GlassTier::A;
    url.filter(|_| live_blur)
}

/// Backdrop URL for an item: crisp on glass tier A (live blur does the rest),
/// server-blurred on tier B so 2020 TVs don't have to blur in the browser.
pub fn backdrop_url(item: &MediaItem) -> Option<String> {
    let server = consume_context::<Connection>().server()?;
    let image = item.backdrop.as_ref().or(item.thumb.as_ref())?;
    let look = look();
    let look = look.read();
    Some(match look.appearance.tier {
        crate::theme::GlassTier::A => server.image_url(
            image,
            quality_size(
                request_width(80.0, Screen::current(), 1.0).min(1920),
                80,
                &look.appearance.image_quality,
            ),
        ),
        _ => server.blurred_image_url(
            image,
            ImageSize {
                width: 640,
                quality: 60,
            },
            30,
        ),
    })
}

/// Whether Spoiler Guard covers `item`: an episode not yet watched, in a
/// show the viewer guarded. Reads the Companion list, so callers re-render
/// when it changes.
pub fn spoiler_guarded(item: &MediaItem) -> bool {
    if item.kind != ItemKind::Episode || item.user.played {
        return false;
    }
    let Some(ep) = item.episode.as_ref() else {
        return false;
    };
    consume_context::<crate::companion::Companion>().is_guarded(&ep.series_id)
}

/// A heavily blurred, small copy of an image from the server, for spoilers.
/// Small and low quality on purpose: after a blur of 40 nothing more shows.
pub fn guarded_url(image: &ImageRef) -> Option<String> {
    let server = consume_context::<Connection>().server()?;
    Some(server.blurred_image_url(
        image,
        ImageSize {
            width: 320,
            quality: 50,
        },
        40,
    ))
}

/// How long a picture that's off screen waits before it's fetched anyway, on
/// engines without lazy images. Long enough for everything on screen to go
/// first, short enough to be ready when someone scrolls there.
const OFFSCREEN_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// When a picture may be fetched and its blurred placeholder drawn.
#[derive(Clone, Copy, PartialEq)]
enum Turn {
    /// Off screen, as far as anyone knows.
    Waiting,
    /// Off screen, but the ones on screen have had their time. No placeholder:
    /// drawing one takes a 2020 TV about 20 ms, and the picture itself will be
    /// there when someone scrolls to it.
    Fetch,
    /// On screen, or on an engine that sorts this out itself.
    Show,
}

/// Whose turn it is.
///
/// Home has 40 or more pictures, most of them off screen, and the server sends
/// about six at a time. A 2020 LG TV asked for all of them at once, so the big
/// banner stayed blurred for over seven seconds behind posters nobody could
/// see. Newer engines sort this out themselves (`loading="lazy"`).
///
/// `queued` is set when the picture also has to wait its turn for one of the
/// browser's few connections ([`crate::pictures`]). Then Lumara decides on
/// every engine, since the browser's own lazy loading can't be put in order.
fn use_picture_turn(queued: bool) -> PictureTurn {
    let app = use_context::<AppState>();
    let place = use_place();
    let lazy = use_hook(|| {
        let device = app.device.peek();
        device.engine.as_ref().is_none_or(|e| e.has_lazy_images())
    });
    let turn = use_signal(|| {
        if lazy && !queued {
            Turn::Show
        } else {
            Turn::Waiting
        }
    });
    let picture = PictureTurn {
        turn,
        place: queued.then_some(place),
        lazy,
    };
    use_hook(move || {
        if !lazy {
            spawn(async move {
                crate::time::sleep(OFFSCREEN_WAIT).await;
                picture.fetch();
            });
        }
    });
    picture
}

/// What [`use_picture_turn`] decided, and how to move it on.
#[derive(Clone, Copy)]
struct PictureTurn {
    turn: Signal<Turn>,
    /// Its place in the download queue; none when it needn't queue.
    place: Option<Place>,
    /// The engine can say when a picture comes near the screen.
    lazy: bool,
}

impl PictureTurn {
    /// The slot is on screen.
    fn show(mut self) {
        if *self.turn.peek() != Turn::Show {
            self.turn.set(Turn::Show);
        }
        if let Some(place) = self.place {
            place.ask(true);
        }
    }

    /// The slot was scrolled off the screen before its picture came.
    fn hide(self) {
        if *self.turn.peek() == Turn::Show
            && let Some(place) = self.place
        {
            place.off_screen();
        }
    }

    /// The slot isn't on screen, but its picture may be fetched after the ones
    /// that are.
    fn fetch(mut self) {
        if *self.turn.peek() == Turn::Waiting {
            self.turn.set(Turn::Fetch);
            if let Some(place) = self.place {
                place.ask(false);
            }
        }
    }

    /// The picture is in, or failed: the next one may go.
    fn done(self) {
        if let Some(place) = self.place {
            place.done();
        }
    }

    /// Whether the `<img>` belongs on the page. Subscribes the caller.
    fn may_load(self) -> bool {
        (self.turn)() != Turn::Waiting && self.place.is_none_or(Place::may_start)
    }

    /// The empty slot is on the page: where the engine can tell, fetches the
    /// picture once the slot comes near the screen.
    fn watch(self, slot: &MountedEvent) {
        #[cfg(target_arch = "wasm32")]
        if self.lazy
            && let Some(el) = slot.data().downcast::<web_sys::Element>().cloned()
        {
            spawn(async move {
                lumara_platform::pictures::near(el).await;
                self.fetch();
            });
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = (slot, self.lazy);
    }
}

/// Stops a picture's download when its component goes. Returns the handler
/// that takes note of the `<img>`.
fn use_stop_on_leave() -> impl FnMut(MountedEvent) + Copy {
    #[cfg(target_arch = "wasm32")]
    let mut img = use_hook(|| CopyValue::new(None::<web_sys::Element>));
    #[cfg(target_arch = "wasm32")]
    use_drop(move || {
        if let Some(el) = img.read().as_ref() {
            lumara_platform::pictures::stop(el);
        }
    });
    move |e: MountedEvent| {
        #[cfg(target_arch = "wasm32")]
        img.set(e.data().downcast::<web_sys::Element>().cloned());
        #[cfg(not(target_arch = "wasm32"))]
        let _ = e;
    }
}

/// An image with a BlurHash placeholder that fades to the real thing.
#[component]
pub fn Artwork(
    src: Option<String>,
    blurhash: Option<String>,
    /// Width / height of the slot, used to decode the placeholder.
    aspect: f64,
    #[props(default)] alt: String,
    #[props(default)] class: String,
    /// Drawn in the slot when there's no image (or it fails to load): the
    /// title on a card, initials for a person. Hidden from screen readers,
    /// which hear the name from the card itself.
    #[props(default)]
    fallback: String,
    /// Called once the picture is in (or has failed), for callers that wait
    /// for it before showing the slot.
    #[props(default)]
    onready: Option<EventHandler<()>>,
) -> Element {
    // Callers key cards by item id, so a new image always means a fresh component.
    let mut loaded = use_signal(|| false);
    let mut failed = use_signal(|| false);
    let turn = use_picture_turn(src.as_deref().is_some_and(takes_turns));
    let keep_img = use_stop_on_leave();
    // Without a picture to wait for, there's nothing to tell whether it's seen.
    let seen = src.is_none() || (turn.turn)() == Turn::Show;
    let placeholder = blurhash
        .as_deref()
        .filter(|_| seen)
        .and_then(|h| placeholder_data_url(h, aspect));
    let style = placeholder
        .map(|p| format!("background-image: url({p});"))
        .unwrap_or_default();
    rsx! {
        div { class: "lm-art {class}", style: "{style}", "data-loaded": "{loaded()}",
            if src.is_some() && !turn.may_load() {
                // Fills the slot, so it reports when the slot comes into view.
                div {
                    class: "lm-art-wait",
                    onmounted: move |e: MountedEvent| turn.watch(&e),
                    onvisible: move |e: VisibleEvent| {
                        if e.is_intersecting().unwrap_or(true) {
                            turn.show();
                        } else {
                            turn.hide();
                        }
                    },
                }
            } else if let Some(src) = src.filter(|_| !failed()) {
                img {
                    src: "{src}",
                    alt: "{alt}",
                    // One that waited its turn has nothing left to wait for.
                    loading: if turn.place.is_some() { "eager" } else { "lazy" },
                    decoding: "async",
                    draggable: "false",
                    onmounted: keep_img,
                    onload: move |_| {
                        turn.done();
                        loaded.set(true);
                        if let Some(f) = onready { f.call(()); }
                    },
                    onerror: move |_| {
                        turn.done();
                        failed.set(true);
                        if let Some(f) = onready { f.call(()); }
                    },
                }
            } else if !fallback.is_empty() {
                span { class: "lm-art-fallback", "aria-hidden": "true", "{fallback}" }
            }
        }
    }
}

/// Up to two initials for a person or name without a picture ("Jonah Reyes"
/// gives "JR", "Cher" gives "C").
pub fn initials(name: &str) -> String {
    name.split_whitespace()
        .filter_map(|w| w.chars().find(|c| c.is_alphanumeric()))
        .take(2)
        .flat_map(char::to_uppercase)
        .collect()
}

/// "4K", "1080p", "720p" or "SD" for a picture size. Width wins: a 2.39:1
/// film at 1920x804 is still 1080p.
pub fn quality_label(width: u32, height: u32) -> Option<&'static str> {
    if width >= 3200 || height >= 1800 {
        Some("4K")
    } else if width >= 1800 || height >= 1000 {
        Some("1080p")
    } else if width >= 1200 || height >= 700 {
        Some("720p")
    } else if width > 0 {
        Some("SD")
    } else {
        None
    }
}

/// "Dolby Vision", "HDR10+", "HDR10" or "HLG" from an item's video stream, if known.
pub fn range_label(item: &MediaItem) -> Option<&'static str> {
    use lumara_core::playback::{StreamKind, VideoRange};
    item.streams
        .iter()
        .find(|s| s.kind == StreamKind::Video)
        .map(|s| s.range)
        .filter(|r| *r != VideoRange::Sdr)
        .map(VideoRange::name)
}

/// Short audio tag for a poster: Atmos, DTS:X or TrueHD when the main track
/// has them, else 7.1 or 5.1; nothing for stereo. Needs the item's streams
/// (rows ask for them while the HDR or audio tag is on).
pub fn audio_tag(item: &MediaItem) -> Option<&'static str> {
    use lumara_core::playback::StreamKind;
    let audio: Vec<_> = item
        .streams
        .iter()
        .filter(|s| s.kind == StreamKind::Audio)
        .collect();
    let a = audio.iter().find(|s| s.is_default).or(audio.first())?;
    let profile = a.profile.as_deref().unwrap_or("").to_ascii_lowercase();
    if profile.contains("atmos") {
        return Some("Atmos");
    }
    match (a.codec.as_str(), a.channels) {
        ("dts", _) if profile.contains("x") && !profile.contains("ma") => Some("DTS:X"),
        ("truehd", _) => Some("TrueHD"),
        (_, Some(8)) => Some("7.1"),
        (_, Some(6)) => Some("5.1"),
        _ => None,
    }
}

/// The picture quality tag, the one that carries the accent color.
fn quality_tag(item: &MediaItem, wanted: PosterTags) -> Option<&'static str> {
    if !wanted.quality {
        return None;
    }
    quality_label(item.width?, item.height?)
}

/// The corner tags on a poster, per the Home screen settings.
fn poster_tags(item: &MediaItem, wanted: PosterTags) -> Vec<String> {
    let mut tags: Vec<String> = quality_tag(item, wanted)
        .map(str::to_string)
        .into_iter()
        .collect();
    if wanted.hdr
        && let Some(r) = range_label(item)
    {
        tags.push(if r == "Dolby Vision" {
            "DV".to_string()
        } else {
            r.to_string()
        });
    }
    if wanted.audio
        && let Some(a) = audio_tag(item)
    {
        tags.push(a.to_string());
    }
    if wanted.rating
        && let Some(r) = item.community_rating.filter(|r| *r > 0.0)
    {
        tags.push(format!("\u{2605} {}", crate::i18n::decimal(r.into(), 1, 1)));
    }
    tags
}

/// The widest a card of each style is drawn, in rem: grids stretch theirs to
/// fill the screen (9.4 and 17.3 on a TV; see `.lm-grid-cell` in the stylesheet).
fn card_width(style: CardStyle) -> f64 {
    match style {
        CardStyle::Poster => 9.5,
        CardStyle::Landscape => 17.5,
        CardStyle::Compact => 6.5,
    }
}

/// Picks the image a card should show for its style. `show_art`: the
/// viewer prefers the show's artwork to episode stills (`home.episode_art`).
pub(crate) fn card_image(
    item: &MediaItem,
    style: CardStyle,
    show_art: bool,
) -> (Option<&ImageRef>, f64) {
    match style {
        // The show's wide art: the thumb or backdrop the episode borrows
        // from its series (images owned by another item), else its own.
        CardStyle::Landscape if item.kind == ItemKind::Episode && show_art => (
            item.thumb
                .as_ref()
                .filter(|i| i.item_id != item.id)
                .or(item.backdrop.as_ref().filter(|i| i.item_id != item.id))
                .or(item.thumb.as_ref())
                .or(item.primary.as_ref()),
            16.0 / 9.0,
        ),
        // An episode's own still (its Primary image) beats the thumb it
        // borrows from its series, or every episode would look the same.
        CardStyle::Landscape if item.kind == ItemKind::Episode => (
            item.thumb
                .as_ref()
                .filter(|i| i.item_id == item.id)
                .or(item.primary.as_ref())
                .or(item.thumb.as_ref())
                .or(item.backdrop.as_ref()),
            16.0 / 9.0,
        ),
        CardStyle::Landscape => (
            item.thumb
                .as_ref()
                .or(item.backdrop.as_ref())
                .or(item.primary.as_ref()),
            16.0 / 9.0,
        ),
        _ => {
            // Episodes show their series poster in poster rows.
            let poster = if item.kind == ItemKind::Episode {
                item.series_primary.as_ref().or(item.primary.as_ref())
            } else {
                item.primary.as_ref()
            };
            // Album covers and artist photos are square.
            let aspect = if is_music(item.kind) { 1.0 } else { 2.0 / 3.0 };
            (poster, aspect)
        }
    }
}

/// Albums, artists and tracks: square artwork, artist names under titles.
pub fn is_music(kind: ItemKind) -> bool {
    matches!(kind, ItemKind::Album | ItemKind::Artist | ItemKind::Track)
}

/// The artists of an album or track, joined for display.
pub fn artist_names(item: &MediaItem) -> String {
    item.music
        .as_ref()
        .map(|m| {
            m.artists
                .iter()
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ")
        })
        .unwrap_or_default()
}

/// Secondary line under a card title.
fn subtitle(item: &MediaItem) -> String {
    if matches!(item.kind, ItemKind::Album | ItemKind::Track) {
        let artists = artist_names(item);
        return match (artists.is_empty(), item.year) {
            (false, Some(y)) if item.kind == ItemKind::Album => format!("{artists} \u{00b7} {y}"),
            (false, _) => artists,
            (true, Some(y)) => y.to_string(),
            (true, None) => String::new(),
        };
    }
    match (&item.episode, item.year) {
        (Some(e), _) => match (e.season, e.episode) {
            (Some(s), Some(n)) => format!("{} · S{s} E{n}", e.series_name),
            _ => e.series_name.clone(),
        },
        (None, Some(y)) => y.to_string(),
        _ => String::new(),
    }
}

/// A focusable media card. OK opens the details page; focusing it sets the
/// screen backdrop.
#[component]
pub fn MediaCard(
    item: MediaItem,
    style: CardStyle,
    group: String,
    #[props(default)] focus_id: Option<String>,
    /// Extra work when the card gains focus (e.g. a grid loading its next page).
    #[props(default)]
    onfocused: Option<EventHandler<()>>,
    /// Replaces the second line (e.g. "Bookmark at 12:34").
    #[props(default)]
    sub_text: Option<String>,
    /// Plays from this second instead of opening the title's page (bookmarks).
    #[props(default)]
    play_from: Option<u64>,
    /// Where the card sits, so its actions menu can offer "Remove from ...".
    #[props(default)]
    origin: Option<crate::item_actions::Origin>,
) -> Element {
    let nav = navigator();
    let mut backdrop = use_backdrop();
    // A show's own episode list always shows stills: there, telling the
    // episodes apart is the point.
    let look = look();
    let look = look.read();
    let show_art = group != "episodes" && look.show_art;
    let (image, aspect) = card_image(&item, style, show_art);
    // Spoiler Guard: the episode's own pictures arrive already blurred by
    // the server, so the real still never reaches the screen.
    let guarded = spoiler_guarded(&item);
    let src = image.and_then(|i| {
        if guarded && i.item_id == item.id {
            guarded_url(i)
        } else {
            sized_url(i, card_width(style))
        }
    });
    let blurhash = image.and_then(|i| i.blurhash.clone());
    let style_class = match style {
        CardStyle::Landscape => "lm-card-landscape",
        // Album covers and artist photos are square in poster rows.
        CardStyle::Poster | CardStyle::Compact if is_music(item.kind) => match style {
            CardStyle::Compact => "lm-card-compact lm-card-square",
            _ => "lm-card-square",
        },
        CardStyle::Poster => "",
        CardStyle::Compact => "lm-card-compact",
    };
    let id = focus_id.unwrap_or_else(|| format!("{group}-{}", item.id));
    // A song opens its album (there's no page for one song, and music never
    // plays on the video player route); a channel starts playing.
    let (target, play_from) = match item.kind {
        ItemKind::Track => (
            item.music
                .as_ref()
                .and_then(|m| m.album_id.clone())
                .unwrap_or_else(|| item.id.clone()),
            play_from,
        ),
        ItemKind::Channel => (item.id.clone(), play_from.or(Some(0))),
        _ => (item.id.clone(), play_from),
    };
    let menu = consume_context::<crate::item_actions::ItemActions>();
    let progress = shown_progress(item.user.progress_percent, item.user.played);
    let played = item.user.played;
    let unwatched = item
        .user
        .unplayed_count
        .filter(|n| *n > 0 && matches!(item.kind, ItemKind::Series | ItemKind::Season));
    let unwatched_label = unwatched
        .map(|n| crate::i18n::count(n as usize, "card.unwatched_one", "card.unwatched_count"))
        .unwrap_or_default();
    let title = item.title.clone();
    let sub = sub_text.unwrap_or_else(|| subtitle(&item));
    let tags = poster_tags(&item, look.tags);
    let quality = quality_tag(&item, look.tags);
    let tag_pos = &look.tag_corner;
    // One copy for the handlers below.
    let item = std::rc::Rc::new(item);
    let menu_item = item.clone();
    let opened = item.clone();
    let card = id.clone();
    rsx! {
        Focusable {
            id: "{id}",
            group: group,
            class: "lm-card {style_class}",
            role: "listitem",
            label: format!("{title}. {sub}"),
            onfocus: move |_| {
                // Worked out here: only the selected poster needs it.
                let bd = if guarded { None } else { backdrop_url(&item) };
                if bd.is_some() {
                    backdrop.url.set(bd);
                }
                if play_from.is_none() {
                    crate::scene::expect(turns_into(&item).as_ref());
                }
                if let Some(h) = &onfocused {
                    h.call(());
                }
            },
            // Right-click, long press or the Menu key: the title's actions.
            oncontext: move |_| menu.open_from((*menu_item).clone(), origin.clone().unwrap_or(crate::item_actions::Origin::Anywhere)),
            onactivate: move |_| {
                match play_from {
                    Some(start) => { nav.push(Route::Player { id: target.clone(), start }); }
                    None => {
                        let id = target.clone();
                        crate::scene::open_from_card(&card, turns_into(&opened).as_ref(), move || {
                            nav.push(Route::Details { id });
                        });
                    }
                }
            },
            div { class: "lm-card-frame",
                Artwork { src, blurhash, aspect, alt: title.clone(), class: "lm-card-art".to_string(), fallback: title.clone() }
                if let Some(p) = progress {
                    div { class: "lm-progress", div { class: "lm-progress-fill", style: "width: {p:.1}%;" } }
                }
                if played {
                    span { class: "lm-badge-played", role: "img", "aria-label": "{t(\"card.watched\")}", IconView { icon: Icon::Check } }
                } else if let Some(n) = unwatched {
                    // Shows and seasons: how many episodes are left to watch.
                    span { class: "lm-badge-count", "aria-label": "{unwatched_label}", "{n}" }
                }
                if !tags.is_empty() {
                    div { class: "lm-card-tags", "data-pos": "{tag_pos}", "aria-hidden": "true",
                        for t in tags.iter() { span { key: "{t}", class: "lm-card-tag", "data-quality": if Some(t.as_str()) == quality { "true" }, "{t}" } }
                    }
                }
            }
            div { class: "lm-card-title", "{title}" }
            if !sub.is_empty() { div { class: "lm-card-sub", "{sub}" } }
        }
    }
}

/// How much of the progress bar to draw. A watched title has its check mark, so
/// a full bar says nothing more; one being watched again keeps its bar.
fn shown_progress(percent: Option<f64>, played: bool) -> Option<f64> {
    percent.filter(|p| *p > 0.0 && !(played && *p >= 99.0))
}

/// A library tile (wide card) that opens the library.
#[component]
pub fn LibraryCard(library: Library, group: String) -> Element {
    let nav = navigator();
    let src = library.image.as_ref().and_then(|i| sized_url(i, 15.0));
    let blurhash = library.image.as_ref().and_then(|i| i.blurhash.clone());
    let id = library.id.clone();
    let name = library.name.clone();
    rsx! {
        Focusable {
            id: "{group}-{id}",
            group: group,
            class: "lm-card lm-card-landscape lm-card-library",
            role: "listitem",
            label: name.clone(),
            onactivate: move |_| { nav.push(Route::Library { id: id.clone() }); },
            div { class: "lm-card-frame",
                Artwork { src, blurhash, aspect: 16.0 / 9.0, alt: name.clone(), class: "lm-card-art".to_string() }
                // Without a picture: its kind's icon.
                if library.image.is_none() {
                    span { class: "lm-library-icon", "aria-hidden": "true",
                        crate::icons::IconView { icon: crate::topbar::library_icon(library.kind) }
                    }
                }
            }
            // Below, not on the picture: Jellyfin writes the name into the
            // pictures it makes for libraries.
            div { class: "lm-card-title", "{name}" }
        }
    }
}

/// The picture across a title's own page and its blurred placeholder. Under
/// Spoiler Guard an episode's own art arrives blurred, until it's `revealed`.
pub fn page_picture(item: &MediaItem, revealed: bool) -> (Option<String>, Option<String>) {
    let (mut back, hash, _) = hero_images(item);
    if !revealed
        && spoiler_guarded(item)
        && let Some(own) = item.backdrop.as_ref().filter(|i| i.item_id == item.id)
    {
        back = guarded_url(own);
    }
    (back, hash)
}

/// What a card turns into while `item`'s page opens. `None` for what has a page
/// of another kind (people, lists, music) or plays at once.
pub fn turns_into(item: &MediaItem) -> Option<lumara_platform::scene::Wide> {
    if !matches!(
        item.kind,
        ItemKind::Movie | ItemKind::Series | ItemKind::Season | ItemKind::Episode
    ) {
        return None;
    }
    let (url, hash) = page_picture(item, false);
    Some(lumara_platform::scene::Wide {
        url: url?,
        blur: hash.and_then(|h| placeholder_data_url(&h, 16.0 / 9.0)),
    })
}

/// Picks the image for a hero banner: backdrop plus clear logo.
pub fn hero_images(item: &MediaItem) -> (Option<String>, Option<String>, Option<String>) {
    let back = item.backdrop.as_ref().or(item.thumb.as_ref());
    let back_url = back.and_then(full_width_url);
    let back_hash = back.and_then(|i| i.blurhash.clone());
    let logo_url = item.logo.as_ref().and_then(|i| sized_url(i, 24.0));
    (back_url, back_hash, logo_url)
}

/// A title with nothing but a name and a kind, for tests.
/// A title drawn as its logo, or `children` (the title as text) when there is
/// none. Servers also list logos whose file is gone; the browser would show a
/// broken picture for those.
#[component]
pub fn TitleLogo(
    src: Option<String>,
    class: &'static str,
    title: String,
    /// The logo stands in for the page's heading.
    #[props(default)]
    heading: bool,
    #[props(default)] children: Element,
) -> Element {
    // The address, so the next title's logo gets its own chance.
    let mut missing = use_signal(|| None::<String>);
    let shown = src.filter(|s| missing.read().as_ref() != Some(s));
    let Some(address) = shown else {
        return children;
    };
    let logo = rsx! {
        img { class, src: "{address}", alt: "{title}", decoding: "async",
            onerror: move |_| missing.set(Some(address.clone())),
        }
    };
    if heading {
        rsx! { h1 { class: "lm-logo-title", {logo} } }
    } else {
        logo
    }
}

#[cfg(test)]
pub(crate) fn test_item(id: &str, kind: ItemKind) -> MediaItem {
    let mut item: MediaItem = serde_json::from_value(serde_json::json!({
        "id": id, "kind": "Movie", "title": id, "year": null, "overview": null,
        "tagline": null, "official_rating": null, "community_rating": null,
        "critic_rating": null, "runtime_minutes": null, "genres": [],
        "primary": null, "backdrop": null, "logo": null, "thumb": null,
        "series_primary": null, "episode": null,
        "user": {"played": false, "favorite": false, "progress_percent": null,
                 "resume_seconds": null, "unplayed_count": null},
        "people": [], "child_count": null
    }))
    .unwrap();
    item.kind = kind;
    item
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn watched_titles_have_no_full_bar() {
        assert_eq!(shown_progress(Some(100.0), true), None);
        assert_eq!(shown_progress(Some(40.0), true), Some(40.0));
        assert_eq!(shown_progress(Some(40.0), false), Some(40.0));
        assert_eq!(shown_progress(Some(0.0), false), None);
        assert_eq!(shown_progress(None, false), None);
    }

    #[test]
    fn image_quality_settings() {
        assert_eq!(
            quality_size(400, 90, "auto"),
            ImageSize {
                width: 400,
                quality: 90
            }
        );
        assert_eq!(
            quality_size(400, 90, "saver"),
            ImageSize {
                width: 240,
                quality: 70
            }
        );
        assert_eq!(
            quality_size(400, 90, "high"),
            ImageSize {
                width: 500,
                quality: 95
            }
        );
        assert_eq!(quality_size(400, 90, "original").width, 7680);
    }
}

#[cfg(test)]
mod tag_tests {
    use super::*;

    #[test]
    fn initials_for_people_without_photos() {
        assert_eq!(initials("Jonah Reyes"), "JR");
        assert_eq!(initials("Cher"), "C");
        assert_eq!(initials("  ana   de armas "), "AD");
        assert_eq!(initials("(Narrator) Kim"), "NK");
        assert_eq!(initials(""), "");
    }

    #[test]
    fn quality_labels() {
        assert_eq!(quality_label(3840, 1606), Some("4K"));
        assert_eq!(quality_label(1920, 804), Some("1080p"));
        assert_eq!(quality_label(1280, 720), Some("720p"));
        assert_eq!(quality_label(720, 480), Some("SD"));
        assert_eq!(quality_label(0, 0), None);
    }
}
