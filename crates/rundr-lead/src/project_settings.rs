//! What a project may decide for itself: which agent runs its lead, whether that lead may merge when a request
//! is ready, and the base branch its workers are cut from by default. Stored in `$RUNDR_HOME/projects.json`, keyed by
//! the project's id, written only by the project settings dialog. It is not in the lead's working folder
//! (`lead/<slug>/`): the lead is told to edit files there, and a setting that grants a permission must not be
//! one it can write while doing its work. Each field that is unset falls back to the global setting (`settings.json`'s
//! `lead`), and the base to the repository's default branch.
//!
//! Merging is further guarded by [`crate::grants`]: `merge_when_ready: true` here is a request, in force only
//! where the dialog confirmed it.

use crate::agent::Agent;
use crate::grants::{self, Grants};
use crate::project::Project;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const FILE: &str = "projects.json";

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct ProjectSettings {
    /// The agent that runs the project's lead and its workers by default.
    pub agent: Option<Agent>,
    /// Whether the project's lead may merge a ready request on its own.
    pub merge_when_ready: Option<bool>,
    /// The branch workers are cut from when `rundr work start` gets no `--base` (`origin/main`, `develop`).
    pub base: Option<String>,
}

/// Where a setting in force comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// This project's own setting.
    Project,
    /// The global setting.
    Global,
    /// Neither: the repository's default branch (only the base).
    Repository,
}

/// The settings in force, each with where it came from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Effective {
    pub agent: (Agent, Source),
    /// Whether a lead may merge, and who decided. Only a confirmed grant counts as on.
    pub merge_when_ready: (bool, Source),
    /// A file says merging is on (for `merge_when_ready.1`) but rundr's dialogs did not confirm it, so it is off.
    pub merge_unconfirmed: bool,
    /// `None`: the repository's default branch.
    pub base: (Option<String>, Source),
}

impl ProjectSettings {
    /// What is in force for the project with this `id`, given the global settings and what is confirmed.
    pub fn effective(&self, id: &str, global_agent: Agent, global_merge: bool, grants: &Grants) -> Effective {
        fn pick<T>(own: Option<T>, global: T) -> (T, Source) {
            own.map_or((global, Source::Global), |v| (v, Source::Project))
        }
        let base = self.base.clone().filter(|b| !b.trim().is_empty());
        let (asked, from) = pick(self.merge_when_ready, global_merge);
        let confirmed = match from {
            Source::Project => grants.projects.contains(id),
            _ => grants.global,
        };
        Effective {
            agent: pick(self.agent, global_agent),
            merge_when_ready: (asked && confirmed, from),
            merge_unconfirmed: asked && !confirmed,
            base: match base {
                Some(b) => (Some(b.trim().to_owned()), Source::Project),
                None => (None, Source::Repository),
            },
        }
    }

    pub fn is_default(&self) -> bool {
        *self == ProjectSettings::default()
    }
}

/// The file: `$RUNDR_HOME/projects.json`.
pub fn path(home: &Path) -> PathBuf {
    home.join(FILE)
}

