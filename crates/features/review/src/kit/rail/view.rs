//! The rail drawn: the track with its bands and ticks, the thumb (a live value: a scroll moves it with no build), the crosshair and the tooltip under the pointer, and the handlers that turn the pointer into
//! [`Event`]s and a jump. Beside the kit's view, never over it: the diff column is a row of the view and the rail, so the kit's scroll bar (its own pill at the view's right edge) keeps its place.

use super::index::{BUCKETS, Index, Kind, TICKS, frac_to_bucket, frac_to_tick, nearest_band, nearest_tick};
use super::thumb::{aim, top_row};
use super::{Event, Key, MIN_COLUMN_W, MIN_ROWS, State, WIDTH, jump};
use crate::kit::{drawn, find};
use crate::prelude::*;
use opencode_code_view::HEADER_H;
use opencode_ui::palette::Pal;
use rundr_change::codeview::DIFF_KEY;
use rundr_ui::tokens::border::{Borders, line_bottom};
use rundr_ui::tokens::elevation::Elevated;
use rundr_ui::tokens::{colors, radius, ty};
use rune::memo::memo;
use rune::{Drag, El, Phase, PointerEvent, Tx, col, el, row, text};
use rune_kit::diff::DiffState;

/// The thinnest a band is drawn.
const MIN_BAND_H: f32 = 2.0;
/// The key of the strip, and of the row it shares with the diff.
pub(in crate::kit) const HOST_KEY: &str = "chg-diff-host";
const RAIL_KEY: &str = "chg-rail";
const TRACK_KEY: &str = "chg-rail-track";

