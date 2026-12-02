//! The tokens module: where every colour of the app comes from. The chosen colour theme (one of OpenCode's 47, `Settings::color_theme`, in the
//! appearance the window draws) is the one source: the kit the views are built with, `opencode_ui`'s `Pal` (the next Changes view, menus, toasts),
//! the terminal's ground, ink, cursor and selection, the status colours of agents and the space tiles are all read from it ([`pal`], [`kit`]).
//! What stays here as literals is only what no theme carries: the 16 ANSI colours of the terminal (OpenCode keeps its own fixed too, `themes.json`
//! has none), the `#rrggbb` a person picked for a space, and the colours that make an unknown name a legible fallback.

use crate::settings::Settings;
use opencode_ui::palette::{self, Pal};
use opencode_ui::themes;
use rune::Color;
use rune_kit::Kit;
use rundr_term::config::{Config, Rgb, Theme};
use std::cell::{Cell, RefCell};

/// The 16 ANSI colours the terminal draws programs' colour in: herdr-app's graphite set for a dark window, its paper set for a light one. They do not
/// follow the colour theme (OpenCode's terminal keeps its own too); `ansi_contrast` in the tests tabulates them against every theme's ground.
const ANSI_DARK: [u32; 16] = [
    0x45484f, 0xdc8c95, 0xa6bd91, 0xd8be87, 0x96b2d7, 0xb5a2ce, 0x8cbdc3, 0xd2d4d9, 0x818793, 0xf0a5ad, 0xbad5a2, 0xead2a1, 0xb0cbef, 0xcbb7e6, 0xa4d5db, 0xf0f0f2,
];
const ANSI_LIGHT: [u32; 16] = [
    0x25272c, 0xc62a2a, 0x1a7f37, 0x8f5d00, 0x1f62d0, 0x7a45c8, 0x0f6f74, 0x5f6068, 0x7b7e87, 0xd1242f, 0x1f883d, 0x9a6700, 0x0969da, 0x8250df, 0x1b7c83, 0x111214,
];

/// The ANSI set of an appearance.
pub fn ansi_set(dark: bool) -> [u32; 16] {
    if dark { ANSI_DARK } else { ANSI_LIGHT }
}

/// The colour theme in force: the one chosen in the settings, or, while a picker is being moved through, the one it is previewing.
struct Chosen {
    saved: String,
    preview: Option<String>,
    /// Moves whenever what is in force changes, so a thread that has set it on `opencode_ui::themes` knows to do it again.
    version: u64,
}

thread_local! {
    /// The theme in force on this thread: the window's thread keeps it, as it keeps the accent below and as `opencode_ui::themes` keeps its active theme
    /// (that one is per thread, so a theme kept anywhere else would still be drawn with whatever each thread last set). The settings are applied on the
    /// thread that builds the window's views, so a window (or a test's, each on its own thread) has its own theme and no other can change it.
    static CHOSEN: RefCell<Chosen> = const { RefCell::new(Chosen { saved: String::new(), preview: None, version: 1 }) };
}

/// The accents the Appearance section offers beside the theme's own, by name.
pub const ACCENTS: [(&str, &str); 8] = [
    ("Blue", "#4f8cf7"),
    ("Violet", "#8b7cf6"),
    ("Pink", "#d9649a"),
    ("Red", "#e5534b"),
    ("Orange", "#e3814f"),
    ("Yellow", "#d4a72c"),
    ("Green", "#3fae6a"),
    ("Teal", "#22a99a"),
];

/// An accent as the settings keep it: `#rrggbb` in lower case, or empty (the theme's own) for anything else.
pub fn accent_normalized(spec: &str) -> String {
    let spec = spec.trim().to_lowercase();
    let ok = spec.len() == 7 && spec.starts_with('#') && spec[1..].chars().all(|c| c.is_ascii_hexdigit());
    if ok { spec } else { String::new() }
}

