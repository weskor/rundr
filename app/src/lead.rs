//! The lead agent and the review of its work: which terminal is the lead and how it is started
//! (and resumed), the poller that watches `work.json` and asks the forge about each active work
//! item, what the app knows of each request (kept across restarts in `reviews.json`), and the
//! news the lead is sent when a state changes. `rundr-lead` does the work behind all of it; this is
//! how the window uses it. Everything blocking (forge calls, `terminal.send`, merging) runs on
//! threads and posts back through `Host`.

use crate::flow::{Node, Station};
use crate::settings::{self, MAX_POLL, MIN_POLL};
use crate::state::{Host, Overlay, Rundr};
use rundr_lead::forge::MergeOutcome;
use rundr_lead::{Agent, Event, Review, ReviewState, WorkItem, forge, registry, workspace};
use rune::Tx;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

/// The label that finds the lead again after a restart: `terminal.list` filters on it, and the
/// app reads it off the records it already has.
pub const ROLE: (&str, &str) = ("rundr.role", "lead");

/// The label that says which project a lead terminal works on (the project's id, `rundr_lead::project`).
use rundr_lead::project::{self, Project};
use rundr_lead::grants::{self, Grants};
use rundr_lead::project_settings::{self, Effective, ProjectSettings, Source};

/// The least time between two tries at news the lead did not get (the polls of all items arrive together).
const RETRY_EVERY: Duration = Duration::from_secs(5);

/// How long a lead just started counts as running before the core lists it.
const STARTING: Duration = Duration::from_secs(15);

/// What the app knows of one work item's request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracked {
    /// The last review that was fetched (or saved by the last run): shown until a newer one arrives.
    pub review: Option<Review>,
    /// Why the last fetch failed; cleared by the next that works. Never turned into a state.
    pub error: Option<String>,
    /// A refresh the person asked for is on its way.
    pub fetching: bool,
}

/// News the lead has not got yet: the core refused it (the lead is blocked, say) or was gone. Kept in
/// `unsent.json`, so it is still tried when rundr is restarted before the lead can hear it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Unsent {
    pub item: String,
    /// The item's project: the news goes to that project's lead only.
    pub project: String,
    /// The state the news was about: when the request has moved on, the news is stale and dropped.
    pub state: ReviewState,
    pub text: String,
    pub attempts: u32,
}

/// Where the lead stands, for the board's top line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeadStatus {
    NotRunning,
    Working,
    NeedsYou,
    /// Finished a turn, not yet looked at.
    Done,
    Idle,
}

impl LeadStatus {
    pub fn label(self) -> &'static str {
        match self {
            LeadStatus::NotRunning => "not running",
            LeadStatus::Working => "working",
            LeadStatus::NeedsYou => "needs you",
            LeadStatus::Done => "done",
            LeadStatus::Idle => "idle",
        }
    }

    /// The word the sidebar's agent marks use.
    pub fn word(self) -> &'static str {
        match self {
            LeadStatus::NotRunning => "",
            LeadStatus::Working => "working",
            LeadStatus::NeedsYou => "blocked",
            LeadStatus::Done => "done",
            LeadStatus::Idle => "idle",
        }
    }
}

/// How urgent an item is: 0 needs the worker (comments, failing checks), then ready to merge, in
/// review, draft, no request (or not looked at yet), and last the ones that are over.
fn rank(review: Option<&Review>) -> (u8, u8) {
    match review.map(|r| r.state) {
        Some(ReviewState::Comments) => (0, 0),
        Some(ReviewState::ChecksFailing) => (0, 1),
        Some(ReviewState::Ready) => (1, 0),
        Some(ReviewState::InReview) => (2, 0),
        Some(ReviewState::Draft) => (3, 0),
        Some(ReviewState::NoRequest) | None => (4, 0),
        Some(ReviewState::Merged | ReviewState::Closed) => (5, 0),
    }
}

/// `w12` as 12, so `w2` comes before `w10`.
fn number(id: &str) -> u64 {
    id.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(u64::MAX)
}

/// The items, most urgent first; equally urgent ones in the order they were started.
pub fn ordered<'a>(items: &'a [WorkItem], tracked: &HashMap<String, Tracked>) -> Vec<&'a WorkItem> {
    let mut out: Vec<&WorkItem> = items.iter().collect();
    out.sort_by_key(|i| (rank(tracked.get(&i.id).and_then(|t| t.review.as_ref())), number(&i.id)));
    out
}

/// The projects with a lead folder: its `ID` file names the project, `REPO` the checkout.
fn lead_folders(home: &Path) -> Vec<crate::tree::ProjectRef> {
    project::folders(home)
        .into_iter()
        .filter_map(|(id, dir)| {
            let repo = std::fs::read_to_string(dir.join("REPO")).ok()?.trim().to_owned();
            let name = Path::new(&repo).file_name()?.to_string_lossy().trim_end_matches(".git").to_owned();
            Some(crate::tree::ProjectRef { id, name, repo })
        })
        .collect()
}

/// The files that decide who may merge: the projects' settings, the global settings and the confirmations.
fn permission_files() -> [PathBuf; 3] {
    let home = settings::home_dir();
    [project_settings::path(&home), settings::file("settings.json"), home.join("merge-grants.json")]
}

/// What `reviews.json` holds: the last review of each item, by id.
fn load_reviews(path: &Path) -> HashMap<String, Review> {
    let Ok(text) = std::fs::read_to_string(path) else { return HashMap::new() };
    serde_json::from_str::<BTreeMap<String, Review>>(&text).map(|m| m.into_iter().collect()).unwrap_or_default()
}

/// Everything the window keeps about the lead and the reviews.
#[derive(Default)]
pub struct Lead {
    /// The active work items (`work.json`), as the poller last read them.
    pub items: Vec<WorkItem>,
    pub tracked: HashMap<String, Tracked>,
    /// `reviews.json` as last written, to write it only when it changes.
    pub written: String,
    pub unsent: Vec<Unsent>,
    /// `unsent.json` as last written.
    pub unsent_written: String,
    /// Projects that have a lead folder (`lead/<slug>/ID`, `REPO`), so they have a header even with nothing open.
    pub folders: Vec<crate::tree::ProjectRef>,
    /// When unsent news was last tried again: one try per round of polls, not one per item.
    pub retried: Option<Instant>,
    /// Items whose news is on its way to the lead now.
    pub sending: HashSet<String>,
    /// Items being merged now.
    pub merging: HashSet<String>,
    /// The leads just started, by project: the address, until the core lists it.
    pub starting: HashMap<String, (String, Instant)>,
    /// What is wrong with `work.json`, shown once.
    pub work_error: Option<String>,
    pub poller: Option<Arc<Poller>>,
    /// The review board's own state: trips under way and the token shown in detail.
    pub flow: crate::flow::Flow,
    /// What decides who may merge: the projects' own settings and what is confirmed. Read from rundr's files when they
    /// change (a scene sets it directly and reads no file).
    pub permissions: Permissions,
    /// Mtimes of the three files `permissions` is read from, to read them only when one changes.
    pub permissions_stamp: Option<[Option<std::time::SystemTime>; 3]>,
    /// The notices about merging asked for outside rundr that were shown: each is shown once while it stays true.
    pub permissions_noticed: HashSet<String>,
    /// The confirmed grants as rundr's own dialogs last wrote them (`None` until first read): a sealed file that says
    /// something else was written by someone who has the key.
    pub grants_known: Option<Grants>,
}

/// The projects' own settings (`projects.json`) and the merging that is confirmed (`merge-grants.json`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Permissions {
    pub projects: BTreeMap<String, ProjectSettings>,
    /// Why `projects.json` does not read: then no project may merge.
    pub error: Option<String>,
    pub grants: Grants,
    /// Why the grants file is not trusted (it exists, and rundr did not write it): then nothing is confirmed.
    pub unsealed: Option<String>,
}

impl Permissions {
    pub fn read(home: &Path) -> Permissions {
        let (projects, status) = (project_settings::load_all(home), grants::status(home));
        let unsealed = match &status {
            grants::Status::Unsealed(why) => Some(why.clone()),
            _ => None,
        };
        let (projects, error) = match projects {
            Ok(p) => (p, None),
            Err(e) => (BTreeMap::new(), Some(e)),
        };
        Permissions { projects, error, grants: status.grants(), unsealed }
    }
}

impl Lead {
    /// Starts from what the last run saved, and from the work items on disk (none in a scene).
    pub fn load() -> Lead {
        if crate::scenes::requested() {
            return Lead::default();
        }
        let home = settings::home_dir();
        let saved = load_reviews(&settings::file("reviews.json"));
        let items: Vec<WorkItem> = registry::load(&home).map(|r| r.active().cloned().collect()).unwrap_or_default();
        let tracked = items.iter().filter_map(|i| saved.get(&i.id).map(|r| (i.id.clone(), Tracked { review: Some(r.clone()), ..Default::default() }))).collect();
        let unsent: Vec<Unsent> = std::fs::read_to_string(settings::file("unsent.json")).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let unsent_written = serde_json::to_string_pretty(&unsent).unwrap_or_default() + "\n";
        let folders = lead_folders(&home);
        Lead { items, tracked, unsent, unsent_written, folders, permissions: Permissions::read(&home), ..Default::default() }
    }

    pub fn item(&self, id: &str) -> Option<&WorkItem> {
        self.items.iter().find(|i| i.id == id)
    }

    pub fn review(&self, id: &str) -> Option<&Review> {
        self.tracked.get(id).and_then(|t| t.review.as_ref())
    }

    pub fn state(&self, id: &str) -> Option<ReviewState> {
        self.review(id).map(|r| r.state)
    }
}

// ---- the lead terminal ---------------------------------------------------------------

/// Claude Code keeps a folder's sessions in `<config>/projects/<the folder with every character
/// that is not a letter or digit turned into "-">/`, one `.jsonl` each.
fn claude_sessions(config: &Path, dir: &Path) -> PathBuf {
    let key: String = dir.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    config.join("projects").join(key)
}

/// Whether Claude Code has a session of `dir` to continue (`claude --continue` with none exits with
/// "No conversation found to continue").
fn claude_has_session(config: &Path, dir: &Path) -> bool {
    let real = std::fs::canonicalize(dir).ok();
    std::iter::once(dir).chain(real.as_deref()).any(|d| {
        std::fs::read_dir(claude_sessions(config, d)).is_ok_and(|mut files| files.any(|f| f.is_ok_and(|f| f.path().extension().is_some_and(|e| e == "jsonl"))))
    })
}

/// The program and arguments that start `agent` in `dir`, continuing its last session there when it has
/// one. Claude Code refuses `--continue` without a session, so it is only passed when one exists; `omp
/// --continue` starts a fresh session when there is none, so it always gets it.
///
/// The project's repository is added to the agent's workspace (`claude --add-dir <repo>`, `omp --add-dir=<repo>`)
/// so the lead can read it from its own folder.
pub fn lead_argv(agent: Agent, dir: &Path, repo: &Path) -> Vec<String> {
    let mut argv = vec![agent.program().to_owned()];
    match agent {
        Agent::Claude => argv.extend(["--add-dir".to_owned(), repo.to_string_lossy().into_owned()]),
        Agent::Omp => argv.push(format!("--add-dir={}", repo.to_string_lossy())),
    }
    let resume = match agent {
        Agent::Omp => true,
        Agent::Claude => {
            let config = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|c| !c.is_empty()).map(PathBuf::from).unwrap_or_else(|| rundr_core::core_bin::home().join(".claude"));
            claude_has_session(&config, dir)
        }
    };
    if resume {
        argv.push("--continue".into());
    }
    argv
}

