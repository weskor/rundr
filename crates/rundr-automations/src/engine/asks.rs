//! The questions a script asks a person while its run waits ([`crate::asking`]): one table of what waits, a deadline each. A question is answered once, by the first answer that comes: a second
//! (another window's) finds it gone. The engine is headless, so what it does with a question is write it down (`live.json`, for every window) and hand the answer to the worker that is blocked in the
//! script ([`Output::Answered`]).

use serde_json::Value;

use super::{Engine, Output};
use crate::asking::{self, Prompt, Waiting};
use crate::model::Ms;
use crate::run::{self, Starter};

pub(crate) struct Pending {
    pub workspace: String,
    pub automation: String,
    pub ticket: u64,
    pub since: Ms,
    pub deadline: Ms,
    pub prompt: Prompt,
}

impl Engine {
    /// A script of run `ticket` asks a person (the host minted `id`). Only a run a person started may: any other is answered at once with why not, and nothing is shown.
    pub(crate) fn asked(&mut self, id: String, ticket: u64, prompt: Prompt, now: Ms, out: &mut Vec<Output>) {
        let Some((workspace, automation)) = self.tickets.get(&ticket).map(|t| (t.workspace.clone(), t.automation.clone())) else {
            out.push(Output::Answered { prompt: id, result: Err("this run is over".to_owned()) });
            return;
        };
        let by = self.slots.get(&workspace).and_then(|s| s.instances.get(&automation)).and_then(|i| i.runs.get(&ticket)).and_then(|r| r.begin()).map(|b| b.by);
        let kind = if matches!(prompt.form, asking::Form::Pick { .. }) { "pick" } else { "input" };
        match by {
            Some(Starter::Person) => {}
            other => {
                out.push(Output::Answered { prompt: id, result: Err(crate::work::unattended(kind, other.unwrap_or_default())) });
                return;
            }
        }
        let title = prompt.title.clone();
        self.asks.insert(id, Pending { workspace: workspace.clone(), automation: automation.clone(), ticket, since: now, deadline: now + prompt.wait, prompt });
        self.feed_run(&workspace, &automation, ticket, run::Event::Asked { ticket, title }, now, out);
        out.push(Output::Changed);
    }

    /// A person answers (`None`: Esc, the script gets `null`). The first answer wins: a question that is gone (answered, timed out, its run over) is refused. An answer that is not one of the choices offered is
    /// refused and the question stays.
    pub(crate) fn answer_prompt(&mut self, id: &str, value: Option<Value>, now: Ms) -> Result<Vec<Output>, String> {
        let pending = self.asks.get(id).ok_or("that question is gone: it was answered (by another window), it timed out, or its run is over")?;
        let result = pending.prompt.accept(value.as_ref())?;
        let Some(done) = self.asks.remove(id) else { return Ok(Vec::new()) };
        let mut out = vec![Output::Answered { prompt: id.to_owned(), result: Ok(result) }];
        self.feed_run(&done.workspace, &done.automation, done.ticket, run::Event::Answered { ticket: done.ticket }, now, &mut out);
        out.push(Output::Changed);
        Ok(out)
    }

    /// Questions whose wait is over, or whose run is gone (paused, deleted, its workspace left): the script is told, and fails.
    pub(crate) fn expire_asks(&mut self, now: Ms, out: &mut Vec<Output>) {
        let gone: Vec<(String, String)> = self
            .asks
            .iter()
            .filter_map(|(id, p)| {
                if !self.tickets.contains_key(&p.ticket) {
                    Some((id.clone(), "the run ended before it was answered (its automation was paused or deleted)".to_owned()))
                } else if now >= p.deadline {
                    Some((id.clone(), asking::nobody(p.deadline - p.since)))
                } else {
                    None
                }
            })
            .collect();
        self.fail_asks(gone, now, out);
    }

    /// Every question that waits is answered with `why` (an error: the script fails with it): the engine is going away (a handover or a stop), and a run waiting for a person must not hold that up, nor be
    /// cut off in silence when the process ends.
    pub fn end_asks(&mut self, why: &str, now: Ms) -> Vec<Output> {
        let mut out = Vec::new();
        let all = self.asks.keys().map(|id| (id.clone(), why.to_owned())).collect();
        self.fail_asks(all, now, &mut out);
        out
    }

    fn fail_asks(&mut self, gone: Vec<(String, String)>, now: Ms, out: &mut Vec<Output>) {
        for (id, why) in gone {
            let Some(p) = self.asks.remove(&id) else { continue };
            out.push(Output::Answered { prompt: id, result: Err(why) });
            self.feed_run(&p.workspace, &p.automation, p.ticket, run::Event::Answered { ticket: p.ticket }, now, out);
            out.push(Output::Changed);
        }
    }

    /// What waits for a person now, oldest first: what this engine holds, or, in a read-only copy, what the running engine says it holds.
    pub fn asking(&self) -> Vec<Waiting> {
        if self.reader {
            return self.remote_asks.clone();
        }
        let mut all: Vec<Waiting> = self
            .asks
            .iter()
            .map(|(id, p)| Waiting {
                id: id.clone(),
                workspace: p.workspace.clone(),
                automation: p.automation.clone(),
                name: self.definition(&p.automation).map(|d| d.name.clone()).unwrap_or_default(),
                since: p.since,
                deadline: p.deadline,
                prompt: p.prompt.clone(),
            })
            .collect();
        all.sort_by_key(|w| (w.since, w.id.clone()));
        all
    }

    /// The deadline that comes first.
    pub(crate) fn next_ask_deadline(&self) -> Option<Ms> {
        self.asks.values().map(|p| p.deadline).min()
    }
}
