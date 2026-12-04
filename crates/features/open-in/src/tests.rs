//! Open in without a window: what is installed (per platform), the arguments each editor needs, a command of the person's own, and the one real launcher.

use super::*;
use rundr_testkit::tmp::Tmp;

/// The window of these tests: seams are allowed (they are this crate's own tests), none is set in the environment and a toast is dropped.
struct Quiet;

impl Background for Quiet {
    fn background(&self, _: &str, work: Box<dyn FnOnce() + Send>) {
        work();
    }
}

impl ShellHost for Quiet {
    fn toast(&mut self, _: &str, _: &str, _: bool) {}

    fn seam(&self, _: &str) -> Option<String> {
        None
    }

    fn seams_allowed(&self) -> bool {
        true
    }

    fn dark(&self) -> bool {
        true
    }
}

fn ids(found: &[Found]) -> Vec<&str> {
    found.iter().map(|f| f.id).collect()
}

/// A `PATH` that holds these programs, each in `/bin/<name>`.
fn path_with<'a>(names: &'a [&'a str]) -> impl Fn(&str) -> Option<PathBuf> + 'a {
    move |name| names.contains(&name).then(|| PathBuf::from("/bin").join(name))
}

fn file(path: &str, line: Option<u32>) -> Target {
    Target::File { path: path.to_owned(), line }
}

fn folder(path: &str) -> Target {
    Target::Folder(path.to_owned())
}

fn app_of(id: &str) -> &'static App {
    app(id).unwrap()
}

fn code() -> How {
    How::Program(PathBuf::from("/usr/bin/code"))
}

fn words_of(args: &[&str]) -> Vec<String> {
    args.iter().map(|a| (*a).to_owned()).collect()
}

// ---- what is installed ------------------------------------------------------------------------------------------------------------------------

#[test]
fn linux_lists_opencodes_four_editors_in_its_order_and_finds_each_by_the_programs_on_path() {
    assert_eq!(apps(Platform::Linux).map(|a| a.id).collect::<Vec<_>>(), ["vscode", "cursor", "zed", "sublime-text"]);
    let found = detect_with(Platform::Linux, &path_with(&["subl", "code", "zed"]), &[]);
    assert_eq!(ids(&found), ["vscode", "zed", "sublime-text"], "in the list's order, not the order they were found in");
    assert_eq!(found[0].how, How::Program(PathBuf::from("/bin/code")), "started by the program that was found, by its whole path");
    // The names the same editor goes by: Zed is `zeditor` where it is packaged by a distribution, Sublime Text `sublime_text`.
    let alias = detect_with(Platform::Linux, &path_with(&["zeditor", "sublime_text"]), &[]);
    assert_eq!(ids(&alias), ["zed", "sublime-text"]);
    assert!(detect_with(Platform::Linux, &path_with(&[]), &[]).is_empty(), "nothing on PATH, nothing installed");
}

#[test]
fn a_macos_bundle_is_the_way_in_only_where_no_program_is_on_path_and_only_on_macos() {
    let bundles = ["com.microsoft.VSCode".to_owned(), "dev.zed.Zed".to_owned(), "com.apple.dt.Xcode".to_owned(), "com.macromates.TextMate".to_owned()];
    let found = detect_with(Platform::Mac, &path_with(&["zed"]), &bundles);
    assert_eq!(ids(&found), ["vscode", "zed", "textmate", "xcode"], "OpenCode's macOS order");
    assert_eq!(found[0].how, How::Bundle("com.microsoft.VSCode"));
    assert_eq!(found[1].how, How::Program(PathBuf::from("/bin/zed")), "a program on PATH wins over the bundle");
    assert!(detect_with(Platform::Linux, &path_with(&[]), &bundles).is_empty(), "bundles mean nothing on Linux");
    let mac: Vec<_> = apps(Platform::Mac).map(|a| a.id).collect();
    assert_eq!(mac, ["vscode", "cursor", "zed", "textmate", "antigravity", "xcode", "android-studio", "sublime-text"]);
}