thread_local! {
    /// The accent the person chose over the theme's own (`Settings::accent`), if any: the window's thread keeps it (its settings are applied there, as the
    /// theme's tokens are read there), so a test's window is its own.
    static ACCENT: Cell<Option<Color>> = const { Cell::new(None) };
}

/// Puts the person's accent over the theme's (empty: the theme's own).
pub fn set_accent(spec: &str) {
    let accent = hex(&accent_normalized(spec));
    if ACCENT.with(|a| a.replace(accent)) != accent {
        CHOSEN.with_borrow_mut(|c| c.version += 1);
    }
}

/// The accent in force, if the person chose one.
pub fn accent() -> Option<Color> {
    ACCENT.with(Cell::get)
}

thread_local! {
    /// The `version` of [`CHOSEN`] this thread has handed to `opencode_ui::themes::set_active`, which is per thread.
    static SEEN: Cell<u64> = const { Cell::new(0) };
}

/// The id of a theme (`oc-2`, `dracula`), or the default's when `id` names none.
pub fn known(id: &str) -> &str {
    if themes::all().iter().any(|t| t.id == id) { id } else { themes::DEFAULT }
}

/// Makes `id` the saved colour theme (an unknown id is the default).
pub fn set_color_theme(id: &str) {
    let id = known(id).to_owned();
    CHOSEN.with_borrow_mut(|c| {
        if c.saved != id {
            c.saved = id;
            c.version += 1;
        }
    });
}

/// What the settings say that the whole app reads from one place, not from its state: the colour theme and whether file-type badges are in colour.
pub fn apply(settings: &Settings) {
    set_color_theme(&settings.color_theme);
    set_accent(&settings.accent);
    crate::icons::set_coloured_files(settings.coloured_file_icons);
}

/// Shows `id` in place of the saved theme (`None`: the saved one again), for a picker's live preview; nothing is saved.
pub fn preview_color_theme(id: Option<&str>) {
    let id = id.map(|i| known(i).to_owned());
    CHOSEN.with_borrow_mut(|c| {
        if c.preview != id {
            c.preview = id;
            c.version += 1;
        }
    });
}

/// The id of the theme in force.
pub fn color_theme() -> String {
    CHOSEN.with_borrow(|c| {
        let id = c.preview.as_deref().unwrap_or(&c.saved);
        if id.is_empty() { themes::DEFAULT.to_owned() } else { id.to_owned() }
    })
}

/// The id of the saved theme: what a picker restores when it is left with Escape.
pub fn saved_color_theme() -> String {
    CHOSEN.with_borrow(|c| if c.saved.is_empty() { themes::DEFAULT.to_owned() } else { c.saved.clone() })
}

/// What a picker row shows of a theme: its name and, in each half, its accent over its ground.
pub struct Swatch {
    pub id: String,
    pub name: String,
    /// `[fill, edge]` in the light half and in the dark half: the accent, and the theme's own text ink (the ground's contrast) as the edge.
    pub light: [Color; 2],
    pub dark: [Color; 2],
    /// The theme's grounds and inks in each half (`[light, dark]`), for the picture the Appearance cards draw of it.
    pub look: [Look; 2],
}

/// What a theme's picture is painted with: its window ground, pane, raised surface, text, muted text, accent and its added and removed marks.
#[derive(Clone, Copy)]
pub struct Look {
    pub deep: Color,
    pub base: Color,
    pub layer: Color,
    pub text: Color,
    pub muted: Color,
    pub accent: Color,
    pub added: Color,
    pub removed: Color,
}

impl Look {
    fn of(p: &Pal) -> Look {
        Look { deep: p.bg_deep, base: p.bg_base, layer: p.layer1, text: p.text, muted: p.muted, accent: p.accent, added: p.diff_add, removed: p.diff_del }
    }
}

