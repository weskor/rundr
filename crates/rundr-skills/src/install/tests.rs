use std::cell::RefCell;
use std::collections::BTreeMap;

use super::*;
use crate::{all, cli, find};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Node {
    File(Vec<u8>),
    Dir,
    Link(PathBuf),
}

/// A disk in memory: paths to nodes, no ambient state.
#[derive(Default)]
struct Fake(RefCell<BTreeMap<PathBuf, Node>>);

impl Fake {
    fn dir(&self, p: &str) {
        let mut m = self.0.borrow_mut();
        for a in Path::new(p).ancestors().filter(|a| a.parent().is_some()) {
            m.insert(a.to_path_buf(), Node::Dir);
        }
    }
    fn file(&self, p: &str, text: &str) {
        self.dir(Path::new(p).parent().unwrap().to_str().unwrap());
        self.0.borrow_mut().insert(p.into(), Node::File(text.as_bytes().to_vec()));
    }
    fn link(&self, p: &str, to: &str) {
        self.dir(Path::new(p).parent().unwrap().to_str().unwrap());
        self.0.borrow_mut().insert(p.into(), Node::Link(to.into()));
    }
    fn text(&self, p: &str) -> Option<String> {
        match self.0.borrow().get(Path::new(p)) {
            Some(Node::File(b)) => Some(String::from_utf8_lossy(b).into_owned()),
            _ => None,
        }
    }
    fn snapshot(&self) -> BTreeMap<PathBuf, Node> {
        self.0.borrow().clone()
    }
    fn resolve(&self, p: &Path) -> PathBuf {
        let mut p = p.to_path_buf();
        // A link in any ancestor leads to the folder it names.
        for _ in 0..4 {
            let hit = p.ancestors().find_map(|a| match self.0.borrow().get(a) {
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
        match self.0.borrow().get(&at) {
            None => Kind::Absent,
            Some(Node::File(_)) => Kind::File,
            Some(Node::Dir) => Kind::Dir,
            Some(Node::Link(_)) => Kind::Link,
        }
    }
    fn is_dir(&self, p: &Path) -> bool {
        matches!(self.0.borrow().get(&self.resolve(p)), Some(Node::Dir))
    }
    fn read(&self, p: &Path) -> io::Result<Vec<u8>> {
        match self.0.borrow().get(&self.resolve(p)) {
            Some(Node::File(b)) => Ok(b.clone()),
            _ => Err(io::ErrorKind::NotFound.into()),
        }
    }
    fn list(&self, d: &Path) -> io::Result<Vec<String>> {
        let d = self.resolve(d);
        Ok(self.0.borrow().keys().filter(|k| k.parent() == Some(&d)).map(|k| k.file_name().unwrap().to_string_lossy().into_owned()).collect())
    }
    fn create_dir_all(&self, d: &Path) -> io::Result<()> {
        let d = self.resolve(d);
        let mut m = self.0.borrow_mut();
        for a in d.ancestors().filter(|a| a.parent().is_some()) {
            if matches!(m.get(a), Some(Node::File(_))) {
                return Err(io::Error::other("a file is in the way"));
            }
            m.entry(a.to_path_buf()).or_insert(Node::Dir);
        }
        Ok(())
    }
    fn write_atomic(&self, p: &Path, b: &[u8]) -> io::Result<()> {
        let at = self.resolve(p.parent().unwrap()).join(p.file_name().unwrap());
        self.0.borrow_mut().insert(at, Node::File(b.to_vec()));
        Ok(())
    }
    fn remove_file(&self, p: &Path) -> io::Result<()> {
        let at = self.resolve(p.parent().unwrap()).join(p.file_name().unwrap());
        self.0.borrow_mut().remove(&at).map(|_| ()).ok_or_else(|| io::ErrorKind::NotFound.into())
    }
    fn remove_dir(&self, d: &Path) -> io::Result<()> {
        if !self.list(d)?.is_empty() {
            return Err(io::Error::other("not empty"));
        }
        let at = self.resolve(d);
        self.0.borrow_mut().remove(&at);
        Ok(())
    }
}

const HOME: &str = "/h";
const DIR: &str = "/h/.claude/skills/rundr-board";

fn claude() -> &'static Agent {
    agents::find("claude").unwrap()
}

fn board() -> Skill {
    find("board").unwrap()
}

fn run(fs: &Fake, uninstall: bool) -> Vec<Line> {
    let steps = plan(fs, Path::new(HOME), claude(), all(), uninstall);
    apply(fs, &steps)
}

fn words(lines: &[Line]) -> Vec<String> {
    lines.iter().map(|l| format!("{} {} ({})", l.verb.words(), l.path.display(), l.why)).collect()
}

fn installed_files(fs: &Fake) -> (Option<String>, Option<String>) {
    (fs.text(&format!("{DIR}/SKILL.md")), fs.text(&format!("{DIR}/{RECORD}")))
}

fn rundrs_old(fs: &Fake, text: &str) {
    fs.file(&format!("{DIR}/SKILL.md"), text);
    fs.file(&format!("{DIR}/{RECORD}"), &format!("{}\n", hash(text.as_bytes())));
}

#[test]
fn absent_installs_then_is_current_then_uninstalls() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    let first = words(&run(&fs, false));
    assert_eq!(first.len(), 2, "{first:?}");
    assert!(first[1].starts_with(&format!("wrote {DIR}/SKILL.md")), "{first:?}");
    let (file, record) = installed_files(&fs);
    assert_eq!(file.as_deref(), Some(installed_text(&board()).as_str()));
    assert_eq!(record.unwrap().trim(), hash(installed_text(&board()).as_bytes()));
    let before = fs.snapshot();
    assert_eq!(words(&run(&fs, false)), [format!("left alone {DIR} (already current)")]);
    assert_eq!(fs.snapshot(), before);
    let out = words(&run(&fs, true));
    assert_eq!(out.len(), 3, "{out:?}");
    assert!(out.iter().all(|l| l.starts_with("removed")));
    assert_eq!(fs.text(&format!("{DIR}/SKILL.md")), None);
    assert_eq!(fs.snapshot().keys().filter(|k| k.starts_with(DIR)).count(), 0);
    assert_eq!(words(&run(&fs, true)), [format!("left alone {DIR} (not installed)")]);
}

#[test]
fn rundrs_older_text_untouched_is_replaced() {
    let fs = Fake::default();
    rundrs_old(&fs, "---\nname: rundr-board\ndescription: old\n---\nold\n");
    let out = words(&run(&fs, false));
    assert!(out[1].contains("replaced rundr's older text"), "{out:?}");
    let (file, record) = installed_files(&fs);
    assert_eq!(file.as_deref(), Some(installed_text(&board()).as_str()));
    assert_eq!(record.unwrap().trim(), hash(installed_text(&board()).as_bytes()));
    // A stopped install (the record is there, the file is not) is finished.
    fs.remove_file(Path::new(&format!("{DIR}/SKILL.md"))).unwrap();
    assert_eq!(inspect(&fs, Path::new(DIR), &installed_text(&board())), State::Outdated);
}

#[test]
fn a_file_the_person_changed_is_never_overwritten_or_removed() {
    let fs = Fake::default();
    fs.dir("/h/.claude");
    run(&fs, false);
    let mine = format!("{}\nmy own line\n", installed_text(&board()));
    fs.file(&format!("{DIR}/SKILL.md"), &mine);
    let before = fs.snapshot();
    for uninstall in [false, true] {
        assert_eq!(words(&run(&fs, uninstall)), [format!("left alone {DIR} (changed by hand)")]);
        assert_eq!(fs.snapshot(), before);
    }
    assert_eq!(fs.text(&format!("{DIR}/SKILL.md")), Some(mine));
}

#[test]
fn a_folder_rundr_did_not_make_is_left_alone() {
    let fs = Fake::default();
    fs.file(&format!("{DIR}/SKILL.md"), "---\nname: rundr-board\n---\nmine\n");
    let before = fs.snapshot();
    for uninstall in [false, true] {
        assert_eq!(words(&run(&fs, uninstall)), [format!("left alone {DIR} (a folder rundr did not make)")]);
        assert_eq!(fs.snapshot(), before);
    }
    // A file at the name is no better.
    let fs = Fake::default();
    fs.file(DIR, "x");
    assert_eq!(inspect(&fs, Path::new(DIR), "t"), State::NotRundrs);
}

#[test]
fn a_link_at_the_target_is_not_followed() {
    let fs = Fake::default();
    fs.dir("/dotfiles/board");
    fs.link(DIR, "/dotfiles/board");
    let before = fs.snapshot();
    for uninstall in [false, true] {
        assert_eq!(words(&run(&fs, uninstall)), [format!("left alone {DIR} (a symbolic link)")]);
        assert_eq!(fs.snapshot(), before);
    }
}

#[test]
fn no_agent_folder_writes_nothing() {
    let fs = Fake::default();
    fs.dir("/h/other");
    let before = fs.snapshot();
    for uninstall in [false, true] {
        let out = words(&run(&fs, uninstall));
        assert_eq!(out.len(), 1);
        assert!(out[0].starts_with("left alone /h/.claude (Claude Code is not on this machine"), "{out:?}");
        assert_eq!(fs.snapshot(), before);
    }
    // An agent with no verified folder gets nothing either.
    let fake = Agent { key: "x", name: "X", launch: None, folder: None };
    assert_eq!(plan(&fs, Path::new(HOME), &fake, all(), false)[0].why, "rundr does not know how to teach x");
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
    fs.file(&format!("{DIR}/notes.txt"), "mine");
    let out = words(&run(&fs, true));
    assert!(out.last().unwrap().starts_with(&format!("left alone {DIR} (the folder holds other files")), "{out:?}");
    assert_eq!(fs.text(&format!("{DIR}/notes.txt")).as_deref(), Some("mine"));
    assert_eq!(installed_files(&fs), (None, None));
}

#[test]
fn the_installed_name_is_the_folders_and_nothing_else_changes() {
    let skill = board();
    let text = installed_text(&skill);
    assert_eq!(crate::front_matter(&text, "name").as_deref(), Some("rundr-board"));
    assert_eq!(crate::front_matter(&text, "description"), crate::front_matter(skill.text, "description"));
    assert_eq!(text.replacen("name: rundr-board", "name: board", 1), skill.text);
}

#[cfg(unix)]
#[test]
fn a_real_home_end_to_end() {
    use std::os::unix::fs::PermissionsExt;
    let home = tempfile::tempdir().unwrap();
    std::fs::create_dir(home.path().join(".claude")).unwrap();
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut go = |args: &[&str]| {
        out.clear();
        let args: Vec<String> = args.iter().map(|s| (*s).to_owned()).collect();
        let code = cli::run(&args, &mut cli::Io { out: &mut out, err: &mut err, home: Some(home.path().to_path_buf()), fs: &RealFs });
        (code, String::from_utf8_lossy(&out).into_owned())
    };
    let dir = home.path().join(".claude/skills/rundr-board");
    let (code, said) = go(&["install"]);
    assert_eq!(code, 0, "{said}");
    assert!(said.contains("claude: wrote ~/.claude/skills/rundr-board/SKILL.md (new)"), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("SKILL.md")).unwrap(), installed_text(&board()));
    assert_eq!(std::fs::metadata(dir.join("SKILL.md")).unwrap().permissions().mode() & 0o777, 0o644);
    assert_eq!(std::fs::metadata(&dir).unwrap().permissions().mode() & 0o777 & !0o022, 0o755 & !0o022);
    assert!(!dir.join(".SKILL.md.rundr-tmp").exists());
    // Nothing else of the home was made: only the agent's folder that was there.
    assert_eq!(std::fs::read_dir(home.path()).unwrap().count(), 1);
    assert!(go(&["status"]).1.contains("rundr-board  current"));
    assert!(go(&["install"]).1.contains("left alone ~/.claude/skills/rundr-board (already current)"));
    // A hand edit survives both commands.
    std::fs::write(dir.join("SKILL.md"), "mine").unwrap();
    assert!(go(&["install", "--agent", "claude"]).1.contains("changed by hand"));
    assert!(go(&["uninstall"]).1.contains("changed by hand"));
    assert_eq!(std::fs::read_to_string(dir.join("SKILL.md")).unwrap(), "mine");
    // Put rundr's text back by hand (the record still matches it): uninstall removes exactly what it wrote.
    std::fs::write(dir.join("SKILL.md"), installed_text(&board())).unwrap();
    let (code, said) = go(&["uninstall"]);
    assert_eq!(code, 0);
    assert!(said.contains("removed ~/.claude/skills/rundr-board (the empty folder)"), "{said}");
    assert!(home.path().join(".claude/skills").is_dir() && !dir.exists());
    // A link at the target is never followed.
    let elsewhere = home.path().join("elsewhere");
    std::fs::create_dir(&elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &dir).unwrap();
    assert!(go(&["install"]).1.contains("a symbolic link"));
    assert_eq!(std::fs::read_dir(&elsewhere).unwrap().count(), 0);
}
