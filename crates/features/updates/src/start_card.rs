//! The window before the core answers: connecting (a wait), why rundr can't use it (a failure), or herdr-core being installed or updated (a wait again), all the one composition of `rundr_ui::problem`.
//! The machine is `rundr_shell::boot`; what Install and Update do is `rundr_core::setup`.

use crate::{Ask, Phase, UpdatesHost, engine};
use rundr_core::hc::{Failure, Fix};
use rundr_shell::boot::State;
use rundr_ui::problem::{Failed, Waiting};
use rundr_ui::tokens::{self, space};
use rundr_ui::{card, stale, theme};
use rune::{El, Tx, col};
use rune_kit::Kit;

/// What the cards ask of the window.
pub trait StartHost: UpdatesHost {
    fn start_state(&self) -> &State;

    /// The same, for a scene to set.
    fn start(&mut self) -> &mut State;

    /// "Try again": a new connection.
    fn start_again(&mut self, now: f64);

    /// Install or Update, whichever the failure offers.
    fn start_repair(&mut self);
}

/// The window with nothing saved to draw: the card alone, on the window's ground.
pub fn alone<H: StartHost>(s: &H, k: &Kit) -> Option<El> {
    let ground = || col().w_full().h_full().fill(tokens::colors(k.dark).deep).window_drag();
    match s.start_state() {
        State::Connecting => Some(ground().key("connecting").child(stale::now(|| Waiting::<H>::new("connecting-wait", "Connecting to the terminal service\u{2026}").build(k)))),
        State::Failed { behind: false, .. } | State::Repairing { behind: false, .. } => Some(ground().key("failed").center().children(card_of(s, k))),
        _ => None,
    }
}

/// The same card over the saved window, which it dims: the window was there, and the core could not be used (`boot`).
pub fn over<H: StartHost>(s: &H, k: &Kit, layer: &mut Vec<El>) {
    if let (State::Failed { behind: true, .. } | State::Repairing { behind: true, .. }, Some(card)) = (s.start_state(), card_of(s, k)) {
        layer.extend(opencode_ui::widgets::modal("boot-failed", theme::pal(k.dark), card, None));
    }
}

fn card_of<H: StartHost>(s: &H, k: &Kit) -> Option<El> {
    let quit = |s: &mut H, tx: &mut Tx| s.run("app.quit", serde_json::Value::Null, tx);
    // The card is about now, not about the saved window: its mark has its ink, and turns while it waits.
    let body = stale::now(|| match s.start_state() {
        State::Failed { failure, .. } => Some(failed(s, failure).quiet("quit", "Quit", quit).build(k)),
        State::Repairing { fix, .. } => {
            let (line, meanwhile) = match fix {
                Fix::Install => ("Installing the terminal service\u{2026}", "Your terminals open when it is done."),
                _ => ("Updating the terminal service\u{2026}", "Your terminals keep running."),
            };
            Some(Waiting::<H>::new("repairing", line).meanwhile(meanwhile).hugging(space::S7).quiet("quit", "Quit", quit).build(k))
        }
        _ => None,
    })?;
    // The failure is a card in the window: raised, as every surface that sits in it is.
    // It hugs its content (the composition has its own top and bottom padding); a long detail scrolls inside the 480 pt it is held to.
    Some(card::raised(theme::pal(k.dark)).key("failure").w(space::W_EMPTY).max_h(480.0).child(card::clipped(col().w_full()).child(body)))
}

/// A clear error: what happened, what to do, the command that shows why or does it by hand, and the button that puts it right, or tries again.
fn failed<H: StartHost>(s: &H, f: &Failure) -> Failed<H> {
    let mut card = Failed::<H>::new("failure", &f.title, &f.hint).detail(&f.detail).hugging(space::S7);
    if let Some(command) = &f.command {
        card = card.command(command);
    }
    match (f.fix, &s.updates().phase) {
        (Some(Fix::Install), _) => card.fix("failure-install", "Install", |s: &mut H, _: &mut Tx| s.start_repair()),
        (Some(Fix::Update), _) => card.fix("failure-update-core", "Update", |s: &mut H, _: &mut Tx| s.start_repair()),
        // A core that asks for a newer rundr leaves nothing but this card: the version that is ready is installed from it.
        (Some(Fix::Rundr), Phase::Ready { version }) => card.fix("failure-update", &format!("Update to rundr {version}"), |s: &mut H, _: &mut Tx| engine::ask(s, Ask::Restart)),
        _ => card.fix("retry", "Try again", |s: &mut H, tx: &mut Tx| s.start_again(tx.clock())),
    }
}
