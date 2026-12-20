use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use crate::{all, cli, find};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    File(Vec<u8>),
    Dir,
    Link(PathBuf),
}

/// A disk in memory: paths to nodes, and writes or removals that fail when told to (`fail_write("SKILL.md", 0)`: the next write of a file of that name fails).
#[derive(Default)]
struct Fake {
    nodes: RefCell<BTreeMap<PathBuf, Node>>,
    writes: RefCell<Vec<(String, usize)>>,
    removals: RefCell<Vec<String>>,
}

impl Fake {
    fn dir(&self, p: &str) {
        let mut m = self.nodes.borrow_mut();
        for a in Path::new(p).ancestors().filter(|a| a.parent().is_some()) {
            m.insert(a.to_path_buf(), Node::Dir);
        }
    }
    fn file(&self, p: &str, text: &str) {
        self.dir(Path::new(p).parent().unwrap().to_str().unwrap());
        self.nodes.borrow_mut().insert(p.into(), Node::File(text.as_bytes().to_vec()));
    }
    fn link(&self, p: &str, to: &str) {
        self.dir(Path::new(p).parent().unwrap().to_str().unwrap());
        self.nodes.borrow_mut().insert(p.into(), Node::Link(to.into()));
    }
    /// The `skip`th write from now of a file called `name` fails (0: the next one).
    fn fail_write(&self, name: &str, skip: usize) {
        self.writes.borrow_mut().push((name.to_owned(), skip));
    }
    fn fail_removal(&self, name: &str) {
        self.removals.borrow_mut().push(name.to_owned());
    }
    fn text(&self, p: &str) -> Option<String> {
        match self.nodes.borrow().get(Path::new(p)) {
            Some(Node::File(b)) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        }
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Node> {
        self.nodes.borrow().clone()
    }
    fn resolve(&self, p: &Path) -> PathBuf {
        let mut p = p.to_path_buf();
        // A link in any ancestor leads to the folder it names.
        for _ in 0..4 {
            let hit = p.ancestors().find_map(|a| match self.nodes.borrow().get(a) {
                Some(Node::Link(to)) => Some((a.to_path_buf(), to.clone())),
                _ => None,
            });
            match hit {
                Some((a, to)) => p = to.join(p.strip_prefix(&a).unwrap()),
                None => break,
            }
        }
        p
    }
}

impl Fs for Fake {
    fn kind(&self, p: &Path) -> Kind {
        // `kind` does not follow the last component, but a link above it is walked.
        let parent = p.parent().map(|d| self.resolve(d)).unwrap_or_default();
        let at = parent.join(p.file_name().unwrap_or_default());
        match self.nodes.borrow().get(&at) {
            None => Kind::Absent,
            Some(Node::File(_)) => Kind::File,
            Some(Node::Dir) => Kind::Dir,
            Some(Node::Link(_)) => Kind::Link,
        }
    }
    fn is_dir(&self, p: &Path) -> bool {
        matches!(self.nodes.borrow().get(&self.resolve(p)), Some(Node::Dir))
    }
    fn read(&self, p: &Path) -> io::Result<Vec<u8>> {
        match self.nodes.borrow().get(&self.resolve(p)) {
            Some(Node::File(b)) => Ok(b.clone()),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }
    fn list(&self, d: &Path) -> io::Result<Vec<String>> {
        let d = self.resolve(d);
        Ok(self.nodes.borrow().keys().filter(|k| k.parent() == Some(&d)).map(|k| k.file_name().unwrap().to_string_lossy().into_owned()).collect())
    }
    fn create_dir_all(&self, d: &Path) -> io::Result<()> {
        let d = self.resolve(d);
        let mut m = self.nodes.borrow_mut();
        for a in d.ancestors().filter(|a| a.parent().is_some()) {
            if matches!(m.get(a), Some(Node::File(_))) {
                return Err(io::Error::other("a file is in the way"));
            }
            m.entry(a.to_path_buf()).or_insert(Node::Dir);
        }
        Ok(())
    }
    fn write_atomic(&self, p: &Path, b: &[u8]) -> io::Result<()> {
        let name = p.file_name().unwrap().to_string_lossy().into_owned();
        let mut writes = self.writes.borrow_mut();
        if let Some(i) = writes.iter().position(|(n, _)| *n == name) {
            if writes[i].1 == 0 {
                writes.remove(i);
                return Err(io::Error::other("no space left on device"));
            }
            writes[i].1 -= 1;
        }
        drop(writes);
        let at = self.resolve(p.parent().unwrap()).join(p.file_name().unwrap());
        self.nodes.borrow_mut().insert(at, Node::File(b.to_vec()));
        Ok(())
    }
    fn remove_file(&self, p: &Path) -> io::Result<()> {
        if self.removals.borrow().iter().any(|n| Some(n.as_str()) == p.file_name().and_then(|f| f.to_str())) {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, "permission denied"));
        }
        let at = self.resolve(p.parent().unwrap()).join(p.file_name().unwrap());
        self.nodes.borrow_mut().remove(&at).map(|_| ()).ok_or_else(|| io::ErrorKind::NotFound.into())
    }
    fn remove_dir(&self, d: &Path) -> io::Result<()> {
        if !self.list(d)?.is_empty() {
            return Err(io::Error::other("not empty"));
        }
        let at = self.resolve(d);
        self.nodes.borrow_mut().remove(&at);
        Ok(())
    }
}

const HOME: &str = "/h";
const SHARED: &str = "/h/.agents/skills/rundr-show";
const CLAUDE: &str = "/h/.claude/skills/rundr-show";
const BUILD: u64 = 100;

fn show() -> Skill {
    find("show").unwrap()
}

/// The skills of the plumbing tests: one, so that what they count is the folders and the states, not how many skills rundr carries. The tests that run `rundr skill` as a person does use all of them.
fn only_show() -> [Skill; 1] {
    [show()]
}

fn want() -> String {
    installed_text(&show(), "/opt/a/rundr")
}

/// This build in most tests: the binary `/opt/a/rundr`, of time `BUILD`.
fn this() -> This {
    This::new(PathBuf::from("/opt/a/rundr"), |_| None, Build { version: "0.0.0".into(), time: BUILD })
}

