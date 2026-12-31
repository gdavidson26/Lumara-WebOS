//! Going from one screen to the next without losing sight of the title: its
//! card turns into the picture of its page as that opens, and the lights go
//! down on that picture when Play is pressed.
//!
//! The browser's half (finding and measuring what's on screen) is in
//! `lumara_platform::scene`; the movements themselves are in the stylesheet.

use std::cell::{Cell, RefCell};

use dioxus::prelude::*;
use lumara_core::model::MediaItem;
use lumara_platform::scene::{Move, Wide};
use serde::{Deserialize, Serialize};

/// How a title's page comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Entrance {
    /// The card is turning into the page's picture. It lands on the page's own,
    /// and the words come in then (`lumara_platform::scene`).
    Turn,
    /// Its poster is on the way in front of it: the picture comes up under the
    /// poster and the words follow.
    Poster,
    /// Nothing to carry over: only the words fade in.
    Words,
}

impl Entrance {
    /// Value of the `data-step` attribute the stylesheet keys off.
    pub fn attr(self) -> &'static str {
        match self {
            Self::Turn => "turn",
            Self::Poster => "poster",
            Self::Words => "words",
        }
    }
}

thread_local! {
    /// Set when a page is asked for, taken by the page. Not a signal: nothing
    /// has to draw again when it changes.
    static ENTRANCE: Cell<Option<Entrance>> = const { Cell::new(None) };
    /// The scene the next player takes over, with the id of what it plays.
    static LIGHTS: RefCell<Option<(String, Lit)>> = const { RefCell::new(None) };
    /// A screen is about to open: a second press in between opens nothing more.
    static LEAVING: Cell<bool> = const { Cell::new(false) };
    /// Counts the cards selected so far (see [`expect`]).
    static SELECTED: Cell<u32> = const { Cell::new(0) };
    /// Runs a step as part of the app's root component (see [`use_scenes`]).
    static IN_APP: Cell<Option<Callback<Step>>> = const { Cell::new(None) };
}

/// What opens the next screen.
type Step = Box<dyn FnOnce()>;

/// For the app's root component, once it has provided the page history. The
/// router looks that history up from whichever component is running, and a
/// detached task belongs to none: a page opened there would go into a history
/// nobody shows.
pub fn use_scenes() {
    let run = use_callback(|step: Step| step());
    use_hook(move || IN_APP.set(Some(run)));
}

/// Opens the next screen with `go` once what was just put on top of this one
/// is visible. Building a screen keeps the TV busy, and what isn't drawn by
/// then stays invisible until that's done.
fn once_drawn(go: impl FnOnce() + 'static) {
    after(0, || true, go);
}

/// Opens the next screen with `go` after `hold` milliseconds (two frames at
/// least), if it's `wanted` by then. A card that's still being drawn sets off
/// first.
fn after(hold: u32, wanted: fn() -> bool, go: impl FnOnce() + 'static) {
    if LEAVING.replace(true) {
        return;
    }
    // Taken along: the app's root, where the step runs, is above the router.
    let router = router();
    let from = router.current::<crate::app::Route>();
    // Not tied to the card or dialog that was pressed: it may be gone by then.
    dioxus::core::spawn_forever(async move {
        lumara_platform::perf::next_frame().await;
        lumara_platform::perf::next_frame().await;
        while lumara_platform::scene::waiting() {
            lumara_platform::perf::next_frame().await;
        }
        if hold > 0 {
            crate::time::sleep(std::time::Duration::from_millis(hold.into())).await;
        }
        LEAVING.set(false);
        if !wanted() {
            ENTRANCE.set(None);
            return;
        }
        if let Some(app) = IN_APP.get() {
            app.call(Box::new(move || {
                // Another button may have opened something else by now.
                if hold == 0 || router.current::<crate::app::Route>() == from {
                    go();
                } else {
                    ENTRANCE.set(None);
                    lumara_platform::scene::clear();
                }
            }));
        }
    });
}