#[test]
fn windows_has_the_editors_and_never_a_bundle() {
    assert_eq!(apps(Platform::Windows).map(|a| a.id).collect::<Vec<_>>(), ["vscode", "cursor", "zed", "sublime-text"]);
    assert_eq!(ids(&detect_with(Platform::Windows, &path_with(&["code"]), &["com.microsoft.VSCode".to_owned()])), ["vscode"]);
}

#[test]
fn a_program_is_the_first_runnable_file_in_the_first_folder_that_has_one() {
    let dirs = [PathBuf::from("/a"), PathBuf::from("/b"), PathBuf::from("/c")];
    let runnable = ["/b/code", "/c/code"];
    let runs = |p: &Path| runnable.contains(&p.to_str().unwrap());
    assert_eq!(which_in(&dirs, "code", &[""], &runs), Some(PathBuf::from("/b/code")));
    assert_eq!(which_in(&dirs, "zed", &[""], &runs), None);
    let windows = |p: &Path| p.to_str() == Some("/c/code.cmd");
    assert_eq!(which_in(&dirs, "code", &["", ".exe", ".cmd"], &windows), Some(PathBuf::from("/c/code.cmd")), "a suffix is tried in each folder");
}

// ---- the arguments ------------------------------------------------------------------------------------------------------------------------------

#[test]
fn a_folder_and_a_file_open_as_opencodes_app_dash_dash_path_and_a_line_as_each_editor_takes_it() {
    let vscode = app_of("vscode");
    assert_eq!(editor_argv(vscode, &code(), &folder("/work/rundr")), ("/usr/bin/code".to_owned(), words_of(&["--", "/work/rundr"])));
    assert_eq!(editor_argv(vscode, &code(), &file("/work/rundr/a.rs", None)), ("/usr/bin/code".to_owned(), words_of(&["--", "/work/rundr/a.rs"])));
    assert_eq!(editor_argv(vscode, &code(), &file("/work/rundr/a.rs", Some(42))).1, words_of(&["--goto", "/work/rundr/a.rs:42"]));
    assert_eq!(editor_argv(app_of("cursor"), &How::Program("/opt/cursor".into()), &file("/w/a.rs", Some(7))), ("/opt/cursor".to_owned(), words_of(&["--goto", "/w/a.rs:7"])));
    assert_eq!(editor_argv(app_of("zed"), &How::Program("/usr/bin/zed".into()), &file("/w/a.rs", Some(7))).1, words_of(&["/w/a.rs:7"]));
    assert_eq!(editor_argv(app_of("sublime-text"), &How::Program("/usr/bin/subl".into()), &file("/w/a.rs", Some(7))).1, words_of(&["/w/a.rs:7"]));
    // A line that is 0 is no line, and a folder has none.
    assert_eq!(editor_argv(app_of("zed"), &How::Program("/usr/bin/zed".into()), &file("/w/a.rs", Some(0))).1, words_of(&["--", "/w/a.rs"]));
    assert_eq!(editor_argv(app_of("zed"), &How::Program("/usr/bin/zed".into()), &Target::Folder("/w".into())).1, words_of(&["--", "/w"]));
}

#[test]
fn an_app_that_cannot_be_told_a_line_opens_the_file() {
    let xcode = app_of("xcode");
    assert_eq!(editor_argv(xcode, &How::Bundle("com.apple.dt.Xcode"), &file("/w/a.swift", Some(9))), ("/usr/bin/open".to_owned(), words_of(&["-b", "com.apple.dt.Xcode", "--", "/w/a.swift"])));
}

#[test]
fn a_path_with_spaces_quotes_and_shell_characters_is_one_argument_whatever_is_in_it() {
    let path = "/work/my project/it's a \"file\"; rm -rf $HOME `x` $(y).rs";
    let (_, args) = editor_argv(app_of("vscode"), &code(), &file(path, None));
    assert_eq!(args, vec!["--".to_owned(), path.to_owned()]);
    let (_, args) = editor_argv(app_of("vscode"), &code(), &file(path, Some(3)));
    assert_eq!(args, vec!["--goto".to_owned(), format!("{path}:3")]);
    let (_, args) = editor_argv(app_of("zed"), &How::Program("/usr/bin/zed".into()), &file(path, Some(3)));
    assert_eq!(args, vec![format!("{path}:3")]);
    let (program, args) = file_manager_argv(Platform::Linux, &file(path, None));
    assert_eq!((program.as_str(), args), ("xdg-open", vec!["/work/my project".to_owned()]));
}

