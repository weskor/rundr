//! rundr: a desktop client for herdr-core, written with the rune UI framework.
//!
//! It is just another client of the core: the same protocol and layout documents as
//! herdr-app, so both can share a core. See the crate README in `docs/` for what's here.

mod agents;
mod alerts;
mod change;
mod commands;
mod core_sync;
mod dispatch;
mod folders;
mod geometry;
mod git;
mod icons;
mod keys;
mod launch;
mod machine_add;
mod paste;
mod process_cwd;
mod programs;
mod requests;
mod scenes;
mod settings;
mod settings_instructions;
mod settings_models;
mod settings_voice;
mod settings_window;
mod space_colors;
mod spaces;
mod speech;
mod state;
mod sync;
mod terms;
mod theme;
mod titles;
mod toasts;
mod views;
/// The scratch folder guard the integration tests use too: the only way a unit test makes a folder under the system temp dir.
#[cfg(test)]
#[path = "../tests/common/tmp.rs"]
mod tmp;

use rune::{AppSpec, Cx, El, Ime, KeyEvent, Tx};
use state::{Host, Rundr};

fn init() -> Rundr {
    let handle = settings_window::MAIN.get().expect("the app handle is set before the window opens").clone();
    let mut s = Rundr::new(Host { handle });
    // A scene is its own state; it never meets a core.
    if !scenes::requested() {
        s.connect();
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
    tx.animated();
    s.poll(tx)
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

fn on_quit(s: &mut Rundr, _tx: &mut Tx) {
    s.drain_documents();
    s.speech_stop();
    s.change_generate_stop_all();
    s.change_flush(true);
    s.save_ui();
}

fn main() {
    // `rundr explain …` is a command line, not a window: run it and leave before anything else (no GPU, no core
    // connection, no settings read).
    let mut args = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    if args.next().as_deref() == Some("explain") {
        let rest: Vec<String> = args.collect();
        let mut io = rundr_explain::cli::Io::from_process();
        std::process::exit(rundr_explain::cli::run(&rest, &mut io));
    }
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
        // Tab visits every control, buttons included, whatever macOS's keyboard navigation setting says: the note composer's Tab
        // goes field, Add note, Cancel (Windows and Linux always do).
        .tab_visits_controls(true)
        .on_quit(on_quit);
    if views::titlebar::emulates_lights() {
        app = app.chrome(views::titlebar::emulated_chrome());
    }
    // The terminals outlive the window, as in herdr-app: closing it only hides it, so
    // alerts keep ringing, and the Dock icon brings it back.
    if cfg!(target_os = "macos") {
        app = app.keep_running();
    }
    let hidden = rune::WindowOptions { visible: false, ..Default::default() };
    let settings_spec = AppSpec { min_size: Some((520.0, 480.0)), ..AppSpec::new("rundr Settings", (560.0, 760.0), settings_window::init, settings_window::view) };
    let (handle, window) = app.window(rune::WindowSpec::new("settings", settings_spec).options(hidden));
    // The window reads what omp and claude offer on a worker thread, which answers through this handle.
    let own = handle.clone();
    handle.update(move |s: &mut settings_window::SettingsUi, _| s.me = Some(own));
    let main_handle = app.handle();
    let _ = settings_window::MAIN.set(main_handle.clone());
    main_handle.update(move |s: &mut Rundr, _| s.settings_win = Some(settings_window::Link { handle, window }));
    app.run();
}
