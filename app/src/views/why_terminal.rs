//! The panel of what rundr sees in one terminal (`why_panel`): what it is (an agent or not), the last status report and its age, what the screen says (the pattern that matched, quoted, or the
//! input line it found), whether the input line is empty and the screen steady, and what each way of typing into it would do right now. It is OpenCode's Large dialog preset
//! (`change::next::dialog`); its footer is Close (the button it opens on) and the one filled button, "Copy details", which puts the same answer as `rundr automation why` prints on the clipboard.

use rundr_automations::why::Diagnosis;

use crate::change::next::dialog::{self, Spec, cancel, primary};
use crate::change::next::dialogs::{focusable, window};
use crate::state::Rundr;
use crate::why_panel::Panel;
use opencode_ui::dialog::DialogSize;
use opencode_ui::palette::Pal;
use opencode_ui::style::UI;
use rune::{El, Tx, col, row, text};

/// The width of the column of what is looked at ("Input line empty").
const LABEL: f32 = 150.0;

fn fact(p: &'static Pal, key: String, label: &str, value: &str) -> El {
    row()
        .key(key)
        .w_full()
        .gap(12.0)
        .items_start()
        .child(text(label.to_owned()).font(UI.lh(20.0)).color(p.muted).w(LABEL))
        .child(text(value.to_owned()).font(UI.lh(20.0)).color(p.text).wrap().grow(1.0).min_w(0.0).selectable(true))
}

fn answer(p: &'static Pal, d: &Diagnosis) -> El {
    let mut body = col().key("why-body").w_full().gap(4.0);
    for (n, (label, value)) in d.facts().iter().enumerate() {
        body = body.child(fact(p, format!("why-fact-{n}"), label, value));
    }
    body = body.child(text("What each way of typing would do now".to_owned()).key("why-decisions-title").font(UI.lh(20.0)).color(p.muted).w_full().pt(12.0));
    for (n, decision) in d.decisions.iter().enumerate() {
        body = body.child(
            col()
                .key(format!("why-decision-{n}"))
                .w_full()
                .gap(0.0)
                .child(text(decision.who).font(UI.lh(20.0)).color(p.muted).wrap().w_full())
                .child(text(decision.words.clone()).font(UI.lh(20.0)).color(p.text).wrap().w_full().selectable(true)),
        );
    }
    if let Some(hint) = &d.hint {
        body = body.child(text(hint.clone()).key("why-hint").font(UI.lh(20.0)).color(p.muted).wrap().w_full().pt(12.0));
    }
    body
}

/// The dialog, or nothing when the panel is closed.
pub fn dialog(s: &Rundr, p: &'static Pal) -> Vec<El> {
    let body = match &s.why {
        Panel::Closed => return Vec::new(),
        Panel::Looking { .. } | Panel::Reading { .. } => col().key("why-body").w_full().child(text("Looking at the terminal\u{2026}".to_owned()).key("why-looking").font(UI.lh(20.0)).color(p.muted).w_full()),
        Panel::Shown(d) => answer(p, d),
    };
    let mut spec = Spec::new("why-terminal", "What rundr sees in this terminal".to_owned(), DialogSize::Large, Rundr::why_close).body(body).own_keys().button(focusable(p, cancel(p, "why-close", "Close", Rundr::why_close)).autofocus());
    if s.why.diagnosis().is_some() {
        spec = spec.button(focusable(p, primary(p, "why-copy", "Copy details", |s: &mut Rundr, tx: &mut Tx| s.why_copy(tx))));
    }
    dialog::layer(s, p, window(s), spec)
}
