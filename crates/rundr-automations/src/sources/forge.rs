//! Forge events: what the request watcher found between two reads (`rundr_explain::forge::events`), as the events of the `forge` server, each with an id that is unique to
//! what happened (the request, its head commit, what changed) so the cursor and the dedupe can tell one from another, and a payload with the request's reference, the jobs, who.
//!
//! Every word in a payload is the forge's and untrusted; [`crate::prompt`] and [`crate::script`] clean them before they reach a prompt or a script. A comment's **body** is not here
//! at all: it is fetched only when a template asks for the thread, and only the bodies of logins on the allowlist are kept ([`thread_view`]).

use rundr_explain::forge::{Check, CheckStatus, Discussions, Resolution, ReviewState, Thread};
use rundr_explain::forge::events::{Event, Job};
use rundr_explain::forge::watch::Watched;
use rundr_explain::forge::reference;
use rundr_explain::model::Forge;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::legacy;
use crate::model::{Event as Auto, Ms};
use crate::prompt::BODY_CHARS;
use crate::text::{NAME_MAX, clean, clean_block};

fn short(parts: &[&str]) -> String {
    let mut h = Sha256::new();
    for p in parts {
        h.update(p.as_bytes());
        h.update([0]);
    }
    h.finalize().iter().take(6).map(|b| format!("{b:02x}")).collect()
}

fn job_json(job: &Job, checks: &[Check]) -> Value {
    let url = checks.iter().find(|c| c.name == job.name && c.group == job.stage && c.status == CheckStatus::Failing).and_then(|c| c.url.as_deref().or(c.external_url.as_deref()));
    let mut o = json!({ "name": job.name, "stage": job.stage });
    if let (Some(map), Some(url)) = (o.as_object_mut(), url) {
        map.insert("url".into(), Value::String(url.to_owned()));
    }
    o
}

/// The events of one poll of a request, for the automations of its workspace. `now` is when the poll ended.
pub fn translate(read: &Watched, events: &[Event], now: Ms) -> Vec<Auto> {
    let info = read.info();
    let d = &read.details;
    let request = reference(&info);
    let head = d.head_sha.clone().unwrap_or_default();
    let base = |extra: Value| {
        let mut data = json!({
            "request": request, "number": d.number, "title": d.title, "branch": d.source_branch, "target": d.target_branch, "head": head,
            "forge": match d.forge { Forge::Gitlab => "gitlab", Forge::Github => "github" },
            "labels": d.labels,
        });
        if let (Some(map), Some(more)) = (data.as_object_mut(), extra.as_object()) {
            map.extend(more.clone());
        }
        data
    };
    let scope = format!("{}/{request}@{}", d.host, head.chars().take(12).collect::<String>());
    let make = |name: &str, key: String, event: &Event, extra: Value| -> Auto {
        let mut data = base(extra);
        if let Some(map) = data.as_object_mut() {
            map.insert("clause".into(), Value::String(legacy::line_of(event, d.forge)));
        }
        Auto { id: format!("forge/{name}/{scope}/{key}"), server: "forge".into(), event: name.into(), time: now, data }
    };
    let mut out = Vec::new();
    for event in events {
        out.push(match event {
            Event::ChecksFailed { jobs } => {
                let list: Vec<Value> = jobs.iter().map(|j| job_json(j, &d.checks)).collect();
                let names: Vec<&str> = jobs.iter().map(|j| j.name.as_str()).collect();
                make("checks.failed", short(&names), event, json!({ "jobs": list, "job": jobs.first().map(|j| j.name.clone()), "stage": jobs.first().and_then(|j| j.stage.clone()), "count": jobs.len() }))
            }
            Event::ChecksPassed { count } => make("checks.passed", count.to_string(), event, json!({ "count": count })),
            Event::ChecksFinished { passed, failing } => {
                let names: Vec<&str> = failing.iter().map(|j| j.name.as_str()).collect();
                make("checks.finished", short(&names), event, json!({ "passed": passed, "failing": failing.iter().map(|j| job_json(j, &d.checks)).collect::<Vec<_>>(), "count": failing.len() }))
            }
            Event::Comment { logins, count } => {
                // The newest `count` comments of those logins, as far as the read shows them.
                let mine: Vec<&_> = read.remarks.iter().filter(|r| logins.iter().any(|l| l.eq_ignore_ascii_case(&r.login))).collect();
                let picked = &mine[mine.len().saturating_sub(*count)..];
                let ids: Vec<&str> = picked.iter().map(|r| r.id.as_str()).collect();
                let comments: Vec<Value> = picked.iter().map(|r| json!({ "id": r.id, "login": r.login })).collect();
                make("comment.created", short(&ids), event, json!({ "logins": logins, "login": logins.first(), "count": count, "comments": comments }))
            }
            Event::Review { login, state } => {
                let word = match state {
                    ReviewState::Approved => "approved",
                    ReviewState::ChangesRequested => "changes_requested",
                    _ => "commented",
                };
                make("review.changed", short(&[login, word]), event, json!({ "login": login, "state": word }))
            }
            Event::Conflicts => make("conflicts", String::new(), event, json!({})),
            Event::Ended { merged } => make("request.ended", merged.to_string(), event, json!({ "merged": merged })),
        });
    }
    out
}

/// A thread as a prompt or a script sees it: where it is and who said what. `body` is there only for a login on the allowlist: for any other the note is told as
/// "comment from <login>" and nothing of what it says.
pub fn thread_view(found: &Discussions, logins: &[String], allowlist: &[String]) -> Value {
    let allowed = |login: &str| allowlist.iter().any(|a| a.eq_ignore_ascii_case(login));
    let wanted = |t: &&Thread| logins.is_empty() || t.notes.iter().any(|n| logins.iter().any(|l| l.eq_ignore_ascii_case(&n.author)));
    let pick: Vec<&Thread> = found.threads.iter().filter(wanted).collect();
    // The newest thread that has a note from them is the one the event is about.
    let Some(thread) = pick.last() else { return json!({ "notes": [] }) };
    let (file, line) = match &thread.position {
        Some(p) => (Some(clean(&p.path, 200)), p.line),
        None => (None, None),
    };
    let notes: Vec<Value> = thread
        .notes
        .iter()
        .take(10)
        .map(|n| {
            let login = clean(&n.author, NAME_MAX);
            let mut note = json!({ "login": login });
            if allowed(&n.author) && let Some(map) = note.as_object_mut() {
                map.insert("body".into(), Value::String(clean_block(&n.body, BODY_CHARS, false)));
            }
            note
        })
        .collect();
    let mut view = json!({ "notes": notes, "resolved": thread.resolution == Resolution::Resolved });
    if let Some(map) = view.as_object_mut() {
        if let Some(f) = &file {
            map.insert("file".into(), Value::String(f.clone()));
        }
        if let Some(l) = line {
            map.insert("line".into(), Value::from(l));
        }
        let who = thread.notes.last().map(|n| clean(&n.author, NAME_MAX)).unwrap_or_default();
        let place = match (&file, line) {
            (Some(f), Some(l)) => format!(" on {f}:{l}"),
            (Some(f), None) => format!(" on {f}"),
            _ => String::new(),
        };
        map.insert("summary".into(), Value::String(format!("comment from {who}{place}")));
    }
    view
}
