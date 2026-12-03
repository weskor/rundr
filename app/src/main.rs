//! rundr: a desktop client for herdr-core, written with the rune UI framework.
//!
//! It is just another client of the core: the same protocol and layout documents as
//! herdr-app, so both can share a core. See the crate README in `docs/` for what's here.

mod activity;
mod agents;
mod alerts;
mod autopage;
mod automations;
mod change;
mod commands;
mod core_sync;
mod dispatch;
mod drag;
mod narrow;
mod nav;
mod folders;
mod files;
mod fonts;
mod icons;
mod keyedit;
mod keys;
mod launch;
mod machine_add;
#[cfg(test)]
mod machine_table;
mod menus;
mod hosts;
mod overlay;
mod paste;
mod process_cwd;
mod programs;
mod requests;
mod scenes;
mod look;
mod settings;
mod settings_page;
mod space_colors;
mod spaces;
mod speech;
mod why;
mod why_panel;
#[cfg(test)]
mod why_tests;
mod state;
mod stories;
mod sync;
mod terms;
mod term_find;
mod term_safety;
#[cfg(test)]
mod term_tests;
// The foundation's modules and the feature crates, mounted at the app's root: the app's own paths (`crate::theme::kit`, `crate::tokens::radius::CARD`, `crate::scrolls::area`, `crate::open_in::menu::add`) name them.
use rundr_core::{geometry, git};
use rundr_feature_open_in as open_in;
use rundr_ui::{progress_row, scrolls, theme, tokens};
mod theme_picker;
mod titles;
mod toasts;
mod toolbox;
mod views;
/// The scratch folder guard the integration tests use too: the only way a unit test makes a folder under the system temp dir.
#[cfg(test)]
use rundr_testkit::tmp;

use rune::{AppSpec, Cx, El, Ime, KeyEvent, Tx};
use state::{Host, Rundr};

/// The main window's handle, for the state `init` makes (work on other threads posts to it): known only once the app is made.
static MAIN: std::sync::OnceLock<rune::AppHandle<Rundr>> = std::sync::OnceLock::new();

fn init() -> Rundr {
    let handle = MAIN.get().expect("the app handle is set before the window opens").clone();
    let mut s = Rundr::new(Host { handle });
    // A scene is its own state; it never meets a core.
    if !scenes::requested() {
        s.connect();
        s.automations_open();
    } else if scenes::seam("RUNDR_AUTOMATIONS").is_some() {
        // A scene that proves Automations opens the engine under its own (temporary) config folder.
        s.automations_open();
    }
    s
}

fn view(s: &Rundr, cx: &mut Cx<Rundr>) -> El {
    views::view(s, cx)
}

/// Keys no focused control took: the app's own chords.
fn on_key(s: &mut Rundr, ev: &KeyEvent, tx: &mut Tx) -> bool {
    s.handle_key(ev, tx, false)
}

/// The app's own clock (what a poll changes: a toast leaving, a step of the player, a request answered) animates as a press's change does, as
/// `Host::post` says: rune's commit without an input in its frame would land the change in its final state.
fn poll(s: &mut Rundr, _t: f64, tx: &mut Tx) -> bool {
    fonts::apply(&s.settings, tx);
    tx.animated();
    let tools = toolbox::poll(s, tx);
    s.poll(tx) || tools
}

/// Text from an input method goes to the terminal that has the keyboard.
fn on_ime(s: &mut Rundr, ime: &Ime, _tx: &mut Tx) -> bool {
    let Some(slot) = s.focused_slot() else { return false };
    let taken = slot.term.ime(ime);
    let (key, bytes) = (slot.key.clone(), slot.term.take_outgoing());
    s.terminal_input(&key, &bytes);
    taken
}

fn on_focus(s: &mut Rundr, active: bool, tx: &mut Tx) {
    s.window_active = active;
    // Back from a terminal where a login may have been made, or a CLI installed: what the Walkthrough card says will be used is asked again.
    if active {
        s.forget_walk_plan();
        if let Some(space) = s.files_front().map(str::to_owned) {
            s.files_refresh_soon(&space);
        }
    }
    if let Some(key) = s.focused_key.clone() {
        s.terminal_focused(&key, true);
        if let Some(slot) = s.terms.get(&key) {
            slot.term.set_focused(active);
        }
    }
    // Looking again at what finished meanwhile makes it seen.
    s.sync(tx);
}

