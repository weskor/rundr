//! The theme row of Settings › Appearance: OpenCode's 47 themes as pictures to press (its layout cards' pattern: a small drawing of the window in the theme's own
//! colours, the name under it, a ring and a check on the one in force), a search over their names and the System, Light and Dark appearance beside it. Each
//! picture is drawn in the half (light or dark) the window is in now. A press saves the choice and the whole window takes it.

use rundr_settings::rows::stacked;
use rundr_settings::Theme;
use crate::*;
use rundr_ui::theme::{Look, Swatch};
use opencode_ui::focus::FocusExt as _;
use rune::{El, KeyEvent, Tx, col, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Kit, SegmentedControl, TextInput};
use rune_theme_opencode::icons as ic;

/// A picture's width and height.
const W: f32 = 148.0;
const H: f32 = 84.0;

/// The themes whose name or id holds every word of `query`, in the list's order.
pub fn matching(query: &str) -> Vec<&'static Swatch> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    rundr_ui::theme::swatches()
        .iter()
        .filter(|t| {
            let (name, id) = (t.name.to_lowercase(), t.id.to_lowercase());
            words.iter().all(|w| name.contains(w) || id.contains(w))
        })
        .collect()
}

/// The picture of a window in a theme's colours: a sidebar strip, a pane with a title line, an added and a removed line, and the accent's chip.
fn picture(look: &Look, selected: bool, k: &Kit) -> El {
    // The current theme is outlined in the active border: `border-focus` means keyboard focus and is never a selection.
    let ring = if selected { k.c.border_active } else { k.c.border_muted };
    let line = |w: Option<f32>, h: f32, fill: rune::Color| {
        let e = el().h(h).radius(h / 2.0).fill(fill);
        match w {
            Some(w) => e.w(w),
            None => e.w_full(),
        }
    };
    let sidebar = col().w(30.0).h_full().radius(rundr_ui::tokens::radius::SMALL).fill(look.layer).padding(5.0).gap(4.0).children([line(None, 3.0, look.muted.alpha(0.7)), line(Some(14.0), 3.0, look.muted.alpha(0.45)), line(None, 3.0, look.muted.alpha(0.45)), line(Some(18.0), 3.0, look.accent)]);
    let pane = col()
        .grow(1.0)
        .h_full()
        .min_w(0.0).radius(rundr_ui::tokens::radius::SMALL)
        .fill(look.base)
        .padding(7.0)
        .gap(5.0)
        .child(line(Some(48.0), 4.0, look.text.alpha(0.85)))
        .child(line(None, 6.0, look.added.alpha(0.40)))
        .child(line(None, 6.0, look.removed.alpha(0.40)))
        .child(line(Some(26.0), 7.0, look.accent));
    let frame = row().w(W).h(H).radius(rundr_ui::tokens::radius::CARD_INNER).fill(look.deep).clip_rounded(rundr_ui::tokens::radius::CARD_INNER);
    let frame = if selected { frame.selected(ring) } else { frame.line(ring) };
    frame.padding(5.0).gap(5.0).child(sidebar).child(pane)
}

/// One theme: its picture and its name (a check beside the name on the one in force).
pub fn card<H: PageView>(k: &Kit, t: &Swatch, selected: bool, dark: bool) -> El {
    let c = &k.c;
    let (id, hover_id, focus_id) = (t.id.clone(), t.id.clone(), t.id.clone());
    let name = row()
        .gap(4.0)
        .center_y()
        .child(text(t.name.clone()).font(k.ty.text_xsmall_medium).color(if selected { c.text_base } else { c.text_muted }).truncate_fade().key("name"))
        .children(selected.then(|| icon(&ic::CHECK, 14.0).color(c.icon_accent).key("check")));
    col()
        .key(format!("theme-{}", t.id))
        .w(W + 8.0)
        .padding(4.0)
        .gap(6.0)
        .radius(rundr_ui::tokens::radius::CARD_INNER)
        .hover(c.hover)
        .role("button")
        .label(format!("{}{}", t.name, if selected { ", current" } else { "" }))
        .focusable(true)
        .focus_inset(rundr_ui::theme::pal(k.dark))
        .focus_selected(selected)
        .on_press(move |s: &mut H| s.choose_color_theme(&id))
        // The window shows the theme under the pointer, or the one the keyboard is on, as it would be; leaving puts the saved one back (the palette's picker does the same).
        .on_hover_change(move |_: &mut H, inside: bool, _tx: &mut Tx| rundr_ui::theme::preview_color_theme(inside.then_some(hover_id.as_str())))
        .on_focus_change(move |_: &mut H, focused: bool, _tx: &mut Tx| rundr_ui::theme::preview_color_theme_keys(focused.then_some(focus_id.as_str())))
        .child(picture(&t.look[usize::from(dark)], selected, k))
        .child(name)
}

/// The row: the search and the appearance on one line, the pictures under it.
pub fn build<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    let query = s.page().theme_search.text.trim().to_owned();
    let hits = matching(&query);
    let search = rundr_ui::roving::field(TextInput::new(&s.page().theme_search)
        .placeholder("Search themes")
        .label("Search themes")
        .leading_icon(&ic::MAGNIFYING_GLASS)
        .on_edit(|s: &mut H| &mut s.page_mut().theme_search)
        .on_key(|_: &mut H, _: &KeyEvent, _: &mut Tx| false)
        .build(k)
        .key("theme-search"));
    let selected = match s.settings().theme {
        Theme::System => 0,
        Theme::Light => 1,
        Theme::Dark => 2,
    };
    let appearance = SegmentedControl::new(&["System", "Light", "Dark"], Some(selected))
        .label("Appearance")
        .on_pick(|s: &mut H, i: usize, _tx: &mut Tx| {
            s.settings_mut().theme = [Theme::System, Theme::Light, Theme::Dark][i.min(2)];
            s.settings_changed();
        })
        .build(&rundr_settings::rows::pick_kit(k))
        .key("appearance");
    let bar = row_of(search, appearance);
    let current = s.settings().color_theme.as_str();
    let dark = k.dark;
    let grid = if hits.is_empty() {
        col().key("theme-none").w_full().py(16.0).child(text(format!("No theme matches \u{201c}{query}\u{201d}")).font(k.ty.ui).color(c.text_muted))
    } else {
        rundr_ui::roving::grid(row_wrap().key("theme-cards").children(hits.iter().map(|t| card::<H>(k, t, t.id == current, dark))), "Colour themes")
    };
    let body = col().w_full().gap(14.0).child(bar).child(grid);
    vec![stacked(k, "color-theme", "Colour theme", "Colours for the window, the terminals and the code; each theme has both halves", body)]
}

/// The search field (it takes what is left) and the appearance control, on one line.
fn row_of(search: El, appearance: El) -> El {
    rune::row().key("theme-bar").w_full().gap(12.0).center_y().child(search.grow(1.0).min_w(0.0)).child(appearance)
}

/// A line of pictures that wraps.
fn row_wrap() -> El {
    rune::row().w_full().flex_wrap().gap(4.0)
}