/// Every theme's swatch, in the picker's order, read once (building a theme's tokens for both halves is what it costs, 47 times).
pub fn swatches() -> &'static [Swatch] {
    static ALL: std::sync::LazyLock<Vec<Swatch>> = std::sync::LazyLock::new(|| {
        let all: Vec<Swatch> = themes::all()
            .iter()
            .map(|t| {
                themes::set_active(&t.id);
                let (l, d) = (palette::pal(false), palette::pal(true));
                Swatch { id: t.id.clone(), name: t.name.clone(), light: [l.accent, l.text.alpha(0.5)], dark: [d.accent, d.text.alpha(0.5)], look: [Look::of(l), Look::of(d)] }
            })
            .collect();
        // The thread that read them has had its theme moved about: the next `pal` puts the one in force back.
        SEEN.with(|s| s.set(0));
        all
    });
    &ALL
}

/// A number that changes whenever the theme in force does (a saved choice, a preview starting or ending): what a window compares to know it must restyle what it keeps coloured.
pub fn version() -> u64 {
    CHOSEN.with_borrow(|c| c.version)
}

/// Hands the theme in force to this thread's `opencode_ui::themes` (it keeps it per thread) when it has changed.
fn sync() {
    let version = version();
    if SEEN.with(Cell::get) != version {
        themes::set_active(&color_theme());
        SEEN.with(|s| s.set(version));
    }
}

/// OpenCode's tokens for the theme in force, in an appearance: what the Changes view, the menus and the toasts draw with.
pub fn pal(dark: bool) -> &'static Pal {
    sync();
    let base = palette::pal(dark);
    match accent() {
        Some(accent) => tinted_pal(base, accent),
        None => base,
    }
}

/// The accent as text and as a ring on the theme's ground: itself where it reads at 4.5:1, else mixed towards the theme's ink until it does.
fn reading(accent: Color, base: &Pal) -> Color {
    (0..=10).map(|i| palette::over(accent, base.text, i as f32 / 10.0)).find(|c| contrast(*c, base.bg_base) >= 4.5).unwrap_or(base.text)
}

/// What [`tinted_pal`] and [`tinted_kit`] keep: for each theme (its index and generation), appearance and accent, the value made for it.
type Kept<T> = std::sync::Mutex<Vec<((usize, u64, bool, String), &'static T)>>;

/// `base` with the person's accent where the theme has its own: the accent text and icons, links, the focus ring, the primary fill and the selection wash.
/// Built once for each theme, appearance and accent. OpenCode's API takes its tokens as `&'static Pal` throughout (and its own `palette::pal` keeps them the same
/// way), so a palette made here is kept for the run: one small struct for each distinct choice of theme, appearance and accent that was looked at.
fn tinted_pal(base: &'static Pal, accent: Color) -> &'static Pal {
    static CACHE: Kept<Pal> = std::sync::Mutex::new(Vec::new());
    let key = (base.theme, base.generation, base.dark, accent.hex());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = cache.iter().find(|(k, _)| *k == key) {
        return p;
    }
    let ink = reading(accent, base);
    let mut p = *base;
    p.accent = ink;
    p.accent_hover = ink;
    p.bg_accent = accent;
    p.interactive = accent;
    p.selection = accent.alpha(0.3);
    p.v2.icon_accent = ink;
    p.v2.icon_accent_hover = ink;
    p.v2.text_code_accent = ink;
    p.v2.border_focus = ink;
    let p: &'static Pal = Box::leak(Box::new(p));
    cache.push((key, p));
    p
}

/// The kit the window is built with: OpenCode's, its colours taken from [`pal`], so the kit's components, `opencode_ui`'s and the app's own follow one theme
/// (and the person's accent, over the theme's).
pub fn kit(dark: bool) -> &'static Kit {
    sync();
    let base = palette::pal(dark);
    // The theme's own kit is the cached one for the theme; the accent is put over a copy.
    let k = palette::kit(base);
    match accent() {
        Some(accent) => tinted_kit(k, tinted_pal(base, accent), accent),
        None => k,
    }
}

/// [`kit`] with the accent; kept for the run like [`tinted_pal`] (the kit is `&'static` in every component's builder).
fn tinted_kit(base: &'static Kit, p: &'static Pal, accent: Color) -> &'static Kit {
    static CACHE: Kept<Kit> = std::sync::Mutex::new(Vec::new());
    let key = (p.theme, p.generation, p.dark, accent.hex());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = cache.iter().find(|(k, _)| *k == key) {
        return k;
    }
    let mut k = base.clone();
    (k.c.text_accent, k.c.icon_accent, k.c.bg_accent, k.c.border_focus) = (p.accent, p.v2.icon_accent, accent, p.v2.border_focus);
    let k: &'static Kit = Box::leak(Box::new(k));
    cache.push((key, k));
    k
}

