//! The one switch the window draws (`docs/design-system.md`, "Rules"): the kit's [`Switch`], on in the `text` ink with a `bg_base` knob, as [`crate::checkbox`] is on. The kit's own on-state is the accent
//! fill, which the window keeps for the unread dot. Every switch is built through [`build`]; none calls `Switch::build` itself.

use crate::tokens::space;
use rune::El;
use rune_kit::{Kit, Switch};
use std::cell::RefCell;

thread_local! {
    /// The neutral kits made so far on this (the window's) thread, for the kit each was made from, found by its address. A few: one for each theme, contrast and accent the run has used.
    static KEPT: RefCell<Vec<(*const Kit, &'static Kit)>> = const { RefCell::new(Vec::new()) };
    /// The same for [`quiet`]'s.
    static QUIET: RefCell<Vec<(*const Kit, &'static Kit)>> = const { RefCell::new(Vec::new()) };
}

/// `k` with the switch's on-state neutral: the track in `text_base`, the knob in `bg_base`. Built once for each kit and kept for the run. Every kit the window draws with is `&'static` and made once for each configuration (`theme::kit`), so
/// a new theme, contrast or accent is a new address and never finds the neutral kit of another configuration's inks. A switch is drawn every frame: finding the kit compares addresses, and takes no lock and makes no string.
fn neutral(k: &Kit) -> &'static Kit {
    KEPT.with_borrow_mut(|kept| made(kept, k, |c| (c.c.bg_accent, c.c.knob_on) = (k.c.text_base, k.c.bg_base)))
}

/// `k` with the off knob in the `faint` ink too, for [`quiet`].
fn quiet_kit(k: &Kit) -> &'static Kit {
    QUIET.with_borrow_mut(|kept| made(kept, k, |c| (c.c.knob, c.c.layer_04) = (k.c.text_faint, k.c.layer_03)))
}

/// The kit `kept` has for `k`, or a copy of it that `change` made.
fn made(kept: &mut Vec<(*const Kit, &'static Kit)>, k: &Kit, change: impl FnOnce(&mut Kit)) -> &'static Kit {
    if let Some((_, made)) = kept.iter().find(|(have, _)| std::ptr::eq(*have, k)) {
        return made;
    }
    let mut made = k.clone();
    change(&mut made);
    let made: &'static Kit = Box::leak(Box::new(made));
    kept.push((std::ptr::from_ref(k), made));
    made
}

/// `switch`, drawn with the neutral on-state. The kit's track is 36 by 16; the element a pointer meets (the switch's own, which takes the press and carries the role) is `HIT` (24 pt) high, centred on the track,
/// and takes no more room (a negative margin of the 4 pt it adds above and below): only where the pointer lands changes.
pub fn build(k: &Kit, switch: Switch) -> El {
    let extra = (space::HIT - TRACK_H) / 2.0;
    switch.build(neutral(k)).preserve_focus_on_press(true).h(space::HIT).my(-extra)
}

/// [`build`] for a list with a switch on every row: flat, on in the `muted` ink and off in a fainter one, so a column of switches is not the brightest thing beside the names it belongs to, and one that is
/// on is still brighter than one that is off.
pub fn quiet(k: &Kit, switch: Switch) -> El {
    build(quiet_kit(k), switch.flat().track_on_color(k.c.text_muted))
}

/// The kit's compact track's height (`Switch` at its default size: 36 by 16).
const TRACK_H: f32 = 16.0;

#[cfg(test)]
mod tests {
    use super::*;

    /// Two kits that share the inks the neutral kit replaces (`text_base`, `bg_base`, `bg_accent`) and differ in another (a contrast or a theme that moves `border_base` only) are two neutral kits: a switch never
    /// draws with the other's inks.
    #[test]
    fn a_kit_that_differs_in_an_ink_the_switch_keeps_gets_its_own_neutral_kit() {
        let a = crate::theme::kit(true);
        let mut other = a.clone();
        other.c.border_base = a.c.text_faint;
        let b: &'static Kit = Box::leak(Box::new(other));
        assert_eq!((a.c.text_base.hex(), a.c.bg_base.hex(), a.c.bg_accent.hex()), (b.c.text_base.hex(), b.c.bg_base.hex(), b.c.bg_accent.hex()));
        assert_ne!(a.c.border_base.hex(), b.c.border_base.hex());
        assert_eq!(neutral(a).c.border_base.hex(), a.c.border_base.hex());
        assert_eq!(neutral(b).c.border_base.hex(), b.c.border_base.hex(), "the second kit's own border, not the first's");
        assert!(std::ptr::eq(neutral(a), neutral(a)), "one neutral kit for a kit, made once");
    }
}
