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
use rundr_shell::regions::Region;

/// One input of a pose. A key is the key of an element (`Hover("header-p2")`); the pointer goes to its centre.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The pointer moves to the element and stays: its hover wash, its revealed controls, its tooltip.
    Hover(&'static str),
    /// Tab pressed `n` times from where the keyboard is (the window's start: nothing).
    Tab(u8),
    /// The keyboard on the element with this key, reached by Tab (the keyboard's own way: the ring is drawn as a key puts it there). The count is **not** declared: the runner presses Tab until the key has
    /// the keyboard, up to [`TAB_CAP`] (`scripts/pose-tabs.sh`, which reads the trees `rundr --pose NAME --pose-probe` writes after each Tab), and fails if it never does, so a change of the tab order moves a pose
    /// and never breaks it. How many it took (counted from where the earlier steps left the keyboard, from the region a `Region` step entered) is what the census holds to at most [`FAR`]: `pose-far-stops`.
    Focus(&'static str),
    /// Where the keyboard must be when the pose is drawn, after the keys before it (a `Focus` and an arrow: the roving group's next row; F6: the region's stop). No input: the run fails when the tree says another place
    /// (`scripts/pose-check.mjs`), so a pose of the arrows cannot quietly draw the wrong row.
    Expect(&'static str),
    /// The keyboard in a region of the window (`rundr_shell::regions::Region::word`: `sidebar`, `titlebar`, `headers`, `side`, `page`, `tips`), on its first stop: Ctrl+F6 pressed as often as it takes from the window's start
    /// for the first four (the regions before it must be on screen in the scene), Ctrl+Shift+F6 once for the page and the tip card (the last region on screen), so a `Focus` after it counts its Tabs from there.
    Region(&'static str),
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
    /// Time passes with no input: this many milliseconds on the run's own clock, **on top of** the usual gap (0.4 s) between steps, so a `Key` after a `Wait` is pressed once a tooltip has opened or a
    /// fade has run. No input, so a film (`scripts/look.sh --film`) counts its times from the step before it.
    Wait(u16),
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

/// The most Tabs a `Focus` step may take before the runner gives up: the pose names an element that cannot be reached by Tab (or is not on screen). Generous: a long page is many stops.
pub const TAB_CAP: u8 = 60;
/// A pose that needs more Tabs than this from where its step starts is a finding (`pose-far-stops` of the census): the control wants a roving group or a region of its own.
pub const FAR: u8 = 6;

/// Seconds between one step and the next (a hover wash and a menu have finished moving).
const GAP: f64 = 0.4;
/// Seconds after its last step at which the pose is drawn. Rune's caret blinks from the last input, half a second shown and half a second hidden (its timing where the desktop gives none, as in a
/// headless run): at 1.2 s it is shown. At 0.8 s it was hidden, and a focused text field then draws exactly as it does in a window that is not in front, so the census saw no focus on it
/// (`pose-focus-unseen`).
const SETTLE: f64 = 1.2;
/// Seconds into a run before a `Region` step's F6 is pressed: the scene has put its terminals up and given one the keyboard by then.
const START: f64 = 2.5;
/// Seconds between the Tabs of a probe.
const PROBE_STEP: f64 = 0.15;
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
        self.steps.iter().any(|s| matches!(s, Step::Tab(_) | Step::Focus(_) | Step::Region(_) | Step::Key(_) | Step::Chord(_) | Step::Type(_)))
    }

    /// Whether the pose is about the keyboard's focus: a `focus-unseen` count reads it.
    pub fn is_focus(&self) -> bool {
        self.steps.iter().any(|s| matches!(s, Step::Tab(_) | Step::Focus(_) | Step::Region(_)))
    }

    /// The key the keyboard must be on when the pose is drawn (the last `Expect` or `Focus` step's), which the tools check against the tree.
    pub fn expects_focus(&self) -> Option<&'static str> {
        self.steps.iter().rev().find_map(|s| if let Step::Focus(key) | Step::Expect(key) = s { Some(*key) } else { None })
    }

    /// The key a `Focus` step reaches by Tab (the one the runner counts the Tabs to).
    pub fn tab_target(&self) -> Option<&'static str> {
        self.steps.iter().rev().find_map(|s| if let Step::Focus(key) = s { Some(*key) } else { None })
    }

    /// Whether the pose has a `Focus` step: its Tab count is found by the runner, not declared.
    pub fn needs_tabs(&self) -> bool {
        self.tab_target().is_some()
    }

    /// The script Rune replays (`--script`), and the second at which the pose is drawn; `tabs` is how many Tabs a `Focus` step presses (what [`Pose::probe`] found). [`Look::Blur`] ends it with the window
    /// not in front (no focus ring is drawn then); [`Look::NoFocus`] leaves out the steps that move the keyboard (Tab, a `Focus`, a `Region`, a key, a chord).
    pub fn script(&self, look: Look, tabs: u8) -> (String, f64) {
        let (events, t, _) = self.events(look, Some(tabs));
        self.finish(events, t, look)
    }

    /// The same script, drawn `after_ms` milliseconds after its last input (not the settled still): the frames of a film (`scripts/look.sh --film`). Time is the run's own clock, so the same frame is the same bytes.
    pub fn script_after(&self, look: Look, tabs: u8, after_ms: f64) -> (String, f64) {
        let (events, _, last) = self.events(look, Some(tabs));
        (format!("[{}]", events.join(",")), last + after_ms / 1000.0)
    }

    /// The runner's probe of a pose that has a `Focus` step: the steps before it, then [`TAB_CAP`] Tabs one after another, each with the time to ask for the element tree at (`--tree-at`): the first tree
    /// in which the keyboard is on the pose's key says how many Tabs it takes (`scripts/pose-tabs.mjs`). The first time is before the first Tab (a key that has the keyboard already).
    pub fn probe(&self) -> (String, Vec<f64>, f64) {
        let (mut events, start, _) = self.events(Look::Plain, None);
        // The tree after `i` Tabs is asked for at `start + i * STEP`, and Tab number `i` is pressed half a step after it.
        let mut at = Vec::new();
        for i in 0..=TAB_CAP {
            let t = start + f64::from(i) * PROBE_STEP;
            at.push(t);
            if i < TAB_CAP {
                events.push(format!(r#"{{"t":{:.2},"type":"key","name":"Tab"}}"#, t + PROBE_STEP / 2.0));
            }
        }
        (format!("[{}]", events.join(",")), at, start + f64::from(TAB_CAP) * PROBE_STEP + SETTLE)
    }

    /// The keys of the `Hover`, `Tap` and `Press` steps: each must be in the tree the pose drew, or its input never landed (`scripts/pose-check.mjs`).
    pub fn expects_keys(&self) -> Vec<&'static str> {
        self.steps.iter().filter_map(|s| if let Step::Hover(k) | Step::Tap(k) | Step::Press(k) = s { Some(*k) } else { None }).collect()
    }

    /// The events of the steps (up to the last `Focus` for a probe, which has no count), the time after them, and the time of the last input (what a film counts from).
    fn events(&self, look: Look, tabs: Option<u8>) -> (Vec<String>, f64, f64) {
        let mut events: Vec<String> = Vec::new();
        let mut t = GAP;
        let mut last = t;
        // An element is waited for (`wait_s`, in the run's own time) so a slow machine, or a worker that builds the scene late, does not fail a pose.
        let key = |t: f64, kind: &str, k: &str| format!(r#"{{"t":{t:.2},"type":"{kind}","key":{},"wait_s":{WAIT}}}"#, json(k));
        for step in self.steps {
            if look == Look::NoFocus && matches!(step, Step::Tab(_) | Step::Focus(_) | Step::Region(_) | Step::Key(_) | Step::Chord(_)) {
                continue;
            }
            // Tabs follow one another closely; an F6 waits for the focus the one before it asked for to be on screen (`Tx::focus` lands in the next frame), or the next would start from where the first began.
            let presses = |name: &str, n: u8, t: &mut f64, last: &mut f64, events: &mut Vec<String>| {
                for _ in 0..n {
                    events.push(key_event(*t, name));
                    *last = *t;
                    *t += if name.ends_with("F6") { 0.2 } else { 0.05 };
                }
            };
            // A window that is still starting hands the keyboard to a terminal in its first frames: F6 waits until it has.
            if matches!(step, Step::Region(_)) {
                t = t.max(START);
            }
            if let Step::Wait(ms) = *step {
                t += f64::from(ms) / 1000.0;
                continue;
            }
            if matches!(step, Step::Expect(_)) {
                continue;
            }
            last = t;
            match *step {
                Step::Hover(k) => events.push(key(t, "move", k)),
                Step::Tap(k) => events.push(key(t, "tap", k)),
                Step::Press(k) => events.push(key(t, "down", k)),
                Step::Tab(n) => presses("Tab", n, &mut t, &mut last, &mut events),
                Step::Focus(_) => presses("Tab", tabs.unwrap_or(0), &mut t, &mut last, &mut events),
                // From the window's start F6 goes to the first region and Shift+F6 to the last: the first four are counted from the front, the page and the tip card are the last one on screen.
                Step::Region(word) => match Region::parse(word) {
                    Some(Region::Page | Region::Tips) => {
                        events.push(key_event(t, "ctrl+shift+F6"));
                        t += 0.05;
                    }
                    other => presses("ctrl+F6", other.and_then(|r| Region::ALL.iter().position(|x| *x == r)).map_or(0, |i| i as u8 + 1), &mut t, &mut last, &mut events),
                },
                Step::Key(name) => events.push(key_event(t, name)),
                Step::Chord(chord) => events.push(key_event(t, chord)),
                Step::Expect(_) | Step::Wait(_) => continue,
                Step::Type(text) => events.push(format!(r#"{{"t":{t:.2},"type":"type","text":{}}}"#, json(text))),
                Step::Drag(from, to) => {
                    events.push(format!(r#"{{"t":{t:.2},"type":"drag","key":{},"wait_s":{WAIT},"to":{},"dur":0.3}}"#, json(from), json(to)));
                    t += 0.3;
                    last = t;
                }
            }
            // The steps after a `Focus` are replayed after the Tabs of a real run, never in a probe (it ends where the Focus is).
            if tabs.is_none() && matches!(step, Step::Focus(_)) {
                break;
            }
            t += GAP;
        }
        (events, t, last)
    }

    fn finish(&self, mut events: Vec<String>, t: f64, look: Look) -> (String, f64) {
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
/// `$RUNDR_HOME/pose-script.json` (`home`), the `--at` of the run replaced by the pose's own. `--pose-blur` ends the script with the window not in front, `--pose-nofocus` leaves out the steps that move the keyboard, `--pose-after MS` draws the pose MS milliseconds after its last input (a film frame), `--pose-bare` runs it with no input at all, at the same time (what a film's frame is compared with).
/// A pose with a `Focus` step needs its Tab count: `--pose-tabs N` (`scripts/pose-tabs.sh` finds it), or `--pose-probe`, which writes the probe (`Pose::probe`) and the times to dump the tree at (`--tree-at`;
/// the caller gives `--tree`). `Ok(None)` for a run without `--pose`.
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
    let probing = argv.iter().any(|a| a == "--pose-probe");
    let tabs = argv.iter().position(|a| a == "--pose-tabs").and_then(|j| argv.get(j + 1)).map(|n| n.parse::<u8>().map_err(|_| format!("--pose-tabs takes a number, not {n:?}"))).transpose()?;
    if pose.needs_tabs() && tabs.is_none() && !probing && look != Look::NoFocus {
        return Err(format!("{name} has a Focus step, which needs its Tab count: pass --pose-tabs N (scripts/pose-tabs.sh {name} finds it) or --pose-probe"));
    }
    let after = argv.iter().position(|a| a == "--pose-after").and_then(|j| argv.get(j + 1)).map(|n| n.parse::<f64>().ok().filter(|ms| *ms >= 0.0).ok_or(format!("--pose-after takes milliseconds, not {n:?}"))).transpose()?;
    let (script, at, tree_at) = if probing {
        let (script, times, at) = pose.probe();
        (script, at, Some(times.iter().map(|t| format!("{t:.2}")).collect::<Vec<_>>().join(",")))
    } else {
        let (script, at) = match after {
            Some(ms) => pose.script_after(look, tabs.unwrap_or(0), ms),
            None => pose.script(look, tabs.unwrap_or(0)),
        };
        (if argv.iter().any(|a| a == "--pose-bare") { "[]".to_owned() } else { script }, at, None)
    };
    let file = home.join("pose-script.json");
    std::fs::write(&file, script).map_err(|e| format!("cannot write {}: {e}", file.display()))?;
    // What the render must show (`scripts/pose-check.mjs`): the keyboard on the key of a `Focus` step, and the keys the pointer steps name. Always written (a look that leaves steps out expects nothing), so a
    // run overwrites the one file it owns and deletes none.
    let expect = home.join("pose-expect.json");
    let (focus, keys) = if look == Look::Plain { (pose.expects_focus(), pose.expects_keys()) } else { (None, Vec::new()) };
    let tab = if look == Look::Plain { pose.tab_target() } else { None };
    std::fs::write(&expect, serde_json::json!({ "focus": focus, "tab": tab, "keys": keys }).to_string()).map_err(|e| format!("cannot write {}: {e}", expect.display()))?;
    let mut out: Vec<String> = Vec::new();
    let mut rest = argv.iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--pose" => {
                rest.next();
                out.extend(["--scene".to_owned(), pose.scene.to_owned()]);
            }
            "--at" | "--script" | "--pose-tabs" | "--pose-after" => {
                rest.next();
            }
            "--pose-blur" | "--pose-nofocus" | "--pose-probe" | "--pose-bare" => {}
            _ => out.push(a.clone()),
        }
    }
    out.extend(["--script".to_owned(), file.display().to_string(), "--at".to_owned(), format!("{at:.2}")]);
    out.extend(tree_at.into_iter().flat_map(|t| ["--tree-at".to_owned(), t]));
    if pose.has_keys() || probing {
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
    // The spaces are one roving group: Tab lands on the selected row and the arrows move the lit one.
    Pose::new("names", "space-row-focus", &[Focus("space-sp1"), Key("Down"), Key("Down"), Expect("space-sp3")]),
    Pose::new("names", "space-group-stop", &[Focus("space-sp1")]),
    Pose::new("names", "space-group-end", &[Focus("space-sp1"), Key("End"), Expect("space-sp8")]),
    Pose::new("names", "space-row-pressed", &[Press("space-sp3")]),
    Pose::new("names", "selected-row-pressed", &[Press("space-sp1")]),
    // A space's request line: under the pointer, with the keyboard, and the row's first line under the pointer (the change chip shows and the line stays).
    Pose::new("requests-events", "request-line-hover", &[Hover("space-sp3-request")]),
    Pose::new("requests-states", "changes-hover", &[Hover("change-chip-sp4")]),
    Pose::new("requests-events", "request-line-focus", &[Focus("space-sp3-request")]),
    Pose::new("requests-events", "request-row-hover", &[Hover("space-sp4")]),
    Pose::new("agents-open", "agent-row-hover", &[Hover("ag-t1")]),
    Pose::new("agents-open", "agent-row-focus", &[Focus("ag-t1")]),
    Pose::new("agents-open", "agent-row-arrows", &[Focus("ag-t1"), Key("Down"), Expect("sub-t11")]),
    Pose::new("agents-open", "agent-row-open-by-key", &[Focus("ag-t1"), Key("Right"), Expect("ag-t1")]),
    Pose::new("agents-open", "agent-toggle-hover", &[Hover("ag-toggle-t1")]),
    // The pane header: its revealed group, in a narrow pane too, and its menu open with a row lit.
    Pose::new("split", "header-hover", &[Hover("header-p2")]),
    Pose::new("split-three", "header-hover-narrow", &[Hover("header-p2")]),
    Pose::new("split", "header-close-hover", &[Hover("header-p2"), Hover("close-p2")]),
    Pose::new("split", "pane-menu-row-lit", &[Hover("header-p2"), Tap("menu-p2"), Hover("popup-item-zoom")]),
    Pose::new("split", "pane-menu-keys", &[Hover("header-p2"), Tap("menu-p2"), Key("Down"), Key("Down")]),
    // The tabs.
    Pose::new("tabs-many", "tab-hover", &[Hover("t-tab3")]),
    // The tabs are one roving group: ← and → move between them, the selected one is the stop.
    // The window starts with the keyboard in the shown tab's terminal (it takes Tab), so F6 brings it to the titlebar first and the Tabs are counted from there.
    Pose::new("tabs-many", "tab-focus", &[Region("titlebar"), Focus("tab-pill-tab4")]),
    Pose::new("tabs-many", "tab-arrows", &[Region("titlebar"), Focus("tab-pill-tab4"), Key("Right"), Expect("tab-pill-tab5")]),
    Pose::new("tabs-many", "tab-pressed", &[Press("t-tab3")]),
    Pose::new("tabs-many", "tabs-all-hover", &[Hover("tabs-all")]),
    // The titlebar's buttons and the sidebar's footer.
    Pose::new("split", "sidebar-toggle-hover", &[Hover("sidebar-toggle")]),
    Pose::new("split", "sidebar-toggle-focus", &[Focus("sidebar-toggle")]),
    Pose::new("split", "new-tab-hover", &[Hover("new-tab")]),
    Pose::new("split", "new-tab-focus", &[Region("titlebar"), Focus("new-tab")]),
    Pose::new("split", "new-tab-pressed", &[Press("new-tab")]),
    // The side region's button in the corner, and the files left to review beside it while the region is closed. They are one row, one Tab stop.
    Pose::new("side-closed", "side-button-hover", &[Hover("titlebar-side")]),
    Pose::new("side-closed", "left-hover", &[Hover("titlebar-changes")]),
    Pose::new("side-closed", "left-focus", &[Region("titlebar"), Focus("titlebar-changes")]),
    Pose::new("side-closed", "side-button-focus", &[Region("titlebar"), Focus("titlebar-changes"), Key("Right"), Expect("titlebar-side")]),
    // A key after the tooltip of the first button has opened: it closes, and the next button's waits for its own turn (look at it as a film: `scripts/look.sh --film side-closed@side-button-focus-after-wait`).
    Pose::new("side-closed", "side-button-focus-after-wait", &[Region("titlebar"), Focus("titlebar-changes"), Wait(1500), Key("Right"), Expect("titlebar-side")]),
    // Closed and opened again: the tabs it held, the same one in front.
    Pose::new("side-both-files", "closed", &[Tap("titlebar-side")]),
    Pose::new("side-both-files", "opened-again", &[Tap("titlebar-side"), Wait(400), Tap("titlebar-side")]),
    Pose::new("split", "footer-settings-hover", &[Hover("footer-settings")]),
    Pose::new("split", "footer-automations-focus", &[Focus("footer-repositories"), Key("Down"), Expect("footer-automations")]),
    Pose::new("split", "footer-arrows", &[Focus("footer-repositories"), Key("Down"), Key("Down"), Key("Down"), Expect("footer-add-machine")]),
    // The regions: F6 goes round them, landing on the stop each had; Escape gives the keyboard back to the terminal.
    Pose::new("split", "region-sidebar", &[Region("sidebar"), Expect("space-sp1")]),
    Pose::new("split", "region-titlebar", &[Region("titlebar"), Expect("tab-pill-tab1")]),
    Pose::new("split", "region-headers", &[Region("headers"), Expect("zoom-p1")]),
    Pose::new("split", "region-back-to-where-it-was", &[Region("titlebar"), Key("Tab"), Chord("ctrl+F6"), Chord("ctrl+shift+F6"), Expect("new-tab")]),
    Pose::new("split", "header-row-arrows", &[Region("headers"), Key("Right"), Expect("split-p1")]),
    Pose::new("split", "region-pane-header-focus", &[Region("headers"), Key("End"), Expect("close-p1")]),
    Pose::new("split", "region-escape-to-terminal", &[Region("titlebar"), Key("Escape"), Expect("rundr-term-1")]),
    // The palette: a row lit by keys, another under the pointer.
    Pose::new("palette", "row-lit-by-keys", &[Key("Down"), Key("Down")]),
    Pose::new("palette", "row-under-pointer", &[Hover("palette-row-3")]),
    // A toast under the pointer, a tooltip with a keycap.
    Pose::new("toast", "toast-hover", &[Hover("toast-agent")]),
    // The toasts take their places for about 0.3 s after the first of them is on screen, which is when a `Hover` goes to it: the second one, after the wait, goes to the × where it stays.
    Pose::new("toasts", "toast-dismiss-hover", &[Hover("toast-dismiss"), Wait(600), Hover("toast-dismiss")]),
    Pose::new("split", "tooltip-with-keycap", &[Hover("sidebar-toggle")]),
    Pose::new("split", "tooltip-on-header-button", &[Hover("header-p2"), Hover("menu-p2")]),
    // The spaces menu: a row lit, a submenu open.
    // A view of Changes pressed while Files is in front brings Changes in front, on that view.
    Pose::new("side-both-files", "view-press", &[Tap("tab-overview")]),
    Pose::new("side-both-files", "view-hover", &[Hover("tab-walkthrough")]),
    // The source picker has no control of its own on the Overview: it opens under the bar.
    Pose::new("side-overview", "compare", &[Tap("change-menu"), Key("Down"), Key("Enter")]),
    Pose::new("spaces-menu", "menu-row-lit", &[Hover("popup-item-rename")]),
    Pose::new("spaces-menu", "menu-row-pressed", &[Press("popup-item-rename")]),
    Pose::new("spaces-menu", "submenu-open", &[Hover("popup-item-open-in")]),
    Pose::new("spaces-menu-live", "submenu-open", &[Hover("popup-item-open-in")]),
    // A held and a queued strip's button.
    Pose::new("queue-strip", "held-strip-button-focus", &[Region("headers"), Key("Right"), Key("Right"), Key("Right"), Expect("held-show-queue-p2")]),
    Pose::new("queue-strip", "held-strip-button-hover", &[Hover("held-show-queue-p2")]),
    Pose::new("queue-blocked", "queued-strip-button-focus", &[Region("headers"), Key("Right"), Key("Right"), Key("Right"), Expect("held-show-queue-p2")]),
    // dialogs: a confirm as it opens (the focus must be on Cancel) and after one Tab; a field; a checkbox; a menu item.
    Pose::new("confirm", "opens", &[]),
    Pose::new("confirm", "after-tab", &[Tab(1)]),
    Pose::new("change-confirm", "opens", &[]),
    Pose::new("change-confirm", "after-tab", &[Tab(1)]),
    Pose::new("add-machine", "field-focus", &[Focus("input")]),
    // A dialog with a field opens with the keyboard in it: no Tab.
    Pose::new("change-compose", "opens", &[Expect("input")]),
    Pose::new("change-ask", "opens", &[Expect("input")]),
    // terminal: the paste and link confirmations.
    Pose::new("term-paste-controls", "opens", &[]),
    Pose::new("term-paste-controls", "after-tab", &[Tab(1)]),
    Pose::new("term-paste-controls", "checkbox-focus", &[Focus("paste-dont-ask")]),
    Pose::new("term-link-text", "opens", &[]),
    Pose::new("term-link-text", "after-tab", &[Tab(1)]),
    // settings: the page is a region (F6 / Shift+F6); its nav is a list, the themes a grid, the accents, the layout cards and a segmented control are groups; a switch, a stepper's two buttons and a field are stops of their own; the reset confirm.
    Pose::new("settings", "nav-row-hover", &[Hover("settings-nav-terminal")]),
    Pose::new("settings", "nav-row-focus", &[Region("page"), Focus("settings-nav-appearance")]),
    Pose::new("settings", "nav-row-arrows", &[Region("page"), Focus("settings-nav-appearance"), Key("Down"), Expect("settings-nav-terminal")]),
    Pose::new("settings", "search-field-focus", &[Region("page"), Focus("input")]),
    Pose::new("settings-notifications", "switch-focus", &[Region("page"), Focus("alert-needs_you-notify")]),
    // A card of rows is no group: a stepper's − and + are two Tab stops.
    Pose::new("settings-terminal", "stepper-focus", &[Region("page"), Focus("padding-x-down"), Tab(1), Expect("padding-x-up")]),
    Pose::new("settings-terminal", "stepper-hover", &[Hover("opacity-up")]),
    Pose::new("settings-terminal", "segmented-focus", &[Region("page"), Focus("segment0"), Key("Right"), Expect("segment1")]),
    Pose::new("settings-appearance", "theme-hover", &[Hover("color-theme-choose")]),
    Pose::new("settings-appearance", "theme-focus", &[Region("page"), Focus("color-theme-choose")]),
    Pose::new("settings-appearance", "theme-open", &[Tap("color-theme-choose")]),
    Pose::new("settings-appearance", "appearance-focus", &[Region("page"), Focus("segment0")]),
    // A field below the fold: Tab brings it into view (its key is the kit's `input`, as every field's, so the pose counts its Tabs: nine stops of the page from its nav).
    Pose::new("settings-changes", "text-field-scrolled", &[Region("page"), Tab(9)]),
    // A key of the shortcut editor is a member of its area's list of commands (a list of items is a real group: the arrows walk it).
    Pose::new("settings-shortcuts", "chip-focus", &[Region("page"), Focus("shortcut-app.zoom_reset-0")]),
    Pose::new("settings-shortcuts-reset", "opens", &[]),
    Pose::new("settings-shortcuts-reset", "after-tab", &[Tab(1)]),
    // automations: the page is a region; its rows are a list (one stop, the arrows inside); the inspector's buttons are the next stops; a row's quick action, its menu, a destroying confirm.
    Pose::new("automations", "row-hover", &[Hover("auto-on")]),
    // A row's key carries the automation's id, which a scene makes anew each run: the rows are counted, header's search and "New automation" first.
    Pose::new("automations", "row-focus", &[Region("page"), Tab(3)]),
    Pose::new("automations", "row-arrows", &[Region("page"), Tab(3), Key("Down")]),
    Pose::new("automations", "detail-menu-open", &[Tap("auto-detail-more")]),
    Pose::new("automations", "try-focus", &[Region("page"), Focus("auto-try")]),
    Pose::new("automations", "edit-focus", &[Region("page"), Focus("auto-try"), Key("Right"), Expect("auto-edit")]),
    Pose::new("automations", "details-open", &[Tap("auto-details")]),
    Pose::new("automations", "try-open", &[Tap("auto-try")]),
    Pose::new("automations-defaults", "row-focus", &[Region("page"), Tab(3)]),
    // A shipped automation's id is its own in every run, so its row can be named.
    Pose::new("automations-defaults", "example", &[Tap("auto-row-aut_default-pipeline-failed")]),
    Pose::new("automations-defaults", "example-try", &[Tap("auto-row-aut_default-pipeline-failed"), Tap("auto-try")]),
    Pose::new("automations-defaults", "describe", &[Tap("automations-new")]),
    Pose::new("automations-defaults", "describe-idea", &[Tap("automations-new"), Tap("describe-idea-0")]),
    Pose::new("automations", "activity", &[Tap("segment1")]),
    Pose::new("automations", "scope-open", &[Tap("segment1"), Tap("autos-scope")]),
    Pose::new("automations-since", "activity", &[Tap("autos-since")]),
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

    const P: Pose = Pose::new("split", "header-hover", &[Hover("header-p2"), Focus("sidebar-toggle")]);

    #[test]
    fn a_pose_is_its_scene_and_label_and_its_script_names_elements_by_key() {
        assert_eq!(P.name(), "split@header-hover");
        let (script, at) = P.script(Look::Plain, 2);
        let v: serde_json::Value = serde_json::from_str(&script).unwrap();
        assert_eq!(v[0]["key"], "header-p2");
        assert_eq!(v.as_array().unwrap().len(), 3);
        assert!(at > v[2]["t"].as_f64().unwrap(), "the pose is drawn after its last input");
        assert!(P.has_pointer() && P.has_keys() && P.is_focus());
    }

    #[test]
    fn the_blurred_script_ends_with_the_window_not_in_front_and_nothing_else_differs() {
        let (plain, at) = P.script(Look::Plain, 2);
        let (blurred, at_blurred) = P.script(Look::Blur, 2);
        assert_eq!(at, at_blurred);
        let (a, b): (serde_json::Value, serde_json::Value) = (serde_json::from_str(&plain).unwrap(), serde_json::from_str(&blurred).unwrap());
        assert_eq!(&b.as_array().unwrap()[..a.as_array().unwrap().len()], &a.as_array().unwrap()[..]);
        assert_eq!(b.as_array().unwrap().last().unwrap()["focus"], false);
    }

    #[test]
    fn the_nofocus_script_leaves_out_what_moves_the_keyboard_and_keeps_the_pointer() {
        let (script, _) = P.script(Look::NoFocus, 2);
        let v: serde_json::Value = serde_json::from_str(&script).unwrap();
        assert_eq!(v.as_array().unwrap().len(), 1);
        assert_eq!(v[0]["type"], "move");
    }

    #[test]
    fn rewrite_replaces_pose_and_at_and_refuses_a_pose_that_is_not_listed() {
        let dir = std::env::temp_dir().join(format!("rundr-pose-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let argv: Vec<String> = ["--pose", "split@header-hover", "--pose-tabs", "2", "--at", "2", "--tree", "t.json"].map(String::from).to_vec();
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
            let argv: Vec<String> = ["--pose", "split@header-hover", "--pose-tabs", "2", flag].map(String::from).to_vec();
            rewrite_in(&argv, &[P], Some(&dir)).unwrap().unwrap();
            serde_json::from_str::<serde_json::Value>(&std::fs::read_to_string(dir.join("pose-expect.json")).unwrap()).unwrap()
        };
        assert_eq!(expect("--theme"), serde_json::json!({ "focus": "sidebar-toggle", "tab": "sidebar-toggle", "keys": ["header-p2"] }));
        assert_eq!(expect("--pose-nofocus"), serde_json::json!({ "focus": null, "tab": null, "keys": [] }), "steps that are left out are not expected");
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

    /// A film draws a pose at a time after its LAST input, on the run's own clock: a `Wait` moves the input after it, and the time of a frame follows that input, so the same film is the same script.
    #[test]
    fn a_wait_moves_the_next_input_and_a_film_frame_is_counted_from_the_last_input() {
        const W: Pose = Pose::new("split", "w", &[Hover("header-p2"), Wait(1500), Key("Right"), Expect("zoom-p1")]);
        let (script, at) = W.script_after(Look::Plain, 0, 250.0);
        let v: serde_json::Value = serde_json::from_str(&script).unwrap();
        let (t0, t1) = (v[0]["t"].as_f64().unwrap(), v[1]["t"].as_f64().unwrap());
        assert!((t1 - t0 - (GAP + 1.5)).abs() < 0.011, "the key comes the gap and the wait after the hover");
        assert!((at - (t1 + 0.25)).abs() < 1e-9);
        assert_eq!(W.script_after(Look::Plain, 0, 250.0), (script, at), "the same film twice is the same script");
        assert_eq!(W.expects_keys(), ["header-p2"], "a wait is no input to check");
    }

    #[test]
    fn a_chord_is_a_key_with_its_modifiers() {
        let v: serde_json::Value = serde_json::from_str(&key_event(0.5, "ctrl+shift+p")).unwrap();
        assert_eq!((v["name"].as_str(), v["ctrl"].as_bool(), v["shift"].as_bool()), (Some("p"), Some(true), Some(true)));
    }
}
