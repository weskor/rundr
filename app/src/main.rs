//! rundr: a desktop client for herdr-core, written with the rune UI framework.
//!
//! It is just another client of the core: the same protocol and layout documents as
//! herdr-app, so both can share a core. See the crate README in `docs/` for what's here.

mod activity;
mod alerts;
mod automations;
mod change;
mod commands;
mod core_sync;
mod dispatch;
mod drag;
mod narrow;
mod nav;
mod folders;
mod fonts;
mod icons;
mod keys;
mod launch;
mod machine_add;
mod boot;
mod menus;
mod hosts;
mod overlay;
mod paste;
mod requests;
mod scenes;
mod side;
mod look;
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
#[cfg(test)]
mod term_tests;
mod theme_picker;
mod toasts;
mod toolbox;
mod views;

use rundr_feature_walkthrough::traits::*;
use rundr_core::{agents, process_cwd, programs, titles};
use rundr_perf::{measure, startup};
use rune::{AppSpec, Cx, El, Ime, KeyEvent, Tx};
use state::{Host, Rundr};

/// Counts the allocations of each thread: `--measure` reads how many a frame made (`measure.rs`). One thread-local increment each.
#[global_allocator]
static ALLOC: procwatch::alloc::Counting = procwatch::alloc::Counting::system();

/// The main window's handle, for the state `init` makes (work on other threads posts to it): known only once the app is made.
static MAIN: std::sync::OnceLock<rune::AppHandle<Rundr>> = std::sync::OnceLock::new();

fn init() -> Rundr {
    let handle = MAIN.get().expect("the app handle is set before the window opens").clone();
    let mut s = Rundr::new(Host { handle });
    startup::mark("state_read");
    // A scene is its own state; it never meets a core.
    if !scenes::requested() {
        s.boot_restore();
        s.connect(0.0);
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

/// The app's own clock (what a poll changes: a toast leaving, a step of the player, a request answered) lands at once: rune's commit without an input in its frame applies a change in its final
/// state, and a poll that means a motion says so where it does (`rundr_ui::motion::animate`).
fn poll(s: &mut Rundr, t: f64, tx: &mut Tx) -> bool {
    fonts::apply(&s.settings, tx);
    // Colours land with the frame as everything else does: a control's fill is the state it is in, not a fade towards it.
    rundr_ui::motion::colours_at_once(tx);
    let tools = toolbox::poll(s, tx);
    let driven = scenes::perf::drive(s, t);
    let hold_over = rundr_ui::loading::tick(t);
    let marked = s.boot_tick(t, tx);
    let changed = s.poll(tx) || tools || driven || hold_over || marked;
    startup::complete(!s.terms.is_empty() && s.terms.values().all(|t| !t.attaching && t.channel.is_some() && t.term.screen_text().iter().any(|l| !l.trim().is_empty())));
    changed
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
    // A recording does not go on in a window that is not the one the person is at.
    if !active {
        rundr_feature_dictation::blur(s);
    }
    // Back from a terminal where a login may have been made, or a CLI installed: what the Walkthrough card says will be used is asked again.
    if active {
        s.forget_walk_plan();
        if let Some(space) = rundr_feature_files::files_front(s).map(str::to_owned) {
            rundr_feature_files::files_refresh_soon(s, &space);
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
    // The window as the next launch draws it first.
    s.save_boot(true);
    // The Automations page, if it is in front, is left: "since you were last here" counts from now.
    rundr_feature_automations_ui::close_autos(s);
    s.keep_closing();
    s.drain_documents();
    s.speech_stop();
    s.change_generate_stop_all();
    s.change_flush(true);
    toolbox::quit(s);
    s.save_ui();
}

fn main() {
    startup::begin(rundr_settings::file("boot.json").exists());
    // A scene is a fixture: it never writes a person's files.
    rundr_settings::set_fixture(scenes::requested());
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
            // `serve` (the engine, a process with no window) and `engine …` (start, ask after, stop it) are the app's own: they need the core and the app's tables of programs.
            if let Some(code) = automations::cli::main(&rest) {
                std::process::exit(code);
            }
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
    // `--scene NAME --print-workload` prints the script of a stress scene's workload and leaves (what `--measure` feeds it; `--script` with `--snap` shows where it ends).
    if let Some(name) = argv.iter().position(|a| a == "--print-workload").and_then(|_| argv.iter().position(|a| a == "--scene")).and_then(|i| argv.get(i + 1)) {
        match scenes::perf::workload(name) {
            Some(w) => print!("{}", (w.script)(w.frames)),
            None => {
                eprintln!("{name} has no workload: the stress scenes are perf-… (rundr --list-area --all)");
                std::process::exit(2);
            }
        }
        return;
    }
    // `--scene NAME --measure` is a headless run that prints what a frame costs (`measure.rs`); it is rune's own headless run with a hook, so it takes rune's arguments.
    let mut measuring = match measure::plan(&argv, scenes::perf::workload) {
        Some(Ok(plan)) => Some(plan),
        Some(Err(why)) => {
            eprintln!("{why}");
            std::process::exit(2);
        }
        None => None,
    };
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
    rundr_ui::icons::install();
    let spec = AppSpec {
        fonts: rune_theme_opencode::FONTS,
        families: rune_theme_opencode::FAMILIES,
        min_size: Some((720.0, 460.0)),
        poll: Some(poll),
        scenes: scenes::table(),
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
    // What rune says of each frame: the developer overlay's graph (`devtools`). A hook that is not asked for costs a check of an option per frame; this one writes one record into a ring.
    app = app.on_frame_encoded(rundr_perf::frames::record);
    let mut report = None;
    let startup_run = startup::measuring();
    if startup_run {
        match startup::plan(&argv) {
            Ok(rune_args) => app = app.args(rune_args).on_frame_encoded(|_| startup::drawn()),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(2);
            }
        }
    }
    if let Some(plan) = measuring.as_mut() {
        let (hook, filled) = plan.hook();
        app = app.args(plan.rune_args()).on_frame_encoded(hook);
        report = Some(filled);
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
    if startup_run {
        let before = measure::calibrate();
        match app.try_run() {
            Ok(()) => startup::print(before.min(measure::calibrate()), startup::saved_window()),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(2);
            }
        }
        return;
    }
    match report {
        Some(report) => match app.try_run() {
            Ok(()) => report.print(),
            Err(why) => {
                eprintln!("{why}");
                std::process::exit(2);
            }
        },
        None => app.run(),
    }
}
