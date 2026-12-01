//! Settings › Terminal: the room round a terminal's text, its background opacity, the minimum contrast of its text, its text smoothing and whether a paste that would run commands is asked about.

use super::rows::{segments, stepper, switch};
use super::{Entry, Section, always};
use crate::settings::{Settings, TextSmoothing};
use crate::state::Rundr;
use rune::El;
use rune_kit::Kit;

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "padding-x",
        section: Section::Terminal,
        group: "Frame",
        title: "Padding",
        detail: "The room between a terminal's edge and its text, in points",
        fields: &["terminal_padding"],
        find: "margin space left right top bottom",
        shown: always,
        build: padding,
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
        build: opacity,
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
        build: contrast,
    },
    Entry {
        key: "smoothing",
        section: Section::Terminal,
        group: "Text",
        title: "Text smoothing",
        detail: "Stem thickening of terminal text: Auto does what the window's own text does on this platform",
        fields: &["terminal_smoothing"],
        find: "font weight rendering",
        shown: always,
        build: smoothing,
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
        build: paste_warning,
    },
];

fn paste_warning(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(
        k,
        "paste-warning",
        "Ask before pasting commands",
        "Show several lines, or control characters, before they are pasted into a program that did not ask for bracketed paste",
        s.settings.terminal_paste_warning,
        |st| st.terminal_paste_warning = !st.terminal_paste_warning,
    )]
}

fn padding(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let st = &s.settings;
    vec![
        stepper(k, "padding-x", "Padding left and right", "The room between a terminal's edge and its text, in points", format!("{:.0}", st.terminal_padding[0]), |st: &mut Settings, d, reset| {
            st.terminal_padding[0] = if reset { Settings::default().terminal_padding[0] } else { (st.terminal_padding[0] + d * 2.0).clamp(0.0, 64.0) };
        }),
        stepper(k, "padding-y", "Padding top and bottom", "", format!("{:.0}", st.terminal_padding[1]), |st: &mut Settings, d, reset| {
            st.terminal_padding[1] = if reset { Settings::default().terminal_padding[1] } else { (st.terminal_padding[1] + d * 2.0).clamp(0.0, 64.0) };
        }),
    ]
}

fn opacity(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper(k, "opacity", "Background opacity", "Below 100% what is behind a terminal shows through its background", format!("{:.0}%", s.settings.terminal_opacity * 100.0), |st, d, reset| {
        st.terminal_opacity = if reset { 1.0 } else { (st.terminal_opacity + d * 0.05).clamp(0.0, 1.0) };
    })]
}

fn contrast(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let st = &s.settings;
    vec![stepper(k, "contrast", "Minimum contrast", "The contrast ratio terminal text keeps against its background; off leaves colours alone", if st.minimum_contrast <= 1.0 { "off".to_owned() } else { format!("{:.1}", st.minimum_contrast) }, |st, d, reset| {
        st.minimum_contrast = if reset { 1.0 } else { (st.minimum_contrast + d * 0.5).clamp(1.0, 21.0) };
    })]
}

fn smoothing(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments(
        k,
        "smoothing",
        "Text smoothing",
        "Stem thickening of terminal text: Auto does what the window's own text does on this platform",
        &["Auto", "On", "Off"],
        TextSmoothing::ALL.iter().position(|m| *m == s.settings.terminal_smoothing),
        |st, i| st.terminal_smoothing = TextSmoothing::ALL[i.min(2)],
    )]
}
