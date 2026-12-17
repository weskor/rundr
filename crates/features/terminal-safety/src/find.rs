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

use crate::SafetyHost;
use rundr_ui::tokens::ty;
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
const COUNT: TextStyle = ty::UI_SMALL_TNUM;
/// The field's text.
const FIELD: TextStyle = ty::MD;

/// The element key of the field: a script types into it, and `tx.focus` finds it.
pub const INPUT: &str = "term-find-input";

/// `terminal.find`: the bar opens over the terminal that has the keyboard, its field takes the keys with the selection (when it is one short line) or what
/// was searched last in it, and the matches are lit. Without a terminal that has the keyboard it does nothing.
pub fn term_find_open(s: &mut dyn SafetyHost, tx: &mut Tx) {
    let Some(key) = s.keyboard_key() else { return };
    let Some(slot) = s.term(&key) else { return };
    let selected = slot.selection_text().filter(|t| !t.contains('\n') && t.chars().count() <= 200);
    // Another terminal's bar is closed first: one find at a time.
    if let Some(old) = s.safety_mut().find.key.take().filter(|k| *k != key)
        && let Some(old) = s.term(&old)
    {
        old.find_clear();
    }
    let f = &mut s.safety_mut().find;
    if let Some(text) = selected {
        f.edit = TextEdit::new(text);
    } else if f.key.as_deref() != Some(key.as_str()) && f.edit.text.is_empty() {
        f.edit = TextEdit::new("");
    }
    f.edit.anchor = 0;
    f.edit.focused = true;
    f.key = Some(key);
    term_find_run(s);
    tx.focus(INPUT, false);
}

/// Finds the field's text again in the terminal the bar is on (the text or the case switch changed).
pub fn term_find_run(s: &mut dyn SafetyHost) {
    let f = &s.safety().find;
    let Some(slot) = f.key.as_deref().and_then(|k| s.term(k)) else { return };
    slot.find(&f.edit.text, f.case);
}

pub fn term_find_changed(s: &mut dyn SafetyHost, tx: &mut Tx) {
    tx.instant();
    term_find_run(s);
}

/// Enter (`older`) and Shift Enter, the steps: the next match toward older output, or the one before it.
pub fn term_find_step(s: &mut dyn SafetyHost, older: bool, tx: &mut Tx) {
    tx.instant();
    if let Some(slot) = s.safety().find.key.as_deref().and_then(|k| s.term(k)) {
        slot.find_step(older);
    }
}

pub fn term_find_case(s: &mut dyn SafetyHost, tx: &mut Tx) {
    tx.instant();
    s.safety_mut().find.case = !s.safety().find.case;
    term_find_run(s);
}

/// Escape or the cross: the bar goes, the matches stop being lit and the keys are the terminal's again.
pub fn term_find_close(s: &mut dyn SafetyHost, tx: &mut Tx) {
    tx.instant();
    if let Some(key) = s.safety_mut().find.key.take()
        && let Some(slot) = s.term(&key)
    {
        slot.find_clear();
    }
    s.safety_mut().find.edit.focused = false;
    s.focus_element(tx);
}

pub fn term_find_key(s: &mut dyn SafetyHost, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if s.safety().find.edit.is_composing() {
        return false;
    }
    let m = ev.mods;
    match ev.key {
        Key::Escape => {
            term_find_close(s, tx);
            true
        }
        Key::Enter | Key::Down | Key::Up if !m.alt && !m.cmd && !m.ctrl => {
            term_find_step(s, !(m.shift || ev.key == Key::Up), tx);
            true
        }
        _ => false,
    }
}

/// `terminal.prompt-prev` and `terminal.prompt-next`: the previous (`delta` < 0) or next prompt of the terminal that has the keyboard is the top of
/// its view. A shell that marks none says so; the first and last prompts say there is no more that way.
pub fn term_prompt_jump(s: &mut dyn SafetyHost, delta: isize) {
    let Some(key) = s.keyboard_key() else { return };
    let Some(slot) = s.term(&key) else { return };
    match slot.jump_prompt(delta) {
        PromptJump::Moved => {}
        PromptJump::NoFurther => s.toast(if delta < 0 { "No earlier prompt" } else { "No later prompt" }, "", false),
        PromptJump::NoMarks => s.toast("No prompts to jump to", "This shell does not mark its prompts (OSC 133), so there is nothing to jump between.", false),
    }
}

