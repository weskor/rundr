//! `rundr board`: the grammar and the lines, both pure. `parse` turns the words after `board` into an `Invocation`; the transport that runs it (the next task) builds the `Command` or the read
//! from it, adds the claim's epoch and token it keeps, and hands the answer to `render`, `list` or `thread`. Their verbs and their line shapes, so their docs read as ours.
//! Exit codes: 0, 1 for a refusal or nothing ready, 2 for usage.

use std::collections::BTreeMap;

use crate::command::{Outcome, Refusal, Reply, Snapshot, TaskRow, Thread};
use crate::event::Ms;
use crate::machine::TaskState;
use crate::plain::{block, plain};
use crate::plan::{LEASE_MAX, LEASE_MIN};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Usage {
    pub words: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    pub verb: Verb,
    /// `--as <profile>`.
    pub profile: Option<String>,
    pub json: bool,
}

/// What `tasks` lists: the open states, one state, or all.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum StateFilter {
    Open,
    One(TaskState),
    All,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verb {
    /// The help text: `rundr board`, `help`, `--help`, `-h`.
    Help,
    /// Who the engine takes the caller to be.
    Whoami,
    Post { channel: String, text: String },
    Reply { id: String, text: String },
    /// A task or message id, or a channel.
    Read { target: String },
    Tasks { channel: Option<String>, state: StateFilter, labels: BTreeMap<String, String> },
    Create { channel: String, text: String, labels: BTreeMap<String, String>, needs: Vec<String>, assign: Option<String>, key: Option<String> },
    CreateOf { id: String, needs: Vec<String>, assign: Option<String> },
    Claim { id: String, lease_ms: Option<Ms> },
    /// An empty `channel` is the workspace of the folder the command runs in: the transport says which.
    ClaimReady { channel: String, labels: BTreeMap<String, String>, from: Vec<String>, wait_ms: Option<Ms>, lease_ms: Option<Ms> },
    Renew { id: String, lease_ms: Option<Ms> },
    Release { id: String },
    Complete { id: String, result: Option<String> },
    Fail { id: String, reason: String },
    Block { id: String, reason: String, kind: Option<String> },
    Unblock { id: String },
    Reopen { id: String },
    /// The word as typed, or a whole actor id (`assignee` makes the id); `None` for `--pool`.
    Assign { id: String, to: Option<String> },
    /// Empty for `--none`.
    Needs { id: String, needs: Vec<String> },
    Cancel { id: String, reason: String },
    /// Let a task an agent made through to other agents (a person, as themselves).
    Approve { id: String },
}

const USAGE: &str = "rundr board help | whoami | post <channel> \"<text>\" | reply <id> \"<text>\" | read <id|channel> | tasks [channel] [--state s|all] [--label k=v] | tasks create|claim|renew|release|complete|fail|block|unblock|reopen|approve|assign|needs|cancel …  (--as <profile>, --json)";

/// What `rundr board`, `rundr board help`, `--help` and `-h` print (exit 0).
pub const HELP: &str = "\
rundr board: tasks that a person hands to agents, kept by the rundr engine (it must be running: start rundr).

Read (`tasks` and `read <channel>` need no engine):
  tasks [channel]                   list the open tasks, oldest first (--state s|all, --label k=v); no channel: this workspace's
  read <id>                         a task or message, its state and its replies; `read <channel>` lists that channel's tasks
