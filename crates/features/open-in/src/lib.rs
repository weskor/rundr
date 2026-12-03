//! Open in: a space's folder, a file, or a file at a line, in the editor the person prefers or in the file manager.
//!
//! Adapted from OpenCode's `features/open-in` (MIT, see THIRD_PARTY_NOTICES.md): `anomalyco/opencode-rune@be828df features/open-in/src/lib.rs`: its list of
//! editors for each platform (the order, the macOS bundle identifiers and the script that finds them, `app --  <path>` as the one form every command takes),
//! the file manager's own words and how it reveals a path (`xdg-open` on the folder, `open -R --`), and the `Launcher` that everything goes through, which
//! fixtures replace. Nothing of OpenCode's session, kernel or server is here.
//!
//! - [`APPS`]: the editors, with the programs each is found by on `PATH` and what each needs to open a file at a line (`code --goto path:line`, `zed path:line`).
//! - [`detect`]: what is installed, found once on a thread of its own at start (never in a frame) and kept; [`installed`] reads it.
//! - [`plan`]: what a choice runs for a [`Target`]: a program and its arguments, one argument for each piece, never a shell. A path is one argument
//!   whatever is in it; one that could be read as an option (a `-` first) is made a `./` path or follows `--`.
//! - [`launch`]: the one place anything is started. The real [`System`] launcher starts the program detached, its streams on nothing; tests put a
//!   [`Launcher`] of their own in its place ([`set_seam`]), and a scene run records into the file `RUNDR_TEST_OPEN_IN_LOG` names instead (honoured for scenes and
//!   this crate's tests only, as every `RUNDR_TEST_*` seam), with the apps `RUNDR_TEST_OPEN_IN_APPS` lists as the ones installed.
//! - A command of the person's own ([`parse_custom`]): the words split on blanks (quotes group) before `{path}` and `{line}` are put in, so a path with a
//!   space is still one argument.
//!
//! The menus and the command that use it are in [`menu`].

#![forbid(unsafe_code)]

pub mod menu;
#[cfg(test)]
mod tests;

use rune::Tx;
use rundr_kernel::command::{Arg, cmd, opt};
use rundr_kernel::host::{Background, ShellHost};
use rundr_kernel::registry::Registry;
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::{Mutex, Once, OnceLock};

/// What this feature asks of the window, besides what every feature gets ([`ShellHost`]).
pub trait OpenInHost: ShellHost {
    /// The settings `open_in` (`auto`, an editor's id, or `custom`) and `open_in_custom` (the person's own command): what the person prefers to open things with
    /// (`menu::state`, `menu::run`).
    fn open_in_settings(&self) -> (&str, &str);

    /// Shows the file at `at` in the window's Files pane (the "Open in rundr" row, `menu::pick`). The error is why it cannot be shown.
    fn open_in_pane(&mut self, at: &menu::InPane, tx: &mut Tx) -> Result<(), String>;
}

/// Lists what the feature adds to the window's tables: its command (`app.open_in`) and its two palette entries, after "Machines" in the palette. The window calls it once.
pub fn register(r: &mut Registry) {
    const WITH: &[Arg] = &[opt("with")];
    r.command(cmd("app.open_in", WITH, "Open the folder you are in, or the file and line the Changes view is on, in your editor."));
    r.palette("Open in editor", "app.open_in", Some("app.machines"));
    r.palette("Show in file manager", "app.open_in:files", Some("app.open_in"));
}

/// The systems the lists and the file manager's words differ for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Platform {
    Linux,
    Mac,
    Windows,
}

impl Platform {
    pub const fn current() -> Platform {
        if cfg!(target_os = "macos") {
            Platform::Mac
        } else if cfg!(windows) {
            Platform::Windows
        } else {
            Platform::Linux
        }
    }

    /// What this system's file manager is called: OpenCode's `plugin.file.open.finder`, `fileExplorer` and `fileManager`.
    pub fn file_manager(self) -> &'static str {
        match self {
            Platform::Mac => "Finder",
            Platform::Windows => "File Explorer",
            Platform::Linux => "file manager",
        }
    }
}

