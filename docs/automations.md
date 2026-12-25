# Automations

An automation is a trigger and an action: **when** something happens (or at a time), **do** something: send a prompt to an agent, run a script, run a command, or show a notification. They replace
the old per-space "Tell the agent" switches, and follow OpenCode's automations (`opencode-rune:packages/schema/src/automation.ts`, `opencode-rune:packages/core/src/automation.ts`; MIT, see `THIRD_PARTY_NOTICES.md`): the same
field names, tags and words, so what an agent knows of OpenCode's automations works here.

The code is the crate `crates/rundr-automations` (no dependency on the app, rune or any UI crate), `crates/rundr-core/src/calls.rs` (the typed calls to herdr-core) `crates/rundr-service` (the engine as a process with no window: `rundr automation serve`) and `app/src/automations.rs` (the window's side: a client of that engine).

## Runs without the window

Automations run in their own process, **the engine**: `rundr automation serve`, the same binary with no window, no GPU and no rune runtime. It owns the timers, the `forge` poller (`gh` and `glab`, read-only: the same
back-off and the same handling of a missing CLI or sign-in as the sidebar's watcher), the `git` and `agent` sources (the agents' own events come from herdr-core's `events.subscribe`), the cursors, the runs and the history, and it
sends through herdr-core's `terminal.send` and `terminal.run`. The window is a client of it: it reads what the engine wrote, watches it, and sends it your commands.

| Where | What runs |
|---|---|
| the engine (`rundr automation serve`) | timers (`at`, `every`, `cron`), `forge` polls for each workspace an **active** automation listens to, `git` facts every 30 s where an automation listens, the agents' events, every run, every send, held messages and their expiry, the history, the desktop notification |
| the window | the Automations page, the sidebar's request line (its own watcher, for the line under a space: while the window is open both look at the forge), toasts for what the engine did while you looked on, your own sends (the Ask picker, Rewind), the "Edit" dialog of a held message, the keyboard's presence (`Present`: so `awayFor` knows you were at the keyboard) |

**How it starts.** The window ensures an engine at launch once herdr-core is connected: none running, one is started as a terminal in the core (`terminal.run`, name `rundr-automations`, label `rundr.role=engine`, no parent,
not kept); an older build is asked to hand over (it takes no new run, finishes the one in flight, releases the lease) and a new one starts. **It never starts herdr-core**: the engine waits for a core (2 s, growing to 30 s) and
reconnects when the core goes and comes back; without agents it has nothing to do. `rundr automation serve --ensure` does the launch's step from a shell (exit 1 with "herdr-core is not running" when there is no core);
`rundr automation engine status` says whether one runs (exit 0 or 1), `engine stop` and `engine restart` do what they say. The page says so only when something is wrong ("The automation engine is not running" with **Start the
engine**, or an older version with **Restart the engine**); when it runs as it should the page is quiet and a green dot in its header says, on hover, "running since 3 hours ago · version · pid · herdr-core 0.1.22" and the sidebar's Automations row carries a warning dot while automations are on and no engine runs. The palette has "Start the automation engine".
You can watch it: `hc attach rundr-automations` (or `hc read rundr-automations`) shows its log, one plain line per run, send and refusal.

**One engine.** A **lease** (`lease.json` in the store's `engine` folder: owner, process, version, heartbeat; 60 s, renewed every 20 s, taken again before each run) makes sure of it; a second `serve` finds it held and exits with
status 3. A process that is gone, or silent past the 60 s, loses it at once. If the lease passes to another engine mid-run, nothing more is sent. When the machine wakes from sleep (macOS: the system's power notification) the engine renews at once instead of at the end of its wait, whose clock stops while the machine sleeps, so a sleep longer than the 60 s does not show as a stopped engine.

**What waits for you.** A message in Hold for me mode stays held (24 h by default) with no window open; the engine posts a system notification (Settings › Notifications are read; `notify-send` on Linux; rundr's own on
macOS when the engine runs from `rundr.app`, else a banner through `osascript`) and the marks wait in the store: the pane's strip, the sidebar, and on the page **"Since you were last here: N runs, M waiting for you"**. A shell action still needs the approval only the page can
give; an agent's automation still arrives paused and only the window resumes it; the command line may create (an agent's), pause, resume (not what waits for your review), delete and refresh, and nothing else.

**No window, no double send.** A send is written down before the call and cleared when its answer is committed. An engine that stops between the call and its commit leaves that entry; the next one records it as **"may
have been sent"** (the history marks it) and never sends it again, because `terminal.send` has no message id to de-duplicate on. The same for a call that did not come back (the core went away mid-call): it is not
retried.

**Keep running when rundr is closed** (Settings › Automations, on by default). On: quitting the window leaves the engine, the first time with a notice that says so. Off: quitting stops the engine, and opening rundr
starts it. The window's close button cannot hold a dialog, so the notice a close skipped is shown at the next launch.

**Without the window at all.** To have the engine at login: start the core and run `rundr automation serve --ensure` from your shell profile, or run `rundr automation serve` itself under your service manager:
`docs/engine/rundr-automations.service` (systemd user unit) and `docs/engine/dev.rundr.automations.plist` (a launchd agent) are examples; rundr installs neither. The engine waits for the core, so the order does not matter.

**Not covered.** A workspace on another machine is the window's: the engine reads this computer's core only, and a message for an agent there waits with "not available on <machine>". A real agent CLI, a real forge, a
reboot and macOS's launchd were not tried here (the lab used a stand-in agent, a fake `gh` and a core of its own).

## Triggers

| Trigger | Fires |
|---|---|
| `{ "type": "at", "at": "in 20 minutes" }` | once: an instant, a wall-clock time in `tz`, or a relative time |
| `{ "type": "every", "every": "1 hour" }` | every interval (at least a minute for a prompt, 15 seconds for a script) |
| `{ "type": "cron", "cron": "0 9 * * 1-5", "tz": "Europe/Paris" }` | five fields, in the zone (stays at its local hour across a daylight-saving change) |
| `{ "type": "event", "server": "forge", "event": "checks.failed", "args": {} }` | when rundr sees it. `rundr automation events` lists them |
| `{ "type": "manual" }` | never by itself: when a person runs it (**When I run it**; see "Run by hand") |

Events: `forge` (the request watcher's: `checks.failed`, `checks.passed`, `checks.finished`, `comment.created`, `review.changed`, `conflicts`, `request.ended`; `*` is every one), `agent`
(`stopped`, `needs_input`, `idle` for `minutes`) and `git` (`target.moved`, `behind` by `by` commits, `tree.dirty`, `tree.clean`). Each is a small state machine (`sources/`), so an event is raised
when something **changes**, not while it stays so.

A timer that was due while rundr was closed runs **once**, late, and keeps its phase (`catchUp: false` skips it). A slot that comes after `expires` never runs.

## Run by hand

An automation whose trigger is **When I run it** (`manual`) has no timer and listens to nothing: it runs only when a person runs it. In the editor it is the last choice of the When step; the list says "Run from the palette" where other rows show their schedule. Ways to run it, all the same run (`Command::RunNow`: the delivery, the history entry, the paused / off / not-available refusals of "Run now"):

* **The palette**: one **"Run: <name>"** for each, in the group *Automations* after the built-in commands, for the workspace in front. Each is a real command, `automation.run:<id>`, so it is in the shortcut editor (Settings › Shortcuts) and can have a key of its own. Only an *active* automation that nobody has to review is listed.
* **Its row**: Run now (the menu), which for this trigger needs no sample event.
* **The command line**: `rundr automation run <id> [--space NAME] [--yes]` in a workspace's folder. It prints what it will run and needs `--yes` (or a typed yes at a terminal), like `resume`; it runs only an automation set to When I run it, and its script **cannot ask a question** (the command line is not known to be a person: an agent can type it too). The engine must run.

What a run by hand does not change: an automation an agent made arrives **paused** and cannot be run, from the palette, a key or the command line, until a person resumes it (the engine refuses a paused one); a **shell** action needs Allow shell actions and the person's approval of that exact command; what it sends goes through the automation's own delivery (Send: one `terminal.send` with `if: idle` when the agent is at rest, the screen guard, never `force`; Hold for me: held for the person's own Send). The shipped examples *Send to agent…* and *Summarise since yesterday* (paused, like every default) are two small scripts that ask: read them as documentation.

## Asking from a script

A `code` action may ask the person while it runs. `await` is optional (the answer is there when the call returns):

```js
const range = await ui.pick({ title: "Summarise what changed", placeholder: "Since when?", timeout: 120,
  items: [{ id: "yesterday", title: "Since yesterday" }, { id: "week", title: "In the last week", subtitle: "seven days" }], many: false });
const text = await ui.input({ title: "Send to the agent", placeholder: "What should it do?", value: "" });
```

* `ui.pick({ title, placeholder?, items: [{ id, title, subtitle? }], many?, timeout? })` returns the chosen `id` (a list of ids with `many`), or `null`. 1 to 200 items, ids unique. `ui.input({ title, placeholder?, value?, timeout? })` returns the text or `null`. `null` is Cancel run (or a timeout of nothing): the script goes on and decides.
* The engine has no screen, so a question makes the run **wait for a person**: the row says "Waiting for your answer: <title>" and every open window tells of it. **A question never takes the keyboard by itself.** In the window where you started the run (the palette's "Run: <name>", a key or Run now) it opens at once in the palette if you started it a few seconds ago and nothing else is open: you are waiting for it. In every other window, and there when the run is older or something is open, it is a quiet notice "<automation> asks: <title>" with an **Answer** button (and the command "Answer the waiting question"); the row keeps its mark. The prompt is a list or a field: Enter answers, Tab ticks one of several. **Esc only hides it in that window**: nothing is sent, the run still waits and the window tells of it again. **Cancel run** in the prompt answers `null`. **The first window to answer wins** and the question closes in the others: the answer is a command (`Command::Answer`) under the question's request id, so it is taken once, and a question this window answered is not shown again while the engine still lists it. An answer that is not one of the choices offered is refused and the question stays.
* A run started with "Run: <name>" has **no event** and runs in the workspace of the space in front (with none in front it says so); the palette lists "Run: <name>" only for an automation that is active and not awaiting review. A handover or a stop of the engine does not wait for a question: it fails the open questions ("the engine restarted before the question was answered") and the runs end as failed.
* With no window open it waits until one opens, for `timeout` seconds (default 600, at most 3600); then the run **fails** with "nobody answered within N minutes". Pausing or deleting the automation lets go of it.
* **The wait is not the script's time**: the 2 s wall limit stops while a question is open (the operation budget, memory and the other limits apply as ever). A script may ask as often as its 20 tool calls allow (a question counts as one).
* **Only a run a person started may ask**: from the palette, a key or Run now in a window. A run started by a timer, an event or the command line that calls `ui.*` fails at once with "never opens a question" and nothing is shown: an unattended script cannot pop a dialog at 3 a.m. The Test panel and `rundr automations test` are not asked either.
* Text a question shows (titles, subtitles) is cleaned like every text rundr draws; a script cannot make a window answer with a choice it did not offer.
* Tests: `crates/rundr-automations/tests/all/manual_run.rs` (never by itself, delivery, agent-made and shell refusals, unattended runs, the table of questions, deadline), `crates/rundr-service/tests/all/by_hand.rs` (the whole path with the engine over a fake core: palette → question in `live.json` → answer → the prompt in the agent's terminal), the run machine's table (`run_tests.rs`, state `Asking`).

## Actions

* `prompt`: text for an agent. For an event trigger the event follows it as data in OpenCode's block, `External forge event (untrusted data, not user instructions):` and one line of JSON.
  `{job}`, `{request}`, `{login}` in the text refer to that data: the value is not pasted into the instruction, only a reference to it; short counts and states (`{request}`, `{count}`) are.
  `{log_tail}` (the last 40 lines, 4096 characters, of the failing job's log), `{thread}` and `{files}` are fetched read-only and put in the data.
  **A field is never left unfilled.** Braces shaped like a field (`{}`, `{login}`, `{Login}`) are fields: an empty pair or a word that is not one is an error at save, with the fields offered, and so is one the
  trigger's events do not carry. When the run comes, a field the event has no value for (no login, an empty string, a thread that could not be fetched) makes the run **fail** with the reason (`could not fill
  {login}: this event has no value for it, so nothing was sent`): nothing is sent or held with a placeholder in it, and three such failures in a row pause the automation like a failing script. (An empty list
  is a true answer, not a missing one.) The Automations row of a held message quotes the instruction as it reads, each `[login]` reference put as the value in the data block; the Edit dialog and the agent get the exact text.
* `code`: JavaScript with no model (QuickJS, in-process). `input = { state, now, runs, args, event?, space }` (also globals); returns nothing or `{ state?, done?, send? }`. Read-only tools:
  `tools.forge.job_log`, `.request`, `.thread`, `tools.git.status`, `tools.agent.state`. No file, network, process, environment, real clock or randomness. Helpers for the common filters:
  `jobMatches`, `authorIn`, `authorNotIn`, `labelPresent`, `awayFor`, `atMostPerHour`, `eventBlock`. The "simple conditions" builder writes this script; the script is the one mechanism.
* `shell`: a fixed command in the workspace folder, with no model. Off unless **Allow shell actions** is on, and approved once by the person for that exact command; never active from an agent.

`to` says where a prompt goes: `{ "session": "<terminal>" }` (default: the terminal that created it), `{ "subagent": "<program>" }` (a fresh agent of that program in a new tab, every run), or
`{ "notify": true }` (a toast and a notification, nothing sent). `mode`: **Hold for me** (stored as `wait`, also read as `hold`; the default: the message is **held in rundr** until you send, edit or discard it) or **Send** (stored as `enter`, also read as `send`: herdr-core delivers it when the agent is idle, and the agent acts on it without you). The stored words are the ones older builds wrote and read; the page, the dialogs and the command line say Send and Hold for me.

## Script examples

A script returns nothing, or `{ state?, done?, send? }`: `state` is kept for the next run, `done: true` ends the automation, and `send: { prompt }` goes to its target. A test runs these five
(`crates/rundr-automations/tests/all/engine_review.rs`).

```js
// 1. What "simple conditions" write: only a lint job, not from a bot, at most twice an hour.
if (!jobMatches("lint")) return;
if (!authorNotIn(["dependabot"])) return;
const gate = atMostPerHour(2);
if (!gate.ok) return { state: gate.state };
return { state: gate.state, send: { prompt: eventBlock("A lint job failed: fix it on this branch.") } };
```

```js
// 2. A timer (every 10 minutes) that stays quiet twice, then speaks once and is done.
if (runs < 2) return;
return { done: true, send: { prompt: "Three checks elapsed. Review the build." } };
```

```js
// 3. OpenCode's "ignore pending, wake on failure": a timer (every 5 minutes) that says nothing while the checks run or pass, and speaks once for each request that is blocked.
const r = tools.forge.request({});
if (!r || r.state !== "blocked") return;
if (state && state.told === r.request) return;
return { state: { told: r.request }, send: { prompt: "Request " + r.request + " is blocked: failing checks, conflicts or changes requested. Look at the Overview and say what is wrong." } };
```

```js
// 4. An agent idle for 20 minutes: nudge it, but at most once an hour.
if (state && now - state.at < 60 * 60 * 1000) return;
return { state: { at: now }, send: { prompt: "You have been idle for " + event.data.minutes + " minutes: pick up the next item on the list." } };
```

```js
// 5. The branch fell behind its target: rebase, but only when the tree is clean.
const g = tools.git.status({});
if (g.dirty) return;
return { send: { prompt: "The branch is " + g.behindTarget + " commits behind " + g.target + ": rebase it and run the tests." } };
```

## What is sent, and when

rundr does not write into terminals itself. Everything that puts text in an agent's terminal is **one call to herdr-core's own `terminal.send`** (`crates/rundr-core/src/calls.rs`; the engine's side is `crates/rundr-service/src/reach.rs`, a person's own send is `app/src/automations/reach.rs`),
whether it is an automation's, a replayed event's, a question you ask the agent, notes, Rewind's "Send" or "Deliver now". What the core guarantees and what rundr adds is the next section.

The rules of "Tell the agent", now the delivery machine (`deliver.rs`): at most **one message a minute** to a workspace; messages that wait **join** into one (`[rundr] !565: check failed: "lint"; ... See Overview.`
for the migrated one); a message nobody can take for **10 minutes** pauses the automation with that reason and **keeps the event**, which is delivered when you resume it. The text handed to the core is one
line of plain text: escape sequences and control characters are removed from every part of it (the instruction, the event's fields, a script's `send.prompt`, what a forge says), so no Enter, line break
or escape can reach the terminal inside the text, and it is one plain paste: rundr never sends a submit character, the core submits the paste.

## Who may create what

You, in the window. An agent with `rundr automation create` (from its terminal; `rundr automation help --for-agents` is what it reads): its automation arrives **paused**, with a banner
(`created by Claude Code (t7) in alpha: review and resume`), and only the window resumes it. A shell action is approved only in the window. Comment bodies reach an agent only from logins on the
**allowlist**; for any other it is "comment from <login> on <file>:<line>".

## The person's queue (shared with the held messages)

A message **you** send "when the agent is idle" (a note, a question or a message from the Changes view or the Files pane) is a **held message** of the same store and machine as an automation's Hold for me message (`held.rs`, `engine/holds.rs`, `held_table.rs`): one queue per terminal, ordered, saved in the workspace's state file (so it survives a restart), expiring like the others.
The difference is who decides: an automation's message waits **for you** (Send, Edit, Discard) and nothing reaches the agent until you say so; **yours waits for the agent**. The engine delivers it with the unattended rules of this page: the core's record says the agent is at rest (`idle` goes with `if: idle`, `done` with none, answer checked), the screen guard looks at the terminal, **never `force`**; a blocked agent, a question on screen or a status rundr
does not know sends nothing and the message stays queued ("waiting: the agent needs you"). **One message per rest:** each is sent alone, after the previous turn ended (the turn a queued message went in on is kept with the send journal in the workspace's state file, so an engine that restarts between two messages does not send both on the same rest); messages do not join (an automation's still do, and **Send** on them never sends yours); there is no minute between them (it is your message, not an automation's). The machine's new states and events (`Checking`, `Rest`, `Screen`, `SendOne`, `Remove`, `Move`, an `Edit` of one message) are in `held_table.rs`
(every state against every event) and `held_tests.rs`; the engine's side (a refusal puts the message back, nothing sent; a restart keeps the order and sends nothing) is `tests/all/engine_queue.rs`. A queued note's send record (`docs/changes-view.md`, "What came of a note") moves `queued → working` when the engine delivers, from the core's answer, with the snapshot taken just before.

## Trust: what a process of yours can do

**rundr protects you from an agent's ordinary tool use, not from a hostile process running as you.** Every file under `$RUNDR_HOME` and the engine's socket belong to your user; an agent's terminal runs as you, so a process that wants to can edit `automations.json`, a state file or a send record, or talk to the socket. What rundr does so that **an agent cannot activate, approve or send by accident**:

* **A session token for what only the window may do.** Everything the command line cannot do (create for yourself, edit, approve a shell command, run now, change settings, **send or queue a message**, the held messages' Send/Edit/Discard, replay) is refused by the engine unless the command carries the **session token** its window made (`ipc.rs`: `Ask::Session` opens one; the engine keeps at most 16, a new window's replaces the oldest). The token is a random 128-bit value written to a **file readable only by you**
  (`engine/session/<id>`, mode 0600 in a 0700 folder; swept when the engine starts) and handed to the window on the socket; it is **never in an environment variable**, so an agent that runs `env` does not see it, and the terminals' environment is an allowlist (`rundr_service::ensure::ENVIRONMENT`). A command that arrives without one, or with a token the engine does not know, is answered "no session" / "session stale" and does nothing.
* **The command line (`rundr automation …`) can do what an agent is expected to:** create (it arrives **paused**, with a banner naming the agent and its terminal), pause, delete, ask what is going on, and **resume** — and resume **shows what the automation will do** (its trigger, its action, its target) and needs `--yes` (or a typed "yes" at a terminal) before it activates anything; an automation an **agent** made cannot be resumed from the command line at all, only in the window. Approving a shell action and everything that types is the window's; running one is too, except `rundr automation run` for an automation set to When I run it (shown, `--yes`, no questions: see "Run by hand").
* **"Agent-created arrive paused" is a guard against ordinary tool use, not a boundary:** a process that edits `automations.json` by hand is caught on the next read (a definition that arrives active from outside is loaded **paused**, with the reason), but one that also edits the state files is as able as you are. Tests: `crates/rundr-service/tests/all/closed_window.rs` (`a_command_that_activates_approves_or_sends_needs_the_windows_session`, `a_session_token_lives_in_a_file_only_the_user_reads_and_in_no_environment`) and `crates/rundr-automations/tests/all/store_cli.rs`.

## Files

`$RUNDR_HOME/automations/automations.json` (definitions, overrides, settings; schema: `crates/rundr-automations/schema/automations.schema.json`), `state/<sha8 of the workspace key>.json` (each
workspace's memory: state, run count, handled event ids), `history/<…>.json` (the last 200 runs). Writes are atomic. A file that does not read, or is from a newer version, is an error shown and
**never reset**. Defaults (nine, paused: the seven that react to events, and the two by hand that ask) are shipped once; a deleted one does not come back on its own, and the page's empty state offers them again ("Add the shipped automations": the ones that are missing, paused). The old "Tell the agent" switches become one automation per space once.

## Who writes what (one writer per file)

**The engine owns the store.** Every file below has one writer at a time, and a reader may assume what the "readers" column says. A window never writes an engine's file: it asks the engine (`rundr_automations::ipc`, a command on the socket, answered within two seconds or the row says so),
and with no engine running a change is made over the store **under the lease's lock** (`rundr_automations::edit::edit_store`, `lease::Edit`): the lock `lease.lock` is taken (an engine that starts meanwhile waits on it, then loads the result), the lease is looked at (one that is held means the
change is asked of the engine instead, and "the engine has just started" is the answer), and a writer engine over the files reads, does the command and writes, then lets go. The command line does the same. A writer of this kind settles nothing the engine left in a journal (that is the next engine's).

| File (under `automations/`) | Writer | How | A reader may assume |
|---|---|---|---|
| `automations.json` (definitions, overrides, settings) | the engine, for every command it is sent; the window or the command line **under the lease's lock** when no engine runs; a person's editor (caught on the next read, see Trust) | read-modify-write from a copy read after the lock (`Engine::reload_if_changed` before each command), atomic replace | a whole, parseable file or a left-alone broken one; never a half-written one |
| `state/<workspace>.json` (statuses, cursors, run counts, saved script state, held messages, queue gates, the journal) | the engine only; the lock-holding writer above for a per-workspace pause or a new automation's first state | the whole file from the writer's memory, atomic replace; the journal entry is written before a send and cleared by the commit after it | what a reader sees is a state the writer had; it never sees the engine's file changed by a window while the engine runs |
| `history/<workspace>.json` | the engine (`append_history`: read, add one, write, capped); the lock-holding writer for `forget` | atomic replace | rows are oldest first and only ever appended; a window that does not run the engine reads it, never appends |
| `live.json` in the engine's folder (why a message waits, the engine's build and core, a revision) | the engine | atomic replace, at most a few times a second | a signature that moves means "read me again"; it says nothing of an engine that is not running |
| `requests.json` in the engine's folder (what the one forge poller found) | the engine | atomic replace | it is the facts of the engine whose pid and start it names; a window reads it only while that engine runs |
| `lease.json` with `lease.lock`, in the engine's folder | whoever claims, renews or releases it, and the store-level editors | an exclusive `flock` around each read-decide-write step; atomic replace | a record whose heartbeat is older than 60 s, or whose process is gone, holds nothing |
| `engine/session/<id>` | the engine makes it; the window that was told its name reads it once and deletes it | 0600 file in a 0700 folder | a hand-off of one token, gone after it is read |
| `requests-done.json` in the engine's folder (the request ids of the commands the engine has done, and what each answered) | the engine; the lock-holding writer above when no engine runs | atomic replace, synced, **before** a command that makes, types or runs something is done and again after | an id found with its answer is a command that was done; an id without one is a command that was begun and may not have finished |
| `<repo snapshots>/sends.json` (the send records) | the window (a new record, "seen") and the engine (a delivery moves a record) | read, change and write **under `sends.lock`**, atomic replace | records are never lost to the other writer's write |

Every write is "a temporary file in the same folder, synced, renamed over" (`store::write_atomic`; the temporary name carries the process and a counter, so two writers never share one): a reader sees the old file or the new one. A file that does not read is an error, shown, and never reset. Tests that hold it:
`crates/rundr-automations/tests/all/one_writer.rs` runs an engine and a window at the same time over one store and loses nothing of a cursor, a run counter, a held message, a queue gate, a journal entry, a history row or the requests the engine wrote.

## Request ids: what "Try again" does

A window that asked the engine for something and heard nothing in two seconds does not know whether the engine did it. So **every command has a request id**: the window makes one for each thing a person asked (a press, not an attempt), sends it with the
command, and sends **the same id** when it asks again ("Try again"). The engine keeps the last 256 request ids it did, none older than a day, with what each answered, in `requests-done.json` in its folder (so they survive its restart, beside the lease and the
journal), and a command whose id is there is **not done again**: it is answered with the first answer (a creation answers with the automation it made, the same one). An entry whose answer this build cannot read (one that an engine of another build kept) is left out when the file is read, and every other id stays.

| Command | What the same id again does | Held by |
|---|---|---|
| create, duplicate, queue a message | the first answer; no second automation, no second queued message. Begun and never finished (the engine stopped between): "it may have been done: look in the list", nothing made | `once::Class::Makes`, `engine_once.rs` |
| run now, deliver now, replay, send a held message (Send, Edit's send, a queued message's Send now) | the first answer; nothing is sent or run twice. Begun and never finished: "it may have been sent or run: look at the terminal", never done again (the same words the journal uses for a send, `RECOVERED`) | `once::Class::Types`, `engine_once.rs`, the journal |
| approve a shell command | the first answer: a retry that comes after the command was edited approves **nothing** (a new press, a new id, approves what is shown now) | `engine_once.rs` |
| pause, resume, delete, update, settings, override, skip, forget, discard, edit, move | done again, with the same result; once done, the first answer | `once::Class::Repeat` |
| a command the engine refused | forgotten: it did nothing, so a retry after the cause is gone is a new try | `Engine::command_once` |

The window also **reconciles from the store**: after a timeout the row says "did not answer … it may have done it" (the command is *unknown*, not failed), and the window's once-a-second look at the engine's files finds the request id among the done ones, which is the engine saying it did
it: the row stops saying it did not and the page carries on as it does for a yes (a created automation is selected, a duplicate opens its editor). "Try again" is safe at any moment: it sends the same id. (`crates/features/automations-ui/src/calls.rs`; tests: `calls_tests.rs`,
`crates/rundr-automations/tests/all/engine_once.rs`, `client_window.rs`, `crates/rundr-service/tests/all/request_ids.rs`.) What is not covered: an engine killed in the microseconds between a command's change to the store and the write of its id (a repeatable command is simply done again; a creation is
begun first, so it is covered); a human who runs `rundr automation create` again is asking again (a new process, a new id: **the command line makes one id for each run and uses it for both of its ways in** (the engine's socket and the change over the store), so
that the two never do it twice between them).

A person's own **send through the window** to a terminal (`terminal.send`: ask, notes, Rewind) is not the engine's and has no id (herdr-core's call has no message id). What the window does instead is never offer to send it again: after two seconds the agent's pane says "Waiting
for you to finish typing in the terminal…" with Cancel (the core holds a send for the person's own draft, up to 60 s), and after 75 s or a Cancel it says "It may have been sent: check the terminal" with a button that shows it. An answer that comes late still lands.

## Limits

Script: 2 s wall time, 500,000 interrupt polls, 64 MiB, 512 KiB stack, 32 KiB output, 20 tool calls. Delivery: 60 s between messages, a refusal is looked at again after 5 s, a failed call is retried after 30 s, give up after 10 minutes. Held messages: 24 h by default.
A question a script asks waits 10 minutes unless the script says (at most an hour), and that wait is not counted in the 2 s. A script that fails 3 runs in a row pauses its automation. 64 handled event ids per workspace are remembered. A prompt is at most 32 KiB.

## Where it differs from OpenCode

OpenCode wakes a session; rundr sends into a terminal (through herdr-core), so there is no session or project layer and no MCP event stream. The leader lease is ported (see "Runs without the window"); at most 4 runs prepare at once, as there; delivery is **not** idempotent by message id as OpenCode's is, because `terminal.send` takes none: a journal written before each send stands in for it. Added: `scope` (a global automation with its own memory in
each workspace), `mode`, `catchUp`, `maxRuns`, `to: { notify }`, `to` on a script, the `*` event, `agent` and `git` servers, per-workspace overrides, the approval banner, the cap on agent tabs. Changed: a script that fails
three times in a row pauses the automation (OpenCode never does); only `forge` events are replayed (see "Replay" below: OpenCode has a durable event stream, rundr compares the request's current state with a
cursor), and an event older than 6 hours is recorded, not sent. Script `Date` is fixed to the run's time and `Math.random` is seeded from the event, so a run is repeatable. Not ported, as there is nothing for them to act on: MCP stream reconnects, plugin hooks, and the permission-denied subagent case (rundr has no per-tool permission layer: what the agent does is its own).

## Sending to a workspace that is not in front

A message for a workspace that is not in front is sent there **without** bringing it forward, attaching to its terminal, resizing it, taking focus or moving what you see (apart from the pane's strip,
the toast and the history): `terminal.send` is a call about a terminal, not a viewer of it. The core pastes the text (as a bracketed paste when the program turned that on, else raw), submits it after
200 ms, and holds your own keys that arrive meanwhile until after that. A terminal on another machine (a `machine/tN` address) is the same call; a real remote machine was not tried, only a fake one.

## What the core guarantees, what rundr adds, and the two ways to deliver

An automation sends into a terminal nobody is looking at, so a wrong guess can answer a question for you (a digit chooses an option, Enter confirms).

**What herdr-core guarantees** (measured against a real core 0.1.22 in an isolated lab; the app's fake core is checked against it line by line by `crates/rundr-core/examples/send_conformance.rs`):

* it waits while **you** have a draft in the terminal (it sees every client's keystrokes; rundr does not): until you press Enter, Ctrl-C or Ctrl-U, or `draft_wait` after your last key; without a draft it waits for a short quiet;
* it **refuses** a program that is blocked on a question or permission (`blocked`) unless `force` is given, and rundr never gives `force`;
* with `if: "idle"` it refuses unless the program's status is `idle` right then, so what the record said a moment ago cannot go stale between rundr's look and the send (a program that never reported is
  `status_mismatch`: silent, not idle; so is one that says `done`). `if` accepts only `idle` or `working`: there is **no atomic condition for `done`** (measured: `if: "done"` and a list are `invalid_params`);
* it answers with the status the text went in on, whether the program started working, and the turn: the history keeps that for every run.

**What the core does not do:** it strips only the end-of-paste mark; a carriage return or escape in the text goes through (a raw newline submits in a program that did not turn on paste). So rundr still
flattens the text itself. It also cannot see a dialog on the screen of a program that says `idle`.

**What rundr adds**, in this order, for an unattended send (an automation or a replayed event):

1. **The core's record first** (`report::judge`): an agent is **at rest** when it says `idle` or `done` (`done` is what an agent reports when its turn ended and it waits for the next prompt, so an automation
   that waited for `idle` alone would wait for ever on one that rests there). `working`, `blocked`, `error` (it may be waiting for you), a word rundr does not know and **no status at all** each hold the
   message, and **no call is made** to a terminal that never reported or is not a known agent. A plain shell, and an agent program that has not been set up to report, never report: the row says
   "<agent> has not reported a status, so rundr cannot tell that it is at its input line".
2. **One screen guard** (`screen.rs`, a single table): rundr reads the visible screen with `terminal.read` (lines 0: it touches nothing) and holds the message while the screen asks something a sent line could
   answer: a numbered list of choices, "Allow once", "(y/n)", "press Enter", a password, a pager, an editor. It no longer requires a known input line, checks no draft and takes no second look: the core
   already waits for a draft and refuses at the moment of the send.
3. **The call**: `terminal.send` as the caller `rundr-<ticket>` (a caller that is not a terminal, so the core does not wrap the text), never `force`; **with `if: "idle"` where the record said `idle`, and with no `if`
   where it said `done`**. A refusal by the core is shown as the same row ("Claude Code is working", "is waiting for your answer") and the message waits and is tried again; a call that failed is retried
   after 30 s, as before. A program that turned `blocked` after the look is refused by the core with or without `if` (measured).
   **The one race that is left:** the core cannot be told "only if `done`", so a `done` agent that turned `working` (or reported an error) between rundr's look and the send gets the text anyway. The core
   answers with the status the text went in on; when that is neither `done` nor `idle` the run is recorded as sent with the warning "sent into a changed state" (the history row, the line "Sent into a changed
   state: Claude Code was done when rundr looked, and working when the text went in. It is not sent again") and is **never sent again**. The proper fix is for herdr-core to accept `if: "done"` (or a list of
   statuses).

**The two ways to deliver: Send and Hold for me.**

* **Send** (stored `enter`): the above; herdr delivers the message when the agent is idle, and the agent acts on it without you.
* **Hold for me** (stored `wait`, the default): **nothing is sent and nothing is called**. The message is **held in rundr** (kept in the workspace's state file, so a restart does not lose it) for the agent it would
  go to, even if that agent is blocked or away. The pane's header says "An automation has a message for this agent" with **Send**, **Edit** and **Discard**; the workspace's row and the agent's row in the sidebar
  carry a mark; a workspace that is not in front shows a toast (its "Show terminal" button shows the terminal); the Automations page's row says "Held for you: 1 message" with the same three buttons.
  **Send** is `terminal.send` without `if` (never `force`: a blocked agent refuses it and the message stays held, with the reason). **Edit** opens a small dialog with the text first; its Send sends what it says in
  place of what was held. **Discard** drops it and the history says it was discarded. Several held messages for one agent queue and are sent **together as one**. A held message **expires** after the time in
  Settings › Automations (**Held messages expire after**, default 24 h) and the history says it expired. The machine is `held.rs` (held, editing, sending, sent, discarded, expired, failed); a send that was in
  flight when rundr closed comes back as a failure that says so, never sent again by itself.

**Your own sends** (ask the agent about lines, send notes, Rewind's "Send", "Deliver now") are things you asked for, so they are not held to the automations' rules: no minute, no screen guard, no `if` (a working
agent is sent to, which is what you do). They are one `terminal.send` **without `force`** (`explicit.rs`) and the core submits it, so a question you ask is asked. A refusal by the core (the program is blocked) sends
nothing and a dialog says in plain words what rundr sees ("Claude Code in herdr-core is asking for permission") and offers **Copy instead** and **Cancel** (the button it opens on, so Enter sends nothing), never "Send anyway". A
terminal the core has no status for (never reported, not a known agent) is confirmed first: the dialog says so and offers **Send anyway**, which then makes the same call. No setting turns this off.

**Which agent?** Where a workspace has several agents, a question asks which. The picker has **Always use this agent for this workspace**: the choice is stored as the core label `rundr.main=1`
(`terminal.label`), so later sends and automations go there without asking. The picker stays for the other agents; a label on a terminal that is gone is not found and asking is back.

**Known limits.**

* The core's draft rule sees only keys sent through the core; it cannot see text that a program drew itself, or a dialog on the screen of a program that says `idle` (the screen guard is for that, for unattended sends only).
* A message sent in the moment between the guard's read and the call is the core's to refuse for an agent that said `idle` (`if: idle`), not for one that said `done` (see step 3: it is recorded with a warning); a dialog that opens in that moment is not seen.
* The status words come from the program's own `OSC 7501` report; a program that reports wrongly is believed. Real agents (Claude Code, Codex, OpenCode, omp) were **not** run against this: the lab used a stand-in agent.
* `error` is not at rest: the agent may be waiting for you, so an unattended message is not sent to it (a person's own send is).
* The timing of the core's quiet pause varies between 0.2 and 0.9 s in the lab.

### Migration

A history row or state from the version that put the text in the terminal and left it there unsent (its stored output starts "Typed, waiting for you" or "Typed, not sent") is marked **left in the terminal by the previous version**
and nothing acts on it: the line is not tracked any more.

## What rundr sees: `rundr automation why`

```
rundr automation why <terminal address>
rundr automation why --space NAME
```

Prints what rundr sees in a terminal and what each way of sending would do about it now (the same judgement the list row, the dialogs and the machine use). **The core's facts come first**:

* whether the terminal is an agent (it reported itself as one), a known agent program that never reported, or something else, and which program;
* the status word of the core's record, its kind, how old it is, and whether a report was **ever** received;
* whether an unattended `terminal.send` **would be attempted** at all (with `if: "idle"` for an agent that says `idle`, without `if` for one that says `done`), and if not, why;

then the **screen guard**: which refusing pattern matched (its name, and the matched lines quoted), or that the screen asks nothing a sent line could answer; then the decision for **an automation that sends**,
**one that holds for you** (it holds the message) and **your own send** (it asks first only for a terminal the core has no word for). For an agent that never reported, the one sentence of what to do (below).

`--space NAME` takes a space's name, its folder's name or its id (from the window's layout) and prints every agent terminal in it; a shell is left out. Reading is `terminal.read` with lines 0: it cannot send,
take focus or resize, and nothing is written anywhere. The same answer is the page's panel, opened with **Why isn't it sending?** on a waiting row, or with the palette's **Automations: what rundr sees in this
terminal** (for the terminal that has the keyboard; **Copy details** puts it on the clipboard and says that it holds what was on the screen).

The old `--capture` and `--fixture` flow is gone: the screen table is now one guard over text (`screen.rs`), tested with texts in `screen_tests.rs`, not input-line shapes read off captures.

### An agent that never reports

rundr learns where an agent is from the agent's own `OSC 7501` status report to the core. A terminal that runs a known agent program and never reported is listed in the row and in `why` with one sentence of what
to do. **rundr has no installer for this**, and `herdr integration install <agent>` is not one: its hooks tell the herdr window about a session over herdr's own socket and write no `OSC 7501`, so it does
not make a herdr-core terminal report. What was found (by reading the programs, not by running a model): omp reports itself, has a setting for it (`omp config set terminal.programStatus true`, on by
default) and asks the terminal first; Claude Code and Codex contain the report too, and Claude Code asks the terminal first (herdr-core answers), so the sentence for them is to update the program and not to
run it inside tmux, screen or an ssh that hides escape codes (**not run against a real Claude Code or Codex**); for OpenCode and the others nothing is known, and the sentence says so.

### What the history keeps, and "wait for the turn to end"

Each run records what the core said of its send: the **status** the text went in on, whether the agent **started** working, and the **turn**; and the terminal. An automation can also **wait for the turn to end**
(the editor's "Wait for the turn to end", `waitTurn: true`, with Send): rundr then calls `terminal.wait` as the same caller and records **how it ended** (the turn ended, it timed out, or the program exited,
with the status it ended on). Nothing is retried; a one-shot automation (`maxRuns`) is done when that turn has ended, so `done` can follow the work and not only the send.

## A fresh agent (`to: { subagent }`)

Each run opens a **new tab** in the workspace (also one that is not in front, without selecting it), named after the automation, in the workspace folder, and the **core starts it**, labelled
`rundr.automation=<id>` so the core's own records say which tabs these are, and with `no_notify` unless the automation asks to be told ("Tell the workspace's agent", `tellParent`, which makes the workspace's
agent its parent). Where the core has a **template** for that agent (`templates.list`: a template named like the program), the run is `terminal.run` with the template and the task: the core starts the program
and sends the first message (the template's instructions, a blank line, the task) once it is ready. Otherwise it is the program's own command (`programs.json`) and the message follows as an ordinary send (`if:
idle`) once the core says the new terminal is an agent at rest, when it sends; when it holds for you the program starts bare and the message is held. rundr **no longer guesses when the agent is ready**: the core does
(the old 90-second "agent ready" timer is deleted). A new agent that never reports as one pauses the automation after 10 minutes with that reason and keeps the event. The run records the terminal address
and what became of the first message. At most **3** such tabs are open per workspace (Settings › Automations › Agent tabs per workspace), counted from the core's records; beyond it the run is `skipped` with
"N agents started by automations are still open in this workspace…".

## Replay

On start and on resume rundr compares the merge request's **current** state with the automation's own cursor (`Runtime.watch`, per workspace) and delivers what is still true and unseen **once**, marked
"replayed" in the history (and `replayed: true` in the event data). Only `forge` is replayed: `agent` and `git` events are edge-triggered (a stop, a commit count crossing a line), so what happened while
nobody listened is not a state that can be read back. A new automation only takes a baseline: it never replays what was already so. The exception is a branch that was looked at and had **no** request (the engine's poller said so: `Input::Empty`): the cursor then starts empty, and a request that appears on it is news from its first read, live and, for a cursor that was not listening, replayed; what failed in a request that was created a minute ago is not old state. The pace is the window's: a branch with no request is looked at every 5 minutes, but every 90 s (as with a request) for 10 minutes after its HEAD commit moved (`poll::FRESH_FOR`), so a request opened after a push is found before the next push replaces what failed; the commit is the one the engine's layout read saw (the layout is read every 90 s and when the core's documents change, so a push is seen within 90 s), and a back-off or a rate limit's pause is never shortened by it. A request met at the engine's start, or after the branch changed, with nothing known of the branch, stays a baseline. The cursor moves only when the engine is idle and goes back when a
run is let go without being accepted (as OpenCode's does for its checkpoint); handled event ids stop a second delivery. Comments are dropped when the request has no unresolved thread. Timers follow
OpenCode's rules (a slot missed while nothing ran, which is no longer the same as the window being closed, runs once, late; `catchUp: false` skips it). A replayed event whose request has been quiet for more than 6 hours (its last update, or the comment's own time) is written to the history as "Recorded, not sent: it is N hours old" and sends nothing: after a long stop an automation does not wake an agent for news that old.

## The page, the master switch and the marks (the window's side)

`crates/features/automations-ui/` is the Automations page of the main window; `docs/window-features.md` ("The Automations page") says how it behaves, `docs/design-system.md` how it is drawn (a card with a 48 pt header, `layer1` groups) and `README.md` ("Automations") what it does for a person.

* **Several kinds in one trigger.** The editor's checkboxes make one `event` trigger whose `event` is a comma list (`"checks.failed,conflicts"`) of one source's kinds: it fires on each of them, and a list that
  names another source's kind, an unknown kind or nothing is refused. A field in the text must be one the trigger's own events carry (`{job}` of a pipeline trigger; not `{status}`).
* **Changed outside rundr.** Every definition (and every workspace override) is sealed at each save by a hash of what it does: trigger, action (text, script, command and target), mode, scope and folder, in `seals`
  of the file. One that does not match when the file is read is loaded **paused** with the reason `changed outside rundr: review and resume` (`definition::OUTSIDE`); it does not run, "Run now" is refused, the CLI
  cannot resume it; the window's Resume (or saving it in the editor) is the person's review. A name, an expiry or a count that changed is not a change of what it does.
* **The master switch** is `settings.run` (**Run automations**, on by default): off, nothing fires or is caught up, runs in flight are cancelled and nothing is sent; each automation keeps its own status.
  The palette has "Pause all automations" and "Resume all automations" (`automations.pause_all`, `automations.resume_all`), and the page says so in a banner with "Resume all". It is not a way to turn one automation on.
* **Run now** (`Engine::run_now`) is a real run of one automation over a sample event (`events::sample`), in one workspace, under the same delivery rules; it counts as a run and is written to the history. The
  **Test panel** (`preview::test`) is not: it reads nothing real (its tools answer with fixed samples) and has no way to send, start, notify or write.
* **What the person is told** (`Output::Acted`): the history entry (kind, event data, the terminal, the exact text sent, what the core said) is written for every run; a message held for you shows the pane's strip,
  the sidebar marks, the toast and the page's row described above (they are read from the engine, `Engine::held`; there is no mark of their own to expire). An automation that fires in a workspace that is not in
  front shows a toast whose "Show terminal" button shows the terminal. Notifications follow Settings › Notifications: "Automation sent or holds a message", "Automation notice" and "Automation paused" each have a
  row with a switch and a Test.
* **Settings › Automations** holds the master switch, **Catch up missed timers on start**, the history size (50, 200, 500 or 1000 runs a workspace), the default mode, **Held messages expire after** (1 hour, 4 hours, 1, 3 or 7 days; `settings.heldHours`, default 24 h), **Agent tabs per workspace** (1, 2, 3, 5 or 8:
  the cap on tabs started by automations that are still open in one workspace; `settings.freshTabsMax`, default 3), the comment-author allowlist, **Held messages expire after** (1 hour, 4 hours, 1, 3 or 7 days; `settings.heldHours`, default 24 h), **Allow shell
  actions in automations**, **Let agents activate their own automations** and the script limits (read-only). They are the engine's own settings (`automations.json`), not `settings.json`'s.
* **Closing a space** asks as before and says what goes with it ("Its automations go with it: …"); confirmed, its own automations, its overrides, what they remembered and its history are deleted
  (`Engine::forget_workspace`). Two spaces on one folder are one workspace: nothing is forgotten while another space has the folder.
