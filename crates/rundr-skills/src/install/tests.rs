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
const SHARED: &str = "/h/.agents/skills/rundr-board";
const CLAUDE: &str = "/h/.claude/skills/rundr-board";
const BUILD: u64 = 100;

fn board() -> Skill {
    find("board").unwrap()
}

fn want() -> String {
    installed_text(&board(), None)
}

fn at() -> Where {
    Where::new(HOME)
}

fn words(lines: &[Line]) -> Vec<String> {
    lines.iter().map(|l| format!("{} {} ({})", l.verb.words(), l.path.display(), l.why)).collect()
}

fn go(fs: &Fake, exe: Option<&str>, build: u64, uninstall: bool) -> Vec<Line> {
    let at = at();
    let job = Job { fs, at: &at, skills: all(), exe, build };
    if uninstall { super::uninstall(&job) } else { super::install(&job) }
}

fn run(fs: &Fake, uninstall: bool) -> Vec<Line> {
    go(fs, None, BUILD, uninstall)
}

fn look(fs: &Fake, dir: &str) -> State {
    inspect(fs, Path::new(dir), &want(), BUILD).state
}

fn record(fs: &Fake, dir: &str) -> Record {
    Record::parse(&fs.text(&format!("{dir}/{RECORD}")).unwrap()).unwrap()
}

/// What rundr of an earlier build wrote: the text and a record that says so.
fn rundrs(fs: &Fake, dir: &str, text: &str, build: Option<u64>) {
    fs.file(&format!("{dir}/SKILL.md"), text);
    fs.file(&format!("{dir}/{RECORD}"), &Record { wrote: hash(text.as_bytes()), replacing: None, build }.text());
}

const OLD: &str = "---\nname: rundr-board\ndescription: old\n---\nold\n";

#[test]
fn absent_installs_then_is_current_then_uninstalls() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let first = words(&run(&fs, false));
    assert_eq!(first.len(), 2, "{first:?}");
    assert!(first[1].starts_with(&format!("wrote {CLAUDE}/SKILL.md")), "{first:?}");
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")), Some(want()));
    let rec = record(&fs, CLAUDE);
    assert_eq!((rec.wrote, rec.replacing, rec.build), (hash(want().as_bytes()), None, Some(BUILD)));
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
    assert_eq!(record(&fs, CLAUDE), Record { wrote: hash(want().as_bytes()), replacing: None, build: Some(BUILD) });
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
        let job = Job { fs: &fs, at: &at, skills: all(), exe: None, build: BUILD };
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
    let job = Job { fs: &fs, at: &at, skills: all(), exe: None, build: BUILD };
    let steps = plan(&job, false);
    fs.file(&format!("{CLAUDE}/SKILL.md"), "mine");
    let before = fs.snapshot();
    assert!(words(&apply(&job, &steps))[0].starts_with("left alone"));
    assert_eq!(fs.snapshot(), before);
}

/// Two builds on one machine do not overwrite each other for ever: a text of a newer build is left alone, an older or equal build's is replaced.
#[test]
fn a_text_written_by_a_newer_build_is_left_alone() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    go(&fs, Some("'/new build/rundr'"), 200, false);
    let newer = fs.snapshot();
    let out = words(&go(&fs, None, 100, false));
    assert_eq!(out, [format!("left alone {CLAUDE} (written by a newer rundr)")]);
    assert_eq!(fs.snapshot(), newer);
    assert_eq!(look(&fs, CLAUDE), State::Newer);
    // An equal build replaces (the copy says how to call this binary, and that changed), and so does a newer one.
    assert!(words(&go(&fs, None, 200, false))[1].contains("replaced"));
    assert_eq!(fs.text(&format!("{CLAUDE}/SKILL.md")), Some(want()));
    assert!(words(&go(&fs, Some("/x/rundr"), 300, false))[1].contains("replaced"));
    // The same text from a newer build is current, not "newer".
    assert_eq!(inspect(&fs, Path::new(CLAUDE), &installed_text(&board(), Some("/x/rundr")), 100).state, State::Current);
    // Uninstall removes rundr's text whatever build wrote it.
    assert!(words(&go(&fs, None, 100, true)).iter().all(|l| l.starts_with("removed")));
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
    fs.file(&format!("{CLAUDE}/SKILL.md"), "---\nname: rundr-board\n---\nmine\n");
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
    fs.dir("/dotfiles/board");
    fs.link(CLAUDE, "/dotfiles/board");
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
    assert_eq!(written, ["/h/.agents/skills/rundr-board/SKILL.md", "/h/.claude/skills/rundr-board/SKILL.md", "/h/.gemini/config/skills/rundr-board/SKILL.md", "/h/.hermes/skills/rundr-board/SKILL.md", "/h/.qoder/skills/rundr-board/SKILL.md"]);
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
    let old = "/h/.pi/agent/skills/rundr-board";
    fs.file(&format!("{old}/SKILL.md"), OLD);
    fs.file(&format!("{old}/{RECORD}"), &format!("{}\n", hash(OLD.as_bytes())));
    fs.file("/h/.config/opencode/skills/rundr-board/SKILL.md", "an opencode skill of my own, with no record");
    let out = words(&run(&fs, true));
    assert!(out.iter().any(|l| l.starts_with(&format!("removed {old}"))), "{out:?}");
    assert!(fs.text("/h/.config/opencode/skills/rundr-board/SKILL.md").is_some(), "not rundr's");
    // Install writes nothing into a folder no agent is written for.
    let fs = Fake::default();
    fs.dir("/h/.pi");
    run(&fs, false);
    assert!(fs.snapshot().keys().all(|k| !k.starts_with("/h/.pi/agent")));
}

