//! The theme rows of Settings › Appearance: the colour theme as a menu (`rundr_ui::theme_menu`: a search, a swatch each, and the theme that is lit shown on the whole window), and the light,
//! dark or system appearance.

use super::rows::segments;
use crate::*;
use rundr_settings::Theme;
use rundr_settings::rows::{CONTROL_W, DROPDOWN_PAD, line};
use opencode_ui::popup::MenuButton as _;
use rune::{El, Tx, el, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;

/// The key of the button the menu opens under.
const ANCHOR: &str = "color-theme-choose";

pub fn build<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    let current = rundr_ui::theme::swatches().iter().find(|t| t.id == rundr_ui::theme::known(&s.settings().color_theme));
    let name = current.map_or("", |t| t.name.as_str());
    let swatch = current.map(|t| el().size(12.0, 12.0).radius(rundr_ui::tokens::radius::round(12.0)).fill(t.look[usize::from(k.dark)].accent).a11y_hidden());
    let trigger = row()
        .key(ANCHOR)
        .role("button")
        .focusable(true)
        .press_on_return()
        .preserve_focus_on_press(true)
        .label(format!("Colour theme: {name}"))
        .h(rundr_ui::tokens::space::H_CONTROL)
        .w(CONTROL_W)
        .px(DROPDOWN_PAD)
        .mr(-DROPDOWN_PAD)
        .gap(8.0)
        .center_y()
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(c.layer_01)
        .hover(c.layer_02)
        .children(swatch)
        .child(text(name.to_owned()).font(k.ty.ui_medium).color(c.text_base).truncate().grow(1.0).min_w(0.0))
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(c.icon_muted))
        .menu_button(ANCHOR, |s: &mut H, tx: &mut Tx| rundr_ui::theme_menu::open(s, ANCHOR, tx, |s: &mut H, id| s.choose_color_theme(id)));
    let trigger = rundr_ui::menu::trigger(trigger, rundr_ui::tokens::colors(k.dark), s.menu_open_at(ANCHOR));
    let appearance = match s.settings().theme {
        Theme::System => 0,
        Theme::Light => 1,
        Theme::Dark => 2,
    };
    vec![
        line(k, "color-theme", "Colour theme", "Colours for the window, the terminals and the code; each theme has both halves", trigger),
        segments::<H>(k, "appearance", "Appearance", "The light or the dark half; System follows the system's own setting", &["System", "Light", "Dark"], Some(appearance), |st, i| {
            st.theme = [Theme::System, Theme::Light, Theme::Dark][i.min(2)];
        }),
    ]
}
