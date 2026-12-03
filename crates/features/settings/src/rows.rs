//! The rows of the Settings page that change a setting: a switch, a segmented control, a stepper. The pieces they are made of are `rundr_settings::rows`.

use rundr_settings::Settings;
use rundr_settings::rows::line;
use crate::*;
use rune::{El, Tx, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch};
use rune_theme_opencode::icons as ic;

/// A switch row: its press flips one setting.
pub fn switch<H: PageView>(k: &Kit, key: &'static str, title: &str, detail: &str, on: bool, flip: fn(&mut Settings)) -> El {
    let control = Switch::new(on)
        .label(title.to_owned())
        .hide_label()
        .on_toggle(move |s: &mut H| {
            flip(s.settings_mut());
            s.settings_changed();
        })
        .build(k);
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
        .build(k);
    line(k, key, title, detail, control)
}

/// The control of a stepper row: minus, the value, plus, and Reset. `set(settings, step, reset)` changes the setting by one step (`step` is 1 or -1), or
/// puts it back to its default when `reset`.
pub fn stepper_control<H: PageView>(k: &Kit, key: &'static str, label: &str, value: String, set: fn(&mut Settings, f32, bool)) -> El {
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
    row()
        .key(format!("{key}-stepper"))
        .gap(4.0)
        .center_y()
        .child(button(&ic::MINUS, format!("Decrease {label}"), false))
        .child(text(value).key(format!("{key}-value")).font(rundr_ui::tokens::ty::UI_TNUM).color(c.text_muted).w(52.0))
        .child(button(&ic::PLUS, format!("Increase {label}"), true))
        .child(
            rune_kit::Button::new("Reset")
                .variant(rune_kit::ButtonVariant::Ghost)
                .on_press(move |s: &mut H| {
                    set(s.settings_mut(), 0.0, true);
                    s.settings_changed();
                })
                .build(k)
                .key(format!("{key}-reset")),
        )
}

/// A stepper row.
pub fn stepper<H: PageView>(k: &Kit, key: &'static str, title: &str, detail: &str, value: String, set: fn(&mut Settings, f32, bool)) -> El {
    line(k, key, title, detail, stepper_control::<H>(k, key, title, value, set))
}
