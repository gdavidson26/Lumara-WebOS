//! Spatial navigation: given what's on screen and a D-pad direction, pick the
//! element that should receive focus next.
//!
//! This module is pure geometry (no Dioxus, no DOM) so it can be unit-tested
//! on the host and behaves identically on every platform.
//!
//! The scoring follows Android's `FocusFinder`, which TV users already know
//! from years of Android TV and Fire TV:
//! <https://cs.android.com/android/platform/superproject/+/main:frameworks/base/core/java/android/view/FocusFinder.java>
//!
//! 1. A candidate must lie in the pressed direction.
//! 2. Candidates that overlap the current element on the *other* axis (its
//!    "beam") beat those that don't: pressing Down from a poster prefers the
//!    poster directly below over one diagonally closer.
//! 3. Otherwise the lowest `13 * major² + minor²` wins, where `major` is the
//!    edge-to-edge gap in the pressed direction and `minor` the centre offset
//!    across it. The 13 weights straight lines heavily over diagonals.
//!
//! Lumara adds **lines** and **group memory** on top. A line is a group that
//! reads as one line across the screen: a row of cards, the top bar, a strip of
//! tabs or buttons. Up and Down never skip a line, and Left and Right never
//! fall off its end onto something above or below. With plain `FocusFinder`
//! rules, Down from the sixth card passed over a row of two cards, and Right on
//! a row's last card landed in the top bar.
//!
//! Group memory: entering a row from above or below
//! returns to the card that was last focused in that row, instead of whichever
//! card happens to be geometrically nearest. This is what makes long rows feel
//! natural on a remote.

/// A rectangle in CSS pixels, origin top-left.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Rect {
    /// Left edge.
    pub x: f64,
    /// Top edge.
    pub y: f64,
    /// Width (≥ 0).
    pub w: f64,
    /// Height (≥ 0).
    pub h: f64,
}

impl Rect {
    /// Creates a rectangle.
    pub const fn new(x: f64, y: f64, w: f64, h: f64) -> Self {
        Self { x, y, w, h }
    }
    fn right(&self) -> f64 {
        self.x + self.w
    }
    fn bottom(&self) -> f64 {
        self.y + self.h
    }
    fn cx(&self) -> f64 {
        self.x + self.w / 2.0
    }
    fn cy(&self) -> f64 {
        self.y + self.h / 2.0
    }
    /// Zero-area rects belong to hidden elements and are never focus targets.
    fn is_empty(&self) -> bool {
        self.w <= 0.0 || self.h <= 0.0
    }
}

/// A D-pad direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    /// Up arrow.
    Up,
    /// Down arrow.
    Down,
    /// Left arrow.
    Left,
    /// Right arrow.
    Right,
}

impl Direction {
    pub(super) fn is_horizontal(self) -> bool {
        matches!(self, Direction::Left | Direction::Right)
    }
}

/// One focusable element as seen by the engine.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate<'a> {
    /// Stable element id.
    pub id: &'a str,
    /// Its on-screen rectangle.
    pub rect: Rect,
    /// The group (e.g. a home row) it belongs to, if any.
    pub group: Option<&'a str>,
}

/// Why a candidate won, for the dev panel's focus debugger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Choice {
    /// Index into the candidate slice.
    pub index: usize,
    /// Its geometric score (lower is better).
    pub score: f64,
    /// `true` if group memory overrode pure geometry.
    pub from_memory: bool,
}

/// Is `dest` in direction `dir` from `src`? Mirrors `FocusFinder.isCandidate`.
fn in_direction(src: &Rect, dest: &Rect, dir: Direction) -> bool {
    match dir {
        Direction::Left => (src.right() > dest.right() || src.x >= dest.right()) && src.x > dest.x,
        Direction::Right => (src.x < dest.x || src.right() <= dest.x) && src.right() < dest.right(),
        Direction::Up => (src.bottom() > dest.bottom() || src.y >= dest.bottom()) && src.y > dest.y,
        Direction::Down => {
            (src.y < dest.y || src.bottom() <= dest.y) && src.bottom() < dest.bottom()
        }
    }
}

/// Do `a` and `b` overlap on the axis *perpendicular* to `dir`?
fn in_beam(a: &Rect, b: &Rect, dir: Direction) -> bool {
    if dir.is_horizontal() {
        a.y < b.bottom() && b.y < a.bottom()
    } else {
        a.x < b.right() && b.x < a.right()
    }
}

/// Edge-to-edge distance in the direction of travel (never negative).
fn major_distance(src: &Rect, dest: &Rect, dir: Direction) -> f64 {
    let d = match dir {
        Direction::Left => src.x - dest.right(),
        Direction::Right => dest.x - src.right(),
        Direction::Up => src.y - dest.bottom(),
        Direction::Down => dest.y - src.bottom(),
    };
    d.max(0.0)
}

