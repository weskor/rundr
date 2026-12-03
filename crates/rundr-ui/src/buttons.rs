//! The 28 pt controls of OpenCode's bars and dialogs: a text button (the one filled `primary`, or on `layer2`), a ghost text button and a ghost icon button. Each leaves
//! the keyboard where it was ([`leaves_keys`]): a dialog's footer buttons are made focusable by [`crate::dialog::focusable`] instead. The press is the caller's.

use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI_MED};
use rune::{El, el, row, text};

/// A control's height.
pub const CONTROL_H: f32 = 28.0;

/// A button of a view that does not take the keyboard: it is not a Tab stop, and pressing it leaves the focus where it was (so a key typed after it still reaches the view).
pub fn leaves_keys(button: El) -> El {
    button.focusable(false).preserve_focus_on_press(true)
}

/// A 28 pt text button: the one filled `primary`, or one on `layer2`. Its press is the caller's; it does not take the keyboard.
pub fn text_button(p: &Pal, key: &'static str, label: &str, primary: bool) -> El {
    let b = row().key(key).h(CONTROL_H).px(11.0).radius(crate::tokens::radius::CONTROL).center().role("button").label(label.to_owned());
    let b = if primary {
        b.fill(p.interactive).hover(p.interactive).child(text(label.to_owned()).font(UI_MED).color(p.on_fill))
    } else {
        b.fill(p.layer2).hover(p.layer3).child(text(label.to_owned()).font(UI_MED).color(p.text))
    };
    leaves_keys(b.hover_motion(INSTANT, INSTANT))
}

/// A 28 pt ghost text button: no fill until it is hovered, then the `hover` overlay (and `pressed` while it is down), its words in the base ink. What a screen
/// offers that is not the one thing it asks for: only [`text_button`]'s filled one is that. Its press is the caller's; it does not take the keyboard.
pub fn ghost_button(p: &Pal, key: &'static str, label: &str) -> El {
    let b = row()
        .key(key)
        .h(CONTROL_H)
        .px(11.0).radius(crate::tokens::radius::CONTROL)
        .center()
        .hover(p.hover)
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .child(text(label.to_owned()).font(UI_MED).color(p.text));
    leaves_keys(b)
}

/// A ghost icon button of OpenCode's anatomy: `w`×28, 6 pt corners, no fill until hovered, `layer2` while it is on.
pub fn icon_button(p: &Pal, key: &'static str, glyph: &'static rune::Icon, label: &str, w: f32, on: bool) -> El {
    let b = el()
        .key(key)
        .size(w, CONTROL_H).radius(crate::tokens::radius::CONTROL)
        .center()
        .fill(if on { p.layer2 } else { rune::Color::TRANSPARENT })
        .hover(if on { p.layer2 } else { p.hover })
        .press(p.pressed)
        .hover_motion(INSTANT, INSTANT)
        .role("button")
        .label(label.to_owned())
        .help(label.to_owned())
        .child(rune::icon(glyph, 16.0).color(p.icon));
    leaves_keys(b)
}
