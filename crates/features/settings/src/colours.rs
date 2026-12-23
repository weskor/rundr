//! Settings › Terminal › Colours: where the terminals' colours come from. The app's theme (the default), or a Ghostty or iTerm2 colour scheme imported into rundr's folder
//! (`rundr_settings::scheme`). The scheme in force is one for the process (`scheme::active`); every terminal's configuration reads it ([`terminal_theme`]), so a pick lands on all of
//! them, the boot preview and the peek at once, and the chrome is not touched.
//!
//! Every read of a file is a worker's. A setting that names a scheme that is gone or does not read falls back to the app's theme and says so (the row, and a toast): never
//! the scheme's half, never black on black.

use crate::*;
use opencode_ui::palette::{self, Pal};
use rundr_settings::rows::{CONTROL_W, DROPDOWN_PAD, line, note};
use rundr_settings::scheme::{self, Problem, Scheme, Variant, ghostty, store};
use rundr_term::config::{Rgb, Theme};
use rundr_ui::theme::{self, ansi_set, pal};
use rundr_ui::window::Effects;
use opencode_ui::popup::{Align, Item, Menu, MenuButton as _};
use rune::{Color, El, Tx, col, icon, row, text};
use rune_kit::Kit;
use rune_theme_opencode::icons as ic;
use serde_json::{Value, json};

/// What the page knows of the colours.
#[derive(Default)]
pub struct Colours {
    /// The imported schemes, read when the page opens and after an import.
    pub saved: Vec<String>,
    /// Whether the person has a Ghostty config to take the theme from.
    pub ghostty: bool,
    /// The setting the scheme in force was last asked for; none before the first ask.
    asked: Option<String>,
    /// Which ask an answer belongs to: an answer for an older one is dropped.
    ticket: u64,
    /// Why what is in force is not what was chosen, or why an import failed: one line under the row.
    pub notice: Option<String>,
}

// ---- what the terminals draw in ----------------------------------------------------------------------------------------------------------

/// A terminal colour as a drawn one.
pub fn color_of(c: Rgb) -> Color {
    theme::color_u32(u32::from(c.0) << 16 | u32::from(c.1) << 8 | u32::from(c.2))
}

fn term(c: Color) -> Rgb {
    let [r, g, b] = theme::bytes(c);
    Rgb(r, g, b)
}

fn of([r, g, b]: scheme::Rgb) -> Rgb {
    Rgb(r, g, b)
}

/// What the terminal draws in: the theme's ground, its terminal text colour, a cursor in it and a selection wash of its accent (OpenCode's `theme_from_pal`: 25 % in dark, 20 % in
/// light), the ANSI colours rundr's own; with an imported scheme in force, the scheme's ground, text, cursor, selection and ANSI colours (what it leaves out stays the theme's way:
/// the cursor is the text colour, the selection and the finds are the accent over the scheme's ground).
pub fn terminal_theme(dark: bool, minimum_contrast: f32) -> Theme {
    let active = scheme::active();
    terminal_theme_of(pal(dark), minimum_contrast, active.as_deref().map(|s| s.variant(dark)))
}

/// [`terminal_theme`] for the tokens `p` and a scheme's variant.
pub fn terminal_theme_of(p: &Pal, minimum_contrast: f32, scheme: Option<&Variant>) -> Theme {
    let ground = scheme.map_or(p.bg_base, |v| color_of(of(v.background)));
    let selection = palette::over(ground, p.accent, if p.dark { 0.25 } else { 0.20 });
    let found = palette::over(ground, p.accent, if p.dark { 0.18 } else { 0.16 });
    let current = palette::over(ground, p.accent, if p.dark { 0.55 } else { 0.45 });
    let mut theme = Theme {
        fg: term(p.term_fg),
        bg: term(ground),
        cursor: term(p.term_fg),
        selection_bg: term(selection),
        find_match: term(found),
        find_current: term(current),
        palette16: ansi_set(p.dark).map(|v| Rgb((v >> 16) as u8, (v >> 8) as u8, v as u8)),
        minimum_contrast,
    };
    if let Some(v) = scheme {
        theme.fg = of(v.foreground);
        theme.cursor = v.cursor.map_or(theme.fg, of);
        theme.selection_bg = v.selection_background.map_or(theme.selection_bg, of);
        theme.palette16 = v.palette.map(of);
    }
    theme
}

