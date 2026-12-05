//! Settings › Terminal: the colours of a terminal (`colours`), the room round its text, its background opacity, the minimum contrast and line height of its text, its text smoothing whether a paste that would run commands is asked about, and how long closed terminals are kept.

use rundr_settings::rows::{line};
use super::rows::{segments, stepper, switch};
use super::{Entry, Section, always};
use rundr_settings::{KeepClosed, LineHeight, Settings, TextSmoothing};
use crate::*;
use rune::{El, Tx};
use rune_kit::{Kit, SegmentedControl};

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    let mut all = crate::colours::entries();
    all.extend(vec![
    Entry {
        key: "padding-x",
        section: Section::Terminal,
        group: "Frame",
        title: "Padding",
        detail: "The room between a terminal's edge and its text, in points",
        fields: &["terminal_padding"],
        find: "margin space left right top bottom",
        shown: always,
        build: padding::<H>,
    },
    Entry {
        key: "opacity",
        section: Section::Terminal,
        group: "Frame",
        title: "Background opacity",
        detail: "Below 100% what is behind a terminal shows through its background",
        fields: &["terminal_opacity"],
        find: "transparent transparency",
        shown: always,
        build: opacity::<H>,
    },
    Entry {
        key: "contrast",
        section: Section::Terminal,
        group: "Text",
        title: "Minimum contrast",
        detail: "The contrast ratio terminal text keeps against its background; off leaves colours alone",
        fields: &["minimum_contrast"],
        find: "wcag legible",
        shown: always,
        build: contrast::<H>,
    },
    Entry {
        key: "smoothing",
        section: Section::Terminal,
        group: "Text",
        title: "Text smoothing",
        detail: "Stem thickening of terminal text. Auto follows Appearance › Text rendering: where the window's text is drawn with font smoothing's heavier stems the terminal is too, and on a Mac the default draws without them, so Auto thickens nothing there. On and Off decide for the terminal alone",
        fields: &["terminal_smoothing"],
        find: "font weight rendering",
        shown: always,
        build: smoothing::<H>,
    },
    Entry {
        key: "line-height",
        section: Section::Terminal,
        group: "Text",
        title: "Line height",
        detail: "How tall a row is: Comfortable is rundr's own, Tight is the font's ascent plus descent, as OpenCode draws it",
        fields: &["terminal_line_height"],
        find: "row spacing leading density compact",
        shown: always,
        build: line_height::<H>,
    },
    Entry {
        key: "paste-warning",
        section: Section::Terminal,
        group: "Safety",
        title: "Ask before pasting commands",
        detail: "Show several lines, or control characters, before they are pasted into a program that did not ask for bracketed paste",
        fields: &["terminal_paste_warning"],
        find: "paste warning multi-line clipboard confirm bracketed",
        shown: always,
        build: paste_warning::<H>,
    },
    Entry {
        key: "keep-closed",
        section: Section::Terminal,
        group: "Safety",
        title: "Keep closed terminals for",
        detail: "After a pane, tab or space is closed its programs keep running for this long, so Undo can bring it back; then they end. Off ends them at once",
        fields: &["terminal_keep_closed"],
        find: "undo close reopen restore closed pane tab space",
        shown: always,
        build: keep_closed::<H>,
    },
    ]);
    all
}

fn keep_closed<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments::<H>(
        k,
        "keep-closed",
        "Keep closed terminals for",
        "After a pane, tab or space is closed its programs keep running for this long, so Undo can bring it back; then they end. Off ends them at once",
        &["Off", "10 s", "30 s", "1 min"],
        KeepClosed::ALL.iter().position(|m| *m == s.settings().terminal_keep_closed),
        |st, i| st.terminal_keep_closed = KeepClosed::ALL[i.min(3)],
    )]
}

fn paste_warning<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(
        k,
        "paste-warning",
        "Ask before pasting commands",
        "Show several lines, or control characters, before they are pasted into a program that did not ask for bracketed paste",
        s.settings().terminal_paste_warning,
        |st| st.terminal_paste_warning = !st.terminal_paste_warning,
    )]
}

fn padding<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let st = s.settings();
    vec![
        stepper::<H>(k, "padding-x", "Padding left and right", "The room between a terminal's edge and its text, in points", format!("{:.0}", st.terminal_padding[0]), |st: &mut Settings, d, reset| {
            st.terminal_padding[0] = if reset { Settings::default().terminal_padding[0] } else { (st.terminal_padding[0] + d * 2.0).clamp(0.0, 64.0) };
        }),
        stepper::<H>(k, "padding-y", "Padding top and bottom", "", format!("{:.0}", st.terminal_padding[1]), |st: &mut Settings, d, reset| {
            st.terminal_padding[1] = if reset { Settings::default().terminal_padding[1] } else { (st.terminal_padding[1] + d * 2.0).clamp(0.0, 64.0) };
        }),
    ]
}

fn opacity<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper::<H>(k, "opacity", "Background opacity", "Below 100% what is behind a terminal shows through its background", format!("{:.0}%", s.settings().terminal_opacity * 100.0), |st, d, reset| {
        st.terminal_opacity = if reset { 1.0 } else { (st.terminal_opacity + d * 0.05).clamp(0.0, 1.0) };
    })]
}

fn contrast<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let st = s.settings();
    vec![stepper::<H>(k, "contrast", "Minimum contrast", "The contrast ratio terminal text keeps against its background; off leaves colours alone", if st.minimum_contrast <= 1.0 { "off".to_owned() } else { format!("{:.1}", st.minimum_contrast) }, |st, d, reset| {
        st.minimum_contrast = if reset { 1.0 } else { (st.minimum_contrast + d * 0.5).clamp(1.0, 21.0) };
    })]
}

fn smoothing<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments::<H>(
        k,
        "smoothing",
        "Text smoothing",
        "Stem thickening of terminal text. Auto follows Appearance › Text rendering: where the window's text is drawn with font smoothing's heavier stems the terminal is too, and on a Mac the default draws without them, so Auto thickens nothing there. On and Off decide for the terminal alone",
        &["Auto", "On", "Off"],
        TextSmoothing::ALL.iter().position(|m| *m == s.settings().terminal_smoothing),
        |st, i| st.terminal_smoothing = TextSmoothing::ALL[i.min(2)],
    )]
}

/// Three words that do not fit the segments a `segments` row has: the control is as wide as the widest of them.
fn line_height<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let chosen = LineHeight::ALL.iter().position(|m| *m == s.settings().terminal_line_height);
    let control = SegmentedControl::new(&["Comfortable", "Compact", "Tight"], chosen).label("Line height").fit().on_pick(|s: &mut H, i: usize, _tx: &mut Tx| {
        s.settings_mut().terminal_line_height = LineHeight::ALL[i.min(2)];
        s.settings_changed();
    });
    vec![line(k, "line-height", "Line height", "How tall a row is", control.build(k))]
}