/// The bar over terminal `key`'s view, while it is open on it.
pub fn term_find_bar<H: SafetyHost + 'static>(s: &H, key: &str) -> Option<El> {
    let f = &s.safety().find;
    if f.key.as_deref() != Some(key) {
        return None;
    }
    let slot = s.term(key)?;
    let p = rundr_ui::theme::pal(s.dark());
    let status = slot.find_status().unwrap_or_default();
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
        .on_edit(|s: &mut H| &mut s.safety_mut().find.edit)
        .on_input_change(|s: &mut H, tx: &mut Tx| term_find_changed(s, tx))
        .on_input_key(|s: &mut H, ev: &KeyEvent, tx: &mut Tx| term_find_key(s, ev, tx))
        .on_submit(|s: &mut H, tx: &mut Tx| term_find_step(s, true, tx));

    // "n of m" with its numbers as odometers, or why there is nothing to count: in a slot of its own width, so the bar keeps its size.
    // The last digit's slot reaches `overhang` past the figures: the slot has that much more padding and margin at its end.
    let hang = opencode_ui::odometer::overhang(COUNT);
    let count = row().key("term-find-count").w(84.0 + hang).pr(hang).mr(-hang).justify_end().gap(4.0).center_y();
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

    let case = button(p, "term-find-case", "Match case", text("Aa").font(ty::SECTION).color(if f.case { p.text } else { p.icon_muted }), true)
        .fill(if f.case { p.selection } else { rune::Color::TRANSPARENT })
        .on_press(|s: &mut H, tx: &mut Tx| term_find_case(s, tx));
    let prev = rundr_ui::widgets::help_keys(step(p, "term-find-prev", "Previous match", true, any), ["Shift", "Enter"]);
    let next = rundr_ui::widgets::help_keys(step(p, "term-find-next", "Next match", false, any), ["Enter"]);
    let prev = if any { prev.on_press(|s: &mut H, tx: &mut Tx| term_find_step(s, false, tx)) } else { prev };
    let next = if any { next.on_press(|s: &mut H, tx: &mut Tx| term_find_step(s, true, tx)) } else { next };
    let close = rundr_ui::widgets::help_keys(button(p, "term-find-close", "Close", icon(&ic::XMARK_SMALL, 14.0).color(p.icon_muted), true), ["Esc"])
        .on_press(|s: &mut H, tx: &mut Tx| term_find_close(s, tx));

    let bar = row().key("term-find");
    let bar = if f.edit.focused { bar.line(p.v2.border_focus) } else { bar };
    Some(
        bar.pin(None, Some(8.0), Some(12.0), None)
            .h(32.0)
            .px(12.0)
            .gap(8.0)
            .center_y().radius(rundr_ui::tokens::radius::CONTROL)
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


/// A 24 pt square of the bar: the hover overlay, the tooltip `label`.
fn button(p: &Pal, key: &'static str, label: &'static str, glyph: impl Into<El>, enabled: bool) -> El {
    let b = row().key(key).size(24.0, 24.0).center().radius(rundr_ui::tokens::radius::SMALL).role("button").label(label).help(label).child(glyph.into());
    if enabled { b.hover(p.hover).press(p.pressed).hover_motion(INSTANT, INSTANT) } else { b.opacity(0.4).disabled(true) }
}

/// A step button: a chevron, up for the previous match.
fn step(p: &Pal, key: &'static str, label: &'static str, up: bool, enabled: bool) -> El {
    let chevron = icon(&ic::CHEVRON_DOWN, 14.0).color(p.icon_muted);
    button(p, key, label, if up { chevron.rotate(std::f32::consts::PI) } else { chevron }, enabled)
}

/// The terminal's view with the find bar over it when it is open on `key`.
pub fn with_bar<H: SafetyHost + 'static>(s: &H, key: &str, view: El) -> El {
    match term_find_bar(s, key) {
        Some(bar) => el().key(format!("term-host-{key}")).w_full().h_full().min_w(0.0).min_h(0.0).child(view).child(bar),
        None => view,
    }
}