fn at() -> Where {
    Where::new(HOME)
}

fn words(lines: &[Line]) -> Vec<String> {
    lines.iter().map(|l| format!("{} {} ({})", l.verb.words(), l.path.display(), l.why)).collect()
}

fn go(fs: &Fake, this: Option<&This>, uninstall: bool) -> Vec<Line> {
    let at = at();
    let default = self::this();
    let job = Job { fs, at: &at, skills: &only_show(), this: Some(this.unwrap_or(&default)) };
    if uninstall { super::uninstall(&job) } else { super::install(&job) }
}

fn run(fs: &Fake, uninstall: bool) -> Vec<Line> {
    go(fs, None, uninstall)
}

fn look(fs: &Fake, dir: &str) -> State {
    let t = this();
    inspect(fs, Path::new(dir), Some(Want { text: &want(), this: &t })).state
}

fn record(fs: &Fake, dir: &str) -> Record {
    Record::parse(&fs.text(&format!("{dir}/{RECORD}")).unwrap()).unwrap()
}

/// What rundr of an earlier build wrote: the text and a record that says so (`build`: when the executable of the rundr that wrote it, `/opt/old/rundr`, was made; none: a record that does not say).
fn rundrs(fs: &Fake, dir: &str, text: &str, build: Option<u64>) {
    fs.file(&format!("{dir}/SKILL.md"), text);
    let record = Record { wrote: hash(text.as_bytes()), replacing: None, exe: build.map(|_| "/opt/old/rundr".to_owned()), build: build.map(|time| Build { version: "0.0.0".into(), time }) };
    fs.file(&format!("{dir}/{RECORD}"), &record.text());
}

const OLD: &str = "---\nname: rundr-show\ndescription: old\n---\nold\n";

#[test]
fn absent_installs_then_is_current_then_uninstalls() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let first = words(&run(&fs, false));
    assert_eq!(first.len(), 2, "{first:?}");
    assert!(first[1].starts_with(&format!("wrote {CLAUDE}/SKILL.md")), "{first:?}");
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")), Some(want()));
    let rec = record(&fs, CLAUDE);
    assert_eq!((rec.wrote, rec.replacing, rec.exe, rec.build), (hash(want().as_bytes()), None, Some("/opt/a/rundr".to_owned()), Some(Build { version: "0.0.0".into(), time: BUILD })));
    let before = fs.snapshot();
    assert_eq!(words(&run(&fs, false)), [format!("left alone {CLAUDE} (already current)")]);
    assert_eq!(fs.snapshot(), before);
    let out = words(&run(&fs, true));
    assert_eq!(out.len(), 3, "{out:?}");
    assert!(out.iter().all(|l| l.starts_with("removed")));
    assert_eq!(fs.snapshot().keys().filter(|k| k.starts_with(CLAUDE)).count(), 0);
    assert_eq!(words(&run(&fs, true)), Vec::<String>::new(), "nothing of rundr's is anywhere: nothing to say");
}

#[test]
fn rundrs_older_text_untouched_is_replaced_and_its_record_forgets_what_it_replaced() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, Some(50));
    let out = words(&run(&fs, false));
    assert!(out[1].contains("replaced rundr's older text"), "{out:?}");
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")), Some(want()));
    assert_eq!(record(&fs, CLAUDE), Record { wrote: hash(want().as_bytes()), replacing: None, exe: Some("/opt/a/rundr".into()), build: Some(Build { version: "0.0.0".into(), time: BUILD }) });
    // The first format of the record (just the hash) is older than any build.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file(&format!("{CLAUDE}/SKILL.md"), OLD);
    fs.file(&format!("{CLAUDE}/{RECORD}"), &format!("{}\n", hash(OLD.as_bytes())));
    assert_eq!(look(&fs, CLAUDE), State::Outdated);
}

/// A replace that stops at each point is finished by the next run, and never taken for a person's edit; the disk never holds a text that is neither the old one nor the new one.
#[test]
fn an_interrupted_replace_is_finished_at_each_point() {
    // The record write fails: nothing changed.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, Some(50));
    fs.fail_write(RECORD, 0);
    let out = words(&run(&fs, false));
    assert!(out[0].starts_with("failed"), "{out:?}");
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")).as_deref(), Some(OLD));
    assert_eq!(look(&fs, CLAUDE), State::Outdated);
    // The file write fails after the record went through (a full disk): the record names the old text, so the folder is still rundr's.
    fs.fail_write("SKILL.md", 0);
    assert!(words(&run(&fs, false))[0].starts_with("failed"));
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")).as_deref(), Some(OLD));
    assert_eq!(record(&fs, CLAUDE).replacing, Some(hash(OLD.as_bytes())));
    assert_eq!(look(&fs, CLAUDE), State::Outdated, "taken for a person's edit");
    // Uninstall removes it too: it is rundr's.
    let gone = fs.snapshot();
    assert!(words(&run(&fs, true)).iter().all(|l| l.starts_with("removed")));
    assert_ne!(fs.snapshot(), gone);
    // Again, and the next run finishes it.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, Some(50));
    fs.fail_write("SKILL.md", 0);
    run(&fs, false);
    assert!(words(&run(&fs, false))[1].contains("replaced"));
    assert_eq!((look(&fs, CLAUDE), fs.text(&format!("{CLAUDE}/SKILL.md"))), (State::Current, Some(want())));
    // The record's last rewrite fails: the file is the new text, and the folder is current.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, Some(50));
    fs.fail_write(RECORD, 1);
    run(&fs, false);
    assert_eq!(look(&fs, CLAUDE), State::Current);
    // A first install that stops after the record: the record with no file is rundr's, finished by the next run and removed by uninstall.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.fail_write("SKILL.md", 0);
    assert!(words(&run(&fs, false))[0].starts_with("failed"));
    assert_eq!(look(&fs, CLAUDE), State::Outdated);
    run(&fs, false);
    assert_eq!((look(&fs, CLAUDE), fs.text(&format!("{CLAUDE}/SKILL.md"))), (State::Current, Some(want())));
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.fail_write("SKILL.md", 0);
    run(&fs, false);
    run(&fs, true);
    assert_eq!(fs.snapshot().keys().filter(|k| k.starts_with(CLAUDE)).count(), 0);
    // Someone edits the file after a stop: that is a person's edit.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, Some(50));
    fs.fail_write("SKILL.md", 0);
    run(&fs, false);
    fs.file(&format!("{CLAUDE}/SKILL.md"), "mine");
    assert_eq!(look(&fs, CLAUDE), State::ChangedByHand);
}