/// A title's card is selected: its page's picture is fetched ahead, so the
/// card can turn into it at once.
///
/// Only once it has been selected for a moment, so passing along a row fetches
/// nothing, and never ahead of pictures that are waiting to be shown.
pub fn expect(wide: Option<&Wide>) {
    let turn = SELECTED.get().wrapping_add(1);
    SELECTED.set(turn);
    let Some(url) = wide.map(|w| w.url.clone()) else {
        lumara_platform::scene::expect("", false);
        return;
    };
    lumara_platform::scene::select();
    dioxus::core::spawn_forever(async move {
        loop {
            crate::time::sleep(std::time::Duration::from_millis(350)).await;
            if SELECTED.get() != turn
                || !lumara_platform::scene::expect(&url, crate::pictures::has_room())
            {
                return;
            }
        }
    });
}

/// Back was pressed. Takes a card that's still on its way off the screen and
/// keeps its page from opening; `false` when there is none.
pub fn cancel() -> bool {
    let on_its_way = LEAVING.get() && lumara_platform::scene::moving();
    if on_its_way {
        lumara_platform::scene::clear();
    }
    on_its_way
}

/// Opens the page of the title on card `focus_id` with `go`. The card turns
/// into `wide`, the picture of that page.
pub fn open_from_card(focus_id: &str, wide: Option<&Wide>, go: impl FnOnce() + 'static) {
    // Pressed again while it's on its way.
    if !LEAVING.get() {
        open(lumara_platform::scene::step_in(focus_id, wide), go);
    }
}

/// The same from a picture that isn't a card (see
/// `lumara_platform::scene::step_in_from`).
pub fn open_from_picture(selector: &str, wide: Option<&Wide>, go: impl FnOnce() + 'static) {
    if !LEAVING.get() {
        open(lumara_platform::scene::step_in_from(selector, wide), go);
    }
}

fn open(moves: Option<Move>, go: impl FnOnce() + 'static) {
    ENTRANCE.set(Some(match moves {
        Some(Move::Turn { .. }) => Entrance::Turn,
        Some(Move::Closer) => Entrance::Poster,
        None => Entrance::Words,
    }));
    match moves {
        Some(Move::Turn { hold }) => after(hold, lumara_platform::scene::moving, go),
        Some(Move::Closer) => once_drawn(go),
        None => go(),
    }
}

/// A title's page is about to open from a button.
pub fn open_from_button() {
    ENTRANCE.set(Some(Entrance::Words));
}

/// For the page that opens: how it comes in, or `None` when it wasn't opened
/// just now (Back returns to it). `ready` says whether it's drawn; the card
/// that's on its way lands on it from then on.
pub fn use_entrance(ready: impl Fn() -> bool + 'static) -> Option<Entrance> {
    let entrance = use_hook(|| ENTRANCE.take());
    use_effect(move || {
        if ready() {
            lumara_platform::scene::arrived();
        }
    });
    entrance
}

/// Play was pressed for `item`: dims its picture where the screen being left
/// has it, and opens the player with `go`. The player keeps showing it
/// ([`take_lights`]) until the film moves.
pub fn lights_down(item: &MediaItem, go: impl FnOnce() + 'static) {
    // A show's page or banner starts one of its episodes.
    let mut ids = vec![item.id.as_str()];
    ids.extend(item.episode.as_ref().map(|e| e.series_id.as_str()));
    let (title, under) = crate::screens::player::titles(item);
    let logo = crate::media::hero_images(item).2.is_some();
    let lit = lumara_platform::scene::measure(&ids, logo, &title, &under.unwrap_or_default())
        .and_then(|json| serde_json::from_str::<Measured>(&json).ok())
        .and_then(|m| m.lit());
    let shown = lit.as_ref().and_then(|l| serde_json::to_string(l).ok());
    LIGHTS.set(lit.map(|l| (item.id.clone(), l)));
    match shown {
        Some(lit) => {
            lumara_platform::scene::lights(&lit);
            once_drawn(go);
        }
        None => go(),
    }
}

/// The scene to dim for the player that opens `id`, if its page was on screen.
pub fn take_lights(id: &str) -> Option<Lit> {
    LIGHTS.take().filter(|(of, _)| of == id).map(|(_, l)| l)
}

/// x, y, width and height on screen, in CSS pixels.
type Space = [f64; 4];

/// What the browser measured (`lm_scene`).
#[derive(Debug, Deserialize)]
struct Measured {
    view: [f64; 2],
    picture: Placed,
    logo: Option<Placed>,
    title: Option<Words>,
    /// Where the player draws that same name, when it does.
    seat: Option<Seat>,
}