/// How an editor is told to open a file at a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineForm {
    /// `--goto path:line` (VS Code and its forks).
    Goto,
    /// `path:line` (Zed, Sublime Text).
    Suffix,
    /// The app has no way to be told: the file opens.
    None,
}

/// An editor.
#[derive(Debug, PartialEq, Eq)]
pub struct App {
    pub id: &'static str,
    pub label: &'static str,
    /// `rune_theme_opencode::app_icons::named`'s id for its mark (a few have none: Desktop draws those from images).
    pub icon: &'static str,
    /// The programs found on `PATH` that start it: OpenCode's `open_with` command on Linux and Windows, and its command line tool.
    pub programs: &'static [&'static str],
    /// macOS: the bundle `open -b` starts when no program is on `PATH`.
    pub bundle: Option<&'static str>,
    /// Where it is offered.
    pub on: &'static [Platform],
    pub line: LineForm,
}

const ALL: &[Platform] = &[Platform::Linux, Platform::Mac, Platform::Windows];
const MAC: &[Platform] = &[Platform::Mac];

/// OpenCode's editors, in its macOS order (on Linux and Windows: VS Code, Cursor, Zed, Sublime Text). Its terminals are not here: a terminal cannot open a file.
pub const APPS: &[App] = &[
    App { id: "vscode", label: "VS Code", icon: "vscode", programs: &["code"], bundle: Some("com.microsoft.VSCode"), on: ALL, line: LineForm::Goto },
    App { id: "cursor", label: "Cursor", icon: "cursor", programs: &["cursor"], bundle: Some("com.todesktop.230313mzl4w4u92"), on: ALL, line: LineForm::Goto },
    App { id: "zed", label: "Zed", icon: "zed", programs: &["zed", "zeditor"], bundle: Some("dev.zed.Zed"), on: ALL, line: LineForm::Suffix },
    App { id: "textmate", label: "TextMate", icon: "textmate", programs: &[], bundle: Some("com.macromates.TextMate"), on: MAC, line: LineForm::None },
    App { id: "antigravity", label: "Antigravity", icon: "antigravity", programs: &[], bundle: Some("com.google.antigravity"), on: MAC, line: LineForm::None },
    App { id: "xcode", label: "Xcode", icon: "xcode", programs: &[], bundle: Some("com.apple.dt.Xcode"), on: MAC, line: LineForm::None },
    App { id: "android-studio", label: "Android Studio", icon: "android-studio", programs: &[], bundle: Some("com.google.android.studio"), on: MAC, line: LineForm::None },
    App { id: "sublime-text", label: "Sublime Text", icon: "sublime-text", programs: &["subl", "sublime_text"], bundle: Some("com.sublimetext.4"), on: ALL, line: LineForm::Suffix },
];

/// The editors offered on `platform`, in order.
pub fn apps(platform: Platform) -> impl Iterator<Item = &'static App> {
    APPS.iter().filter(move |a| a.on.contains(&platform))
}

pub fn app(id: &str) -> Option<&'static App> {
    APPS.iter().find(|a| a.id == id)
}

/// The mark the file manager's row has (OpenCode's `file-explorer`: a folder), the one it has everywhere.
pub const FILE_MANAGER_ICON: &str = "file-explorer";

// ---- what is installed ------------------------------------------------------------------------------------------------------------------------

/// How an installed editor is started.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum How {
    /// The program that was found, by its whole path.
    Program(PathBuf),
    /// A macOS app by its bundle (`open -b`): no program of its own is on `PATH`.
    Bundle(&'static str),
}

/// An editor that is installed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub id: &'static str,
    pub how: How,
}

/// The file `name` in the folders of `dirs` (what a shell finds first), with each of `suffixes` tried after it; `runs` says whether a path is a file that can be
/// started.
pub fn which_in(dirs: &[PathBuf], name: &str, suffixes: &[&str], runs: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    dirs.iter().find_map(|dir| suffixes.iter().map(|suffix| dir.join(format!("{name}{suffix}"))).find(|path| runs(path)))
}

