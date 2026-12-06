//! A pose: a scene plus a short script of input, named `scene@label` (`split@header-hover`), so a state that only exists under the pointer or the keyboard (a hover wash, a
//! revealed control, a focus ring, an open menu with a row lit, a held button) is drawn, looked at and measured like a scene at rest.
//!
//! A pose is declared **beside the scenes of its area**: a feature lists its own in its `register` (`r.pose(Pose::new("scene", "label", &[Step::Hover("key")]))`), the window's areas
//! (shell, dialogs, settings, automations, terminal) in [`window`]. It belongs to the area of its scene. Every step names an element by its **key**, never by coordinates; the
//! script Rune replays (`--script`) is made from the steps here ([`Pose::script`]), so a pose never drifts from the layout.
//!
//! `rundr --pose scene@label` is `--scene scene --script FILE --at T [--keys]` ([`rewrite`]); the file is written to `$RUNDR_HOME/pose-script.json` (the headless runs of `scripts/look.sh` and
//! `scripts/census.sh` have a home of their own and remove it). `rundr --list-area AREA` lists a pose as `pose NAME`; `scripts/look.sh` renders it with the pointer drawn where the script left it,
//! and `scripts/census.sh` measures it like a scene, adding **`focus-unseen`**: a pose that leaves the keyboard on an element with nothing around it that changes (`--pose-blur` renders the same
//! pose with the window not in front, the focus ring gone, `--pose-nofocus` without the steps that move the keyboard; `scripts/census-focus.mjs` compares the renders within 4 pt of the element).

use crate::registry::Registry;

