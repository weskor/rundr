//! The one switch the window draws (`docs/design-system.md`, "Rules"): the kit's [`Switch`], on in the `text` ink with a `bg_base` knob, as [`crate::checkbox`] is on. The kit's own on-state is the accent
//! fill, which the window keeps for the unread dot. Every switch is built through [`build`]; none calls `Switch::build` itself.

use rune_kit::{Kit, Switch};
use rune::El;
use std::sync::Mutex;

/// The kits made so far, for what they differ by: the dark flag and the three inks the neutral on-state is made of (the accent that is replaced too, so a new accent is a new kit).
static KEPT: Mutex<Vec<(Key, &'static Kit)>> = Mutex::new(Vec::new());

/// What a kit's neutral switch depends on: its dark flag and the three inks.
type Key = (bool, [String; 3]);

/// `k` with the switch's on-state neutral: the track in `text_base`, the knob in `bg_base`. Built once for each theme and accent and kept for the run (a kit is `&'static` in the window).
fn neutral(k: &Kit) -> &'static Kit {
    let key = (k.dark, [k.c.text_base.hex(), k.c.bg_base.hex(), k.c.bg_accent.hex()]);
    let mut kept = KEPT.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, made)) = kept.iter().find(|(have, _)| *have == key) {
        return made;
    }
    let mut made = k.clone();
    (made.c.bg_accent, made.c.knob_on) = (k.c.text_base, k.c.bg_base);
    let made: &'static Kit = Box::leak(Box::new(made));
    kept.push((key, made));
    made
}

/// `switch`, drawn with the neutral on-state.
pub fn build(k: &Kit, switch: Switch) -> El {
    switch.build(neutral(k))
}