/// What `lead.open` says when the shown space is not in a repository.
fn not_in_a_repository(space: &str) -> String {
    format!("The shown space ({space}) is not in a git repository: a lead works on one repository. Open the lead from a space in the project it should work on.")
}

/// `t12` (or `m/t12`) as a number to sort by: `t9` comes before `t10`.
fn address_order(address: &str) -> (String, u64) {
    let (machine, local) = address.rsplit_once('/').unwrap_or(("", address));
    (machine.to_owned(), local.trim_start_matches(|c: char| !c.is_ascii_digit()).parse().unwrap_or(u64::MAX))
}

/// A word for a shell command line: as is when it is plain, else in single quotes.
fn sh_quote(word: &str) -> String {
    if !word.is_empty() && word.chars().all(|c| c.is_ascii_alphanumeric() || "_-./:=@%+,".contains(c)) {
        return word.to_owned();
    }
    format!("'{}'", word.replace('\'', "'\\''"))
}

impl Rundr {
    /// The live terminals labelled `rundr.role=lead` and `rundr.project=<project>`, lowest address first (by
    /// number: `t9` before `t10`).
    fn lead_terminals(&self, project: &str) -> Vec<String> {
        let (key, value) = ROLE;
        let label = |r: &Value, k: &str| r.get("labels").and_then(|l| l.get(k)).and_then(Value::as_str).map(str::to_owned);
        let mut found: Vec<String> = self.live.iter().filter(|(_, r)| r["state"] == "live" && label(r, key).as_deref() == Some(value) && label(r, project::LABEL).as_deref() == Some(project)).map(|(a, _)| a.clone()).collect();
        found.sort_by_key(|a| address_order(a));
        found
    }

    /// A project's own settings, as last read.
    pub fn project_settings_of(&self, id: &str) -> ProjectSettings {
        self.lead.permissions.projects.get(id).cloned().unwrap_or_default()
    }

    /// The settings in force for a project: its own over the global ones, merging only where it is confirmed. A
    /// project file that does not read counts as "may not merge" (the CLI refuses in that case too: the two agree).
    pub fn effective_of(&self, id: &str) -> Effective {
        let p = &self.lead.permissions;
        let mut e = self.project_settings_of(id).effective(id, self.settings.lead.agent, self.settings.lead.merge_when_ready, &p.grants);
        if p.error.is_some() {
            e.merge_when_ready = (false, Source::Project);
        }
        e
    }

    /// Reads `projects.json` and the grants again (not in a scene).
    pub fn refresh_permissions(&mut self) {
        if crate::scenes::requested() {
            return;
        }
        self.lead.permissions = Permissions::read(&settings::home_dir());
        self.lead.permissions_stamp = Some(permission_files().map(|f| settings::mtime(&f)));
    }

    /// The poll's turn: when a file that decides who may merge changed, reads it, and says so when a file asked for merging
    /// that rundr's own dialogs did not confirm, or the grants were written by anyone else. Not in a scene.
    pub fn check_permissions(&mut self) {
        if crate::scenes::requested() {
            return;
        }
        if self.lead.permissions_stamp == Some(permission_files().map(|f| settings::mtime(&f))) {
            return;
        }
        self.refresh_permissions();
        let p = self.lead.permissions.clone();
        let name = |id: &str| self.lead.folders.iter().find(|f| f.id == id).map_or_else(|| id.strip_suffix("/.git").unwrap_or(id).rsplit('/').next().unwrap_or(id).to_owned(), |f| f.name.clone());
        let mut notices: Vec<(String, String, String)> = Vec::new();
        for (id, s) in &p.projects {
            if s.merge_when_ready == Some(true) && !p.grants.projects.contains(id) {
                notices.push((format!("project:{id}"), format!("{}: merging is asked for", name(id)), format!("projects.json says {}'s lead may merge, but that was not turned on in Project settings, so it is off. Turn it on there if you meant it.", name(id))));
            }
        }
        if self.settings.lead.merge_when_ready && !p.grants.global {
            notices.push(("global".into(), "Merging asked for in a file".into(), "settings.json says leads may merge, but that was not turned on in Settings, so it is off. Turn it on there if you meant it.".into()));
        }
        if let Some(why) = &p.unsealed {
            notices.push(("unsealed".into(), "Merge permissions changed".into(), format!("The file that holds them ({why}) is not rundr's: nothing is allowed to merge until you turn it on again in Project settings or Settings.")));
        }
        match (&self.lead.grants_known, p.unsealed.is_none()) {
            (Some(known), true) if *known != p.grants => notices.push((format!("changed:{:?}", p.grants), "Merge permissions changed".into(), "The confirmed permissions are not the ones rundr last wrote. Check Project settings and Settings.".into())),
            (None, true) => self.lead.grants_known = Some(p.grants.clone()),
            _ => {}
        }
        let now: HashSet<String> = notices.iter().map(|n| n.0.clone()).collect();
        for (key, title, body) in notices {
            if self.lead.permissions_noticed.insert(key) {
                self.toast(title, body, true, None);
            }
        }
        self.lead.permissions_noticed.retain(|k| now.contains(k));
    }

    /// The grants on disk are what rundr's own dialogs just wrote.
    pub fn accept_grants(&mut self) {
        self.refresh_permissions();
        self.lead.grants_known = Some(self.lead.permissions.grants.clone());
    }

    /// Saves a project's own settings (in a scene: only in memory). Pressing Allow is what confirms merging for the project.
    pub fn save_project_settings(&mut self, project: &Project, s: ProjectSettings) -> Result<(), String> {
        if crate::scenes::requested() {
            let p = &mut self.lead.permissions;
            if s.merge_when_ready == Some(true) { p.grants.projects.insert(project.id.clone()) } else { p.grants.projects.remove(&project.id) };
            p.projects.insert(project.id.clone(), s);
            return Ok(());
        }
        project_settings::save(&settings::home_dir(), project, &s)?;
        self.accept_grants();
        Ok(())
    }

    /// The project of a lead terminal (its `rundr.project` label), if it is one.
    pub fn lead_project_of(&self, address: &str) -> Option<String> {
        let r = self.live.get(address)?;
        let label = |k: &str| r.get("labels").and_then(|l| l.get(k)).and_then(Value::as_str);
        (label(ROLE.0) == Some(ROLE.1)).then(|| label(project::LABEL).map(str::to_owned)).flatten()
    }

    /// Whether the agent runs in a terminal: its foreground program is an agent (or it reports a status, which
    /// only agents do), not the shell the agent was started from and falls back to when it ends. A terminal
    /// just started counts while the agent is still starting.
    pub fn agent_runs(&self, address: &str) -> bool {
        if self.lead.starting.values().any(|(a, at)| a == address && at.elapsed() < STARTING) {
            return true;
        }
        self.live.get(address).is_some_and(|r| r["program"]["agent"] == true || r["status"].as_str().is_some_and(|w| !w.is_empty()))
    }

    /// The lead of `project`: its labelled terminal that runs the agent (the lowest address when several do;
    /// the others are left alone), else the one just started and not listed yet. A labelled terminal that shows
    /// a shell is not the lead any more (`lead_shell`). Another project's lead is never it.
    pub fn lead_address(&self, project: &str) -> Option<String> {
        self.lead_terminals(project).into_iter().find(|a| self.agent_runs(a)).or_else(|| {
            let (address, at) = self.lead.starting.get(project)?;
            (at.elapsed() < STARTING && !self.live.contains_key(address)).then(|| address.clone())
        })
    }

    /// A terminal labelled as `project`'s lead whose agent has ended: it shows a shell, and the lead can be
    /// started in it again.
    pub fn lead_shell(&self, project: &str) -> Option<String> {
        self.lead_terminals(project).into_iter().find(|a| !self.agent_runs(a))
    }

    pub fn lead_status(&self, project: &str) -> LeadStatus {
        let Some(address) = self.lead_address(project) else { return LeadStatus::NotRunning };
        let word = self.model.status(&address).or_else(|| self.live.get(&address).and_then(|r| r["status"].as_str()));
        match word {
            Some("working") => LeadStatus::Working,
            Some("blocked") => LeadStatus::NeedsYou,
            Some("done") => LeadStatus::Done,
            _ => LeadStatus::Idle,
        }
    }

    /// A project known by its id: a repository the sidebar shows (a space, a work item, a lead folder).
    pub fn project_by_id(&self, id: &str) -> Option<Project> {
        let tree = self.tree();
        let g = tree.groups.iter().find(|g| g.id == id)?;
        (!g.repo.is_empty()).then(|| Project { id: g.id.clone(), name: g.repo_name.clone(), repo: PathBuf::from(&g.repo) })
    }

    /// What the sidebar calls a project now (`tree::Group::label`: the name of the space it is named after, else the
    /// repository folder's), for what is shown to the person. The project's own `name` stays the repository folder's: the
    /// names of its lead folder and worktrees come from it, and must not change when a space is renamed.
    pub fn project_label(&self, id: &str, fallback: &str) -> String {
        self.tree().groups.iter().find(|g| g.id == id).map_or_else(|| fallback.to_owned(), |g| g.label.clone())
    }

    /// The name of a lead's own space: `Lead · <the project's name in the sidebar>`.
    pub fn lead_space_name(&self, project: &Project) -> String {
        format!("Lead \u{b7} {}", self.project_label(&project.id, &project.name))
    }

    /// The project `lead.open` works on when none is named: the focused terminal's own project if it is a lead, else
    /// the project the shown space is placed in, in the tree (where it lives, not which pane is focused).
    pub fn focused_project(&self) -> Result<Project, String> {
        if let Some(id) = self.focused_address().and_then(|a| self.lead_project_of(&a)) {
            return self.project_by_id(&id).ok_or_else(|| "no folder is known for this lead's project".to_owned());
        }
        let space = self.model.active_space().ok_or("no space is shown: open one in the project first")?;
        let tree = self.tree();
        let here = tree.groups.iter().find(|g| g.rows.iter().any(|r| r.space.as_deref() == Some(space.id.as_str())));
        match here {
            Some(g) if !g.repo.is_empty() => Ok(Project { id: g.id.clone(), name: g.repo_name.clone(), repo: PathBuf::from(&g.repo) }),
            _ => Err(not_in_a_repository(&self.model.space_name(space, &self.home()))),
        }
    }

    /// The space a project's lead terminal is in (running, or showing the shell its agent left).
    pub fn lead_space(&self, project: &str) -> Option<String> {
        let address = self.lead_address(project).or_else(|| self.lead_shell(project))?;
        self.model.pane_of(&address).and_then(|p| self.model.space_of(&p)).map(|sp| sp.id.clone())
    }

