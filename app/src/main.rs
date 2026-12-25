//! rundr: a desktop client for herdr-core, written with the rune UI framework.
//!
//! It is just another client of the core: the same protocol and layout documents as herdr-app, so both can share a core. `docs/architecture.md` says what is where.

mod activity;
mod alerts;
mod automations;
mod change;
mod closed;
mod commands;
mod core_sync;
mod dev;
mod dispatch;
mod drag;
mod narrow;
mod nav;
mod keys;
mod machine_add;
mod boot;
mod menus;
mod hosts;
mod overlay;
mod paste;
mod requests;
mod scenes;
mod side;
mod float;
mod look;
mod settings_page;
mod spaces;
mod starts;
mod speech;
mod why;
mod why_panel;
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
use rundr_shell::agents;
use rundr_core::{programs, titles};
use rune::{AppSpec, Cx, El, Ime, KeyEvent, Tx};
use state::{Host, Rundr};

/// The main window's handle, for the state `init` makes (work on other threads posts to it): known only once the app is made.
static MAIN: std::sync::OnceLock<rune::AppHandle<Rundr>> = std::sync::OnceLock::new();

fn init() -> Rundr {
    let handle = MAIN.get().expect("the app handle is set before the window opens").clone();
    let mut s = Rundr::new(Host { handle });
    dev::mark("state_read");
    // A scene is its own state; it never meets a core.
    if !scenes::requested() {
        s.boot_restore();
        rundr_feature_settings::colours::sync(&mut s);
        s.connect(0.0);
        s.automations_open();
        s.skills_follow();
        let app = s.host.handle.clone();
        rundr_feature_updates::engine::start(&mut s, app, env!("CARGO_PKG_VERSION"));
        alerts::listen(s.host.clone());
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
    rundr_settings::open_mono::apply(&s.settings, tx);
    s.text_rendering_poll(tx);
    // Colours land with the frame as everything else does: a control's fill is the state it is in, not a fade towards it.
    rundr_ui::motion::colours_at_once(tx);
    let tools = toolbox::poll(s, tx);
    let driven = dev::drive(s, t) && { s.agents_moved(tx); true };
    let hold_over = rundr_ui::loading::tick(t) | rundr_ui::command::tick(t);
    let marked = s.boot_tick(t, tx);
    let changed = s.poll(tx) || tools || driven || hold_over || marked;
    dev::complete(|| !s.panes.terms.is_empty() && s.panes.terms.values().all(|t| !t.attaching && t.channel.is_some() && t.term.screen_text().iter().any(|l| !l.trim().is_empty())));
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
    s.look.window_active = active;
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
    if let Some(key) = s.panes.focused_key.clone() {
        s.terminal_focused(&key, true);
        if let Some(slot) = s.panes.terms.get(&key) {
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
    let mut bye = rundr_shell::goodbye::Goodbye::default();
    s.keep_closing(&mut bye);
    rundr_shell::closing::quit(s, &mut bye);
    s.drain_documents(&mut bye);
    s.speech_stop();
    s.change_generate_stop_all();
    s.change_flush(true);
    toolbox::quit(s);
    s.notices_close();
    s.save_ui();
    // Everything that must last is written. What is left (the last layout write to the core, the stop of an engine this window started) runs after the window has closed, for at most a second.
    rundr_shell::goodbye::hold(bye.start());
}

fn main() {
    rundr_skills::exe::init(); // which binary this is, read before anything can replace it: the window, the engine and the command lines all start here
    // The installer and the updater's helper, which leave here; then the start of a version that is being put in place, which waits for the old window to go before it reads anything.
    rundr_feature_updates::engine::run_if_asked(env!("CARGO_PKG_VERSION"));
    let handoff = rune::handoff::Handoff::new().stage_warm_banner(concat!("rundr ", env!("CARGO_PKG_VERSION"), " (stable)"));
    // SAFETY: nothing has started a thread yet, so no one reads the environment while the updater's variables are taken out of it.
    unsafe { handoff.init_scrubbing() };
    dev::begin(rundr_settings::file("boot.json").exists());
    // A scene is a fixture: it never writes a person's files.
    rundr_settings::set_fixture(scenes::requested());
    // `rundr explain …` is a command line, not a window: run it and leave before anything else (no GPU, no core connection, no settings read).
    let mut args = std::env::args_os().skip(1).map(|a| a.to_string_lossy().into_owned());
    match args.next().as_deref() {
        Some("--version" | "-V") => return println!("rundr {}", env!("CARGO_PKG_VERSION")),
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
        Some("show") => {
            let rest: Vec<String> = args.collect();
            std::process::exit(rundr_service::show_cli::run(&rest, &mut rundr_automations::cli::Io::from_process()));
        }
        Some("skill" | "skills") => std::process::exit(rundr_settings::teach::skill_cli(&args.collect::<Vec<_>>())),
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
        print!("{}", rundr_kernel::areas::list(scenes::areas::areas()));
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
    // `--scene NAME --print-workload` prints the script of a stress scene's workload and leaves (what `--measure` feeds it; `--script` with `--snap` shows where it ends): a developer build's.
    if dev::print_workload(&argv) {
        return;
    }
    let mut measuring = dev::plan(&argv);
    let story_argv = match rundr_kernel::args::refusal(&argv, rune::tooling::flags().iter().map(|f| f.name)).map_or_else(|| stories::rewrite(&argv).map(|r| rundr_kernel::args::settled(&argv, r)), Err) {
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
    rundr_ui::fonts::install();
    let spec = AppSpec {
        fonts: &rundr_settings::open_mono::SPEC_FONTS,
        families: (rune_theme_opencode::FAMILIES.0, rundr_settings::code_font::OPEN_MONO_STACK),
        min_size: Some((720.0, 460.0)),
        poll: Some(poll),
        scenes: scenes::table(),
        on_key: Some(on_key),
        ..AppSpec::new("rundr", (1280.0, 800.0), init, view)
    };
    let mut app = rune::App::new(spec).app_id("rundr")
        .titlebar(rune::Titlebar::new(views::titlebar::HEIGHT))
        .compositor(rundr_term::TermCompositor::new())
        .on_ime(on_ime)
        .on_focus(on_focus)
        .on_visibility(on_visibility)
        .on_window(rundr_ui::attention::window_is)
        .on_window_released(rundr_ui::attention::window_gone)
        // Tab visits every control, buttons included, whatever macOS's keyboard navigation setting says: the note composer's Tab
        // goes field, Add note, Cancel (Windows and Linux always do).
        .tab_visits_controls(true)
        .on_quit(on_quit);
    if let Some(argv) = story_argv {
        app = app.args(argv);
    }
    app = measuring.attach(app, &argv);
    if views::titlebar::emulates_lights() {
        app = app.chrome(views::titlebar::emulated_chrome());
    }
    // The terminals outlive the window, as in herdr-app: closing it only hides it, so
    // alerts keep ringing, and the Dock icon brings it back.
    if cfg!(target_os = "macos") {
        app = app.keep_running();
    }
    let _ = MAIN.set(app.handle());
    measuring.run(app);
    // The window is gone: the goodbye (`on_quit`) has at most a second left.
    let cut = rundr_shell::goodbye::finish();
    if !cut.is_empty() {
        eprintln!("rundr: the goodbye was cut after {:?}: {}", rundr_shell::goodbye::CAP, cut.join(", "));
    }
}
