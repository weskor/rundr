//! Settings › Appearance: the theme (its 47 pictures to choose from, with a search and the light, dark or system appearance), the accent, the zoom, the code
//! font, the terminal's font and its size, reduce motion and coloured file icons.

use rundr_settings::rows::{CONTROL_W, line, stacked};
use super::rows::{segments, shown, stepper, switch};
use super::{Entry, Section, always};
use rundr_settings::rendering::{Facts, TextRenderer};
use rundr_settings::{DEFAULT_FONT, MAX_FONT, MAX_ZOOM, MIN_FONT, MIN_ZOOM, ReduceMotion};
use rune::SmoothingSupport;
use crate::*;
use rune::{El, KeyEvent, Span, Tx, col, el, rich, row, text};
use rundr_ui::tokens::border::Borders as _;
use rune_kit::{Combobox, ComboboxOption, Kit, SegmentedControl, TextInput};

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![
    Entry {
        key: "color-theme",
        section: Section::Appearance,
        group: "Theme",
        title: "Colour theme",
        detail: "Colours for the window, the terminals and the code; each theme has both halves",
        fields: &["color_theme", "theme"],
        find: "colour color scheme light dark system appearance palette",
        shown: always,
        build: super::themes::build::<H>,
    },
    Entry {
        key: "code-colors",
        section: Section::Appearance,
        group: "Theme",
        title: "Code colours",
        detail: "The colours of code and diffs: Pierre's (diffs.com), or the colour theme's own",
        fields: &["code_colors"],
        find: "colour color diff syntax highlight pierre opencode theme",
        shown: always,
        build: code_colors,
    },
    Entry {
        key: "accent",
        section: Section::Appearance,
        group: "Interface",
        title: "Accent",
        detail: "Links, focus rings and selection; the theme's own unless you choose one",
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
        detail: "File-type badges in colour in lists and headers; trees stay grey",
        fields: &["coloured_file_icons"],
        find: "colour color badge",
        shown: always,
        build: coloured_icons::<H>,
    },
    Entry {
        key: "code-font",
        section: Section::Appearance,
        group: "Fonts",
        title: "Code font",
        detail: "The font of diffs, paths and figures: OpenMono, or an installed family by name",
        fields: &["code_font"],
        find: "monospace mono openmono plex ibm system ui-monospace sf mono menlo",
        shown: always,
        build: code_font,
    },
    Entry {
        key: "text-rendering",
        section: Section::Appearance,
        group: "Fonts",
        title: "Text rendering",
        detail: "How the window's own text is drawn, switched live; the default is OpenCode's",
        fields: &["text_renderer"],
        find: "font smoothing antialiasing antialiased windfoil subpixel cleartype slug stems weight blurry heavy",
        shown: always,
        build: text_rendering,
    },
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
            .focusable(true).press_on_return()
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
    vec![line(k, "accent", "Accent", "Links, focus rings and selection; the theme's own unless you choose one", rundr_ui::roving::toolbar(swatches, "Accent"))]
}

fn zoom<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let pct = |v: f32| format!("{:.0}%", v * 100.0);
    vec![stepper::<H>(k, "zoom", "Zoom", "Make text and controls larger or smaller across the window, terminals included", shown(pct(s.settings().zoom), pct(1.0)), |st, d, reset| {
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
    vec![switch::<H>(k, "coloured-file-icons", "Coloured file icons", "File-type badges in colour in lists and headers; trees stay grey", s.settings().coloured_file_icons, |st| {
        st.coloured_file_icons = !st.coloured_file_icons;
    })]
}

/// Code colours: Pierre's or the theme's as a segmented control, and a diff in the colours in force (a context line, a removed one and an added one with its changed word),
/// so what a choice looks like is seen where it is made.
fn code_colors<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    use rundr_settings::CodeColors;
    const LABELS: [&str; 2] = ["Pierre", "From the theme"];
    let chosen = CodeColors::ALL.iter().position(|c| *c == s.settings().code_colors);
    let choices = SegmentedControl::new(&LABELS, chosen).label("Code colours").fit().on_pick(|s: &mut H, i: usize, _tx: &mut Tx| {
        s.settings_mut().code_colors = CodeColors::ALL[i.min(1)];
        s.settings_changed();
    });
    let p = rundr_ui::theme::pal(k.dark);
    let (plain, d) = (p.syntax.plain, &p.diff);
    // One line: its row's fill, its number, and its pieces (text, colour) with the one that is the changed word.
    let line = |key: &'static str, fill: rune::Color, number: (&str, rune::Color), pieces: &[(&str, rune::Color)], word: Option<(usize, rune::Color, rune::Color)>| -> El {
        let (mut shown, mut spans) = (String::new(), Vec::new());
        for (i, (piece, ink)) in pieces.iter().enumerate() {
            let at = shown.len();
            shown.push_str(piece);
            let mut span = Span::new(at, shown.len()).color(*ink);
            if let Some((_, fill, ink)) = word.filter(|(w, ..)| *w == i) {
                span.bg = Some(fill);
                // Pierre's changed word keeps its syntax colour.
                if !d.word_syntax {
                    span.color = Some(ink);
                }
            }
            spans.push(span);
        }
        row()
            .key(key)
            .w_full()
            .px(12.0)
            .gap(12.0)
            .fill(fill)
            .child(text(number.0).font(rundr_ui::tokens::ty::CODE).color(number.1))
            .child(rich(shown, spans).font(rundr_ui::tokens::ty::CODE).single_line().grow(1.0).min_w(0.0))
    };
    let c = &p.syntax;
    let sample = col()
        .key("code-colors-sample")
        .w_full()
        .py(4.0)
        .radius(rundr_ui::tokens::radius::CONTROL)
        .clip_rounded(rundr_ui::tokens::radius::CONTROL)
        .fill(p.code_bg)
        .child(line("code-colors-context", p.code_bg, ("41", d.number), &[("fn ", c.keyword), ("total", c.primitive), ("(rows: ", plain), ("&[Row]", c.ty), (") {", c.punctuation)], None))
        .child(line("code-colors-removed", d.del_row, ("42", d.del_bar), &[("    ", plain), ("let", c.keyword), (" n ", c.variable), ("= ", c.operator), ("count", c.primitive), ("(rows) + ", plain), ("1", c.constant), (";", c.punctuation)], Some((6, d.del_word, d.del_word_text))))
        .child(line("code-colors-added", d.add_row, ("42", d.add_bar), &[("    ", plain), ("let", c.keyword), (" n ", c.variable), ("= ", c.operator), ("count", c.primitive), ("(rows) + ", plain), ("2", c.constant), (";", c.punctuation)], Some((6, d.add_word, d.add_word_text))))
        .child(line("code-colors-comment", p.code_bg, ("43", d.number), &[("    ", plain), ("// \"done\"", c.comment), (" ", plain), ("'a'", c.string)], None));
    let control = col().key("code-colors-control").w_full().gap(8.0).items_start().child(choices.build(&rundr_settings::rows::pick_kit(k))).child(sample);
    vec![stacked(k, "code-colors", "Code colours", "The colours of code and diffs: Pierre's (diffs.com), or the colour theme's own", control)]
}

