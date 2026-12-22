//! The Changes view's one bar, 48 pt under the side panel's strip, for all three modes. The strip above it says which view is shown ([`items`]: Review, Walkthrough, Overview); the bar holds
//! only what acts on that view: the mode's own controls at its left (Review's, the Walkthrough's: their crates draw them; the Overview's are the request and its checks), then the notices'
//! chips (the popover that lists them is `space r`), a spinner while something is read or written, and the `⋯` menu. The change's title is not in it: it is the Overview's page title and
//! that view's tooltip. What gives way when the panel is narrow, in which order, is `rundr_change::bar`'s: this file measures what each piece takes, asks it what to draw, and draws that.
//! The bar is the same height and in the same place in every mode, so switching modes does not move what is under it.

use super::{ChangeView, request};
use rundr_change::bar::{self as plan, GAP, Id, PAD, Part, Plan};
use rundr_change::{Load, Mode};
use super::frame::busy;
use rundr_ui::layout::bar::BAR_H;
use rundr_feature_side::view::ViewTab;
use rundr_ui::buttons::CONTROL_H;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::popup::Align;
use rundr_ui::tokens::border::line_bottom;
use rune::{El, col, el, row};
use rune_theme_opencode::icons as ic;

/// The `⋯` menu's button and its gap, with the gap before the space that the row has between the controls' run and the tail (every part and the menu carry the gap before them; nothing carries that one), the spinner, and the least the notices take (their warning mark alone, in its chip, with its gap).
const MENU_W: f32 = 2.0 * GAP + 28.0;
const BUSY_W: f32 = GAP + CONTROL_H;
const CHIPS_MIN: f32 = GAP + 30.0;

/// The three modes as the panel's strip shows them (`rundr_feature_side::view`), with what follows each name. A view that cannot be used says why in its tooltip.
pub(crate) fn items(s: &Rundr, space: &str) -> Vec<ViewTab> {
    let v = s.changes.get(space);
    let mode = v.map_or(Mode::Review, |v| v.mode);
    let empty = v.is_some_and(|v| matches!(v.all_ref().subject.load, Load::Empty));
    let left = v.filter(|v| v.ready_to_read()).map(|v| v.file_count());
    let (walk_name, walk) = rundr_feature_walkthrough::states::tab(v);
    let review_tip = match left.as_ref().and_then(|c| c.tab_tip()) {
        _ if empty => "Review (1): there is nothing to review".to_owned(),
        Some(counts) => format!("Review (1)\n{counts}"),
        None => "Review (1)".to_owned(),
    };
    let walk_tip = if empty { "Walkthrough (2): there is nothing to walk through" } else { "Walkthrough (2)" };
    let item = |of: Mode, key: &'static str, name: &str, count: Option<String>, glyph, tip: String| ViewTab { mode: key, name: name.to_owned(), count, glyph, tip, dot: of == Mode::Review && s.sends.any_unseen(), active: mode == of, enabled: !empty || of == Mode::Overview };
    vec![
        item(Mode::Review, "review", "Review", left.and_then(|c| c.tab()), &ic::REVIEW, review_tip),
        item(Mode::Walkthrough, "walkthrough", walk_name, walk, &rundr_ui::icons::PLAY, walk_tip.to_owned()),
        item(Mode::Overview, "overview", "Overview", s.request_info(space).map(rundr_explain::forge::reference), &ic::BULLET_LIST, request::said(s, space, "Overview (3)")),
    ]
}

/// What the bar draws at the width its card has: the plan, and the room the notices' chips have after everything else (they are one chip where they have less than they need whole).
pub fn plan_of(s: &Rundr, v: Option<&ChangeView>, space: &str) -> (Plan, f32) {
    plan_at(s, v, space, v.map_or(0.0, |v| v.browse.tree.card_w))
}

/// [`plan_of`] for a bar `avail` points wide (the stories draw the bar at each width).
fn plan_at(s: &Rundr, v: Option<&ChangeView>, space: &str, avail: f32) -> (Plan, f32) {
    let mode = v.map_or(Mode::Review, |v| v.mode);
    let mut parts = Vec::new();
    let mut fixed = 2.0 * PAD + MENU_W;
    if let Some(v) = v.filter(|v| v.ready_to_read()) {
        let (mine, kept) = match mode {
            Mode::Review => rundr_feature_review::review::parts(s, v),
            Mode::Walkthrough if rundr_feature_walkthrough::bar::applies(v) => rundr_feature_walkthrough::bar::parts(s, v),
            _ => (Vec::new(), 0.0),
        };
        parts.extend(mine);
        fixed += kept;
    }
    let k = rundr_ui::theme::kit(s.dark());
    if let Some(w) = request::failing_w(s, space, k).filter(|_| mode != Mode::Overview) {
        parts.push(Part::new(Id::Request, &[GAP + w, 0.0]));
    }
    let notes = v.map(|v| super::notices::list(s, v, space)).unwrap_or_default();
    let notices = !notes.is_empty();
    let kept = fixed + if notices { CHIPS_MIN } else { 0.0 } + if busy(v) && !s.change_is_remote(space) { BUSY_W } else { 0.0 };
    let mut plan = plan::fit(avail, kept, &parts, plan::order(mode));
    let room = |plan: &Plan| {
        let used: f32 = kept - if notices { CHIPS_MIN } else { 0.0 } + parts.iter().map(|p| p.widths.get(usize::from(plan.level(p.id))).or(p.widths.last()).copied().unwrap_or(0.0)).sum::<f32>();
        (avail - used - GAP).max(0.0)
    };
    // The words of the viewed toggle give way to the notices' own: a notice is said whole before a control says more than its icon.
    if notices && plan.level(Id::Viewed) == 0 && room(&plan) < super::notices::whole_w(k, &notes) {
        plan = plan.with(Id::Viewed, 1);
    }
    let room = room(&plan);
    (plan, room)
}

