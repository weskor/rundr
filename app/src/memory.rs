//! A project's lead memory, read-only: `MEMORY.md`, the shared `USER.md` and the daily notes (`memory/YYYY-MM-DD.md`, newest
//! first), as the files in the lead's folder say. The lead agent writes them; this only reads them, again when they change
//! on disk. Reading never fails the surface: a missing or empty file says "nothing written yet", a big one is cut and says
//! so, a file that is not UTF-8 is shown with replacement characters and says so, a file that cannot be read says why.

use crate::state::{Overlay, Rundr};
use rundr_lead::project;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A file is shown up to this many bytes (a note this big is not a note; the rest stays on disk).
pub const MAX_BYTES: u64 = 512 * 1024;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// The project's own `MEMORY.md`.
    Memory,
    /// `lead/USER.md`, shared by every project's lead.
    User,
    /// `memory/<day>.md`.
    Day,
}

/// One file of the memory, as it was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Doc {
    pub kind: Kind,
    /// What the list calls it: `MEMORY.md`, `USER.md`, `2026-11-11`.
    pub name: String,
    pub path: PathBuf,
    /// The text; `None` when the file does not exist or has nothing in it.
    pub text: Option<String>,
    /// What is worth saying about how it was read: cut, not UTF-8, unreadable.
    pub notice: Option<String>,
}

impl Doc {
    pub fn is_empty(&self) -> bool {
        self.text.as_deref().is_none_or(|t| t.trim().is_empty())
    }
}

/// `1.5 MB`, `300 KB`.
fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 { format!("{:.1} MB", bytes as f64 / (1024.0 * 1024.0)) } else { format!("{} KB", bytes.div_ceil(1024)) }
}

/// Reads one file as text, defined for every outcome.
pub fn read_doc(kind: Kind, name: &str, path: &Path) -> Doc {
    let doc = |text: Option<String>, notice: Option<String>| Doc { kind, name: name.to_owned(), path: path.to_path_buf(), text, notice };
    let meta = match std::fs::metadata(path) {
        Ok(m) => m,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return doc(None, None),
        Err(e) => return doc(None, Some(format!("cannot be read: {e}"))),
    };
    if !meta.is_file() {
        return doc(None, Some("is not a file".to_owned()));
    }
    let mut bytes = match std::fs::File::open(path).and_then(|f| {
        use std::io::Read;
        let mut buf = Vec::new();
        f.take(MAX_BYTES).read_to_end(&mut buf)?;
        Ok(buf)
    }) {
        Ok(b) => b,
        Err(e) => return doc(None, Some(format!("cannot be read: {e}"))),
    };
    let mut notes: Vec<String> = Vec::new();
    if meta.len() > MAX_BYTES {
        notes.push(format!("Showing the first {} of {}: the rest is on disk.", size(MAX_BYTES), size(meta.len())));
        // The cut must not split a character: back up to the last whole one (lossy conversion would show a stray mark).
        while !bytes.is_empty() && std::str::from_utf8(&bytes).is_err_and(|e| e.error_len().is_none()) {
            bytes.pop();
        }
    }
    let text = match String::from_utf8(bytes) {
        Ok(t) => t,
        Err(e) => {
            notes.push("This file is not valid UTF-8: unreadable bytes are shown as \u{fffd}.".to_owned());
            String::from_utf8_lossy(e.as_bytes()).into_owned()
        }
    };
    let text = (!text.trim().is_empty()).then_some(text);
    doc(text, (!notes.is_empty()).then(|| notes.join(" ")))
}

