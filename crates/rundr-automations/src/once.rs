//! Every command to the engine is idempotent by a **request id**: the window (or the command line) makes one id for each thing a person asked, sends it with the command, and sends the **same** id
//! again when it asks again ("Try again", a retry after a timeout). The engine keeps the ids of the commands it has done, with what each answered, in a file of its folder
//! (`engine/requests-done.json`, beside the lease and the journal, so it survives an engine's restart), and a command whose id is there is **not done again**: it is answered with the first answer.
//!
//! What a timeout leaves the window not knowing is whether the engine did it. With the id it does not have to know: asking again is safe. And the file is a thing the window can read: the id found
//! there is the store saying the command was done ([`Table::done`]), so a row that said "did not answer" can stop saying it.
//!
//! **What is kept.** The last [`KEPT_MAX`] ids, none older than [`KEPT_FOR`]. A retry later than a day, or after 256 other commands, is a new command: a person does not press "Try again" on a row they saw a
//! day ago, and the engine's own history and the store say what happened.
//!
//! **Write-ahead for what cannot be undone.** A command that makes something ([`Class::Makes`]: a new automation, a queued message) or types or runs something ([`Class::Types`]: run now, deliver now,
//! send a held message, replay) is written down as begun **before** it is done, and as done with its answer after. An engine that stopped between the two leaves an id that was begun and never
//! finished: the retry is answered "it may have been made" or "it may have been sent", and **nothing is done again**, the way the journal of a send answers ([`crate::engine::RECOVERED`]). A command that can
//! be done twice with the same result ([`Class::Repeat`]: a pause, a resume, a delete, an approval, a setting) is written when it is done, and a retry of one that was begun is simply done.
//! A command the engine refused did nothing: its id is forgotten, so a retry after the person fixed what was wrong is done.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::engine::{Command, HeldAction, Reply};
use crate::model::Ms;

/// The file, in the engine's folder.
pub const FILE: &str = "requests-done.json";

/// The most ids kept.
pub const KEPT_MAX: usize = 256;

/// The longest an id is kept, in milliseconds: a day.
pub const KEPT_FOR: Ms = 24 * 60 * 60 * 1000;

/// What a retry of a command that makes something is answered when the engine stopped while it was making it.
pub const MAY_HAVE_BEEN_MADE: &str = "The automation engine stopped while this was being done: it may have been done. Look in the list; it is not done again";

/// What a retry of a command that types or runs something is answered when the engine stopped while it was doing it.
pub const MAY_HAVE_BEEN_SENT: &str = "The automation engine stopped while this was being done: it may have been sent or run. Look at the terminal; it is not done again";

/// What doing a command twice would do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Class {
    /// The same result the second time: a pause, a resume, a delete, an approval, a setting, a skip.
    Repeat,
    /// A second one: a new automation, a duplicate, a queued message.
    Makes,
    /// A second typing or run: run now, deliver now, send a held message, replay.
    Types,
}

pub fn class(command: &Command) -> Class {
    match command {
        Command::Create { .. } | Command::Duplicate { .. } | Command::Queue { .. } => Class::Makes,
        Command::RunNow { .. } | Command::DeliverNow { .. } | Command::Replay { .. } => Class::Types,
        Command::Held { action, .. } => match action {
            HeldAction::Send | HeldAction::SendAsked(_) | HeldAction::SendOne(_) | HeldAction::EditDone(_) => Class::Types,
            HeldAction::Edit | HeldAction::EditAsked(_) | HeldAction::EditCancel | HeldAction::Discard | HeldAction::DiscardAsked(_) | HeldAction::EditOne(_) | HeldAction::Remove(_) | HeldAction::Move(..) => Class::Repeat,
        },
        Command::Update { .. }
        | Command::Delete { .. }
        | Command::Pause { .. }
        | Command::Resume { .. }
        | Command::ApproveShell { .. }
        | Command::SetOverride { .. }
        | Command::ApplySettings { .. }
        | Command::RestoreDefaults
        | Command::SkipWaiting { .. }
        | Command::Answer { .. }
        | Command::ShowAnswer { .. }
        | Command::ShowClear { .. }
        | Command::ForgetWorkspace { .. }
        | Command::Refresh
        | Command::Present { .. }
        | Command::MigrateTell { .. } => Class::Repeat,
    }
}

