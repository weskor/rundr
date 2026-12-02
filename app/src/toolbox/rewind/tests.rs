use crate::settings;
use crate::state::{Host, Rundr};
use rune::{AppSpec, Env, Runtime, Tx};

fn no_state() -> Rundr {
    unreachable!("the window under test is given its state")
}

/// The scene drawn at 1280 by 800 with the app's own poll, over a folder of its own for what the window writes.
fn window(scene: &str, name: &str) -> (Runtime<Rundr>, crate::tmp::Tmp) {
    let home = crate::tmp::Tmp::new(&format!("rewind-{name}"));
    settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home.to_path_buf()));
    let app = rune::App::new(AppSpec::new("test", (1.0, 1.0), no_state, crate::views::view));
    let mut s = Rundr::new(Host { handle: app.handle() });
    let (_, build) = crate::scenes::SCENES.iter().find(|(n, _)| *n == scene).unwrap_or_else(|| panic!("no scene {scene:?}"));
    build(&mut s);
    let text = rune::text::TextSystem::new(rune_theme_opencode::FONTS, rune_theme_opencode::FAMILIES);
    let mut rt = Runtime::with_text(s, crate::views::view, (1280.0, 800.0), Env::new(true, 1.0), text);
    rt.poll = Some(crate::poll);
    for _ in 0..4 {
        rt.frame(1.0 / 60.0);
    }
    (rt, home)
}

fn frames(rt: &mut Runtime<Rundr>, n: usize) {
    rt.invalidate();
    for _ in 0..n {
        rt.frame(1.0 / 60.0);
    }
}

/// Something moves: the palette opens (a scrim fades, a surface scales in).
fn open_palette(rt: &mut Runtime<Rundr>) {
    rt.update(|s, tx: &mut Tx| s.run("app.palette", serde_json::Value::Null, tx));
    frames(rt, 12);
}

#[test]
fn with_the_setting_off_nothing_is_attached_recorded_or_held() {
    let (mut rt, _home) = window("split", "off");
    assert!(!rt.state.settings.dev_rewind, "off by default");
    open_palette(&mut rt);
    frames(&mut rt, 30);
    assert!(rt.rewind().is_none(), "no recorder is attached to the window");
    assert!(!rt.state.toolbox.rewind.is_on());
    assert_eq!(rt.state.toolbox.rewind.frames(), 0);
    // The command says why it did nothing.
    rt.update(|s, tx: &mut Tx| s.run("app.rewind", serde_json::Value::Null, tx));
    frames(&mut rt, 2);
    assert!(rt.state.toast_titles().contains(&"Rewind is off".to_owned()), "{:?}", rt.state.toast_titles());
    assert!(!rt.state.toolbox.rewind.scrubbing());
}

#[test]
fn turned_on_it_records_and_turned_off_it_lets_go() {
    let (mut rt, _home) = window("split", "on");
    rt.update(|s, _| s.settings.dev_rewind = true);
    frames(&mut rt, 3);
    assert!(rt.rewind().is_some(), "the poll attached it");
    open_palette(&mut rt);
    assert!(rt.state.toolbox.rewind.frames() > 5, "{} frames", rt.state.toolbox.rewind.frames());
    rt.update(|s, _| s.settings.dev_rewind = false);
    frames(&mut rt, 3);
    assert!(rt.rewind().is_none() && !rt.state.toolbox.rewind.is_on());
}

