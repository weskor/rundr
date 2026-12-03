//! What generating a walkthrough looks like in the Change view (the work is [`super::generate`]'s): the "Generate walkthrough" button
//! the states with nothing to play carry, the list of phases a run is in (a card in those states, a strip under the header otherwise,
//! with a "Cancel" button either way), the header's icon button once a walkthrough exists, and the notice a run that failed its
//! checks leaves. Kit tokens and components only.

use super::generate::machine::{Event, State};
use super::generate::{asked, phase_label};
use super::ChangeView;
use super::layout::{self, control, space, ty};
use crate::state::Rundr;
use crate::views;
use rune::{El, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit};
use rune_theme_opencode::icons as ic;
use super::plan::Card;
use rundr_explain::generator::Phase;
use rundr_explain::generator::llm::ModelCliError;
use serde_json::Value;

/// The key a script presses the button by (the states' and the header's, only one of which is drawn at once).
pub const GENERATE: &str = "change-generate";
pub const CANCEL: &str = "change-generate-cancel";

/// "Generate walkthrough", the one thing the empty states ask of the person. A press does not take the keyboard (see `view::leaves_keys`): the
/// player's keys stay the view's, and the command has the palette ("Generate walkthrough") for a keyboard.
pub fn button(k: &Kit) -> El {
    let b = Button::new("Generate walkthrough")
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Regular)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(GENERATE);
    super::view::leaves_keys(b)
}

/// The header's icon button for a change that has a walkthrough: it asks before it replaces anything. A press leaves the keyboard with the
/// view (see `view::leaves_keys`), so closing the dialog gives the keys back to it.
pub fn regenerate(s: &Rundr, k: &Kit) -> El {
    let b = IconButton::new(&crate::icons::GENERATE)
        .control_size(super::header::TOOL)
        .variant(IconButtonVariant::GhostMuted)
        .label("Regenerate walkthrough")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(GENERATE);
    let b = super::view::leaves_keys(b);
    views::tip_keys(&s.keymap, b, "Regenerate walkthrough", Some("change.generate"))
}

/// Cancel ends the run, and the button goes with it: pressed, it holds the keyboard, and rune hands the keyboard of a control that leaves to a
/// neighbour (the view's close button), so the press lets go of it (`Tx::blur`) and the card's own keys stay with the view.
fn cancel(k: &Kit) -> El {
    Button::new("Cancel")
        .variant(ButtonVariant::Neutral)
        .control_size(ControlSize::Regular)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| {
            s.change_generate_cancel();
            tx.blur();
        })
        .build(k)
        .key(CANCEL)
}

/// The phases a run has been through, in order, the one it is in last. After the last one said the rest of the way is shown dim: the
/// write, which every run that ends well ends with.
fn rows(v: &ChangeView) -> Vec<(String, Mark)> {
    let Some(seen) = v.generation.seen() else { return Vec::new() };
    let mut out: Vec<(String, Mark)> = Vec::new();
    for (i, p) in seen.iter().enumerate() {
        out.push((phase_label(p), if i + 1 == seen.len() { Mark::Now } else { Mark::Done }));
    }
    if out.is_empty() {
        out.push(("Resolve the change".to_owned(), Mark::Now));
    }
    if !seen.iter().any(|p| p.phase == Phase::Write) {
        out.push(("Write the walkthrough".to_owned(), Mark::Later));
    }
    out
}