/// The code font: the three choices as a segmented control, an installed family typed beside them, and a line of code in the font in force, so what a choice looks like is
/// seen where it is made.
fn code_font<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    use rundr_settings::code_font::{self as cf, Choice};
    const CHOICES: [&str; 3] = [cf::OPEN_MONO, cf::PLEX, cf::SYSTEM];
    let chosen = match cf::choice(&s.settings().code_font) {
        Choice::OpenMono => Some(0),
        Choice::Plex => Some(1),
        Choice::System => Some(2),
        Choice::Family(_) => None,
    };
    let choices = SegmentedControl::new(&CHOICES, chosen).label("Code font").fit().on_pick(|s: &mut H, i: usize, _tx: &mut Tx| {
        s.settings_mut().code_font = CHOICES[i.min(2)].to_owned();
        s.page_mut().code_font = rune::TextEdit::new("");
        s.settings_changed();
    });
    let field = rundr_ui::roving::field(TextInput::new(&s.page().code_font)
        .placeholder("or an installed family, by name")
        .label("Installed code font family")
        .width(Some(CONTROL_W))
        .on_edit(|s: &mut H| &mut s.page_mut().code_font)
        .on_key(|_: &mut H, _: &KeyEvent, _: &mut Tx| false)
        .on_change(|s: &mut H, _tx: &mut Tx| {
            s.settings_mut().code_font = cf::normalized(s.page().code_font.text.trim());
            s.settings_changed();
        })
        .build(k)
        .key("code-font-input"));
    let sample = row()
        .key("code-font-sample")
        .w_full()
        .px(12.0)
        .py(8.0)
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(k.c.layer_02)
        .child(text(cf::SAMPLE).font(rundr_ui::tokens::ty::CODE).color(k.c.text_base).wrap().selectable(true).grow(1.0).shrink().min_w(0.0).key("code-font-sample-text"));
    let control = col().key("code-font-control").w_full().gap(8.0).items_start().child(choices.build(&rundr_settings::rows::pick_kit(k))).child(field).child(sample);
    vec![stacked(k, "code-font", "Code font", "The font of diffs, paths and figures: OpenMono, or an installed family by name", control)]
}

/// Text rendering: OpenCode's list of ways to draw text, the one this machine draws by default first; a choice it cannot draw is listed disabled with its reason.
fn text_rendering<H: PageView>(s: &H, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let facts = Facts::here();
    let options: Vec<ComboboxOption> = TextRenderer::ALL
        .iter()
        .map(|r| {
            let mut o = ComboboxOption::new(r.name(), r.label(facts));
            if let SmoothingSupport::No(reason) | SmoothingSupport::Fallback(reason) = r.support(facts) {
                o.detail = reason.to_owned();
                o.disabled = matches!(r.support(facts), SmoothingSupport::No(_));
            }
            o
        })
        .collect();
    let chooser = Combobox::new("text-rendering-box", &s.page().render_box, &options, |s: &mut H| &mut s.page_mut().render_box)
        .label("Text rendering")
        .current(Some(s.settings().text_renderer.name()))
        .search_placeholder("Search text rendering")
        .empty_message("Nothing matches")
        .width(CONTROL_W)
        .on_choose(|s: &mut H, id: &str, _tx: &mut Tx| {
            s.settings_mut().text_renderer = TextRenderer::parse(id);
            s.settings_changed();
        })
        .build(k, layer);
    vec![line(
        k,
        "text-rendering",
        "Text rendering",
        "How the window's own text is drawn, switched live; the default is OpenCode's",
        row().key("text-rendering-chooser").child(chooser),
    )]
}

fn terminal_font<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let field = rundr_ui::roving::field(TextInput::new(&s.page().font)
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
        .key("font-input"));
    vec![line(k, "font", "Terminal font", "A family name, or a list; empty is the system monospace", field)]
}

fn terminal_size<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let pt = |v: f32| format!("{v:.0} pt");
    vec![stepper::<H>(k, "font-size", "Terminal font size", "Points at zoom 100%", shown(pt(s.settings().font_size), pt(DEFAULT_FONT)), |st, d, reset| {
        st.font_size = if reset { DEFAULT_FONT } else { (st.font_size + d).clamp(MIN_FONT, MAX_FONT) };
    })]
}