/// What `platform` installs of [`APPS`], given a way to find a program (`which`) and the bundles macOS knows (`bundles`, as bundle identifiers). A program on
/// `PATH` is what starts an editor wherever one is found; a macOS bundle is the way in when there is none.
pub fn detect_with(platform: Platform, which: &dyn Fn(&str) -> Option<PathBuf>, bundles: &[String]) -> Vec<Found> {
    apps(platform)
        .filter_map(|app| {
            let program = app.programs.iter().find_map(|name| which(name));
            let how = match (program, app.bundle) {
                (Some(path), _) => How::Program(path),
                (None, Some(bundle)) if platform == Platform::Mac && bundles.iter().any(|b| b == bundle) => How::Bundle(bundle),
                _ => return None,
            };
            Some(Found { id: app.id, how })
        })
        .collect()
}

/// A program on this computer's `PATH`.
fn which(name: &str) -> Option<PathBuf> {
    let dirs: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).filter(|d| !d.as_os_str().is_empty()).collect();
    let suffixes: &[&str] = if cfg!(windows) { &["", ".exe", ".cmd", ".bat"] } else { &[""] };
    which_in(&dirs, name, suffixes, &|path| runs(path))
}

#[cfg(unix)]
fn runs(path: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

#[cfg(not(unix))]
fn runs(path: &Path) -> bool {
    path.is_file()
}

/// The bundle identifiers of [`APPS`] macOS has an application for: OpenCode's own question to `NSWorkspace`, put through `osascript`.
#[cfg(target_os = "macos")]
fn bundles() -> Vec<String> {
    let list = APPS.iter().filter_map(|a| a.bundle).map(|b| format!("\"{b}\"")).collect::<Vec<_>>().join(",");
    let script = format!("ObjC.import('AppKit');[{list}].filter(function(i){{return !$.NSWorkspace.sharedWorkspace.URLForApplicationWithBundleIdentifier(i).isNil()}}).join('\\n')");
    match std::process::Command::new("/usr/bin/osascript").args(["-l", "JavaScript", "-e", &script]).output() {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout).lines().map(str::to_owned).collect(),
        _ => Vec::new(),
    }
}

#[cfg(not(target_os = "macos"))]
fn bundles() -> Vec<String> {
    Vec::new()
}

/// What this computer has, looked up now: the work [`detect`] does on its thread.
pub fn detect_system() -> Vec<Found> {
    detect_with(Platform::current(), &which, &bundles())
}

static FOUND: Mutex<Option<Vec<Found>>> = Mutex::new(None);
static STARTED: Once = Once::new();

/// Looks for the installed editors on a thread of its own, once for the process, and has the window drawn again when it knows (the Settings page lists them).
/// Nothing asks the disk or a process during a frame: until this answers, [`installed`] is empty.
pub fn detect(host: &dyn Background) {
    STARTED.call_once(|| {
        host.background(
            "rundr-open-in-detect",
            Box::new(|| {
                let found = detect_system();
                *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some(found);
            }),
        );
    });
}

// ---- the seam ---------------------------------------------------------------------------------------------------------------------------------

/// What starts a program. [`System`] is the real one.
pub trait Launcher {
    /// Starts `program` with `args` and does not wait for it.
    fn spawn(&self, program: &str, args: &[String]) -> Result<(), String>;
}

/// Starts the program detached from the window: its input, output and errors on nothing, in a group of its own on Unix, no console on Windows. The child is
/// waited for on a thread of its own so it never stays a zombie.
pub struct System;

impl Launcher for System {
    fn spawn(&self, program: &str, args: &[String]) -> Result<(), String> {
        let mut command = std::process::Command::new(program);
        command.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        #[cfg(unix)]
        {
            use std::os::unix::process::CommandExt;
            command.process_group(0);
        }
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            // DETACHED_PROCESS | CREATE_NO_WINDOW
            command.creation_flags(0x0000_0008 | 0x0800_0000);
        }
        let mut child = command.spawn().map_err(|e| plain_error(&e.to_string()))?;
        drop(std::thread::spawn(move || child.wait()));
        Ok(())
    }
}