/// One input of a pose. A key is the key of an element (`Hover("header-p2")`); the pointer goes to its centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The pointer moves to the element and stays: its hover wash, its revealed controls, its tooltip.
    Hover(&'static str),
    /// Tab pressed `n` times from where the keyboard is (the window's start: nothing).
    Tab(u8),
    /// The keyboard on the element with this key, reached by `n` Tabs (the keyboard's own way: the ring is drawn as a key puts it there). The count is part of the declaration, and the run
    /// checks it: a render whose keyboard is not on the key fails (`scripts/pose-check.mjs`), so a change of the tab order is a failed pose, not a pose of another control.
    Focus(&'static str, u8),
    /// The primary button goes down on the element and stays down (the pressed state).
    Press(&'static str),
    /// A press and release on the element (opens a menu, a source picker, a dialog).
    Tap(&'static str),
    /// A key by name (`Down`, `Enter`, `Escape`, `Space` as `" "`), pressed once.
    Key(&'static str),
    /// A chord, `ctrl+shift+p`: modifiers joined by `+`, then the key.
    Chord(&'static str),
    /// Text typed into what has the keyboard.
    Type(&'static str),
    /// The primary button goes down on the first element, moves to the second and is let go there (a range of lines selected).
    Drag(&'static str, &'static str),
}

impl Pose {
    /// Whether the name is one the tools can carry in a file name and split again: a scene and a label of lower-case letters, digits and `-`.
    pub fn well_named(&self) -> bool {
        let ok = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-');
        ok(self.label) && !self.scene.is_empty() && self.scene.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
    }
}

/// How a pose is drawn: as declared, with the window not in front (the focus ring gone), or without the steps that move the keyboard (`focus-unseen` compares the render with these two).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Plain,
    Blur,
    NoFocus,
}

#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub scene: &'static str,
    pub label: &'static str,
    pub steps: &'static [Step],
}

/// Seconds between one step and the next; the pose is drawn this long after the last (a hover wash and a menu have finished moving).
const GAP: f64 = 0.4;
const SETTLE: f64 = 0.8;
/// How long (seconds, in the run's own time) a step waits for the element it names to be on screen.
const WAIT: f64 = 5.0;

impl Pose {
    pub const fn new(scene: &'static str, label: &'static str, steps: &'static [Step]) -> Pose {
        Pose { scene, label, steps }
    }

    /// `scene@label`.
    pub fn name(&self) -> String {
        format!("{}@{}", self.scene, self.label)
    }

    /// Whether a step moves or presses the pointer (the render draws it where the script left it).
    pub fn has_pointer(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::Hover(_) | Step::Press(_) | Step::Tap(_) | Step::Drag(..)))
    }

    /// Whether a step is a key (the render draws the keys).
    pub fn has_keys(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::Tab(_) | Step::Focus(..) | Step::Key(_) | Step::Chord(_) | Step::Type(_)))
    }

    /// Whether the pose is about the keyboard's focus: a `focus-unseen` count reads it.
    pub fn is_focus(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::Tab(_) | Step::Focus(..)))
    }

    /// The key the keyboard must be on when the pose is drawn (the last `Focus` step's), which the tools check against the tree.
    pub fn expects_focus(&self) -> Option<&'static str> {
        self.steps.iter().rev().find_map(|s| if let Step::Focus(key, _) = s { Some(*key) } else { None })
    }

    /// The keys of the `Hover`, `Tap` and `Press` steps: each must be in the tree the pose drew, or its input never landed (`scripts/pose-check.mjs`).
    pub fn expects_keys(&self) -> Vec<&'static str> {
        self.steps.iter().filter_map(|s| if let Step::Hover(k) | Step::Tap(k) | Step::Press(k) = s { Some(*k) } else { None }).collect()
    }

    /// The script Rune replays (`--script`), and the second at which the pose is drawn. [`Look::Blur`] ends it with the window not in front (no focus ring is drawn then); [`Look::NoFocus`] leaves
    /// out the steps that move the keyboard (Tab, a `Focus`, a key, a chord).
    pub fn script(&self, look: Look) -> (String, f64) {
        let mut events: Vec<String> = Vec::new();
        let mut t = GAP;
        // An element is waited for (`wait_s`, in the run's own time) so a slow machine, or a worker that builds the scene late, does not fail a pose.
        let key = |t: f64, kind: &str, k: &str| format!(r#"{{"t":{t:.2},"type":"{kind}","key":{},"wait_s":{WAIT}}}"#, json(k));
        for step in self.steps {
            if look == Look::NoFocus && matches!(step, Step::Tab(_) | Step::Focus(..) | Step::Key(_) | Step::Chord(_)) {
                continue;
            }
            match *step {
                Step::Hover(k) => events.push(key(t, "move", k)),
                Step::Tap(k) => events.push(key(t, "tap", k)),
                Step::Press(k) => events.push(key(t, "down", k)),
                Step::Tab(n) | Step::Focus(_, n) => {
                    for _ in 0..n {
                        events.push(format!(r#"{{"t":{t:.2},"type":"key","name":"Tab"}}"#));
                        t += 0.05;
                    }
                }
                Step::Key(name) => events.push(key_event(t, name)),
                Step::Chord(chord) => events.push(key_event(t, chord)),
                Step::Type(text) => events.push(format!(r#"{{"t":{t:.2},"type":"type","text":{}}}"#, json(text))),
                Step::Drag(from, to) => {
                    events.push(format!(r#"{{"t":{t:.2},"type":"drag","key":{},"wait_s":{WAIT},"to":{},"dur":0.3}}"#, json(from), json(to)));
                    t += 0.3;
                }
            }
            t += GAP;
        }
        let at = t + SETTLE - GAP;
        if look == Look::Blur {
            events.push(format!(r#"{{"t":{:.2},"focus":false}}"#, at - 0.3));
        }
        (format!("[{}]", events.join(",")), at)
    }
}

/// `ctrl+shift+p`, `Down`, `shift+Tab`: a key event with its modifiers as the booleans Rune's scripts take.
fn key_event(t: f64, chord: &str) -> String {
    let mut parts: Vec<&str> = chord.split('+').collect();
    let name = parts.pop().unwrap_or("");
    let mods: String = parts.iter().map(|m| format!(r#","{}":true"#, if *m == "super" { "logo" } else { m })).collect();
    format!(r#"{{"t":{t:.2},"type":"key","name":{}{mods}}}"#, json(name))
}

fn json(s: &str) -> String {
    serde_json::Value::from(s).to_string()
}

/// The arguments of a run with `--pose NAME` as Rune takes them: `--scene SCENE --script FILE --at T` in its place (and `--keys` for a pose that presses keys), the script written to
/// `$RUNDR_HOME/pose-script.json` (`home`), the `--at` of the run replaced by the pose's own. `--pose-blur` ends the script with the window not in front, `--pose-nofocus` leaves out the steps that move the keyboard. `Ok(None)` for a run without `--pose`.
pub fn rewrite(argv: &[String], poses: &[Pose]) -> Result<Option<Vec<String>>, String> {
    rewrite_in(argv, poses, std::env::var_os("RUNDR_HOME").map(std::path::PathBuf::from).as_deref())
}

/// [`rewrite`] with the folder the script is written in.
pub fn rewrite_in(argv: &[String], poses: &[Pose], home: Option<&std::path::Path>) -> Result<Option<Vec<String>>, String> {
    let Some(i) = argv.iter().position(|a| a == "--pose") else { return Ok(None) };
    let name = argv.get(i + 1).ok_or("--pose needs a name: --list-area has them (`pose NAME`)")?;
    let pose = poses.iter().find(|p| p.name() == *name).ok_or_else(|| format!("no pose {name:?}: --list-area AREA has them"))?;
    let home = home.ok_or("--pose writes its script in RUNDR_HOME: set it to a folder you own")?;
    let look = if argv.iter().any(|a| a == "--pose-blur") {
        Look::Blur
    } else if argv.iter().any(|a| a == "--pose-nofocus") {
        Look::NoFocus
    } else {
        Look::Plain
    };
    let (script, at) = pose.script(look);
    let file = home.join("pose-script.json");
    std::fs::write(&file, script).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    // What the render must show (`scripts/pose-check.mjs`): the keyboard on the key of a `Focus` step, and the keys the pointer steps name. Always written (a look that leaves steps out expects nothing), so a
    // run overwrites the one file it owns and deletes none.
    let expect = home.join("pose-expect.json");
    let (focus, keys) = if look == Look::Plain { (pose.expects_focus(), pose.expects_keys()) } else { (None, Vec::new()) };
    std::fs::write(&expect, serde_json::json!({ "focus": focus, "keys": keys }).to_string()).map_err(|e| format!("cannot write {}: {e}", expect.display()))?;
    let mut out: Vec<String> = Vec::new();
    let mut rest = argv.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--pose" => {
                rest.next();
                out.extend(["--scene".to_owned(), pose.scene.to_owned()]);
            }
            "--at" | "--script" => {
                rest.next();
            }
            "--pose-blur" | "--pose-nofocus" => {}
            _ => out.push(a.clone()),
        }
    }
    out.extend(["--script".to_owned(), file.display().to_string(), "--at".to_owned(), format!("{at:.2}")]);
    if pose.has_keys() {
        out.extend(["--keys".to_owned(), "bottom".to_owned()]);
    }
    Ok(Some(out))
}

/// The poses of the window's own areas (shell, dialogs, settings, automations, terminal): beside the tables of those areas (`areas.rs`), as a feature's are beside its scenes.
pub fn window<H, S>(r: &mut Registry<H, S>) {
    r.poses_from(WINDOW);
}

use Step::*;

/// The window's poses.
pub const WINDOW: &[Pose] = &[
    // shell: the sidebar's space row and agent row under the pointer and with the keyboard.
    Pose::new("names", "space-row-hover", &[Hover("space-sp3")]),
    Pose::new("names", "space-row-focus", &[Focus("space-sp3", 5)]),
    Pose::new("agents-open", "agent-row-hover", &[Hover("ag-t1")]),
    Pose::new("agents-open", "agent-row-focus", &[Focus("ag-t1", 11)]),
    Pose::new("agents-open", "agent-toggle-hover", &[Hover("ag-toggle-t1")]),
    // The pane header: its revealed group, in a narrow pane too, and its menu open with a row lit.
    Pose::new("split", "header-hover", &[Hover("header-p2")]),
    Pose::new("split-three", "header-hover-narrow", &[Hover("header-p2")]),
    Pose::new("split", "header-close-hover", &[Hover("header-p2"), Hover("close-p2")]),
    Pose::new("split", "pane-menu-row-lit", &[Hover("header-p2"), Tap("menu-p2"), Hover("popup-item-zoom")]),
    Pose::new("split", "pane-menu-keys", &[Hover("header-p2"), Tap("menu-p2"), Key("Down"), Key("Down")]),
    // The tabs.
    Pose::new("tabs-many", "tab-hover", &[Hover("t-tab3")]),
    Pose::new("tabs-many", "tab-focus", &[Focus("t-tab4", 15)]),
    Pose::new("tabs-many", "tabs-all-hover", &[Hover("tabs-all")]),
    // The titlebar's buttons and the sidebar's footer.
    Pose::new("split", "sidebar-toggle-hover", &[Hover("sidebar-toggle")]),
    Pose::new("split", "sidebar-toggle-focus", &[Focus("sidebar-toggle", 1)]),
    Pose::new("split", "new-tab-hover", &[Hover("new-tab")]),
    Pose::new("split", "new-tab-focus", &[Focus("new-tab", 12)]),
    Pose::new("split", "open-changes-hover", &[Hover("titlebar-changes")]),
    Pose::new("split", "open-changes-focus", &[Focus("titlebar-changes", 13)]),
    Pose::new("split", "open-files-hover", &[Hover("titlebar-files")]),
    Pose::new("split", "open-files-focus", &[Focus("titlebar-files", 14)]),
    Pose::new("split", "footer-settings-hover", &[Hover("footer-settings")]),
    Pose::new("split", "footer-board-focus", &[Focus("footer-board", 7)]),
    // The palette: a row lit by keys, another under the pointer.
    Pose::new("palette", "row-lit-by-keys", &[Key("Down"), Key("Down")]),
    Pose::new("palette", "row-under-pointer", &[Hover("palette-row-3")]),
    // A toast under the pointer, a tooltip with a keycap.
    Pose::new("toast", "toast-hover", &[Hover("toast-agent")]),
    Pose::new("toasts", "toast-dismiss-hover", &[Hover("toast-dismiss")]),
    Pose::new("split", "tooltip-with-keycap", &[Hover("sidebar-toggle")]),
    Pose::new("split", "tooltip-on-header-button", &[Hover("header-p2"), Hover("menu-p2")]),
    // The spaces menu: a row lit, a submenu open.
    Pose::new("spaces-menu", "menu-row-lit", &[Hover("popup-item-rename")]),
    Pose::new("spaces-menu", "submenu-open", &[Hover("popup-item-open-in")]),
    // A held and a queued strip's button.
    Pose::new("queue-strip", "held-strip-button-focus", &[Focus("held-show-queue-p2", 19)]),
    Pose::new("queue-strip", "held-strip-button-hover", &[Hover("held-show-queue-p2")]),
    Pose::new("queue-blocked", "queued-strip-button-focus", &[Focus("held-show-queue-p2", 19)]),
    // dialogs: a confirm as it opens (the focus must be on Cancel) and after one Tab; a field; a checkbox; a menu item.
    Pose::new("confirm", "opens", &[]),
    Pose::new("confirm", "after-tab", &[Tab(1)]),
    Pose::new("change-confirm", "opens", &[]),
    Pose::new("change-confirm", "after-tab", &[Tab(1)]),
    Pose::new("add-machine", "field-focus", &[Focus("input", 2)]),
    Pose::new("change-compose", "note-field-focus", &[Focus("input", 15)]),
    Pose::new("change-ask", "ask-field-focus", &[Focus("input", 1)]),
    Pose::new("change-send-review", "checkbox-focus", &[Focus("send-again-1", 2)]),
    // terminal: the paste and link confirmations.
    Pose::new("term-paste-controls", "opens", &[]),
    Pose::new("term-paste-controls", "after-tab", &[Tab(1)]),
    Pose::new("term-paste-controls", "checkbox-focus", &[Focus("paste-dont-ask", 2)]),
    Pose::new("term-link-text", "opens", &[]),
    Pose::new("term-link-text", "after-tab", &[Tab(1)]),
    // settings: a nav row, a switch, a stepper, a segmented control, a field, a theme card; the reset confirm.
    Pose::new("settings", "nav-row-hover", &[Hover("settings-nav-terminal")]),
    Pose::new("settings", "search-field-focus", &[Focus("input", 16)]),
    Pose::new("settings-notifications", "switch-focus", &[Focus("alert-checks_failed-notify", 25)]),
    Pose::new("settings-terminal", "stepper-focus", &[Focus("opacity-up", 22)]),
    Pose::new("settings-terminal", "stepper-hover", &[Hover("opacity-up")]),
    Pose::new("settings-terminal", "segmented-focus", &[Focus("segment1", 28)]),
    Pose::new("settings-appearance", "theme-card-hover", &[Hover("theme-amoled")]),
    Pose::new("settings-shortcuts-reset", "opens", &[]),
    Pose::new("settings-shortcuts-reset", "after-tab", &[Tab(1)]),
    // automations: a row's quick action, its menu, a destroying confirm.
    Pose::new("automations", "row-hover", &[Hover("auto-quick")]),
    Pose::new("automations", "detail-menu-open", &[Tap("auto-detail-more")]),
    Pose::new("automations", "pause-focus", &[Focus("auto-pause-resume", 40)]),
    Pose::new("automations", "edit-focus", &[Focus("auto-edit", 41)]),
    Pose::new("automations-delete", "opens", &[]),
    Pose::new("automations-delete", "after-tab", &[Tab(1)]),
    Pose::new("automations-forget", "opens", &[]),
    Pose::new("automations-forget", "after-tab", &[Tab(1)]),
    Pose::new("automations-discard", "opens", &[]),
    Pose::new("automations-discard", "after-tab", &[Tab(1)]),
];

#[cfg(test)]
mod tests {
    use super::*;

    const P: Pose = Pose::new("split", "header-hover", &[Hover("header-p2"), Focus("sidebar-toggle", 2)]);

    #[test]
    fn a_pose_is_its_scene_and_label_and_its_script_names_elements_by_key() {
        assert_eq!(P.name(), "split@header-hover");
        let (script, at) = P.script(Look::Plain);
        let v: serde_json::Value = serde_json::from_str(&script).unwrap();
        assert_eq!(v[0]["key"], "header-p2");
        assert_eq!(v.as_array().unwrap().len(), 3);
        assert!(at > v[2]["t"].as_f64().unwrap(), "the pose is drawn after its last input");
        assert!(P.has_pointer() && P.has_keys() && P.is_focus());
    }

    #[test]
    fn the_blurred_script_ends_with_the_window_not_in_front_and_nothing_else_differs() {
        let (plain, at) = P.script(Look::Plain);
        let (blurred, at_blurred) = P.script(Look::Blur);
        assert_eq!(at, at_blurred);
        let (a, b): (serde_json::Value, serde_json::Value) = (serde_json::from_str(&plain).unwrap(), serde_json::from_str(&blurred).unwrap());
        assert_eq!(&b.as_array().unwrap()[..a.as_array().unwrap().len()], &a.as_array().unwrap()[..]);
        assert_eq!(b.as_array().unwrap().last().unwrap()["focus"], false);
    }

    #[test]
    fn the_nofocus_script_leaves_out_what_moves_the_keyboard_and_keeps_the_pointer() {
        let (script, _) = P.script(Look::NoFocus);
        let v: serde_json::Value = serde_json::from_str(&script).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["type"], "move");
    }

    #[test]
    fn rewrite_replaces_pose_and_at_and_refuses_a_pose_that_is_not_listed() {
        let dir = std::env::temp_dir().join(format!("rundr-pose-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let argv: Vec<String> = ["--pose", "split@header-hover", "--at", "2", "--tree", "t.json"].map(String::from).to_vec();
        let out = rewrite_in(&argv, &[P], Some(&dir)).unwrap().unwrap();
        assert_eq!(&out[..2], ["--scene", "split"]);
        assert_eq!(out.iter().filter(|a| *a == "--at").count(), 1);
        assert!(out.contains(&"--keys".to_owned()) && out.contains(&"--tree".to_owned()));
        assert!(rewrite_in(&["--pose".to_owned(), "nope@x".to_owned()], &[P], Some(&dir)).is_err());
        assert!(rewrite_in(&argv, &[P], None).is_err());
        assert_eq!(rewrite_in(&["--scene".to_owned(), "x".to_owned()], &[P], None), Ok(None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// What the tools check a render against (`scripts/pose-check.mjs`) is written by every run into the folder the person named: the keys the pointer steps name, and the keyboard's place; a run that leaves
    /// steps out expects nothing of them. No file of the folder but the two it writes is touched.
    #[test]
    fn rewrite_writes_what_the_render_must_show_and_touches_no_other_file() {
        let dir = std::env::temp_dir().join(format!("rundr-pose-expect-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("notes.txt"), "mine").unwrap();
        let expect = |flag: &str| {
            let argv: Vec<String> = ["--pose", "split@header-hover", flag].map(String::from).to_vec();
            rewrite_in(&argv, &[P], Some(&dir)).unwrap().unwrap();
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(dir.join("pose-expect.json")).unwrap()).unwrap()
        };
        assert_eq!(expect("--theme"), serde_json::json!({ "focus": "sidebar-toggle", "keys": ["header-p2"] }));
        assert_eq!(expect("--pose-nofocus"), serde_json::json!({ "focus": null, "keys": [] }), "steps that are left out are not expected");
        assert_eq!(std::fs::read_to_string(dir.join("notes.txt")).unwrap(), "mine");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_window_pose_is_well_named_and_named_once() {
        let mut names: Vec<String> = WINDOW.iter().map(|p| p.name()).collect();
        assert!(WINDOW.iter().all(|p| p.well_named()), "a pose's scene and label are lower-case words joined by -");
        names.sort();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len(), "two poses have the same name");
    }

    #[test]
    fn a_chord_is_a_key_with_its_modifiers() {
        let v: serde_json::Value = serde_json::from_str(&key_event(0.5, "ctrl+shift+p")).unwrap();
        assert_eq!((v["name"].as_str(), v["ctrl"].as_bool(), v["shift"].as_bool()), (Some("p"), Some(true), Some(true)));
    }
}
