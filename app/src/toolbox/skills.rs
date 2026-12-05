//! Settings › Terminal › Agents: what the window does about rundr's skills (`agent_skills`, docs/skills.md). It follows the setting on a worker (`rundr_skills::wire`: at the window's start and when
//! the setting changes; never on the UI thread, never in a scene or a test, which have no disk of the person's), keeps what the last job found, and tells the launch of an agent how to call this binary.

use crate::state::Rundr;
use opencode_ui::style::UI_SMALL;
use rune::{El, Tx, col, row as hrow, text};
use rune_kit::{Kit, SegmentedControl};
use rundr_feature_settings::{Entry, Section, always};
use rundr_settings::{AgentSkills, rows::{note, stacked}};
use rundr_skills::wire::{self, Ask, Outcome};

pub const ENTRIES: &[Entry<Rundr>] = &[Entry {
    key: "agent-skills", section: Section::Terminal, group: "Agents", title: "rundr's skills for agents", fields: &["agent_skills"], shown: always, build: row,
    detail: "Whether agents are told that `rundr skill` exists, and whether its skills are written into the skills folders the agents on this machine read",
    find: "skill skills agent claude pi codex install teach board prompt system folder agents",
}];

fn row(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let (mode, kept) = (s.settings.agent_skills, &s.toolbox.skills);
    let choices = SegmentedControl::new(&AgentSkills::ALL.map(AgentSkills::label), AgentSkills::ALL.iter().position(|m| *m == mode)).label("rundr's skills for agents").fit().on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| {
        s.settings.agent_skills = AgentSkills::ALL[i.min(2)];
        s.settings_changed();
    });
    let words = note("agent-skills-now", col().min_w(0.0).shrink().child(text(kept.lines(mode)).font(UI_SMALL.lh(18.0)).color(k.c.text_muted).wrap().key("agent-skills-words")));
    let mut rows = vec![stacked(k, "agent-skills", "rundr's skills for agents", mode.about(), hrow().child(choices.build(k))), words];
    if !kept.problems.is_empty() {
        rows.push(note("agent-skills-problems", col().min_w(0.0).shrink().child(text(format!("Could not finish:\n{}", kept.problems.join("\n"))).font(UI_SMALL.lh(18.0)).color(k.c.text_base).wrap().selectable(true).key("agent-skills-problems-text"))));
    }
    rows
}

impl Rundr {
    /// The setting is what it is now (the window's start, a change on the page, an edit of the file): runs what that asks of the installer, off the UI thread.
    pub(crate) fn skills_follow(&mut self) {
        // A settings.json that could not be read stands for the default here, not for what the person chose: no start is decided on it.
        if self.settings_error.is_some() { return; }
        let ask = self.toolbox.skills.setting(self.settings.agent_skills);
        self.skills_run(ask);
    }

    fn skills_run(&mut self, mut next: Option<Ask>) {
        while let Some(ask) = next {
            if !(crate::scenes::requested() || cfg!(test)) {
                let state = rundr_settings::home_dir();
                self.host.spawn("rundr-skills", move |host| {
                    let out = wire::work(ask, &state);
                    host.post(move |s: &mut Rundr, _tx: &mut Tx| {
                        let next = s.toolbox.skills.done(out);
                        s.skills_run(next);
                    });
                });
                return;
            }
            next = self.toolbox.skills.done(Outcome::nothing(ask));
        }
    }

    /// `argv` as an agent started from here is launched: told about `rundr skill` as the setting says (on another machine, `on`, it never is).
    pub(crate) fn taught(&self, argv: &Option<Vec<String>>, on: Option<&str>) -> Option<Vec<String>> {
        argv.clone().map(|a| rundr_skills::launch::argv(a, &self.toolbox.skills.facts(self.settings.agent_skills, on.is_none())))
    }
}
