//! What a pointer at a point would drop on: a pure function of the geometry, as OpenCode's `drag/hit.rs` is. Returns the target's drawing, the
//! intent a release would run and, for a tab, the tab it is held over that the dwell would arm (`CombineTabs`).

use super::{Geometry, Indicator, Intent, Rect, Source, SpaceRow};
use crate::geometry::{drop_preview, drop_zone};

pub struct Hit {
    pub indicator: Option<Indicator>,
    pub intent: Option<Intent>,
    /// The tab under the pointer, in the part of it away from the seams: held there for the dwell, a drop combines.
    pub candidate: Option<String>,
}

impl Hit {
    fn none() -> Hit {
        Hit { indicator: None, intent: None, candidate: None }
    }
}

/// The gap the strip leaves between tabs (the kit's): a seam is its middle.
const GAP: f32 = 6.0;

fn contains(r: Rect, at: [f32; 2]) -> bool {
    at[0] >= r[0] && at[0] <= r[0] + r[2] && at[1] >= r[1] && at[1] <= r[1] + r[3]
}

/// Whether the pointer is on the strip's band. Past its right end (a pointer carried beyond the window's edge, which it keeps while the button is down) is the
/// strip's end, as it is for a tab dragged along a native strip.
fn on_strip(g: &Geometry, at: [f32; 2]) -> bool {
    g.strip.is_some_and(|s| at[0] >= s[0] && at[1] >= s[1] && at[1] <= s[1] + s[3])
}

pub fn hit_test(source: &Source, g: &Geometry, at: [f32; 2], armed: Option<&str>) -> Hit {
    match source {
        Source::Tab { tab, shown, alone } => hit_tab(tab, *shown, *alone, g, at, armed),
        Source::Pane { pane, only } => hit_pane(pane, *only, g, at),
        Source::Space { space } => hit_space(space, g, at),
    }
}

/// A space's row dragged over the rows of its list (`accepts`: the ones in a list that may be reordered). It lands among the rows that take turns with it: the rows
/// of the same parent (a checkout among the checkouts, a worktree among its checkout's), each a block of itself and the rows nested under it. The gap the pointer is nearest is where
/// it would land, drawn as a line across the rows. Where it already is, a drop changes nothing, and over another level's rows there is no target: no line, no intent.
fn hit_space(space: &str, g: &Geometry, at: [f32; 2]) -> Hit {
    let rows: Vec<&SpaceRow> = g.spaces.iter().filter(|r| r.accepts).collect();
    let Some(me) = rows.iter().find(|r| r.space == space) else { return Hit::none() };
    // The blocks that take turns with it, top to bottom, each with the rect of all its rows.
    let mut blocks: Vec<(&str, Rect)> = rows
        .iter()
        .filter(|r| r.parent == me.parent)
        .map(|r| {
            let rect = rows.iter().filter(|n| n.parent.as_deref() == Some(r.space.as_str())).fold(r.rect, |a, n| join(a, n.rect));
            (r.space.as_str(), rect)
        })
        .collect();
    blocks.sort_by(|a, b| a.1[1].total_cmp(&b.1[1]));
    let (Some(mine), Some(first), Some(last)) = (blocks.iter().position(|b| b.0 == space), blocks.first(), blocks.last()) else { return Hit::none() };
    // Past the last row, a list's own rows give the pointer room (the end of the list); the worktrees of one checkout end where the checkout's block ends.
    let slack = if me.parent.is_some() { 6.0 } else { 16.0 };
    if at[0] < first.1[0] - 8.0 || at[0] > first.1[0] + first.1[2] + 8.0 || at[1] < first.1[1] - slack || at[1] > last.1[1] + last.1[3] + slack {
        return Hit::none();
    }
    // The gap: before the first block whose middle the pointer is above, else after the last.
    let gap = blocks.iter().position(|b| at[1] < b.1[1] + b.1[3] / 2.0).unwrap_or(blocks.len());
    // Where the block ends up once it has left its own place.
    if (if gap > mine { gap - 1 } else { gap }) == mine {
        return Hit::none();
    }
    let (y, target, before) = match blocks.get(gap) {
        Some(b) => (b.1[1], b.0, true),
        None => (last.1[1] + last.1[3], last.0, false),
    };
    Hit { indicator: Some(Indicator::RowLine { x: first.1[0], y, w: first.1[2] }), intent: Some(Intent::MoveSpace { space: space.to_owned(), target: target.to_owned(), before }), candidate: None }
}

/// The smallest rect that holds both.
fn join(a: Rect, b: Rect) -> Rect {
    let (x, y) = (a[0].min(b[0]), a[1].min(b[1]));
    [x, y, (a[0] + a[2]).max(b[0] + b[2]) - x, (a[1] + a[3]).max(b[1] + b[3]) - y]
}

