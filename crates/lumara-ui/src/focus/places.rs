//! Where the person was on each screen they came through, so Back puts focus
//! where they left it: on the card they opened, not on the screen's first
//! button. On a TV, losing your place in a row of twenty means pressing the
//! same arrow twenty times again.
//!
//! Pure bookkeeping, unit-tested. The app shell reports each screen change
//! ([`Places::arrive`]) and every Back ([`Places::going_back`]); the focus
//! manager reports what gets focus; `use_initial_focus` asks for the
//! [`Places::target`].

/// Screens remembered. Far more than anyone goes back through; it only stops
/// the list growing for as long as the app stays open.
const MOST: usize = 40;

/// How much of a paged grid was loaded, so the same card can be there again.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GridPlace {
    /// Titles loaded.
    pub loaded: u32,
    /// The letter the grid had been narrowed to.
    pub letter: Option<char>,
}

/// One screen on the way here.
#[derive(Debug, Clone, Default)]
struct Place {
    path: String,
    focus: Option<String>,
    grid: Option<GridPlace>,
    note: Option<String>,
}

/// The screens on the way here, the open one last.
#[derive(Debug, Default)]
pub struct Places {
    screens: Vec<Place>,
    back: bool,
    target: Option<String>,
    grid: Option<GridPlace>,
    note: Option<String>,
    playing: bool,
}

impl Places {
    /// Back was pressed: the next [`Self::arrive`] returns to a screen rather
    /// than opening one.
    pub fn going_back(&mut self) {
        self.back = true;
    }

    /// The screen at `path` is open. Does nothing when it already was, unless
    /// Back led here (from the player, which isn't one of these screens).
    pub fn arrive(&mut self, path: &str) {
        let back = std::mem::take(&mut self.back);
        let open = self.screens.last().is_some_and(|p| p.path == path);
        if open && !back {
            return;
        }
        self.target = None;
        self.grid = None;
        self.note = None;
        if back && let Some(at) = self.screens.iter().rposition(|p| p.path == path) {
            self.screens.truncate(at + 1);
            self.target = self.screens[at].focus.clone();
            self.grid = self.screens[at].grid;
            self.note = self.screens[at].note.clone();
            return;
        }
        if self.screens.len() == MOST {
            self.screens.remove(0);
        }
        self.screens.push(Place {
            path: path.to_string(),
            ..Default::default()
        });
    }

    /// The path of the open screen; none while the player covers it.
    pub fn path(&self) -> Option<&str> {
        if self.playing {
            return None;
        }
        self.screens.last().map(|p| p.path.as_str())
    }

    /// The player opened over the screen, or closed again. Its buttons don't
    /// count as places on that screen.
    pub fn playing(&mut self, playing: bool) {
        self.playing = playing;
    }

    /// `id` got focus on the open screen.
    pub fn focused(&mut self, id: &str) {
        if self.playing {
            return;
        }
        if let Some(p) = self.screens.last_mut() {
            p.focus = Some(id.to_string());
        }
    }

    /// The open screen's grid has loaded this much.
    pub fn grid_loaded(&mut self, grid: GridPlace) {
        if let Some(p) = self.screens.last_mut() {
            p.grid = Some(grid);
        }
    }

    /// What to focus on the screen Back just led to.
    pub fn target(&self) -> Option<&str> {
        self.target.as_deref()
    }

    /// How much its grid had loaded. Handed out once: a grid opened later on
    /// the same screen starts from the top.
    pub fn take_grid(&mut self) -> Option<GridPlace> {
        self.grid.take()
    }

    /// Something the open screen wants back when the person returns: what was
    /// typed into Search, the season being looked at.
    pub fn keep(&mut self, note: &str) {
        if let Some(p) = self.screens.last_mut() {
            p.note = Some(note.to_string());
        }
    }

    /// What the screen Back led to had kept, once.
    pub fn take_note(&mut self) -> Option<String> {
        self.note.take()
    }

    /// Focus is where it belongs, or the person moved on by themselves.
    pub fn settled(&mut self) {
        self.target = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn back_returns_to_the_card() {
        let mut p = Places::default();
        p.arrive("/");
        p.focused("next_up-7");
        p.arrive("/item/7");
        assert_eq!(p.target(), None);
        p.focused("details-primary");
        p.going_back();
        p.arrive("/");
        assert_eq!(p.target(), Some("next_up-7"));
        p.settled();
        assert_eq!(p.target(), None);
    }

    #[test]
    fn opening_the_same_screen_again_starts_afresh() {
        let mut p = Places::default();
        p.arrive("/item/a");
        p.focused("similar-b");
        p.arrive("/item/b");
        p.focused("similar-a");
        p.arrive("/item/a");
        assert_eq!(p.target(), None);
        // Back from the second visit is B, and then the first visit to A.
        p.going_back();
        p.arrive("/item/b");
        assert_eq!(p.target(), Some("similar-a"));
        p.going_back();
        p.arrive("/item/a");
        assert_eq!(p.target(), Some("similar-b"));
    }

    #[test]
    fn leaving_the_player_restores_the_screen_it_opened_from() {
        // The player has no place of its own, so the path doesn't change.
        let mut p = Places::default();
        p.arrive("/item/a");
        p.focused("episode-3");
        p.arrive("/item/a");
        assert_eq!(p.target(), None, "a re-render isn't a return");
        p.playing(true);
        assert_eq!(p.path(), None);
        p.focused("player-toggle");
        p.playing(false);
        p.going_back();
        p.arrive("/item/a");
        assert_eq!(p.target(), Some("episode-3"));
    }

    #[test]
    fn screens_that_replaced_each_other_are_skipped() {
        let mut p = Places::default();
        p.arrive("/");
        p.focused("nav-settings");
        p.arrive("/settings/appearance");
        p.arrive("/settings/playback");
        p.going_back();
        p.arrive("/");
        assert_eq!(p.target(), Some("nav-settings"));
        // Somewhere never seen (the first screen after a launch).
        p.going_back();
        p.arrive("/library/9");
        assert_eq!(p.target(), None);
    }

    #[test]
    fn a_grid_comes_back_as_far_as_it_was() {
        let grid = GridPlace {
            loaded: 180,
            letter: Some('S'),
        };
        let mut p = Places::default();
        p.arrive("/library/1");
        p.grid_loaded(grid);
        p.arrive("/item/5");
        assert_eq!(p.take_grid(), None);
        p.going_back();
        p.arrive("/library/1");
        assert_eq!(p.take_grid(), Some(grid));
        assert_eq!(p.take_grid(), None);
    }

    #[test]
    fn a_screen_gets_its_note_back_once() {
        let mut p = Places::default();
        p.arrive("/search");
        p.keep("dune");
        p.arrive("/item/5");
        assert_eq!(p.take_note(), None);
        p.going_back();
        p.arrive("/search");
        assert_eq!(p.take_note().as_deref(), Some("dune"));
        assert_eq!(p.take_note(), None);
        // Opened again from the top bar: an empty search.
        p.arrive("/");
        p.arrive("/search");
        assert_eq!(p.take_note(), None);
    }

    #[test]
    fn the_list_stays_short() {
        let mut p = Places::default();
        for i in 0..200 {
            p.arrive(&format!("/item/{i}"));
        }
        assert_eq!(p.screens.len(), MOST);
    }
}
