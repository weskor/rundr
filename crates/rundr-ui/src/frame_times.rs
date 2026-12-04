//! "Developer: frame times": a small card over the window's bottom right with what the last second of frames cost (CPU: the update and the encode rune reports), as a graph, its p50, p95 and max against the
//! budget, how many of those frames built the view again, and what animated (the commits that asked a motion, `motion::played`). OpenCode keeps the same numbers always on, in a file (`shell/diag`); rundr shows
//! them, for whoever builds it: a debug build, or `RUNDR_DEVELOPER=1` (`rundr_perf::frames`). It draws nothing and asks for nothing while it is off, and it never asks for a frame: it shows what the window drew
//! last, and updates when the window draws. The GPU's own time is not in these numbers.

use crate::tokens::border::Borders as _;
use crate::tokens::{elevation::Elevated as _, radius, space, ty};
use opencode_ui::palette::Pal;
use rundr_perf::frames::{self, BUDGET_MS, Kind};
use rune::{El, col, el, row, text};

/// The graph's height in points, and what its full height stands for.
const GRAPH_H: f32 = 48.0;
const GRAPH_MS: f64 = 16.7;

/// The card, over the window, while the overlay is on.
pub fn overlay(p: &'static Pal, layer: &mut Vec<El>) {
    if !frames::is_on() {
        return;
    }
    let s = frames::stats();
    let line = |key: &'static str, words: String, ink| text(words).key(key).font(ty::UI_SMALL_TNUM).color(ink).single_line();
    let played: Vec<String> = crate::motion::Reason::ALL.iter().filter(|r| crate::motion::played(**r) > 0).map(|r| format!("{} \u{d7}{}", r.name(), crate::motion::played(*r))).collect();
    let animating = if played.is_empty() { "nothing has animated".to_owned() } else { played.join(", ") };
    let bars: Vec<El> = frames::held()
        .iter()
        .enumerate()
        .map(|(i, f)| {
            let ms = f.update_ms + f.encode_ms;
            let ink = match (f.kind, ms) {
                (Kind::Drawn, ms) if ms > BUDGET_MS => p.danger,
                (Kind::Drawn, ms) if ms > BUDGET_MS / 2.0 => p.warning,
                (Kind::Drawn, _) => p.accent,
                _ => p.icon_faint,
            };
            el().key(format!("bar-{i}")).w(3.0).h(((ms / GRAPH_MS).min(1.0) as f32 * GRAPH_H).max(1.0)).radius(radius::MARK).fill(ink)
        })
        .collect();
    // The 4 ms line the CPU work is held to (half of a 120 Hz frame) is the graph's rule.
    let rule_y = GRAPH_H - (BUDGET_MS / 2.0 / GRAPH_MS) as f32 * GRAPH_H;
    let graph = row().key("frame-graph").h(GRAPH_H).gap(0.0).items_end().children(bars).child(el().key("frame-budget").absolute(0.0, rule_y).w_full().h(0.5).fill(p.q.border_strong).a11y_hidden());
    let card = col()
        .key("frame-times")
        .w(space::W_PREVIEW + 64.0)
        .padding(space::S4)
        .gap(space::S3)
        .radius(radius::CARD_INNER)
        .fill(p.layer1)
        .edge(p.border)
        .floating(p)
        .role("status")
        .label("Frame times")
        .child(text("Frame times (CPU, last second)").key("frame-title").font(ty::UI_MED).color(p.text).single_line())
        .child(graph)
        .child(line("frame-p", format!("p50 {:.2} \u{b7} p95 {:.2} \u{b7} max {:.2} ms (budget 4 \u{b7} 8.3)", s.p50, s.p95, s.max), p.muted))
        .child(line("frame-n", format!("{} drawn \u{b7} {} built the view \u{b7} {} timer only", s.drawn, s.built, s.unchanged), p.muted))
        .child(line("frame-a", format!("animating: {animating}"), p.faint));
    layer.push(el().key("frame-times-layer").pin(None, None, Some(space::INSET), Some(space::INSET)).child(card));
}