/// An image and the box it's fitted into.
#[derive(Debug, Deserialize)]
struct Placed {
    src: String,
    /// Its own size.
    size: [f64; 2],
    space: Space,
    /// `object-position`, 0 to 1 each way.
    at: [f64; 2],
    /// `object-fit`: cover, or else contain.
    cover: bool,
}

#[derive(Debug, Deserialize)]
struct Words {
    text: String,
    space: Space,
    /// They take more than one line.
    wraps: bool,
}

/// The place of the name in the player's top bar.
#[derive(Debug, Deserialize)]
struct Seat {
    /// The logo or the line of text.
    space: Space,
    /// The letters in that line; the same as `space` for a logo.
    ink: Space,
    wraps: bool,
    /// Color of the text.
    color: String,
}

impl Placed {
    /// Where the whole image is drawn, parts cut off by its box included.
    fn drawn(&self) -> Space {
        fit(self.size, self.space, self.at, self.cover)
    }
}

/// Fits an image of `size` into `space` the way `object-fit` does.
fn fit(size: [f64; 2], space: Space, at: [f64; 2], cover: bool) -> Space {
    let (x, y) = (space[2] / size[0], space[3] / size[1]);
    let scale = if cover { x.max(y) } else { x.min(y) };
    let (w, h) = (size[0] * scale, size[1] * scale);
    [
        space[0] + (space[2] - w) * at[0],
        space[1] + (space[3] - h) * at[1],
        w,
        h,
    ]
}

/// The name on the picture.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum Name {
    /// Address of the title's logo.
    Logo(String),
    /// The title as text.
    Text(String),
}

/// A title's picture and name, ready to be drawn in the player where they were
/// on the page and moved from there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Lit {
    /// The picture's address: the page's own, so it's there at once.
    pub picture: String,
    /// Inline style: the picture's place on the full screen, and how far from
    /// there the page had it.
    pub place: String,
    /// The page showed it a good deal smaller (a phone held upright), so its
    /// lower edge is on screen while it grows and has to be soft.
    pub grows: bool,
    /// Inline style with how high the page's own color reaches from the bottom
    /// of the screen, and where it has faded into the picture.
    pub foot: String,
    /// The name on its way to the player's own, and the inline style with its
    /// place there and where it comes from.
    pub name: Option<(Name, String)>,
    /// A name the player shows another way (a title over two lines, an episode
    /// whose player names the show), with its place on the page: it goes with
    /// the lights, and the player's own comes up after.
    pub stays: Option<(Name, String)>,
}

/// From this size on, a picture counts as filling the width of the screen.
const NEARLY_FULL: f64 = 0.95;

/// How far down a page's picture starts to fade into the page: the mask on
/// `.lm-details-banner .lm-art` in the stylesheet.
const FADES_FROM: f64 = 0.58;

impl Measured {
    fn lit(self) -> Option<Lit> {
        let [w, h] = self.view;
        if self.picture.size.iter().any(|s| *s <= 0.0) || w <= 0.0 || h <= 0.0 {
            return None;
        }
        let was = self.picture.drawn();
        let now = fit(self.picture.size, [0.0, 0.0, w, h], [0.5, 0.5], true);
        // From the center of the screen, which is also the middle of `now`.
        let (mut x, y) = (
            was[0] + was[2] / 2.0 - w / 2.0,
            was[1] + was[3] / 2.0 - h / 2.0,
        );
        let mut scale = was[2] / now[2];
        // A page is narrower by its scroll bar, which the player doesn't have:
        // the picture may not leave a strip free there.
        if (NEARLY_FULL..1.0).contains(&scale) {
            (x, scale) = (0.0, 1.0);
        }
        // Sized as a whole instead of cut off by its box, or the cut would show
        // while it grows.
        let place = format!(
            "left: {:.1}px; top: {:.1}px; width: {:.1}px; height: {:.1}px; --lm-from: translate({x:.1}px, {y:.1}px) scale({scale:.4});",
            now[0], now[1], now[2], now[3]
        );
        let [_, top, _, high] = self.picture.space;
        let up = |y: f64| ((h - y) / h * 100.0).clamp(0.0, 100.0);
        let foot = format!(
            "--lm-foot: {:.1}%; --lm-foot-end: {:.1}%;",
            up(top + high),
            up(top + high * FADES_FROM)
        );
        let (was, name, wraps) = match (self.logo, self.title) {
            (Some(logo), _) => (logo.drawn(), Some(Name::Logo(logo.src)), false),
            (None, Some(t)) => (t.space, Some(Name::Text(t.text)), t.wraps),
            (None, None) => ([0.0; 4], None, false),
        };
        // Words that break differently in the two places can't be moved from
        // one to the other.
        let seat = self
            .seat
            .filter(|s| !wraps && !s.wraps && was[2] > 0.0 && s.ink[2] > 0.0);
        let (name, stays) = match seat {
            Some(seat) => (name.map(|n| (n, seat.style(was))), None),
            None => (None, name.map(|n| (n, standing(was)))),
        };
        Some(Lit {
            picture: self.picture.src,
            place,
            grows: scale < 1.0,
            foot,
            name,
            stays,
        })
    }
}