/// `status` and the row say a folder is not read when its variable is set: it is where Claude Code's settings were, and where its skills are is not documented.
#[test]
fn a_documented_variable_moves_the_marker_and_the_unread_folder_says_so() {
    let fs = Fake::default();
    fs.dir("/x/codex");
    let at = Where::new(HOME).with("CODEX_HOME", "/x/codex");
    let job = Job { fs: &fs, at: &at, skills: all(), exe: None, build: BUILD };
    let out = words(&super::install(&job));
    assert!(out[0].contains(SHARED), "Codex is where CODEX_HOME says: {out:?}");
    let fs = Fake::default();
    fs.dir("/h/.codex");
    let job = Job { fs: &fs, at: &at, skills: all(), exe: None, build: BUILD };
    assert!(super::install(&job).is_empty(), "~/.codex is not Codex while CODEX_HOME is set");
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let at = Where::new(HOME).with("CLAUDE_CONFIG_DIR", "/x/claude");
    let job = Job { fs: &fs, at: &at, skills: all(), exe: None, build: BUILD };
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
    assert!(fs.text("/dotfiles/skills/rundr-board/SKILL.md").is_some());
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
    let skill = board();
    let text = installed_text(&skill, None);
    assert_eq!(crate::front_matter(&text, "name").as_deref(), Some("rundr-board"));
    assert_eq!(crate::front_matter(&text, "description"), crate::front_matter(skill.text, "description"));
    assert_eq!(text.replacen("name: rundr-board", "name: board", 1), skill.text);
    // A nested `name:` (the format's `metadata`), a folded description and a second `name:` are kept; so is a `name:` in the body.
    let nested = Skill { name: "x", description: "d", text: "---\nname: x\nmetadata:\n  name: kept\ndescription: >\n  name: also kept\nname: second\n---\nname: body\n" };
    assert_eq!(installed_text(&nested, None), "---\nname: rundr-x\nmetadata:\n  name: kept\ndescription: >\n  name: also kept\nname: second\n---\nname: body\n");
}

