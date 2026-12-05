//! Settings › Terminal › Agents: what the window does about rundr's skills (`agent_skills`, docs/skills.md). It follows the setting on a worker (`rundr_skills::wire`: at the window's start and when
//! the setting changes; never on the UI thread, never in a scene or a test, which have no disk of the person's), keeps what the last job found, and tells the launch of an agent how to call this binary.

use crate::state::Rundr;
use rundr_ui::tokens::ty;
use rune::{El, Tx, col, row as hrow, text};
use rune_kit::{Kit, SegmentedControl};
use rundr_feature_settings::{Entry, Section, always};
use rundr_settings::{AgentSkills, rows::{note, stacked}};
use rundr_skills::wire::{self, Ask, Outcome};

pub const ENTRIES: &[Entry<Rundr>] = &[Entry {
    key: "agent-skills", section: Section::Terminal, group: "Agents", title: "rundr's skills for agents", fields: &["agent_skills"], shown: always, build: row,
    detail: "Whether agents are told that `rundr skill` exists and its skills are written where they read",
    find: "skill skills agent claude pi codex install teach board prompt system folder agents",
}];

fn row(s: &Rundr, k: &Kit, _layer: &mut Vec<El>) -> Vec<El> {
    let (mode, kept) = (s.settings.agent_skills, &s.toolbox.skills);
    let choices = SegmentedControl::new(&AgentSkills::ALL.map(AgentSkills::label), AgentSkills::ALL.iter().position(|m| *m == mode)).label("rundr's skills for agents").fit().on_pick(|s: &mut Rundr, i: usize, _tx: &mut Tx| {
        s.settings.agent_skills = AgentSkills::ALL[i.min(2)];
        s.settings_changed();
    });
    // What rundr does, as a short list of facts on a raised panel; the hint for an agent that refuses the note at its start is the control's tooltip.
    let ink = rundr_ui::tokens::colors(k.dark).dim(rundr_ui::tokens::On::LAYER2);
    // A fact is its label and its value; the folders of "Writes" are paths, so they are mono.
    let fact = |i: usize, line: &str| match line.split_once(": ") {
        Some((label, value)) => hrow().key(format!("agent-skills-fact-{i}")).gap(6.0).items_start().child(text(format!("{label}:")).font(ty::NOTE).color(ink)).child(text(value.to_owned()).font(if label == "Writes" { ty::MONO } else { ty::NOTE }).color(ink).wrap().grow(1.0).shrink().min_w(0.0)),
        None => text(line.to_owned()).font(ty::NOTE).color(ink).wrap().key(format!("agent-skills-fact-{i}")),
    };
    let facts = col().key("agent-skills-words").grow(1.0).min_w(0.0).gap(4.0).px(12.0).py(10.0).radius(rundr_ui::tokens::radius::CONTROL).fill(k.c.layer_02).children(kept.lines(mode).lines().enumerate().map(|(i, line)| fact(i, line)));
    let control = rundr_ui::widgets::tip(hrow().child(choices.build(&rundr_settings::rows::pick_kit(k))), "If an agent started from rundr stops at once with \"unknown option\", choose Off");
    let mut rows = vec![stacked(k, "agent-skills", "rundr's skills for agents", mode.about(), control), note("agent-skills-now", facts)];
    if !kept.problems.is_empty() {
        rows.push(note("agent-skills-problems", col().min_w(0.0).shrink().child(text(format!("Could not finish:\n{}", kept.problems.join("\n"))).font(ty::NOTE).color(k.c.text_base).wrap().selectable(true).key("agent-skills-problems-text"))));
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
                self.host.spawn("rundr-skills", move |host| {
                    let out = wire::work(ask, &rundr_settings::home_dir());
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