    /// `lead.open`: shows the lead of a project (`project`, a project id; else the project of the shown space; when
    /// that is not in a git repository it says so and starts nothing). Shows its terminal; when its agent has
    /// ended (a labelled terminal showing a shell), starts the agent there again; when there is no lead
    /// terminal, starts the lead in its project folder in a space named `Lead · <project>` (the name the sidebar shows the project by). Either way the
    /// agent continues its last session in that folder when it has one.
    pub fn open_lead(&mut self, named: Option<&str>) -> Result<Value, String> {
        let project = match named {
            Some(id) => self.project_by_id(id).ok_or_else(|| format!("no project {id:?}"))?,
            None => self.focused_project()?,
        };
        if let Some(address) = self.lead_address(&project.id) {
            self.focus_agent(&address);
            return Ok(json!({ "terminal": address, "project": project.id, "started": false }));
        }
        let scene = crate::scenes::requested();
        let dir = if scene {
            // A scene touches no files: the folder is only named.
            project::folder(&settings::home_dir(), &project, false)?
        } else {
            let exe = std::env::current_exe().map_err(|e| format!("cannot find the rundr program: {e}"))?;
            let dir = workspace::scaffold(&settings::home_dir(), &exe, &project)?;
            if !self.lead.folders.iter().any(|f| f.id == project.id) {
                self.lead.folders.push(crate::tree::ProjectRef { id: project.id.clone(), name: project.name.clone(), repo: project.repo.to_string_lossy().into_owned() });
            }
            dir
        };
        let argv = lead_argv(self.effective_of(&project.id).agent.0, &dir, &project.repo);
        if let Some(address) = self.lead_shell(&project.id) {
            let line = format!("cd {} && {}", sh_quote(&dir.to_string_lossy()), argv.iter().map(|w| sh_quote(w)).collect::<Vec<_>>().join(" "));
            if !scene {
                let core = self.core.clone().ok_or("not connected to the core")?;
                let target = address.clone();
                self.host.spawn("rundr-lead-start", move |host| {
                    if let Err(e) = core.call("terminal.send", json!({ "terminal": target, "text": line })) {
                        host.post(move |s, _| s.toast("Could not start the lead again", format!("{e:#}"), true, None));
                    }
                });
            }
            self.lead.starting.insert(project.id.clone(), (address.clone(), Instant::now()));
            self.focus_agent(&address);
            return Ok(json!({ "terminal": address, "project": project.id, "started": true, "restarted": true }));
        }
        let labels = [ROLE, (project::LABEL, project.id.as_str())];
        let started = self.new_space(&self.lead_space_name(&project), Some(dir.to_string_lossy().into_owned()), None, Some(argv), None, None, &labels)?;
        if let Some(address) = started["terminal"].as_str() {
            self.lead.starting.insert(project.id.clone(), (address.to_owned(), Instant::now()));
        }
        Ok(json!({ "terminal": started["terminal"], "space": started["space"], "project": project.id, "started": true }))
    }

    // ---- the poller ------------------------------------------------------------------

    /// Starts the thread that watches `work.json` and polls the forge. Not in a scene, which has no files.
    pub fn start_review_poller(&mut self) {
        if self.lead.poller.is_some() || crate::scenes::requested() {
            return;
        }
        let poller = Arc::new(Poller::new(self.settings.lead.poll_seconds));
        self.lead.poller = Some(poller.clone());
        self.sync_finals();
        let home = settings::home_dir();
        self.host.spawn("rundr-review", move |host| watch(poller, host, home));
    }

    /// Tells the poller how often to poll (settings changed).
    pub fn poll_interval_changed(&self) {
        if let Some(poller) = &self.lead.poller {
            poller.set_interval(self.settings.lead.poll_seconds);
        }
    }

    /// Tells the poller which items are over (merged, closed): they are not polled again.
    fn sync_finals(&self) {
        if let Some(poller) = &self.lead.poller {
            poller.set_finals(self.lead.tracked.iter().filter(|(_, t)| t.review.as_ref().is_some_and(|r| r.state.is_final())).map(|(id, _)| id.clone()).collect());
        }
    }

    /// `review.refresh`: polls now, one item or all.
    pub fn refresh_reviews(&mut self, id: Option<&str>) -> Result<Value, String> {
        if let Some(id) = id
            && self.lead.item(id).is_none()
        {
            return Err(format!("no work item {id:?}"));
        }
        // With no poller (a scene) nothing will answer, so nothing is marked as on its way.
        if let Some(poller) = &self.lead.poller {
            for item in &self.lead.items {
                if id.is_none_or(|i| i == item.id) {
                    self.lead.tracked.entry(item.id.clone()).or_default().fetching = true;
                }
            }
            poller.refresh(id);
        }
        Ok(json!({ "refreshing": id.unwrap_or("all") }))
    }

    /// The poller read `work.json`.
    pub fn work_loaded(&mut self, result: Result<Vec<WorkItem>, String>, tx: &mut Tx) {
        match result {
            Ok(items) => {
                self.lead.work_error = None;
                if items == self.lead.items {
                    return;
                }
                self.colours_on_control(tx);
                // A new item enters the board from its lead.
                let new: Vec<String> = items.iter().filter(|i| self.lead.item(&i.id).is_none()).map(|i| i.id.clone()).collect();
                for id in new {
                    let state = self.lead.state(&id);
                    self.lead.flow.moved(&id, Node::Lead, Node::At(Station::of(state)), state, tx.clock());
                }
                let ids: HashSet<&str> = items.iter().map(|i| i.id.as_str()).collect();
                self.lead.tracked.retain(|id, _| ids.contains(id.as_str()));
                self.lead.unsent.retain(|u| ids.contains(u.item.as_str()));
                self.lead.items = items;
                self.save_reviews();
                self.save_unsent();
                self.sync_finals();
            }
            Err(error) => {
                if self.lead.work_error.as_ref() != Some(&error) {
                    self.toast("The work list cannot be read", error.clone(), true, None);
                    self.lead.work_error = Some(error);
                }
            }
        }
    }

    /// A poll of `id`'s request came back: keep it, tell the lead if the state moved, remember it.
    pub fn review_arrived(&mut self, id: &str, result: Result<Review, String>, tx: &mut Tx) {
        let Some(item) = self.lead.item(id).cloned() else { return };
        let tracked = self.lead.tracked.entry(id.to_owned()).or_default();
        tracked.fetching = false;
        // Whether what the review surface shows of the request differs from the last poll's: an error is not a change.
        let mut changed = false;
        match result {
            Err(error) => tracked.error = Some(error),
            Ok(review) => {
                tracked.error = None;
                changed = tracked.review.as_ref().map(crate::item_review::load_key) != Some(crate::item_review::load_key(&review));
                // What was saved by the last run counts too: a change while rundr was closed is news.
                let event = rundr_lead::transition(tracked.review.as_ref(), &review);
                let before = tracked.review.as_ref().map(|r| r.state);
                tracked.review = Some(review.clone());
                // The item's token travels from the station it stood at to the one its request is at now.
                let (from, to) = (Station::of(before), Station::of(Some(review.state)));
                if from != to {
                    self.lead.flow.moved(id, Node::At(from), Node::At(to), Some(review.state), tx.clock());
                }
                // The card's state colour and the sidebar's mark move on the control spring.
                self.colours_on_control(tx);
                self.save_reviews();
                self.sync_finals();
                if let Some(event) = event {
                    self.review_news(&item, &review, event, tx.clock());
                }
            }
        }
        // The review surface of this item, if open, reads the change again if the request (or, as it checks, the worktree) changed.
        self.item_review_changed(id, changed);
        self.retry_when_due();
    }

    /// Tries again at what the lead did not get: at most once per `RETRY_EVERY` (the polls of all items
    /// arrive together), and when the terminal list says the lead runs again.
    pub fn retry_when_due(&mut self) {
        if self.lead.unsent.is_empty() {
            return;
        }
        if self.lead.retried.is_none_or(|at| at.elapsed() > RETRY_EVERY) {
            self.lead.retried = Some(Instant::now());
            self.retry_unsent();
        }
    }

    /// Writes `reviews.json` when it changed (the last review of each active item).
    pub fn save_reviews(&mut self) {
        let reviews: BTreeMap<&str, &Review> = self.lead.tracked.iter().filter_map(|(id, t)| t.review.as_ref().map(|r| (id.as_str(), r))).collect();
        let text = serde_json::to_string_pretty(&reviews).unwrap_or_default() + "\n";
        if text != self.lead.written && settings::write_atomic(&settings::file("reviews.json"), &text) {
            self.lead.written = text;
        }
    }

    /// Writes `unsent.json` when it changed.
    fn save_unsent(&mut self) {
        let text = serde_json::to_string_pretty(&self.lead.unsent).unwrap_or_default() + "\n";
        if text != self.lead.unsent_written && settings::write_atomic(&settings::file("unsent.json"), &text) {
            self.lead.unsent_written = text;
        }
    }

    // ---- news for the lead ----------------------------------------------------------------

    /// A state change worth hearing about: a toast always; and when the lead has a terminal, the line for it
    /// is queued (a running lead gets it now; a terminal that shows a shell keeps it until the agent runs
    /// again). With no lead terminal at all it is a toast only.
    fn review_news(&mut self, item: &WorkItem, review: &Review, event: Event, clock: f64) {
        let (title, error) = news_title(event);
        let what = if review.title.is_empty() { item.branch.clone() } else { format!("#{} {}", review.number.unwrap_or(0), review.title) };
        self.toast(title, format!("{what} \u{b7} {}", item.branch), error, Some(item.terminal.clone()));
        // Only the lead of the item's project hears of it (or, not running, keeps it for when it runs).
        if self.lead_address(&item.project).is_some() || self.lead_shell(&item.project).is_some() {
            let text = rundr_lead::event_text(item, review, event, self.effective_of(&item.project).merge_when_ready.0);
            self.queue_news(Unsent { item: item.id.clone(), project: item.project.clone(), state: review.state, text, attempts: 0 });
            // On the board the news travels from the item to its lead.
            self.lead.flow.news(&item.id, Station::of(Some(review.state)), Some(review.state), clock);
        }
    }

    /// Queues news for the lead. A newer event for an item replaces an older one that was not delivered
    /// (nothing is dropped otherwise, also while an earlier send of that item is still in flight: this one
    /// waits for it), and it is sent now when the lead runs.
    fn queue_news(&mut self, news: Unsent) {
        self.lead.unsent.retain(|u| u.item != news.item);
        self.lead.unsent.push(news);
        self.save_unsent();
        self.retry_unsent();
    }

    /// Types `news` into the lead's terminal with the core's `terminal.send`, off the UI thread. A send the
    /// core refuses (the lead is blocked on a question, the core went away) stays queued, is tried again at
    /// the next poll, and is said once.
    fn send_to_lead(&mut self, address: String, news: Unsent) {
        // A scene has no core and no lead to talk to.
        if crate::scenes::requested() {
            return;
        }
        self.lead.sending.insert(news.item.clone());
        let Some(core) = self.core.clone() else {
            self.sent(news, Err("not connected to the core".into()));
            return;
        };
        self.host.spawn("rundr-lead-send", move |host| {
            let result = core.call_timeout("terminal.send", json!({ "terminal": address, "text": news.text }), Duration::from_secs(90)).map(|_| ()).map_err(|e| match rundr_core::hc::error_kind(&e) {
                Some("blocked") => "the lead is waiting for you to answer".to_owned(),
                Some("finished") => "the lead's terminal has ended".to_owned(),
                _ => format!("{e:#}"),
            });
            host.post(move |s, _| s.sent(news, result));
        });
    }

    /// What became of a send. Only the entry that was sent is touched: news that was queued meanwhile for
    /// the same item is newer and waits its turn.
    fn sent(&mut self, news: Unsent, result: Result<(), String>) {
        self.lead.sending.remove(&news.item);
        let ok = result.is_ok();
        let same = |u: &Unsent| u.item == news.item && u.text == news.text;
        match result {
            Ok(()) => self.lead.unsent.retain(|u| !same(u)),
            Err(error) => {
                if let Some(u) = self.lead.unsent.iter_mut().find(|u| same(u)) {
                    u.attempts += 1;
                    if u.attempts == 1 {
                        self.toast("The lead did not get the news", format!("{error}. rundr tries again at the next check."), true, None);
                    }
                }
            }
        }
        self.save_unsent();
        if ok {
            self.retry_unsent();
        }
    }