impl Seat {
    /// The name's place in the player, and the movement there from `was`, where
    /// the page has it. It's measured from the top left corner.
    fn style(&self, was: Space) -> String {
        let [left, top, width, height] = self.space;
        // The letters go from one place to the other, whatever room the lines
        // they stand on leave around them.
        let by = was[2] / self.ink[2];
        let x = was[0] - left - by * (self.ink[0] - left);
        let y = was[1] - top - by * (self.ink[1] - top);
        format!(
            "left: {left:.2}px; top: {top:.2}px; width: {width:.2}px; height: {height:.2}px; line-height: {height:.2}px; color: {}; --lm-from: translate({x:.2}px, {y:.2}px) scale({by:.4});",
            self.color
        )
    }
}

/// The place of a name that stays where the page has it.
fn standing(at: Space) -> String {
    // Rounded up, or the last word can wrap to a line of its own.
    format!(
        "left: {:.1}px; top: {:.1}px; width: {:.1}px; height: {:.1}px;",
        at[0],
        at[1],
        at[2].ceil() + 1.0,
        at[3]
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(space: Space, at: [f64; 2]) -> Placed {
        Placed {
            src: "back.jpg".into(),
            size: [1920.0, 1080.0],
            space,
            at,
            cover: true,
        }
    }

    fn measured(picture: Placed) -> Measured {
        Measured {
            view: [1920.0, 1080.0],
            picture,
            logo: None,
            title: None,
            seat: None,
        }
    }

    /// A logo of 400x100 in a 480x144 box, bottom left: drawn 480x120, 24 px
    /// down in it.
    fn logo() -> Placed {
        Placed {
            src: "logo.png".into(),
            size: [400.0, 100.0],
            space: [80.0, 300.0, 480.0, 144.0],
            at: [0.0, 1.0],
            cover: false,
        }
    }

    fn seat(space: Space, ink: Space) -> Seat {
        Seat {
            space,
            ink,
            wraps: false,
            color: "rgb(1, 2, 3)".into(),
        }
    }

    #[test]
    fn a_picture_that_already_fills_the_screen_stays_put() {
        let lit = measured(picture([0.0, 0.0, 1920.0, 1080.0], [0.5, 0.5])).lit();
        let lit = lit.unwrap();
        assert_eq!(
            lit.place,
            "left: 0.0px; top: 0.0px; width: 1920.0px; height: 1080.0px; --lm-from: translate(0.0px, 0.0px) scale(1.0000);"
        );
        assert!(!lit.grows);
    }

    #[test]
    fn a_banner_starts_where_the_page_had_it() {
        // 780 px high, showing the picture from a quarter of what doesn't fit:
        // its middle is 75 px above the screen's.
        let lit = measured(picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.25])).lit();
        let lit = lit.unwrap();
        assert!(
            lit.place
                .ends_with("--lm-from: translate(0.0px, -75.0px) scale(1.0000);")
        );
        // The page's own color below it, and up into it.
        assert_eq!(lit.foot, "--lm-foot: 27.8%; --lm-foot-end: 58.1%;");
        // The slow drift makes it larger than the screen.
        let lit = measured(picture([-96.0, -54.0, 2112.0, 1188.0], [0.5, 0.5])).lit();
        assert!(lit.unwrap().place.ends_with("scale(1.1000);"));
    }

    #[test]
    fn a_scroll_bar_leaves_no_strip() {
        let mut m = measured(picture([0.0, 0.0, 1351.0, 560.0], [0.5, 0.25]));
        m.view = [1366.0, 768.0];
        let lit = m.lit().unwrap();
        assert!(lit.place.contains("translate(0.0px,"), "{}", lit.place);
        assert!(lit.place.ends_with("scale(1.0000);"));
    }

    #[test]
    fn a_phone_held_upright_grows_the_whole_picture() {
        // Half as high as the screen, so the picture is half its final size.
        let mut m = measured(picture([0.0, 0.0, 390.0, 422.0], [0.5, 0.5]));
        m.view = [390.0, 844.0];
        let lit = m.lit().unwrap();
        assert!(lit.grows);
        assert!(lit.place.contains("width: 1500.4px; height: 844.0px;"));
        assert!(
            lit.place
                .ends_with("translate(0.0px, -211.0px) scale(0.5000);")
        );
    }

    #[test]
    fn the_logo_goes_to_the_players_own() {
        let mut m = measured(picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.25]));
        m.logo = Some(logo());
        let there = [180.0, 54.0, 320.0, 80.0];
        m.seat = Some(seat(there, there));
        let lit = m.lit().unwrap();
        let (name, style) = lit.name.unwrap();
        assert_eq!(name, Name::Logo("logo.png".into()));
        assert_eq!(
            style,
            "left: 180.00px; top: 54.00px; width: 320.00px; height: 80.00px; line-height: 80.00px; color: rgb(1, 2, 3); --lm-from: translate(-100.00px, 270.00px) scale(1.5000);"
        );
        assert_eq!(lit.stays, None, "never in two places");
    }

    #[test]
    fn letters_start_where_the_page_has_them() {
        let mut m = measured(picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.25]));
        m.title = Some(Words {
            text: "Dune".into(),
            space: [80.0, 300.0, 200.0, 60.0],
            wraps: false,
        });
        // Half as large, 5 px into the line of the player's title.
        m.seat = Some(seat([180.0, 54.0, 100.0, 40.0], [180.0, 59.0, 100.0, 30.0]));
        let (_, style) = m.lit().unwrap().name.unwrap();
        // 54 + 236 + 2 * 5 = 300.
        assert!(
            style.ends_with("--lm-from: translate(-100.00px, 236.00px) scale(2.0000);"),
            "{style}"
        );
    }

    #[test]
    fn a_name_the_player_shows_another_way_goes_with_the_lights() {
        // No logo in the player.
        let mut m = measured(picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.25]));
        m.logo = Some(logo());
        let lit = m.lit().unwrap();
        assert_eq!(lit.name, None);
        assert_eq!(
            lit.stays.unwrap().1,
            "left: 80.0px; top: 324.0px; width: 481.0px; height: 120.0px;"
        );
        // A title over two lines on the page, one in the player.
        let mut m = measured(picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.25]));
        m.title = Some(Words {
            text: "A Long Title".into(),
            space: [80.0, 300.0, 200.0, 120.0],
            wraps: true,
        });
        m.seat = Some(seat([180.0, 54.0, 100.0, 40.0], [180.0, 59.0, 100.0, 30.0]));
        let lit = m.lit().unwrap();
        assert!(lit.name.is_none() && lit.stays.is_some());
    }

    #[test]
    fn nothing_is_carried_over_from_a_picture_without_a_size() {
        let mut p = picture([0.0, 0.0, 1920.0, 780.0], [0.5, 0.5]);
        p.size = [0.0, 0.0];
        assert!(measured(p).lit().is_none());
    }

    #[test]
    fn a_scene_belongs_to_what_was_played() {
        let lit = Lit {
            picture: "back.jpg".into(),
            place: String::new(),
            grows: false,
            foot: String::new(),
            name: None,
            stays: None,
        };
        LIGHTS.set(Some(("a".into(), lit.clone())));
        assert_eq!(take_lights("b"), None, "another title");
        LIGHTS.set(Some(("a".into(), lit.clone())));
        assert_eq!(take_lights("a"), Some(lit));
        assert_eq!(take_lights("a"), None, "only once");
    }
}
