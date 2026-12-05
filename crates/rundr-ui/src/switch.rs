//! The one switch the window draws (`docs/design-system.md`, "Rules"): the kit's [`Switch`], on in the `text` ink with a `bg_base` knob, as [`crate::checkbox`] is on. The kit's own on-state is the accent
//! fill, which the window keeps for the unread dot. Every switch is built through [`build`]; none calls `Switch::build` itself.

use rune::{Color, El};
use rune_kit::{Kit, Switch};
use std::cell::RefCell;

/// What a kit's neutral switch depends on: its dark flag and the three inks (the accent that is replaced too, so a new accent is a new kit).
type Key = (bool, [Color; 3]);

thread_local! {
    /// The kits made so far on this (the window's) thread, for what they differ by. A few: one for each theme and accent the run has used.
    static KEPT: RefCell<Vec<(Key, &'static Kit)>> = const { RefCell::new(Vec::new()) };
}

/// `k` with the switch's on-state neutral: the track in `text_base`, the knob in `bg_base`. Built once for each theme and accent and kept for the run (a kit is `&'static` in the window). A switch is drawn every
/// frame: finding the kit compares three colours, and takes no lock and makes no string.
fn neutral(k: &Kit) -> &'static Kit {
    let key = (k.dark, [k.c.text_base, k.c.bg_base, k.c.bg_accent]);
    KEPT.with_borrow_mut(|kept| {
        if let Some((_, made)) = kept.iter().find(|(have, _)| *have == key) {
            return *made;
        }
        let mut made = k.clone();
        (made.c.bg_accent, made.c.knob_on) = (k.c.text_base, k.c.bg_base);
        let made: &'static Kit = Box::leak(Box::new(made));
        kept.push((key, made));
        made
    })
}

/// `switch`, drawn with the neutral on-state.
pub fn build(k: &Kit, switch: Switch) -> El {
    switch.build(neutral(k))
}