/// Writes each launch as a line of JSON (`["program","arg",…]`) to a file instead of starting anything: what a scene run does when `RUNDR_TEST_OPEN_IN_LOG`
/// names one.
struct Recorder(PathBuf);

impl Launcher for Recorder {
    fn spawn(&self, program: &str, args: &[String]) -> Result<(), String> {
        use std::io::Write;
        let line = serde_json::to_string(&std::iter::once(program).chain(args.iter().map(String::as_str)).collect::<Vec<_>>()).map_err(|e| plain_error(&e.to_string()))?;
        let mut file = std::fs::OpenOptions::new().create(true).append(true).open(&self.0).map_err(|e| plain_error(&e.to_string()))?;
        writeln!(file, "{line}").map_err(|e| plain_error(&e.to_string()))
    }
}

/// What a test (or a scene) puts in place of the real thing: what starts a program, and the editors that are installed; each, where it is `None`, is what the
/// environment's seams (`RUNDR_TEST_OPEN_IN_LOG`, `RUNDR_TEST_OPEN_IN_APPS`) or the real one says.
#[derive(Default)]
pub struct Seam {
    pub launcher: Option<Rc<dyn Launcher>>,
    pub installed: Option<Vec<Found>>,
}

thread_local! {
    static SEAM: RefCell<Option<Seam>> = const { RefCell::new(None) };
}

/// Puts `seam` in place of the real launcher and detection on this thread (the window's); `None` gives the real ones back. What was in place is returned.
pub fn set_seam(seam: Option<Seam>) -> Option<Seam> {
    SEAM.with(|s| std::mem::replace(&mut *s.borrow_mut(), seam))
}

/// The seams a scene run takes from the environment: where launches are recorded, and the editors that count as installed.
struct EnvSeam {
    log: Option<PathBuf>,
    apps: Option<Vec<Found>>,
}

fn env_seam(host: &dyn ShellHost) -> &'static EnvSeam {
    static ENV: OnceLock<EnvSeam> = OnceLock::new();
    ENV.get_or_init(|| {
        let log = host.seam("RUNDR_TEST_OPEN_IN_LOG").filter(|p| !p.is_empty()).map(PathBuf::from);
        let apps = host.seam("RUNDR_TEST_OPEN_IN_APPS").map(|list| fixed(list.split(',').map(str::trim).filter(|id| !id.is_empty())));
        EnvSeam { log, apps }
    })
}

/// The editors with these ids as installed, each started by a program of its own name in `/usr/bin`: the fixed list of a scene or a test, in the table's order
/// (as a real detection finds them), so "the first editor found" is the same whatever order the ids were given in.
pub fn fixed<'a>(ids: impl IntoIterator<Item = &'a str>) -> Vec<Found> {
    let mut found: Vec<Found> = ids.into_iter().filter_map(app).map(|a| Found { id: a.id, how: How::Program(PathBuf::from("/usr/bin").join(a.programs.first().copied().unwrap_or(a.id))) }).collect();
    found.sort_by_key(|f| APPS.iter().position(|a| a.id == f.id));
    found
}

/// The editors that are installed: what [`detect`] found (nothing before it has), or the seam's list.
pub fn installed(host: &dyn ShellHost) -> Vec<Found> {
    if let Some(found) = SEAM.with(|s| s.borrow().as_ref().and_then(|s| s.installed.clone())) {
        return found;
    }
    if let Some(apps) = &env_seam(host).apps {
        return apps.clone();
    }
    FOUND.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// What a launch runs and what it is called in a message about it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Launch {
    pub program: String,
    pub args: Vec<String>,
    /// "VS Code", "Custom command", "Finder": what a failure names.
    pub name: String,
}

/// Starts `launch`, through the seam. Where it fails the reason is returned, with no "(os error 2)" in it. A scene run and this crate's tests never start a
/// program of their own accord: with no seam and no log, the launch is dropped.
pub fn launch(host: &dyn ShellHost, launch: &Launch) -> Result<(), String> {
    if let Some(launcher) = SEAM.with(|s| s.borrow().as_ref().and_then(|s| s.launcher.clone())) {
        return launcher.spawn(&launch.program, &launch.args);
    }
    if let Some(log) = &env_seam(host).log {
        return Recorder(log.clone()).spawn(&launch.program, &launch.args);
    }
    if host.seams_allowed() {
        return Ok(());
    }
    System.spawn(&launch.program, &launch.args)
}