Write:
  post <channel> \"<text>\"           post a message
  reply <id> \"<text>\"               reply in a thread: your work log on a task
  tasks create <channel> \"<text>\"   make a task (--label k=v, --needs id, --for profile, --idempotency-key k); a task an agent makes is proposed: `claim --ready` offers it to nobody until its person approves it, unless it is kept with --for <its own profile>
  tasks create <id>                 make a thread that is there a task (a person doing it to an agent's post lets it through)
  tasks claim <id>                  take a task (--lease 30s..1h)
  tasks claim --ready [channel]     take the oldest ready task whose text you may follow: yours, or an owner's --from names (--label k=v, --from <owner id>, --wait 10m, --lease)
  tasks renew <id>                  keep your claim for longer
  tasks release <id>                give your claim back
  tasks complete <id> [\"<result>\"]  finish a task you hold
  tasks fail <id> \"<reason>\"        give up a task you hold, and why
  tasks block <id> \"<reason>\"       hold a task for a person (--kind k)
  tasks unblock <id>                let a held task go on
  tasks reopen <id>                 make a failed task ready again (its owner)
  tasks approve <id>                let a task an agent made or wrote through, so `claim --ready --from <the person>` offers it (the person, as themselves)
  tasks assign <id> <profile>       keep a task for one agent; --pool returns it to anyone (its owner)
  tasks needs <id> <id>...          what a task waits for; --none for nothing (its owner)
  tasks cancel <id> \"<reason>\"      end a task (its owner)
  whoami                            who the engine takes you to be, and why
Every verb takes --as <profile> and --json.

Who you are: in a herdr terminal the engine decides from what runs there: an agent is <app>-<terminal> (claude-t3), your own shell is you. Say otherwise with --as <profile> (or RUNDR_BOARD_PROFILE in the
environment); --as me is you, the person. `rundr board whoami` shows it. `claim --ready` takes only tasks you made and wrote yourself, unless --from names whose you take, by their whole id (both the one who made it a task and the one
who wrote it): --from local:user:wes is what wes made and wrote himself and what he let through, --from local:user:wes+claude-t3 is what that agent made. A task an agent made waits for its person to let it
through (`tasks approve`): until then `claim --ready` offers it to nobody, its maker included. A task by id (`tasks claim <id>`) is taken on purpose, whoever made it.

A claim is a lease: 15 minutes unless --lease says 30s to 1h, kept while your terminal works, lost when it runs out, so renew it, complete it or release it.

Examples:
  rundr board tasks claim --ready --from local:user:<you> --wait 10m
  rundr board reply 12 \"found it: a race in setup\"
  rundr board tasks complete 12 \"fixed in 3 files\"
";

fn usage(words: impl Into<String>) -> Usage {
    Usage { words: format!("{}\n  {USAGE}", words.into()) }
}

/// `30s`, `15m`, `1h`, or a number of seconds.
pub fn duration(s: &str) -> Option<Ms> {
    let (digits, unit) = match s.char_indices().find(|(_, c)| !c.is_ascii_digit()) {
        None => (s, 1_000),
        Some((i, _)) => (&s[..i], match &s[i..] {
            "s" => 1_000,
            "m" => 60_000,
            "h" => 3_600_000,
            _ => return None,
        }),
    };
    digits.parse::<Ms>().ok()?.checked_mul(unit)
}

fn kv(s: &str) -> Result<(String, String), Usage> {
    match s.split_once('=') {
        Some((k, v)) if !k.is_empty() => Ok((k.to_owned(), v.to_owned())),
        _ => Err(usage(format!("A label is key=value, not {s:?}."))),
    }
}

fn is_id(s: &str) -> bool {
    let s = s.strip_prefix('#').unwrap_or(s);
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}

fn bare(s: &str) -> String {
    s.strip_prefix('#').unwrap_or(s).to_owned()
}

#[derive(Default)]
struct Args {
    pos: Vec<String>,
    /// The flags as written, for the verb to hold against the ones it takes.
    seen: Vec<&'static str>,
    labels: BTreeMap<String, String>,
    needs: Vec<String>,
    from: Vec<String>,
    assign: Option<String>,
    key: Option<String>,
    lease: Option<Ms>,
    wait: Option<Ms>,
    kind: Option<String>,
    state: Option<String>,
    profile: Option<String>,
    json: bool,
    ready: bool,
    pool: bool,
    none: bool,
}

const FLAGS: &[&str] = &["--json", "--ready", "--pool", "--none", "--label", "--needs", "--from", "--for", "--idempotency-key", "--kind", "--state", "--as", "--lease", "--wait"];

fn scan(args: &[String]) -> Result<Args, Usage> {
    let mut a = Args::default();
    let mut it = args.iter();
    let mut only_words = false;
    while let Some(arg) = it.next() {
        if only_words || !arg.starts_with("--") {
            a.pos.push(arg.clone());
            continue;
        }
        if arg == "--" {
            only_words = true;
            continue;
        }
        let Some(flag) = FLAGS.iter().copied().find(|f| f == arg) else { return Err(usage(format!("Unknown option {arg}."))) };
        a.seen.push(flag);
        let mut value = || it.next().cloned().ok_or_else(|| usage(format!("{flag} needs a value.")));
        match flag {
            "--json" => a.json = true,
            "--ready" => a.ready = true,
            "--pool" => a.pool = true,
            "--none" => a.none = true,
            "--label" => {
                let (k, v) = kv(&value()?)?;
                a.labels.insert(k, v);
            }
            "--needs" => a.needs.push(bare(&value()?)),
            "--from" => a.from.push(value()?),
            "--for" => a.assign = Some(value()?),
            "--idempotency-key" => a.key = Some(value()?),
            "--kind" => a.kind = Some(value()?),
            "--state" => a.state = Some(value()?),
            "--as" => a.profile = Some(value()?),
            "--lease" => {
                let v = value()?;
                let ms = duration(&v).ok_or_else(|| usage(format!("{v:?} is no duration: write 30s, 15m or 1h.")))?;
                if !(LEASE_MIN..=LEASE_MAX).contains(&ms) {
                    return Err(usage("A lease is 30s to 1h."));
                }
                a.lease = Some(ms);
            }
            _ => {
                let v = value()?;
                a.wait = Some(duration(&v).ok_or_else(|| usage(format!("{v:?} is no duration: write 30s, 10m or 1h.")))?);
            }
        }
    }
    Ok(a)
}

/// The flags a verb takes besides `--as` and `--json`, which every verb takes.
fn takes(a: &Args, what: &str, flags: &[&str]) -> Result<(), Usage> {
    match a.seen.iter().find(|f| !flags.contains(f) && !["--as", "--json"].contains(*f)) {
        Some(f) => Err(usage(format!("{what} takes no {f}."))),
        None => Ok(()),
    }
}

/// Exactly `min..=max` words after the verb: a text with spaces is one word, so one that was not quoted is usage, not a shorter text.
fn words(what: &str, rest: &[&str], min: usize, max: usize, wants: &str) -> Result<(), Usage> {
    if (min..=max).contains(&rest.len()) {
        return Ok(());
    }
    let more = if rest.len() > max { " Quote text that has spaces, so it is one word." } else { "" };
    Err(usage(format!("{what} takes {wants}.{more}")))
}

fn state_filter(s: Option<&str>) -> Result<StateFilter, Usage> {
    Ok(match s {
        None | Some("open") => StateFilter::Open,
        Some("all") => StateFilter::All,
        Some(w) => StateFilter::One(
            [TaskState::Waiting, TaskState::Ready, TaskState::Claimed, TaskState::Blocked, TaskState::Completed, TaskState::Failed, TaskState::Canceled]
                .into_iter()
                .find(|s| s.word() == w)
                .ok_or_else(|| usage(format!("{w:?} is no state: waiting, ready, claimed, blocked, completed, failed, canceled, open or all.")))?,
        ),
    })
}

/// The words after `rundr board`.
pub fn parse(args: &[String]) -> Result<Invocation, Usage> {
    if args.first().is_none_or(|w| matches!(w.as_str(), "help" | "-h" | "--help")) || args.iter().take_while(|w| *w != "--").any(|w| w == "--help") {
        return Ok(Invocation { verb: Verb::Help, profile: None, json: false });
    }
    let a = scan(args)?;
    let mut pos = a.pos.iter().map(String::as_str);
    let word = pos.next().ok_or_else(|| usage("Say what to do."))?;
    let rest: Vec<&str> = pos.collect();
    let verb = match word {
        "post" => {
            takes(&a, word, &[])?;
            words(word, &rest, 2, 2, "a channel and the text")?;
            Verb::Post { channel: rest[0].to_owned(), text: rest[1].to_owned() }
        }
        "reply" => {
            takes(&a, word, &[])?;
            words(word, &rest, 2, 2, "an id and the text")?;
            Verb::Reply { id: bare(rest[0]), text: rest[1].to_owned() }
        }
        "read" => {
            takes(&a, word, &[])?;
            words(word, &rest, 1, 1, "an id or a channel")?;
            Verb::Read { target: if is_id(rest[0]) { bare(rest[0]) } else { rest[0].to_owned() } }
        }
        "whoami" => {
            takes(&a, word, &[])?;
            words(word, &rest, 0, 0, "no words")?;
            Verb::Whoami
        }
        "tasks" => return task_verb(&a, &rest),
        other => return Err(usage(format!("{other:?} is not a board command."))),
    };
    Ok(Invocation { verb, profile: a.profile, json: a.json })
}

const SUBVERBS: [&str; 13] = ["create", "claim", "renew", "release", "complete", "fail", "block", "unblock", "reopen", "approve", "assign", "needs", "cancel"];

/// Whether `a` is `b` with a letter added, dropped or changed, or two letters swapped.
fn one_edit(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let (short, long) = if a.len() <= b.len() { (&a, &b) } else { (&b, &a) };
    match long.len() - short.len() {
        0 => {
            let at: Vec<usize> = (0..a.len()).filter(|i| a[*i] != b[*i]).collect();
            match at[..] {
                [_] => true,
                [i, j] => j == i + 1 && a[i] == b[j] && a[j] == b[i],
                _ => false,
            }
        }
        1 => (0..long.len()).any(|skip| long.iter().enumerate().filter(|(i, _)| *i != skip).map(|(_, c)| c).eq(short.iter())),
        _ => false,
    }
}

/// The channel `tasks <word>` lists, by the grammar's own rule for a channel (`plan::channel_ok`: a path of words without spaces, `work` or `work/web`; `work/` for everything under it), and one more:
/// a word of five letters or more that is one letter from a command (`claimm`) is a misspelt command, not a channel. Write it with a slash (`claimm/`) to list it.
fn channel(word: &str) -> Result<String, Usage> {
    crate::plan::channel_ok(word.strip_suffix('/').unwrap_or(word)).map_err(|r| usage(r.words))?;
    if !word.ends_with('/')
        && word.len() >= 5
        && let Some(v) = SUBVERBS.iter().find(|v| one_edit(word, v))
    {
        return Err(usage(format!("{word:?} is not a tasks command: did you mean `tasks {v}`? To list a channel with that name, write it {word}/.")));
    }
    Ok(word.to_owned())
}

fn task_verb(a: &Args, rest: &[&str]) -> Result<Invocation, Usage> {
    let invocation = |verb| Ok(Invocation { verb, profile: a.profile.clone(), json: a.json });
    let Some(sub) = rest.first().copied().filter(|w| SUBVERBS.contains(w)) else {
        takes(a, "tasks", &["--state", "--label"])?;
        words("tasks", rest, 0, 1, "at most a channel")?;
        let channel = rest.first().map(|w| channel(w)).transpose()?;
        return invocation(Verb::Tasks { channel, state: state_filter(a.state.as_deref())?, labels: a.labels.clone() });
    };
    let what = format!("tasks {sub}");
    let args = &rest[1..];
    let id = |i: usize| -> Result<String, Usage> {
        let v = args.get(i).ok_or_else(|| usage(format!("{what} needs a task id.")))?;
        if is_id(v) { Ok(bare(v)) } else { Err(usage(format!("{v:?} is not a task id."))) }
    };
    let text = |i: usize| args[i].to_owned();
    let verb = match sub {
        "create" => {
            takes(a, &what, &["--label", "--needs", "--for", "--idempotency-key"])?;
            words(&what, args, 1, 2, "a channel and the text, or the id of a thread that is there")?;
            match args {
                [one] if is_id(one) => {
                    if !a.labels.is_empty() || a.key.is_some() {
                        return Err(usage("tasks create <id> makes a task of a thread that is there: it takes --needs and --for, not --label or --idempotency-key."));
                    }
                    Verb::CreateOf { id: bare(one), needs: a.needs.clone(), assign: a.assign.clone() }
                }
                [_] => return Err(usage("tasks create takes a channel and the text, or the id of a thread that is there.")),
                _ => Verb::Create { channel: text(0), text: text(1), labels: a.labels.clone(), needs: a.needs.clone(), assign: a.assign.clone(), key: a.key.clone() },
            }
        }
        "claim" if a.ready => {
            takes(a, "tasks claim --ready", &["--ready", "--label", "--from", "--wait", "--lease"])?;
            words("tasks claim --ready", args, 0, 1, "a channel, or none for the workspace of the current folder")?;
            Verb::ClaimReady { channel: args.first().map(|c| (*c).to_owned()).unwrap_or_default(), labels: a.labels.clone(), from: a.from.clone(), wait_ms: a.wait, lease_ms: a.lease }
        }
        "claim" => {
            takes(a, &what, &["--lease"])?;
            words(&what, args, 1, 1, "a task id (or --ready and a channel)")?;
            Verb::Claim { id: id(0)?, lease_ms: a.lease }
        }
        "renew" => {
            takes(a, &what, &["--lease"])?;
            words(&what, args, 1, 1, "a task id")?;
            Verb::Renew { id: id(0)?, lease_ms: a.lease }
        }
        "release" | "unblock" | "reopen" | "approve" => {
            takes(a, &what, &[])?;
            words(&what, args, 1, 1, "a task id")?;
            let id = id(0)?;
            match sub {
                "release" => Verb::Release { id },
                "unblock" => Verb::Unblock { id },
                "approve" => Verb::Approve { id },
                _ => Verb::Reopen { id },
            }
        }
        "complete" => {
            takes(a, &what, &[])?;
            words(&what, args, 1, 2, "a task id and, if you like, the result")?;
            Verb::Complete { id: id(0)?, result: args.get(1).map(|s| (*s).to_owned()) }
        }
        "fail" | "cancel" => {
            takes(a, &what, &[])?;
            words(&what, args, 2, 2, "a task id and the reason")?;
            if sub == "fail" { Verb::Fail { id: id(0)?, reason: text(1) } } else { Verb::Cancel { id: id(0)?, reason: text(1) } }
        }
        "block" => {
            takes(a, &what, &["--kind"])?;
            words(&what, args, 2, 2, "a task id and the reason")?;
            Verb::Block { id: id(0)?, reason: text(1), kind: a.kind.clone() }
        }
        "assign" => {
            takes(a, &what, &["--pool"])?;
            match (a.pool, args.len()) {
                (true, 1) => Verb::Assign { id: id(0)?, to: None },
                (false, 2) => Verb::Assign { id: id(0)?, to: Some(text(1)) },
                _ => return Err(usage("tasks assign takes a task id and a profile (or a whole actor id), or a task id and --pool.")),
            }
        }
        _ => {
            takes(a, &what, &["--none"])?;
            let needs: Vec<String> = args.iter().skip(1).map(|s| bare(s)).collect();
            match (a.none, needs.is_empty()) {
                (true, true) if args.len() == 1 => Verb::Needs { id: id(0)?, needs },
                (false, false) if needs.iter().all(|n| is_id(n)) => Verb::Needs { id: id(0)?, needs },
                _ => return Err(usage("tasks needs takes the ids it waits for, or --none, never neither.")),
            }
        }
    };
    invocation(verb)
}

/// The actor id an assignment carries: a whole id as it is, a bare word (`fixer`) as a profile of the caller's person (`local:user:wes+fixer`).
pub fn assignee(caller: &crate::Actor, word: &str) -> String {
    if word.contains(['+', ':']) { word.to_lowercase() } else { format!("{}+{}", caller.person_id(), word.to_lowercase()) }
}

// ---- the lines -------------------------------------------------------------------------------------------------------------------------------

/// `5m`, `15m`, `1h 5m`, `30s`: how long a lease has to go. An age is said four ways, one for each surface and in its own words (this one, the engine's `span` in `rundr-service`, the page's `ago`, the Automations
/// page's `age`): they stay four.
pub fn span(ms: Ms) -> String {
    let s = (ms.max(0) + 999) / 1000;
    match s {
        0..=89 => format!("{s}s"),
        _ if s < 3600 => format!("{}m", (s + 30) / 60),
        _ => match ((s / 60) % 60, s / 3600) {
            (0, h) => format!("{h}h"),
            (m, h) => format!("{h}h {m}m"),
        },
    }
}

fn labels_of(row: &TaskRow) -> String {
    row.labels.iter().filter(|(k, _)| !k.starts_with("board.")).map(|(k, v)| format!("{}={}", plain(k), plain(v))).collect::<Vec<_>>().join(" ")
}

fn needs_of(row: &TaskRow) -> String {
    if row.waiting_on.is_empty() { String::new() } else { format!("needs {}", row.waiting_on.iter().map(|n| format!("#{}", plain(n))).collect::<Vec<_>>().join(" ")) }
}

/// `proposed by claude-t1` for a task that waits for the person to let it through, so the list and the page agree on which ones those are; `proposed by claude-t2, text by claude-t1` when the
/// task was made of a message someone else wrote.
fn proposed_of(row: &TaskRow) -> String {
    if !row.proposed {
        return String::new();
    }
    let who = |a: &crate::actor::Actor| plain(a.profile().unwrap_or(&a.name)).into_owned();
    match &row.text_by {
        Some(author) => format!("proposed by {}, text by {}", who(&row.owner), who(author)),
        None => format!("proposed by {}", who(&row.owner)),
    }
}

/// A hold as one line of plain characters: its kind and its reason.
fn hold_of(h: &crate::command::Hold) -> String {
    h.kind.iter().map(|k| plain(k).into_owned()).chain([plain(&h.reason).into_owned()]).collect::<Vec<_>>().join(" · ")
}

/// What a row says after its title: labels and what it waits for for an open task, how it ended for a finished one, what it is held for for a blocked one.
fn tail(row: &TaskRow, now: Ms) -> String {
    let parts: Vec<String> = match row.state {
        TaskState::Completed | TaskState::Failed | TaskState::Canceled => vec![plain(row.outcome.as_deref().unwrap_or_default()).into_owned()],
        TaskState::Blocked => vec![row.hold.as_ref().map(hold_of).unwrap_or_default(), needs_of(row)],
        TaskState::Claimed => vec![
            row.holder.as_ref().zip(row.until).map(|(h, u)| format!("{} · {} left", plain(&h.name), span(u - now))).unwrap_or_default(),
            labels_of(row),
        ],
        _ => vec![proposed_of(row), labels_of(row), needs_of(row)],
    };
    parts.into_iter().filter(|p| !p.is_empty()).collect::<Vec<_>>().join("  ")
}

fn line(row: &TaskRow, width: usize, now: Ms) -> String {
    let title: String = plain(&row.title).chars().take(width).collect();
    let pad = width.saturating_sub(title.chars().count());
    format!("#{:<4} {:<10} {title}{}  {}", plain(&row.id), row.state.word(), " ".repeat(pad), tail(row, now)).trim_end().to_owned()
}

/// Open tasks, oldest first (or one state, or all), narrowed by channel and labels: the lines of `rundr board tasks`.
pub fn list(snapshot: &Snapshot, channel: Option<&str>, state: &StateFilter, labels: &BTreeMap<String, String>, json: bool) -> (String, i32) {
    let under = |c: &str| match channel {
        None => true,
        Some(p) => match p.strip_suffix('/') {
            Some(p) => c == p || c.starts_with(&format!("{p}/")),
            None => c == p,
        },
    };
    let rows: Vec<&TaskRow> = snapshot
        .tasks
        .iter()
        .filter(|r| under(&r.channel))
        .filter(|r| match state {
            StateFilter::Open => r.state.is_open(),
            StateFilter::All => true,
            StateFilter::One(s) => r.state == *s,
        })
        .filter(|r| labels.iter().all(|(k, v)| r.labels.get(k) == Some(v)))
        .collect();
    if json {
        return (serde_json::json!({ "tasks": rows, "cursor": snapshot.cursor, "omitted": snapshot.omitted }).to_string(), 0);
    }
    let width = rows.iter().map(|r| plain(&r.title).chars().count()).max().unwrap_or(0).min(40);
    let mut lines: Vec<String> = rows.iter().map(|r| line(r, width, snapshot.at)).collect();
    // Finished tasks older than 30 days are not in the snapshot: a list that could show finished ones says how many it cannot.
    let finished = match state {
        StateFilter::Open => false,
        StateFilter::All => true,
        StateFilter::One(s) => s.is_finished(),
    };
    if finished && snapshot.omitted > 0 {
        lines.push(omitted_words(snapshot.omitted));
    }
    (lines.join("\n"), 0)
}

/// What a list says of the finished tasks the snapshot leaves out (the page says it too).
pub fn omitted_words(n: usize) -> String {
    format!("{n} older finished task{} {} not listed", if n == 1 { "" } else { "s" }, if n == 1 { "is" } else { "are" })
}

/// `rundr board read <id>`: the root, the state under it, and the replies. Every text another actor wrote goes through [`plain`] / [`block`]: none of its control characters reaches the terminal, and a line of
/// a text that is not the first is indented, so it never looks like a header of its own.
pub fn thread(thread: &Thread, now: Ms, json: bool) -> (String, i32) {
    if json {
        return (serde_json::to_string(thread).unwrap_or_default(), 0);
    }
    let labels = thread.root.labels.iter().map(|(k, v)| format!("{}={}", plain(k), plain(v))).collect::<Vec<_>>().join(" ");
    let mut out = format!("#{}  {}  [{labels}]\n      {}", plain(&thread.root.id), plain(&thread.root.by.name), block(&thread.root.text, "      "));
    if let Some(t) = &thread.task {
        let who = match (&t.holder, t.until) {
            (Some(h), Some(u)) => format!(" by {} · {} left", plain(&h.name), span(u - now)),
            _ => String::new(),
        };
        let mut say = format!("\n      task  {}{who}", t.state.word());
        if let Some(h) = &t.hold {
            say += &format!(" · {}", hold_of(h));
        }
        if !t.waiting_on.is_empty() {
            say += &format!(" · {}", needs_of(t));
        }
        if let Some(o) = &t.outcome {
            say += &format!(" · {}", plain(o));
        }
        out += &say;
    }
    for r in &thread.replies {
        out += &format!("\n  ↳ #{}  {}\n    {}", plain(&r.id), plain(&r.by.name), block(&r.text, "    "));
    }
    (out, 0)
}

fn target(verb: &Verb) -> String {
    match verb {
        Verb::Claim { id, .. } | Verb::Renew { id, .. } | Verb::Release { id } | Verb::Complete { id, .. } | Verb::Fail { id, .. } | Verb::Block { id, .. } | Verb::Unblock { id } | Verb::Reopen { id } | Verb::Assign { id, .. } | Verb::Needs { id, .. } | Verb::Cancel { id, .. } | Verb::Approve { id } | Verb::CreateOf { id, .. } | Verb::Reply { id, .. } => format!("task #{id}"),
        Verb::ClaimReady { channel, .. } | Verb::Create { channel, .. } | Verb::Post { channel, .. } => plain(channel).into_owned(),
        Verb::Read { target } => plain(target).into_owned(),
        Verb::Tasks { .. } | Verb::Help | Verb::Whoami => "the board".to_owned(),
    }
}

fn what(verb: &Verb) -> &'static str {
    match verb {
        Verb::Post { .. } => "post",
        Verb::Reply { .. } => "reply",
        Verb::Read { .. } => "read",
        Verb::Tasks { .. } => "list tasks",
        Verb::Help => "help with",
        Verb::Whoami => "say who you are on",
        Verb::Create { .. } | Verb::CreateOf { .. } => "create",
        Verb::Claim { .. } | Verb::ClaimReady { .. } => "claim",
        Verb::Renew { .. } => "renew",
        Verb::Release { .. } => "release",
        Verb::Complete { .. } => "complete",
        Verb::Fail { .. } => "fail",
        Verb::Block { .. } => "block",
        Verb::Unblock { .. } => "unblock",
        Verb::Reopen { .. } => "reopen",
        Verb::Assign { .. } => "assign",
        Verb::Needs { .. } => "change what it needs of",
        Verb::Cancel { .. } => "cancel",
        Verb::Approve { .. } => "approve",
    }
}

fn id_of(verb: &Verb) -> Option<&str> {
    match verb {
        Verb::Claim { id, .. } | Verb::Renew { id, .. } | Verb::Release { id } | Verb::Complete { id, .. } | Verb::Fail { id, .. } | Verb::Block { id, .. } | Verb::Unblock { id } | Verb::Reopen { id } | Verb::Assign { id, .. } | Verb::Needs { id, .. } | Verb::Cancel { id, .. } | Verb::Approve { id } | Verb::CreateOf { id, .. } | Verb::Reply { id, .. } => Some(id),
        Verb::Read { target } if is_id(target) => Some(target),
        _ => None,
    }
}

/// The commands that are the way out of a refusal, each under what it does.
fn ways(code: &str, verb: &Verb) -> Vec<(&'static str, String)> {
    let id = id_of(verb).unwrap_or("<id>");
    let read = ("See where it stands:", format!("rundr board read {id}"));
    match code {
        "task_claimed" | "task_finished" | "task_not_owned" | "task_waiting" | "task_blocked" | "label_conflict" => vec![read],
        "claim_lost" => vec![read, ("Or claim it again:", format!("rundr board tasks claim {id}"))],
        "claim_not_held" => vec![("Claim it:", format!("rundr board tasks claim {id}"))],
        "task_assigned" => vec![("See whom it's for:", format!("rundr board read {id}")), ("Or, as its owner, return it to the pool:", format!("rundr board tasks assign {id} --pool"))],
        "invalid_needs" => vec![("List the tasks it can need:", "rundr board tasks --state all".to_owned()), ("Or make it wait for nothing:", format!("rundr board tasks needs {id} --none"))],
        "nothing_ready" => match verb {
            Verb::ClaimReady { channel, labels, from, .. } => {
                let mut cmd = format!("rundr board tasks claim --ready {}", plain(channel));
                for f in from {
                    cmd += &format!(" --from {}", plain(f));
                }
                for (k, v) in labels {
                    cmd += &format!(" --label {}={}", plain(k), plain(v));
                }
                vec![("Wait for one:", cmd + " --wait 10m")]
            }
            _ => vec![],
        },
        "message_not_found" | "not_a_task" => vec![("List what is there:", "rundr board tasks --state all".to_owned())],
        "already_a_task" => vec![read],
        _ => vec![],
    }
}

fn refusal(verb: &Verb, r: &Refusal, json: bool) -> (String, i32) {
    if json {
        return (serde_json::json!({ "error": { "code": r.code, "words": r.words } }).to_string(), 1);
    }
    let mut out = format!("error: Can't {} {}. {}", what(verb), target(verb), plain(&r.words));
    for (i, (label, cmd)) in ways(&r.code, verb).into_iter().enumerate() {
        out += &format!("{}\n  {label}\n    {cmd}", if i == 0 { "\n" } else { "" });
    }
    (out, 1)
}

/// What a write answers: their lines (`#812  yours for 15m  fix CVE-123`, `completed 812`), JSON as `{ task, claim }` (the claim without its token) or `{ task, outcome }`, and for a
/// refusal their three parts: what failed, why, and the command that is the way out. Exit 1 for a refusal, 0 otherwise.
pub fn render(inv: &Invocation, result: &Result<Reply, Refusal>, json: bool) -> (String, i32) {
    let reply = match result {
        Ok(r) => r,
        Err(r) => return refusal(&inv.verb, r, json),
    };
    match reply {
        Reply::Message { message } => (if json { serde_json::json!({ "message": message }).to_string() } else { message.id.clone() }, 0),
        Reply::Claim { task, claim, lease_ms } => {
            if json {
                return (serde_json::json!({ "task": task, "claim": { "epoch": claim.epoch, "until": claim.until } }).to_string(), 0);
            }
            (format!("#{}  yours for {}  {}", plain(&task.id), span(*lease_ms), plain(&task.title)), 0)
        }
        Reply::Task { task, outcome } => {
            if json {
                return (serde_json::json!({ "task": task, "outcome": outcome }).to_string(), 0);
            }
            let id = &task.id;
            let line = match outcome {
                Outcome::Created => id.clone(),
                Outcome::Released => format!("released {id}"),
                Outcome::Completed => format!("completed {id}"),
                Outcome::Failed => format!("failed {id}"),
                Outcome::Blocked => format!("blocked {id}"),
                Outcome::Unblocked => format!("unblocked {id}"),
                Outcome::Reopened => format!("reopened {id}"),
                Outcome::Assigned => format!("assigned {id} to {}", plain(task.assigned.as_ref().map_or("", |a| a.name.as_str()))),
                Outcome::Unassigned => format!("unassigned {id}"),
                Outcome::Canceled => format!("canceled {id}"),
                Outcome::Approved => format!("approved {id}"),
                Outcome::Set => needs_line(task),
                Outcome::Extended => format!("extended {id}"),
                Outcome::Ended => format!("ended {id}"),
                Outcome::Unchanged => match inv.verb {
                    Verb::Unblock { .. } => format!("{id} wasn't blocked"),
                    Verb::Reopen { .. } => format!("{id} wasn't failed"),
                    Verb::Approve { .. } => format!("{id} was approved already"),
                    Verb::Block { .. } => format!("{id} was blocked already"),
                    Verb::Needs { .. } => needs_line(task),
                    Verb::Assign { .. } => format!("{id} was assigned so already"),
                    _ => format!("{id} is as it was"),
                },
            };
            (line, 0)
        }
    }
}

fn needs_line(task: &TaskRow) -> String {
    if task.needs.is_empty() { format!("{} needs nothing", task.id) } else { format!("{} needs {}", task.id, task.needs.iter().map(|n| format!("#{n}")).collect::<Vec<_>>().join(" ")) }
}
