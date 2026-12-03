//! Settings › Appearance: the theme (its 47 pictures to choose from, with a search and the light, dark or system appearance), the accent, the zoom, the code
//! font, the terminal's font and its size, coloured file icons and which Changes view is drawn.

use super::cards::{Pick, Sketch, choice};
use super::rows::{CONTROL_W, line, segments, stepper, switch};
use super::{Entry, Section, always};
use crate::settings::{self, ChangesUi, DEFAULT_FONT, MAX_FONT, MAX_ZOOM, MIN_FONT, MIN_ZOOM};
use crate::state::Rundr;
use rune::{El, KeyEvent, Tx, el, row};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Kit, TextInput};

pub const ENTRIES: &[Entry] = &[
    Entry {
        key: "color-theme",
        section: Section::Appearance,
        group: "Theme",
        title: "Colour theme",
        detail: "Colours for the whole window, the terminal's ground and the code. Each theme has a light and a dark half",
        fields: &["color_theme", "theme"],
        find: "colour color scheme light dark system appearance palette",
        shown: always,
        build: super::themes::build,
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
        build: accent,
    },
    Entry { key: "zoom", section: Section::Appearance, group: "Interface", title: "Zoom", detail: "Make text and controls larger or smaller across the window, terminals included", fields: &["zoom"], find: "scale size", shown: always, build: zoom },
    Entry {
        key: "coloured-file-icons",
        section: Section::Appearance,
        group: "Interface",
        title: "Coloured file icons",
        detail: "File-type badges in colour in lists, headers and the file palette; trees stay grey",
        fields: &["coloured_file_icons"],
        find: "colour color badge",
        shown: always,
        build: coloured_icons,
    },
    Entry {
        key: "changes-ui",
        section: Section::Appearance,
        group: "Interface",
        title: "Changes view",
        detail: "Classic, or Next: OpenCode's design for Review, its header, tree and diff",
        fields: &["changes_ui"],
        find: "classic next review preview",
        shown: always,
        build: changes_ui,
    },
    Entry { key: "code-font", section: Section::Appearance, group: "Fonts", title: "Code font", detail: "The font of diffs, excerpts, paths and figures", fields: &["code_font"], find: "monospace mono openmono plex", shown: always, build: code_font },
    Entry { key: "font", section: Section::Appearance, group: "Fonts", title: "Terminal font", detail: "A family name, or a list; empty is the system monospace", fields: &["font"], find: "monospace mono openmono menlo", shown: always, build: terminal_font },
    Entry { key: "font-size", section: Section::Appearance, group: "Fonts", title: "Terminal font size", detail: "Points at zoom 100%", fields: &["font_size"], find: "text", shown: always, build: terminal_size },
];

fn accent(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let current = s.settings.accent.as_str();
    let swatch = |key: String, label: &str, fill: rune::Color, on: bool, spec: &'static str| -> El {
        let ring = if on { k.c.text_base } else { rune::Color::TRANSPARENT };
        let dot = el().key(format!("{key}-dot")).size(16.0, 16.0).radius(crate::tokens::radius::round(16.0)).fill(fill);
        let b = row()
            .key(key)
            .size(24.0, 24.0).radius(crate::tokens::radius::POPOVER)
            .center().ring(ring)
            .hover(k.c.hover)
            .role("button")
            .label(label.to_owned())
            .focus_selected(on)
            .on_press(move |s: &mut Rundr| {
                s.settings.accent = spec.to_owned();
                s.settings_changed();
            })
            .child(dot);
        crate::views::tip(b, label)
    };
    let own = crate::theme::swatches().iter().find(|t| t.id == s.settings.color_theme).map_or(k.c.text_accent, |t| t.look[usize::from(k.dark)].accent);
    let mut swatches = row().key("accent-swatches").gap(6.0).center_y().child(swatch("accent-theme".into(), "Theme's own", own, current.is_empty(), ""));
    for (name, hex) in crate::theme::ACCENTS {
        let fill = crate::theme::hex(hex).unwrap_or(k.c.text_accent);
        swatches = swatches.child(swatch(format!("accent-{}", name.to_lowercase()), name, fill, current == hex, hex));
    }
    vec![line(k, "accent", "Accent", "Links, focus rings, selection and the primary button; the theme's own unless you choose one", swatches)]
}

fn zoom(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper(k, "zoom", "Zoom", "Make text and controls larger or smaller across the window, terminals included", format!("{:.0}%", s.settings.zoom * 100.0), |st, d, reset| {
        st.zoom = if reset { 1.0 } else { settings::next_zoom(st.zoom, d as i32).clamp(MIN_ZOOM, MAX_ZOOM) };
    })]
}

fn coloured_icons(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![switch(k, "coloured-file-icons", "Coloured file icons", "File-type badges in colour in lists, headers and the file palette; trees stay grey", s.settings.coloured_file_icons, |st| {
        st.coloured_file_icons = !st.coloured_file_icons;
    })]
}

fn changes_ui(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    // Newly opened Changes tabs draw as it says and the ones open follow it at once; `RUNDR_CHANGES_UI` in the environment of a launch wins over it, and the row says so.
    let pinned = std::env::var("RUNDR_CHANGES_UI").ok().and_then(|v| ChangesUi::parse(&v));
    let detail = match pinned {
        Some(_) => "Set by RUNDR_CHANGES_UI for this launch, which wins over this",
        None => "Classic, or Next: OpenCode's design for Review, its header, tree and diff",
    };
    let picks = vec![Pick { sketch: Sketch::Classic, label: "Classic", on: s.settings.changes_ui == ChangesUi::Classic }, Pick { sketch: Sketch::Next, label: "Next (preview)", on: s.settings.changes_ui == ChangesUi::Next }];
    vec![choice(k, "changes-ui", "Changes view", detail, picks, |st, i| {
        st.changes_ui = if i == 1 { ChangesUi::Next } else { ChangesUi::Classic };
    })]
}

fn code_font(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![segments(k, "code-font", "Code font", "The font of diffs, excerpts, paths and figures", &["IBM Plex Mono", "OpenMono"], Some(usize::from(!s.settings.code_font.is_empty())), |st, i| {
        st.code_font = if i == 1 { crate::fonts::OPEN_MONO.into() } else { String::new() };
    })]
}

fn terminal_font(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let field = TextInput::new(&s.page.font)
        .placeholder("system monospace")
        .label("Terminal font family")
        .width(Some(CONTROL_W))
        .on_edit(|s: &mut Rundr| &mut s.page.font)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .on_change(|s: &mut Rundr, _tx: &mut Tx| {
            s.settings.font = s.page.font.text.trim().to_owned();
            s.settings_changed();
        })
        .build(k)
        .key("font-input");
    vec![line(k, "font", "Terminal font", "A family name, or a list; empty is the system monospace", field)]
}

fn terminal_size(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    vec![stepper(k, "font-size", "Terminal font size", "Points at zoom 100%", format!("{:.0}", s.settings.font_size), |st, d, reset| {
        st.font_size = if reset { DEFAULT_FONT } else { (st.font_size + d).clamp(MIN_FONT, MAX_FONT) };
    })]
}