/// The rail of the view of `space`, and the tooltip under the pointer, to stand beside the diff; `None` where there is nothing to show: a diff shorter than the rail is worth, all of it in view, a column
/// too narrow, or nothing changed. `column_w` is the width the diff and the rail share, as the last frame laid it out.
pub(in crate::kit) fn build<H: ReviewHost>(v: &CV<H>, space: &str, p: &'static Pal, column_w: Option<f32>) -> Option<(El, Option<El>)> {
    let st = drawn(v);
    let total = st.row_count();
    if total < MIN_ROWS || column_w.is_some_and(|w| w < MIN_COLUMN_W) {
        return None;
    }
    let vis = st.visible_rows();
    if !vis.is_empty() && vis.start == 0 && vis.end >= total {
        return None;
    }
    let doc = &v.views.review().kit;
    let rail = &doc.rail;
    let key = Key::new(st, doc.files_gen, v.body.diffs, doc.cards_seen, doc.find.rev());
    rail.ensure(key, st, || (super::notes(doc), find::hits(&doc.find)));
    let cache = rail.cache.borrow();
    let idx = cache.as_ref().filter(|i| !i.is_empty())?;

    let track_key = TRACK_KEY;
    if rail.viewport.track_h.get() <= 0.0 && let Some(h) = rune::memo::layout_with(track_key, |r| r[3]).filter(|h| h.is_finite() && *h > 0.0) {
        rail.viewport.track_h.set(h);
    }
    let state = rail.state();
    let scrubbing = matches!(state, State::Scrubbing { .. });
    if !scrubbing || rail.viewport.thumb_h() <= 0.0 {
        rail.viewport.seed(st, true);
    }
    let track = rail.viewport.track_h.get();
    let c = colors(p.dark);

    // The strip is one memo: a window build with nothing changed here is a key compare, not a tree of elements for the commit to flatten again. What it reads is in its version.
    let (kind, frac) = match state {
        State::Idle => (0u8, 0u32),
        State::Hovering { frac, .. } => (1, frac.to_bits()),
        State::Scrubbing { frac, .. } => (2, frac.to_bits()),
    };
    let version = (p as *const Pal as usize, idx.key, track.round() as i32, kind, frac, rail.viewport_id());
    let strip = memo(RAIL_KEY, version, || {
        let markers = memo(format!("{RAIL_KEY}-markers"), (p as *const Pal as usize, idx.key, track.round() as i32, scrubbing), || markers(p, idx, track, scrubbing));
        let fill = match (p.dark, scrubbing) {
            (true, true) => 0.14,
            (true, false) => 0.09,
            (false, true) => 0.11,
            (false, false) => 0.07,
        };
        let thumb = el().key("thumb").absolute(0.0, 0.0).live_rect(&rail.viewport.thumb).radius(radius::MARK).fill(p.text.alpha(fill)).edge(if scrubbing { c.border_strong } else { c.border }).a11y_hidden();
        let crosshair = match state {
            State::Hovering { frac, .. } | State::Scrubbing { frac, .. } if track > 1.0 => {
                let y = (frac.clamp(0.0, 1.0) * (track - 1.0)).round();
                Some(el().key("crosshair").pin(Some(1.0), Some(y), Some(1.0), None).h(1.0).fill(p.text.alpha(if scrubbing { 0.55 } else { 0.35 })).a11y_hidden())
            }
            _ => None,
        };

        let (on_layout, on_hover, on_move, on_drag) = (space.to_owned(), space.to_owned(), space.to_owned(), space.to_owned());
        let scroll = format!("{DIFF_KEY}/scroll-scroll-area/scroll");
        let viewport = rail.viewport();
        let track_el = col()
            .key(track_key)
            .w(WIDTH)
            .grow(1.0)
            .min_h(0.0)
            .fill(p.code_bg)
            .rule_start(c.border_muted)
            .role("navigation")
            .label("Where the changes are")
            .wheel_scrolls(scroll)
            .on_layout_tx(move |s: &mut H, r: [f32; 4], tx: &mut Tx| {
                let moved = s.view(&on_layout).is_some_and(|v| viewport.on_track_height(r[3], drawn(v)));
                if !moved {
                    tx.live_only();
                }
            })
            .on_hover_change(move |s: &mut H, inside: bool, tx: &mut Tx| {
                if inside {
                    return tx.live_only();
                }
                let Some(v) = s.view_mut(&on_hover) else { return };
                let fx = v.views.review_mut().kit.rail.step(Event::Leave);
                if !fx.redraw {
                    tx.live_only();
                }
            })
            .on_pointer_move_local(move |s: &mut H, ev: PointerEvent, tx: &mut Tx| {
                let Some(v) = s.view_mut(&on_move) else { return };
                let frac = norm(ev.y, ev.h);
                let rail = &mut v.views.review_mut().kit.rail;
                let row = rail.click_row(frac);
                if !rail.step(Event::Move { frac, row }).redraw {
                    tx.live_only();
                }
            })
            .on_drag(move |s: &mut H, d: &mut Drag, tx: &mut Tx| dragged(s, &on_drag, d, tx))
            .child(markers)
            .child(thumb)
            .children(crosshair);
        // The kit's sticky file header (on: `kit_view` does not turn it off) is as wide as the diff; the rail leaves the header's own height to a cap in the header's ground, so the header reads as one bar across.
        let cap = line_bottom(el().key("header-cap").w(WIDTH).h(HEADER_H).fill(p.bg_base), c.border).a11y_hidden();
        col().w(WIDTH).h_full().child(cap).child(track_el)
    });
    Some((strip, tooltip(p, st, idx, state, track, column_w.unwrap_or(0.0), HEADER_H)))
}

fn norm(y: f32, h: f32) -> f32 {
    if y.is_finite() && h.is_finite() && h > 0.0 { (y / h).clamp(0.0, 1.0) } else { 0.0 }
}

