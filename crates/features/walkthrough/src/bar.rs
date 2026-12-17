//! Walkthrough's controls in the Changes view's one bar (`rundr_change::bar`): the steps button (`Step 2 of 4 ▾`, or `2/4 ▾`), the previous and next step, the speaker, "Open in
//! Review" (the player's), and the Read | Play pair; while a walkthrough is being written, Cancel in place of the arrows. They were three 48 pt heads of their own (the list's,
//! the folded page's and the player's two panes'); they are the bar's now, so switching modes does not move it and the code starts under one bar.

use crate::prelude::*;
use rundr_change::bar::{GAP, Id, Part, Plan};
use rundr_ui::buttons::{CONTROL_H, icon_button};
use rundr_settings::WalkLayout;
use opencode_ui::palette::Pal;
use opencode_ui::style::UI_MED;
use opencode_ui::style::INSTANT;
use rune::{El, Tx, el, icon, row, text};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// Whether the bar has walkthrough controls: the change is read, its source is the range, and a walkthrough with steps is there to read or play.
pub fn applies<V: WalkViews>(v: &Change<V>) -> bool {
    v.on_range() && v.ready_to_read() && v.lesson.walkthrough.is_some() && !v.steps().is_empty()
}

/// The words of the steps button, whole or short. Where the steps' list is folded into the button (the card is under 900), the button is also where the person sees how many are done.
pub fn steps_words<V: WalkViews>(v: &Change<V>, short: bool) -> String {
    let count = v.steps().len();
    let done = if crate::stepsview::list_shown(v) { String::new() } else { format!(" \u{b7} {} done", v.step_count().done) };
    match (v.lesson.walk.closing, short) {
        (true, false) => format!("After step {count}{done}"),
        (true, true) => format!("{count}/{count}"),
        (false, false) => format!("Step {} of {count}{done}", v.lesson.walk.step + 1),
        (false, true) => format!("{}/{count}", v.lesson.walk.step + 1),
    }
}

fn said(words: &str, style: rune::TextStyle) -> f32 {
    rune::text::measure(words, &[], style, None).0
}

/// What the controls take in each form, and what does not give way.
pub fn parts<H: WalkHost>(s: &H, v: &CV<H>) -> (Vec<Part>, f32) {
    let button = |short| GAP + 2.0 * 10.0 + said(&steps_words(v, short), UI_MED) + 4.0 + 16.0;
    let mut parts = vec![Part::new(Id::Steps, &[button(false), button(true)])];
    // The arrows stay while a walkthrough is written again: the person is still reading the old one (its Cancel is a row of the list).
    parts.push(Part::new(Id::Arrows, &[GAP + 56.0, 0.0]));
    if s.voice().supported {
        parts.push(Part::new(Id::Speak, &[GAP + 28.0, 0.0]));
    }
    if !s.walk_is_read() {
        parts.push(Part::new(Id::Open, &[GAP + 2.0 * 11.0 + OPEN_ICON + 6.0 + said("Open in Review", UI_MED) + SEPARATE, GAP + 28.0 + SEPARATE, 0.0]));
    }
    parts.push(Part::new(Id::Read, &[GAP + crate::stepsview::pair_w(), GAP + crate::stepsview::toggle_w()]));
    (parts, unseen(v).iter().flatten().count() as f32 * (GAP + rundr_ui::caveat::SIZE))
}

/// What the model did not see whole of the change, as the caveats say it: hunks left out of its prompt for size and hunks it saw only the start of. A figure that is the whole of
/// the change says nothing; a walkthrough that is not is never read as one. They are marks after the controls, in room that does not give way.
fn unseen<V: WalkViews>(v: &Change<V>) -> [Option<(&'static str, String)>; 2] {
    let (Some(w), Some(index)) = (v.lesson.walkthrough.as_ref(), v.subject.index.as_ref()) else { return [None, None] };
    let unseen = w.meta.unseen_hunks(index);
    [rundr_change::caveat::omitted(&unseen.omitted).map(|what| (rundr_change::caveat::KEY_OMITTED, what)), rundr_change::caveat::cut(&unseen.cut).map(|what| (rundr_change::caveat::KEY_CUT, what))]
}

/// What the rule between "Open in Review" and the layout pair takes after the button: its own gap in the row, 6 pt either side of a hairline.
const SEPARATE: f32 = GAP + 2.0 * 6.0 + rundr_ui::tokens::border::HAIR;
const OPEN_ICON: f32 = 16.0;

/// "Open in Review": a ghost button with its arrow, so it is read as a way out of the player, not a third layout.
fn open_in_review(p: &Pal) -> El {
    let b = row()
        .key("walk-code-open")
        .h(CONTROL_H)
        .px(11.0)
        .gap(6.0)
        .center()
        .radius(rundr_ui::tokens::radius::CONTROL)
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label("Open in Review")
        .child(icon(&ic::ARROW_UP_RIGHT, OPEN_ICON).color(p.icon_muted).a11y_hidden())
        .child(text("Open in Review").font(UI_MED).color(p.text));
    rundr_ui::buttons::member(b, p)
}

pub struct Controls {
    pub lead: Vec<El>,
    pub trail: Vec<El>,
}

/// The controls as `plan` says. `layer` takes the steps popover.
pub fn controls<H: WalkHost>(s: &H, v: &CV<H>, p: &'static Pal, plan: &Plan, layer: &mut Vec<El>) -> Controls {
    let read = s.walk_is_read();
    let layout = if read { WalkLayout::Read } else { WalkLayout::Play };
    let keys = if read { ["read-prev", "read-next-step"] } else { ["walk-prev", "walk-next"] };
    crate::stepsview::popover_layer(s, v, p, layer);
    let mut lead = vec![crate::stepsview::menu_button::<H>(v, p, plan.level(Id::Steps) == 1)];
    if plan.shown(Id::Arrows) {
        lead.push(crate::stepsview::arrows(s, v, p, keys));
    }
    if plan.shown(Id::Speak) {
        lead.extend(crate::readview::speaker(s, v, p));
    }
    let nk = rundr_ui::theme::kit(p.dark);
    lead.extend(unseen(v).into_iter().flatten().map(|(key, what)| rundr_ui::caveat::mark(nk, key, what)));
    let mut trail = Vec::new();
    if !read && plan.level(Id::Open) < 2 {
        let label = "Open this step in Review";
        let open = if plan.level(Id::Open) == 0 {
            open_in_review(p)
        } else {
            rundr_ui::buttons::member(icon_button(p, "walk-code-open", &ic::CODE, "Open in Review", CONTROL_H, false), p)
        };
        let open = open.on_press(|s: &mut H, tx: &mut Tx| {
            s.run("change.walk", json!({ "to": "open" }), tx);
            tx.blur();
        });
        trail.push(rundr_ui::widgets::help_keys(rundr_ui::widgets::tip(open, label), ["Enter"]));
        // What leaves the player is set apart from the Read | Play pair, which is a choice of layout.
        trail.push(el().key("walk-open-rule").w(rundr_ui::tokens::border::HAIR).h(16.0).mx(6.0).fill(p.border).a11y_hidden());
    }
    trail.push(if plan.level(Id::Read) == 0 { crate::stepsview::layout_pair(s, p, layout) } else { crate::stepsview::layout_toggle(s, p, layout) });
    // The controls after the switch are one roving group: one Tab stop, ← and → between them.
    let lead = vec![rundr_ui::roving::toolbar(row().key("walk-lead").gap(GAP).center_y().shrink().min_w(0.0).children(lead), "Walkthrough bar")];
    Controls { lead, trail }
}
