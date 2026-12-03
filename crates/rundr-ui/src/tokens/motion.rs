//! Motion: the curves and times of the window, by what moves (`SPEC.md` 1.6; OpenCode's `style.rs`, `popover/motion.rs`, `sheet.rs`, `toast`, `features/panels`). A hover fill on a
//! row, tab or button is [`INSTANT`], both ways; what *appears* on hover fades on [`HOVER_FADE`]; a thing that opens or moves is a spring or a tween named here. Every motion settles:
//! none keeps the window drawing once it has landed (`app/tests/motion.rs`).
//!
//! | Token | Curve | For |
//! |---|---|---|
//! | `INSTANT` | none | row, tab and button hover fills |
//! | `HOVER_FADE` | tween 0.15 ease | controls revealed on hover |
//! | `CONTROL`, `OVERLAY`, `DISCLOSURE` | spring 0.2, 0.24, 0.3 | a state change, an open or close, layout that moves (the kit's `k.motion.*`) |
//! | `POPOVER`, `POPOVER_CLOSE` | spring 0.12, 0.096 | a popover or menu opening, closing |
//! | `PANEL` | spring 0.3 | a side panel or the sidebar opening, closing |
//! | `GLIDE` | spring 0.26 | the selected-row wash moving between rows |
//! | `TOAST_MOVE`, `TOAST_FADE` | tween 0.28 `(0.2,0,0,1)`, 0.16 ease-out | a toast taking its place, fading |
//! | `SHEET_IN`, `SHEET_OUT` | 0.24 s, 0.2 s on `(0.2,0.8,0.2,1)` | a sheet sliding up, down |
//! | `PILL_DELAY`, `PILL_IN`, `PILL_OUT` | 0.2 s then tween 0.15; tween 0.11 | the resize pill |
//! | `CHEVRON` | tween 0.15 `(0.4,0,0.2,1)` | a disclosure chevron turning |
//! | `PEEK_DELAY`, `PEEK_IN`, `PEEK_OUT` | 0.08 s, 0.18, 0.13 | the sidebar peeking from a collapsed rail |
//! | `TAB_PULSE` | tween 0.18 ease-out | a busy tab |
//! | `TAB_PREVIEW_DELAY`, `TAB_PREVIEW_SKIP` | 0.75 s, 0.5 s (counts) | a tab's hover card: the rest before it shows, the streak after one closes |

use rune::{Anim, Curve, Easing, El, Spring};

/// A row, tab or button's hover fill: at once, both ways.
pub const INSTANT: Anim = Anim::INSTANT;

/// Desktop's `transition: opacity 0.15s ease` on a hover-revealed control.
pub const HOVER_FADE: Anim = opencode_ui::style::HOVER_FADE;

/// The kit's springs (`rune_theme_opencode::kit`): a control changing state.
pub const CONTROL: Spring = Spring::new(0.2, 0.0);
/// Something opening and closing: a popover, a menu, a modal.
pub const OVERLAY: Spring = Spring::new(0.24, 0.0);
/// A fold, the sidebar and what it moves, the pane frames.
pub const DISCLOSURE: Spring = Spring::new(0.3, 0.0);

/// A popover or menu opening (`popover/motion.rs`: 0.12 s, no bounce) and closing (80 % of it).
pub const POPOVER: Spring = Spring::new(0.12, 0.0);
pub const POPOVER_CLOSE: Spring = Spring::new(0.096, 0.0);

/// The side panel and the sidebar (`SIDE_SPRING`, `SIDEBAR_SPRING`).
pub const PANEL: Spring = Spring::new(0.3, 0.0);

/// The selected-row wash gliding from row to row (`sidebar/sections/mod.rs:33`).
pub const GLIDE: Spring = Spring::new(0.26, 0.0);

/// A toast moving into its place (`toast.css`: 280 ms) and fading (160 ms ease-out).
pub const TOAST_MOVE: Anim = Anim::new(Curve::tween(rune_kit::toast_stack::MOVE_SECS, Easing::cubic(0.2, 0.0, 0.0, 1.0)));
pub const TOAST_FADE: Anim = Anim::new(Curve::tween(rune_kit::toast_stack::FADE_SECS, Easing::EASE_OUT));