/// A folder with nothing in it (what a first install that failed at the record leaves) is not "a folder rundr did not make": install fills it, uninstall removes it.
#[test]
fn an_empty_folder_is_absent_for_install_and_removed_by_uninstall() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.fail_write(RECORD, 0);
    assert!(words(&run(&fs, false))[0].starts_with("failed"));
    assert_eq!(fs.snapshot().get(Path::new(CLAUDE)), Some(&Node::Dir));
    assert_eq!(look(&fs, CLAUDE), State::Absent);
    assert_eq!(words(&run(&fs, true)), [format!("removed {CLAUDE} (the empty folder)")]);
    assert!(!fs.snapshot().contains_key(Path::new(CLAUDE)));
    fs.dir(CLAUDE);
    assert!(words(&run(&fs, false))[1].contains("new"));
    assert_eq!(look(&fs, CLAUDE), State::Current);
    // Rundr's own temporary leftovers do not make a folder somebody's.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file(&format!("{CLAUDE}/.SKILL.md.rundr-tmp-123-4"), "half");
    assert_eq!(look(&fs, CLAUDE), State::Absent);
    run(&fs, false);
    assert_eq!(fs.snapshot().keys().filter(|k| k.to_string_lossy().contains("rundr-tmp")).count(), 0, "a write removes rundr's leftovers");
    fs.file(&format!("{CLAUDE}/.SKILL.md.rundr-tmp-123-5"), "half");
    run(&fs, true);
    assert_eq!(fs.snapshot().keys().filter(|k| k.starts_with(CLAUDE)).count(), 0, "uninstall removes them and the folder");
}

/// `apply` looks at each target again, and does nothing when it is not what the plan saw.
#[test]
fn a_target_that_changed_between_plan_and_act_is_not_touched() {
    let at = at();
    for uninstall in [false, true] {
        let fs = Fake::default();
        fs.dir("/h/.claude");
        rundrs(&fs, CLAUDE, OLD, Some(50));
        let t = this();
        let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
        let steps = plan(&job, uninstall);
        assert!(steps.iter().any(|s| s.op != Op::Leave), "{steps:?}");
        fs.file(&format!("{CLAUDE}/SKILL.md"), "edited while the plan was on screen");
        let before = fs.snapshot();
        let out = words(&apply(&job, &steps));
        assert_eq!(out, [format!("left alone {CLAUDE} (it changed since rundr looked at it, so it was not touched)")]);
        assert_eq!(fs.snapshot(), before);
    }
    // The same when the folder was made into somebody's meanwhile.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let t = this();
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    let steps = plan(&job, false);
    fs.file(&format!("{CLAUDE}/SKILL.md"), "mine");
    let before = fs.snapshot();
    assert!(words(&apply(&job, &steps))[0].starts_with("left alone"));
    assert_eq!(fs.snapshot(), before);
}

/// Two builds on one machine do not overwrite each other for ever: a copy of an equal or newer build whose rundr is still there is left alone and said; a strictly newer build replaces an older one's; a copy
/// whose rundr is gone from its path is dead, whatever its build; and the same binary replaces its own copy.
#[test]
fn a_copy_of_an_equal_or_newer_build_whose_rundr_exists_is_left_alone_and_a_dead_or_older_one_is_replaced() {
    let build = |version: &str, time: u64| Build { version: version.to_owned(), time };
    let on = |path: &str, version: &str, time: u64| This::new(PathBuf::from(path), |_| None, build(version, time));
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file("/opt/b/rundr", "the binary");
    // /opt/b/rundr, a newer build, writes first.
    let b = on("/opt/b/rundr", "0.0.0", 200);
    assert!(words(&go(&fs, Some(&b), false))[1].contains("new"));
    let theirs = fs.snapshot();
    // The shipped binary of an older build elsewhere leaves it alone, and says why.
    let a = on("/opt/a/rundr", "0.0.0", 100);
    assert_eq!(words(&go(&fs, Some(&a), false)), [format!("left alone {CLAUDE} (written by another rundr, newer or the same build)")]);
    assert_eq!(fs.snapshot(), theirs);
    assert_eq!(inspect(&fs, Path::new(CLAUDE), Some(Want { text: &installed_text(&show(), &a.quoted), this: &a })).state, State::Newer);
    // An equal build (same version, same time: a reproducible package at another store path) does not fight over it either.
    let equal = on("/opt/c/rundr", "0.0.0", 200);
    assert!(words(&go(&fs, Some(&equal), false))[0].starts_with(&format!("left alone {CLAUDE} (written by another")));
    assert_eq!(fs.snapshot(), theirs);
    // A later version wins even with an earlier executable time; a later time wins within a version.
    let newer = on("/opt/d/rundr", "0.0.1", 1);
    assert!(words(&go(&fs, Some(&newer), false))[1].contains("replaced"));
    let latest = on("/opt/e/rundr", "0.0.1", 2);
    assert!(words(&go(&fs, Some(&latest), false))[1].contains("replaced"));
    // The binary that wrote it replaces it when its text changed, whatever build the record says (the same path: a rebuilt binary of an earlier time).
    let rebuilt = on("/opt/f/rundr", "0.0.1", 1);
    rundrs_at(&fs, CLAUDE, OLD, "/opt/f/rundr", 999);
    assert!(words(&go(&fs, Some(&rebuilt), false))[1].contains("replaced"));
    // A copy whose rundr no longer exists at its path is dead: a worktree that was removed. Any build replaces it.
    let gone = on("/work/lane1/target/debug/rundr", "9.9.9", 999);
    assert!(words(&go(&fs, Some(&gone), false))[1].contains("replaced"));
    let release = on("/usr/bin/rundr", "0.0.0", 1);
    assert!(words(&go(&fs, Some(&release), false))[1].contains("replaced"), "the gone binary's copy is dead whatever its build");
    // Uninstall removes it whoever wrote it.
    assert!(words(&go(&fs, Some(&release), true)).iter().all(|l| l.starts_with("removed")));
}

