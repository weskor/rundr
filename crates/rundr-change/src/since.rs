use crate::commits::Source;
use rundr_explain::snapshot::{self, Brief, Kind, Manifest};
use crate::{Change, Views};
use crate::blobs::Blobs;
use crate::{Extra, Loaded};
use rundr_explain::model::ResolvedChange;
use rundr_explain::snapshot::{Capped};
use rundr_explain::worktree;
use rundr_explain::{kinds, store};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;

/// The id of the source's row in the picker, and the argument `change.commit` takes.
pub const STOPPED_ID: &str = "since-stopped";

pub const LOOK_ID: &str = "since-look";

/// "Since your note 14:02": the tree as it was just before a note or a question was sent to an agent, against the tree now. The snapshot is the one a send record points at.
pub const SEND_ID: &str = "since-send";

/// The kind a picker row's id names.
pub fn kind_of_id(id: &str) -> Option<Kind> {
    match id {
        STOPPED_ID => Some(Kind::Stopped),
        LOOK_ID => Some(Kind::Look),
        SEND_ID => Some(Kind::Send),
        _ => None,
    }
}

pub fn id_of(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => STOPPED_ID,
        Kind::Look => LOOK_ID,
        Kind::Send => SEND_ID,
    }
}

/// What the picker's row calls the source.
pub fn title(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "Since the agent last stopped",
        Kind::Look => "Since my last look",
        Kind::Send => "Since your note",
    }
}

/// What the header's control says: it shares a narrow column with the tree's toggle and the totals, so it is the shorter of the two.
pub fn short_title(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "Since agent stopped",
        Kind::Look => "Since my last look",
        Kind::Send => "Since your note",
    }
}

/// What a reference to the source says ("`[rundr] … on since the agent last stopped`" reads as a sentence).
pub fn words(kind: Kind) -> &'static str {
    match kind {
        Kind::Stopped => "since the agent last stopped",
        Kind::Look => "since my last look",
        Kind::Send => "since your note",
    }
}

/// The time of a snapshot as the person reads it: local, and in UTC at a fixed hour in a scene (which reads the same on every machine and every day).
pub fn clock(at: u64, seams: bool) -> String {
    if seams { snapshot::clock_text(at, at, true) } else { snapshot::clock_text(at, rundr_core::model::now_ms(), false) }
}

/// `14:02` (`at`, the snapshot's time as the person reads it: `clock`) and what the snapshot was for: "since 14:02, when the agent stopped".
pub fn when_text(kind: Kind, at: &str) -> String {
    match kind {
        Kind::Stopped => format!("since {at}, when the agent stopped"),
        Kind::Look => format!("since {at}, when you last looked"),
        Kind::Send => format!("since {at}, when you sent your note"),
    }
}

/// What the picker says of a source with no snapshot.
pub const NOT_RECORDED: &str = "Not recorded yet";

/// What a cap left out of a snapshot, in words, for a caveat mark and the row's tooltip.
pub fn capped_text(c: Capped) -> Option<String> {
    if !c.any() {
        return None;
    }
    let mut parts = Vec::new();
    if c.files_over > 0 {
        parts.push(format!("{} changed {} past the {} the snapshot records, so {} shown against the last commit as a whole", c.files_over, if c.files_over == 1 { "file" } else { "files" }, snapshot::FILES_MAX, if c.files_over == 1 { "it is" } else { "they are" }));
    }
    if c.unkept > 0 {
        parts.push(format!("{} {} over {} KB (or past {} MB in all), kept without a copy of {}, so a change to {} shows as a row with no lines", c.unkept, if c.unkept == 1 { "file" } else { "files" }, snapshot::KEEP_FILE_MAX / 1024, snapshot::KEEP_TOTAL_MAX / (1024 * 1024), if c.unkept == 1 { "its text" } else { "their text" }, if c.unkept == 1 { "it" } else { "them" }));
    }
    Some(format!("The snapshot is capped: {}.", parts.join("; ")))
}

/// What the Changes view knows of the snapshots of a space: the newest of each kind (the picker's rows), and what a scene gives in place of the disk.
#[derive(Default)]
pub struct State {
    pub stopped: Option<Brief>,
    pub look: Option<Brief>,
    /// The send snapshot the person last asked to see changes since ("Show changes" on a note's status): its `taken_at` is the time of the send, not of a snapshot another send shares.
    pub send: Option<Brief>,
    /// The scene's loader: the changes are not read from a snapshot on a disk.
    pub fixed: Option<Fixed>,
}

/// What a scene gives a view for a "Since" source in place of the disk.
pub type Fixed = Arc<dyn Fn(Kind) -> Result<Loaded, String> + Send + Sync>;

impl State {
    pub fn brief(&self, kind: Kind) -> Option<&Brief> {
        match kind {
            Kind::Stopped => self.stopped.as_ref(),
            Kind::Look => self.look.as_ref(),
            Kind::Send => self.send.as_ref(),
        }
    }

    pub fn set(&mut self, brief: Brief) {
        match brief.kind {
            Kind::Stopped => self.stopped = Some(brief),
            Kind::Look => self.look = Some(brief),
            Kind::Send => self.send = Some(brief),
        }
    }
}

