//! The Diff options of the Change view: hide whitespace changes, hide test files, wrap lines, the change style and the layout. Five settings of the window
//! (`settings.json`'s `change_hide_whitespace`, `change_hide_tests`, `change_wrap`, `change_style` and `change_layout`; the Settings page also has the style), so
//! they apply to every Change view and are remembered. A header button opens the kit's `Menu` with the five; each also has a key in the
//! sequencer (`space w`, `space h`, `space l`, `space y`, `space v`) and the command `change.option` the palette lists.
//!
//! Hiding whitespace changes is a display filter: the diff, its hunk ids, the notes and what is stored of the coverage are the same
//! with it on or off. Its rules are `rundr_explain::whitespace` (what a whitespace-only line is) and `rundr_explain::coverage` (such lines
//! are in no total while it is on); how the rows show it is `rows::Quiet`.

use super::keys::Act;
use super::ChangeView;
use crate::settings::{ChangeLayout, ChangeStyle};
use crate::state::Rundr;
use crate::views;
use rune::{El, Key, KeyEvent, Tx};
use rune_kit::{IconButton, IconButtonVariant, Kit, Menu, MenuItem};
use rune_theme_opencode::icons as ic;

/// One of the options.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Opt {
    Whitespace,
    Wrap,
    Style,
    Layout,
    /// Hide test files (`settings.json`'s `change_hide_tests`): see `kinds`.
    HideTests,
    /// Show the request's discussion under the lines it is on (`settings.json`'s `change_discussion`): see `discuss`.
    Discussion,
}

impl Opt {
    /// What a `change.option` command names.
    pub fn parse(name: &str) -> Option<Opt> {
        match name {
            "whitespace" => Some(Opt::Whitespace),
            "wrap" => Some(Opt::Wrap),
            "style" => Some(Opt::Style),
            "layout" => Some(Opt::Layout),
            "tests" => Some(Opt::HideTests),
            "discussion" => Some(Opt::Discussion),
            _ => None,
        }
    }

    /// The option a key of the sequencer is for.
    pub fn of(act: Act) -> Option<Opt> {
        match act {
            Act::ToggleWhitespace => Some(Opt::Whitespace),
            Act::ToggleWrap => Some(Opt::Wrap),
            Act::CycleStyle => Some(Opt::Style),
            Act::ToggleLayout => Some(Opt::Layout),
            Act::ToggleTests => Some(Opt::HideTests),
            Act::ToggleDiscussion => Some(Opt::Discussion),
            _ => None,
        }
    }
}

/// `on`, `off` or `toggle` (the default) against what the setting is now.
fn flag(value: Option<&str>, now: bool) -> Result<bool, String> {
    match value {
        None | Some("toggle") => Ok(!now),
        Some("on") => Ok(true),
        Some("off") => Ok(false),
        Some(other) => Err(format!("change.option: no such value {other:?}: on, off or toggle")),
    }
}

/// The style after `now`, in the order the Settings page lists them.
fn next_style(now: ChangeStyle) -> ChangeStyle {
    let at = ChangeStyle::ALL.iter().position(|s| *s == now).unwrap_or(0);
    ChangeStyle::ALL[(at + 1) % ChangeStyle::ALL.len()]
}

fn other_layout(now: ChangeLayout) -> ChangeLayout {
    match now {
        ChangeLayout::Unified => ChangeLayout::Split,
        ChangeLayout::Split => ChangeLayout::Unified,
    }
}

fn style_named(name: &str) -> Result<ChangeStyle, String> {
    match name {
        "fill" => Ok(ChangeStyle::Fill),
        "bars" => Ok(ChangeStyle::Bars),
        "classic" => Ok(ChangeStyle::Classic),
        other => Err(format!("change.option: no such style {other:?}: fill, bars, classic or next")),
    }
}

/// What the menu says under Split when the diff has no room for it.
pub const SPLIT_CRAMPED: &str = "Split needs a wider view";

impl Rundr {
    /// A key of the sequencer for an option (`true`: it was one).
    pub(super) fn change_option_act(&mut self, act: Act, tx: &mut Tx) -> bool {
        let Some(opt) = Opt::of(act) else { return false };
        // A toggle or a cycle never fails, but for the style where the view has only one.
        if let Err(message) = self.change_set_option(opt, None, tx) {
            self.toast("Diff style", message, false, None);
        }
        true
    }

