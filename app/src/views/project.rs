//! A project's own lead settings, in a dialog built like the Settings window's controls: the agent that runs its lead, whether
//! that lead may merge when ready, and the base branch its workers are cut from. Each is "from the global setting" until the
//! project sets it, and the dialog says which is in force. A change is saved as it is made (the base branch when it is
//! committed: Enter, leaving the field or closing the dialog), in `$RUNDR_HOME/projects.json`: not in the lead's folder,
//! which the lead writes in. Pressing Allow here is what confirms that the lead may merge.

use crate::state::Rundr;
use rundr_lead::project::Project;
use rundr_lead::project_settings::{self, ProjectSettings, Source};
use rundr_lead::Agent;
use rune::{Cx, El, KeyEvent, Tx, col, row, text};
use rune_kit::{Kit, SegmentedControl, TextInput};
use serde_json::{Value, json};

/// What the dialog holds while it is open.
pub struct Dialog {
    pub project: Option<Project>,
    pub settings: ProjectSettings,
    /// The base branch field.
    pub base: rune::TextEdit,
    /// Why a save failed (shown; the dialog stays editable).
    pub error: Option<String>,
    /// The file does not read: it is left as it is, and nothing is saved over it. Set only by the load.
    pub locked: Option<String>,
    /// A file asked for the lead to merge but it was never turned on in rundr: shown as unset until it is chosen here.
    pub unconfirmed: bool,
}

impl Default for Dialog {
    fn default() -> Dialog {
        Dialog { project: None, settings: ProjectSettings::default(), base: rune::TextEdit::new(""), error: None, locked: None, unconfirmed: false }
    }
}

impl Rundr {
    /// `project.settings`: opens the dialog for a project (default: the project of the shown space).
    pub fn open_project_settings(&mut self, named: Option<&str>) -> Result<Value, String> {
        let project = match named {
            Some(id) => self.project_by_id(id).ok_or_else(|| format!("no project {id:?}"))?,
            None => self.focused_project()?,
        };
        let (mut settings, locked) = if crate::scenes::requested() {
            (self.project_settings_of(&project.id), None)
        } else {
            match project_settings::load_id(&crate::settings::home_dir(), &project.id) {
                Ok(s) => (s, None),
                Err(e) => (ProjectSettings::default(), Some(e)),
            }
        };
        // Asked for in a file and never confirmed here: not in force, so not shown as chosen.
        let unconfirmed = settings.merge_when_ready == Some(true) && !self.lead.permissions.grants.projects.contains(&project.id);
        if unconfirmed {
            settings.merge_when_ready = None;
        }
        self.project_dialog = Dialog { base: rune::TextEdit::new(settings.base.clone().unwrap_or_default()), settings, project: Some(project.clone()), error: None, locked, unconfirmed };
        self.open_overlay(crate::state::Overlay::ProjectSettings);
        Ok(json!({ "project": project.id }))
    }

    /// Saves the dialog's settings; a failure stays in the dialog (and says why: not that the file does not read).
    fn save_project_dialog(&mut self) {
        let Some(project) = self.project_dialog.project.clone() else { return };
        if self.project_dialog.locked.is_some() {
            // The file does not read: changing it here would overwrite what is in it.
            return;
        }
        let s = self.project_dialog.settings.clone();
        match self.save_project_settings(&project, s) {
            Ok(()) => {
                self.project_dialog.error = None;
                // What was saved is confirmed: nothing is waiting any more.
                self.project_dialog.unconfirmed &= self.project_dialog.settings.merge_when_ready.is_none();
            }
            Err(e) => self.project_dialog.error = Some(e),
        }
    }

    /// Saves the base branch when the field holds something other than what was saved: on Enter, when the field is left and
    /// when the dialog closes, never per keystroke (a `rundr work start` meanwhile would be cut from half a name).
    pub fn commit_project_base(&mut self) {
        let text = self.project_dialog.base.text.trim().to_owned();
        let base = (!text.is_empty()).then_some(text);
        if self.project_dialog.project.is_none() || self.project_dialog.settings.base == base {
            return;
        }
        self.project_dialog.settings.base = base;
        self.save_project_dialog();
    }

    /// The poll's turn: a base branch typed and left (focus moved away) is saved.
    pub fn project_dialog_blurred(&mut self) {
        if matches!(self.overlays.last(), Some(crate::state::Overlay::ProjectSettings)) && !self.project_dialog.base.focused {
            self.commit_project_base();
        }
    }
}

