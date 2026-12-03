//! The pieces every row of the Settings page is made of, in OpenCode's settings pattern (`features/settings` pages: a section title 13/530 over a `layer1`
//! card of rows with hairline dividers, each row the words on the left, a label over a muted description, and its control at the right; no row is under 48).

use crate::settings::Settings;
use crate::state::Rundr;
use rune::{El, Tx, col, row, text};
use rune_kit::{ControlSize, IconButton, IconButtonVariant, Kit, SegmentedControl, Switch};
use rune_theme_opencode::icons as ic;

/// The shortest a row is.
pub const ROW_MIN: f32 = 48.0;
/// How wide a field or a chooser at the right of a row is.
pub const CONTROL_W: f32 = 240.0;

/// A section's title over its card: 13/530. The page's column spaces its blocks 24 apart; the title sits 12 above its card, as OpenCode's does.
pub fn heading(k: &Kit, key: impl Into<String>, title: &str) -> El {
    row().key(key.into()).w_full().h(28.0).items_end().pb(6.0).mb(-18.0).child(text(title.to_owned()).font(k.ty.ui_medium).color(k.c.text_base))
}

/// A card of rows: `layer_01`, 8 pt corners (an inner card), a hairline between one row and the next.
pub fn card(k: &Kit, key: impl Into<String>, rows: Vec<El>) -> El {
    let key = key.into();
    let mut card = col().key(key.clone()).w_full().radius(crate::tokens::radius::CARD_INNER).fill(k.c.layer_01).clip_rounded(crate::tokens::radius::CARD_INNER);
    for (i, r) in rows.into_iter().enumerate() {
        if i > 0 {
            card = card.child(crate::tokens::border::rule_h(k.c.border_muted).key(format!("{key}-rule-{i}")));
        }
        card = card.child(r);
    }
    card
}

/// The words of a row: its label over its description.
pub fn words(k: &Kit, key: String, title: &str, detail: &str) -> El {
    let mut words = col().key(key).gap(2.0).min_w(0.0).shrink().child(text(title.to_owned()).font(k.ty.ui).color(k.c.text_base).key("title"));
    if !detail.is_empty() {
        words = words.child(text(detail.to_owned()).font(k.ty.text_xsmall).color(k.c.text_muted).wrap().key("detail"));
    }
    words
}

/// A row: the words at the left (`<key>-words`: they shrink, and wrap, before the control does) and `control` at the right edge.
pub fn line(k: &Kit, key: &'static str, title: &str, detail: &str, control: El) -> El {
    row().key(key).w_full().min_h(ROW_MIN).px(16.0).py(10.0).gap(16.0).center_y().justify_between().child(words(k, format!("{key}-words"), title, detail)).child(control)
}

/// A row whose control is as wide as the card, under the words (a text area).
pub fn stacked(k: &Kit, key: &'static str, title: &str, detail: &str, control: El) -> El {
    col().key(key).w_full().min_h(ROW_MIN).px(16.0).py(12.0).gap(10.0).child(words(k, format!("{key}-words"), title, detail)).child(control)
}

/// A row with only a line of text (a status, an error).
pub fn note(key: &'static str, inner: El) -> El {
    row().key(key).w_full().min_h(ROW_MIN).px(16.0).py(10.0).gap(8.0).center_y().child(inner)
}

/// A switch row: its press flips one setting.
pub fn switch(k: &Kit, key: &'static str, title: &str, detail: &str, on: bool, flip: fn(&mut Settings)) -> El {
    let control = Switch::new(on)
        .label(title.to_owned())
        .hide_label()
        .on_toggle(move |s: &mut Rundr| {
            flip(&mut s.settings);
            s.settings_changed();
        })
        .build(k);
    line(k, key, title, detail, control)
}

/// A row whose control is a segmented control: `pick` sets the setting from the index chosen.
pub fn segments(k: &Kit, key: &'static str, title: &str, detail: &str, labels: &[&str], selected: Option<usize>, pick: fn(&mut Settings, usize)) -> El {
    let control = SegmentedControl::new(labels, selected)
        .label(title.to_owned())
        .on_pick(move |s: &mut Rundr, i: usize, _tx: &mut Tx| {
            pick(&mut s.settings, i);
            s.settings_changed();
        })
        .build(k);
    line(k, key, title, detail, control)
}

/// The control of a stepper row: minus, the value, plus, and Reset. `set(settings, step, reset)` changes the setting by one step (`step` is 1 or -1), or
/// puts it back to its default when `reset`.
pub fn stepper_control(k: &Kit, key: &'static str, label: &str, value: String, set: fn(&mut Settings, f32, bool)) -> El {
    let c = &k.c;
    let button = |icon: &'static rune::Icon, name: String, up: bool| {
        let button = IconButton::new(icon)
            .control_size(ControlSize::Regular)
            .variant(IconButtonVariant::GhostMuted)
            .label(name.clone())
            .on_press(move |s: &mut Rundr| {
                set(&mut s.settings, if up { 1.0 } else { -1.0 }, false);
                s.settings_changed();
            })
            .build(k)
            .key(format!("{key}-{}", if up { "up" } else { "down" }));
        crate::views::tip(button, &name)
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
                .on_press(move |s: &mut Rundr| {
                    set(&mut s.settings, 0.0, true);
                    s.settings_changed();
                })
                .build(k)
                .key(format!("{key}-reset")),
        )
}

/// A stepper row.
pub fn stepper(k: &Kit, key: &'static str, title: &str, detail: &str, value: String, set: fn(&mut Settings, f32, bool)) -> El {
    line(k, key, title, detail, stepper_control(k, key, title, value, set))
}