    /// `change.option`: sets an option to `value` (`on`, `off`, `toggle`; for the style `fill`, `bars`, `classic` or `next`; for the layout
    /// `unified`, `split` or `toggle`), or flips it when there is none. The setting is written to settings.json and every Change view takes it
    /// at once.
    pub fn change_set_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) -> Result<(), String> {
        match opt {
            Opt::Style if self.changes_next() => return Err("The next view draws OpenCode's one diff style; Fill, Bars and Classic are the classic view's.".to_owned()),
            Opt::Whitespace => self.settings.change_hide_whitespace = flag(value, self.settings.change_hide_whitespace)?,
            Opt::HideTests => self.settings.change_hide_tests = flag(value, self.settings.change_hide_tests)?,
            Opt::Discussion => self.settings.change_discussion = flag(value, self.settings.change_discussion)?,
            Opt::Wrap if self.changes_next() => self.settings.change_next_wrap = flag(value, self.settings.change_next_wrap)?,
            Opt::Wrap => self.settings.change_wrap = flag(value, self.settings.change_wrap)?,
            Opt::Style => {
                self.settings.change_style = match value {
                    None | Some("next") => next_style(self.settings.change_style),
                    Some(name) => style_named(name)?,
                }
            }
            Opt::Layout => {
                self.settings.change_layout = match value {
                    None | Some("toggle") => other_layout(self.settings.change_layout),
                    Some("unified") => ChangeLayout::Unified,
                    Some("split") => ChangeLayout::Split,
                    Some(other) => return Err(format!("change.option: no such layout {other:?}: unified, split or toggle")),
                }
            }
        }
        self.write_settings();
        self.change_apply_options();
        // The rows may be fewer or another height: the cursor's stays in sight.
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.changes.get(&id)) {
            v.show_cursor(tx);
        }
        Ok(())
    }

    /// Puts the settings the options are into every view: whitespace changes hidden or shown (the rows and the figures are made again), lines
    /// wrapped or not (the rows are built again, to be as tall as their text) and the layout (unified, or split where there is room; see
    /// [`ChangeView::fit_layout`]). The chips of the spaces whose view is not open were counted under the other setting: they are read again.
    pub fn change_apply_options(&mut self) {
        let (hide, wrap, discussion) = (self.settings.change_hide_whitespace, self.settings.change_wrap, self.settings.change_discussion);
        let mut moved = false;
        let next_wrap = self.settings.change_next_wrap;
        for v in self.changes.values_mut() {
            // The `next` view wraps by its own setting (the other options are shared).
            moved |= v.set_hide_whitespace(hide);
            let wrap = if v.next.on { next_wrap } else { wrap };
            if v.wrap != wrap {
                v.wrap = wrap;
                v.xscroll = 0.0;
                v.rows_rev += 1;
            }
            v.all_mut().discuss_show(discussion);
        }
        self.change_apply_kinds();
        self.change_fit_layouts();
        if moved {
            for chip in self.change_chips.values_mut() {
                chip.look = u64::MAX;
            }
        }
    }

    /// A pick in the menu: the option's own command, so a key, the palette and a press are one path. The menu stays open.
    pub fn change_pick_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) {
        let _ = self.change_set_option(opt, value, tx);
    }

    /// A key while the menu is open. The menu keeps the keys that move its highlight, pick (`Enter`), close it (`Escape`) and Tab; any
    /// other key closes it and is the view's, so `j` moves the cursor and `space w` hides whitespace changes as the item's shortcut says
    /// (`Space` therefore does not pick: `Enter` does). Whether it was taken.
    pub(super) fn change_options_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        let menus = matches!(ev.key, Key::Up | Key::Down | Key::Left | Key::Right | Key::Home | Key::End | Key::PageUp | Key::PageDown | Key::Enter | Key::Escape | Key::Tab);
        if menus {
            return false;
        }
        self.change_options_open = false;
        self.change_key(ev, tx);
        true
    }
}

impl ChangeView {
    /// Scrolls to the cursor's row (the rows moved under it).
    pub(super) fn show_cursor(&self, tx: &mut Tx) {
        if self.rows.get(self.cursor).is_some() {
            match self.next.on.then(|| self.next_key_of(self.cursor)).flatten() {
                Some(key) => tx.scroll_into_view(key),
                None => tx.scroll_into_view(super::view::row_key(self.rows[self.cursor])),
            }
        }
    }
}