/// An error's words without the `(os error N)` the system adds.
pub fn plain_error(raw: &str) -> String {
    match raw.rsplit_once(" (os error ") {
        Some((head, tail)) if tail.ends_with(')') && tail[..tail.len() - 1].bytes().all(|b| b.is_ascii_digit()) => head.to_owned(),
        _ => raw.trim().to_owned(),
    }
}

// ---- what to open, and with what ---------------------------------------------------------------------------------------------------------------

/// What is opened.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Folder(String),
    File { path: String, line: Option<u32> },
}

impl Target {
    pub fn path(&self) -> &str {
        match self {
            Target::Folder(path) | Target::File { path, .. } => path,
        }
    }

    pub fn line(&self) -> Option<u32> {
        match self {
            Target::File { line, .. } => line.filter(|l| *l > 0),
            Target::Folder(_) => None,
        }
    }
}

/// What the person chose to open it with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// An editor of [`APPS`] by its id.
    App(&'static str),
    /// The command of `open_in_custom`.
    Custom,
    /// The file manager.
    Files,
}

/// The setting's word for "the first editor found".
pub const AUTO: &str = "auto";
/// The setting's word for the person's own command.
pub const CUSTOM: &str = "custom";

/// What `open_in` and `open_in_custom` come to for the editors that are installed: a command of the person's that parses, an editor that is installed, else the
/// first editor that is, else the file manager (nothing to open a file with was found, and none was set).
pub fn preferred(setting: &str, custom: &str, installed: &[Found]) -> Choice {
    if setting == CUSTOM && parse_custom(custom).is_ok() {
        return Choice::Custom;
    }
    let editor = |id: &str| installed.iter().find(|f| f.id == id).and_then(|f| app(f.id));
    editor(setting).or_else(|| installed.iter().find_map(|f| app(f.id))).map_or(Choice::Files, |a| Choice::App(a.id))
}

/// What the row of `choice` is called.
pub fn name_of(choice: Choice, platform: Platform) -> String {
    match choice {
        Choice::App(id) => app(id).map_or(id, |a| a.label).to_owned(),
        Choice::Custom => "Custom command".to_owned(),
        Choice::Files => {
            let name = platform.file_manager();
            let mut chars = name.chars();
            chars.next().map(|c| c.to_uppercase().chain(chars).collect()).unwrap_or_default()
        }
    }
}

/// A path as one argument that is never read as an option: one that starts with `-` is made a `./` path.
fn anchored(path: &str) -> String {
    if path.starts_with('-') { format!("./{path}") } else { path.to_owned() }
}

/// The program and arguments that open `target` with the editor `app` started as `how`. The `--` form is OpenCode's for every command; a line needs the
/// editor's own (`--goto path:line`, `path:line`).
pub fn editor_argv(app: &App, how: &How, target: &Target) -> (String, Vec<String>) {
    let path = target.path();
    let strings = |words: &[&str]| words.iter().map(|w| (*w).to_owned()).collect::<Vec<_>>();
    match how {
        How::Bundle(bundle) => ("/usr/bin/open".to_owned(), strings(&["-b", bundle, "--", path])),
        How::Program(program) => {
            let program = program.to_string_lossy().into_owned();
            match (target.line(), app.line) {
                (Some(line), LineForm::Goto) => (program, vec!["--goto".to_owned(), format!("{}:{line}", anchored(path))]),
                (Some(line), LineForm::Suffix) => (program, vec![format!("{}:{line}", anchored(path))]),
                _ => (program, strings(&["--", path])),
            }
        }
    }
}