    /// Sends what the lead did not get, when it is still true and the lead runs (a terminal showing a shell
    /// is not typed into).
    fn retry_unsent(&mut self) {
        let due = still_news(&self.lead.unsent, &self.lead.items, &self.lead.tracked);
        self.lead.unsent.retain(|u| due.contains(&u.item));
        self.save_unsent();
        for news in self.lead.unsent.clone() {
            // Each piece of news goes to the lead of its own project, and waits when that one does not run.
            if let Some(lead) = self.lead_address(&news.project)
                && !self.lead.sending.contains(&news.item)
            {
                self.send_to_lead(lead, news);
            }
        }
    }

    // ---- going to a worker, the request, merging ----------------------------------------------

    /// `review.go`: shows the worker's space (its terminal's pane, else its space, else a peek at it).
    pub fn go_to_worker(&mut self, id: &str) -> Result<Value, String> {
        let item = self.lead.item(id).cloned().ok_or_else(|| format!("no work item {id:?}"))?;
        if let Some(pane) = self.model.pane_of(&item.terminal) {
            self.model.focus_pane(&pane);
            self.swapped.remove(&pane);
        } else if self.model.space(&item.space).is_some() {
            self.model.active = Some(item.space.clone());
        } else if self.live.contains_key(&item.terminal) {
            self.open_overlay(Overlay::Peek { address: item.terminal.clone() });
        } else {
            return Err(format!("the worker of {id} is not running any more"));
        }
        // Going there leaves the board.
        self.overlays.retain(|o| !matches!(o, Overlay::Board));
        Ok(json!({ "terminal": item.terminal }))
    }

    /// The work item `review.open` means without a name: the one whose worktree is the shown space, else the one pressed on the
    /// board, else the only one.
    pub fn default_item(&self) -> Option<String> {
        let space = self.model.active.as_deref();
        self.lead.items.iter().find(|i| Some(i.space.as_str()) == space).map(|i| i.id.clone()).or_else(|| self.lead.flow.selected.clone()).or_else(|| (self.lead.items.len() == 1).then(|| self.lead.items[0].id.clone()))
    }

    /// `review.request`: the request in the browser.
    pub fn open_request(&mut self, id: &str) -> Result<Value, String> {
        let url = self.lead.review(id).map(|r| r.url.clone()).filter(|u| u.starts_with("https://") || u.starts_with("http://")).ok_or_else(|| format!("{id} has no request yet"))?;
        // A scene opens no browser.
        if !crate::scenes::requested() {
            rundr_term::links::open(&rundr_term::links::Target::Url(url.clone()));
        }
        Ok(json!({ "opened": url }))
    }

    /// Whether the Merge action is offered: only when the request is ready, and not while a merge runs.
    pub fn can_merge(&self, id: &str) -> bool {
        self.lead.state(id) == Some(ReviewState::Ready) && !self.lead.merging.contains(id)
    }

    /// `review.merge`: asks first, naming the request, its title and where it goes; with `confirmed`,
    /// merges off the UI thread. The confirmation carries the request number and head commit that were
    /// shown (`pin`): if either is different when the merge would happen, nothing is merged.
    pub fn merge_request(&mut self, id: &str, confirmed: bool, pin: Option<(u64, String)>, person: bool, tx: &mut Tx) -> Result<Value, String> {
        let item = self.lead.item(id).cloned().ok_or_else(|| format!("no work item {id:?}"))?;
        if self.lead.merging.contains(id) {
            return Err(format!("{id} is being merged already"));
        }
        let review = self.lead.review(id).cloned().filter(|r| r.state == ReviewState::Ready).ok_or_else(|| format!("{id} is not ready to merge"))?;
        if !confirmed {
            if !person {
                return Err("review.merge merges for real: pass confirmed: true".into());
            }
            let args = json!({ "id": id, "confirmed": true, "number": review.number, "head": review.head });
            self.open_overlay(Overlay::Confirm { title: format!("Merge {}?", request_name(&review)), detail: merge_detail(&item, &review), action: "Merge".into(), command: "review.merge".into(), args });
            return Ok(json!({ "asked": "merge" }));
        }
        if let Some(changed) = pin.as_ref().and_then(|(n, head)| pin_mismatch(*n, head, &review)) {
            let _ = self.refresh_reviews(Some(id));
            return Err(changed);
        }
        self.lead.merging.insert(id.to_owned());
        if crate::scenes::requested() {
            // A scene has no forge: the merge just succeeds, and the request reads merged.
            let merged = Review { state: ReviewState::Merged, ..review };
            self.merge_done(&item, Ok(MergeOutcome::Merged(String::new())), tx);
            self.review_arrived(id, Ok(merged), tx);
        } else {
            self.host.spawn("rundr-merge", move |host| {
                // A fresh look first: the request may have changed since the person was asked.
                let result = match &pin {
                    Some((n, head)) => forge::review(&item).and_then(|now| pin_mismatch(*n, head, &now).map_or(Ok(()), Err)).and_then(|()| forge::merge_outcome(&item)),
                    None => forge::merge_outcome(&item),
                };
                host.post(move |s, tx| s.merge_done(&item, result, tx));
            });
        }
        Ok(json!({ "merging": id }))
    }

    fn merge_done(&mut self, item: &WorkItem, result: Result<MergeOutcome, String>, tx: &mut Tx) {
        self.lead.merging.remove(&item.id);
        let name = self.lead.review(&item.id).map(request_name).unwrap_or_else(|| item.branch.clone());
        match result {
            Ok(MergeOutcome::Merged(_)) => self.toast(format!("Merged {name}"), item.branch.clone(), false, None),
            // A merge queue or auto-merge took it: it is not merged yet, and the poll says when it is.
            Ok(MergeOutcome::Pending(said)) => self.toast(format!("Merge of {name} requested"), said, false, None),
            Err(error) => self.toast(format!("Could not merge {name}"), error, true, None),
        }
        // Ask the forge now: the card moves to Finished when it answers merged, or shows what changed.
        let _ = self.refresh_reviews(Some(&item.id));
        self.colours_on_control(tx);
    }

    /// `review.done`: asks, then ends the worker's terminal and closes the item (the worktree stays).
    pub fn finish_work(&mut self, id: &str, confirmed: bool, person: bool) -> Result<Value, String> {
        let item = self.lead.item(id).cloned().ok_or_else(|| format!("no work item {id:?}"))?;
        if !confirmed {
            if !person {
                return Err("review.done ends the worker: pass confirmed: true".into());
            }
            let detail = format!("{} \u{2014} the worker's terminal ends and the item leaves the review list. The branch and its folder stay.", item.branch);
            self.open_overlay(Overlay::Confirm { title: format!("Mark {id} done?"), detail, action: "Mark done".into(), command: "review.done".into(), args: json!({ "id": id, "confirmed": true }) });
            return Ok(json!({ "asked": "done" }));
        }
        // A scene has no registry and no worker: the item just leaves the list.
        if crate::scenes::requested() {
            let items: Vec<WorkItem> = self.lead.items.iter().filter(|i| i.id != item.id).cloned().collect();
            self.work_loaded(Ok(items), &mut Tx::default());
            return Ok(json!({ "closing": item.id }));
        }
        let home = settings::home_dir();
        let id = id.to_owned();
        self.host.spawn("rundr-work-done", move |host| {
            let result = rundr_lead::work::done(&home, &id, false);
            host.post(move |s, tx| {
                match result {
                    Ok(done) => {
                        // The item leaves the list at once; the poller reads the file a moment later.
                        let items: Vec<WorkItem> = s.lead.items.iter().filter(|i| i.id != done.item.id).cloned().collect();
                        s.work_loaded(Ok(items), tx);
                        s.toast(format!("{} is done", done.item.id), done.item.branch, false, None);
                    }
                    Err(error) => s.toast(format!("Could not close {id}"), error, true, None),
                }
            });
        });
        Ok(json!({ "closing": item.id }))
    }
}

/// `#12 Title`, or what there is.
pub fn request_name(review: &Review) -> String {
    match review.number {
        Some(n) if !review.title.is_empty() => format!("#{n} \u{201c}{}\u{201d}", review.title),
        Some(n) => format!("#{n}"),
        None => "the request".into(),
    }
}

/// Why a confirmed merge must not go ahead: the request that was shown is not the one on the branch now
/// (another number, or a push moved its head). `None` when it is the same.
pub fn pin_mismatch(number: u64, head: &str, now: &Review) -> Option<String> {
    let same_number = now.number == Some(number);
    let same_head = head.is_empty() || now.head.is_empty() || now.head == head;
    if same_number && same_head {
        return None;
    }
    let short = |h: &str| h.chars().take(8).collect::<String>();
    let now_is = match now.number {
        Some(n) if n != number => format!("the branch now has #{n}"),
        Some(_) => format!("its head moved from {} to {}", short(head), short(&now.head)),
        None => "the branch has no request now".to_owned(),
    };
    Some(format!("#{number} changed since you were asked ({now_is}). Nothing was merged; look at it again."))
}

/// What the merge confirm says: the request, where it goes, and that it cannot be taken back here.
pub fn merge_detail(item: &WorkItem, review: &Review) -> String {
    let target = if review.target.is_empty() { "its target branch".to_owned() } else { format!("`{}`", review.target) };
    format!("{} will be merged from {} into {target}. It cannot be undone from rundr.", request_name(review), item.branch)
}

/// A toast's title for an event, and whether it is bad news.
fn news_title(event: Event) -> (&'static str, bool) {
    match event {
        Event::Comments => ("New review comments", false),
        Event::ChecksFailing => ("Checks are failing", true),
        Event::Ready => ("Ready to merge", false),
        Event::Merged => ("Merged", false),
        Event::Closed => ("Closed without merging", true),
    }
}

/// The items whose unsent news is still true: the item is still listed and its request is still in the
/// state the news was about.
fn still_news(unsent: &[Unsent], items: &[WorkItem], tracked: &HashMap<String, Tracked>) -> HashSet<String> {
    unsent
        .iter()
        .filter(|u| items.iter().any(|i| i.id == u.item) && tracked.get(&u.item).and_then(|t| t.review.as_ref()).is_some_and(|r| r.state == u.state))
        .map(|u| u.item.clone())
        .collect()
}

// ---- the poller thread -------------------------------------------------------------------

#[derive(Default)]
struct Control {
    interval: Duration,
    /// Poll everything now.
    all: bool,
    /// Poll these now, whatever their state.
    ids: HashSet<String>,
    /// Items that are over (merged, closed): not polled unless asked for by name.
    finals: HashSet<String>,
}

/// What the poller thread was asked since it last looked.
struct Wanted {
    every: Duration,
    all: bool,
    ids: HashSet<String>,
    finals: HashSet<String>,
}

/// What the window tells the poller thread: how often to poll, which items are over, and to poll now.
pub struct Poller {
    control: Mutex<Control>,
    wake: Condvar,
}

impl Poller {
    fn new(seconds: u64) -> Poller {
        Poller { control: Mutex::new(Control { interval: interval(seconds), ..Default::default() }), wake: Condvar::new() }
    }

    fn set_interval(&self, seconds: u64) {
        let mut c = self.control.lock().unwrap();
        c.interval = interval(seconds);
        self.wake.notify_all();
    }

