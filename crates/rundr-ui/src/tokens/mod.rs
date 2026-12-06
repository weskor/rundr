//! The tokens: every value the window is drawn with that a design chose, named as OpenCode (Rune) names it (`docs/design-system.md`, "Tokens"). A view says what a thing *is*
//! (`radius::CARD`, `elevation::raised`, `border::Borders::edge`, `motion::HOVER_FADE`), never a width, a radius, a shadow stack, a
//! duration or a colour of its own; `scripts/guardrails.sh tokens` keeps it so. One family a module:
//!
//! - [`Colors`] (`colors.rs`): the surface ladder (`deep`, `base`, `layer1` to `layer4`, `hover`, `pressed`), the text and icon steps, the alpha borders, accent, interactive, focus and the
//!   status roles, each read from the theme in force (`theme::pal`), with a text form of each hue and the dim inks for a wash; [`ensure`] is what makes a colour readable.
//! - [`border`]: the 0.5 pt hairline, rules, rings.
//! - [`elevation`]: `raised`, `floating`, `overlay`, `lift`, `ring_in`, `ring_out`.
//! - [`radius`]: the corner radii, by the role each is for.
//! - [`space`]: the spacing scale and the heights and widths chrome is built on.
//! - [`ty`]: the type roles.
//! - [`motion`]: the curves and times.
//!
//! None of them reads the window's state or the settings, and a number appears in one place only.

pub mod border;
mod colors;
pub mod elevation;
pub mod motion;
pub mod radius;
pub mod space;
pub mod ty;

pub use colors::{Colors, Ground, HOVER_MIN, HOVER_MIN_DARK, Hue, On, STEP, Surface, colors, ease_all, ensure, ensure_all, hover_wash, selected_wash, text_steps};
pub(crate) use colors::as_words;