/// One binary writes one text however it was started: a desktop entry whose PATH lacks `~/.local/bin` calls it by its path, a shell calls it `rundr`, and neither rewrites the other's copy.
#[test]
fn one_binary_started_two_ways_rewrites_nothing() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let build = Build { version: "0.0.0".into(), time: 100 };
    let from_desktop = This::new("/opt/a/rundr".into(), |_| None, build.clone());
    let from_shell = This::new("/opt/a/rundr".into(), |_| Some("/opt/a/rundr".into()), build);
    assert_ne!(from_desktop.call, from_shell.call);
    assert!(words(&go(&fs, Some(&from_desktop), false))[1].contains("new"));
    let written = fs.snapshot();
    assert_eq!(words(&go(&fs, Some(&from_shell), false)), [format!("left alone {CLAUDE} (already current)")]);
    assert_eq!(words(&go(&fs, Some(&from_desktop), false)), [format!("left alone {CLAUDE} (already current)")]);
    assert_eq!(fs.snapshot(), written, "nothing rewritten");
}

#[test]
fn a_file_the_person_changed_is_never_overwritten_or_removed() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    run(&fs, false);
    let mine = format!("{}\nmy own line\n", want());
    fs.file(&format!("{CLAUDE}/SKILL.md"), &mine);
    let before = fs.snapshot();
    for uninstall in [false, true] {
        assert_eq!(words(&run(&fs, uninstall)), [format!("left alone {CLAUDE} (changed by hand)")]);
        assert_eq!(fs.snapshot(), before);
    }
}

#[test]
fn a_folder_rundr_did_not_make_is_left_alone() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file(&format!("{CLAUDE}/SKILL.md"), "---\nname: rundr-show\n---\nmine\n");
    let before = fs.snapshot();
    assert_eq!(words(&run(&fs, false)), [format!("left alone {CLAUDE} (a folder rundr did not make)")]);
    assert_eq!(words(&run(&fs, true)), [format!("left alone {CLAUDE} (a folder rundr did not make)")]);
    assert_eq!(fs.snapshot(), before);
    // A file at the name is no better.
    let fs = Fake::default();
    fs.file(CLAUDE, "x");
    assert_eq!(look(&fs, CLAUDE), State::NotRundrs);
}

#[test]
fn a_link_at_the_target_is_not_followed() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.dir("/dotfiles/skills-link");
    fs.link(CLAUDE, "/dotfiles/skills-link");
    let before = fs.snapshot();
    for uninstall in [false, true] {
        let out = words(&run(&fs, uninstall));
        assert!(out.contains(&format!("left alone {CLAUDE} (a symbolic link)")), "{out:?}");
        assert_eq!(fs.snapshot(), before);
    }
}

#[test]
fn no_agent_on_this_machine_writes_nothing() {
    let fs = Fake::default();
    fs.dir("/h/other");
    let before = fs.snapshot();
    assert!(run(&fs, false).is_empty());
    assert!(run(&fs, true).is_empty());
    assert_eq!(fs.snapshot(), before);
}

/// The shared folder is written once for every agent that reads it, an agent's own folder only for an agent that does not.
#[test]
fn the_shared_folder_is_planned_once_for_several_agents() {
    let fs = Fake::default();
    for marker in ["/h/.codex", "/h/.pi", "/h/.config/opencode", "/h/.copilot", "/h/.kimi-code"] {
        fs.dir(marker);
    }
    fs.file("/h/.gemini/settings.json", "{}");
    let out = words(&run(&fs, false));
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(out.iter().all(|l| l.contains(SHARED)), "{out:?}");
    let written: Vec<_> = fs.snapshot().keys().filter(|k| k.ends_with("SKILL.md")).cloned().collect();
    assert_eq!(written, [PathBuf::from(format!("{SHARED}/SKILL.md"))], "one copy for six agents");
    // Claude Code does not read it: its own folder too. Antigravity, Hermes and Qoder likewise, and only when they are here.
    for marker in ["/h/.claude", "/h/.gemini/config", "/h/.hermes", "/h/.qoder"] {
        fs.dir(marker);
    }
    run(&fs, false);
    let mut written: Vec<String> = fs.snapshot().keys().filter(|k| k.ends_with("SKILL.md")).map(|k| k.to_string_lossy().into_owned()).collect();
    written.sort();
    assert_eq!(written, ["/h/.agents/skills/rundr-show/SKILL.md", "/h/.claude/skills/rundr-show/SKILL.md", "/h/.gemini/config/skills/rundr-show/SKILL.md", "/h/.hermes/skills/rundr-show/SKILL.md", "/h/.qoder/skills/rundr-show/SKILL.md"]);
    // Only Claude Code here: no shared folder.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    run(&fs, false);
    assert!(fs.snapshot().keys().all(|k| !k.starts_with("/h/.agents")));
}

/// Uninstall finds what rundr wrote, not what it would write now: a marker that is gone, or a folder an earlier rundr wrote for one agent, does not hide a record.
#[test]
fn uninstall_after_a_marker_is_gone_still_finds_the_record() {
    let fs = Fake::default();
    fs.dir("/h/.codex");
    run(&fs, false);
    assert!(fs.text(&format!("{SHARED}/SKILL.md")).is_some());
    fs.nodes.borrow_mut().remove(Path::new("/h/.codex"));
    let out = words(&run(&fs, true));
    assert_eq!(out.len(), 3, "{out:?}");
    assert!(fs.snapshot().keys().all(|k| !k.starts_with(SHARED)));
    // A folder an earlier rundr wrote for Pi alone, with the first format of the record.
    let old = "/h/.pi/agent/skills/rundr-show";
    fs.file(&format!("{old}/SKILL.md"), OLD);
    fs.file(&format!("{old}/{RECORD}"), &format!("{}\n", hash(OLD.as_bytes())));
    fs.file("/h/.config/opencode/skills/rundr-show/SKILL.md", "an opencode skill of my own, with no record");
    let out = words(&run(&fs, true));
    assert!(out.iter().any(|l| l.starts_with(&format!("removed {old}"))), "{out:?}");
    assert!(fs.text("/h/.config/opencode/skills/rundr-show/SKILL.md").is_some(), "not rundr's");
    // Install writes nothing into a folder no agent is written for.
    let fs = Fake::default();
    fs.dir("/h/.pi");
    run(&fs, false);
    assert!(fs.snapshot().keys().all(|k| !k.starts_with("/h/.pi/agent")));
}