    fn set_finals(&self, finals: HashSet<String>) {
        self.control.lock().unwrap().finals = finals;
    }

    fn refresh(&self, id: Option<&str>) {
        let mut c = self.control.lock().unwrap();
        match id {
            Some(id) => {
                c.ids.insert(id.to_owned());
            }
            None => c.all = true,
        }
        self.wake.notify_all();
    }

    /// Waits up to `idle` for a request, then hands over what was asked.
    fn wait(&self, idle: Duration) -> Wanted {
        let mut c = self.control.lock().unwrap();
        if !c.all && c.ids.is_empty() {
            c = self.wake.wait_timeout(c, idle).unwrap().0;
        }
        Wanted { every: c.interval, all: std::mem::take(&mut c.all), ids: std::mem::take(&mut c.ids), finals: c.finals.clone() }
    }
}

fn interval(seconds: u64) -> Duration {
    Duration::from_secs(seconds.clamp(MIN_POLL, MAX_POLL))
}

/// Which items to poll now: asked for by name; else, unless over, asked for all, never polled, or `every`
/// has passed since the last poll (so a changed interval counts from the last poll at once); and never one
/// whose last poll is still running.
fn due(items: &[WorkItem], last: &HashMap<String, Instant>, running: &HashSet<String>, wanted: &Wanted, now: Instant) -> Vec<WorkItem> {
    let ready = |i: &&WorkItem| {
        if running.contains(&i.id) {
            return false;
        }
        if wanted.ids.contains(&i.id) {
            return true;
        }
        !wanted.finals.contains(&i.id) && (wanted.all || last.get(&i.id).is_none_or(|t| now.duration_since(*t) >= wanted.every))
    };
    items.iter().filter(ready).cloned().collect()
}