// ---- reading and applying ----------------------------------------------------------------------------------------------------------------

/// What a read of the scheme the setting names comes to: the scheme to draw in, or none and the line that says why.
pub struct Applied {
    pub scheme: Option<Scheme>,
    pub notice: Option<String>,
}

impl Applied {
    /// A scheme that read is in force; one that did not leaves the app's theme in force, with the reason.
    pub fn of(name: &str, read: Result<Scheme, Problem>) -> Applied {
        match read {
            Ok(scheme) => Applied { scheme: Some(scheme), notice: None },
            Err(problem) => Applied { scheme: None, notice: Some(format!("The colour scheme \u{201c}{name}\u{201d} cannot be used, so the terminals follow the app's theme: {problem}")) },
        }
    }
}

/// Makes what is in force the scheme the setting names. The scheme is read by a worker; until it lands the one before stays. An empty setting is the app's theme, at once.
pub fn sync<H: PageHost + Effects>(s: &mut H) {
    let want = s.settings().terminal_colors.clone();
    if s.page().colours.asked.as_deref() == Some(want.as_str()) {
        return;
    }
    let c = &mut s.page_mut().colours;
    c.asked = Some(want.clone());
    c.ticket += 1;
    let ticket = c.ticket;
    if want.is_empty() {
        c.notice = None;
        scheme::set_active(None);
        return;
    }
    Effects::spawn(s, "rundr-terminal-colours", Box::new(move |post| {
        let read = store::load(&want);
        post(Box::new(move |s: &mut H, _tx: &mut Tx| loaded(s, ticket, &want, read)));
    }));
}

fn loaded<H: PageHost + Effects>(s: &mut H, ticket: u64, name: &str, read: Result<Scheme, Problem>) {
    if s.page().colours.ticket == ticket {
        apply(s, name, read);
    }
}

/// Puts what a read of the scheme `name` came to in force; the window restyles the terminals when it sees the theme's version move. It never writes `settings.json`: that is written when the person picks a scheme
/// (`settings_changed`), not each time one is loaded (at every start, after every reload of the file from outside).
pub fn apply<H: PageHost + Effects>(s: &mut H, name: &str, read: Result<Scheme, Problem>) {
    let applied = Applied::of(name, read);
    if let Some(why) = &applied.notice {
        s.toast("Terminal colours", why, true);
    }
    s.page_mut().colours.notice = applied.notice;
    scheme::set_active(applied.scheme);
    theme::terminals_recoloured();
}

/// Reads the imported schemes and whether there is a Ghostty config: when the page opens.
pub fn refresh<H: PageHost + Effects>(s: &H) {
    Effects::spawn(s, "rundr-terminal-colours-list", Box::new(|post| {
        let (saved, ghostty) = (store::list(), store::ghostty_config(&ghostty::Env::current()).is_some());
        post(Box::new(move |s: &mut H, _tx: &mut Tx| {
            let c = &mut s.page_mut().colours;
            c.saved = saved;
            c.ghostty = ghostty;
        }));
    }));
}

/// The path a person typed: `~` is their home.
fn expand(path: &str) -> std::path::PathBuf {
    let path = path.trim();
    match path.strip_prefix("~/") {
        Some(rest) => rundr_core::core_bin::home().join(rest),
        None => path.into(),
    }
}