/// A sheet sliding up and down, in seconds, on [`SHEET_EASE`] (`sheet.rs`).
pub const SHEET_IN: f32 = opencode_ui::sheet::SLIDE_IN;
pub const SHEET_OUT: f32 = opencode_ui::sheet::SLIDE_OUT;
pub const SHEET_EASE: Easing = Easing::cubic(0.2, 0.8, 0.2, 1.0);

/// The resize pill shows after resting this long on the seam, fades in over 0.15 s and out over 0.11 s.
pub const PILL_DELAY: f32 = 0.2;
pub const PILL_IN: Anim = Anim { delay: PILL_DELAY, ..Anim::new(Curve::tween(0.15, Easing::cubic(0.2, 0.8, 0.2, 1.0))) };
pub const PILL_OUT: Anim = Anim::new(Curve::tween(0.11, Easing::cubic(0.4, 0.0, 1.0, 1.0)));

/// A disclosure chevron turning (`pinned_area.rs:301`).
pub const CHEVRON: Anim = Anim::new(Curve::tween(0.15, Easing::cubic(0.4, 0.0, 0.2, 1.0)));

/// The sidebar peeking from a collapsed rail: rest at the edge, then slide in, and out.
pub const PEEK_DELAY: f32 = 0.08;
pub const PEEK_IN: f32 = 0.18;
pub const PEEK_OUT: f32 = 0.13;

/// A tab's preview card: resting on a tab this long (seconds) shows it (`tab_preview.rs` `OPEN_DELAY`); the next tab's shows at once while the pointer hops across tabs
/// within `TAB_PREVIEW_SKIP` of the last one closing (`SKIP_WINDOW`). It comes and goes without animating.
pub const TAB_PREVIEW_DELAY: f64 = 0.75;
pub const TAB_PREVIEW_SKIP: f64 = 0.5;

/// A busy tab's pulse (`rune-kit` `tab.rs`).
pub const TAB_PULSE: Anim = Anim::new(Curve::tween(0.18, Easing::EASE_OUT));

/// `e` is hidden until its nearest hover group is under the pointer or the keyboard (`hover_group`), then fades in on [`HOVER_FADE`], and out the same way: what OpenCode's
/// `hover_reveal` does. The window's root keeps every other hover instant, so this is the one place a hover has a motion.
pub fn reveal(e: El) -> El {
    e.group_opacity(0.0, 1.0).group_motion(HOVER_FADE, HOVER_FADE)
}

/// [`reveal`] for a mark that gives its place to a revealed control: visible at rest, gone while the group is lit.
pub fn conceal(e: El) -> El {
    e.group_opacity(1.0, 0.0).group_motion(HOVER_FADE, HOVER_FADE)
}

/// The fade of a hover group whose revealed members cannot carry their own (an inert one takes no hover track of its own, `group_opacity` alone on it): the group's curves are
/// [`HOVER_FADE`] both ways and every member that is `group_opacity`'d follows them.
pub fn fade_group(group: El) -> El {
    group.hover_group().hover_motion(HOVER_FADE, HOVER_FADE)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_springs_are_the_kits_and_the_popovers_close_in_four_fifths_of_their_opening() {
        let k = opencode_ui::palette::kit(crate::theme::pal(true));
        assert_eq!((k.motion.control, k.motion.overlay, k.motion.disclosure), (CONTROL, OVERLAY, DISCLOSURE));
        assert!((POPOVER_CLOSE.duration - POPOVER.duration * 0.8).abs() < 1e-6);
        assert_eq!(PANEL, DISCLOSURE, "a side panel moves as the sidebar does");
    }

    #[test]
    fn a_fade_is_a_tween_the_pill_waits_and_an_instant_hover_is_instant() {
        assert_eq!(HOVER_FADE.curve, Curve::tween(0.15, Easing::EASE));
        assert_eq!(PILL_IN.delay, PILL_DELAY);
        assert_eq!(PILL_OUT.delay, 0.0);
        assert_eq!(INSTANT, Anim::INSTANT);
        assert_eq!((TOAST_MOVE.curve, TOAST_FADE.curve), (Curve::tween(0.28, Easing::cubic(0.2, 0.0, 0.0, 1.0)), Curve::tween(0.16, Easing::EASE_OUT)));
        assert_eq!((SHEET_IN, SHEET_OUT), (0.24, 0.2));
    }
}
