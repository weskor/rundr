//! Elevation: OpenCode's three shadow stacks (`Pal::raised`, `floating`, `overlay`, `palette.rs:462-464`, generated at `:529-547`), each four shadows with a dark and a light half,
//! the neutral lift of a button, and the 0.5 pt rings. A thing that sits in the window is `raised`; what sits on it is `floating`; what covers it is `overlay`.
//!
//! | Token | Dark (y / blur, then ring and lit edge) | Light |
//! |---|---|---|
//! | `raised` | 2/4 and 1/2 at 30 %, ring 0.5 at 16 % white, lit top −0.5 at 6 % white | 2/4 at 4 %, 1/2 (−1 spread) at 8 %, ring 0.5 at 12 % black |
//! | `floating` | 8/16 and 4/8 at 30 %, ring, lit top | 8/16 at 4 %, 4/8 at 8 %, ring |
//! | `overlay` | 16/32 and 8/16 at 30 %, ring, lit top | 16/32 at 4 %, 8/16 at 8 %, ring |

use opencode_ui::palette::{Elevate as _, Pal};
use rune::{Color, El, Shadow};

/// A card, a pane, a header's page: what sits in the window.
pub fn raised(p: &Pal) -> [Shadow; 4] {
    p.raised
}

/// A menu, a popover, a toast, a tab preview, a dragged row.
pub fn floating(p: &Pal) -> [Shadow; 4] {
    p.floating
}

/// A dialog, the palette, a sheet, the peek, the narrow drawer.
pub fn overlay(p: &Pal) -> [Shadow; 4] {
    p.overlay
}

/// A neutral button's lift (`toast::neutral_lift`): a 1 pt drop, a ring, in dark a lit top edge.
pub fn lift(p: &Pal) -> [Shadow; 4] {
    opencode_ui::toast::neutral_lift(p)
}

/// The primary button's lift (`submit_surface` of OpenCode's `session-view`, the composer's send button): a 1 pt drop, the submit ring and a lit top edge; in light two inner washes too.
pub fn submit(p: &Pal) -> Vec<Shadow> {
    let shadow = |y: f32, blur: f32, spread: f32, color: Color, inset: bool| Shadow { y, blur, spread, color, inset, ..Shadow::default() };
    let (white, black) = (crate::theme::WHITE, crate::theme::BLACK);
    if p.dark {
        vec![shadow(1.0, 2.0, 0.0, black.alpha(0.4), false), shadow(0.0, 0.0, 0.5, p.q.submit_ring, false), shadow(-0.5, 0.0, 0.0, white.alpha(0.3), false)]
    } else {
        vec![shadow(1.0, 1.5, 0.0, black.alpha(0.2), false), shadow(0.0, 0.0, 0.5, p.q.submit_ring, false), shadow(1.0, 2.0, 0.0, white.alpha(0.14), true), shadow(-1.0, 2.0, 0.0, black.alpha(0.06), true)]
    }
}

/// A 0.5 pt hairline just inside the box (`Pal::ring_in`).
pub fn ring_in(c: Color) -> Shadow {
    Pal::ring_in(c)
}

/// A 0.5 pt hairline just outside the box (`Pal::ring_out`).
pub fn ring_out(c: Color) -> Shadow {
    Pal::ring_out(c)
}

/// An element at a level of elevation.
pub trait Elevated {
    fn raised(self, p: &Pal) -> El;
    fn floating(self, p: &Pal) -> El;
    fn overlay(self, p: &Pal) -> El;
    fn lifted(self, p: &Pal) -> El;
}

impl Elevated for El {
    fn raised(self, p: &Pal) -> El {
        self.elevate(raised(p))
    }

    fn floating(self, p: &Pal) -> El {
        self.elevate(floating(p))
    }

    fn overlay(self, p: &Pal) -> El {
        self.elevate(overlay(p))
    }

    fn lifted(self, p: &Pal) -> El {
        self.elevate(lift(p))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stack's lit top edge and ring are the two shadows with no blur and no offset beside the drops.
    fn drops(s: &[Shadow; 4]) -> Vec<(f32, f32)> {
        s.iter().filter(|x| x.blur > 0.0).map(|x| (x.y, x.blur)).collect()
    }

    #[test]
    fn the_three_levels_grow_in_both_halves_and_each_has_its_ring() {
        for dark in [true, false] {
            let p = crate::theme::pal(dark);
            assert_eq!(drops(&raised(p)), [(2.0, 4.0), (1.0, 2.0)], "dark={dark}");
            assert_eq!(drops(&floating(p)), [(8.0, 16.0), (4.0, 8.0)], "dark={dark}");
            assert_eq!(drops(&overlay(p)), [(16.0, 32.0), (8.0, 16.0)], "dark={dark}");
            for stack in [raised(p), floating(p), overlay(p)] {
                assert!(stack.iter().any(|x| x.blur == 0.0 && x.spread == 0.5 && !x.inset), "dark={dark}: a 0.5 pt ring outside the box");
            }
        }
    }

    #[test]
    fn dark_has_a_lit_top_edge_and_light_does_not() {
        let lit = |p: &Pal| raised(p).iter().any(|x| x.y < 0.0);
        assert!(lit(crate::theme::pal(true)), "dark: a copy of the box half a point up shows above it");
        assert!(!lit(crate::theme::pal(false)), "light: no lit edge");
    }

    #[test]
    fn the_rings_are_half_a_point_and_say_which_side() {
        let c = Color::WHITE;
        assert_eq!((ring_out(c).spread, ring_out(c).inset), (0.5, false));
        assert_eq!((ring_in(c).spread, ring_in(c).inset), (0.5, true));
    }
}