/// `#rrggbb` of an opaque colour.
fn rgb(c: Color) -> Rgb {
    let h = c.hex();
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    Rgb(byte(1), byte(3), byte(5))
}

/// A terminal colour as a drawn one.
pub fn color_of(c: Rgb) -> Color {
    rune::color::hex(&format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)).unwrap_or(Color::WHITE)
}

/// What the terminal draws in: the theme's ground, its terminal text colour, a cursor in it and a selection wash of its accent (OpenCode's
/// `theme_from_pal`: 25 % in dark, 20 % in light), the ANSI colours rundr's own.
pub fn terminal_theme(dark: bool, minimum_contrast: f32) -> Theme {
    terminal_theme_of(pal(dark), minimum_contrast)
}

/// [`terminal_theme`] for the tokens `p` (the appearance is `p.dark`). A find in the terminal washes every match with the accent at a low share
/// and the current one with it at a high one, over the ground, so the text keeps its contrast on both.
pub fn terminal_theme_of(p: &Pal, minimum_contrast: f32) -> Theme {
    let selection = palette::over(p.bg_base, p.accent, if p.dark { 0.25 } else { 0.20 });
    let found = palette::over(p.bg_base, p.accent, if p.dark { 0.18 } else { 0.16 });
    let current = palette::over(p.bg_base, p.accent, if p.dark { 0.55 } else { 0.45 });
    Theme {
        fg: rgb(p.term_fg),
        bg: rgb(p.bg_base),
        cursor: rgb(p.term_fg),
        selection_bg: rgb(selection),
        find_match: rgb(found),
        find_current: rgb(current),
        palette16: ansi_set(p.dark).map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        minimum_contrast,
    }
}

/// The terminal's whole configuration from the settings, at the screen's look.
pub fn terminal_config(settings: &Settings, dark: bool) -> Config {
    let mut c = Config {
        font_size: settings.font_size,
        padding: settings.terminal_padding,
        opacity: settings.terminal_opacity,
        theme: terminal_theme(dark, settings.minimum_contrast),
        option_as_alt: cfg!(target_os = "macos"),
        smoothing: settings.terminal_smoothing.term(),
        ..Config::default()
    };
    if !settings.font.trim().is_empty() {
        c.font_family = settings.font.clone();
    }
    // The font the app ships works by name wherever it is installed.
    if c.font_family.split(',').any(|f| f.trim().trim_matches(['"', '\'']).eq_ignore_ascii_case(SHIPPED_MONO)) {
        c.extra_fonts.push(shipped_mono().clone());
    }
    crate::fonts::add_to_terminal(&mut c);
    c
}

/// The monospace family the app carries (IBM Plex Mono, from the theme crate), by name.
pub const SHIPPED_MONO: &str = "IBM Plex Mono";

/// Its regular face, one allocation for every terminal (a font set is shared by pointer).
fn shipped_mono() -> &'static std::sync::Arc<[u8]> {
    static FACE: std::sync::OnceLock<std::sync::Arc<[u8]>> = std::sync::OnceLock::new();
    FACE.get_or_init(|| std::sync::Arc::from(rune_theme_opencode::FONTS[1]))
}

/// The colours the agents list and tabs mark states with, from the theme's status roles: working is its warning, blocked its danger, done its accent
/// (readable as text on every theme's ground; the blue `interactive` of OpenCode's unread dot is 3:1 or less on some dark grounds), idle its faint text.
#[derive(Clone, Copy)]
pub struct Status {
    pub working: Color,
    pub blocked: Color,
    pub done: Color,
    pub idle: Color,
}