fn hit_tab(tab: &str, shown: bool, alone: bool, g: &Geometry, at: [f32; 2], armed: Option<&str>) -> Hit {
    if let Some(row) = g.spaces.iter().find(|r| contains(r.rect, at)) {
        if !row.accepts || alone {
            return Hit::none();
        }
        return Hit {
            indicator: Some(Indicator::JoinSpace { space: row.space.clone(), rect: row.rect }),
            intent: Some(Intent::JoinSpace { tab: tab.to_owned(), space: row.space.clone() }),
            candidate: None,
        };
    }
    if on_strip(g, at) {
        return hit_strip_for_tab(tab, g, at, armed);
    }
    // A tab dropped on the edge of a pane of the tab on screen splits that tab with it; its own panes are no target, and the middle of a pane is none.
    if !shown {
        for (id, rect) in &g.panes {
            let Some(zone) = drop_zone(*rect, at) else { continue };
            let Some(edge) = zone else { return Hit::none() };
            return Hit {
                indicator: Some(Indicator::Zone { pane: id.clone(), edge: Some(edge), rect: drop_preview(*rect, Some(edge)) }),
                intent: Some(Intent::SplitInto { tab: tab.to_owned(), pane: id.clone(), edge }),
                candidate: None,
            };
        }
    }
    Hit::none()
}

/// Which gap of the strip the pointer is at: the tab it is before or after, and `before`.
fn seam(g: &Geometry, at: [f32; 2]) -> Option<(usize, bool)> {
    let (first, last) = (g.tabs.first()?, g.tabs.last()?);
    if at[0] < first.1[0] {
        return Some((0, true));
    }
    if at[0] > last.1[0] + last.1[2] {
        return Some((g.tabs.len() - 1, false));
    }
    if let Some(i) = g.tabs.iter().position(|(_, r)| at[0] >= r[0] && at[0] <= r[0] + r[2]) {
        let r = g.tabs[i].1;
        return Some((i, at[0] < r[0] + r[2] / 2.0));
    }
    // In a gap: before the tab that follows it.
    g.tabs.iter().position(|(_, r)| r[0] > at[0]).map(|i| (i, true))
}

fn line(r: Rect, before: bool) -> Indicator {
    Indicator::Line { x: if before { r[0] - GAP / 2.0 } else { r[0] + r[2] + GAP / 2.0 }, y: r[1] + 4.0, h: (r[3] - 8.0).max(8.0) }
}

fn hit_strip_for_tab(tab: &str, g: &Geometry, at: [f32; 2], armed: Option<&str>) -> Hit {
    let Some((i, before)) = seam(g, at) else { return Hit::none() };
    let (anchor, rect) = (&g.tabs[i].0, g.tabs[i].1);
    if anchor == tab {
        return Hit::none();
    }
    // Over the part of another tab away from its seams, held: the two combine.
    let over = at[0] >= rect[0] && at[0] <= rect[0] + rect[2];
    let centre = over && at[0] >= rect[0] + rect[2] * 0.2 && at[0] <= rect[0] + rect[2] * 0.8;
    if centre && armed == Some(anchor.as_str()) {
        return Hit {
            indicator: Some(Indicator::CombineTab { tab: anchor.clone(), rect }),
            intent: Some(Intent::CombineTabs { source: tab.to_owned(), target: anchor.clone() }),
            candidate: None,
        };
    }
    let candidate = centre.then(|| anchor.clone());
    // Where it already is, a drop changes nothing: no line, no intent.
    let me = g.tabs.iter().position(|(id, _)| id == tab);
    let noop = me.is_some_and(|m| if before { i == m + 1 } else { i + 1 == m });
    if noop {
        return Hit { indicator: None, intent: None, candidate };
    }
    Hit { indicator: Some(line(rect, before)), intent: Some(Intent::PlaceTab { tab: tab.to_owned(), anchor: anchor.clone(), before }), candidate }
}

fn hit_pane(pane: &str, only: bool, g: &Geometry, at: [f32; 2]) -> Hit {
    for (id, rect) in &g.panes {
        if id == pane {
            continue;
        }
        let Some(zone) = drop_zone(*rect, at) else { continue };
        return Hit {
            indicator: Some(Indicator::Zone { pane: id.clone(), edge: zone, rect: drop_preview(*rect, zone) }),
            intent: Some(Intent::MovePane { pane: pane.to_owned(), target: id.clone(), edge: zone }),
            candidate: None,
        };
    }
    // On the strip a pane header becomes a tab, between two (a pane alone in its tab already is one).
    if !only && on_strip(g, at) {
        let Some((i, before)) = seam(g, at) else { return Hit::none() };
        let (anchor, rect) = (&g.tabs[i].0, g.tabs[i].1);
        return Hit { indicator: Some(line(rect, before)), intent: Some(Intent::PaneToTab { pane: pane.to_owned(), anchor: anchor.clone(), before }), candidate: None };
    }
    Hit::none()
}
