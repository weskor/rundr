//! Find in a terminal, and jumping between its prompts.
//!
//! The find is `rundr_term::Terminal::find`: libghostty's own search of the screen and the scrollback this client holds (a terminal the core keeps alive
//! included: only text already here is read), every match washed in the grid, the current one in the accent's stronger share, the viewport following it.
//! This file is the floating bar over the pane's top right, drawn as the Changes view's find bar is (a 32 pt raised panel, the field, the count, the steps,
//! the close), with a case switch added. Enter goes to the next match toward older output, Shift Enter to the one after it, Escape closes the bar
//! and gives the keys back to the terminal; nothing typed in the bar reaches the shell.
//!
//! The prompt jumps (`terminal.prompt-prev`, `terminal.prompt-next`) scroll to the prompts the shell itself marks (OSC 133, kept by libghostty on the
//! rows). Nothing is injected into a shell or its startup files, and nothing is guessed from what a line looks like: OpenCode's own terminal does neither
//! (it only starts some Windows shells with a mark script when the person turns that on per shell, which rundr, whose cores start the shells, does not do).
//! With no marks the jump says so in a toast.

use crate::state::Rundr;
use opencode_ui::odometer::odometer;
use opencode_ui::palette::{Elevate as _, Pal};
use opencode_ui::style::INSTANT;
use rune::{El, Key, KeyEvent, TextEdit, TextStyle, Transition, Tx, el, icon, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_theme_opencode::icons as ic;
use rundr_term::PromptJump;

/// The find bar's state: which terminal it is open on (its slot key), its field and the case switch.
#[derive(Default)]
pub struct Find {
    pub key: Option<String>,
    pub edit: TextEdit,
    pub case: bool,
}

/// `text-12-regular tabular-nums`: the count.
const COUNT: TextStyle = TextStyle::new(12.0, 440.0).lh(18.0).features("\"tnum\"");
/// The field's text.
const FIELD: TextStyle = TextStyle::new(14.0, 440.0).lh(20.0);

/// The element key of the field: a script types into it, and `tx.focus` finds it.
pub const INPUT: &str = "term-find-input";

impl Rundr {
    /// `terminal.find`: the bar opens over the terminal that has the keyboard, its field takes the keys with the selection (when it is one short line) or what
    /// was searched last in it, and the matches are lit. Without a terminal that has the keyboard it does nothing.
    pub fn term_find_open(&mut self, tx: &mut Tx) {
        let Some(key) = self.keyboard_key() else { return };
        let Some(slot) = self.terms.get(&key) else { return };
        let selected = slot.term.selection_text().filter(|t| !t.contains('\n') && t.chars().count() <= 200);
        // Another terminal's bar is closed first: one find at a time.
        if let Some(old) = self.safety.find.key.take().filter(|k| *k != key)
            && let Some(old) = self.terms.get(&old)
        {
            old.term.find_clear();
        }
        let f = &mut self.safety.find;
        if let Some(text) = selected {
            f.edit = TextEdit::new(text);
        } else if f.key.as_deref() != Some(key.as_str()) && f.edit.text.is_empty() {
            f.edit = TextEdit::new("");
        }
        f.edit.anchor = 0;
        f.edit.focused = true;
        f.key = Some(key);
        self.term_find_run();
        tx.focus(INPUT, false);
    }

    /// Finds the field's text again in the terminal the bar is on (the text or the case switch changed).
    pub(crate) fn term_find_run(&mut self) {
        let f = &self.safety.find;
        let Some(slot) = f.key.as_deref().and_then(|k| self.terms.get(k)) else { return };
        slot.term.find(&f.edit.text, f.case);
    }

    fn term_find_changed(&mut self, tx: &mut Tx) {
        tx.instant();
        self.term_find_run();
    }

    /// Enter (`older`) and Shift Enter, the steps: the next match toward older output, or the one before it.
    fn term_find_step(&mut self, older: bool, tx: &mut Tx) {
        tx.instant();
        if let Some(slot) = self.safety.find.key.as_deref().and_then(|k| self.terms.get(k)) {
            slot.term.find_step(older);
        }
    }

    fn term_find_case(&mut self, tx: &mut Tx) {
        tx.instant();
        self.safety.find.case = !self.safety.find.case;
        self.term_find_run();
    }

    /// Escape or the cross: the bar goes, the matches stop being lit and the keys are the terminal's again.
    pub fn term_find_close(&mut self, tx: &mut Tx) {
        tx.instant();
        if let Some(key) = self.safety.find.key.take()
            && let Some(slot) = self.terms.get(&key)
        {
            slot.term.find_clear();
        }
        self.safety.find.edit.focused = false;
        self.focus_element(tx);
    }

    fn term_find_key(&mut self, ev: &KeyEvent, tx: &mut Tx) -> bool {
        if self.safety.find.edit.is_composing() {
            return false;
        }
        let m = ev.mods;
        match ev.key {
            Key::Escape => {
                self.term_find_close(tx);
                true
            }
            Key::Enter | Key::Down | Key::Up if !m.alt && !m.cmd && !m.ctrl => {
                self.term_find_step(!(m.shift || ev.key == Key::Up), tx);
                true
            }
            _ => false,
        }
    }

    /// `terminal.prompt-prev` and `terminal.prompt-next`: the previous (`delta` < 0) or next prompt of the terminal that has the keyboard is the top of
    /// its view. A shell that marks none says so; the first and last prompts say there is no more that way.
    pub fn term_prompt_jump(&mut self, delta: isize) {
        let Some(key) = self.keyboard_key() else { return };
        let Some(slot) = self.terms.get(&key) else { return };
        match slot.term.jump_prompt(delta) {
            PromptJump::Moved => {}
            PromptJump::NoFurther => self.toast(if delta < 0 { "No earlier prompt" } else { "No later prompt" }, "", false, None),
            PromptJump::NoMarks => self.toast("No prompts to jump to", "This shell does not mark its prompts (OSC 133), so there is nothing to jump between.", false, None),
        }
    }

    /// The bar over terminal `key`'s view, while it is open on it.
    pub fn term_find_bar(&self, key: &str) -> Option<El> {
        let f = &self.safety.find;
        if f.key.as_deref() != Some(key) {
            return None;
        }
        let slot = self.terms.get(key)?;
        let p = crate::theme::pal(self.dark());
        let status = slot.term.find_status().unwrap_or_default();
        let searching = !f.edit.text.is_empty();
        let any = status.total > 0;

        let input = opencode_ui::style::field(&f.edit, FIELD)
            .key(INPUT)
            .single_line()
            .spellcheck(false)
            .w(150.0)
            .color(p.text)
            .placeholder("Find in terminal", p.muted)
            .caret(p.text, p.selection)
            .selection_style(p.field_selection)
            .label("Find in terminal")
            .on_edit(|s: &mut Rundr| &mut s.safety.find.edit)
            .on_input_change(|s: &mut Rundr, tx: &mut Tx| s.term_find_changed(tx))
            .on_input_key(|s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx| s.term_find_key(ev, tx))
            .on_submit(|s: &mut Rundr, tx: &mut Tx| s.term_find_step(true, tx));

        // "n of m" with its numbers as odometers, or why there is nothing to count: in a slot of its own width, so the bar keeps its size.
        let count = row().key("term-find-count").w(84.0).justify_end().gap(4.0).center_y();
        let count = if !searching {
            count
        } else if any {
            let at = status.current.map_or(0, |c| c + 1);
            count
                .child(odometer("term-find-at", at.to_string(), at as f64, COUNT, p.muted))
                .child(text("of").font(COUNT).color(p.muted))
                .child(odometer("term-find-total", status.total.to_string(), status.total as f64, COUNT, p.muted))
        } else {
            count.child(text("No results").key("term-find-none").font(COUNT).color(p.muted))
        };

        let case = button(p, "term-find-case", "Match case", text("Aa").font(TextStyle::new(12.0, 520.0).lh(16.0)).color(if f.case { p.text } else { p.icon_muted }), true)
            .fill(if f.case { p.selection } else { rune::Color::TRANSPARENT })
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.term_find_case(tx));
        let prev = step(p, "term-find-prev", "Previous match", true, any).help_keys(["Shift", "Enter"]);
        let next = step(p, "term-find-next", "Next match", false, any).help_keys(["Enter"]);
        let prev = if any { prev.on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.term_find_step(false, tx)) } else { prev };
        let next = if any { next.on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.term_find_step(true, tx)) } else { next };
        let close = button(p, "term-find-close", "Close", icon(&ic::XMARK_SMALL, 14.0).color(p.icon_muted), true)
            .help_keys(["Esc"])
            .on_press_tx(|s: &mut Rundr, tx: &mut Tx| s.term_find_close(tx));

        let bar = row().key("term-find");
        let bar = if f.edit.focused { bar.line(p.v2.border_focus) } else { bar };
        Some(
            bar.pin(None, Some(8.0), Some(12.0), None)
                .h(32.0)
                .px(12.0)
                .gap(8.0)
                .center_y().radius(crate::tokens::radius::CONTROL)
                .fill(p.layer1)
                .elevate(p.overlay)
                .transition(Transition::none())
                .child(icon(&ic::MAGNIFYING_GLASS, 14.0).color(p.icon_muted))
                .child(input)
                .child(count)
                .child(case)
                .child(row().key("term-find-steps").child(prev).child(next))
                .child(close),
        )
    }
}

/// A 24 pt square of the bar: the hover overlay, the tooltip `label`.
fn button(p: &Pal, key: &'static str, label: &'static str, glyph: impl Into<El>, enabled: bool) -> El {
    let b = row().key(key).size(24.0, 24.0).center().radius(crate::tokens::radius::SMALL).role("button").label(label).help(label).child(glyph.into());
    if enabled { b.hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT) } else { b.opacity(0.4).disabled(true) }
}

/// A step button: a chevron, up for the previous match.
fn step(p: &Pal, key: &'static str, label: &'static str, up: bool, enabled: bool) -> El {
    let chevron = icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted);
    button(p, key, label, if up { chevron.rotate(std::f32::consts::PI) } else { chevron }, enabled)
}

/// The terminal's view with the find bar over it when it is open on `key`.
pub fn with_bar(s: &Rundr, key: &str, view: El) -> El {
    match s.term_find_bar(key) {
        Some(bar) => el().key(format!("term-host-{key}")).w_full().h_full().min_w(0.0).min_h(0.0).child(view).child(bar),
        None => view,
    }
}
