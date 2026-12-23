//! The window before the core answers: connecting (a wait), or why rundr can't use it (a failure), both the one composition of `rundr_ui::problem`.

use crate::state::{Failure, Rundr};
use rundr_feature_updates::{Ask, Phase, engine};
use rune::{El, Tx, col};
use rune_kit::Kit;
use rundr_ui::problem::{Failed, Waiting};
use rundr_ui::{card, theme, tokens};

/// The first launch, with nothing saved to draw: the wait, on the window's ground.
pub fn connecting(k: &Kit) -> El {
    col().key("connecting").w_full().h_full().fill(tokens::colors(k.dark).deep).window_drag().child(Waiting::<Rundr>::new("connecting-wait", "Connecting to the terminal service\u{2026}").build(k))
}

/// A clear error: what happened, what to do, the command that shows why, and a way to try again.
pub fn failed(s: &Rundr, f: &Failure, k: &Kit) -> El {
    col().key("failed").w_full().h_full().center().fill(tokens::colors(k.dark).deep).window_drag().child(card_of(s, f, k))
}

/// The same card over the saved window, which it dims: the window was there, and the core could not be used (`boot`).
pub fn over(s: &Rundr, f: &Failure, k: &Kit, layer: &mut Vec<El>) {
    layer.extend(opencode_ui::widgets::modal("boot-failed", theme::pal(k.dark), card_of(s, f, k), None));
}

fn card_of(s: &Rundr, f: &Failure, k: &Kit) -> El {
    let mut failed = Failed::<Rundr>::new("failure", &f.title, &f.hint).detail(&f.detail).hugging(tokens::space::S7);
    if let Some(command) = &f.command {
        failed = failed.command(command);
    }
    // A core that asks for a newer rundr leaves nothing but this card: the version that is ready is installed from it.
    let failed = match &s.toolbox.updates.phase {
        Phase::Ready { version } if f.old_rundr => failed.fix("failure-update", &format!("Update to rundr {version}"), |s: &mut Rundr, _: &mut Tx| engine::ask(s, Ask::Restart)),
        _ => failed.fix("retry", "Try again", |s: &mut Rundr, tx: &mut Tx| s.connect(tx.clock())),
    };
    let body = failed
        .quiet("quit", "Quit", |s: &mut Rundr, tx: &mut Tx| s.run("app.quit", serde_json::Value::Null, tx))
        .build(k);
    // The failure is a card in the window: raised, as every surface that sits in it is.
    // It hugs its content (the composition has its own top and bottom padding); a long detail scrolls inside the 480 pt it is held to.
    card::raised(theme::pal(k.dark)).key("failure").w(520.0).max_h(480.0).child(card::clipped(col().w_full()).child(body))
}
