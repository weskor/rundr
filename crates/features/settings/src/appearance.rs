//! Settings › Appearance: the theme (its 47 pictures to choose from, with a search and the light, dark or system appearance), the accent, the zoom, the code
//! font, the terminal's font and its size, reduce motion and coloured file icons.

use rundr_settings::rows::{CONTROL_W, line};
use super::rows::{segments, stepper, switch};
use super::{Entry, Section, always};
use rundr_settings::{DEFAULT_FONT, MAX_FONT, MAX_ZOOM, MIN_FONT, MIN_ZOOM, ReduceMotion};
use crate::*;
use rune::{El, KeyEvent, Tx, el, row};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Kit, TextInput};

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "color-theme",
        section: Section::Appearance,
        group: "Theme",
        title: "Colour theme",
        detail: "Colours for the whole window, the terminal's ground and the code. Each theme has a light and a dark half",
        fields: &["color_theme", "theme"],
        find: "colour color scheme light dark system appearance palette",
        shown: always,
        build: super::themes::build::<H>,
    },
    Entry {
        key: "accent",
        section: Section::Appearance,
        group: "Interface",
        title: "Accent",
        detail: "Links, focus rings, selection and the primary button; the theme's own unless you choose one",
        fields: &["accent"],
        find: "colour color highlight blue",
        shown: always,
        build: accent::<H>,
    },
    Entry { key: "zoom", section: Section::Appearance, group: "Interface", title: "Zoom", detail: "Make text and controls larger or smaller across the window, terminals included", fields: &["zoom"], find: "scale size", shown: always, build: zoom },
    Entry {
        key: "reduce-motion",
        section: Section::Appearance,
        group: "Interface",
        title: "Reduce motion",
        detail: "Everything that moves lands at once. System follows the system's own setting",
        fields: &["reduce_motion"],
        find: "animation animations transitions accessibility motion",
        shown: always,
        build: reduce_motion::<H>,
    },
    Entry {
        key: "coloured-file-icons",
        section: Section::Appearance,
        group: "Interface",
        title: "Coloured file icons",
        detail: "File-type badges in colour in lists, headers and the file palette; trees stay grey",
        fields: &["coloured_file_icons"],
        find: "colour color badge",
        shown: always,
        build: coloured_icons::<H>,
    },
    Entry { key: "code-font", section: Section::Appearance, group: "Fonts", title: "Code font", detail: "The font of diffs, excerpts, paths and figures", fields: &["code_font"], find: "monospace mono openmono plex", shown: always, build: code_font },
    Entry { key: "font", section: Section::Appearance, group: "Fonts", title: "Terminal font", detail: "A family name, or a list; empty is the system monospace", fields: &["font"], find: "monospace mono openmono menlo", shown: always, build: terminal_font },
    Entry { key: "font-size", section: Section::Appearance, group: "Fonts", title: "Terminal font size", detail: "Points at zoom 100%", fields: &["font_size"], find: "text", shown: always, build: terminal_size },
    ]
}

fn accent<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let current = s.settings().accent.as_str();
    let swatch = |key: String, label: &str, fill: rune::Color, on: bool, spec: &'static str| -> El {
        let ring = if on { k.c.text_base } else { rune::Color::TRANSPARENT };
        let dot = el().key(format!("{key}-dot")).size(16.0, 16.0).radius(rundr_ui::tokens::radius::round(16.0)).fill(fill);
        let b = row()
            .key(key)
            .size(24.0, 24.0).radius(rundr_ui::tokens::radius::POPOVER)
            .center().ring(ring)
            .hover(k.c.hover)
            .role("button")
            .label(label.to_owned())
            .focus_selected(on)
            .on_press(move |s: &mut H| {
                s.settings_mut().accent = spec.to_owned();
                s.settings_changed();
            })
            .child(dot);
        rundr_ui::widgets::tip(b, label)
    };
    let own = rundr_ui::theme::swatches().iter().find(|t| t.id == s.settings().color_theme).map_or(k.c.text_accent, |t| t.look[usize::from(k.dark)].accent);
    let mut swatches = row().key("accent-swatches").gap(6.0).center_y().child(swatch("accent-theme".into(), "Theme's own", own, current.is_empty(), ""));
    for (name, hex) in rundr_ui::theme::ACCENTS {
        let fill = rundr_ui::theme::hex(hex).unwrap_or(k.c.text_accent);
        swatches = swatches.child(swatch(format!("accent-{}", name.to_lowercase()), name, fill, current == hex, hex));
    }
    vec![line(k, "accent", "Accent", "Links, focus rings, selection and the primary button; the theme's own unless you choose one", swatches)]
}

fn zoom<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper::<H>(k, "zoom", "Zoom", "Make text and controls larger or smaller across the window, terminals included", format!("{:.0}%", s.settings().zoom * 100.0), |st, d, reset| {
        st.zoom = if reset { 1.0 } else { rundr_settings::next_zoom(st.zoom, d as i32).clamp(MIN_ZOOM, MAX_ZOOM) };
    })]
}

fn reduce_motion<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments::<H>(
        k,
        "reduce-motion",
        "Reduce motion",
        "Everything that moves lands at once. System follows the system's own setting",
        &["System", "On", "Off"],
        ReduceMotion::ALL.iter().position(|m| *m == s.settings().reduce_motion),
        |st, i| st.reduce_motion = ReduceMotion::ALL[i.min(2)],
    )]
}

fn coloured_icons<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch::<H>(k, "coloured-file-icons", "Coloured file icons", "File-type badges in colour in lists, headers and the file palette; trees stay grey", s.settings().coloured_file_icons, |st| {
        st.coloured_file_icons = !st.coloured_file_icons;
    })]
}

fn code_font<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments::<H>(k, "code-font", "Code font", "The font of diffs, excerpts, paths and figures", &["IBM Plex Mono", "OpenMono"], Some(usize::from(!s.settings().code_font.is_empty())), |st, i| {
        st.code_font = if i == 1 { rundr_settings::code_font::OPEN_MONO.into() } else { String::new() };
    })]
}

fn terminal_font<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let field = TextInput::new(&s.page().font)
        .placeholder("system monospace")
        .label("Terminal font family")
        .width(Some(CONTROL_W))
        .on_edit(|s: &mut H| &mut s.page_mut().font)
        .on_key(|_: &mut H, _: &KeyEvent, _: &mut Tx| false)
        .on_change(|s: &mut H, _tx: &mut Tx| {
            s.settings_mut().font = s.page().font.text.trim().to_owned();
            s.settings_changed();
        })
        .build(k)
        .key("font-input");
    vec![line(k, "font", "Terminal font", "A family name, or a list; empty is the system monospace", field)]
}

fn terminal_size<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper::<H>(k, "font-size", "Terminal font size", "Points at zoom 100%", format!("{:.0}", s.settings().font_size), |st, d, reset| {
        st.font_size = if reset { DEFAULT_FONT } else { (st.font_size + d).clamp(MIN_FONT, MAX_FONT) };
    })]
}
