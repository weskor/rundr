//! The Diff options of the Change view: hide whitespace changes, hide test files, wrap lines, show the discussion and the layout. Settings of the window
//! (`settings.json`'s `change_hide_whitespace`, `change_hide_tests`, `change_wrap_lines`, `change_discussion` and `change_layout`), so they apply to every Change
//! view and are remembered. The header's `⋯` menu has them (`menu`); each also has a key in the sequencer (`space w`, `space h`, `space l`, `space d`,
//! `space v`) and the command `change.option` the palette lists.
//!
//! Hiding whitespace changes is a display filter: the diff, its hunk ids, the notes and what is stored of the coverage are the same
//! with it on or off. Its rules are `rundr_explain::whitespace` (what a whitespace-only line is) and `rundr_explain::coverage` (such lines
//! are in no total while it is on); how the rows show it is `rows::Quiet`.
use crate::prelude::*;
use rundr_change::options::{Opt, flag, other_layout};

use rundr_settings::seq::Act;
use rundr_settings::ChangeLayout;
use rune::Tx;

pub trait OptionsActs: ReviewHost {
    /// A key of the sequencer for an option (`true`: it was one).
    fn change_option_act(&mut self, act: Act, tx: &mut Tx) -> bool {
        let Some(opt) = Opt::of(act) else { return false };
        // A toggle never fails.
        let _ = self.change_set_option(opt, None, tx);
        true
    }

    /// `change.option`: sets an option to `value` (`on`, `off`, `toggle`; for the layout `unified`, `split` or `toggle`), or flips it when there is none. The
    /// setting is written to settings.json and every Change view takes it at once.
    fn change_set_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) -> Result<(), String> {
        match opt {
            Opt::Whitespace => self.settings_mut().change_hide_whitespace = flag(value, self.settings().change_hide_whitespace)?,
            Opt::HideTests => self.settings_mut().change_hide_tests = flag(value, self.settings().change_hide_tests)?,
            Opt::Discussion => self.settings_mut().change_discussion = flag(value, self.settings().change_discussion)?,
            Opt::Wrap => self.settings_mut().change_wrap_lines = flag(value, self.settings().change_wrap_lines)?,
            Opt::Layout => {
                self.settings_mut().change_layout = match value {
                    None | Some("toggle") => other_layout(self.settings().change_layout),
                    Some("unified") => ChangeLayout::Unified,
                    Some("split") => ChangeLayout::Split,
                    Some(other) => return Err(format!("change.option: no such layout {other:?}: unified, split or toggle")),
                }
            }
        }
        self.write_settings();
        self.change_apply_options();
        // The rows may be fewer or another height: the cursor's stays in sight.
        if let Some(v) = self.change_front().map(str::to_owned).and_then(|id| self.view(&id)) {
            v.show_cursor(tx);
        }
        Ok(())
    }

    /// Puts the settings the options are into every view: whitespace changes hidden or shown (the rows and the figures are made again), lines
    /// wrapped or not (the rows are built again, to be as tall as their text) and the layout (unified, or split where there is room; see
    /// [`Change::fit_layout`]). The chips of the spaces whose view is not open were counted under the other setting: they are read again.
    fn change_apply_options(&mut self) {
        let (hide, wrap, discussion) = (self.settings().change_hide_whitespace, self.settings().change_wrap_lines, self.settings().change_discussion);
        let mut moved = false;
        for v in self.views_map().values_mut() {
            moved |= v.set_hide_whitespace(hide);
            if v.body.wrap != wrap {
                v.body.wrap = wrap;
                v.body.rows_rev += 1;
            }
            v.all_mut().discuss_show(discussion);
        }
        self.change_apply_kinds();
        self.change_fit_layouts();
        if moved {
            for chip in self.chips_mut().values_mut() {
                chip.look = u64::MAX;
            }
        }
    }

    /// A pick in the menu: the option's own command, so a key, the palette and a press are one path.
    fn change_pick_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) {
        let _ = self.change_set_option(opt, value, tx);
    }
}
impl<H: ReviewHost> OptionsActs for H {}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait OptionsExt {
    /// Scrolls to the cursor's row (the rows moved under it).
    fn show_cursor(&self, tx: &mut Tx);
}

impl<V: ReviewViews> OptionsExt for Change<V> {
    /// Scrolls to the cursor's row (the rows moved under it).
    fn show_cursor(&self, tx: &mut Tx) {
        if let Some(key) = self.code_key_of(self.nav.cursor) {
            tx.scroll_into_view(key);
        }
    }
}
