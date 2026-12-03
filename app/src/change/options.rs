//! The Diff options of the Change view: hide whitespace changes, hide test files, wrap lines, show the discussion and the layout. Settings of the window
//! (`settings.json`'s `change_hide_whitespace`, `change_hide_tests`, `change_wrap_lines`, `change_discussion` and `change_layout`), so they apply to every Change
//! view and are remembered. The header's `⋯` menu has them (`menu`); each also has a key in the sequencer (`space w`, `space h`, `space l`, `space d`,
//! `space v`) and the command `change.option` the palette lists.
//!
//! Hiding whitespace changes is a display filter: the diff, its hunk ids, the notes and what is stored of the coverage are the same
//! with it on or off. Its rules are `rundr_explain::whitespace` (what a whitespace-only line is) and `rundr_explain::coverage` (such lines
//! are in no total while it is on); how the rows show it is `rows::Quiet`.
use super::ext::*;
use rundr_change::options::{Opt, flag, other_layout};

use rundr_settings::seq::Act;
use super::ChangeView;
use rundr_settings::ChangeLayout;
use crate::state::Rundr;
use rune::Tx;

impl Rundr {
    /// A key of the sequencer for an option (`true`: it was one).
    pub(super) fn change_option_act(&mut self, act: Act, tx: &mut Tx) -> bool {
        let Some(opt) = Opt::of(act) else { return false };
        // A toggle never fails.
        let _ = self.change_set_option(opt, None, tx);
        true
    }

    /// `change.option`: sets an option to `value` (`on`, `off`, `toggle`; for the layout `unified`, `split` or `toggle`), or flips it when there is none. The
    /// setting is written to settings.json and every Change view takes it at once.
    pub fn change_set_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) -> Result<(), String> {
        match opt {
            Opt::Whitespace => self.settings.change_hide_whitespace = flag(value, self.settings.change_hide_whitespace)?,
            Opt::HideTests => self.settings.change_hide_tests = flag(value, self.settings.change_hide_tests)?,
            Opt::Discussion => self.settings.change_discussion = flag(value, self.settings.change_discussion)?,
            Opt::Wrap => self.settings.change_wrap_lines = flag(value, self.settings.change_wrap_lines)?,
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
        let (hide, wrap, discussion) = (self.settings.change_hide_whitespace, self.settings.change_wrap_lines, self.settings.change_discussion);
        let mut moved = false;
        for v in self.changes.values_mut() {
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
            for chip in self.changes.chips.values_mut() {
                chip.look = u64::MAX;
            }
        }
    }

    /// A pick in the menu: the option's own command, so a key, the palette and a press are one path.
    pub fn change_pick_option(&mut self, opt: Opt, value: Option<&str>, tx: &mut Tx) {
        let _ = self.change_set_option(opt, value, tx);
    }
}

/// The methods of the view the window keeps (they scroll it or touch the state only it has); the model's are `rundr_change::Change`'s.
pub trait OptionsExt {
    /// Scrolls to the cursor's row (the rows moved under it).
    fn show_cursor(&self, tx: &mut Tx);
}

impl OptionsExt for ChangeView {
    /// Scrolls to the cursor's row (the rows moved under it).
    fn show_cursor(&self, tx: &mut Tx) {
        if let Some(key) = self.code_key_of(self.nav.cursor) {
            tx.scroll_into_view(key);
        }
    }
}