/// `status` and the row say a folder is not read when its variable is set: it is where Claude Code's settings were, and where its skills are is not documented.
#[test]
fn a_documented_variable_moves_the_marker_and_the_unread_folder_says_so() {
    let (fs, t) = (Fake::default(), this());
    fs.dir("/x/codex");
    let at = Where::new(HOME).with("CODEX_HOME", "/x/codex");
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    let out = words(&super::install(&job));
    assert!(out[0].contains(SHARED), "Codex is where CODEX_HOME says: {out:?}");
    let fs = Fake::default();
    fs.dir("/h/.codex");
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    assert!(super::install(&job).is_empty(), "~/.codex is not Codex while CODEX_HOME is set");
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let at = Where::new(HOME).with("CLAUDE_CONFIG_DIR", "/x/claude");
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    super::install(&job);
    let shelf = shelves(&job).into_iter().find(|s| s.folder.path == ".claude/skills").unwrap();
    assert_eq!(shelf.unread, Some("CLAUDE_CONFIG_DIR"));
}

#[test]
fn a_skills_folder_that_is_a_link_to_a_dotfiles_folder_is_used() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.dir("/dotfiles/skills");
    fs.link("/h/.claude/skills", "/dotfiles/skills");
    let out = words(&run(&fs, false));
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(fs.text("/dotfiles/skills/rundr-show/SKILL.md").is_some());
    // A skills folder that is a file is not written into.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file("/h/.claude/skills", "x");
    assert!(words(&run(&fs, false))[0].contains("not a folder"));
}

#[test]
fn uninstall_keeps_what_else_is_in_the_folder() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    run(&fs, false);
    fs.file(&format!("{CLAUDE}/notes.txt"), "mine");
    let out = words(&run(&fs, true));
    assert!(out.last().unwrap().starts_with(&format!("left alone {CLAUDE} (the folder holds other files")), "{out:?}");
    assert_eq!(fs.text(&format!("{CLAUDE}/notes.txt")).as_deref(), Some("mine"));
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")), None);
}

/// A file that cannot be removed keeps its record: the folder is still known to be rundr's.
#[test]
fn a_failed_removal_of_the_file_keeps_the_record() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    run(&fs, false);
    fs.fail_removal("SKILL.md");
    let out = words(&run(&fs, true));
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(out[0].starts_with(&format!("failed {CLAUDE}/SKILL.md")), "{out:?}");
    assert!(fs.text(&format!("{CLAUDE}/{RECORD}")).is_some());
    assert_eq!(look(&fs, CLAUDE), State::Current);
    fs.removals.borrow_mut().clear();
    assert!(words(&run(&fs, true)).iter().all(|l| l.starts_with("removed")));
}

#[test]
fn the_installed_name_is_the_folders_and_only_the_first_unindented_name_changes() {
    let skill = show();
    let text = installed_text(&skill, "rundr");
    assert_eq!(crate::front_matter(&text, "name").as_deref(), Some("rundr-show"));
    assert_eq!(crate::front_matter(&text, "description"), crate::front_matter(skill.text, "description"));
    let note = text.lines().find(|l| l.starts_with("`rundr` here is")).unwrap();
    assert_eq!(text.replacen(&format!("{note}\n"), "", 1).replacen("name: rundr-show", "name: show", 1), skill.text);
    // A nested `name:` (the format's `metadata`), a folded description and a second `name:` are kept; so is a `name:` in the body.
    let nested = Skill { name: "x", description: "d", text: "---\nname: x\nmetadata:\n  name: kept\ndescription: >\n  name: also kept\nname: second\n---\nname: body\n" };
    assert_eq!(installed_text(&nested, "/x/rundr").replacen(&format!("{} here is {}: run it wherever the commands below say {}.\n", "`rundr`", "`/x/rundr`", "`rundr`"), "", 1), "---\nname: rundr-x\nmetadata:\n  name: kept\ndescription: >\n  name: also kept\nname: second\n---\nname: body\n");
}

/// An installed copy always names the absolute path of the rundr that wrote it, `rundr` on PATH or not (one binary writes one text however it was started); a path with anything a shell reads is quoted, and a
/// code span survives a backtick in it. `rundr skill show` prints the same one line when `rundr` on PATH is not this binary, and exactly the embedded text when it is.
#[test]
fn the_copy_always_names_the_path_and_show_names_it_only_when_rundr_on_path_is_another_binary() {
    let skill = show();
    let text = installed_text(&skill, "/opt/rundr/bin/rundr");
    let note = text.lines().find(|l| l.starts_with("`rundr` here is")).unwrap();
    assert_eq!(note, "`rundr` here is `/opt/rundr/bin/rundr`: run it wherever the commands below say `rundr`.");
    assert!(installed_text(&skill, "'/Applications/My App/rundr'").contains("`rundr` here is `'/Applications/My App/rundr'`"));
    assert!(installed_text(&skill, "'/a`b/rundr'").contains("`` '/a`b/rundr' ``"));
    let on_path = This::new("/opt/rundr/bin/rundr".into(), |_| Some("/opt/rundr/bin/rundr".into()), Build { version: "0.0.0".into(), time: 1 });
    let elsewhere = This::new("/opt/rundr/bin/rundr".into(), |_| Some("/usr/bin/rundr".into()), Build { version: "0.0.0".into(), time: 1 });
    assert_eq!((on_path.call.as_str(), elsewhere.call.as_str()), ("rundr", "/opt/rundr/bin/rundr"));
    assert_eq!(shown_text(&skill, Some(&on_path)), skill.text, "exactly what is embedded");
    assert_eq!(shown_text(&skill, None), skill.text);
    let shown = shown_text(&skill, Some(&elsewhere));
    let line = shown.lines().find(|l| l.starts_with("`rundr` here is")).unwrap();
    assert_eq!(installed_text(&skill, &elsewhere.quoted).lines().find(|l| l.starts_with("`rundr` here is")), Some(line), "the line an installed copy has");
    assert_eq!(shown.replacen(&format!("{line}\n"), "", 1), skill.text, "and nothing else differs");
    assert!(shown.starts_with("---\nname: show\n"), "the name is the skill's, not the folder's");
}