/// The menu's least width: "Hide whitespace changes" and its key whole.
const MENU_W: f32 = 264.0;

/// The header's "Diff options" button and, while it is open, the kit's menu under it: hide whitespace changes and wrap lines (each a checked
/// item with its key), the three change styles (the one in force checked) and the layout, unified or split (the one chosen checked; where the
/// diff column has no room for two halves, which `v` knows, the Split item says "Split needs a wider view" and the choice is kept). It stays
/// open after a pick, so one visit can set several. The button does not take the keyboard (see [`super::view::leaves_keys`]), so whichever way
/// the menu closes the keys are the view's again; and while it is open, a key the menu does not use closes it and goes to the view
/// ([`Rundr::change_options_key`]).
pub(super) fn menu(s: &Rundr, v: Option<&ChangeView>, k: &Kit, layer: &mut Vec<El>) -> El {
    let button = IconButton::new(&ic::SLIDERS)
        .control_size(super::header::TOOL)
        .variant(IconButtonVariant::GhostMuted)
        .label("Diff options")
        .expanded(s.change_options_open)
        .on_press_tx(|s: &mut Rundr, _tx: &mut Tx| s.change_options_open = !s.change_options_open)
        .build(k)
        .key("change-options");
    let button = views::tip(super::view::leaves_keys(button), "Diff options");
    let st = &s.settings;
    let mut menu = Menu::new("change-options-menu")
        .trigger(button)
        .open(s.change_options_open)
        .min_width(MENU_W)
        .placement(rune_kit::Placement::BottomEnd)
        .gutter(super::layout::space::XS)
        .on_close(|s: &mut Rundr| s.change_options_open = false);
    menu = menu
        .item(MenuItem::new("Hide whitespace changes").checked(st.change_hide_whitespace).shortcut("space w").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Whitespace, None, tx)))
        .item(MenuItem::new("Hide test files").checked(st.change_hide_tests).shortcut("space h").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::HideTests, None, tx)))
        .item(MenuItem::new("Wrap lines").checked(st.change_wrap).shortcut("space l").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Wrap, None, tx)));
    // The request's discussion: for a space that has a request (the setting is on by default, and does nothing where there is none).
    if s.change_front().is_some_and(|id| s.request_info(id).is_some() || s.request_details_of(id).is_some()) {
        menu = menu.item(MenuItem::new("Show discussion").checked(st.change_discussion).shortcut("space d").on_select_tx(|s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Discussion, None, tx)));
    }
    // The groups' headings are rows of the same shape as the toggles, so their keys stand in the same right column.
    menu = menu.separator().item(MenuItem::new("Diff style").shortcut("space y").disabled(true));
    for style in ChangeStyle::ALL {
        let name = match style {
            ChangeStyle::Fill => "fill",
            ChangeStyle::Bars => "bars",
            ChangeStyle::Classic => "classic",
        };
        menu = menu.item(MenuItem::new(style.label()).checked(st.change_style == style).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Style, Some(name), tx)));
    }
    menu = menu.separator().item(MenuItem::new("Layout").shortcut("space v").disabled(true));
    let cramped = v.is_some_and(|v| v.split_wanted_but_cramped(st.change_layout));
    for layout in ChangeLayout::ALL {
        let name = match layout {
            ChangeLayout::Unified => "unified",
            ChangeLayout::Split => "split",
        };
        let mut item = MenuItem::new(layout.label()).checked(st.change_layout == layout).on_select_tx(move |s: &mut Rundr, tx: &mut Tx| s.change_pick_option(Opt::Layout, Some(name), tx));
        if layout == ChangeLayout::Split && cramped {
            item = item.description(SPLIT_CRAMPED);
        }
        menu = menu.item(item);
    }
    let trigger = menu.build(k, layer);
    // The open menu's surface is the last thing the kit put in the layer (after its scrim; this menu has no submenu): its keys are offered here
    // before the kit's items and focus navigation see them.
    if s.change_options_open
        && let Some(surface) = layer.pop()
    {
        layer.push(surface.on_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.change_options_key(ev, tx)));
    }
    trigger
}