#[test]
fn the_key_freezes_the_window_and_puts_the_scrubber_over_it_and_the_same_key_puts_it_away() {
    let (mut rt, _home) = window("split", "freeze");
    rt.update(|s, _| s.settings.dev_rewind = true);
    frames(&mut rt, 3);
    open_palette(&mut rt);
    let chord = rt.state.keymap.label_for("app.rewind").expect("a default key");
    assert!(chord.contains("Alt") || chord.contains('\u{2325}'), "{chord}");
    rt.update(|s, tx: &mut Tx| s.run("app.rewind", serde_json::Value::Null, tx));
    frames(&mut rt, 3);
    assert!(rt.state.toolbox.rewind.scrubbing());
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("rewind-bar")), "the scrubber's bar is over the window");
    assert!(rt.elements().iter().any(|e| e.key.as_deref() == Some("rewind-save")), "and Save beside Send");
    // Every key is the scrubber's: Escape puts it away and recording goes on.
    let esc = rune::KeyEvent { key: rune::Key::Escape, mods: rune::Mods::default() };
    assert_eq!(crate::toolbox::on_key(&mut rt.state, &esc, &mut Tx::default(), false), Some(true), "the scrubber takes every key");
    frames(&mut rt, 40);
    assert!(!rt.state.toolbox.rewind.scrubbing() && rt.state.toolbox.rewind.is_on());
    assert!(!rt.elements().iter().any(|e| e.key.as_deref() == Some("rewind-bar") && !e.exiting), "the scrubber is gone");
}

#[test]
fn a_saved_stretch_is_a_folder_of_geometry_and_names_with_no_text_of_the_terminals() {
    let (mut rt, home) = window("split", "save");
    rt.update(|s, _| s.settings.dev_rewind = true);
    frames(&mut rt, 3);
    open_palette(&mut rt);
    rt.update(|s, tx: &mut Tx| s.run("app.rewind", serde_json::Value::Null, tx));
    frames(&mut rt, 3);
    rt.update(|s, tx: &mut Tx| super::save(s, tx));
    frames(&mut rt, 2);
    let root = home.join("rewind");
    let dirs: Vec<_> = std::fs::read_dir(&root).expect("rewind/ is under rundr's folder").flatten().collect();
    assert_eq!(dirs.len(), 1);
    let dir = dirs[0].path();
    for file in ["summary.md", "trace.jsonl", "contact.png"] {
        assert!(dir.join(file).metadata().is_ok_and(|m| m.len() > 0), "{file}");
    }
    assert!(rt.state.toast_titles().contains(&"Rewind saved".to_owned()));
    // What the terminals of the scene show is not in it, nor is any pixel: the sheet is drawn from rectangles, the trace holds numbers and names.
    for file in ["summary.md", "trace.jsonl"] {
        let text = std::fs::read_to_string(dir.join(file)).unwrap();
        for shown in ["cargo test -p rundr", "Reading app/src/views/palette.rs", "Fix the failing palette test", "Compiling rundr"] {
            assert!(!text.contains(shown), "{file} has {shown:?}");
        }
    }
    let trace = std::fs::read_to_string(dir.join("trace.jsonl")).unwrap();
    assert!(trace.contains("\"nm\":\"palette") || trace.contains("palette"), "the names of the elements that moved are there");
    // The window was still frozen: Save does not close it.
    assert!(rt.state.toolbox.rewind.scrubbing());
}

#[test]
fn old_folders_are_pruned_beyond_the_keep_count_and_only_ours() {
    let dir = crate::tmp::Tmp::new("rewind-prune");
    for i in 0..(super::KEEP + 5) {
        std::fs::create_dir_all(dir.join(format!("{}", 1000 + i))).unwrap();
    }
    std::fs::create_dir_all(dir.join("notes-of-mine")).unwrap();
    super::prune(&dir);
    let mut left: Vec<String> = std::fs::read_dir(&dir).unwrap().flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    left.sort();
    assert_eq!(left.len(), super::KEEP + 1);
    assert!(left.contains(&"notes-of-mine".to_owned()), "a folder this module did not write is never removed");
    assert!(!left.contains(&"1000".to_owned()) && left.contains(&format!("{}", 1000 + super::KEEP + 4)), "the oldest go first");
}