/// On a real folder, with real threads: the lock lets one writer at a time in, and the one that waited finds the work done.
#[cfg(unix)]
#[test]
fn two_writers_take_turns_and_the_second_finds_it_done() {
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".codex")).unwrap();
    let state = tempfile::tempdir().unwrap();
    let lock = state.path().join("skills.lock");
    let inside = AtomicUsize::new(0);
    let wrote = AtomicUsize::new(0);
    let at = Where::new(home.path());
    let t = this();
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let lines = locked(&lock, Duration::from_secs(20), || {
                    assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0, "two writers at once");
                    let job = Job { fs: &RealFs, at: &at, skills: all(), this: Some(&t) };
                    let lines = super::install(&job);
                    std::thread::sleep(Duration::from_millis(20));
                    inside.fetch_sub(1, Ordering::SeqCst);
                    lines
                })
                .unwrap()
                .0;
                if lines.iter().any(|l| l.verb == Verb::Wrote) {
                    wrote.fetch_add(1, Ordering::SeqCst);
                } else {
                    assert_eq!(words(&lines)[0].split(" (").last(), Some("already current)"));
                }
            });
        }
    });
    assert_eq!(wrote.load(Ordering::SeqCst), 1, "written once");
    assert_eq!(std::fs::read_to_string(home.path().join(".agents/skills/rundr-show/SKILL.md")).unwrap(), want());
    // A writer that cannot get the lock in time says so and writes nothing.
    let held = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock).unwrap();
    held.lock().unwrap();
    let e = locked(&lock, Duration::from_millis(100), || unreachable!()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::WouldBlock);
}

/// Where the file system cannot lock (no lock manager), the work goes on unlocked and the answer says so; any other error is still an error, and a held lock still makes the second wait.
#[test]
fn a_file_system_that_cannot_lock_runs_the_work_unlocked_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let file = std::fs::File::create(dir.path().join("lock")).unwrap();
    let no_locks = |code: i32| move |_: &std::fs::File| Err(std::fs::TryLockError::Error(io::Error::from_raw_os_error(code)));
    #[cfg(target_os = "linux")]
    for code in [37, 38, 95] {
        let (ran, held) = locked_by(&file, Duration::from_millis(50), || "ran", no_locks(code)).unwrap();
        assert_eq!((ran, held), ("ran", false), "errno {code}");
    }
    let (ran, held) = locked_by(&file, Duration::from_millis(50), || "ran", |f: &std::fs::File| f.try_lock()).unwrap();
    assert_eq!((ran, held), ("ran", true), "a file system that locks is locked");
    let denied = locked_by(&file, Duration::from_millis(50), || "ran", no_locks(13));
    assert_eq!(denied.unwrap_err().raw_os_error(), Some(13), "permission denied is not 'cannot lock'");
}

/// Temporary names are only one write's: many writes of one file at once all succeed and leave nothing behind.
#[cfg(unix)]
#[test]
fn concurrent_writes_of_one_file_use_names_of_their_own() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("SKILL.md");
    std::thread::scope(|s| {
        for i in 0..8 {
            let path = &path;
            s.spawn(move || {
                for _ in 0..20 {
                    RealFs.write_atomic(path, format!("writer {i}\n").repeat(500).as_bytes()).unwrap();
                }
            });
        }
    });
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.lines().all(|l| l == text.lines().next().unwrap()), "a mixed file");
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1, "a temporary file was left");
}

#[cfg(unix)]
#[test]
fn a_real_home_end_to_end() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    let t = this();
    for marker in [".claude", ".codex", ".pi"] {
        std::fs::create_dir(home.path().join(marker)).unwrap();
    }
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut run = |args: &[&str]| {
        out.clear();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let at = Some(Where::new(home.path()));
        let code = cli::run(&args, &mut cli::Io { out: &mut out, err: &mut err, at, fs: &RealFs, this: Some(&t), lock: None, setting: None });
        (code, String::from_utf8_lossy(&out).into_owned())
    };
    let shared = home.path().join(".agents/skills/rundr-show");
    let claude = home.path().join(".claude/skills/rundr-show");
    let (code, said) = run(&["install"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("wrote ~/.agents/skills/rundr-show/SKILL.md (new)") && said.contains("wrote ~/.claude/skills/rundr-show/SKILL.md (new)"), "{said}");
    assert!(!said.contains(".pi"), "Pi reads the shared folder: {said}");
    assert_eq!(std::fs::read_to_string(shared.join("SKILL.md")).unwrap(), want());
    assert_eq!(std::fs::metadata(shared.join("SKILL.md")).unwrap().permissions().mode() & 0o777, 0o644);
    assert_eq!(std::fs::read_dir(shared.parent().unwrap()).unwrap().count(), all().len(), "one folder for each skill");
    assert!(std::fs::read_dir(&shared).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("rundr-tmp")));
    // Only the agents' folders that were there, and the two skills folders that were written, are in the home.
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 4);
    assert!(run(&["status"]).1.contains("rundr-show  current"));
    assert!(run(&["install"]).1.contains("left alone ~/.agents/skills/rundr-show (already current)"));
    // A hand edit survives both commands.
    std::fs::write(shared.join("SKILL.md"), "mine").unwrap();
    assert!(run(&["install"]).1.contains("changed by hand"));
    let (_, said) = run(&["uninstall"]);
    assert!(said.contains("left alone ~/.agents/skills/rundr-show (changed by hand)") && said.contains("removed ~/.claude/skills/rundr-show (the empty folder)"), "{said}");
    assert_eq!(std::fs::read_to_string(shared.join("SKILL.md")).unwrap(), "mine");
    // Put rundr's text back by hand (the record still matches it): uninstall removes exactly what rundr wrote.
    std::fs::write(shared.join("SKILL.md"), want()).unwrap();
    let (code, said) = run(&["uninstall"]);
    assert_eq!(code, 0);
    assert!(said.contains("removed ~/.agents/skills/rundr-show (the empty folder)"), "{said}");
    assert!(!shared.exists() && !claude.exists());
    assert_eq!(run(&["uninstall"]).1, "nothing of rundr's was found in any skills folder\n");
    // A link at the target is never followed.
    let elsewhere = home.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &claude).unwrap();
    assert!(run(&["install"]).1.contains("a symbolic link"));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}