/// One command of a request id: when it began, and what it answered once it was done (none: begun, not finished).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub at: Ms,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<Reply>,
}

/// What the table says to a command with an id.
#[derive(Clone, Debug, PartialEq)]
pub enum Verdict {
    /// Not seen (or one that can be done again): do it.
    Run,
    /// Done before: answer with the first answer, do nothing.
    Replay(Reply),
    /// Begun and never finished: it may have happened, so it is not done again; the words.
    Refuse(&'static str),
}

/// The ids the engine has done, oldest first.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Table {
    #[serde(default, deserialize_with = "readable")]
    pub entries: Vec<Entry>,
}

/// The entries, read one by one: an entry whose answer is of a kind this program does not have (one that an engine of another build kept) keeps its id and its time and loses the answer,
/// so it reads as begun and not finished and its retry is refused, not done a second time; only what has no id is left out. A whole table that did not read would forget every id, and
/// the retry of a command that may have run would run it again.
fn readable<'de, D: serde::Deserializer<'de>>(from: D) -> Result<Vec<Entry>, D::Error> {
    #[derive(Deserialize)]
    struct Begun {
        id: String,
        at: Ms,
    }
    let raw = Vec::<serde_json::Value>::deserialize(from)?;
    Ok(raw
        .into_iter()
        .filter_map(|e| match Begun::deserialize(&e) {
            Ok(Begun { id, at }) => Some(serde_json::from_value(e).unwrap_or(Entry { id, at, reply: None })),
            Err(_) => None,
        })
        .collect())
}

impl Table {
    /// The table in `dir` (the engine's folder). A file that is not there, or does not read, is an empty table: it holds nothing the store does not (the ids only keep a retry from doing a thing twice), and
    /// the next write replaces it.
    pub fn read(dir: &Path) -> Table {
        std::fs::read_to_string(dir.join(FILE)).ok().and_then(|text| serde_json::from_str(&text).ok()).unwrap_or_default()
    }

    /// Writes the table to `dir`, atomically and synced: what is written before a command is done is on the disk before the command is.
    pub fn write(&self, dir: &Path) -> Result<(), String> {
        let text = serde_json::to_string(self).map_err(|e| e.to_string())?;
        crate::store::write_atomic(&dir.join(FILE), &text).map_err(|e| format!("{}: {e}", dir.join(FILE).display()))
    }

    /// The ids too old or too many are dropped (the oldest first).
    pub fn prune(&mut self, now: Ms) {
        self.entries.retain(|e| now.saturating_sub(e.at) < KEPT_FOR);
        let extra = self.entries.len().saturating_sub(KEPT_MAX);
        self.entries.drain(..extra);
    }

    /// What to do with a command of class `class` and request id `id`.
    pub fn check(&self, id: &str, class: Class) -> Verdict {
        match self.entries.iter().find(|e| e.id == id) {
            None => Verdict::Run,
            Some(Entry { reply: Some(reply), .. }) => Verdict::Replay(reply.clone()),
            Some(_) => match class {
                Class::Repeat => Verdict::Run,
                Class::Makes => Verdict::Refuse(MAY_HAVE_BEEN_MADE),
                Class::Types => Verdict::Refuse(MAY_HAVE_BEEN_SENT),
            },
        }
    }

    /// The command with `id` is about to be done.
    pub fn begin(&mut self, id: &str, now: Ms) {
        self.forget(id);
        self.entries.push(Entry { id: id.to_owned(), at: now, reply: None });
    }

    /// The command with `id` was done and answered `reply`.
    pub fn finish(&mut self, id: &str, reply: &Reply, now: Ms) {
        self.forget(id);
        self.entries.push(Entry { id: id.to_owned(), at: now, reply: Some(reply.clone()) });
    }

    /// The command with `id` was refused: it did nothing, and a retry is a new try.
    pub fn forget(&mut self, id: &str) {
        self.entries.retain(|e| e.id != id);
    }

    /// What the command with `id` answered, once it was done: the store saying so.
    pub fn done(&self, id: &str) -> Option<&Reply> {
        self.entries.iter().find(|e| e.id == id).and_then(|e| e.reply.as_ref())
    }
}