#[test]
fn a_path_that_starts_with_a_dash_can_never_be_read_as_an_option() {
    // After `--` it is a path to every program that takes `--`; where a line makes the program take the path in one word it is made a `./` path.
    let plain = editor_argv(app_of("vscode"), &code(), &file("-n.rs", None)).1;
    assert_eq!(plain, words_of(&["--", "-n.rs"]));
    assert_eq!(editor_argv(app_of("vscode"), &code(), &file("-n.rs", Some(5))).1, words_of(&["--goto", "./-n.rs:5"]));
    assert_eq!(editor_argv(app_of("zed"), &How::Program("/usr/bin/zed".into()), &file("--new", Some(5))).1, words_of(&["./--new:5"]));
    assert_eq!(file_manager_argv(Platform::Linux, &folder("-x")).1, words_of(&["./-x"]));
    let (_, args) = custom_argv("ed {path}", &file("-rf", None)).unwrap();
    assert_eq!(args, words_of(&["./-rf"]), "and so is a path in a command of the person's own");
}

#[test]
fn the_file_manager_opens_the_folder_on_linux_and_selects_the_item_on_macos_and_windows() {
    assert_eq!(file_manager_argv(Platform::Linux, &folder("/work/rundr")), ("xdg-open".to_owned(), words_of(&["/work/rundr"])));
    assert_eq!(file_manager_argv(Platform::Linux, &file("/work/rundr/src/a.rs", Some(3))).1, words_of(&["/work/rundr/src"]), "a file's folder: xdg-open cannot select");
    assert_eq!(file_manager_argv(Platform::Mac, &file("/w/a.rs", None)), ("/usr/bin/open".to_owned(), words_of(&["-R", "--", "/w/a.rs"])));
    assert_eq!(file_manager_argv(Platform::Windows, &file("C:\\w\\a.rs", None)), ("explorer.exe".to_owned(), words_of(&["/select,C:\\w\\a.rs"])));
    assert_eq!(file_manager_argv(Platform::Windows, &folder("C:\\w")).1, words_of(&["C:\\w"]));
}

// ---- the person's own command -----------------------------------------------------------------------------------------------------------------

#[test]
fn a_command_is_split_at_blanks_before_anything_is_put_in_so_a_path_with_blanks_is_still_one_argument() {
    let (program, args) = custom_argv("my-editor --open {path}:{line} --reuse", &file("/w/my dir/a b.rs", Some(12))).unwrap();
    assert_eq!(program, "my-editor");
    assert_eq!(args, words_of(&["--open", "/w/my dir/a b.rs:12", "--reuse"]));
    // A folder or a file with no line gets line 1.
    assert_eq!(custom_argv("ed {path} +{line}", &folder("/w")).unwrap().1, words_of(&["/w", "+1"]));
    assert_eq!(custom_argv("  ed\t{path}  ", &file("/w/a", None)).unwrap(), ("ed".to_owned(), words_of(&["/w/a"])));
}