fn caption((text_, from): (String, Source), what: &str) -> String {
    match from {
        Source::Project => format!("In force: {text_} (this project's setting)"),
        Source::Global => format!("In force: {text_} (the global setting)"),
        Source::Repository => format!("In force: {what}"),
    }
}

fn agent_name(a: Agent) -> String {
    match a {
        Agent::Claude => "Claude Code".to_owned(),
        Agent::Omp => "omp".to_owned(),
    }
}

/// One setting: its name, the control, and which setting is in force.
fn setting(k: &Kit, key: &str, label: &str, control: El, caption: String) -> El {
    let c = &k.c;
    col()
        .key(key.to_owned())
        .w_full()
        .py(8.0)
        .gap(4.0)
        .child(row().w_full().center_y().justify_between().child(text(label.to_owned()).font(k.ty.ui).color(c.text_base)).child(control))
        .child(text(caption).key(format!("{key}-caption")).font(k.ty.small).color(c.text_muted).wrap())
}

pub fn project_settings(s: &Rundr, _cx: &mut Cx<Rundr>, k: &Kit, layer: &mut Vec<El>) {
    let c = &k.c;
    let d = &s.project_dialog;
    let Some(project) = &d.project else { return };
    let in_force = d.settings.effective(&project.id, s.settings.lead.agent, s.settings.lead.merge_when_ready, &s.lead.permissions.grants);

    let agent = SegmentedControl::new(&["Global", "Claude Code", "omp"], Some(match d.settings.agent {
        None => 0,
        Some(Agent::Claude) => 1,
        Some(Agent::Omp) => 2,
    }))
    .label("Lead agent")
    .width(Some(340.0))
    .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| {
        s.project_dialog.settings.agent = [None, Some(Agent::Claude), Some(Agent::Omp)][i.min(2)];
        s.commit_project_base();
        s.save_project_dialog();
    })
    .build(k);
    let merge = SegmentedControl::new(&["Global", "Allow", "Don't allow"], Some(match d.settings.merge_when_ready {
        None => 0,
        Some(true) => 1,
        Some(false) => 2,
    }))
    .label("Lead may merge")
    .width(Some(340.0))
    .on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| {
        s.project_dialog.settings.merge_when_ready = [None, Some(true), Some(false)][i.min(2)];
        s.commit_project_base();
        s.save_project_dialog();
    })
    .build(k);
    let base = TextInput::new(&d.base)
        .placeholder("repository default")
        .label("Base branch")
        .width(Some(340.0))
        .on_edit(|s: &mut Rundr| &mut s.project_dialog.base)
        .on_key(|_: &mut Rundr, _: &KeyEvent, _: &mut Tx| false)
        .on_submit(|s: &mut Rundr, _tx: &mut Tx| s.commit_project_base())
        .build(k)
        .key("project-base-input");
    let mut body = col()
        .key("project-body")
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(2.0)
        .child(setting(k, "project-agent", "Lead agent", agent, caption((agent_name(in_force.agent.0), in_force.agent.1), "")))
        .child(setting(
            k,
            "project-merge",
            "Lead may merge",
            merge,
            format!(
                "{}{}",
                caption((if in_force.merge_when_ready.0 { "may merge when a request is ready" } else { "may not merge" }.to_owned(), in_force.merge_when_ready.1), ""),
                if d.unconfirmed || in_force.merge_unconfirmed { ". A file asked for it, but it was not turned on here, so it is off: choose Allow to turn it on" } else { "" }
            ),
        ))
        .child(setting(
            k,
            "project-base",
            "Base branch",
            base,
            caption((in_force.base.0.clone().unwrap_or_default(), in_force.base.1), "the repository's default branch (where origin/HEAD points) for workers cut without --base"),
        ));
    // A scene reads and writes no file: it names the place without the machine's path.
    let file = if crate::scenes::requested() { "projects.json in rundr's folder".to_owned() } else { project_settings::path(&crate::settings::home_dir()).display().to_string() };
    body = body.child(text(format!("Global: the Settings window. Saved for {} in {file}", s.project_label(&project.id, &project.name))).key("project-saved").font(k.ty.small).color(c.text_faint).wrap().pt(8.0));
    if let Some(e) = &d.locked {
        body = body.child(text(format!("This file does not read and is not changed from here: {e}")).key("project-error").font(k.ty.small).color(c.danger.fg).wrap());
    } else if let Some(e) = &d.error {
        body = body.child(text(format!("Not saved: {e}")).key("project-error").font(k.ty.small).color(c.danger.fg).wrap());
    }
    super::overlays::dialog("project-settings", &format!("Project settings \u{b7} {}", s.project_label(&project.id, &project.name)), 520.0).fit().child(body).build(k, layer);
}
