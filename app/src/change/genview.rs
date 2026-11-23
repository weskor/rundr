//! What generating a walkthrough looks like in the Change view (the work is [`super::generate`]'s): the "Generate walkthrough" button
//! the states with nothing to play carry, the list of phases a run is in (a card in those states, a strip under the header otherwise,
//! with a "Cancel" button either way), the header's icon button once a walkthrough exists, and the notice a run that failed its
//! checks leaves. Kit tokens and components only.

use super::generate::{Last, asked, phase_label};
use super::ChangeView;
use crate::state::Rundr;
use crate::views;
use rune::{El, TextStyle, Tx, col, el, icon, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize, IconButton, IconButtonVariant, Kit, Spinner};
use rune_theme_opencode::icons as ic;
use rundr_explain::generator::Phase;
use serde_json::Value;

/// The key a script presses the button by (the states' and the header's, only one of which is drawn at once).
pub const GENERATE: &str = "change-generate";
pub const CANCEL: &str = "change-generate-cancel";

/// "Generate walkthrough", the one thing the empty states ask of the person.
pub fn button(k: &Kit) -> El {
    Button::new("Generate walkthrough")
        .variant(ButtonVariant::Contrast)
        .control_size(ControlSize::Regular)
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(GENERATE)
}

/// The header's icon button for a change that has a walkthrough: it asks before it replaces anything.
pub fn regenerate(s: &Rundr, k: &Kit) -> El {
    let b = IconButton::new(&crate::icons::REGENERATE)
        .control_size(ControlSize::Large)
        .variant(IconButtonVariant::GhostMuted)
        .label("Regenerate walkthrough")
        .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.run("change.generate", Value::Null, tx))
        .build(k)
        .key(GENERATE);
    views::tip_keys(&s.keymap, b, "Regenerate walkthrough", Some("change.generate"))
}

fn cancel(k: &Kit) -> El {
    Button::new("Cancel")
        .variant(ButtonVariant::Ghost)
        .control_size(ControlSize::Small)
        .on_press(|s: &mut Rundr| s.change_generate_cancel())
        .build(k)
        .key(CANCEL)
}

/// The phases a run has been through, in order, the one it is in last. After the last one said the rest of the way is shown dim: the
/// write, which every run that ends well ends with.
fn rows(v: &ChangeView) -> Vec<(String, Mark)> {
    let Some(run) = v.generation.run.as_ref() else { return Vec::new() };
    let mut out: Vec<(String, Mark)> = Vec::new();
    for (i, p) in run.seen.iter().enumerate() {
        out.push((phase_label(p), if i + 1 == run.seen.len() { Mark::Now } else { Mark::Done }));
    }
    if out.is_empty() {
        out.push(("Resolve the change".to_owned(), Mark::Now));
    }
    if !run.seen.iter().any(|p| p.phase == Phase::Write) {
        out.push(("Write the walkthrough".to_owned(), Mark::Later));
    }
    out
}

/// Who the run asks, for the card's sentence: the CLI and model the model call named (`claude`, `omp (anthropic/claude-sonnet-5-5)`), or
/// "The model" before the call.
pub fn who(v: &ChangeView) -> String {
    let call = v.generation.run.as_ref().and_then(|run| run.seen.iter().rev().find(|p| p.phase == Phase::Call));
    call.map_or_else(|| "The model".to_owned(), |p| asked(p).to_owned())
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
    let mut list = col().key("generate-phases").w_full().gap(2.0);
    for (i, (label, mark)) in rows(v).into_iter().enumerate() {
        let lead = match mark {
            Mark::Done => icon(&crate::icons::CHECK, 16.0).key("done").color(c.icon_muted).a11y_hidden(),
            Mark::Now => Spinner::new().size(14.0).color(c.icon_accent).build(k).key("now"),
            Mark::Later => el().key("later").size(4.0, 4.0).radius(k.radius.xs).fill(c.border_weak).a11y_hidden(),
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
                .h(24.0)
                .gap(8.0)
                .items_center()
                .label(format!("{label}, {said}"))
                .child(el().key("lead").size(16.0, 16.0).center().child(lead))
                .child(text(label).font(k.ty.ui).color(color).single_line().key("label")),
        );
    }
    list
}

/// A run in a state with nothing to play: the phases and "Cancel", as the extra of the state's card.
pub fn card_extra(v: &ChangeView, k: &Kit) -> El {
    col().key("generating").gap(12.0).child(progress(v, k)).child(row().key("generating-actions").child(cancel(k)))
}

/// A run while the player or Review is shown: a strip under the header (as "Newer commits available" is: the 44 pt header is full at the
/// narrowest window) with where the run is, and "Cancel".
pub fn running_strip(v: &ChangeView, k: &Kit) -> Option<El> {
    let c = &k.c;
    let run = v.generation.run.as_ref()?;
    let label = run.seen.last().map_or_else(|| "Resolve the change".to_owned(), phase_label);
    let strip = row()
        .key("change-generating")
        .w_full()
        .h(32.0)
        .px(14.0)
        .gap(10.0)
        .center_y()
        .fill(c.layer_01)
        .label(format!("Generating the walkthrough: {label}"))
        .child(Spinner::new().size(14.0).color(c.icon_accent).build(k))
        .child(text("Generating the walkthrough").font(k.ty.small_medium).color(c.text_muted).single_line().key("what"))
        .child(text(label).font(k.ty.small).color(c.text_faint).single_line().key("phase"))
        .child(el().key("grow").grow(1.0).min_w(0.0))
        .child(cancel(k));
    Some(col().key("change-generating-strip").w_full().child(strip).child(el().key("change-generating-rule").w_full().h(1.0).fill(c.border_weak)))
}

/// What a run that failed its checks left: said under the header, with the reasons, muted. Gone when the person dismisses it or a
/// new run starts.
pub fn notice(v: &ChangeView, k: &Kit) -> Option<El> {
    let c = &k.c;
    let Last::Checks { reasons, kept } = v.generation.last.as_ref()?;
    let head = if *kept { "The new answer failed its checks twice, so the walkthrough was kept as it was." } else { "The answer failed its checks twice, so this is a summary." };
    let mut body = col().key("generate-notice-body").grow(1.0).min_w(0.0).gap(2.0).child(text(head).font(k.ty.small_medium).color(c.text_muted).key("head").wrap());
    for (i, r) in reasons.iter().take(4).enumerate() {
        body = body.child(text(r.clone()).font(TextStyle { ..k.ty.small }).color(c.text_faint).key(format!("reason-{i}")).wrap());
    }
    if reasons.len() > 4 {
        body = body.child(text(format!("and {} more", reasons.len() - 4)).font(k.ty.small).color(c.text_faint).key("more"));
    }
    let dismiss = IconButton::new(&ic::XMARK_SMALL)
        .control_size(ControlSize::Regular)
        .variant(IconButtonVariant::GhostMuted)
        .label("Dismiss")
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| {
            if let Some(v) = s.change_front().map(str::to_owned).and_then(|id| s.changes.get_mut(&id)) {
                v.generation.last = None;
            }
        })
        .build(k)
        .key("generate-notice-dismiss");
    Some(
        row()
            .key("generate-notice")
            .w_full()
            .px(14.0)
            .py(8.0)
            .gap(12.0)
            .items_start()
            .fill(c.layer_01)
            .child(body)
            .child(views::tip(dismiss, "Dismiss")),
    )
}
