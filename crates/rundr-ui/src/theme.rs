//! The tokens module: where every colour of the app comes from. The chosen colour theme (one of OpenCode's 47, `Settings::color_theme`, in the
//! appearance the window draws) is the one source: the kit the views are built with, `opencode_ui`'s `Pal` (the Changes view, menus, toasts),
//! the terminal's ground, ink, cursor and selection (`app/src/look.rs` maps them onto `rundr-term`), the status colours of agents and the space tiles
//! are all read from it ([`pal`], [`kit`]).
//! What stays here as literals is only what no theme carries: the 16 ANSI colours of the terminal (OpenCode keeps its own fixed too, `themes.json`
//! has none), the `#rrggbb` a person picked for a space, and the colours that make an unknown name a legible fallback.
//!
//! Nothing here reads the settings or the terminal: the app calls [`set_color_theme`] and [`set_accent`] with what the settings say.

use opencode_ui::palette::{self, Pal};
use opencode_ui::themes;
use rune::Color;
use rune_kit::Kit;
use std::cell::{Cell, RefCell};

/// The 16 ANSI colours the terminal draws programs' colour in: herdr-app's graphite set for a dark window, its paper set for a light one. They do not
/// follow the colour theme (OpenCode's terminal keeps its own too); `ansi_contrast` in the app's tests tabulates them against every theme's ground.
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
    /// What a picker or the pointer is on.
    preview: Option<String>,
    /// What the keyboard is on (a card of the themes grid): it shows over the pointer's, so the window never says a theme other than the one the ring is on while the ring is on one.
    keys: Option<String>,
    /// Moves whenever what is in force changes, so a thread that has set it on `opencode_ui::themes` knows to do it again.
    version: u64,
    /// Code and diffs are drawn in Pierre's colours (`Settings::code_colors`), not the theme's own.
    pierre: bool,
}

thread_local! {
    /// The theme in force on this thread: the window's thread keeps it, as it keeps the accent below and as `opencode_ui::themes` keeps its active theme
    /// (that one is per thread, so a theme kept anywhere else would still be drawn with whatever each thread last set). The settings are applied on the
    /// thread that builds the window's views, so a window (or a test's, each on its own thread) has its own theme and no other can change it.
    static CHOSEN: RefCell<Chosen> = const { RefCell::new(Chosen { saved: String::new(), preview: None, keys: None, version: 1, pierre: true }) };
}

/// The two neutral inks a lift is drawn with: a lit edge and a hover wash in white, a drop shadow and a press in black. OpenCode's `submit_surface` and its shadows use them as they are, whatever the theme.
pub const WHITE: Color = Color::WHITE;
pub const BLACK: Color = Color::BLACK;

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

/// Shows `id` as the keyboard's preview (`None`: the keyboard is on no theme): its own slot, so the pointer leaving a card cannot clear the preview of the card the ring is on, and it shows over the pointer's.
pub fn preview_color_theme_keys(id: Option<&str>) {
    let id = id.map(|i| known(i).to_owned());
    CHOSEN.with_borrow_mut(|c| {
        if c.keys != id {
            c.keys = id;
            c.version += 1;
        }
    });
}

/// Draws code and diffs in Pierre's colours (`true`, the default) or in the colour theme's own (`Settings::code_colors`).
pub fn set_code_colors(pierre: bool) {
    CHOSEN.with_borrow_mut(|c| {
        if c.pierre != pierre {
            c.pierre = pierre;
            c.version += 1;
        }
    });
}

/// Whether code and diffs are drawn in Pierre's colours.
pub fn code_pierre() -> bool {
    CHOSEN.with_borrow(|c| c.pierre)
}

