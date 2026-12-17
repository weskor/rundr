//! The Changes view's one bar, 48 pt under the side panel's strip, for all three modes: the mode switch at its left (`rundr_ui::view_bar`: words with counts, words, or three icons),
//! the mode's own controls after it (Review's, the Walkthrough's: their crates draw them; the Overview's are the request's number and what fails in it), then the notices' chips (the
//! popover that lists them is `space r`), a spinner while something is read or written, and the `⋯` menu. The change's title is not in it: it is the Overview's page title and the
//! panel's tab tooltip. What gives way when the panel is narrow, in which order, is `rundr_change::bar`'s: this file measures what each piece takes, asks it what to draw, and
//! draws that. The bar is the same height and in the same place in every mode, so switching modes does not move it.

use super::{ChangeView, request};
use rundr_change::bar::{self as plan, GAP, Id, PAD, Part, Plan};
use rundr_change::{Load, Mode};
use super::frame::busy;
use rundr_ui::layout::bar::BAR_H;
use rundr_ui::view_bar::{self, Item};
use rundr_ui::buttons::CONTROL_H;
use crate::state::Rundr;
use opencode_ui::palette::Pal;
use opencode_ui::popup::Align;
use rundr_ui::tokens::border::line_bottom;
use rune::{El, col, el, row};
use rune_theme_opencode::icons as ic;
use serde_json::json;

/// The `⋯` menu's button and its gap, with the gap before the space that the row has between the controls' run and the tail (every part and the menu carry the gap before them; nothing carries that one), the spinner, and the least the notices take (their warning mark alone, in its chip, with its gap).
const MENU_W: f32 = 2.0 * GAP + 28.0;
const BUSY_W: f32 = GAP + CONTROL_H;
const CHIPS_MIN: f32 = GAP + 30.0;

/// The three modes as the switch shows them, with what follows each name.
pub(crate) fn items(v: Option<&ChangeView>, mode: Mode) -> Vec<Item> {
    let empty = v.is_some_and(|v| matches!(v.all_ref().subject.load, Load::Empty));
    let left = v.filter(|v| v.ready_to_read()).map(|v| v.file_count());
    let (walk_name, walk) = rundr_feature_walkthrough::states::tab(v);
    let item = |mode_name: &'static str, name: &str, count: Option<String>, glyph, tip, active, enabled| Item { mode: mode_name, name: name.to_owned(), count, glyph, tip, active, enabled };
    // A tab that cannot be used says why in its tooltip.
    vec![
        item("review", "Review", left.as_ref().and_then(|c| c.tab()), &ic::REVIEW, if empty { "Review (1): there is nothing to review" } else { "Review (1)" }, mode == Mode::Review, !empty),
        item("walkthrough", walk_name, walk, &rundr_ui::icons::PLAY, if empty { "Walkthrough (2): there is nothing to walk through" } else { "Walkthrough (2)" }, mode == Mode::Walkthrough, !empty),
        item("overview", "Overview", None, &ic::BULLET_LIST, "Overview (3)", mode == Mode::Overview, true),
    ]
}

/// What the bar draws at the width its card has: the plan, and the room the notices' chips have after everything else (they are one chip where they have less than they need whole).
pub fn plan_of(s: &Rundr, v: Option<&ChangeView>, space: &str) -> (Plan, f32) {
    plan_at(s, v, space, v.map_or(0.0, |v| v.browse.tree.card_w))
}

/// [`plan_of`] for a bar `avail` points wide (the stories draw the bar at each width).
fn plan_at(s: &Rundr, v: Option<&ChangeView>, space: &str, avail: f32) -> (Plan, f32) {
    let mode = v.map_or(Mode::Review, |v| v.mode);
    // The switch's form is the width's (the same in every mode); what its form takes is spent before the mode's controls.
    let form = plan::switch_form(avail);
    let mut parts = Vec::new();
    let mut fixed = 2.0 * PAD + MENU_W + view_bar::widths(&items(v, mode))[usize::from(form)];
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
    if let Some(w) = request::width(s, space, k, rundr_change::request::say(mode)).filter(|w| *w > 0.0) {
        parts.push(Part::new(Id::Request, &[GAP + w, 0.0]));
    }
    let notes = v.map(|v| super::notices::list(s, v, space)).unwrap_or_default();
    let notices = !notes.is_empty();
    let kept = fixed + if notices { CHIPS_MIN } else { 0.0 } + if busy(v) && !s.change_is_remote(space) { BUSY_W } else { 0.0 };
    let mut plan = plan::fit(avail, kept, &parts, plan::order(mode)).with(Id::Switch, form);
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
/// The bar: the switch, the mode's controls, and at the right the notices, the spinner and the menu. `layer` takes the popovers of all of them.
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
    bar = bar.child(view_bar::switch::<Rundr>(p, items(v, mode), plan.level(Id::Switch), |s, mode, tx| s.run("change.mode", json!({ "mode": mode }), tx)));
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
    bar = bar.child(el().key("space").grow(1.0).min_w(0.0).a11y_hidden());
    // What stands after the space is one roving toolbar (one Tab stop, ← and → between its controls): the mode's right-hand controls, the request, the notices and the menu.
    let mut tail = row().key("change-tail").gap(GAP).center_y().min_w(0.0).shrink().children(trail);
    // The request's number where the panel's tab does not say it, and what fails in it: pressing that is the Overview at the checks (`request::say`: the Overview has the page).
    if plan.shown(Id::Request) {
        tail = tail.children(request::link(s, space, rundr_ui::theme::kit(p.dark), rundr_change::request::say(mode)));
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