/// The memory of the project whose lead folder is `dir`: its `MEMORY.md`, the shared `USER.md` (in the folder above) and
/// the daily notes, newest first.
pub fn load(dir: &Path) -> Vec<Doc> {
    let mut docs = vec![read_doc(Kind::Memory, "MEMORY.md", &dir.join("MEMORY.md"))];
    if let Some(parent) = dir.parent() {
        docs.push(read_doc(Kind::User, "USER.md", &parent.join("USER.md")));
    }
    let mut days: Vec<(String, PathBuf)> = std::fs::read_dir(dir.join("memory"))
        .map(|d| d.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")).filter_map(|p| Some((p.file_stem()?.to_string_lossy().into_owned(), p))).collect())
        .unwrap_or_default();
    // Names are dates: newest first by name, which is by date.
    days.sort_by(|a, b| b.0.cmp(&a.0));
    docs.extend(days.into_iter().map(|(name, path)| read_doc(Kind::Day, &name, &path)));
    docs
}

/// Each file's path, modification time and size: what changed between two looks at the memory.
pub type Stamp = Vec<(PathBuf, Option<SystemTime>, u64)>;

/// Where the files are and when they last changed, to see that one did.
pub fn stamp(dir: &Path) -> Stamp {
    let mut paths = vec![dir.join("MEMORY.md")];
    if let Some(parent) = dir.parent() {
        paths.push(parent.join("USER.md"));
    }
    if let Ok(days) = std::fs::read_dir(dir.join("memory")) {
        paths.extend(days.filter_map(|e| e.ok()).map(|e| e.path()).filter(|p| p.extension().is_some_and(|x| x == "md")));
    }
    paths.sort();
    paths.into_iter().map(|p| std::fs::metadata(&p).map_or((p.clone(), None, 0), |m| (p.clone(), m.modified().ok(), m.len()))).collect()
}

/// The files read again if one is not as it was at `seen`, with the stamp they were read at. This is the slow part (every note,
/// each up to [`MAX_BYTES`]): it runs on a thread of its own, never the UI's.
pub fn read_again(dir: &Path, seen: &Stamp) -> Option<(Stamp, Vec<Doc>)> {
    let now = stamp(dir);
    (now != *seen).then(|| (now, load(dir)))
}

/// Whether the editor offered for a file can be started where it would run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Editor {
    /// Not asked yet.
    #[default]
    Unknown,
    /// The core is being asked.
    Asking,
    /// The machine the pane would run on has an editor set (`$VISUAL`, else `$EDITOR`).
    Set,
    /// None is set there, or it cannot be asked, or the files are not on that machine: no action is offered.
    Unavailable,
}

/// What the memory surface shows.
#[derive(Default)]
pub struct Memory {
    /// The project's id (empty: none), its name, and its lead folder.
    pub project: String,
    pub name: String,
    pub dir: PathBuf,
    pub docs: Vec<Doc>,
    /// The files were read at least once (until then the surface says it is reading).
    pub loaded: bool,
    /// The file shown, by name.
    pub selected: String,
    pub editor: Editor,
    stamp: Stamp,
    /// A read of the files is running on its thread.
    reading: bool,
}

impl Memory {
    /// An empty view of the memory in `dir` (nothing is read).
    pub fn new(project: &str, name: &str, dir: &Path) -> Memory {
        Memory { project: project.to_owned(), name: name.to_owned(), dir: dir.to_path_buf(), ..Memory::default() }
    }

    pub fn doc(&self) -> Option<&Doc> {
        self.docs.iter().find(|d| d.name == self.selected).or_else(|| self.docs.first())
    }

    /// Shows `docs` (read now). The file shown stays when it is still there.
    pub fn set(&mut self, docs: Vec<Doc>) {
        if !docs.iter().any(|d| d.name == self.selected) {
            // The first with something in it, else the first.
            self.selected = docs.iter().find(|d| !d.is_empty()).or(docs.first()).map(|d| d.name.clone()).unwrap_or_default();
        }
        self.docs = docs;
        self.loaded = true;
    }

    /// Takes what a read found (see [`read_again`]); true when the surface changed.
    pub fn apply(&mut self, read: Option<(Stamp, Vec<Doc>)>) -> bool {
        self.reading = false;
        let Some((stamp, docs)) = read else { return false };
        self.stamp = stamp;
        let changed = !self.loaded || docs != self.docs;
        self.set(docs);
        changed
    }
}

/// The shell script a pane runs to open a file in the person's editor, the way `git` does: the editor setting may have arguments
/// or be quoted (`code -w`, `'/opt/My Editor/ed' --wait`), so the shell reads it, and the file is a separate argument, so any
/// name is safe. It is read where the pane runs, from the environment the pane has; with none, it ends (it would otherwise try
/// to run the note itself).
const EDIT: &str = "ed=${VISUAL:-$EDITOR}; [ -n \"$ed\" ] || { echo \"no editor: set VISUAL or EDITOR\" >&2; exit 1; }; eval \"$ed \\\"\\$1\\\"\"";

impl Rundr {
    /// `memory.open`: opens the memory view of a project (default: the project of the shown space). The files are read off the
    /// UI thread: the view says it is reading until they are.
    pub fn open_memory(&mut self, named: Option<&str>) -> Result<serde_json::Value, String> {
        let project = match named {
            Some(id) => self.project_by_id(id).ok_or_else(|| format!("no project {id:?}"))?,
            None => self.focused_project()?,
        };
        let home = crate::settings::home_dir();
        // The memory is where the lead's folder is (or will be): with none yet nothing is written.
        let dir = project::folder(&home, &project, false)?;
        self.memory = Memory::new(&project.id, &project.name, &dir);
        self.open_overlay(Overlay::Memory);
        self.read_memory();
        self.ask_editor();
        Ok(serde_json::json!({ "project": project.id }))
    }