/// The id of the theme in force.
pub fn color_theme() -> String {
    CHOSEN.with_borrow(|c| {
        let id = c.keys.as_deref().or(c.preview.as_deref()).unwrap_or(&c.saved);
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

/// Something the terminals are coloured from changed beside the theme (a terminal colour scheme came into force or went): the version moves, so the window restyles them.
pub fn terminals_recoloured() {
    CHOSEN.with_borrow_mut(|c| c.version += 1);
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
    let base = readable(if code_pierre() { pierre::pal(base) } else { base });
    match accent() {
        Some(accent) => tinted_pal(base, accent),
        None => base,
    }
}

/// `base` with its three text inks made readable (`tokens::text_steps`: 4.5:1 on `base` and `deep`, in order, `STEP` apart where the theme allows): where a theme's palette
/// becomes the window's roles, so the kit, `opencode_ui`'s own widgets and every caller of `pal` read the same inks. The status hues stay the theme's own (a dot, an icon, a
/// fill); their text forms are `tokens::Colors::success_text` and the others. Made once for each palette, which lives for the run, and told from it by its `generation`.
fn readable(base: &'static Pal) -> &'static Pal {
    static CACHE: std::sync::Mutex<Vec<(usize, &'static Pal)>> = std::sync::Mutex::new(Vec::new());
    let key = base as *const Pal as usize;
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, p)) = cache.iter().find(|(k, _)| *k == key) {
        return p;
    }
    let mut p = *base;
    (p.text, p.muted, p.faint) = crate::tokens::text_steps(base);
    // The wash under the pointer first: the selected one is a step over it.
    p.hover = crate::tokens::hover_wash(base);
    p.pressed = crate::tokens::selected_wash(&p);
    diff_inks(&mut p);
    p.generation ^= 1 << 62;
    let p: &'static Pal = Box::leak(Box::new(p));
    cache.push((key, p));
    p
}

/// The diff's own inks made readable: every number and count the diff viewer draws reaches 4.5:1 on what it stands on, in every theme. A changed line's number is its bar's colour
/// ([`opencode_ui::palette::DiffInk::add_bar`]), which stands on the line's fill and under a selection's wash (the text ink at 10 %); a context line's number on the code's ground and under
/// the pointer; the `+N \u{2212}M` counts on the card. Each is moved toward `text` the least that does it, so the hue stays the theme's.
fn diff_inks(p: &mut Pal) {
    use crate::tokens::ensure_all;
    let text = p.text;
    let d = &mut p.diff;
    let on_row = |row: Color| [(row, 4.5), (opencode_ui::palette::over(row, text, 0.10), 4.5)];
    d.add_bar = ensure_all(d.add_bar, text, &on_row(d.add_row));
    d.del_bar = ensure_all(d.del_bar, text, &on_row(d.del_row));
    d.number = ensure_all(d.number, text, &[(p.code_bg, 4.5), (d.hover, 4.5)]);
    let card = [(p.bg_base, 4.5), (p.bg_deep, 4.5), (p.layer1, 4.5)];
    d.add_text = ensure_all(d.add_text, text, &card);
    d.del_text = ensure_all(d.del_text, text, &card);
}

/// The colours a file's status is marked in (the Review tree's letters): Pierre's own (`@pierre/theme`'s git decoration) or, from the theme, its success,
/// info and danger.
#[derive(Clone, Copy)]
pub struct FileMarks {
    pub added: Color,
    pub modified: Color,
    pub deleted: Color,
}

pub fn file_marks(dark: bool) -> FileMarks {
    let p = pal(dark);
    if code_pierre() { pierre::marks(dark) } else { FileMarks { added: p.success, modified: p.info, deleted: p.danger } }
}

/// The colours a file's NAME and its status letter are tinted in, in the Review tree (Pierre tints the name as well as the letter), only with Pierre's code colours;
/// from the theme a name keeps the tree's own ink. Dark: Pierre's [`file_marks`] as they are. Light: a darker shade of each, Pierre's own being too pale for text on
/// white (`pierre::name_light`), moved toward the text ink by the least that reads at 4.5:1 on the row and on the selected row's wash (which `pal` may have made stronger).
pub fn name_marks(dark: bool) -> Option<FileMarks> {
    code_pierre().then(|| {
        if dark {
            return file_marks(dark);
        }
        let (marks, p) = (pierre::name_light(), pal(dark));
        let on = [(p.bg_base, 4.5), (palette::flat(p.pressed, p.bg_base), 4.5)];
        let read = |ink: Color| crate::tokens::ensure_all(ink, p.text, &on);
        FileMarks { added: read(marks.added), modified: read(marks.modified), deleted: read(marks.deleted) }
    })
}

/// The accent as text and as a ring on the theme's ground: itself where it reads at 4.5:1, else mixed towards the theme's ink until it does.
fn reading(accent: Color, base: &Pal) -> Color {
    crate::tokens::ensure(accent, base.bg_base, 4.5, base.text)
}

/// What [`tinted_pal`], [`hairlined`] and [`tinted_kit`] keep: for each palette they start from (its address: a palette is leaked once for each theme, generation, appearance and
/// readability, so the address says all four) and the extra that changes the result (the accent, the blend), the value made for it.
type Kept<T> = std::sync::Mutex<Vec<((usize, String), &'static T)>>;

/// `base` with the person's accent where the theme has its own: the accent text and icons, links, the focus ring, the primary fill and the selection wash.
/// Built once for each theme, appearance and accent. OpenCode's API takes its tokens as `&'static Pal` throughout (and its own `palette::pal` keeps them the same
/// way), so a palette made here is kept for the run: one small struct for each distinct choice of theme, appearance and accent that was looked at.
fn tinted_pal(base: &'static Pal, accent: Color) -> &'static Pal {
    static CACHE: Kept<Pal> = std::sync::Mutex::new(Vec::new());
    let key = (base as *const Pal as usize, accent.hex());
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

/// OpenCode's file tree rows (`tree_icons::style`) with their names in `ty::SECTION` (the tree sets 12 / 500 on a 28 line itself; a row's height is `row_height`, the caller's): the
/// same inks the tree takes from the theme.
pub fn tree_style(k: &Kit) -> rune_kit::TreeStyle {
    let t = rune_theme_opencode::theme(k.dark);
    let v = |n: &str| t.color(&format!("v2-{n}"));
    rune_theme_opencode::tree_icons::style(k).label(crate::tokens::ty::SECTION, v("text-text-muted"), v("text-text-base"))
}

/// The kit the window is built with: OpenCode's, its colours taken from [`pal`], so the kit's components, `opencode_ui`'s and the app's own follow one theme
/// (and the person's accent, over the theme's). Its `border_weak`, a solid grey in every theme that `palette::kit_from` never maps, is the theme's own alpha
/// hairline (`border_muted`): the kit's components, which draw with it, take the ground's hue as the rules of the window do ([`hairlined`]).
pub fn kit(dark: bool) -> &'static Kit {
    sync();
    let base = readable(palette::pal(dark));
    // The theme's own kit is the cached one for the theme; the accent is put over a copy.
    let k = hairlined(base);
    match accent() {
        Some(accent) => tinted_kit(k, tinted_pal(base, accent), accent),
        None => k,
    }
}

/// `p`'s kit with the retired `border_weak` mapped onto the theme's `border_muted`; kept for the run like [`tinted_kit`].
fn hairlined(p: &'static Pal) -> &'static Kit {
    static CACHE: Kept<Kit> = std::sync::Mutex::new(Vec::new());
    let key = (p as *const Pal as usize, rune::theme::blends_srgb().to_string());
    let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((_, k)) = cache.iter().find(|(k, _)| *k == key) {
        return k;
    }
    let mut k = palette::kit(p).clone();
    k.c.border_weak = p.border_muted;
    // The kit's own type scale is the roles of `tokens::ty` (a kit widget and every `k.ty.*` draw in a role).
    k.ty = crate::tokens::ty::kit();
    // A text area's lines are the sentences of a dialog (`BODY`, 13 / 440 / 20), not the kit's 17.5 line.
    k.metrics.text_area = Some(rune_kit::TextAreaMetrics { style: crate::tokens::ty::BODY, padding: 8.0 });
    // The kit's words: the three steps are the readable ones of `p` (the default theme's kit keeps its own in `rune_theme_opencode`), and the status inks the kit draws text in
    // (`fg`) are the hue as words. `text_accent` stays the theme's accent: the kit derives its selection wash, a selected tree or table row and a link's underline from it, and those
    // are not words (words in the accent are `tokens::Colors::accent_text`).
    (k.c.text_base, k.c.text_muted, k.c.text_faint) = (p.text, p.muted, p.faint);
    for state in [&mut k.c.success, &mut k.c.danger, &mut k.c.warning, &mut k.c.info] {
        state.fg = crate::tokens::as_words(state.fg, p);
    }
    let k: &'static Kit = Box::leak(Box::new(k));
    cache.push((key, k));
    k
}

/// [`kit`] with the accent; kept for the run like [`tinted_pal`] (the kit is `&'static` in every component's builder).
fn tinted_kit(base: &'static Kit, p: &'static Pal, accent: Color) -> &'static Kit {
    static CACHE: Kept<Kit> = std::sync::Mutex::new(Vec::new());
    let key = (p as *const Pal as usize, accent.hex());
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

/// `#rrggbb` of an opaque colour, as its three bytes.
pub fn bytes(c: Color) -> [u8; 3] {
    let h = c.hex();
    let byte = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).unwrap_or(0);
    [byte(1), byte(3), byte(5)]
}

/// `0xRRGGBB` as a colour.
pub fn color_u32(v: u32) -> Color {
    rune::color::hex(&format!("#{:06x}", v & 0xff_ffff)).unwrap_or(Color::WHITE)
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
        Some(v) => color_u32(v),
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

/// The tile and the letter's ink of a person on the request (a reviewer, a thread's author): one of the theme's avatar tiles, always the same for a login, and the theme's avatar ink where it
/// reads on that tile (4.5:1), else black or white, as a space's tile does ([`space_letter`]).
pub fn person_tile(login: &str, dark: bool) -> (Color, Color) {
    let p = pal(dark);
    let tile = p.avatars[login.bytes().fold(0usize, |a, b| a.wrapping_mul(31).wrapping_add(usize::from(b))) % p.avatars.len()].0;
    let ink = Some(p.avatar_fg).filter(|ink| contrast(*ink, tile) >= 4.5).unwrap_or_else(|| if contrast(Color::BLACK, tile) >= contrast(Color::WHITE, tile) { Color::BLACK } else { Color::WHITE });
    (tile, ink)
}

/// `ink` as text on `ground`: itself where it reads at `least`:1, else mixed towards the theme's text ink by the least that does (`tokens::ensure`), for a ground that is not
/// `base` or `deep` (those two have `Colors::success_text` and the others).
pub fn legible(ink: Color, ground: Color, dark: bool, least: f64) -> Color {
    crate::tokens::ensure(ink, ground, least, pal(dark).text)
}

/// What lies behind the words a search matched: the theme's `warning` as a wash, the search-hit tint of the Changes view's own search (`Pal::search_bg` is a wash of
/// `layer2`, which on a dialog's `layer1` surface is the surface itself in the light themes: there the matched words were not lit at all). `scripts/guardrails/contrast.mjs`
/// holds this wash to being told from its surface.
pub fn hit_wash(p: &Pal) -> Color {
    p.warning.alpha(if p.dark { 0.34 } else { 0.42 })
}

/// WCAG contrast ratio of two colours.
pub fn contrast(a: Color, b: Color) -> f64 {
    let (a, b) = (luminance(bytes(a)), luminance(bytes(b)));
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// WCAG relative luminance of a colour, from its three bytes.
pub fn luminance([r, g, b]: [u8; 3]) -> f64 {
    let channel = |v: u8| {
        let c = f64::from(v) / 255.0;
        if c <= 0.03928 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * channel(r) + 0.7152 * channel(g) + 0.0722 * channel(b)
}

/// Pierre's colours for code and diffs (`@pierre/theme` 2.1.0 `pierre-dark` and `pierre-light`, `@pierre/diffs` 1.7.2 `style.js`, Apache-2.0, The Pierre Computer Company:
/// THIRD_PARTY_NOTICES.md), laid over the colour theme's palette when `Settings::code_colors` says `pierre`: the code's ground and text, the syntax, the line
/// numbers, and the whole of the changed-line colours with Pierre's formulas (a row is the ground mixed in Lab toward the added or removed colour: 20 % in dark, 12 %
/// in light; a changed word is that colour at alpha 0.20 or 0.15 over the row; a separator is the ground 7 % toward white or 2.5 % toward black, half of Pierre's, so a fold is quieter than a change). Everything around the
/// code (cards, bars, the tree) keeps the colour theme's.
mod pierre {
    use super::{Pal, color_u32};
    use opencode_ui::palette::{Code, mix_lab, over};
    use rune::Color;

    /// A palette's Pierre twin, made once for each palette (the key is the palette's address: they live for the run) and told from it by its `generation`, so what the
    /// code keeps by `(theme, generation)` (the kit, the code view's look) is not shared between the two.
    pub(super) fn pal(base: &'static Pal) -> &'static Pal {
        static CACHE: std::sync::Mutex<Vec<(usize, &'static Pal)>> = std::sync::Mutex::new(Vec::new());
        let key = base as *const Pal as usize;
        let mut cache = CACHE.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((_, p)) = cache.iter().find(|(k, _)| *k == key) {
            return p;
        }
        let p: &'static Pal = Box::leak(Box::new(laid_over(base)));
        cache.push((key, p));
        p
    }

    /// Pierre's ground, text, added and removed colours in an appearance.
    pub(super) struct Base {
        pub ground: Color,
        pub fg: Color,
        pub add: Color,
        pub del: Color,
    }

    pub(super) fn base(dark: bool) -> Base {
        let c = color_u32;
        if dark {
            Base { ground: c(0x0a0a0a), fg: c(0xfafafa), add: c(0x5ecc71), del: c(0xff6762) }
        } else {
            Base { ground: c(0xffffff), fg: c(0x0a0a0a), add: c(0x0dbe4e), del: c(0xff2e3f) }
        }
    }

    /// The share of the base colour in a changed row, and the alpha of a changed word over it (dark, light).
    pub(super) const ROW: (f32, f32) = (0.20, 0.12);
    pub(super) const WORD: (f32, f32) = (0.20, 0.15);

    /// What a changed line is drawn in: the row and the word's fill, for the base colour `hue` over `ground`.
    pub(super) fn row(ground: Color, hue: Color, dark: bool) -> Color {
        mix_lab(ground, hue, if dark { ROW.0 } else { ROW.1 })
    }

    /// Light only: the status colours of a file's name and letter in the Review tree. Pierre's own light marks (below) read 2.4 to 4.2:1 as text on the tree's
    /// grounds; each is Pierre's colour with its OKLCH lightness lowered, hue and chroma kept as far as sRGB allows, until the lower of the two ratios is 4.5:1.
    /// The ratios are on white (the row) and on `#ebebeb` (the selected row: the kit's pressed wash, black at 8 %, over white). Dark keeps Pierre's own.
    // from added `#18a46c`: 5.39:1 on white, 4.52:1 selected
    const NAME_ADDED_LIGHT: u32 = 0x017a4e;
    // from modified `#009fff`: 5.41:1 on white, 4.54:1 selected
    const NAME_MODIFIED_LIGHT: u32 = 0x016eb3;
    // from deleted `#d52c36`: 5.37:1 on white, 4.51:1 selected
    const NAME_DELETED_LIGHT: u32 = 0xce2330;

    pub(super) fn name_light() -> super::FileMarks {
        let c = color_u32;
        super::FileMarks { added: c(NAME_ADDED_LIGHT), modified: c(NAME_MODIFIED_LIGHT), deleted: c(NAME_DELETED_LIGHT) }
    }

    pub(super) fn marks(dark: bool) -> super::FileMarks {
        let c = color_u32;
        if dark {
            super::FileMarks { added: c(0x07c480), modified: c(0x009fff), deleted: c(0xff2e3f) }
        } else {
            super::FileMarks { added: c(0x18a46c), modified: c(0x009fff), deleted: c(0xd52c36) }
        }
    }

    fn syntax(dark: bool) -> Code {
        let c = color_u32;
        if dark {
            Code {
                comment: c(0x737373),
                string: c(0x5ecc71),
                keyword: c(0xff678d),
                primitive: c(0x9d6afb),
                property: c(0x60d199),
                ty: c(0xd568ea),
                constant: c(0x68cdf2),
                punctuation: c(0x636363),
                variable: c(0xffa359),
                parameter: c(0xa3a3a3),
                plain: c(0xfafafa),
                info: c(0x69b1ff),
                operator: c(0x08c0ef),
                regexp: c(0x64d1db),
            }
        } else {
            Code {
                comment: c(0x737373),
                string: c(0x199f43),
                keyword: c(0xd32a61),
                primitive: c(0x693acf),
                property: c(0x18a46c),
                ty: c(0xa631be),
                constant: c(0x1ca1c7),
                punctuation: c(0x636363),
                variable: c(0xd47628),
                parameter: c(0x636363),
                plain: c(0x0a0a0a),
                info: c(0x1a85d4),
                operator: c(0x08c0ef),
                regexp: c(0x17a5af),
            }
        }
    }

    fn laid_over(base_pal: &Pal) -> Pal {
        let dark = base_pal.dark;
        let Base { ground, fg, add, del } = base(dark);
        let mixer = if dark { Color::WHITE } else { Color::BLACK };
        let (word, selection) = (if dark { WORD.0 } else { WORD.1 }, color_u32(0x009fff));
        let (add_row, del_row) = (row(ground, add, dark), row(ground, del, dark));
        let code = syntax(dark);
        let mut p = *base_pal;
        p.generation ^= 1 << 63;
        p.code_bg = ground;
        p.diff_add = add;
        p.diff_del = del;
        p.syntax = code;
        p.code = Some(code);
        p.diff = opencode_ui::palette::DiffInk {
            add_text: add,
            del_text: del,
            add_icon: add,
            del_icon: del,
            add_line: add_row,
            del_line: del_row,
            add_row,
            del_row,
            add_word: add.alpha(word),
            del_word: del.alpha(word),
            add_word_text: fg,
            del_word_text: fg,
            // Pierre's changed word keeps its syntax colour and only has the fill behind it (vendor patch 0019).
            word_syntax: true,
            add_bar: add,
            del_bar: del,
            // `--diffs-fg-number`: the text 65 % toward the ground's opposite in Lab.
            number: mix_lab(ground, fg, 0.65),
            separator: mix_lab(ground, mixer, if dark { 0.07 } else { 0.025 }),
            hover: mix_lab(ground, mixer, if dark { 0.09 } else { 0.03 }),
            selected: over(ground, selection, 0.2),
            // `--diffs-bg-context` (the ground 7.5 % toward the mixer, 1.5 % in light) mixed 45 % (90 %) into the ground, as Pierre's empty side of a split row.
            empty: mix_lab(ground, mixer, if dark { 0.075 * 0.45 } else { 0.015 * 0.9 }),
        };
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn the_keyboards_theme_shows_over_the_pointers_and_the_pointer_leaving_does_not_clear_it() {
        set_color_theme("nord");
        preview_color_theme_keys(Some("dracula"));
        preview_color_theme(Some("gruvbox"));
        assert_eq!(color_theme(), "dracula", "the ring's card, not the pointer's");
        preview_color_theme(None);
        assert_eq!(color_theme(), "dracula", "the pointer leaving a card leaves the ring's preview");
        preview_color_theme_keys(None);
        assert_eq!(color_theme(), "nord", "with neither it is the saved theme");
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

    /// Pierre's changed rows are the ground mixed in Lab 20 % (dark) and 12 % (light) toward the added and removed colour, and the other way (the theme's) leaves
    /// the vendored palette's as it was: this pins the percentages, `mix_lab` is the arithmetic.
    #[test]
    fn pierres_changed_rows_are_lab_mixes_of_the_ground_toward_the_base_at_20_and_12_percent() {
        use palette::mix_lab;
        set_code_colors(true);
        for (dark, share) in [(true, 0.20), (false, 0.12)] {
            let (p, b) = (pal(dark), pierre::base(dark));
            assert_eq!(p.code_bg.hex(), b.ground.hex());
            assert_eq!(p.diff.add_row.hex(), mix_lab(b.ground, b.add, share).hex(), "added, dark {dark}");
            assert_eq!(p.diff.del_row.hex(), mix_lab(b.ground, b.del, share).hex(), "removed, dark {dark}");
            assert!(p.diff.word_syntax, "Pierre's changed word keeps its syntax colour, dark {dark}");
            // A file's name in the Review tree is tinted with the marks the letter has.
            // Dark: Pierre's marks untouched. Light: the darker shades that read 4.5:1 on white and on the selected row (Pierre's own stay the code's).
            let names = name_marks(dark).expect("Pierre tints the name");
            let marks = file_marks(dark);
            let hexes = |m: FileMarks| (m.added.hex(), m.modified.hex(), m.deleted.hex());
            if dark {
                assert_eq!(hexes(names), hexes(marks));
                assert_eq!(hexes(marks), (color_u32(0x07c480).hex(), color_u32(0x009fff).hex(), color_u32(0xff2e3f).hex()));
            } else {
                let p = pal(dark);
                for (ink, on) in [names.added, names.modified, names.deleted].into_iter().flat_map(|ink| [(ink, p.bg_base), (ink, palette::flat(p.pressed, p.bg_base))]) {
                    assert!(contrast(ink, on) >= 4.5, "a tinted name reads on the row and on the selected row: {} on {}", ink.hex(), on.hex());
                }
                assert_eq!(hexes(marks), (color_u32(0x18a46c).hex(), color_u32(0x009fff).hex(), color_u32(0xd52c36).hex()), "the code colours stay Pierre's");
            }
        }
        set_code_colors(false);
        assert_eq!(pal(true).code_bg.hex(), palette::pal(true).code_bg.hex(), "from the theme: its own ground");
        assert!(!pal(true).diff.word_syntax && !pal(false).diff.word_syntax, "from the theme: the word takes its text colour");
        assert!(name_marks(true).is_none() && name_marks(false).is_none(), "from the theme: the name keeps the tree's ink");
        set_code_colors(true);
    }

}