/// Who the run asks, for the card's sentence: the CLI and model the model call named (`claude`, `omp (anthropic/claude-sonnet-5-5)`), or what the
/// plan says will be used (`Auto: omp · anthropic/claude-sonnet-5-5`) before the call, or "The model" where neither is known.
pub fn who(s: &Rundr, v: &ChangeView) -> String {
    let call = v.generation.seen().and_then(|seen| seen.iter().rev().find(|p| p.phase == Phase::Call));
    call.map(|p| asked(p).to_owned()).or_else(|| s.walk_plan.ready().map(|plan| plan.label())).unwrap_or_else(|| "The model".to_owned())
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mark {
    Done,
    Now,
    Later,
}

/// The progress list: a mark, a label, one row to a phase.
pub fn progress(v: &ChangeView, k: &Kit) -> El {
    let c = &k.c;
    let mut list = col().key("generate-phases").w_full();
    for (i, (label, mark)) in rows(v).into_iter().enumerate() {
        let lead = match mark {
            Mark::Done => icon(&ic::CHECK, layout::icon::REGULAR).key("done").color(c.icon_muted).a11y_hidden(),
            Mark::Now => views::spinner(k, layout::icon::SMALL).key("now"),
            Mark::Later => el().key("later").size(space::XS, space::XS).radius(k.radius.xs).fill(c.border_muted).a11y_hidden(),
        };
        let color = match mark {
            Mark::Done => c.text_muted,
            Mark::Now => c.text_base,
            Mark::Later => c.text_faint,
        };
        let said = match mark {
            Mark::Done => "done",
            Mark::Now => "now",
            Mark::Later => "next",
        };
        list = list.child(
            row()
                .key(format!("generate-phase-{i}"))
                .h(control::REGULAR)
                .gap(space::SM)
                .items_center()
                .label(format!("{label}, {said}"))
                .child(el().key("lead").size(control::BOX, control::BOX).center().child(lead))
                .child(text(label).font(k.ty.ui).color(color).single_line().key("label")),
        );
    }
    list
}

/// A run in a state with nothing to play: the phases and "Cancel", as the extra of the state's card.
pub fn card_extra(v: &ChangeView, k: &Kit) -> El {
    col().key("generating").gap(space::MD).child(progress(v, k)).child(row().key("generating-actions").child(cancel(k)))
}

/// A run while the player or Review is shown: a strip under the header (the 44 pt header is full at the narrowest window, and a run is a state of the
/// moment, not a notice: it is not a chip) with where the run is, and "Cancel".
pub fn running_strip(v: &ChangeView, k: &Kit) -> Option<El> {
    let c = &k.c;
    let seen = v.generation.seen()?;
    let label = seen.last().map_or_else(|| "Resolve the change".to_owned(), phase_label);
    let strip = row()
        .key("change-generating")
        .w_full()
        .h(layout::row::TALL)
        .px(space::INSET)
        .gap(space::SM)
        .center_y()
        .fill(c.layer_01)
        .label(format!("Generating the walkthrough: {label}"))
        .child(views::spinner(k, layout::icon::SMALL))
        .child(text("Generating the walkthrough").font(ty::card_title(k)).color(c.text_muted).single_line().key("what"))
        .child(text(label).font(k.ty.small).color(c.text_faint).single_line().key("phase"))
        .child(el().key("grow").grow(1.0).min_w(0.0))
        .child(cancel(k));
    Some(col().key("change-generating-strip").w_full().child(strip).child(el().key("change-generating-rule").w_full().h(space::HAIR).fill(c.border_muted)))
}

/// What a run that failed its checks, or that could not use its model CLI, left: said under the header, muted, with the reasons. Gone when the person
/// dismisses it or a new run starts. A failure of the model CLI is the card's own where there are no steps to play (the states with a card show
/// it there), so this strip is for the player alone.
pub fn notice(v: &ChangeView, k: &Kit) -> Option<El> {
    let c = &k.c;
    let body: El = match &v.generation.state {
        State::Summary { reasons } => reasons_notice(k, "The answer failed its checks twice, so this is a summary.", reasons),
        State::Kept { reasons } => reasons_notice(k, "The new answer failed its checks twice, so the walkthrough was kept as it was.", reasons),
        State::Failed(error) if !v.steps().is_empty() => col()
            .key("generate-notice-body")
            .grow(1.0)
            .min_w(0.0)
            .gap(space::SM)
            .child(text("The walkthrough could not be made again, so the current one was kept.").font(ty::card_title(k)).color(c.text_muted).key("head").wrap())
            .child(text(error.explain()).font(k.ty.small).color(c.text_base).key("generate-failure-reason").wrap().selectable(true))
            .child(failure_actions(k, ControlSize::Small)),
        _ => return None,
    };
    let dismiss = IconButton::new(&ic::XMARK_SMALL)
        .control_size(ControlSize::Regular)
        .variant(IconButtonVariant::GhostMuted)
        .label("Dismiss")
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| {
            if let Some(v) = s.change_front().map(str::to_owned).and_then(|id| s.changes.get_mut(&id)) {
                v.generation.send(Event::Dismiss);
            }
        })
        .build(k)
        .key("generate-notice-dismiss");
    Some(
        row()
            .key("generate-notice")
            .w_full()
            .px(space::INSET)
            .py(space::SM)
            .gap(space::MD)
            .items_start()
            .fill(c.layer_01)
            .child(body)
            .child(views::tip(dismiss, "Dismiss")),
    )
}

/// What a run that failed its checks left: the sentence, and the reasons under it (four, then "and N more").
fn reasons_notice(k: &Kit, head: &str, reasons: &[String]) -> El {
    let c = &k.c;
    let mut body = col().key("generate-notice-body").grow(1.0).min_w(0.0).gap(space::XS).child(text(head.to_owned()).font(ty::card_title(k)).color(c.text_muted).key("head").wrap());
    for (i, r) in reasons.iter().take(4).enumerate() {
        body = body.child(text(r.clone()).font(ty::caption(k)).color(c.text_faint).key(format!("reason-{i}")).wrap());
    }
    if reasons.len() > 4 {
        body = body.child(text(format!("and {} more", reasons.len() - 4)).font(k.ty.small).color(c.text_faint).key("more"));
    }
    body
}