    /// Reads the files again on a thread of its own, unless a read is already running. The thread says nothing when none changed.
    fn read_memory(&mut self) {
        if crate::scenes::requested() || self.memory.reading || self.memory.dir.as_os_str().is_empty() {
            return;
        }
        self.memory.reading = true;
        let (project, dir, seen) = (self.memory.project.clone(), self.memory.dir.clone(), self.memory.stamp.clone());
        self.host.spawn("rundr-memory", move |host| {
            let read = read_again(&dir, &seen);
            host.post(move |s, _| s.memory_read(&project, read));
        });
    }

    fn memory_read(&mut self, project: &str, read: Option<(Stamp, Vec<Doc>)>) {
        if self.memory.project == project {
            self.memory.apply(read);
        }
    }

    /// Run from the poll: the open memory surface reads its files again (off the UI thread, and only when one changed on disk).
    /// Always false: what arrives is drawn when it does.
    pub fn memory_changed(&mut self) -> bool {
        if self.overlays.iter().any(|o| matches!(o, Overlay::Memory)) {
            self.read_memory();
        }
        false
    }

    /// Asks the core, once per opening, whether the editor can be started where the pane would run: an editor is set in the
    /// environment of the machine the lead's space is on, and that is this one (the files are here). Until it says so no action is offered.
    pub(crate) fn ask_editor(&mut self) {
        if crate::scenes::requested() {
            // A scene has no core: it takes the person's own environment for the answer.
            self.memory.editor = if ["VISUAL", "EDITOR"].iter().any(|k| std::env::var(k).is_ok_and(|e| !e.trim().is_empty())) { Editor::Set } else { Editor::Unavailable };
            return;
        }
        let Some(space) = self.lead_space(&self.memory.project) else {
            self.memory.editor = Editor::Unavailable;
            return;
        };
        let (Some(core), None) = (self.core.clone(), self.machine_of(&space)) else {
            self.memory.editor = Editor::Unavailable;
            return;
        };
        self.memory.editor = Editor::Asking;
        let project = self.memory.project.clone();
        self.host.spawn("rundr-editor", move |host| {
            use base64::Engine;
            let said = core.call_timeout("machine.exec", serde_json::json!({ "line": "printf %s \"${VISUAL:-$EDITOR}\"", "timeout": 10 }), std::time::Duration::from_secs(15)).ok();
            let set = said.filter(|r| r["code"] == 0 && r["timed_out"] != true).and_then(|r| base64::engine::general_purpose::STANDARD.decode(r["stdout"].as_str()?).ok()).is_some_and(|b| !String::from_utf8_lossy(&b).trim().is_empty());
            host.post(move |s, _| {
                if s.memory.project == project {
                    s.memory.editor = if set { Editor::Set } else { Editor::Unavailable };
                }
            });
        });
    }

    /// Whether the action to open the shown file in the editor is offered: an editor is set where it would run, and the file exists.
    pub fn can_edit_memory(&self) -> bool {
        self.memory.editor == Editor::Set && self.memory.doc().is_some_and(|d| d.text.is_some())
    }

    /// The file shown, opened in the person's editor in a terminal pane in the lead's space.
    pub fn edit_memory_file(&mut self, tx: &mut rune::Tx) {
        if !self.can_edit_memory() {
            return;
        }
        let Some(doc) = self.memory.doc().cloned() else { return };
        let Some(space) = self.lead_space(&self.memory.project) else {
            self.toast("No lead space yet", "Start the project's lead first: its space is where the editor opens.", true, None);
            return;
        };
        self.close_overlay();
        self.run("space.select", serde_json::json!({ "id": space }), tx);
        let argv = ["sh", "-c", EDIT, "sh", &doc.path.to_string_lossy()];
        self.run("pane.split", serde_json::json!({ "direction": "right", "argv": argv }), tx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-memory-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("lead/api/memory")).unwrap();
        dir.join("lead/api")
    }