/// The bands, the notes' ticks and find's, laid on the track `track` tall.
fn markers(p: &Pal, idx: &Index, track: f32, active: bool) -> El {
    let layer = el().key("markers").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).a11y_hidden();
    if track <= 1.0 {
        return layer;
    }
    let c = colors(p.dark);
    let rect = |key: String, x: f32, y: f32, w: f32, h: f32, fill| el().key(key).absolute(x, y).size(w, h).radius(radius::MARK).fill(fill);
    let alpha = if active { 0.94 } else { 0.78 };
    let (add, del) = (p.diff.add_bar.alpha(alpha), p.diff.del_bar.alpha(alpha));
    let scale = track / BUCKETS as f32;
    let mut out = Vec::with_capacity(idx.bands.len() + idx.notes.len() + idx.finds.len());
    for (i, band) in idx.bands.iter().enumerate() {
        let top = (f32::from(band.start) * scale).floor();
        let h = (f32::from(band.end.saturating_sub(band.start)) * scale).max(MIN_BAND_H).ceil().min((track - top).max(0.0));
        if h <= 0.0 {
            continue;
        }
        match band.kind {
            Kind::Added => out.push(rect(format!("b{i}"), 4.0, top, 6.0, h, add)),
            Kind::Removed => out.push(rect(format!("b{i}"), 4.0, top, 6.0, h, del)),
            // Side by side (removed, added) so a mixed hunk stays two colours in both themes.
            Kind::Mixed => {
                out.push(rect(format!("bd{i}"), 4.0, top, 3.0, h, del));
                out.push(rect(format!("ba{i}"), 7.0, top, 3.0, h, add));
            }
        }
    }
    let scale = (track - 2.0).max(0.0) / (TICKS - 1) as f32;
    let at = |bucket: u8, h: f32| (f32::from(bucket) * scale).round().clamp(0.0, (track - h).max(0.0));
    for (i, t) in idx.notes.iter().enumerate() {
        out.push(rect(format!("n{i}"), 2.0, at(t.bucket, 2.0), 10.0, 2.0, c.interactive));
    }
    for (i, t) in idx.finds.iter().enumerate() {
        let (h, fill) = if t.active { (3.0, c.warning) } else { (2.0, c.warning.alpha(0.82)) };
        out.push(rect(format!("f{i}"), 1.0, at(t.bucket, h), 12.0, h, fill));
    }
    layer.children(out)
}

/// Where the pointer is: the file and line it is over, a dot when a note or a match is near, and the counts of the band it is in.
fn tooltip(p: &Pal, st: &DiffState, idx: &Index, state: State, track: f32, column_w: f32, top: f32) -> Option<El> {
    let (frac, at) = match state {
        State::Hovering { frac, row } | State::Scrubbing { frac, row, .. } => (frac, row),
        State::Idle => return None,
    };
    if track <= 1.0 {
        return None;
    }
    let meta = st.row_meta(at)?;
    let files = st.files();
    let path = files.get(meta.file)?.path();
    let several = st.only().is_none() && files.len() > 1;
    let name = path.rsplit_once('/').map_or(path, |(_, n)| n);
    let line = meta.new_line.or(meta.old_line).map(|n| format!("L{n}"));
    let (bucket, tick) = (frac_to_bucket(frac), frac_to_tick(frac));
    let band = nearest_band(&idx.bands, bucket);
    let (adds, dels) = band.map_or((0, 0), |b| (b.adds, b.dels));
    let (noted, found) = (nearest_tick(&idx.notes, tick).is_some(), nearest_tick(&idx.finds, tick).is_some());
    let c = colors(p.dark);

    let name_max = (column_w * 0.55).clamp(110.0, 180.0);
    let file = || text(name.to_owned()).font(ty::COUNT).color(p.text).max_w(name_max).shrink().min_w(0.0).truncate_fade();
    let count = |s: String, ink| text(s).dir(rune::Direction::Ltr).font(ty::SMALL).color(ink);
    let mut body = row().gap(6.0).center_y().min_w(0.0);
    if let Some(dot) = noted.then_some(c.interactive).or_else(|| found.then_some(c.warning)) {
        body = body.child(el().size(5.0, 5.0).radius(radius::round(5.0)).fill(dot).a11y_hidden());
    }
    if several {
        body = body.child(file());
    }
    match line {
        Some(l) if several => body = body.child(text(l).font(ty::SMALL).color(p.muted)),
        Some(l) => body = body.child(text(l).font(ty::COUNT).color(p.text)),
        None if !several => body = body.child(file()),
        None => {}
    }
    if adds > 0 {
        body = body.child(count(format!("+{adds}"), c.success_text));
    }
    if dels > 0 {
        body = body.child(count(format!("\u{2212}{dels}"), c.danger_text));
    }
    let y = top + (frac.clamp(0.0, 1.0) * track - 12.0).clamp(4.0, (track - 28.0).max(4.0));
    let max_w = (column_w - WIDTH - 14.0).clamp(160.0, 280.0);
    Some(row().key("chg-rail-tip").pin(None, Some(y), Some(WIDTH + 6.0), None).max_w(max_w).px(7.0).py(4.0).radius(radius::CONTROL).fill(p.layer1).floating(p).a11y_hidden().child(body))
}

