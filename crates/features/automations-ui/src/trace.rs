//! What an automation did in a space the person has not looked at since: the line under the space's row in the sidebar ("4 min ago · Pipeline failed → fix it"). It is gone once that run was listed on the Activity
//! tab, of the space or of every space. What was seen is the time of the last run **listed**, not the time of the look: a run the window's copy did not have yet is never taken for seen.

use rundr_automations::model::Ms;
use rundr_ui::rows::Standing;
use std::collections::BTreeMap;

use crate::*;

/// What the person has seen of each workspace's runs; the window keeps it with its own things (`ui.json`).
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Traces {
    /// Runs up to here are old news everywhere: when the window first kept this. 0: not started, so there is no line.
    pub from: Ms,
    /// The last run seen, by workspace key.
    pub seen: BTreeMap<String, Ms>,
}

impl Traces {
    fn after(&self, workspace: &str) -> Ms {
        self.seen.get(workspace).copied().unwrap_or(0).max(self.from)
    }
}

/// The line of a space.
pub struct Trace {
    pub words: String,
    pub standing: Standing,
}

fn unseen(s: &dyn AutosHost, workspace: &str) -> Option<(Ms, String, bool)> {
    let traces = &s.autos().traces;
    if traces.from <= 0 {
        return None;
    }
    autos_engine(s)?.latest_run(workspace, traces.after(workspace))
}

/// The last run in `space` that the person has not seen.
pub fn autos_trace(s: &dyn AutosHost, space: &str) -> Option<Trace> {
    let (at, name, failed) = unseen(s, &s.workspace_key(space)?)?;
    // The time first: the line is cut at its end, where a long name can spare the room.
    let ago = rundr_ui::when::ago(at, autos_now(s));
    let when = if failed { format!("Failed {ago}") } else { rundr_ui::when::capitalised(&ago) };
    Some(Trace { words: format!("{when} \u{b7} {name}"), standing: if failed { Standing::Blocked } else { Standing::Open } })
}

/// When the runs the sidebar's lines are about happened: their words change with the clock.
pub(crate) fn times(s: &dyn AutosHost) -> Vec<Ms> {
    if s.autos().traces.from <= 0 {
        return Vec::new();
    }
    s.space_ids().iter().filter_map(|id| unseen(s, &s.workspace_key(id)?)).map(|(at, ..)| at).collect()
}

/// The runs the Activity tab lists now are seen (nothing while another part of the page is in front).
pub(crate) fn saw(s: &mut dyn AutosHost) {
    if s.autos().tab != Tab::Activity || s.autos().mode != mode::State::Browsing {
        return;
    }
    let shown = s.autos().workspace.clone();
    let last: Vec<(String, Ms)> = autos_workspaces(s).into_iter().filter(|(key, _)| shown.as_ref().is_none_or(|w| w == key)).filter_map(|(key, _)| unseen(s, &key).map(|(at, ..)| (key, at))).collect();
    s.autos_mut().traces.seen.extend(last);
}

/// Opens the Activity tab: every space's, or one workspace's.
pub fn autos_activity(s: &mut dyn AutosHost, workspace: Option<String>) {
    open_autos(s, workspace);
    s.autos_mut().tab = Tab::Activity;
    saw(s);
}

impl Page {
    /// Takes up what the window kept: when the page was last in front, and what was seen of the runs (from now on, the first time).
    pub fn restore(&mut self, last_here: Ms, traces: Traces, now: Ms) {
        self.last_here = last_here;
        self.traces = traces;
        if self.traces.from <= 0 {
            self.traces.from = now;
        }
    }

    /// Puts what the window is to keep in its place; nothing before [`Page::restore`], which would forget it.
    pub fn keep(&self, last_here: &mut Ms, traces: &mut Traces) {
        if self.last_here > 0 {
            *last_here = self.last_here;
        }
        if self.traces.from > 0 {
            *traces = self.traces.clone();
        }
    }
}
