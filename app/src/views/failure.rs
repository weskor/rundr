//! The window before the core answers: connecting, or why rundr can't use it.

use crate::state::{Failure, Rundr};
use rune::{El, col, text};
use rune_kit::{Button, ButtonVariant, Kit};
use rundr_ui::{card, theme};

pub fn connecting(k: &Kit) -> El {
    col()
        .key("connecting")
        .w_full()
        .h_full()
        .center()
        .gap(14.0)
        .fill(k.c.bg_deep)
        .window_drag()
        .child(rundr_ui::widgets::spinner(k, 20.0))
        .child(text("Connecting to herdr-core\u{2026}").font(k.ty.ui).color(k.c.text_muted))
}

/// A clear error: what's wrong, the details, what to do, and a way to try again.
pub fn failed(f: &Failure, k: &Kit) -> El {
    let c = &k.c;
    // The failure is a card in the window: raised, as every surface that sits in it is.
    let body = card::clipped(col().padding(24.0).gap(10.0))
        .child(text(f.title.clone()).key("failure-title").font(k.ty.body_medium).color(c.text_base))
        .child(text(f.detail.clone()).key("failure-detail").font(k.ty.ui).color(c.text_muted).wrap())
        .child(text(f.hint.clone()).key("failure-hint").font(k.ty.ui).color(c.text_base).wrap())
        .child(
            Button::new("Try again")
                .variant(ButtonVariant::Contrast)
                .on_press(|s: &mut Rundr| s.connect())
                .build(k)
                .key("retry"),
        );
    let card = card::raised(theme::pal(k.dark)).key("failure").w(460.0).child(body);
    col().key("failed").w_full().h_full().center().fill(k.c.bg_deep).window_drag().child(card)
}
