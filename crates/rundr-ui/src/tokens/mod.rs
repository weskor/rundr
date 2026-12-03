//! The tokens: every value the window is drawn with that a design chose, named as OpenCode (Rune) names it (`docs/design-system.md`, "Tokens"). A view says what a thing *is*
//! (`radius::CARD`, `elevation::raised`, `border::Borders::edge`, `motion::HOVER_FADE`), never a width, a radius, a shadow stack, a
//! duration or a colour of its own; `scripts/guardrails.sh tokens` keeps it so. One family a module:
//!
//! - [`Colors`]: the surface ladder (`deep`, `base`, `layer1` to `layer4`, `hover`, `pressed`), the text and icon steps, the alpha borders, accent, interactive, focus and the
//!   status roles, each read from the theme in force (`theme::pal`).
//! - [`border`]: the 0.5 pt hairline, rules, rings.
//! - [`elevation`]: `raised`, `floating`, `overlay`, `lift`, `ring_in`, `ring_out`.
//! - [`radius`]: the corner radii, by the role each is for.
//! - [`space`]: the spacing scale and the heights and widths chrome is built on.
//! - [`ty`]: the type roles.
//! - [`motion`]: the curves and times.
//!
//! None of them reads the window's state or the settings, and a number appears in one place only.

pub mod border;
pub mod elevation;
pub mod motion;
pub mod radius;
pub mod space;
pub mod ty;

use opencode_ui::palette::Pal;
use rune::Color;

/// The colour roles of the theme in force in one appearance, by OpenCode's `Pal` names (`palette.rs:437-477`). Nothing else of the `Pal` is a role a view may name.
#[derive(Clone, Copy, Debug)]
pub struct Colors {
    /// `bg_deep`: the window, the titlebar, the sidebar and the seams between cards.
    pub deep: Color,
    /// `bg_base`: every card, the headers inside one, the terminal's ground.
    pub base: Color,
    /// `layer1`: a raised control on a card (menus, dialogs, toasts, settings groups, the segmented track).
    pub layer1: Color,
    /// `layer2`: the one active panel tab, a launcher card's hover, the selected segment, a skeleton bar.
    pub layer2: Color,
    /// `layer3`: keycaps, a progress track.
    pub layer3: Color,
    /// `layer4`: the grey primary button.
    pub layer4: Color,
    /// An alpha wash: every row, tab and ghost button under the pointer.
    pub hover: Color,
    /// An alpha wash: a press, the selected row, the active titlebar tab.
    pub pressed: Color,
    /// A keyboard-lit list row (palette, menus).
    pub row_active: Color,
    /// An alpha rule, drawn 0.5 pt: under headers, between sidebar sections, the titlebar divider.
    pub border_muted: Color,
    /// An alpha edge, drawn 0.5 pt: an inner card that is not raised (a code block, a launcher card).
    pub border: Color,
    /// A hovered edge, the scrollbar thumb under the pointer, an empty checkbox.
    pub border_strong: Color,
    pub text: Color,
    pub muted: Color,
    pub faint: Color,
    pub icon: Color,
    pub icon_muted: Color,
    pub icon_faint: Color,
    /// Links, the unread dot, the done mark.
    pub accent: Color,
    /// The drop line while dragging, a gutter `+`.
    pub interactive: Color,
    /// The keyboard focus ring, never a selection.
    pub focus: Color,
    pub success: Color,
    pub warning: Color,
    pub danger: Color,
    pub info: Color,
    /// Behind modal dialogs.
    pub scrim: Color,
    /// Behind a destructive confirm.
    pub dim: Color,
    /// Text selection: the accent at 30 %.
    pub selection: Color,
    /// A control floating over scrolling content: `base` at 92 % (the backdrop blur is the element's).
    pub frost: Color,
}

impl Colors {
    /// The roles of `p`.
    pub fn of(p: &Pal) -> Colors {
        Colors {
            deep: p.bg_deep,
            base: p.bg_base,
            layer1: p.layer1,
            layer2: p.layer2,
            layer3: p.layer3,
            layer4: p.q.layer4,
            hover: p.hover,
            pressed: p.pressed,
            row_active: p.row_active,
            border_muted: p.border_muted,
            border: p.border,
            border_strong: p.q.border_strong,
            text: p.text,
            muted: p.muted,
            faint: p.faint,
            icon: p.icon,
            icon_muted: p.icon_muted,
            icon_faint: p.icon_faint,
            accent: p.accent,
            interactive: p.interactive,
            focus: p.v2.border_focus,
            success: p.success,
            warning: p.warning,
            danger: p.danger,
            info: p.info,
            scrim: p.scrim,
            dim: p.dim,
            selection: p.selection,
            frost: p.frost,
        }
    }
}

/// The roles of the theme in force, in an appearance.
pub fn colors(dark: bool) -> Colors {
    Colors::of(crate::theme::pal(dark))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{bytes, luminance};

    #[test]
    fn the_roles_are_the_themes_pal_and_the_card_is_the_lighter_ground_in_both_appearances() {
        for dark in [true, false] {
            let p = crate::theme::pal(dark);
            let c = colors(dark);
            assert_eq!((c.deep, c.base, c.layer1, c.border_muted, c.focus), (p.bg_deep, p.bg_base, p.layer1, p.border_muted, p.v2.border_focus));
            assert!(luminance(bytes(c.base)) > luminance(bytes(c.deep)), "dark={dark}: the card is lighter than the ground it lies on");
        }
    }

    #[test]
    fn the_borders_are_alpha_so_they_take_the_ground_s_hue() {
        for dark in [true, false] {
            let c = colors(dark);
            assert!(c.border_muted.a < 0.2 && c.border.a < 0.2 && c.border_strong.a < 0.4, "dark={dark}: alpha hairlines, not solid greys");
        }
    }
}