/// A press, a move and a release on the track, as the rail's events and the jump they ask.
fn dragged<H: ReviewHost>(s: &mut H, space: &str, d: &Drag, tx: &mut Tx) {
    let Some(v) = s.view_mut(space) else { return };
    if d.phase == Phase::Up {
        let rail = &mut v.views.review_mut().kit.rail;
        let was = matches!(rail.state(), State::Scrubbing { .. });
        if !rail.step(Event::Release).redraw {
            tx.live_only();
        }
        if was {
            s.change_remember(tx);
        }
        return;
    }
    let (event, instant) = {
        let st = drawn(v);
        let rail = &v.views.review().kit.rail;
        let known = rail.viewport.track_h.get();
        let track = if d.h.is_finite() && d.h > 1.0 { d.h } else { known };
        if track <= 1.0 || !d.y.is_finite() {
            return tx.live_only();
        }
        let total = st.row_count();
        let span = rail.viewport.span(st);
        match d.phase {
            Phase::Down => {
                let (top, h, overflows) = rail.viewport.thumb_on(st, track);
                if !overflows {
                    return tx.live_only();
                }
                let y = d.y.clamp(0.0, track);
                let frac = norm(y, track);
                let travel = (track - h).max(0.0);
                let event = if (top..=top + h).contains(&y) {
                    // Taking hold of the thumb moves nothing: the view stays where it is, and the pointer carries it from here.
                    let held = if travel > 0.5 { (top / travel).clamp(0.0, 1.0) } else { 0.0 };
                    Event::Press { frac, row: top_row(total, span, held), grab: y - top, track, jump: false }
                } else if let Some(row) = rail.marker_row(frac) {
                    Event::Press { frac, row, grab: h / 2.0, track, jump: true }
                } else {
                    // Anywhere else on the track centres the thumb on the pointer.
                    Event::Press { frac, row: top_row(total, span, aim(y, h / 2.0, h, track)), grab: h / 2.0, track, jump: true }
                };
                (event, false)
            }
            _ => {
                let State::Scrubbing { grab, track: locked, .. } = rail.state() else { return tx.live_only() };
                // The thumb is as tall as it is drawn; the track as tall as when the press was, unless it was laid out again since.
                let track = if known > 1.0 && (known - locked).abs() >= 0.5 { known } else { locked };
                let (_, h, _) = rail.viewport.thumb_on(st, track);
                (Event::Drag { frac: norm(d.y.clamp(0.0, track), track), row: top_row(total, span, aim(d.y, grab, h, track)) }, true)
            }
        }
    };
    let fx = v.views.review_mut().kit.rail.step(event);
    if let Some(row) = fx.jump {
        jump::to_row(v, row, instant, tx);
        if !instant {
            s.change_remember(tx);
        }
    } else if !fx.redraw {
        tx.live_only();
    }
}