/// The thread: reads `work.json` when it changes, and polls each active item every interval, one poll of
/// an item at a time. With nothing active it only looks at the file's time, now and then.
fn watch(poller: Arc<Poller>, host: Host, home: PathBuf) {
    let mut stamp = None;
    let mut first = true;
    let mut items: Vec<WorkItem> = Vec::new();
    let mut last: HashMap<String, Instant> = HashMap::new();
    let running: Arc<Mutex<HashSet<String>>> = Default::default();
    loop {
        let wanted = poller.wait(Duration::from_secs(if items.is_empty() { 2 } else { 1 }));
        let seen = registry::mtime(&home);
        if first || seen != stamp {
            first = false;
            stamp = seen;
            let loaded = registry::load(&home).map(|r| r.active().cloned().collect::<Vec<_>>());
            if let Ok(now) = &loaded {
                items = now.clone();
                last.retain(|id, _| items.iter().any(|i| &i.id == id));
            }
            host.post(move |s, tx| s.work_loaded(loaded, tx));
        }
        let now = Instant::now();
        let busy = running.lock().unwrap().clone();
        for item in due(&items, &last, &busy, &wanted, now) {
            last.insert(item.id.clone(), now);
            running.lock().unwrap().insert(item.id.clone());
            let (host, running) = (host.clone(), running.clone());
            std::thread::Builder::new()
                .name("rundr-forge".into())
                .spawn(move || {
                    let result = forge::review(&item);
                    running.lock().unwrap().remove(&item.id);
                    host.post(move |s, tx| s.review_arrived(&item.id, result, tx));
                })
                .ok();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rundr_lead::{Approval, Checks, Mergeable};

    fn item(id: &str) -> WorkItem {
        WorkItem {
            id: id.into(),
            repo: "/src/app".into(),
            repo_name: "app".into(),
            branch: format!("feat-{id}"),
            base: None,
            worktree: "/src/app-wt".into(),
            task: "t".into(),
            agent: Agent::Claude,
            project: "app".into(),
            terminal: format!("t{id}"),
            space: format!("sp{id}"),
            tab: format!("tb{id}"),
            parent: None,
            origin: None,
            forge: None,
            created: 0,
            done: None,
        }
    }

    fn review(state: ReviewState) -> Review {
        Review { state, number: Some(7), title: "Fix".into(), url: "https://x/7".into(), draft: false, unresolved: 0, checks: Checks::none(), approval: Approval::Clear, approved_by: vec![], mergeable: Mergeable::Yes, target: "main".into(), head: "abc123".into() }
    }

    fn tracked(states: &[(&str, Option<ReviewState>)]) -> HashMap<String, Tracked> {
        states.iter().map(|(id, s)| ((*id).to_owned(), Tracked { review: s.map(review), ..Default::default() })).collect()
    }

    #[test]
    fn the_most_urgent_item_is_listed_first_and_equals_by_when_they_started() {
        use ReviewState::*;
        let items: Vec<WorkItem> = ["w1", "w2", "w3", "w4", "w5", "w6", "w7", "w8", "w10"].iter().map(|i| item(i)).collect();
        let t = tracked(&[("w1", Some(Merged)), ("w2", Some(Draft)), ("w3", Some(Ready)), ("w4", Some(ChecksFailing)), ("w5", None), ("w6", Some(InReview)), ("w7", Some(Comments)), ("w8", Some(NoRequest)), ("w10", Some(Comments))]);
        let order: Vec<&str> = ordered(&items, &t).iter().map(|i| i.id.as_str()).collect();
        // Comments (w7, w10), failing checks (w4), ready, in review, draft, no request or unknown, over.
        assert_eq!(order, ["w7", "w10", "w4", "w3", "w6", "w2", "w5", "w8", "w1"]);
    }

    #[test]
    fn a_changed_request_starts_a_trip_along_the_line_and_a_new_item_enters_from_its_lead() {
        use crate::flow::{Kind, Node, Station};
        let mut s = state("trips", &[("w1", ReviewState::InReview)]);
        let mut tx = Tx::default();
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        let trips: Vec<_> = s.lead.flow.trips.iter().map(|t| (t.item.as_str(), t.kind, t.from, t.to)).collect();
        assert_eq!(trips, [("w1", Kind::Move, Node::At(Station::InReview), Node::At(Station::Ready))], "in review → ready along the line");
        // The same state again is no change.
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        assert_eq!(s.lead.flow.trips.len(), 1);
        // Comments are the detour under in review: ready → needs fixing goes by in review.
        s.review_arrived("w1", Ok(review(ReviewState::Comments)), &mut tx);
        assert_eq!((s.lead.flow.trips.len(), s.lead.flow.trips[0].to), (1, Node::At(Station::Fixing)), "a trip still on its way gives way to the next");
        // A new item enters from its lead.
        let mut items = s.lead.items.clone();
        items.push(item("w3"));
        s.work_loaded(Ok(items), &mut tx);
        assert!(s.lead.flow.trips.iter().any(|t| t.item == "w3" && t.from == Node::Lead && t.to == Node::At(Station::Drafting)));
    }

    /// The surface for work item `id` with the selected lines of a small change and a note written.
    fn reviewing(s: &mut Rundr, id: &str) {
        use rundr_lead::diff::{Change, Changed, Compared, Outcome, Target};
        use rune_kit::diff::{LineRange, LineRef, Side};
        let patch = "diff --git a/src/a.rs b/src/a.rs\n--- a/src/a.rs\n+++ b/src/a.rs\n@@ -1,3 +1,4 @@\n fn a() {\n-    1\n+    2\n+    3\n }\n";
        let compared = Compared { branch: "feat".into(), head: "abc1234".into(), head_full: "abc1234def".into(), target: "origin/main".into(), source: Target::Base, merge_base: "def5678".into(), uncommitted: false, edited: false, stamp: "s1".into() };
        s.item_review.load_synthetic(id, Outcome::Diff { compared, files: vec![Changed { path: "src/a.rs".into(), old_path: None, change: Change::Modified }], patch: patch.into(), omitted: Vec::new(), full_context: false }, Vec::new());
        s.item_review.diff.set_selection(Some(LineRange { file: 0, start: LineRef::new(Side::New, 2), end: LineRef::new(Side::New, 3) }));
        s.item_review.note = rune::TextEdit::new("Use a constant for this.");
    }

    #[test]
    fn a_note_for_the_worker_names_the_lines_and_is_never_typed_into_a_shell() {
        let mut s = state("worker-note", &[]);
        reviewing(&mut s, "w1");
        // The worker's agent runs (it reports a status): the message names the item, the file, the lines, the text and the note.
        s.live.insert("tw1".into(), json!({ "state": "live", "status": "idle" }));
        let (item, text) = s.prepare_send().expect("the agent runs");
        assert_eq!(item.terminal, "tw1");
        assert!(text.contains("review=\"w1\"") && text.contains("file=\"src/a.rs\"") && text.contains("lines=\"2-3\"") && text.contains("\"    2\" / \"    3\"") && text.contains("Their note: Use a constant for this."), "{text}");
        assert!(s.item_review.send_error.is_none());
        // The agent has ended and the terminal shows a shell: nothing is sent, the note stays, and the reason is said.
        s.live.insert("tw1".into(), json!({ "state": "live", "program": { "name": "bash" } }));
        assert!(s.prepare_send().is_none());
        assert!(s.item_review.send_error.as_deref().unwrap().contains("not running") && s.item_review.note.text == "Use a constant for this.", "{:?}", s.item_review.send_error);
        // No lines, or no note: asked for, nothing sent.
        s.live.insert("tw1".into(), json!({ "state": "live", "status": "idle" }));
        s.item_review.note = rune::TextEdit::new("  ");
        assert!(s.prepare_send().is_none() && s.item_review.send_error.as_deref().unwrap().contains("Write the note"));
        s.item_review.diff.set_selection(None);
        assert!(s.prepare_send().is_none() && s.item_review.send_error.as_deref().unwrap().contains("Select the lines"));
    }

    #[test]
    fn a_projects_own_settings_choose_the_agent_and_the_merge_wording_and_the_global_ones_are_the_fallback() {
        let mut s = state("project-settings", &[]);
        s.settings.lead.agent = Agent::Claude;
        s.settings.lead.merge_when_ready = true;
        // The global setting needs its confirmation (made in the Settings window) like any other grant.
        rundr_lead::grants::set_global(&crate::settings::home_dir(), true).unwrap();
        s.accept_grants();
        let ready = |s: &Rundr| rundr_lead::event_text(&item("w1"), &review(ReviewState::Ready), rundr_lead::Event::Ready, s.effective_of("app").merge_when_ready.0);
        assert!(ready(&s).contains("You may merge it"), "no project setting: the global one (on)");
        assert_eq!(s.effective_of("app").agent, (Agent::Claude, project_settings::Source::Global));
        let project = Project { id: "app".into(), name: "app".into(), repo: "/src/app".into() };
        s.save_project_settings(&project, ProjectSettings { agent: Some(Agent::Omp), merge_when_ready: Some(false), base: Some("develop".into()) }).unwrap();
        assert!(ready(&s).contains("Do not merge it"), "this project does not allow it, whatever the global setting says");
        assert_eq!(s.effective_of("app").agent, (Agent::Omp, project_settings::Source::Project));
        assert_eq!(lead_argv(s.effective_of("app").agent.0, Path::new("/lead/app"), Path::new("/src/app"))[0], "omp", "the lead is started with the project's agent");
        // Another project is unaffected.
        assert_eq!(s.effective_of("other").agent, (Agent::Claude, project_settings::Source::Global));
        assert!(rundr_lead::event_text(&item("w9"), &review(ReviewState::Ready), rundr_lead::Event::Ready, s.effective_of("other").merge_when_ready.0).contains("You may merge it"));
    }

    /// The review's S6: with the project's file corrupt the app read "unset", so with global merging on the news said "You may merge it"
    /// while `rundr review merge` refused.
    #[test]
    fn a_project_file_that_does_not_read_is_never_a_may_merge() {
        let mut s = state("corrupt-project-file", &[]);
        s.settings.lead.merge_when_ready = true;
        s.lead.permissions.grants.global = true;
        assert!(s.effective_of("app").merge_when_ready.0);
        s.lead.permissions.error = Some("projects.json: expected value at line 1".into());
        let said = rundr_lead::event_text(&item("w1"), &review(ReviewState::Ready), rundr_lead::Event::Ready, s.effective_of("app").merge_when_ready.0);
        assert!(said.contains("Do not merge it") && !said.contains("You may merge it"), "{said}");
    }

    /// The review's P1 as the person meets it: a file asked for merging, the app says so once, and nothing merges.
    #[test]
    fn merging_asked_for_in_a_file_is_told_to_the_person_once_and_is_not_in_force() {
        let mut s = state("asked-in-a-file", &[]);
        let home = crate::settings::home_dir();
        s.lead.folders.push(crate::tree::ProjectRef { id: "/src/app/.git".into(), name: "app".into(), repo: "/src/app".into() });
        s.check_permissions();
        let shown = |s: &Rundr| s.toasts.pending_titles();
        assert!(shown(&s).is_empty(), "nothing asked: nothing said");
        // What a lead can do: write the setting where the app reads settings.
        std::fs::write(project_settings::path(&home), r#"{"/src/app/.git": {"merge_when_ready": true}}"#).unwrap();
        s.check_permissions();
        assert_eq!(shown(&s), ["app: merging is asked for"], "named by project");
        assert!(!s.effective_of("/src/app/.git").merge_when_ready.0 && s.effective_of("/src/app/.git").merge_unconfirmed);
        // The same file again: not said twice.
        std::fs::write(project_settings::path(&home), "{\"/src/app/.git\": {\"merge_when_ready\": true},\n \"/b/.git\": {}}").unwrap();
        s.check_permissions();
        assert_eq!(shown(&s).len(), 1);
        // The person turns it on in the dialog: it is in force, and nothing more is said.
        s.save_project_settings(&Project { id: "/src/app/.git".into(), name: "app".into(), repo: "/src/app".into() }, ProjectSettings { merge_when_ready: Some(true), ..Default::default() }).unwrap();
        assert!(s.effective_of("/src/app/.git").merge_when_ready.0);
        s.check_permissions();
        assert_eq!(shown(&s).len(), 1);
    }

    /// The review's P2-4: every poll reloaded the surface, piling `git` processes behind a slow diff that then never appeared.
    #[test]
    fn a_poll_that_finds_the_same_request_leaves_the_load_in_flight_alone_and_a_changed_one_stops_it() {
        let mut s = state("reload", &[]);
        let mut tx = Tx::default();
        s.open_item_review("w1").unwrap();
        assert!(s.item_review.loading_diff);
        // The first look at the request is news (its target says what to compare with): the load restarts once.
        s.review_arrived("w1", Ok(review(ReviewState::Comments)), &mut tx);
        let (first_generation, stopped) = (s.item_review.generation, s.item_review.cancel.clone());
        // Polls that find the request as it was: nothing is asked for again, the running load is not stopped.
        for _ in 0..5 {
            s.review_arrived("w1", Ok(review(ReviewState::Comments)), &mut tx);
        }
        assert_eq!(s.item_review.generation, first_generation, "no new load for five polls that found the same request");
        assert!(!stopped.load(std::sync::atomic::Ordering::Relaxed), "the slow diff is allowed to finish");
        // A push: the request's head changes. The older load is stopped (its `git` killed) and a new one is asked for.
        let mut pushed = review(ReviewState::Comments);
        pushed.head = "f00d".into();
        s.review_arrived("w1", Ok(pushed.clone()), &mut tx);
        assert!(s.item_review.generation > first_generation, "a newer load");
        assert!(stopped.load(std::sync::atomic::Ordering::Relaxed), "which stopped the older one");
        // A failed poll is not a change either.
        let g = s.item_review.generation;
        s.review_arrived("w1", Err("no network".into()), &mut tx);
        assert_eq!(s.item_review.generation, g);
        // A load that was superseded answers for nothing: only the newest generation is taken.
        s.item_diff_loaded("w1", first_generation, rundr_lead::diff::Outcome::Failed("stale".into()), &mut tx);
        assert!(!matches!(s.item_review.phase, crate::item_review::Phase::Failed(_)));
    }

    /// The review's P2-5: Enter twice during "Sending…" typed the note into the worker twice, and a note written meanwhile was erased.
    #[test]
    fn a_note_is_sent_once_per_press_and_text_written_while_it_sends_is_kept() {
        let mut s = state("send-once", &[]);
        reviewing(&mut s, "w1");
        s.live.insert("tw1".into(), json!({ "state": "live", "status": "idle" }));
        // Enter (or the button) while a send is in flight does nothing: not an error, not a second send.
        s.item_review.sending = true;
        s.item_review.send_error = None;
        s.send_to_worker();
        assert!(s.item_review.send_error.is_none() && s.item_review.pending.is_none() && s.item_review.sending, "the second press was not even tried");
        s.item_review.sending = false;
        // The first send was delivered while the person kept writing: what they added is kept, and so is a new selection.
        let sent = "Use a constant for this.".to_owned();
        s.item_review.pending = Some(crate::item_review::Pending { raw: sent.clone(), selection: s.item_review.diff.selection() });
        s.item_review.sending = true;
        s.item_review.note = rune::TextEdit::new(format!("{sent} And name it."));
        s.item_review.diff.set_selection(Some(rune_kit::diff::LineRange { file: 0, start: rune_kit::diff::LineRef::new(rune_kit::diff::Side::New, 1), end: rune_kit::diff::LineRef::new(rune_kit::diff::Side::New, 1) }));
        s.worker_sent("w1", Ok(()));
        assert_eq!(s.item_review.note.text, "And name it.", "the part that was not sent is still there");
        assert!(s.item_review.diff.selection().is_some() && s.item_review.sent && !s.item_review.sending);
        // Nothing written meanwhile: the field and the selection go.
        s.item_review.pending = Some(crate::item_review::Pending { raw: "x".into(), selection: s.item_review.diff.selection() });
        s.item_review.note = rune::TextEdit::new("x");
        s.worker_sent("w1", Ok(()));
        assert!(s.item_review.note.text.is_empty() && s.item_review.diff.selection().is_none());
    }

    /// The review's S4: switching items dropped the unsent note, and a send in flight for the item left reported nowhere.
    #[test]
    fn each_items_unsent_note_is_kept_for_the_session_and_a_send_for_another_item_is_told_in_a_toast() {
        let mut s = state("drafts", &[]);
        reviewing(&mut s, "w1");
        s.item_review.note = rune::TextEdit::new("About w1.");
        s.open_item_review("w2").unwrap();
        assert!(s.item_review.note.text.is_empty(), "w2 has its own note");
        s.item_review.note = rune::TextEdit::new("About w2.");
        s.open_item_review("w1").unwrap();
        assert_eq!(s.item_review.note.text, "About w1.", "back to w1: its note is where it was left");
        // A send in flight for w1 when the person moves to w2: it is delivered while w2 is shown.
        s.item_review.pending = Some(crate::item_review::Pending { raw: "About w1.".into(), selection: None });
        s.item_review.sending = true;
        s.open_item_review("w2").unwrap();
        assert!(!s.item_review.sending, "w2 is not sending");
        s.worker_sent("w1", Ok(()));
        assert!(s.toasts.pending_titles().iter().any(|t| t.contains("w1")), "{:?}", s.toasts.pending_titles());
        s.open_item_review("w1").unwrap();
        assert!(s.item_review.note.text.is_empty() && !s.item_review.sending, "what was sent is gone from its note");
        s.open_item_review("w2").unwrap();
        assert_eq!(s.item_review.note.text, "About w2.");
    }

    /// The review's P3-4 end to end.
    #[test]
    fn a_failure_that_says_has_no_is_not_no_request_and_clears_nothing() {
        use crate::item_review::Threads;
        let mut s = state("no-request", &[]);
        s.item_review.id = "w1".into();
        s.item_review.set_threads("h", vec![rundr_lead::Thread { path: Some("src/a.rs".into()), line: Some(1), side: rundr_lead::ThreadSide::New, outdated: false, anchor: None, notes: Vec::new() }], Vec::new());
        s.item_review.threads_running = 1;
        s.item_threads_loaded("w1", Err("/w/app has no `origin` remote, so its review cannot be found".into()));
        assert_eq!(s.item_review.threads.len(), 1, "the threads shown stay");
        assert!(matches!(s.item_review.threads_phase, Threads::Failed(_)), "{:?}", s.item_review.threads_phase);
        s.item_review.threads_running = 1;
        s.item_threads_loaded("w1", Ok(rundr_lead::forge::Feedback::NoRequest { branch: "feat".into(), request: "pull request" }));
        assert_eq!((s.item_review.threads.len(), s.item_review.threads_phase.clone()), (0, Threads::NoRequest));
    }

    #[test]
    fn the_layout_of_the_diff_is_remembered_across_a_restart() {
        let mut s = state("review-split", &[]);
        assert!(!s.ui.review_split);
        s.set_review_split(true);
        assert_eq!(s.item_review.diff.mode(), rune_kit::diff::DiffMode::Split);
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let again = Rundr::new(Host { handle: app.handle() });
        assert!(again.ui.review_split, "split comes back");
    }

    fn wanted(every: u64, all: bool, ids: &[&str], finals: &[&str]) -> Wanted {
        Wanted { every: Duration::from_secs(every), all, ids: ids.iter().map(|s| (*s).to_owned()).collect(), finals: finals.iter().map(|s| (*s).to_owned()).collect() }
    }

    #[test]
    fn an_item_is_never_polled_twice_at_once_and_each_waits_for_its_own_time() {
        let items = vec![item("w1"), item("w2"), item("w3")];
        let now = Instant::now() + Duration::from_secs(1000);
        // w1 was polled 10 s ago, w2 a minute ago, w3 never.
        let last: HashMap<String, Instant> = [("w1".to_owned(), now - Duration::from_secs(10)), ("w2".to_owned(), now - Duration::from_secs(60))].into();
        let ids = |v: Vec<WorkItem>| v.into_iter().map(|i| i.id).collect::<Vec<_>>();
        let none = HashSet::new();
        assert_eq!(ids(due(&items, &last, &none, &wanted(60, false, &[], &[]), now)), ["w2", "w3"]);
        // One still running is skipped even when asked for.
        let running: HashSet<String> = ["w3".to_owned()].into();
        assert_eq!(ids(due(&items, &last, &running, &wanted(60, false, &["w1", "w3"], &[]), now)), ["w1", "w2"]);
        assert_eq!(ids(due(&items, &last, &running, &wanted(60, true, &[], &[]), now)), ["w1", "w2"]);
    }

    #[test]
    fn a_shorter_interval_applies_to_polls_already_scheduled() {
        let items = vec![item("w1")];
        let now = Instant::now() + Duration::from_secs(4000);
        // Polled 5 minutes ago under an interval of an hour: not due. The person sets 60 s: due at once.
        let last: HashMap<String, Instant> = [("w1".to_owned(), now - Duration::from_secs(300))].into();
        let none = HashSet::new();
        assert!(due(&items, &last, &none, &wanted(3600, false, &[], &[]), now).is_empty());
        assert_eq!(due(&items, &last, &none, &wanted(60, false, &[], &[]), now).len(), 1);
    }

    #[test]
    fn a_merged_or_closed_request_is_not_polled_unless_asked_for_by_name() {
        let items = vec![item("w1"), item("w2")];
        let now = Instant::now();
        let none = HashSet::new();
        let ids = |v: Vec<WorkItem>| v.into_iter().map(|i| i.id).collect::<Vec<_>>();
        let over = ["w1"];
        assert_eq!(ids(due(&items, &HashMap::new(), &none, &wanted(60, false, &[], &over), now)), ["w2"], "never polled, but over");
        assert_eq!(ids(due(&items, &HashMap::new(), &none, &wanted(60, true, &[], &over), now)), ["w2"], "refresh all skips it");
        assert_eq!(ids(due(&items, &HashMap::new(), &none, &wanted(60, false, &["w1"], &over), now)), ["w1", "w2"], "asked for by name: the merge checks it");
    }

    #[test]
    fn unsent_news_is_tried_again_only_while_it_is_still_true() {
        let items = vec![item("w1"), item("w2")];
        let news = |id: &str, state| Unsent { item: id.into(), project: "app".into(), state, text: "x".into(), attempts: 1 };
        let unsent = vec![news("w1", ReviewState::Ready), news("w2", ReviewState::Comments), news("w3", ReviewState::Ready)];
        let t = tracked(&[("w1", Some(ReviewState::Ready)), ("w2", Some(ReviewState::InReview))]);
        let keep = still_news(&unsent, &items, &t);
        // w1 is still ready; w2 moved on (a fix went in); w3 is not an item any more.
        assert_eq!(keep, ["w1".to_owned()].into());
    }

    #[test]
    fn the_poll_interval_has_a_floor_and_a_ceiling() {
        assert_eq!(interval(1), Duration::from_secs(MIN_POLL));
        assert_eq!(interval(60), Duration::from_secs(60));
        assert_eq!(interval(10_000_000), Duration::from_secs(MAX_POLL));
    }

    #[test]
    fn claude_continues_only_a_folder_with_a_session_of_its_own() {
        let root = std::env::temp_dir().join(format!("rundr-lead-sessions-{}", std::process::id()));
        let dir = Path::new("/home/me/.config/rundr/lead");
        assert_eq!(claude_sessions(&root, dir), root.join("projects").join("-home-me--config-rundr-lead"));
        assert!(!claude_has_session(&root, dir));
        let sessions = claude_sessions(&root, dir);
        std::fs::create_dir_all(&sessions).unwrap();
        assert!(!claude_has_session(&root, dir), "a folder without a session file");
        std::fs::write(sessions.join("5f.jsonl"), "{}\n").unwrap();
        assert!(claude_has_session(&root, dir));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn omp_always_continues_and_the_program_comes_first() {
        let dir = Path::new("/nonexistent/lead");
        let repo = Path::new("/src/shop");
        assert_eq!(lead_argv(Agent::Omp, dir, repo), ["omp", "--add-dir=/src/shop", "--continue"]);
        let claude = lead_argv(Agent::Claude, dir, repo);
        assert_eq!(&claude[..3], ["claude", "--add-dir", "/src/shop"], "the repository is added to the workspace: {claude:?}");
    }

    #[test]
    fn the_merge_confirm_names_the_request_its_title_and_the_target() {
        let it = item("w1");
        let text = merge_detail(&it, &review(ReviewState::Ready));
        assert!(text.contains("#7 \u{201c}Fix\u{201d}") && text.contains("feat-w1") && text.contains("`main`"), "{text}");
        let unknown = merge_detail(&it, &Review { target: String::new(), ..review(ReviewState::Ready) });
        assert!(unknown.contains("its target branch"), "{unknown}");
    }

    /// A state with no core, whose home has two work items and the reviews the last run saved.
    fn state(name: &str, saved: &[(&str, ReviewState)]) -> Rundr {
        let home = std::env::temp_dir().join(format!("rundr-lead-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        registry::update(&home, |r| {
            r.items.extend([item("w1"), item("w2")]);
            Ok(())
        })
        .unwrap();
        let saved: BTreeMap<&str, Review> = saved.iter().map(|(id, state)| (*id, review(*state))).collect();
        std::fs::write(home.join("reviews.json"), serde_json::to_string(&saved).unwrap()).unwrap();
        crate::settings::TEST_HOME.with(|h| *h.borrow_mut() = Some(home));
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        Rundr::new(Host { handle: app.handle() })
    }

    fn toasts(s: &mut Rundr) -> Vec<String> {
        s.toasts.pump(0.0);
        s.toasts.stack().entries().iter().map(|e| e.options.title.clone()).collect()
    }

    fn saved_states() -> BTreeMap<String, ReviewState> {
        let text = std::fs::read_to_string(crate::settings::file("reviews.json")).unwrap();
        serde_json::from_str::<BTreeMap<String, Review>>(&text).unwrap().into_iter().map(|(id, r)| (id, r.state)).collect()
    }

    #[test]
    fn what_changed_while_rundr_was_closed_is_news_and_a_first_look_is_not() {
        let mut s = state("closed", &[("w1", ReviewState::InReview)]);
        let mut tx = Tx::default();
        assert_eq!(s.lead.items.len(), 2, "the work list is read at once");
        assert_eq!(s.lead.state("w1"), Some(ReviewState::InReview), "and so is what the last run saved: states show before any poll");
        assert_eq!(s.lead.state("w2"), None);
        // w2 was never seen: its first poll is not news.
        s.review_arrived("w2", Ok(review(ReviewState::Ready)), &mut tx);
        assert!(toasts(&mut s).is_empty());
        // w1 turned ready while rundr was closed: the saved review was the old one.
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        assert_eq!(toasts(&mut s), ["Ready to merge"]);
        assert!(s.lead.unsent.is_empty(), "no lead runs, so the toast is all there is");
        assert_eq!(saved_states(), BTreeMap::from([("w1".to_owned(), ReviewState::Ready), ("w2".to_owned(), ReviewState::Ready)]));
        // The same answer again is not news.
        let id = s.toasts.stack().entries()[0].id;
        s.toasts.dismiss(id);
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        assert!(toasts(&mut s).is_empty());
    }

    #[test]
    fn a_failed_fetch_keeps_the_last_review_and_shows_the_error_until_one_works() {
        let mut s = state("error", &[("w1", ReviewState::InReview)]);
        let mut tx = Tx::default();
        s.review_arrived("w1", Err("`gh` is not logged in".into()), &mut tx);
        assert_eq!(s.lead.state("w1"), Some(ReviewState::InReview), "an error is never a state");
        assert_eq!(s.lead.tracked["w1"].error.as_deref(), Some("`gh` is not logged in"));
        assert!(toasts(&mut s).is_empty());
        s.review_arrived("w1", Ok(review(ReviewState::InReview)), &mut tx);
        assert_eq!(s.lead.tracked["w1"].error, None);
    }

    /// A lead terminal as the core lists it: `agent` is whether its foreground program is the agent.
    fn lead_terminal(s: &mut Rundr, address: &str, agent: bool) {
        lead_of(s, address, "app", agent);
    }

    /// A lead terminal of `project`.
    fn lead_of(s: &mut Rundr, address: &str, project: &str, agent: bool) {
        s.live.insert(address.to_owned(), json!({ "state": "live", "labels": { "rundr.role": "lead", "rundr.project": project }, "status": if agent { "idle" } else { "" }, "program": { "agent": agent, "shell": !agent } }));
    }

    fn news(item: &str, state: ReviewState, text: &str, attempts: u32) -> Unsent {
        Unsent { item: item.into(), project: "app".into(), state, text: text.into(), attempts }
    }

    #[test]
    fn news_the_lead_did_not_get_is_said_once_kept_and_sent_again_only_while_true() {
        let mut s = state("unsent", &[("w1", ReviewState::Ready)]);
        lead_terminal(&mut s, "t9", true);
        // The core refuses the news (no core here): queued, said once, kept.
        s.queue_news(news("w1", ReviewState::Ready, "<rundr/>", 0));
        assert_eq!(toasts(&mut s), ["The lead did not get the news"]);
        assert_eq!((s.lead.unsent.len(), s.lead.unsent[0].attempts), (1, 1));
        // It survives a restart: the next run still has it to send.
        assert_eq!(Lead::load().unsent, s.lead.unsent);
        // The next poll tries again: kept, not said again.
        s.retry_unsent();
        assert_eq!((s.lead.unsent.len(), s.lead.unsent[0].attempts), (1, 2));
        assert_eq!(toasts(&mut s).len(), 1);
        // The request moved on meanwhile: the news is stale and dropped.
        s.lead.tracked.get_mut("w1").unwrap().review = Some(review(ReviewState::InReview));
        s.retry_unsent();
        assert!(s.lead.unsent.is_empty());
        assert!(Lead::load().unsent.is_empty());
    }

    #[test]
    fn news_is_never_dropped_for_a_send_still_in_flight_and_a_newer_event_replaces_an_older_one() {
        let mut s = state("inflight", &[("w1", ReviewState::Ready)]);
        lead_terminal(&mut s, "t9", true);
        // "ready" is being typed into the lead (the core holds it while the person types).
        s.lead.unsent.push(news("w1", ReviewState::Ready, "ready", 0));
        s.lead.sending.insert("w1".into());
        // The request is merged meanwhile: that news is queued, not thrown away, and not sent twice at once.
        s.lead.tracked.get_mut("w1").unwrap().review = Some(review(ReviewState::Merged));
        s.queue_news(news("w1", ReviewState::Merged, "merged", 0));
        assert_eq!(s.lead.unsent.iter().map(|u| u.text.as_str()).collect::<Vec<_>>(), ["merged"], "newer replaces the undelivered older one");
        assert!(s.lead.sending.contains("w1"));
        // The first send finishes (delivered, or refused): the newer news is still there and goes next.
        s.sent(news("w1", ReviewState::Ready, "ready", 0), Ok(()));
        assert_eq!(s.lead.unsent.iter().map(|u| u.text.as_str()).collect::<Vec<_>>(), ["merged"]);
        assert_eq!(s.lead.unsent[0].attempts, 1, "and was sent (and refused here: no core)");
        s.sent(news("w1", ReviewState::Ready, "ready", 0), Err("refused".into()));
        assert_eq!(s.lead.unsent.iter().map(|u| u.text.as_str()).collect::<Vec<_>>(), ["merged"], "an old failure does not push the newer news out");
        s.sent(news("w1", ReviewState::Merged, "merged", 1), Ok(()));
        assert!(s.lead.unsent.is_empty());
    }

    #[test]
    fn a_lead_terminal_showing_a_shell_is_not_running_and_is_not_typed_into() {
        let mut s = state("shell", &[("w1", ReviewState::InReview)]);
        assert_eq!(s.lead_status("app"), LeadStatus::NotRunning);
        lead_terminal(&mut s, "t9", false);
        assert_eq!((s.lead_address("app"), s.lead_shell("app").as_deref(), s.lead_status("app")), (None, Some("t9"), LeadStatus::NotRunning));
        // News is kept for it (toast, queued) and nothing is sent: no attempt was made.
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut Tx::default());
        assert_eq!(s.lead.unsent.len(), 1);
        assert_eq!(s.lead.unsent[0].attempts, 0);
        assert_eq!(toasts(&mut s), ["Ready to merge"], "a toast only, the send was not tried");
        // The agent runs again: the kept news is sent (and refused here, as there is no core).
        lead_terminal(&mut s, "t9", true);
        assert_eq!(s.lead_address("app").as_deref(), Some("t9"));
        s.retry_unsent();
        assert_eq!(s.lead.unsent[0].attempts, 1);
    }

    #[test]
    fn of_two_lead_terminals_the_one_running_the_agent_wins_then_the_lowest_number() {
        let mut s = state("two", &[]);
        lead_terminal(&mut s, "t10", true);
        lead_terminal(&mut s, "t9", true);
        assert_eq!(s.lead_address("app").as_deref(), Some("t9"), "t9 comes before t10");
        lead_terminal(&mut s, "t3", false);
        assert_eq!(s.lead_address("app").as_deref(), Some("t9"), "a shell never beats an agent");
        assert_eq!(s.lead_shell("app").as_deref(), Some("t3"));
    }

    #[test]
    fn news_goes_to_the_lead_of_the_items_project_and_never_to_another() {
        let mut s = state("routing", &[("w1", ReviewState::InReview), ("w2", ReviewState::InReview)]);
        // w2 belongs to the project `api`; both projects have a lead terminal, t9 for app and t10 for api.
        s.lead.items[1].project = "api".into();
        lead_of(&mut s, "t9", "app", true);
        lead_of(&mut s, "t10", "api", false);
        assert_eq!((s.lead_address("app").as_deref(), s.lead_address("api")), (Some("t9"), None), "api's terminal shows a shell: api has no lead running, and app's lead is not api's");
        let mut tx = Tx::default();
        s.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        s.review_arrived("w2", Ok(review(ReviewState::Ready)), &mut tx);
        let attempts = |s: &Rundr, id: &str| s.lead.unsent.iter().find(|u| u.item == id).map(|u| (u.project.clone(), u.attempts));
        // app's news was sent to app's lead (refused here for want of a core: tried). api's was kept for
        // api's lead, not typed into app's: no attempt.
        assert!(attempts(&s, "w1").is_some_and(|(p, n)| p == "app" && n >= 1), "{:?}", attempts(&s, "w1"));
        assert_eq!(attempts(&s, "w2"), Some(("api".into(), 0)));
        // api's agent runs again: its news goes now; app's is not sent again by that.
        lead_of(&mut s, "t10", "api", true);
        s.retry_unsent();
        assert!(attempts(&s, "w2").is_some_and(|(_, n)| n >= 1));
        // With no lead terminal at all for a project the news is a toast only.
        let mut none = state("routing-none", &[("w1", ReviewState::InReview)]);
        lead_of(&mut none, "t9", "other", true);
        none.review_arrived("w1", Ok(review(ReviewState::Ready)), &mut tx);
        assert!(none.lead.unsent.is_empty(), "another project's lead is not a lead for this one");
    }

    /// A shown space with `folder` as its first terminal's folder, in a repository `repo` (or none).
    fn space_in(s: &mut Rundr, id: &str, terminal: &str, folder: &str, repo: Option<&str>) {
        s.model.add_space(id, "", folder, rundr_core::model::Tab::new(&format!("tab-{id}"), "", &format!("p-{id}"), terminal));
        let info = match repo {
            Some(r) => rundr_core::model::FolderInfo { top: folder.into(), branch: Some("main".into()), main: r.into(), id: format!("{r}/.git") },
            None => rundr_core::model::FolderInfo { top: folder.into(), ..Default::default() },
        };
        s.model.folder_info.insert(terminal.into(), info);
    }

    /// Projects and Other do not fold any more: what an older version saved for them (`project:<id>`, `other`) loads harmlessly and
    /// is dropped, a remote machine's fold is kept (it still folds), and the unknown keys an old file has are ignored.
    #[test]
    fn old_fold_keys_load_harmlessly_and_only_a_machine_stays_folded() {
        let s = state("fold", &[]);
        let home = crate::settings::home_dir();
        std::fs::write(home.join("ui.json"), r#"{"sidebar_width": 300, "folded": ["project:/one/api/.git", "other", "machine:devbox"], "something_else": 1}"#).unwrap();
        std::fs::write(home.join("agents.json"), r#"{"sort": "urgency", "folded": ["project:/one/api/.git"], "pins": ["t1"]}"#).unwrap();
        let app = rune::App::new(rune::AppSpec::new("test", (1.0, 1.0), || unreachable!("tests never open a window"), |_: &Rundr, _: &mut rune::Cx<Rundr>| rune::el()));
        let mut again = Rundr::new(Host { handle: app.handle() });
        drop(s);
        assert_eq!(again.ui.sidebar_width, 300.0, "the file still reads");
        assert_eq!(again.ui.folded, ["machine:devbox"], "a machine's fold stays; a project's and Other's are dropped");
        assert!(!again.folded("project:/one/api/.git") && !again.folded("other") && again.folded("machine:devbox"));
        assert_eq!((again.tracker.pins.clone(), again.tracker.sort), (vec!["t1".to_owned()], crate::agents::Sort::Urgency), "agents.json reads too");
        // And a machine's fold is what is saved from here on.
        again.toggle_folded("machine:other");
        assert!(std::fs::read_to_string(home.join("ui.json")).unwrap().contains("machine:other"));
        assert!(!std::fs::read_to_string(home.join("ui.json")).unwrap().contains("project:"));
    }

    #[test]
    fn lead_open_chooses_the_project_of_the_shown_space_and_says_so_outside_a_repository() {
        let mut s = state("open", &[]);
        s.lead.items.clear();
        space_in(&mut s, "sp1", "t1", "/work/api-wt-fix", Some("/work/api"));
        space_in(&mut s, "sp2", "t2", "/work/app", Some("/work/app"));
        space_in(&mut s, "sp3", "t3", "/tmp", None);
        let at = |s: &mut Rundr, id: &str| {
            s.model.active = Some(id.into());
            s.focused_project().map(|p| (p.name, p.id))
        };
        assert_eq!(at(&mut s, "sp1"), Ok(("api".into(), "/work/api/.git".into())), "a worktree belongs to its main checkout's project");
        assert_eq!(at(&mut s, "sp2"), Ok(("app".into(), "/work/app/.git".into())));
        assert!(at(&mut s, "sp3").unwrap_err().contains("not in a git repository"));
    }

    /// A project is shown by its space's name everywhere the person reads it (the lead's space is `Lead · <that name>`, and a
    /// rename follows), while the project itself stays the repository's: its name (the lead folder's, the worktrees') is the folder's.
    #[test]
    fn a_leads_space_and_the_titles_carry_the_name_the_sidebar_shows_and_the_project_keeps_the_folders() {
        let mut s = state("title", &[]);
        s.lead.items.clear();
        space_in(&mut s, "sp1", "t1", "/work/api", Some("/work/api"));
        let p = s.project_by_id("/work/api/.git").unwrap();
        assert_eq!((s.project_label(&p.id, &p.name).as_str(), s.lead_space_name(&p).as_str()), ("api", "Lead \u{b7} api"));
        s.model.spaces[0].name = "Gateway".into();
        let p = s.project_by_id("/work/api/.git").unwrap();
        assert_eq!(p.name, "api", "the project's own name is the repository folder's");
        assert_eq!((s.project_label(&p.id, &p.name).as_str(), s.lead_space_name(&p).as_str()), ("Gateway", "Lead \u{b7} Gateway"));
        // The space of a lead that has been asked for, named like that, does not name the project: with the person's name gone
        // from the first space the folder's name is back.
        space_in(&mut s, "sp2", "t2", "/work/api", Some("/work/api"));
        s.model.spaces[1].name = "Lead \u{b7} Gateway".into();
        s.lead.starting.insert("/work/api/.git".into(), ("t2".into(), std::time::Instant::now()));
        s.model.spaces[0].name = String::new();
        assert_eq!(s.project_label("/work/api/.git", "x"), "api");
        assert_eq!(s.project_label("/nowhere/.git", "fallback"), "fallback");
    }

    #[test]
    fn a_header_can_open_the_lead_of_a_project_known_only_by_an_open_space() {
        let mut s = state("by-space", &[]);
        s.lead.items.clear();
        assert!(s.project_by_id("/src/shop/.git").is_none());
        space_in(&mut s, "sp1", "t1", "/src/shop", Some("/src/shop"));
        let p = s.project_by_id("/src/shop/.git").unwrap();
        assert_eq!((p.name.as_str(), p.repo.to_str()), ("shop", Some("/src/shop")));
    }

    #[test]
    fn a_confirmed_merge_is_refused_when_the_request_or_its_head_is_not_the_one_shown() {
        let now = review(ReviewState::Ready);
        assert_eq!(pin_mismatch(7, "abc123", &now), None);
        assert_eq!(pin_mismatch(7, "", &now), None, "a script that gave no head pins the number only");
        let pushed = pin_mismatch(7, "def456", &now).unwrap();
        assert!(pushed.contains("#7 changed") && pushed.contains("def456") && pushed.contains("abc123") && pushed.contains("Nothing was merged"), "{pushed}");
        assert!(pin_mismatch(6, "abc123", &now).unwrap().contains("now has #7"));
        assert!(pin_mismatch(7, "abc123", &Review::none()).unwrap().contains("no request"));
        // The cached request already differs when the dialog is confirmed: refused before any thread starts.
        let mut s = state("pin", &[("w2", ReviewState::Ready)]);
        let mut tx = Tx::default();
        let err = s.merge_request("w2", true, Some((7, "other".into())), true, &mut tx).unwrap_err();
        assert!(err.contains("changed since you were asked"), "{err}");
        assert!(s.lead.merging.is_empty());
    }

    #[test]
    fn an_item_that_leaves_the_work_list_leaves_the_saved_reviews() {
        let mut s = state("gone", &[("w1", ReviewState::Ready), ("w2", ReviewState::Draft)]);
        s.save_reviews();
        assert_eq!(saved_states().len(), 2);
        s.work_loaded(Ok(vec![item("w2")]), &mut Tx::default());
        assert_eq!(saved_states(), BTreeMap::from([("w2".to_owned(), ReviewState::Draft)]));
        assert!(s.lead.item("w1").is_none());
    }

    #[test]
    fn merging_is_offered_only_for_a_ready_request_and_always_asks_first() {
        let mut s = state("merge", &[("w1", ReviewState::InReview), ("w2", ReviewState::Ready)]);
        let mut tx = Tx::default();
        assert!(!s.can_merge("w1") && s.can_merge("w2"));
        assert!(s.merge_request("w1", false, None, true, &mut tx).unwrap_err().contains("not ready"));
        assert!(s.merge_request("w1", true, None, true, &mut tx).unwrap_err().contains("not ready"), "confirmed does not make an unready request ready");
        assert!(s.merge_request("w2", false, None, false, &mut tx).is_err(), "a script must say it confirmed");
        assert!(s.overlays.is_empty());
        s.merge_request("w2", false, None, true, &mut tx).unwrap();
        match s.overlays.last() {
            Some(Overlay::Confirm { title, detail, action, command, args }) => {
                assert_eq!((action.as_str(), command.as_str(), args["confirmed"].as_bool()), ("Merge", "review.merge", Some(true)));
                assert_eq!((args["number"].as_u64(), args["head"].as_str()), (Some(7), Some("abc123")), "the dialog pins what it showed");
                assert!(title.contains("#7") && detail.contains("`main`"), "{title} / {detail}");
            }
            _ => panic!("the merge asks first"),
        }
        assert!(s.lead.merging.is_empty(), "nothing merges until it is confirmed");
    }
}