/// The notices (newer commits, a walkthrough out of date, files changed on disk) as chips, and the one popover that lists
/// them with their buttons, in OpenCode's list look under the chips while it is open (`space r`). Nothing is started by it: its buttons do.
fn notices(s: &Rundr, v: &ChangeView, p: &'static Pal, space: &str, layer: &mut Vec<El>, room: f32) -> Option<El> {
    let notices = super::notices::list(s, v, space);
    if notices.is_empty() {
        return None;
    }
    let nk = rundr_ui::theme::kit(p.dark);
    let chips = row().key("change-notices-trigger").child(super::notices::chips(nk, &notices, room));
    if s.changes.notices.is_open_for(space) {
        let body = col().key(super::notices::POPOVER).role("dialog").label("Notices").w(360.0).padding(12.0).child(super::notices::body(nk, &notices));
        rundr_ui::list::under(s, p, super::notices::POPOVER, "change-notices-trigger", Align::End, "Notices", body, |s: &mut Rundr| s.change_notices_close(), true, layer);
    }
    Some(chips)
}
/// The bar: the mode's controls, and at the right the notices, the spinner and the menu. `layer` takes the popovers of all of them.
pub fn build(s: &Rundr, v: Option<&ChangeView>, space: &str, layer: &mut Vec<El>) -> El {
    build_at(s, v, space, layer, v.map_or(0.0, |v| v.browse.tree.card_w))
}

/// [`build`] for a bar `avail` points wide.
pub fn build_at(s: &Rundr, v: Option<&ChangeView>, space: &str, layer: &mut Vec<El>, avail: f32) -> El {
    let p = rundr_feature_review::pal(s);
    let k = rundr_ui::theme::kit(s.dark());
    let mode = v.map_or(Mode::Review, |v| v.mode);
    let (plan, room) = plan_at(s, v, space, avail);
    let mut bar = line_bottom(row().key("change-header").w_full().h(BAR_H).px(PAD).gap(GAP).center_y(), p.border);
    let mut trail = Vec::new();
    if let Some(v) = v.filter(|v| v.ready_to_read()) {
        match mode {
            Mode::Review => {
                let c = rundr_feature_review::review::controls(s, k, v, space, p, &plan, layer);
                bar = bar.children(c.lead);
                trail = c.trail;
            }
            Mode::Walkthrough if rundr_feature_walkthrough::bar::applies(v) => {
                let c = rundr_feature_walkthrough::bar::controls(s, v, p, &plan, layer);
                bar = bar.children(c.lead);
                trail = c.trail;
            }
            _ => {}
        }
    }
    if mode == Mode::Overview {
        bar = bar.children(request::state(s, space, k));
    }
    bar = bar.child(el().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    // What stands after the space is one roving toolbar (one Tab stop, ← and → between its controls): the mode's right-hand controls, the request, the notices and the menu.
    let mut tail = row().key("change-tail").gap(GAP).center_y().min_w(0.0).shrink().children(trail);
    // What fails in the request (the strip's Overview has its number): pressing it is the Overview at the checks.
    if mode != Mode::Overview && plan.shown(Id::Request) {
        tail = tail.children(request::failing(s, space, k));
    }
    if let Some(chips) = v.and_then(|v| notices(s, v, p, space, layer, room)) {
        tail = tail.child(chips);
    }
    // The ring turns while the change is read, a walkthrough is written, or (on the Overview) the request is read.
    let reading = v.is_some_and(|v| v.mode == Mode::Overview) && s.request_detail(space).is_some_and(|d| d.fetch == rundr_change::request::Fetch::Loading);
    if (busy(v) && !s.change_is_remote(space)) || reading {
        tail = tail.child(row().key("change-busy").size(CONTROL_H, CONTROL_H).center().role("status").label("Working").child(rundr_ui::motion::loading(rundr_ui::widgets::spinner(rundr_ui::theme::kit(p.dark), 16.0))));
    }
    // Closing the view is the side region's: its tab's cross and its close button.
    bar.child(rundr_ui::roving::toolbar(tail.child(super::menu::build(s)), "Changes bar"))
}