/// The program and arguments that show `target` in the file manager: a folder is opened (a file's folder, for a file), as OpenCode's reveal does with
/// `xdg-open`; macOS and Windows select it in its folder.
pub fn file_manager_argv(platform: Platform, target: &Target) -> (String, Vec<String>) {
    let path = target.path();
    match platform {
        Platform::Mac => ("/usr/bin/open".to_owned(), vec!["-R".to_owned(), "--".to_owned(), path.to_owned()]),
        Platform::Windows => ("explorer.exe".to_owned(), vec![match target {
            Target::File { .. } => format!("/select,{path}"),
            Target::Folder(_) => path.to_owned(),
        }]),
        Platform::Linux => {
            let folder = match target {
                Target::Folder(path) => path.as_str(),
                Target::File { path, .. } => Path::new(path).parent().and_then(Path::to_str).filter(|p| !p.is_empty()).unwrap_or("."),
            };
            ("xdg-open".to_owned(), vec![anchored(folder)])
        }
    }
}

/// Why a command of the person's cannot be run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CustomError {
    Empty,
    NoPath,
    OpenQuote,
    ProgramIsPlaceholder,
}

impl std::fmt::Display for CustomError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            CustomError::Empty => "Write the program, then {path} where the file or folder goes",
            CustomError::NoPath => "Put {path} where the file or folder goes, or nothing says what to open",
            CustomError::OpenQuote => "A quote is never closed",
            CustomError::ProgramIsPlaceholder => "The program is the first word, and it can't be {path} or {line}",
        })
    }
}

/// `template` as its words: split at blanks, a quoted piece (`"…"` or `'…'`) one word with its blanks and no quotes. No shell reads it: the words are
/// the program and its arguments as they are.
pub fn words(template: &str) -> Result<Vec<String>, CustomError> {
    let mut out: Vec<String> = Vec::new();
    let mut word = String::new();
    let mut has_word = false;
    let mut quote: Option<char> = None;
    for c in template.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '"' | '\'') => {
                quote = Some(c);
                has_word = true;
            }
            (None, c) if c.is_whitespace() => {
                if has_word {
                    out.push(std::mem::take(&mut word));
                    has_word = false;
                }
            }
            (None, c) => {
                word.push(c);
                has_word = true;
            }
        }
    }
    if quote.is_some() {
        return Err(CustomError::OpenQuote);
    }
    if has_word {
        out.push(word);
    }
    Ok(out)
}

/// The words of a command of the person's, if it can be run: a program, and `{path}` in an argument.
pub fn parse_custom(template: &str) -> Result<Vec<String>, CustomError> {
    let words = words(template)?;
    let Some(program) = words.first() else { return Err(CustomError::Empty) };
    if program.contains("{path}") || program.contains("{line}") {
        return Err(CustomError::ProgramIsPlaceholder);
    }
    if !words[1..].iter().any(|w| w.contains("{path}")) {
        return Err(CustomError::NoPath);
    }
    Ok(words)
}

/// The program and arguments of a command of the person's for `target`: `{path}` is the path and `{line}` the line (1 where none is known), put into the words,
/// so the path is as many arguments as the words it is in, whatever it holds.
pub fn custom_argv(template: &str, target: &Target) -> Result<(String, Vec<String>), CustomError> {
    let words = parse_custom(template)?;
    let path = anchored(target.path());
    let line = target.line().unwrap_or(1).to_string();
    let mut words = words.into_iter().map(|w| w.replace("{path}", &path).replace("{line}", &line));
    let program = words.next().ok_or(CustomError::Empty)?;
    Ok((program, words.collect()))
}

/// What `choice` runs to open `target`.
pub fn plan(choice: Choice, target: &Target, installed: &[Found], custom: &str, platform: Platform) -> Result<Launch, String> {
    let name = name_of(choice, platform);
    let (program, args) = match choice {
        Choice::Files => file_manager_argv(platform, target),
        Choice::Custom => custom_argv(custom, target).map_err(|e| e.to_string())?,
        Choice::App(id) => {
            let app = app(id).ok_or_else(|| format!("No editor {id:?}"))?;
            let found = installed.iter().find(|f| f.id == id).ok_or_else(|| format!("{} isn't installed", app.label))?;
            editor_argv(app, &found.how, target)
        }
    };
    Ok(Launch { program, args, name })
}