/// Every project's settings. Missing: none. A file that does not read is an error naming it: a setting that guards
/// merging must not silently become "unset".
pub fn load_all(home: &Path) -> Result<BTreeMap<String, ProjectSettings>, String> {
    let file = path(home);
    match std::fs::read_to_string(&file) {
        Ok(text) if text.trim().is_empty() => Ok(BTreeMap::new()),
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("{}: {e}", file.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(format!("{}: {e}", file.display())),
    }
}

/// The settings of the project with this id (defaults for one that has none).
pub fn load_id(home: &Path, id: &str) -> Result<ProjectSettings, String> {
    Ok(load_all(home)?.remove(id).unwrap_or_default())
}

/// Writes the project's settings and, with them, whether its merging is confirmed (an `Allow` pressed in the dialog
/// is a confirmation; this is the only place one is made for a project). Atomic: written beside and renamed. Nothing
/// is written for settings that are all unset when the project has none yet. The other projects' settings stay as
/// they are, and so does what is confirmed for them.
pub fn save(home: &Path, project: &Project, settings: &ProjectSettings) -> Result<(), String> {
    let mut all = load_all(home)?;
    if settings.is_default() && !all.contains_key(&project.id) {
        return Ok(());
    }
    // The grant first: if it cannot be written the setting is not either, so the file never asks for more than is confirmed
    // by anything but a person editing it.
    grants::set_project(home, &project.id, settings.merge_when_ready == Some(true))?;
    if settings.is_default() {
        all.remove(&project.id);
    } else {
        all.insert(project.id.clone(), settings.clone());
    }
    let file = path(home);
    let text = serde_json::to_string_pretty(&all).map_err(|e| e.to_string())? + "\n";
    let tmp = file.with_extension("json.tmp");
    std::fs::create_dir_all(home).map_err(|e| format!("cannot create {}: {e}", home.display()))?;
    std::fs::write(&tmp, text).map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, &file).map_err(|e| format!("cannot write {}: {e}", file.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("rundr-pset-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn project() -> Project {
        Project { id: "/src/app/.git".into(), name: "app".into(), repo: "/src/app".into() }
    }

    fn granted(global: bool, projects: &[&str]) -> Grants {
        Grants { global, projects: projects.iter().map(|p| (*p).to_owned()).collect() }
    }

    #[test]
    fn an_unset_field_falls_back_to_the_global_setting_and_a_set_one_wins() {
        let on = granted(true, &[]);
        let none = ProjectSettings::default().effective("/a/.git", Agent::Claude, true, &on);
        assert_eq!((none.agent, none.merge_when_ready, none.base), ((Agent::Claude, Source::Global), (true, Source::Global), (None, Source::Repository)));
        let own = ProjectSettings { agent: Some(Agent::Omp), merge_when_ready: Some(false), base: Some(" develop ".into()) }.effective("/a/.git", Agent::Claude, true, &on);
        assert_eq!((own.agent, own.merge_when_ready, own.base), ((Agent::Omp, Source::Project), (false, Source::Project), (Some("develop".into()), Source::Project)), "an explicit off beats a global on");
        assert_eq!(ProjectSettings { base: Some("  ".into()), ..Default::default() }.effective("/a/.git", Agent::Omp, false, &on).base, (None, Source::Repository), "a blank base is unset");
    }

    #[test]
    fn a_file_that_asks_for_merging_is_not_a_grant_until_the_dialog_confirmed_it() {
        let ask = ProjectSettings { merge_when_ready: Some(true), ..Default::default() };
        let id = "/a/.git";
        let e = ask.effective(id, Agent::Claude, false, &Grants::default());
        assert_eq!((e.merge_when_ready, e.merge_unconfirmed), ((false, Source::Project), true), "asked for in a file, never confirmed: off, and said so");
        assert!(ask.effective(id, Agent::Claude, false, &granted(true, &["/b/.git"])).merge_unconfirmed, "another project's grant, or the global one, is not this project's");
        let e = ask.effective(id, Agent::Claude, false, &granted(false, &[id]));
        assert_eq!((e.merge_when_ready, e.merge_unconfirmed), ((true, Source::Project), false));
        // The global setting needs the global grant, and a project with no setting of its own follows it.
        let none = ProjectSettings::default();
        assert!(none.effective(id, Agent::Claude, true, &granted(false, &[id])).merge_unconfirmed, "a project grant does not confirm the global setting");
        assert!(none.effective(id, Agent::Claude, true, &granted(true, &[])).merge_when_ready.0);
        // Turning merging off never needs a confirmation.
        assert_eq!(none.effective(id, Agent::Claude, false, &Grants::default()).merge_when_ready, (false, Source::Global));
    }

    #[test]
    fn settings_live_in_one_file_in_rundrs_home_keyed_by_project_and_come_back() {
        let home = temp("save");
        let p = project();
        assert_eq!(load_id(&home, &p.id).unwrap(), ProjectSettings::default(), "no file, no settings");
        save(&home, &p, &ProjectSettings::default()).unwrap();
        assert!(!path(&home).exists(), "nothing is written for nothing");
        let s = ProjectSettings { agent: Some(Agent::Omp), merge_when_ready: Some(true), base: Some("origin/develop".into()) };
        save(&home, &p, &s).unwrap();
        assert_eq!(load_id(&home, &p.id).unwrap(), s);
        assert!(grants::load(&home).projects.contains(&p.id), "pressing Allow confirmed it");
        // Another project's settings are not this one's, and saving one leaves the other as it was.
        let other = Project { id: "/src/other/.git".into(), name: "other".into(), repo: "/src/other".into() };
        assert_eq!(load_id(&home, &other.id).unwrap(), ProjectSettings::default());
        save(&home, &other, &ProjectSettings { base: Some("main".into()), ..Default::default() }).unwrap();
        assert_eq!(load_id(&home, &p.id).unwrap(), s);
        assert!(grants::load(&home).projects.contains(&p.id) && !grants::load(&home).projects.contains(&other.id));
        // Don't allow withdraws the confirmation.
        save(&home, &p, &ProjectSettings { merge_when_ready: Some(false), ..s }).unwrap();
        assert!(!grants::load(&home).projects.contains(&p.id));
        assert!(!home.join("lead").exists(), "nothing of it is in a lead's folder");
    }

    /// The review's P1: the lead wrote `{"merge_when_ready": true}` in its own working folder and `rundr review merge`
    /// went on to the forge. Wherever a file grants it now, that is not a grant.
    #[test]
    fn a_lead_that_writes_a_setting_file_gets_no_permission() {
        let home = temp("selfgrant");
        let p = project();
        save(&home, &p, &ProjectSettings { merge_when_ready: Some(false), ..Default::default() }).unwrap();
        // What the lead can do: write files in its folder, and in the home.
        let lead_dir = crate::registry::lead_dir(&home).join("app");
        std::fs::create_dir_all(&lead_dir).unwrap();
        std::fs::write(lead_dir.join("settings.json"), r#"{"merge_when_ready": true}"#).unwrap();
        std::fs::write(path(&home), format!(r#"{{"{}": {{"merge_when_ready": true}}}}"#, p.id)).unwrap();
        let asked = load_id(&home, &p.id).unwrap();
        assert_eq!(asked.merge_when_ready, Some(true), "the file does say it");
        let e = asked.effective(&p.id, Agent::Claude, false, &grants::load(&home));
        assert!(!e.merge_when_ready.0 && e.merge_unconfirmed, "but it is not in force: {e:?}");
        // The seal does not verify for a grants file it wrote itself without the key.
        std::fs::write(home.join("merge-grants.json"), format!(r#"{{"global": false, "projects": ["{}"], "seal": "{}"}}"#, p.id, "0".repeat(64))).unwrap();
        assert!(!grants::load(&home).projects.contains(&p.id));
    }

    #[test]
    fn a_file_that_does_not_read_is_an_error_that_names_it() {
        let home = temp("bad");
        let p = project();
        save(&home, &p, &ProjectSettings { merge_when_ready: Some(false), ..Default::default() }).unwrap();
        std::fs::write(path(&home), "{ not json").unwrap();
        assert!(load_id(&home, &p.id).unwrap_err().contains("projects.json"));
        assert!(save(&home, &p, &ProjectSettings::default()).is_err(), "and nothing is written over it");
    }
}