/// The key a script presses "Choose model…" by, and "Try again".
pub const CHOOSE_MODEL: &str = "change-choose-model";
pub const TRY_AGAIN: &str = "change-try-again";

/// "Choose model…": the Settings page, at the walkthrough model section. A press leaves the keyboard with the view, as the card's other buttons do.
pub fn choose_model(k: &Kit, size: ControlSize) -> El {
    choose_model_as(k, size, ButtonVariant::Neutral)
}

fn choose_model_as(k: &Kit, size: ControlSize, variant: ButtonVariant) -> El {
    let b = Button::new("Choose model\u{2026}")
        .variant(variant)
        .control_size(size)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("app.settings", serde_json::json!({ "section": crate::settings_page::models::SECTION }), tx))
        .build(k)
        .key(CHOOSE_MODEL);
    super::view::leaves_keys(b)
}

/// What a card (or the notice) offers after a failure of the model CLI: "Choose model…" (the one accent of a card, which has the screen's only
/// `Contrast` button; the small notice has none: "Try again" fails the same way until something else is chosen) and "Try again". Neither takes
/// the keyboard.
pub fn failure_actions(k: &Kit, size: ControlSize) -> El {
    let again = Button::new("Try again")
        .variant(ButtonVariant::Neutral)
        .control_size(size)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(TRY_AGAIN);
    let choose = choose_model_as(k, size, if size == ControlSize::Small { ButtonVariant::Neutral } else { ButtonVariant::Contrast });
    row().key("generate-failure-actions").gap(space::SM).child(choose).child(super::view::leaves_keys(again))
}

/// The text of a failure of the model CLI, selectable for copy: the first line of the reason (who was tried and why it failed) in `body_medium`,
/// and the rest (a line for each CLI tried, the one sentence of what to do) behind "Details". On a raised-by-colour panel, not a border: it is a
/// quote of what the program said.
pub fn failure_text(s: &Rundr, error: &ModelCliError, k: &Kit) -> El {
    let c = &k.c;
    let whole = error.explain();
    let (first, rest) = whole.split_once('\n').map_or((whole.as_str(), ""), |(first, rest)| (first, rest.trim()));
    let mut card = col()
        .key("generate-failure")
        .w_full()
        .padding(space::MD)
        .gap(space::SM)
        .radius(k.radius.md)
        .fill(c.layer_01)
        .child(text(first.to_owned()).font(ty::card_title(k)).color(c.text_base).key("generate-failure-reason").wrap().selectable(true));
    if !rest.is_empty() {
        let open = s.walk_details;
        let details = Button::new("Details")
            .variant(ButtonVariant::GhostMuted)
            .control_size(ControlSize::Small)
            .expanded(open)
            .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| s.walk_details = !s.walk_details)
            .build(k)
            .key("generate-failure-details-toggle");
        card = card.child(row().key("generate-failure-details-row").child(super::view::leaves_keys(details)));
        if open {
            card = card.child(text(rest.to_owned()).font(k.ty.ui).color(c.text_muted).key("generate-failure-details").wrap().selectable(true));
        }
    }
    card
}

/// What will be used, before a run: `Uses omp · anthropic/claude-sonnet-5-5`, found off the UI thread ([`super::plan`]). While it is being found a
/// spinner says so; where nothing can be used the reason is the card's, in full, as a failed run's is. Nothing before the first look (a scene).
pub fn plan_line(s: &Rundr, k: &Kit) -> Option<El> {
    let c = &k.c;
    match s.walk_plan.card() {
        Card::Idle => None,
        Card::Loading => Some(
            row()
                .key("walk-plan")
                .h(control::REGULAR)
                .gap(space::SM)
                .items_center()
                .label("Checking which model will be used")
                .child(views::spinner(k, layout::icon::SMALL))
                .child(text("Checking which model will be used\u{2026}").font(k.ty.ui).color(c.text_faint).single_line()),
        ),
        Card::Ready(plan) => {
            let label = plan.label();
            Some(
                row()
                    .key("walk-plan")
                    .gap(space::SM)
                    .items_center()
                    .label(format!("Uses {label}"))
                    .child(text("Uses").font(k.ty.ui).color(c.text_muted).single_line())
                    .child(text(label).font(ty::row_title(k, true)).color(c.text_base).key("walk-plan-label").wrap().selectable(true)),
            )
        }
        Card::Failed(error) => Some(
            col()
                .key("walk-plan")
                .gap(space::SM)
                .label("No model can be used right now")
                .child(text("No model can be used right now").font(ty::row_title(k, true)).color(c.text_base).key("walk-plan-label"))
                .child(failure_text(s, error, k)),
        ),
    }
}