    #[test]
    fn the_memory_lists_the_project_file_the_shared_one_and_the_days_newest_first() {
        let dir = temp("list");
        std::fs::write(dir.join("MEMORY.md"), "# api\n- builds with cargo\n").unwrap();
        std::fs::write(dir.parent().unwrap().join("USER.md"), "Prefers short answers.\n").unwrap();
        for day in ["2026-11-09", "2026-11-11", "2026-11-10"] {
            std::fs::write(dir.join("memory").join(format!("{day}.md")), format!("notes of {day}\n")).unwrap();
        }
        std::fs::write(dir.join("memory/ideas.txt"), "not a note").unwrap();
        let docs = load(&dir);
        assert_eq!(docs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>(), ["MEMORY.md", "USER.md", "2026-11-11", "2026-11-10", "2026-11-09"]);
        assert_eq!(docs[0].text.as_deref(), Some("# api\n- builds with cargo\n"));
        assert!(docs.iter().all(|d| d.notice.is_none()));
    }

    #[test]
    fn nothing_written_a_big_file_and_a_file_that_is_not_utf8_each_have_an_outcome() {
        let dir = temp("outcomes");
        let docs = load(&dir);
        assert!(docs.iter().all(|d| d.is_empty() && d.notice.is_none()), "no files: nothing written yet, not an error");
        std::fs::write(dir.join("MEMORY.md"), "   \n\n").unwrap();
        assert!(read_doc(Kind::Memory, "MEMORY.md", &dir.join("MEMORY.md")).is_empty(), "only white space is nothing written too");
        // A big file is cut at a character and says how much is shown.
        let big = "é".repeat(MAX_BYTES as usize);
        std::fs::write(dir.join("MEMORY.md"), &big).unwrap();
        let d = read_doc(Kind::Memory, "MEMORY.md", &dir.join("MEMORY.md"));
        assert!(d.text.as_deref().unwrap().len() as u64 <= MAX_BYTES && !d.text.as_deref().unwrap().contains('\u{fffd}'), "cut on a character boundary");
        assert!(d.notice.as_deref().unwrap().contains("Showing the first 512 KB of 1.0 MB"), "{:?}", d.notice);
        // Bytes that are not UTF-8 are shown as replacement characters, and it says so.
        std::fs::write(dir.join("MEMORY.md"), b"ok \xff\xfe still ok").unwrap();
        let d = read_doc(Kind::Memory, "MEMORY.md", &dir.join("MEMORY.md"));
        assert!(d.text.as_deref().unwrap().contains("still ok") && d.text.as_deref().unwrap().contains('\u{fffd}'));
        assert!(d.notice.as_deref().unwrap().contains("not valid UTF-8"));
        // A folder where a file should be.
        std::fs::remove_file(dir.join("MEMORY.md")).unwrap();
        std::fs::create_dir(dir.join("MEMORY.md")).unwrap();
        assert_eq!(read_doc(Kind::Memory, "MEMORY.md", &dir.join("MEMORY.md")).notice.as_deref(), Some("is not a file"));
    }

    #[test]
    fn the_view_reads_again_when_a_file_changes_on_disk_and_keeps_the_file_it_shows() {
        let dir = temp("reload");
        std::fs::write(dir.join("MEMORY.md"), "first\n").unwrap();
        std::fs::write(dir.join("memory/2026-11-10.md"), "day one\n").unwrap();
        let mut m = Memory { dir: dir.clone(), ..Memory::default() };
        let reload = |m: &mut Memory| {
            let read = read_again(&m.dir, &m.stamp);
            m.apply(read)
        };
        assert!(reload(&mut m), "the first read shows the files");
        assert_eq!(m.doc().unwrap().name, "MEMORY.md", "the first file with something in it");
        m.selected = "2026-11-10".into();
        assert!(!reload(&mut m), "nothing changed: nothing to redraw");
        // The lead writes today's note and edits the day shown.
        std::fs::write(dir.join("memory/2026-11-11.md"), "day two\n").unwrap();
        std::fs::write(dir.join("memory/2026-11-10.md"), "day one, edited with more words\n").unwrap();
        assert!(reload(&mut m));
        assert_eq!(m.doc().unwrap().text.as_deref(), Some("day one, edited with more words\n"), "the file stays selected and shows its new text");
        assert_eq!(m.docs.iter().filter(|d| d.kind == Kind::Day).map(|d| d.name.as_str()).collect::<Vec<_>>(), ["2026-11-11", "2026-11-10"], "the new note is in the list, newest first");
        // The shown file is deleted: the list falls back to one that is there.
        std::fs::remove_file(dir.join("memory/2026-11-10.md")).unwrap();
        assert!(reload(&mut m));
        assert_eq!(m.doc().unwrap().name, "MEMORY.md");
    }
}