/// Copies a scheme into rundr's folder and chooses it; a source that is not whole is refused with the key at fault and nothing is changed.
fn import<H: PageHost + Effects>(s: &mut H, read: impl FnOnce(&ghostty::Env) -> Result<Scheme, Problem> + Send + 'static) {
    Effects::spawn(s, "rundr-terminal-colours-import", Box::new(move |post| {
        let done = read(&ghostty::Env::current()).and_then(|scheme| store::save(&scheme));
        post(Box::new(move |s: &mut H, _tx: &mut Tx| match done {
            Ok(store::Saved { name, replaced }) => {
                let c = &mut s.page_mut().colours;
                c.notice = replaced.then(|| format!("The scheme imported as \u{201c}{name}\u{201d} before was replaced."));
                if !c.saved.contains(&name) {
                    c.saved.push(name.clone());
                    c.saved.sort_by_key(|n| n.to_lowercase());
                }
                s.settings_mut().terminal_colors = name;
                s.settings_changed();
            }
            Err(problem) => s.page_mut().colours.notice = Some(format!("Nothing was imported: {problem}")),
        }));
    }));
}

/// The commands: `terminal.colors` (`name`: an imported scheme; empty: the app's theme), `terminal.colors-import` (`path`: a Ghostty theme or config, or an `.itermcolors` file) and
/// `terminal.colors-ghostty` (the theme the person's own Ghostty config names).
pub fn run<H: PageHost + Effects>(s: &mut H, command: &str, args: &Value) -> Result<(), String> {
    match command {
        "terminal.colors" => {
            let name = args["name"].as_str().unwrap_or_default().trim().to_owned();
            s.settings_mut().terminal_colors = name;
            s.page_mut().colours.notice = None;
            s.settings_changed();
        }
        "terminal.colors-import" => {
            let path = expand(args["path"].as_str().ok_or("terminal.colors-import needs path")?);
            import(s, move |env| store::read_source(&path, env));
        }
        "terminal.colors-ghostty" => import(s, store::read_ghostty),
        other => return Err(format!("{other} is not a colours command")),
    }
    Ok(())
}

// ---- the row -----------------------------------------------------------------------------------------------------------------------------

const ANCHOR: &str = "colours-menu";

pub fn entries<H: PageView>() -> Vec<Entry<H>> {
    vec![Entry {
        key: "colours",
        section: Section::Terminal,
        group: "Colours",
        title: "Colours",
        detail: "Where terminals get their colours: the app's theme, or an imported scheme",
        fields: &["terminal_colors"],
        find: "ghostty iterm itermcolors scheme theme palette ansi import solarized catppuccin",
        shown: always,
        build: row_of::<H>,
    }]
}

/// The words of the choice that is in force.
fn current_label<H: PageView>(s: &H) -> String {
    match s.settings().terminal_colors.as_str() {
        "" => "From the app's theme".to_owned(),
        name => name.to_owned(),
    }
}

fn row_of<H: PageView>(s: &H, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let c = &k.c;
    let open = s.menu_open_at(ANCHOR);
    let trigger = row()
        .key(ANCHOR)
        .role("button")
        .focusable(true).press_on_return()
        .preserve_focus_on_press(true)
        .label(format!("Colours: {}", current_label(s)))
        .h(28.0)
        .w(CONTROL_W)
        .px(DROPDOWN_PAD)
        .mr(-DROPDOWN_PAD)
        .gap(6.0)
        .center_y()
        .justify_between()
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(c.layer_01)
        .hover(c.layer_02)
        .child(text(current_label(s)).font(k.ty.ui_medium).color(c.text_base).truncate())
        .child(icon(&ic::CHEVRON_DOWN, 16.0).color(c.icon_muted))
        .menu_button(ANCHOR, |s: &mut H, tx: &mut Tx| open_menu(s, tx));
    // The trigger stays `pressed` while its menu is open.
    let trigger = rundr_ui::menu::trigger(trigger, rundr_ui::tokens::colors(k.dark), open);
    let mut rows = vec![line(k, "colours", "Colours", "Where terminals get their colours: the app's theme, or an imported scheme", trigger)];
    let active = scheme::active();
    rows.push(sample(k, active.as_deref()));
    let dark = k.dark;
    let dim = active.as_deref().is_some_and(|a| a.variant(dark).is_dim());
    let words = |key: &'static str, say: String| note(key, text(say).font(k.ty.small).color(c.text_muted).wrap_anywhere().grow(1.0).shrink().min_w(0.0));
    if let Some(a) = active.as_deref().filter(|a| a.is_single()) {
        rows.push(words("colours-single", format!("\u{201c}{}\u{201d} has one variant, used for both the light and the dark appearance.", a.name)));
    }
    if dim {
        rows.push(words("colours-dim", "Text on this background is under 3:1 contrast. The scheme is used as it is.".to_owned()));
    }
    if let Some(why) = &s.page().colours.notice {
        rows.push(words("colours-notice", why.clone()));
    }
    rows
}

