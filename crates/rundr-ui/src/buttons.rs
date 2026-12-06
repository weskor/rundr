//! The 28 pt controls of OpenCode's bars and dialogs: a text button (the one filled `primary`, or on `layer2`), a ghost text button and a ghost icon button. Each leaves
//! the keyboard where it was ([`leaves_keys`]): a dialog's footer buttons are made focusable by [`crate::dialog::focusable`] instead. The press is the caller's.

use opencode_ui::focus::FocusExt as _;
use opencode_ui::palette::Pal;
use opencode_ui::style::{INSTANT, UI_MED};
use rune::{El, el, row, text};
use rune_kit::{Button, ButtonVariant, ControlSize};

/// A control's height.
pub const CONTROL_H: f32 = 28.0;

/// A button of a view that does not take the keyboard: it is not a Tab stop, and pressing it leaves the focus where it was (so a key typed after it still reaches the view).
pub fn leaves_keys(button: El) -> El {
    button.focusable(false).preserve_focus_on_press(true)
}

/// A control of a bar that a roving group reaches (`roving::toolbar`, `tabs`) or a button that is a Tab stop of its own ("Cancel", "Add note"): the keyboard gets to it (Tab to the group, the arrows inside, the ring
/// inside its edge), and a press leaves the keyboard where it was. **Enter presses the button that has the ring, as Space does**: Rune presses a button on Space only (`press_on_return` covers a view with no key
/// handler around it), and a view that holds the keyboard has one on an ancestor (the diff's line takes Enter to start a note), which is asked first; so the button answers Enter itself, with the Space it stands for.
pub fn member(button: El, p: &Pal) -> El {
    button.focusable(true).press_on_return().preserve_focus_on_press(true).focus_inset(p).on_key_any(enter_is_space)
}

fn enter_is_space(ev: &rune::KeyEvent, tx: &mut rune::Tx) -> bool {
    if ev.key != rune::Key::Enter || ev.mods != rune::Mods::default() {
        return false;
    }
    if !tx.key_repeat() {
        tx.send_key(rune::KeyEvent { key: rune::Key::Text(" ".into()), mods: rune::Mods::default() });
    }
    true
}

/// A 28 pt text button: the one filled `primary`, or one on `layer2`. Its press is the caller's; it does not take the keyboard. The primary is the neutral contrast fill (the kit's
/// `ButtonVariant::Contrast`: light on dark, dark on light), never the accent blue: the accent is for links and unread, not for what a screen asks of the person. For a confirmation that
/// destroys something use `dialog::Spec::destroys`.
pub fn text_button(p: &Pal, key: &'static str, label: &str, primary: bool) -> El {
    if primary {
        return filled(p, key, label, ButtonVariant::Contrast);
    }
    let b = row().key(key).h(CONTROL_H).px(11.0).radius(crate::tokens::radius::CONTROL).center().role("button").label(label.to_owned());
    let b = b.fill(p.layer2).hover(p.layer3).child(text(label.to_owned()).font(UI_MED).color(p.text));
    leaves_keys(b.hover_motion(INSTANT, INSTANT))
}

/// A 28 pt button that names a destructive confirmation ("Delete", "Close space", "Discard changes"): the kit's Danger variant, outlined on the dialog's ground, the label in the words form of `danger` (4.5:1 on the grounds, as every word).
pub(crate) fn danger_button(p: &Pal, key: &'static str, label: &str) -> El {
    filled(p, key, label, ButtonVariant::Danger)
}

/// The kit's 28 pt button of `variant`, keyed, that leaves the keys where they were. Built with the window's own kit (`theme::kit`), not `palette::kit(p)`: only that one has the status inks as words,
/// so the danger label is not the diff-delete hue.
fn filled(p: &Pal, key: &'static str, label: &str, variant: ButtonVariant) -> El {
    let b = Button::new(label.to_owned()).variant(variant).control_size(ControlSize::Large).build(crate::theme::kit(p.dark)).key(key);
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
