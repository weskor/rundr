//! The rows of the Settings page that change a setting: a switch, a segmented control, a stepper. The pieces they are made of are `rundr_settings::rows`.

use rundr_settings::Settings;
use rundr_settings::rows::line;
use crate::*;
use rune::{El, Tx, el, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch};
use rune_theme_opencode::icons as ic;

/// A switch row: its press flips one setting.
pub fn switch<H: PageView>(k: &Kit, key: &'static str, title: &str, detail: &str, on: bool, flip: fn(&mut Settings)) -> El {
    let control = rundr_ui::switch::build(k, Switch::new(on)
        .label(title.to_owned())
        .hide_label()
        .on_toggle(move |s: &mut H| {
            flip(s.settings_mut());
            s.settings_changed();
        }));
    line(k, key, title, detail, control)
}

/// A row whose control is a segmented control: `pick` sets the setting from the index chosen.
pub fn segments<H: PageView>(k: &Kit, key: &'static str, title: &str, detail: &str, labels: &[&str], selected: Option<usize>, pick: fn(&mut Settings, usize)) -> El {
    let control = SegmentedControl::new(labels, selected)
        .label(title.to_owned())
        .on_pick(move |s: &mut H, i: usize, _tx: &mut Tx| {
            pick(s.settings_mut(), i);
            s.settings_changed();
        })
        .build(&rundr_settings::rows::pick_kit(k));
    line(k, key, title, detail, control)
}

/// A stepper's value as it is drawn, and what Reset would put back: `None` while the value already is the default (there is nothing to reset).
pub struct Shown {
    pub value: String,
    pub default: Option<String>,
}

/// `value` as drawn, with its unit, and the default as drawn the same way: Reset shows while they differ.
pub fn shown(value: String, default: String) -> Shown {
    let default = (value != default).then_some(default);
    Shown { value, default }
}

/// A setting's label in the middle of a sentence ("Increase background opacity", not "Increase Background opacity"): its first letter lower-case, unless the word is an acronym ("UI zoom").
fn in_a_sentence(label: &str) -> String {
    let mut chars = label.chars();
    match (chars.next(), chars.next()) {
        (Some(first), Some(second)) if first.is_uppercase() && !second.is_uppercase() => format!("{}{}", first.to_lowercase(), &label[first.len_utf8()..]),
        _ => label.to_owned(),
    }
}

/// What an icon button's 28 pt box has on each side of its 16 pt glyph.
const GLYPH_INSET: f32 = 6.0;

/// The control of a stepper row: minus, the value, plus, and before them a quiet reset icon while the value is not the default (its place is kept). The plus ends the row: its glyph, not its
/// box, is what stands on the edge the switches and the segmented controls end at.
/// `set(settings, step, reset)` changes the setting by one step (`step` is 1 or -1), or puts it back to its default when `reset`.
pub fn stepper_control<H: PageView>(k: &Kit, key: &'static str, label: &str, shown: Shown, set: fn(&mut Settings, f32, bool)) -> El {
    let c = &k.c;
    let button = |icon: &'static rune::Icon, name: String, up: bool| {
        let button = IconButton::new(icon)
            .control_size(ControlSize::Regular)
            .variant(IconButtonVariant::GhostMuted)
            .label(name.clone())
            .on_press(move |s: &mut H| {
                set(s.settings_mut(), if up { 1.0 } else { -1.0 }, false);
                s.settings_changed();
            })
            .build(k)
            .key(format!("{key}-{}", if up { "up" } else { "down" }));
        rundr_ui::widgets::tip(button, &name)
    };
    let reset = match shown.default {
        Some(default) => {
            let name = format!("Reset to {default}");
            let button = IconButton::new(&ic::RESET)
                .control_size(ControlSize::Regular)
                .variant(IconButtonVariant::GhostMuted)
                .label(name.clone())
                .on_press(move |s: &mut H| {
                    set(s.settings_mut(), 0.0, true);
                    s.settings_changed();
                })
                .build(k)
                .key(format!("{key}-reset"));
            rundr_ui::widgets::tip(button, &name)
        }
        None => el().w(28.0).h(28.0).a11y_hidden().key(format!("{key}-reset-room")),
    };
    row()
        .key(format!("{key}-stepper"))
        .gap(4.0)
        .center_y()
        .mr(-GLYPH_INSET)
        .child(reset)
        .child(button(&ic::MINUS, format!("Decrease {}", in_a_sentence(label)), false))
        .child(row().w(64.0).justify_center().child(text(shown.value).key(format!("{key}-value")).font(rundr_ui::tokens::ty::UI_TNUM).color(c.text_base)))
        .child(button(&ic::PLUS, format!("Increase {}", in_a_sentence(label)), true))
}

/// A stepper row.
pub fn stepper<H: PageView>(k: &Kit, key: &'static str, title: &str, detail: &str, shown: Shown, set: fn(&mut Settings, f32, bool)) -> El {
    line(k, key, title, detail, stepper_control::<H>(k, key, title, shown, set))
}