/// The window was hidden or minimised, or shown again: no toast's time runs while it is hidden.
fn on_visibility(s: &mut Rundr, shown: bool, tx: &mut Tx) {
    s.toasts_visibility(shown, tx);
    toolbox::visibility(s, shown);
}

fn on_quit(s: &mut Rundr, _tx: &mut Tx) {
    s.drain_documents();
    s.speech_stop();
    s.change_generate_stop_all();
    s.change_flush(true);
    toolbox::quit(s);
    s.save_ui();
}

fn main() {
    // `rundr explain …` is a command line, not a window: run it and leave before anything else (no GPU, no core
    // connection, no settings read).
    let mut args = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    match args.next().as_deref() {
        Some("explain") => {
            let rest: Vec<String> = args.collect();
            let mut io = rundr_explain::cli::Io::from_process();
            std::process::exit(rundr_explain::cli::run(&rest, &mut io));
        }
        // `rundr automations …` (what a person reads and tests) and `rundr automation …` (what an agent creates with): also command lines.
        Some(family @ ("automations" | "automation")) => {
            let family = family.to_owned();
            let rest: Vec<String> = args.collect();
            // `why` reads a terminal through the core, which the automations crate has none of: it is the app's own command.
            if rest.first().map(String::as_str) == Some("why") {
                std::process::exit(why::main(&rest[1..]));
            }
            let mut io = rundr_automations::cli::Io::from_process();
            std::process::exit(rundr_automations::cli::run(&family, &rest, &mut io));
        }
        _ => {}
    }
    // `--list-stories` lists the story playground's components and leaves; `--story NAME` is `--scene story` for that story (`stories`).
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.iter().any(|a| a == "--list-stories") {
        print!("{}", stories::list());
        return;
    }
    // `--list-areas` and `--list-area NAME|--all` are what `scripts/look.sh` reads (`scenes::areas`).
    if argv.iter().any(|a| a == "--list-areas") {
        print!("{}", scenes::areas::list());
        return;
    }
    if let Some(i) = argv.iter().position(|a| a == "--list-area") {
        match argv.get(i + 1).and_then(|name| scenes::areas::items(name)) {
            Some(items) => print!("{items}"),
            None => {
                eprintln!("--list-area needs an area or --all: --list-areas has them");
                std::process::exit(2);
            }
        }
        return;
    }
    let story_argv = match stories::rewrite(&argv) {
        Ok(argv) => argv,
        Err(why) => {
            eprintln!("{why}");
            std::process::exit(2);
        }
    };
    #[cfg(target_os = "macos")]
    rundr_core::core_bin::fill_path();
    rune::prewarm_gpu();
    icons::install();
    let spec = AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        min_size: Some((720.0, 460.0)),
        poll: Some(poll),
        scenes: scenes::SCENES,
        on_key: Some(on_key),
        ..AppSpec::new("rundr", (1280.0, 800.0), init, view)
    };
    let mut app = rune::App::new(spec)
        .titlebar(rune::Titlebar::new(views::titlebar::HEIGHT))
        .compositor(rundr_term::TermCompositor::new())
        .on_ime(on_ime)
        .on_focus(on_focus)
        .on_visibility(on_visibility)
        // Tab visits every control, buttons included, whatever macOS's keyboard navigation setting says: the note composer's Tab
        // goes field, Add note, Cancel (Windows and Linux always do).
        .tab_visits_controls(true)
        .on_quit(on_quit);
    if let Some(argv) = story_argv {
        app = app.args(argv);
    }
    if views::titlebar::emulates_lights() {
        app = app.chrome(views::titlebar::emulated_chrome());
    }
    // The terminals outlive the window, as in herdr-app: closing it only hides it, so
    // alerts keep ringing, and the Dock icon brings it back.
    if cfg!(target_os = "macos") {
        app = app.keep_running();
    }
    let _ = MAIN.set(app.handle());
    app.run();
}