/// A record by a rundr at `exe` of the build `time`, for a skill this build does not carry.
fn rundrs_at(fs: &Fake, dir: &str, text: &str, exe: &str, time: u64) {
    fs.file(&format!("{dir}/SKILL.md"), text);
    let record = Record { wrote: hash(text.as_bytes()), replacing: None, exe: Some(exe.to_owned()), build: Some(Build { version: "0.0.0".into(), time }) };
    fs.file(&format!("{dir}/{RECORD}"), &record.text());
}

/// A skill an earlier build wrote and this build no longer carries is found by its record, not by this build's table: uninstall removes it while it is as rundr wrote it, install removes it when the rundr
/// that wrote it is gone from its path; the one of a rundr that is still there (older or newer: it would write it again), a person's edit and what has no record stay on install (the last is not mentioned).
#[test]
fn a_skill_this_build_no_longer_carries_is_found_by_its_record() {
    const DIR: &str = "/h/.claude/skills";
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.file("/opt/new/rundr", "a binary");
    rundrs_at(&fs, &format!("{DIR}/rundr-retired"), OLD, "/opt/old/rundr", 50);
    rundrs_at(&fs, &format!("{DIR}/rundr-newer"), OLD, "/opt/new/rundr", 500);
    fs.file("/opt/beside/rundr", "an older binary that is still installed");
    rundrs_at(&fs, &format!("{DIR}/rundr-beside"), OLD, "/opt/beside/rundr", 50);
    rundrs_at(&fs, &format!("{DIR}/rundr-edited"), OLD, "/opt/old/rundr", 50);
    fs.file(&format!("{DIR}/rundr-edited/SKILL.md"), "mine");
    fs.file(&format!("{DIR}/rundr-mine/SKILL.md"), "a skill of my own that happens to start with rundr-");
    let before = fs.snapshot();
    let out = words(&run(&fs, false));
    assert!(out.contains(&format!("removed {DIR}/rundr-retired/SKILL.md (as rundr wrote it)")), "{out:?}");
    assert!(out.contains(&format!("left alone {DIR}/rundr-newer (written by another rundr, newer or the same build)")), "{out:?}");
    assert!(out.contains(&format!("left alone {DIR}/rundr-beside (written by another rundr that is still on this machine)")), "it would write it again at its next start: {out:?}");
    assert!(fs.text(&format!("{DIR}/rundr-beside/SKILL.md")).is_some());
    assert!(out.contains(&format!("left alone {DIR}/rundr-edited (changed by hand)")), "{out:?}");
    assert!(!out.iter().any(|l| l.contains("rundr-mine")), "no record: not rundr's, not mentioned: {out:?}");
    assert!(!fs.snapshot().keys().any(|k| k.starts_with(format!("{DIR}/rundr-retired"))), "install removed it");
    assert!(fs.text(&format!("{DIR}/rundr-newer/SKILL.md")).is_some() && fs.text(&format!("{DIR}/rundr-edited/SKILL.md")).as_deref() == Some("mine"));
    // Uninstall removes the newer build's too (it is still as rundr wrote it), whatever this build embeds, and still leaves a person's edit and what is not rundr's.
    let out = words(&run(&fs, true));
    assert!(out.contains(&format!("removed {DIR}/rundr-newer/SKILL.md (as rundr wrote it)")), "{out:?}");
    assert!(out.contains(&format!("left alone {DIR}/rundr-edited (changed by hand)")), "{out:?}");
    assert_eq!(fs.text(&format!("{DIR}/rundr-mine/SKILL.md")).as_deref(), Some("a skill of my own that happens to start with rundr-"));
    assert_eq!(fs.text(&format!("{DIR}/rundr-edited/SKILL.md")).as_deref(), Some("mine"));
    let _ = before;
}