#[test]
fn send_types_the_path_into_the_front_spaces_agent_without_enter_and_puts_the_scrubber_away() {
    let (mut rt, home) = window("split", "send");
    rt.update(|s, _| s.settings.dev_rewind = true);
    frames(&mut rt, 3);
    open_palette(&mut rt);
    rt.update(|s, tx: &mut Tx| s.run("app.rewind", serde_json::Value::Null, tx));
    frames(&mut rt, 3);
    let sent = rt.state.toolbox.rewind.scrub_mut().and_then(|s| s.sent()).expect("a stretch");
    // The scene's agent is between turns by its own report and shows an empty input line: a send is typed only there.
    rt.update(|s, _| {
        let space = s.model.active.clone().unwrap();
        let a = s.ask_agents(&space).into_iter().next().expect("the scene has an agent");
        crate::requests::send_support::reporting(s, &a.address, &a.name);
        crate::requests::send_support::show(s, &a.key, &a.address, crate::scenes::agent::SceneAgent::narrow(40));
    });
    rt.update(move |s, tx: &mut Tx| super::send(s, sent, tx));
    frames(&mut rt, 3);
    crate::requests::send_support::settle(&mut rt.state);
    assert!(!rt.state.toolbox.rewind.scrubbing());
    let space = rt.state.model.active.clone().unwrap();
    rt.state.pump_toasts(&mut Tx::default());
    let (_, bytes) = rt.state.tell.last(&space).cloned().unwrap_or_else(|| {
        let screen: Vec<String> = rt.state.terms.values().flat_map(|t| t.term.snapshot().lines.into_iter().map(|l| l.text).collect::<Vec<_>>()).collect();
        panic!("typed into the agent: toasts {:?}, asked {:?}, screens {screen:#?}", rt.state.toast_titles(), rt.state.sends.asked)
    });
    let text = String::from_utf8(bytes).unwrap().replace("\u{1b}[200~", "").replace("\u{1b}[201~", "");
    let folder = std::fs::read_dir(home.join("rewind")).unwrap().flatten().next().unwrap().path();
    assert!(text.contains(&folder.display().to_string()) && !text.contains('\n') && !text.ends_with('\r'), "the folder's path, one line, no Enter: {text:?}");
    rt.state.pump_toasts(&mut Tx::default());
    assert!(rt.state.toast_titles().iter().any(|t| t.starts_with("Typed into")), "{:?}", rt.state.toast_titles());
}

#[test]
fn send_with_no_agent_to_type_into_copies_the_path_and_says_so() {
    let (mut rt, _home) = window("files-tree", "send-none");
    rt.update(|s, _| s.settings.dev_rewind = true);
    frames(&mut rt, 3);
    open_palette(&mut rt);
    rt.update(|s, tx: &mut Tx| s.run("app.rewind", serde_json::Value::Null, tx));
    frames(&mut rt, 3);
    let sent = rt.state.toolbox.rewind.scrub_mut().and_then(|s| s.sent()).expect("a stretch");
    rt.update(move |s, tx: &mut Tx| super::send(s, sent, tx));
    frames(&mut rt, 3);
    let space = rt.state.model.active.clone().unwrap();
    assert!(rt.state.tell.last(&space).is_none(), "nothing typed");
    rt.state.pump_toasts(&mut Tx::default());
    let titles = rt.state.toast_titles();
    assert!(titles.iter().any(|t| t.contains("copied") || t.contains("Copied")), "{titles:?}");
}

#[test]
fn the_message_names_the_folder_and_what_is_in_it_on_one_plain_line() {
    let dir = crate::tmp::Tmp::new("rewind-message");
    let clip = crate::stories::tools::demo_clip();
    let bundle = clip.write_bundle(&dir.join("out"), 0..clip.len(), "x").unwrap();
    let text = super::message(&bundle);
    assert!(text.starts_with("[rundr] rewind") && text.contains(&bundle.dir().display().to_string()) && !text.contains('\n'), "{text}");
}