pub fn status(dark: bool) -> Status {
    let p = pal(dark);
    Status { working: p.warning, blocked: p.danger, done: p.accent, idle: p.faint }
}

impl Status {
    pub fn of(&self, word: &str) -> Color {
        match word {
            "working" => self.working,
            "blocked" => self.blocked,
            "done" => self.done,
            _ => self.idle,
        }
    }
}

/// `#rrggbb` as a colour (a program's tile).
pub fn hex(s: &str) -> Option<Color> {
    rune::color::hex(s.trim())
}

/// The names a space's colour is kept under (`space_colors::PALETTE`, herdr-app's six hues, in its order) and the entry of the theme's avatar set
/// (`Pal::avatars`: orange, yellow, cyan, green, red, pink, blue, purple, gray) each is drawn as: a space keeps its hue under every theme, in that
/// theme's own shade of it.
pub const SPACE_MARKS: [(&str, usize); 6] = [("ansi6", 2), ("ansi3", 0), ("ansi4", 6), ("ansi5", 7), ("ansi2", 3), ("ansi1", 5)];

/// What a kept space colour is drawn as: a palette name (the theme's avatar tile of that hue), a picked `#rrggbb`, or (as in herdr-app, which looks
/// the name up in its theme) another terminal colour by name (`ansi0` … `ansi15`); anything else is the first hue.
pub fn space_mark(spec: &str, dark: bool) -> Color {
    let p = pal(dark);
    if let Some((_, n)) = SPACE_MARKS.iter().find(|(name, _)| *name == spec) {
        return p.avatars[*n].0;
    }
    if spec.starts_with('#') && let Some(c) = hex(spec) {
        return c;
    }
    let terminal = spec.strip_prefix("ansi").and_then(|n| n.parse::<usize>().ok()).and_then(|n| ansi_set(dark).get(n).copied());
    match terminal {
        Some(v) => color_of(Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        None => p.avatars[SPACE_MARKS[0].1].0,
    }
}

/// The ink of the letter on a space's tile (`space_mark(spec)`): the theme's own avatar ink where it reads on that tile (4.5:1), else the darker or the lighter of black
/// and white, whichever does: a picked colour or one of the terminal's has no ink of the theme's to follow.
pub fn space_letter(spec: &str, dark: bool) -> Color {
    let p = pal(dark);
    let tile = space_mark(spec, dark);
    let theirs = SPACE_MARKS.iter().any(|(name, _)| *name == spec).then_some(p.avatar_fg).filter(|ink| contrast(*ink, tile) >= 4.5);
    theirs.unwrap_or_else(|| if contrast(Color::BLACK, tile) >= contrast(Color::WHITE, tile) { Color::BLACK } else { Color::WHITE })
}

/// `ink` as text on `ground`: itself where it reads at `least`:1, else mixed towards the theme's text ink a tenth at a time until it does (the status colours are
/// the theme's accents, which some light grounds leave under 3:1 as text).
pub fn legible(ink: Color, ground: Color, dark: bool, least: f64) -> Color {
    let target = pal(dark).text;
    (0..=10).map(|i| palette::over(ink, target, i as f32 / 10.0)).find(|c| contrast(*c, ground) >= least).unwrap_or(target)
}

/// WCAG contrast ratio of two colours.
fn contrast(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(rgb(a)), luminance(rgb(b)));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// WCAG relative luminance of a colour.
fn luminance(c: Rgb) -> f64 {
    let channel = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(c.0) + 0.7152 * channel(c.1) + 0.0722 * channel(c.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_and_light_take_the_themes_ground_and_the_settings_reach_the_terminal() {
        let s = Settings { font: "Menlo".into(), font_size: 15.0, terminal_opacity: 0.8, minimum_contrast: 4.5, terminal_padding: [3.0, 4.0], ..Default::default() };
        let dark = terminal_config(&s, true);
        assert_eq!(dark.theme.bg, rgb(pal(true).bg_base), "the terminal's ground is the theme's pane colour");
        assert_eq!(dark.theme.fg, rgb(pal(true).term_fg));
        assert_eq!((dark.font_family.as_str(), dark.font_size, dark.opacity, dark.padding), ("Menlo", 15.0, 0.8, [3.0, 4.0]));
        assert_eq!(dark.theme.minimum_contrast, 4.5);
        let light = terminal_config(&Settings::default(), false);
        assert_eq!(light.theme.bg, rgb(pal(false).bg_base));
        assert_eq!(light.theme.cursor, light.theme.fg, "the cursor is the ink");
        assert_ne!(light.theme.selection_bg, light.theme.bg, "a selection shows");
        assert_eq!(dark.theme.palette16.map(|c| (c.0, c.1, c.2)), ANSI_DARK.map(|v| ((v >> 16) as u8, (v >> 8) as u8, v as u8)), "the ANSI colours are rundr's own");
        assert_ne!(light.font_family, "", "no font setting: the system's mono");
        assert_eq!(dark.smoothing, rundr_term::Smoothing::Auto, "the platform's choice unless the settings say");
        use crate::settings::TextSmoothing;
        for (setting, want) in [(TextSmoothing::On, rundr_term::Smoothing::On), (TextSmoothing::Off, rundr_term::Smoothing::Off)] {
            assert_eq!(terminal_config(&Settings { terminal_smoothing: setting, ..Default::default() }, true).smoothing, want);
        }
    }

    #[test]
    fn the_shipped_mono_works_by_name_and_other_fonts_stay_the_systems() {
        let named = |font: &str| terminal_config(&Settings { font: font.into(), ..Default::default() }, true);
        let shipped = named("Menlo, ibm plex mono");
        assert_eq!(shipped.extra_fonts.len(), 1);
        assert!(std::sync::Arc::ptr_eq(&shipped.extra_fonts[0], &named("IBM Plex Mono").extra_fonts[0]), "one face for every terminal");
        assert!(named("Menlo").extra_fonts.is_empty());
        assert!(named("").extra_fonts.is_empty());
    }

    #[test]
    fn hex_reads() {
        assert!(hex("#1c1d21").is_some());
        assert!(hex("nope").is_none());
    }

    #[test]
    fn an_unknown_theme_id_is_the_default_and_the_known_ones_are_all_of_opencodes() {
        assert_eq!(known("dracula"), "dracula");
        assert_eq!(known("nonsense"), themes::DEFAULT);
        assert_eq!(known(""), themes::DEFAULT);
        assert!(themes::all().len() >= 47, "all 47 of OpenCode's themes are there: {}", themes::all().len());
    }

    #[test]
    fn the_theme_in_force_is_the_threads_own_so_no_other_window_or_test_can_change_it() {
        set_color_theme("nord");
        preview_color_theme(Some("dracula"));
        assert_eq!((color_theme(), saved_color_theme()), ("dracula".to_owned(), "nord".to_owned()));
        // Another thread starts from the default and what it chooses stays on it.
        let elsewhere = std::thread::spawn(|| {
            let before = (color_theme(), saved_color_theme());
            set_color_theme("gruvbox");
            (before, color_theme())
        })
        .join()
        .unwrap();
        assert_eq!(elsewhere, ((themes::DEFAULT.to_owned(), themes::DEFAULT.to_owned()), "gruvbox".to_owned()));
        assert_eq!((color_theme(), saved_color_theme()), ("dracula".to_owned(), "nord".to_owned()), "this thread's theme did not move");
    }

    #[test]
    fn the_space_hues_are_herdr_apps_and_a_name_finds_its_own() {
        let names: Vec<&str> = SPACE_MARKS.iter().map(|(name, _)| *name).collect();
        assert_eq!(names, crate::space_colors::PALETTE, "the theme names what the rule hands out, in its order");
        for dark in [true, false] {
            let p = pal(dark);
            for (name, n) in SPACE_MARKS {
                assert_eq!(space_mark(name, dark), p.avatars[n].0, "{name} is the theme's own tile of its hue");
            }
            assert_eq!(space_mark("#ff00aa", dark).hex(), "#ff00aaff", "a picked colour is itself");
            assert_eq!(space_mark("nonsense", dark), space_mark("ansi6", dark), "anything else is the first hue");
            assert_eq!(space_mark("#nothex", dark), space_mark("ansi6", dark));
            // A terminal colour herdr-app's theme would have named is the palette's, per appearance.
            assert_eq!(space_mark("ansi7", dark).hex(), format!("#{:06x}ff", ansi_set(dark)[7]));
        }
    }

    fn contrast(a: Rgb, b: Rgb) -> f64 {
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    /// The 16 ANSI colours against every theme's terminal ground, in both appearances: the colours that fall under 3:1 are listed, not changed (they are
    /// rundr's own, as OpenCode's are theirs). `RUNDR_WAVE1_ANSI_TABLE=<file>` writes the whole table as markdown.
    #[test]
    fn the_ansi_colours_against_every_themes_ground_are_tabulated_and_the_ones_under_three_to_one_listed() {
        let mut table = String::from("| theme | appearance | ground | foreground | ANSI under 3:1 (index: ratio) | worst |\n|---|---|---|---|---|---|\n");
        let mut with_low = 0;
        for t in themes::all().iter() {
            themes::set_active(&t.id);
            for dark in [true, false] {
                let theme = terminal_theme_of(palette::pal(dark), 1.0);
                let low: Vec<(usize, f64)> = theme.palette16.iter().enumerate().map(|(i, c)| (i, contrast(*c, theme.bg))).filter(|(_, r)| *r < 3.0).collect();
                let worst = theme.palette16.iter().map(|c| contrast(*c, theme.bg)).fold(f64::MAX, f64::min);
                let fg = contrast(theme.fg, theme.bg);
                assert!(fg.is_finite() && worst.is_finite() && (1.0..=21.0).contains(&fg), "{} {dark}: {fg}", t.id);
                with_low += usize::from(!low.is_empty());
                let list = low.iter().map(|(i, r)| format!("{i}: {r:.2}")).collect::<Vec<_>>().join(", ");
                table += &format!(
                    "| {} | {} | #{:02x}{:02x}{:02x} | {fg:.1}:1 | {} | {worst:.2}:1 |\n",
                    t.name,
                    if dark { "dark" } else { "light" },
                    theme.bg.0,
                    theme.bg.1,
                    theme.bg.2,
                    if list.is_empty() { "none".to_owned() } else { list }
                );
            }
        }
        eprintln!("{with_low} of {} theme halves have an ANSI colour under 3:1", themes::all().len() * 2);
        if let Ok(path) = std::env::var("RUNDR_WAVE1_ANSI_TABLE") {
            std::fs::write(path, table).unwrap();
        }
        // A table that says nothing is a bug in the table: the dark set on a light ground and the light set on a dark one cannot all pass.
        assert!(with_low > 0 && with_low < themes::all().len() * 2, "{with_low}");
    }

    #[test]
    fn a_status_colour_is_text_that_reads_on_its_ground_and_is_left_alone_where_it_already_does() {
        let (dark, light) = (pal(true), pal(false));
        // The default theme's amber is under 3:1 on its white ground; as text it is mixed towards the ink until it reads.
        assert!(super::contrast(light.warning, light.bg_deep) < 4.5, "the premise: the amber is too pale as text");
        let amber = legible(light.warning, light.bg_deep, false, 4.5);
        assert!(super::contrast(amber, light.bg_deep) >= 4.5, "{amber:?}");
        assert_ne!(amber, light.warning);
        // Where it reads already, it is the theme's own colour, not a mix.
        assert!(super::contrast(dark.warning, dark.bg_deep) >= 4.5);
        assert_eq!(legible(dark.warning, dark.bg_deep, true, 4.5), dark.warning);
        // A ratio nothing can reach ends on the ink itself.
        assert_eq!(legible(light.warning, light.bg_deep, false, 40.0), light.text);
    }
}