/// Which snapshot a load reads against: the newest of a kind, or the one with this id (a reload of what is shown).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Want {
    pub kind: Kind,
    pub id: Option<String>,
}

pub fn missing(kind: Kind) -> String {
    format!("No snapshot is recorded for \u{201c}{}\u{201d} yet. It is taken {}.", title(kind), match kind {
        Kind::Stopped => "when an agent of this space stops working",
        Kind::Look => "when you close or hide the Changes panel",
        Kind::Send => "when you send a note or a question to an agent",
    })
}

/// Reads what changed since the snapshot `want` names, against the working tree of `range`, and opens its session under `root` (runs git and reads files;
/// writes nothing in the repository).
pub fn load(range: &ResolvedChange, root: &Path, want: &Want) -> Result<Loaded, String> {
    let repo = Path::new(&range.repo_root);
    let dir = snapshot::dir_for(&rundr_settings::home_dir(), &range.repo_key, &range.repo_root).map_err(|e| e.message)?;
    let manifest = match &want.id {
        Some(id) => snapshot::find(&dir, id),
        None => snapshot::latest(&dir, want.kind),
    }
    .ok_or_else(|| missing(want.kind))?;
    let print = worktree::probe(repo).ok().map(|p| p.print);
    let read = snapshot::load(repo, &dir, &manifest).map_err(|e| e.message)?;
    let mut change = worktree::change_of(range, &read.head);
    change.base = manifest.id.clone();
    change.title = title(want.kind).to_owned();
    let (session, warning) = match store::open_session(root, &change, &read.index) {
        Ok(session) => (Some(session), None),
        Err(e) => (None, Some(e.to_string())),
    };
    let paths: Vec<&str> = read.index.files.iter().map(|f| f.path.as_str()).collect();
    let generated = kinds::generated_by_attrs(repo, &paths);
    let notices = read.notices.iter().map(|n| (n.path.clone(), n.why.clone())).collect();
    let blobs = Blobs::Since { repo: repo.to_owned(), dir, manifest: Arc::new(manifest) };
    Ok(Loaded { change, patch: read.patch, index: read.index, blobs, session, warning, extra: Extra { notices, generated, print } })
}

pub fn capitalised(text: &str) -> String {
    let mut c = text.chars();
    c.next().map_or_else(String::new, |f| f.to_uppercase().chain(c).collect())
}

/// The key of the caveat mark of a capped snapshot.
pub const KEY_CAPPED: &str = "caveat-snapshot";

/// What takes snapshots in flight, by space and kind: a take that is asked for while one is out is one more, after it (the second's tree is the newer).
#[derive(Default)]
pub struct Hub {
    pub out: HashMap<(String, Kind), bool>,
}

impl Hub {
    /// No take is out.
    #[cfg(any(test, feature = "test-support"))]
    pub fn is_idle(&self) -> bool {
        self.out.is_empty()
    }
}

/// Takes a snapshot of the working tree `folder` is in under `home`, and says what it is. Runs git and reads files; writes under `home` only.
pub fn take(folder: &Path, home: &Path, kind: Kind, now_ms: u64) -> Result<Brief, String> {
    let (root, key) = rundr_explain::change::work_tree_of(folder).ok_or("not in a git repository")?;
    let dir = snapshot::dir_for(home, &key, &root.to_string_lossy()).map_err(|e| e.message)?;
    snapshot::take(&root, &dir, kind, now_ms).map(|m| m.brief()).map_err(|e| e.message)
}

/// The newer of two briefs of one kind.
pub fn newer(a: Option<Brief>, b: Option<Brief>) -> Option<Brief> {
    match (a, b) {
        (Some(a), Some(b)) => Some(if a.taken_at >= b.taken_at { a } else { b }),
        (a, b) => a.or(b),
    }
}

impl<V: Views> Change<V> {
    /// Whether the view shows what changed since a snapshot.
    pub fn is_since(&self) -> bool {
        matches!(self.subject.source, Source::Since(_))
    }
    /// Whether the view shows the working tree against something (HEAD, or a snapshot): what is read here is not a commit's, and the disk is watched for it.
    pub fn is_local_tree(&self) -> bool {
        self.is_worktree() || self.is_since()
    }
    /// The snapshot the view is read against.
    pub fn since_manifest(&self) -> Option<&Manifest> {
        match self.subject.blobs.as_ref()? {
            Blobs::Since { manifest, .. } => Some(manifest),
            _ => None,
        }
    }
    /// What a "Since" view was read against, for a reload: the kind and the snapshot's id.
    pub fn since_want(&self) -> Option<Want> {
        let Source::Since(kind) = self.subject.source else { return None };
        Some(Want { kind, id: self.since_manifest().map(|m| m.id.clone()) })
    }
    /// What a cap left out of the snapshot shown, in words.
    pub fn since_capped(&self) -> Option<String> {
        let Source::Since(kind) = self.subject.source else { return None };
        // The manifest the view was read against, or (a scene's) what the picker's row knows of the snapshot.
        let capped = self.since_manifest().map(|m| m.capped).or_else(|| self.all_ref().subject.worktree.since.brief(kind).map(|b| b.capped))?;
        capped_text(capped)
    }
}