/// The `board` skill that an earlier rundr installed (this rundr no longer carries it): install removes the copy that is as that rundr wrote it, found by its record and never by its name; a copy of the same name a
/// person made (no record) and one a person edited are left; `status` does not count it as a missing or an outdated skill; the window's start (`Keep`) cleans it up although every skill it does carry is current;
/// uninstall removes it too.
#[test]
fn the_board_skill_an_earlier_rundr_installed_is_removed_and_is_not_counted_as_missing() {
    const OLD_BOARD: &str = "---\nname: rundr-board\ndescription: old\n---\nold\n";
    let fs = Fake::default();
    fs.dir("/h/.claude");
    fs.dir("/h/.codex");
    fs.dir("/h/.config/opencode");
    run(&fs, false);
    let (ours, edited, theirs) = ("/h/.claude/skills/rundr-board", "/h/.agents/skills/rundr-board", "/h/.config/opencode/skills/rundr-board");
    rundrs_at(&fs, ours, OLD_BOARD, "/opt/old/rundr", 50);
    rundrs_at(&fs, edited, OLD_BOARD, "/opt/old/rundr", 50);
    fs.file(&format!("{edited}/SKILL.md"), "the person's edit of it");
    fs.file(&format!("{theirs}/SKILL.md"), "a skill of the person's own, called the same, with no record");
    let (at, t) = (at(), this());
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    let shelf = |root: &str| shelves(&job).into_iter().find(|s| s.root == Path::new(root)).unwrap();
    // Status: the skills this rundr carries are current, whatever else is in the folder; the folder is still one a start has something to do in.
    for root in ["/h/.claude/skills", "/h/.agents/skills"] {
        let shelf = shelf(root);
        assert_eq!((shelf.worst(), shelf.states.len()), (State::Current, 1), "{root}: the dropped skill is not a missing one");
    }
    assert!(shelf("/h/.claude/skills").wants_writing(), "a start of the window removes it");
    assert!(!shelf("/h/.agents/skills").wants_writing(), "an edited copy is not touched, so there is nothing to do there");
    let out = words(&super::install(&job));
    assert!(out.contains(&format!("removed {ours}/SKILL.md (as rundr wrote it)")), "{out:?}");
    assert!(out.contains(&format!("left alone {edited} (changed by hand)")), "{out:?}");
    assert!(!out.iter().any(|l| l.contains("opencode")), "no record: not rundr's, not mentioned: {out:?}");
    assert!(fs.text(&format!("{ours}/SKILL.md")).is_none());
    assert_eq!(fs.text(&format!("{edited}/SKILL.md")).as_deref(), Some("the person's edit of it"));
    assert!(fs.text(&format!("{theirs}/SKILL.md")).is_some());
    assert!(!shelf("/h/.claude/skills").wants_writing());
    // Uninstall: the same, and what is rundr's own current skill goes too.
    rundrs_at(&fs, ours, OLD_BOARD, "/opt/old/rundr", 50);
    let out = words(&super::uninstall(&job));
    assert!(out.contains(&format!("removed {ours}/SKILL.md (as rundr wrote it)")), "{out:?}");
    assert_eq!(fs.text(&format!("{edited}/SKILL.md")).as_deref(), Some("the person's edit of it"));
    assert!(fs.text(&format!("{theirs}/SKILL.md")).is_some());
}

/// A folder that a variable moves is also visited where it is when the variable is not set (an earlier run, started without it, wrote there): uninstall removes what rundr wrote in both; install writes
/// in neither (no agent is written for these folders now).
#[test]
fn uninstall_visits_the_default_folder_and_the_moved_one() {
    let fs = Fake::default();
    let (moved, default) = ("/x/xdg/crush/skills/rundr-show", "/h/.config/crush/skills/rundr-show");
    let at = Where::new(HOME).with("XDG_CONFIG_HOME", "/x/xdg");
    let t = this();
    let job = Job { fs: &fs, at: &at, skills: &only_show(), this: Some(&t) };
    // Earlier runs, one with the variable unset and one with it set.
    rundrs(&fs, default, OLD, Some(50));
    rundrs(&fs, moved, OLD, Some(50));
    fs.dir("/x/xdg/crush");
    assert!(fs.text(&format!("{default}/SKILL.md")).is_some() && fs.text(&format!("{moved}/SKILL.md")).is_some());
    let out = words(&super::install(&job));
    assert!(out.iter().all(|l| !l.contains("crush")), "install does not write there: {out:?}");
    let out = words(&super::uninstall(&job));
    assert!(out.iter().any(|l| l.starts_with(&format!("removed {default}/SKILL.md"))), "{out:?}");
    assert!(out.iter().any(|l| l.starts_with(&format!("removed {moved}/SKILL.md"))), "{out:?}");
    assert!(!fs.snapshot().keys().any(|k| k.ends_with("SKILL.md")));
}

/// An environment value that is empty or not absolute is ignored (the XDG rule): `.config` would be a folder in whatever directory a command runs in.
#[test]
fn an_empty_or_relative_environment_value_is_ignored() {
    use std::ffi::OsString;
    assert_eq!(crate::agents::absolute(Some(OsString::from("/x/xdg"))), Some(PathBuf::from("/x/xdg")));
    for bad in ["", ".config", "xdg/config", "~/.config"] {
        assert_eq!(crate::agents::absolute(Some(OsString::from(bad))), None, "{bad:?}");
    }
    assert_eq!(crate::agents::absolute(None), None);
}

/// The lock belongs to the home folder it guards: two `RUNDR_HOME`s writing one home take one lock; two homes, two; without a runtime folder, rundr's own.
#[test]
fn the_lock_is_named_by_the_home_it_guards() {
    let (state_a, state_b, run) = (Path::new("/a/rundr"), Path::new("/b/rundr"), Path::new("/run/user/1000"));
    assert_eq!(crate::wire::lock_file(Path::new("/h"), state_a, Some(run)), crate::wire::lock_file(Path::new("/h"), state_b, Some(run)));
    assert_ne!(crate::wire::lock_file(Path::new("/h"), state_a, Some(run)), crate::wire::lock_file(Path::new("/h2"), state_a, Some(run)));
    assert!(crate::wire::lock_file(Path::new("/h"), state_a, Some(run)).starts_with(run));
    assert_eq!(crate::wire::lock_file(Path::new("/h"), state_a, None), Path::new("/a/rundr/skills.lock"));
}

/// The build is a pair: a later version wins whatever the time, then a later time.
#[test]
fn a_build_is_newer_by_version_and_then_by_time() {
    let b = |v: &str, t: u64| Build { version: v.to_owned(), time: t };
    assert!(b("0.1.0", 1).newer_than(&b("0.0.9", 999)));
    assert!(b("0.0.0", 2).newer_than(&b("0.0.0", 1)));
    assert!(!b("0.0.0", 1).newer_than(&b("0.0.0", 1)), "equal is not newer");
    assert_eq!(Build::parse(&b("0.0.0", 7).text()), Some(b("0.0.0", 7)));
    assert_eq!(Build::parse("1234"), None, "the earlier format's single number says nothing");
}

/// A record that does not name its rundr or its build (the first format, a record of the earlier shape) is replaced by any build; one that names a rundr that is gone is too.
#[test]
fn a_record_that_does_not_say_which_rundr_wrote_it_is_replaced() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    rundrs(&fs, CLAUDE, OLD, None);
    assert_eq!(look(&fs, CLAUDE), State::Outdated);
    fs.file(&format!("{CLAUDE}/{RECORD}"), &format!("rundr-skill 1\nwrote: {}\nbuild: 12345\n", hash(OLD.as_bytes())));
    assert_eq!(look(&fs, CLAUDE), State::Outdated, "the earlier build field is a single number: it says nothing");
}