#[test]
fn quotes_group_words_and_nothing_else_is_interpreted_there_is_no_shell() {
    assert_eq!(words(r#"/opt/My Editor/ed "--title=a b" 'c d' {path}"#).unwrap(), ["/opt/My", "Editor/ed", "--title=a b", "c d", "{path}"]);
    assert_eq!(words(r#""/opt/My Editor/ed" {path}"#).unwrap(), ["/opt/My Editor/ed", "{path}"]);
    assert_eq!(words("a '' b").unwrap(), ["a", "", "b"], "an empty quoted word is a word");
    let (program, args) = custom_argv("ed $HOME `x` $(y) ; | & > {path}", &file("/w/a", None)).unwrap();
    assert_eq!((program.as_str(), args), ("ed", words_of(&["$HOME", "`x`", "$(y)", ";", "|", "&", ">", "/w/a"])));
}

#[test]
fn a_command_that_cannot_run_says_why() {
    assert_eq!(parse_custom("").unwrap_err(), CustomError::Empty);
    assert_eq!(parse_custom("   ").unwrap_err(), CustomError::Empty);
    assert_eq!(parse_custom("zed --new").unwrap_err(), CustomError::NoPath);
    assert_eq!(parse_custom("zed {line}").unwrap_err(), CustomError::NoPath);
    assert_eq!(parse_custom("{path} zed").unwrap_err(), CustomError::ProgramIsPlaceholder);
    assert_eq!(parse_custom("ed \"{path}").unwrap_err(), CustomError::OpenQuote);
    assert!(parse_custom("zed {path}").is_ok());
    for error in [CustomError::Empty, CustomError::NoPath, CustomError::OpenQuote, CustomError::ProgramIsPlaceholder] {
        assert!(!error.to_string().is_empty() && error.to_string().chars().next().is_some_and(char::is_uppercase), "{error}");
    }
}

// ---- what is chosen ----------------------------------------------------------------------------------------------------------------------------

#[test]
fn auto_is_the_first_editor_found_a_named_one_that_is_installed_is_that_one_and_one_that_is_not_falls_back() {
    let found = fixed(["cursor", "zed"]);
    assert_eq!(preferred(AUTO, "", &found), Choice::App("cursor"));
    assert_eq!(preferred("zed", "", &found), Choice::App("zed"));
    assert_eq!(preferred("vscode", "", &found), Choice::App("cursor"), "not installed (any more): the first one found");
    assert_eq!(preferred("nonsense", "", &found), Choice::App("cursor"));
    assert_eq!(preferred(AUTO, "", &[]), Choice::Files, "nothing found: the file manager");
    assert_eq!(preferred(CUSTOM, "my-ed {path}", &found), Choice::Custom);
    assert_eq!(preferred(CUSTOM, "my-ed", &found), Choice::App("cursor"), "a command that cannot run is not chosen");
    assert_eq!(preferred(CUSTOM, "my-ed {path}", &[]), Choice::Custom, "it needs no editor to be found");
}

#[test]
fn a_plan_names_the_program_it_found_and_refuses_an_editor_that_is_not_installed() {
    let found = vec![Found { id: "vscode", how: How::Program("/opt/vscode/bin/code".into()) }];
    let launch = plan(Choice::App("vscode"), &file("/w/a.rs", Some(4)), &found, "", Platform::Linux).unwrap();
    assert_eq!((launch.program.as_str(), launch.args, launch.name.as_str()), ("/opt/vscode/bin/code", words_of(&["--goto", "/w/a.rs:4"]), "VS Code"));
    assert_eq!(plan(Choice::App("zed"), &file("/w/a.rs", None), &found, "", Platform::Linux).unwrap_err(), "Zed isn't installed");
    let files = plan(Choice::Files, &folder("/w"), &found, "", Platform::Linux).unwrap();
    assert_eq!((files.program.as_str(), files.name.as_str()), ("xdg-open", "File manager"));
    assert_eq!(plan(Choice::Custom, &folder("/w"), &found, "x", Platform::Linux).unwrap_err(), CustomError::NoPath.to_string());
    assert_eq!(name_of(Choice::Files, Platform::Mac), "Finder");
}

#[test]
fn an_error_loses_the_os_error_number_and_nothing_else() {
    assert_eq!(plain_error("No such file or directory (os error 2)"), "No such file or directory");
    assert_eq!(plain_error("Permission denied (os error 13)"), "Permission denied");
    assert_eq!(plain_error("the (os error) kind"), "the (os error) kind");
}

// ---- the one real launcher ---------------------------------------------------------------------------------------------------------------------

/// A program called `name` that writes each argument it was started with on a line of a file (what an editor is, to this test), made in a folder of the test's own.
#[cfg(unix)]
fn recorder(dir: &Path, name: &str) -> (PathBuf, PathBuf) {
    use std::os::unix::fs::PermissionsExt;
    let (program, log) = (dir.join(name), dir.join("argv.txt"));
    std::fs::write(&program, format!("#!/bin/sh\nfor a in \"$@\"; do printf '%s\\n' \"$a\" >> '{}'; done\n: > '{}.done'\n", log.display(), log.display())).unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    (program, log)
}

/// The end of the whole chain, with the one real launcher: a fake `code` is the only program in the folder searched; it is found as an installed editor, a plan for
/// a file at a line names it by its whole path, and the launcher starts it. It writes what it got: the arguments, one each, whatever is in them. (`launch` itself
/// drops launches in a test; the launcher it would use is `System`, which is started here.)
#[cfg(unix)]
#[test]
fn the_real_launcher_starts_the_editor_that_was_found_with_exactly_the_arguments_and_through_no_shell() {
    let tmp = Tmp::new("open-in-system");
    let (program, log) = recorder(&tmp, "code");
    let which = |name: &str| which_in(&[tmp.path().to_path_buf()], name, &[""], &|p| runs(p));
    let found = detect_with(Platform::Linux, &which, &[]);
    assert_eq!(found, [Found { id: "vscode", how: How::Program(program.clone()) }]);
    let hostile = format!("{}/my dir/it's; touch pwned $(touch pwned) `touch pwned`.rs", tmp.display());
    let launch = plan(Choice::App("vscode"), &file(&hostile, Some(3)), &found, "", Platform::Linux).unwrap();
    System.spawn(&launch.program, &launch.args).unwrap();
    let done = PathBuf::from(format!("{}.done", log.display()));
    for _ in 0..200 {
        if done.exists() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(25));
    }
    let seen = std::fs::read_to_string(&log).expect("the program ran");
    assert_eq!(seen.lines().collect::<Vec<_>>(), ["--goto".to_owned(), format!("{hostile}:3")], "each argument arrived whole");
    assert!(!tmp.join("pwned").exists() && !Path::new("pwned").exists(), "nothing was run by a shell");
}

#[cfg(unix)]
#[test]
fn a_program_that_cannot_be_started_is_an_error_with_the_reason_and_nothing_is_left_running() {
    let tmp = Tmp::new("open-in-gone");
    let gone = tmp.join("no-such-editor");
    let why = System.spawn(&gone.to_string_lossy(), &[]).unwrap_err();
    assert_eq!(why, "No such file or directory");
    let plain = tmp.join("plain");
    std::fs::write(&plain, "not a program").unwrap();
    let why = System.spawn(&plain.to_string_lossy(), &[]).unwrap_err();
    assert_eq!(why, "Permission denied");
}

#[test]
fn a_launch_in_a_test_without_a_seam_starts_nothing_and_the_seam_receives_the_launch_whole() {
    type Launches = std::rc::Rc<std::cell::RefCell<Vec<(String, Vec<String>)>>>;
    struct Rec(Launches);
    impl Launcher for Rec {
        fn spawn(&self, program: &str, args: &[String]) -> Result<(), String> {
            self.0.borrow_mut().push((program.to_owned(), args.to_vec()));
            Ok(())
        }
    }
    let launch_of = |program: &str| Launch { program: program.to_owned(), args: words_of(&["a b", "c"]), name: "x".to_owned() };
    set_seam(None);
    assert_eq!(launch(&Quiet, &launch_of("/definitely/not/a/program")), Ok(()), "dropped: the real launcher would have failed");
    let seen = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    set_seam(Some(Seam { launcher: Some(std::rc::Rc::new(Rec(seen.clone()))), installed: Some(fixed(["zed"])) }));
    launch(&Quiet, &launch_of("/usr/bin/zed")).unwrap();
    let installed_now = installed(&Quiet);
    set_seam(None);
    assert_eq!(*seen.borrow(), [("/usr/bin/zed".to_owned(), words_of(&["a b", "c"]))]);
    assert_eq!(ids(&installed_now), ["zed"]);
}

#[test]
fn the_question_for_a_path_outside_the_folder_names_it_and_its_open_runs_the_command_with_that_exact_path() {
    let (detail, args) = menu::outside_question(Path::new("/etc/hosts"), false, Some(3));
    assert!(detail.contains("/etc/hosts") && detail.contains("outside"), "{detail}");
    assert_eq!(args, serde_json::json!({ "path": "/etc/hosts", "dir": false, "line": 3 }));
}