fn open_menu<H: PageView>(s: &mut H, tx: &mut Tx) {
    let chosen = s.settings().terminal_colors.clone();
    let mut menu = Menu::new("Colours").align(Align::End).min_width(CONTROL_W).item(Item::new("theme", "From the app's theme").checked(chosen.is_empty()));
    let saved = &s.page().colours.saved;
    if !saved.is_empty() {
        menu = menu.separator();
        for name in saved {
            menu = menu.item(Item::new(format!("s:{name}"), name.clone()).checked(*name == chosen));
        }
    }
    menu = menu.separator().item(Item::new("import", "Import\u{2026}").hint("Ghostty or iTerm2 file"));
    if s.page().colours.ghostty {
        menu = menu.item(Item::new("ghostty", "Use my Ghostty config"));
    }
    s.show_menu(menu, ANCHOR, tx, Box::new(|s: &mut H, id: Option<&str>, tx: &mut Tx| match id {
        Some("theme") => s.run("terminal.colors", json!({ "name": "" }), tx),
        Some("import") => s.run("terminal.colors-import", json!({}), tx),
        Some("ghostty") => s.run("terminal.colors-ghostty", json!({}), tx),
        Some(id) => s.run("terminal.colors", json!({ "name": id.strip_prefix("s:").unwrap_or(id) }), tx),
        None => {}
    }));
}

/// What a terminal would draw now: 16 swatches and a few lines of coloured text on the ground, in the colours of the scheme in force (or the theme's, with none).
fn sample(k: &Kit, active: Option<&Scheme>) -> El {
    let t = terminal_theme_of(pal(k.dark), 1.0, active.map(|a| a.variant(k.dark)));
    let ink = |c: Rgb| color_of(c);
    let swatches = |range: std::ops::Range<usize>| {
        let mut r = row().gap(4.0);
        for i in range {
            r = r.child(col().key(format!("colours-swatch-{i}")).w(20.0).h(20.0).radius(rundr_ui::tokens::radius::CONTROL).fill(ink(t.palette16[i])).box_shadow(rundr_ui::tokens::elevation::ring_in(k.c.border_muted)));
        }
        r
    };
    let say = |key: &'static str, parts: Vec<(&str, Rgb)>| {
        let mut r = row().key(key).gap(0.0);
        for (word, colour) in parts {
            r = r.child(text(word.to_owned()).font(k.ty.mono).color(ink(colour)));
        }
        r
    };
    let p = &t.palette16;
    let lines = col()
        .gap(2.0)
        .child(say("colours-line-1", vec![("~/code ", p[4]), ("main ", p[5]), ("$ ", t.fg), ("cargo test", t.fg)]))
        .child(say("colours-line-2", vec![("ok ", p[2]), ("14 passed  ", t.fg), ("warning ", p[3]), ("1 ignored  ", t.fg), ("error ", p[1]), ("none", t.fg)]))
        .child(row().key("colours-line-3").gap(0.0).child(text("a selected line".to_owned()).font(k.ty.mono).color(ink(t.fg)).fill(ink(t.selection_bg))).child(col().w(8.0).h(16.0).fill(ink(t.cursor))));
    let frame = col()
        .key("colours-sample")
        .gap(8.0)
        .padding(12.0)
        .radius(rundr_ui::tokens::radius::CONTROL)
        .fill(ink(t.bg))
        .child(row().gap(8.0).child(swatches(0..8)).child(swatches(8..16)))
        .child(lines);
    row().key("colours-sample-row").w_full().px(16.0).py(10.0).child(frame)
}

#[cfg(test)]
mod tests {
    include!("colours_tests.rs");
}