/// The copy says how to call this binary when `rundr` on PATH is not it: one line after the front matter, the path quoted for a shell; the next install replaces it when that changes.
#[test]
fn the_copy_says_how_to_call_rundr_when_plain_rundr_is_not_this_binary() {
    let skill = board();
    assert_eq!(installed_text(&skill, Some("rundr")), installed_text(&skill, None));
    let text = installed_text(&skill, Some("'/Applications/My App/rundr'"));
    let note = text.lines().find(|l| l.contains("here is")).unwrap();
    assert!(note.starts_with("`rundr` here is `'/Applications/My App/rundr'`"), "{note}");
    assert_eq!(text.replacen(&format!("{note}\n"), "", 1), installed_text(&skill, None));
    assert!(installed_text(&skill, Some("'/a`b/rundr'")).contains("`` '/a`b/rundr' ``"));
    // The path changes: the copy is outdated, and an equal build replaces it.
    let fs = Fake::default();
    fs.dir("/h/.claude");
    go(&fs, None, BUILD, false);
    let out = words(&go(&fs, Some("/opt/rundr"), BUILD, false));
    assert!(out[1].contains("replaced"), "{out:?}");
    assert!(fs.text(&format!("{CLAUDE}/SKILL.md")).unwrap().contains("`rundr` here is `/opt/rundr`"));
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
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                let lines = locked(&lock, Duration::from_secs(20), || {
                    assert_eq!(inside.fetch_add(1, Ordering::SeqCst), 0, "two writers at once");
                    let job = Job { fs: &RealFs, at: &at, skills: all(), exe: None, build: BUILD };
                    let lines = super::install(&job);
                    std::thread::sleep(Duration::from_millis(20));
                    inside.fetch_sub(1, Ordering::SeqCst);
                    lines
                })
                .unwrap();
                if lines.iter().any(|l| l.verb == Verb::Wrote) {
                    wrote.fetch_add(1, Ordering::SeqCst);
                } else {
                    assert_eq!(words(&lines)[0].split(" (").last(), Some("already current)"));
                }
            });
        }
    });
    assert_eq!(wrote.load(Ordering::SeqCst), 1, "written once");
    assert_eq!(std::fs::read_to_string(home.path().join(".agents/skills/rundr-board/SKILL.md")).unwrap(), want());
    // A writer that cannot get the lock in time says so and writes nothing.
    let held = std::fs::OpenOptions::new().create(true).write(true).truncate(false).open(&lock).unwrap();
    held.lock().unwrap();
    let e = locked(&lock, Duration::from_millis(100), || unreachable!()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::WouldBlock);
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
    for marker in [".claude", ".codex", ".pi"] {
        std::fs::create_dir(home.path().join(marker)).unwrap();
    }
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut run = |args: &[&str]| {
        out.clear();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let at = Some(Where::new(home.path()));
        let code = cli::run(&args, &mut cli::Io { out: &mut out, err: &mut err, at, fs: &RealFs, exe: None, build: BUILD, state: None });
        (code, String::from_utf8_lossy(&out).into_owned())
    };
    let shared = home.path().join(".agents/skills/rundr-board");
    let claude = home.path().join(".claude/skills/rundr-board");
    let (code, said) = run(&["install"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("wrote ~/.agents/skills/rundr-board/SKILL.md (new)") && said.contains("wrote ~/.claude/skills/rundr-board/SKILL.md (new)"), "{said}");
    assert!(!said.contains(".pi"), "Pi reads the shared folder: {said}");
    assert_eq!(std::fs::read_to_string(shared.join("SKILL.md")).unwrap(), want());
    assert_eq!(std::fs::metadata(shared.join("SKILL.md")).unwrap().permissions().mode() & 0o777, 0o644);
    assert_eq!(std::fs::read_dir(shared.parent().unwrap()).unwrap().count(), 1);
    assert!(std::fs::read_dir(&shared).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("rundr-tmp")));
    // Only the agents' folders that were there, and the two skills folders that were written, are in the home.
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 4);
    assert!(run(&["status"]).1.contains("rundr-board  current"));
    assert!(run(&["install"]).1.contains("left alone ~/.agents/skills/rundr-board (already current)"));
    // A hand edit survives both commands.
    std::fs::write(shared.join("SKILL.md"), "mine").unwrap();
    assert!(run(&["install"]).1.contains("changed by hand"));
    let (_, said) = run(&["uninstall"]);
    assert!(said.contains("left alone ~/.agents/skills/rundr-board (changed by hand)") && said.contains("removed ~/.claude/skills/rundr-board (the empty folder)"), "{said}");
    assert_eq!(std::fs::read_to_string(shared.join("SKILL.md")).unwrap(), "mine");
    // Put rundr's text back by hand (the record still matches it): uninstall removes exactly what rundr wrote.
    std::fs::write(shared.join("SKILL.md"), want()).unwrap();
    let (code, said) = run(&["uninstall"]);
    assert_eq!(code, 0);
    assert!(said.contains("removed ~/.agents/skills/rundr-board (the empty folder)"), "{said}");
    assert!(!shared.exists() && !claude.exists());
    assert_eq!(run(&["uninstall"]).1, "nothing of rundr's was found in any skills folder\n");
    // A link at the target is never followed.
    let elsewhere = home.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &claude).unwrap();
    assert!(run(&["install"]).1.contains("a symbolic link"));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}