/// Centre-to-centre offset across the direction of travel.
fn minor_distance(src: &Rect, dest: &Rect, dir: Direction) -> f64 {
    if dir.is_horizontal() {
        (src.cy() - dest.cy()).abs()
    } else {
        (src.cx() - dest.cx()).abs()
    }
}

fn score(src: &Rect, dest: &Rect, dir: Direction) -> f64 {
    let major = major_distance(src, dest, dir);
    let minor = minor_distance(src, dest, dir);
    13.0 * major * major + minor * minor
}

/// Whether a sideways move from `from_group` to `c`, which isn't level with the
/// focused element, makes sense. It does between columns (from a settings row
/// to the section list beside it), but not out of a line or into one, nor to
/// another line of the same group: Right on the last card of a row stays put
/// rather than jumping to the top bar.
fn may_leave_line(
    from_group: Option<&str>,
    c: &Candidate<'_>,
    is_line: &impl Fn(&str) -> bool,
) -> bool {
    !from_group.is_some_and(is_line)
        && !c.group.is_some_and(is_line)
        && (c.group.is_none() || c.group != from_group)
}

/// For Up and Down: the nearest line in that direction, as (index of its best
/// element, its score, its distance). A line counts as spanning the whole
/// screen, so a row holding a single card is reachable from any column above or
/// below it.
fn nearest_line(
    from: &Rect,
    from_group: Option<&str>,
    dir: Direction,
    candidates: &[Candidate<'_>],
    is_line: &impl Fn(&str) -> bool,
) -> Option<(usize, f64, f64)> {
    let others = || {
        candidates.iter().enumerate().filter(move |(_, c)| {
            c.group != from_group
                && c.group.is_some_and(is_line)
                && !c.rect.is_empty()
                && in_direction(from, &c.rect, dir)
        })
    };
    let (_, first) = others().min_by(|(_, a), (_, b)| {
        major_distance(from, &a.rect, dir).total_cmp(&major_distance(from, &b.rect, dir))
    })?;
    let major = major_distance(from, &first.rect, dir);
    others()
        .filter(|(_, c)| c.group == first.group)
        .map(|(i, c)| (i, score(from, &c.rect, dir), major))
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

/// Picks the next focus target from `from` in `dir`, or `None` at an edge.
///
/// `current_group` is the group of the element focus is leaving.
/// `remembered` returns the last-focused element id for a group, which is
/// preferred when focus *enters* a different group.
/// `is_line` says which groups are lines (see the module notes).
pub fn next<'a>(
    from: Rect,
    current_group: Option<&str>,
    dir: Direction,
    candidates: &[Candidate<'a>],
    remembered: impl Fn(&str) -> Option<&'a str>,
    is_line: impl Fn(&str) -> bool,
) -> Option<Choice> {
    // Best candidate: in-beam beats out-of-beam, then the lowest score.
    let mut best: Option<(usize, bool, f64)> = None;
    for (i, c) in candidates.iter().enumerate() {
        if c.rect.is_empty() || c.rect == from || !in_direction(&from, &c.rect, dir) {
            continue;
        }
        let beam = in_beam(&from, &c.rect, dir);
        if dir.is_horizontal() && !beam && !may_leave_line(current_group, c, &is_line) {
            continue;
        }
        let s = score(&from, &c.rect, dir);
        let better = match best {
            None => true,
            Some((_, best_beam, best_score)) => {
                (beam && !best_beam) || (beam == best_beam && s < best_score)
            }
        };
        if better {
            best = Some((i, beam, s));
        }
    }
    // Up and Down stop at the nearest line even when none of its elements is
    // above or below the focused one.
    if !dir.is_horizontal()
        && let Some((line, line_score, line_major)) =
            nearest_line(&from, current_group, dir, candidates, &is_line)
    {
        let line_wins = best.is_none_or(|(i, beam, _)| {
            let c = &candidates[i];
            // Something off to the side only holds focus back within its own
            // group (the short last line of a grid).
            let same_group = c.group.is_some() && c.group == current_group;
            !(beam || same_group) || line_major < major_distance(&from, &c.rect, dir)
        });
        if line_wins {
            best = Some((line, true, line_score));
        }
    }
    let (index, _, score) = best?;

    // Group memory: entering a different group lands on its remembered child,
    // as long as that child is still on screen.
    let target_group = candidates[index].group;
    if let Some(group) = target_group
        && target_group != current_group
        && let Some(id) = remembered(group)
        && let Some(mem) = candidates
            .iter()
            .position(|c| c.id == id && c.group == Some(group) && !c.rect.is_empty())
    {
        return Some(Choice {
            index: mem,
            score,
            from_memory: true,
        });
    }
    Some(Choice {
        index,
        score,
        from_memory: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3-row grid of 200×300 posters with 20px gaps, like a home screen.
    fn grid() -> Vec<(String, Rect, String)> {
        let mut v = Vec::new();
        for row in 0..3 {
            for col in 0..5 {
                let id = format!("r{row}c{col}");
                let rect = Rect::new(col as f64 * 220.0, row as f64 * 340.0, 200.0, 300.0);
                v.push((id, rect, format!("row{row}")));
            }
        }
        v
    }

    fn cands(g: &[(String, Rect, String)]) -> Vec<Candidate<'_>> {
        g.iter()
            .map(|(id, r, gr)| Candidate {
                id,
                rect: *r,
                group: Some(gr),
            })
            .collect()
    }

    fn go(g: &[(String, Rect, String)], from: &str, dir: Direction) -> Option<String> {
        let c = cands(g);
        let src = c.iter().find(|c| c.id == from)?;
        next(
            src.rect,
            src.group,
            dir,
            &c,
            |_| None,
            |g| g.starts_with("row"),
        )
        .map(|ch| c[ch.index].id.to_string())
    }

    #[test]
    fn moves_in_straight_lines() {
        let g = grid();
        assert_eq!(go(&g, "r1c2", Direction::Right).as_deref(), Some("r1c3"));
        assert_eq!(go(&g, "r1c2", Direction::Left).as_deref(), Some("r1c1"));
        assert_eq!(go(&g, "r1c2", Direction::Up).as_deref(), Some("r0c2"));
        assert_eq!(go(&g, "r1c2", Direction::Down).as_deref(), Some("r2c2"));
    }

    #[test]
    fn stops_at_edges() {
        let g = grid();
        assert_eq!(go(&g, "r0c0", Direction::Up), None);
        assert_eq!(go(&g, "r0c0", Direction::Left), None);
        assert_eq!(go(&g, "r2c4", Direction::Right), None);
        assert_eq!(go(&g, "r2c4", Direction::Down), None);
    }

    #[test]
    fn prefers_in_beam_over_closer_diagonal() {
        // A wide button above-left that's diagonally close, and a card directly
        // above but further away: Up must pick the one in the beam.
        let from = Rect::new(500.0, 500.0, 100.0, 100.0);
        let c = vec![
            Candidate {
                id: "diag",
                rect: Rect::new(380.0, 430.0, 100.0, 50.0),
                group: None,
            },
            Candidate {
                id: "above",
                rect: Rect::new(500.0, 200.0, 100.0, 100.0),
                group: None,
            },
        ];
        let pick =
            next(from, None, Direction::Up, &c, |_| None, |_| false).map(|ch| c[ch.index].id);
        assert_eq!(pick, Some("above"));
    }

    #[test]
    fn remembers_position_when_re_entering_a_row() {
        let g = grid();
        let c = cands(&g);
        // Focus is on r0c1; row1's last-focused card was r1c4.
        let from = c.iter().find(|c| c.id == "r0c1").map(|c| c.rect);
        let pick = from.and_then(|r| {
            next(
                r,
                Some("row0"),
                Direction::Down,
                &c,
                |grp| (grp == "row1").then_some("r1c4"),
                |_| true,
            )
        });
        assert_eq!(
            pick.map(|ch| (c[ch.index].id, ch.from_memory)),
            Some(("r1c4", true))
        );
    }

    #[test]
    fn memory_is_not_used_within_the_same_row() {
        let g = grid();
        let c = cands(&g);
        let from = c.iter().find(|c| c.id == "r1c1").map(|c| c.rect);
        let pick = from.and_then(|r| {
            next(
                r,
                Some("row1"),
                Direction::Right,
                &c,
                |_| Some("r1c4"),
                |_| true,
            )
        });
        assert_eq!(pick.map(|ch| c[ch.index].id), Some("r1c2"));
    }

    #[test]
    fn hidden_elements_are_skipped() {
        let from = Rect::new(0.0, 0.0, 100.0, 100.0);
        let c = vec![
            Candidate {
                id: "hidden",
                rect: Rect::new(120.0, 0.0, 0.0, 0.0),
                group: None,
            },
            Candidate {
                id: "visible",
                rect: Rect::new(300.0, 0.0, 100.0, 100.0),
                group: None,
            },
        ];
        let pick =
            next(from, None, Direction::Right, &c, |_| None, |_| false).map(|ch| c[ch.index].id);
        assert_eq!(pick, Some("visible"));
    }

    #[test]
    fn sidebar_to_content_lands_on_nearest_row() {
        // Settings layout: a section list on the left, rows on the right.
        let from = Rect::new(0.0, 300.0, 300.0, 60.0);
        let c = vec![
            Candidate {
                id: "row-top",
                rect: Rect::new(360.0, 100.0, 900.0, 60.0),
                group: None,
            },
            Candidate {
                id: "row-mid",
                rect: Rect::new(360.0, 300.0, 900.0, 60.0),
                group: None,
            },
            Candidate {
                id: "row-low",
                rect: Rect::new(360.0, 500.0, 900.0, 60.0),
                group: None,
            },
        ];
        let pick =
            next(from, None, Direction::Right, &c, |_| None, |_| false).map(|ch| c[ch.index].id);
        assert_eq!(pick, Some("row-mid"));
    }

    /// Home as the bugs were seen on it: the top bar, the banner's one button
    /// on the left, a full row, a row with one card, and another full row.
    fn home() -> Vec<(String, Rect, String)> {
        let mut v = vec![(
            "hero".to_string(),
            Rect::new(60.0, 400.0, 120.0, 44.0),
            "row-hero".to_string(),
        )];
        for i in 0..5 {
            v.push((
                format!("nav{i}"),
                Rect::new(300.0 + i as f64 * 110.0, 20.0, 100.0, 40.0),
                "row-nav".to_string(),
            ));
        }
        for (row, y, n) in [("full", 520.0, 6), ("short", 860.0, 1), ("last", 1200.0, 6)] {
            for i in 0..n {
                v.push((
                    format!("{row}{i}"),
                    Rect::new(60.0 + i as f64 * 220.0, y, 200.0, 280.0),
                    format!("row-{row}"),
                ));
            }
        }
        v
    }

    #[test]
    fn up_and_down_never_skip_a_line() {
        let g = home();
        assert_eq!(go(&g, "full3", Direction::Up).as_deref(), Some("hero"));
        assert_eq!(go(&g, "full5", Direction::Down).as_deref(), Some("short0"));
        assert_eq!(go(&g, "last5", Direction::Up).as_deref(), Some("short0"));
        assert_eq!(go(&g, "short0", Direction::Down).as_deref(), Some("last0"));
        // From the top bar, down to the banner's button.
        assert_eq!(go(&g, "nav4", Direction::Down).as_deref(), Some("hero"));
    }

    #[test]
    fn left_and_right_stay_in_the_line() {
        let g = home();
        assert_eq!(go(&g, "full5", Direction::Right), None);
        assert_eq!(go(&g, "short0", Direction::Right), None);
        assert_eq!(go(&g, "hero", Direction::Right), None);
        assert_eq!(go(&g, "nav0", Direction::Left), None);
    }

    #[test]
    fn a_short_last_grid_line_comes_before_the_row_below() {
        // Six columns, two cards on the last line, then a row further down.
        let mut g: Vec<_> = (0..8)
            .map(|i| {
                let (x, y) = ((i % 6) as f64 * 220.0, (i / 6) as f64 * 340.0);
                (
                    format!("c{i}"),
                    Rect::new(x, y, 200.0, 300.0),
                    "grid".to_string(),
                )
            })
            .collect();
        g.push((
            "below".to_string(),
            Rect::new(0.0, 700.0, 200.0, 300.0),
            "row".to_string(),
        ));
        assert_eq!(go(&g, "c5", Direction::Down).as_deref(), Some("c7"));
        assert_eq!(go(&g, "c7", Direction::Right), None);
        assert_eq!(go(&g, "c7", Direction::Down).as_deref(), Some("below"));
    }

    #[test]
    fn a_side_column_does_not_hide_the_line_above() {
        // Settings: Up from the first row goes to the top bar, not to the
        // section list beside it, which starts a little higher.
        let g = vec![
            (
                "nav0".to_string(),
                Rect::new(0.0, 20.0, 100.0, 40.0),
                "row-nav".to_string(),
            ),
            (
                "side".to_string(),
                Rect::new(0.0, 100.0, 300.0, 40.0),
                String::new(),
            ),
            (
                "first".to_string(),
                Rect::new(360.0, 160.0, 900.0, 60.0),
                String::new(),
            ),
            (
                "low".to_string(),
                Rect::new(360.0, 600.0, 900.0, 60.0),
                String::new(),
            ),
        ];
        let mut c = cands(&g);
        for x in &mut c {
            x.group = x.group.filter(|g| !g.is_empty());
        }
        let pick = |from: usize, dir| {
            next(c[from].rect, None, dir, &c, |_| None, |g| g == "row-nav").map(|ch| c[ch.index].id)
        };
        assert_eq!(pick(2, Direction::Up), Some("nav0"));
        assert_eq!(pick(3, Direction::Left), Some("side"));
    }
}
