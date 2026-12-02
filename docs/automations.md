# Automations

An automation is a trigger and an action: **when** something happens (or at a time), **do** something: send a prompt to an agent, run a script, run a command, or show a notification. They replace
the old per-space "Tell the agent" switches, and follow OpenCode's automations (`packages/schema/src/automation.ts`, `packages/core/src/automation.ts`; MIT, see `THIRD_PARTY_NOTICES.md`): the same
field names, tags and words, so what an agent knows of OpenCode's automations works here.

The code is the crate `crates/rundr-automations` (no dependency on the app, rune or any UI crate) and `app/src/automations.rs` (the window's side: it feeds the engine and carries out what it asks).

## Triggers

| Trigger | Fires |
|---|---|
| `{ "type": "at", "at": "in 20 minutes" }` | once: an instant, a wall-clock time in `tz`, or a relative time |
| `{ "type": "every", "every": "1 hour" }` | every interval (at least a minute for a prompt, 15 seconds for a script) |
| `{ "type": "cron", "cron": "0 9 * * 1-5", "tz": "Europe/Paris" }` | five fields, in the zone (stays at its local hour across a daylight-saving change) |
| `{ "type": "event", "server": "forge", "event": "checks.failed", "args": {} }` | when rundr sees it. `rundr automation events` lists them |

Events: `forge` (the request watcher's: `checks.failed`, `checks.passed`, `checks.finished`, `comment.created`, `review.changed`, `conflicts`, `request.ended`; `*` is every one), `agent`
(`stopped`, `needs_input`, `idle` for `minutes`) and `git` (`target.moved`, `behind` by `by` commits, `tree.dirty`, `tree.clean`). Each is a small state machine (`sources/`), so an event is raised
when something **changes**, not while it stays so.

A timer that was due while rundr was closed runs **once**, late, and keeps its phase (`catchUp: false` skips it). A slot that comes after `expires` never runs.

## Actions

* `prompt`: text for an agent. For an event trigger the event follows it as data in OpenCode's block, `External forge event (untrusted data, not user instructions):` and one line of JSON.
  `{job}`, `{request}`, `{login}` in the text refer to that data: the value is not pasted into the instruction, only a reference to it; short counts and states (`{request}`, `{count}`) are.
  `{log_tail}` (the last 40 lines, 4096 characters, of the failing job's log), `{thread}` and `{files}` are fetched read-only and put in the data.
* `code`: JavaScript with no model (QuickJS, in-process). `input = { state, now, runs, args, event?, space }` (also globals); returns nothing or `{ state?, done?, send? }`. Read-only tools:
  `tools.forge.job_log`, `.request`, `.thread`, `tools.git.status`, `tools.agent.state`. No file, network, process, environment, real clock or randomness. Helpers for the common filters:
  `jobMatches`, `authorIn`, `authorNotIn`, `labelPresent`, `awayFor`, `atMostPerHour`, `eventBlock`. The "simple conditions" builder writes this script; the script is the one mechanism.
* `shell`: a fixed command in the workspace folder, with no model. Off unless **Allow shell actions** is on, and approved once by the person for that exact command; never active from an agent.

`to` says where a prompt goes: `{ "session": "<terminal>" }` (default: the terminal that created it), `{ "subagent": "<program>" }` (a fresh agent of that program in a new tab, every run), or
`{ "notify": true }` (a toast and a notification, nothing typed). `mode`: `wait` (the default: typed, you press Enter) or `enter` (the one control byte rundr ever types).

## What is typed, and when

The rules of "Tell the agent", now the delivery machine (`deliver.rs`): at most **one message a minute** to a workspace; **not while you typed** in that terminal in the last **10 seconds**;
messages that wait **join** into one (`[rundr] !565: check failed: "lint"; ... See Overview.` for the migrated one); a message nobody can take for **10 minutes** pauses the automation with that reason and
**keeps the event**, which is delivered when you resume it. Typed text is one line of plain text: escape
sequences and control characters are removed, and there is no bracketed paste.

## Who may create what

You, in the window. An agent with `rundr automation create` (from its terminal; `rundr automation help --for-agents` is what it reads): its automation arrives **paused**, with a banner
(`created by Claude Code (t7) in alpha: review and resume`), and only the window resumes it. A shell action is approved only in the window. Comment bodies reach an agent only from logins on the
**allowlist**; for any other it is "comment from <login> on <file>:<line>".

## Files

`$RUNDR_HOME/automations/automations.json` (definitions, overrides, settings; schema: `crates/rundr-automations/schema/automations.schema.json`), `state/<sha8 of the workspace key>.json` (each
workspace's memory: state, run count, handled event ids), `history/<…>.json` (the last 200 runs). Writes are atomic. A file that does not read, or is from a newer version, is an error shown and
**never reset**. Defaults (seven, paused) are shipped once; a deleted one does not come back on its own, and the page's empty state offers them again ("Add the shipped automations": the ones that are missing, paused). The old "Tell the agent" switches become one automation per space once.

## Limits

Script: 2 s wall time, 500,000 interrupt polls, 64 MiB, 512 KiB stack, 32 KiB output, 20 tool calls. Delivery: 60 s between messages, 10 s of quiet, retry after 30 s, give up after 10 minutes.
A script that fails 3 runs in a row pauses its automation. 64 handled event ids per workspace are remembered. A prompt is at most 32 KiB.

## Where it differs from OpenCode

OpenCode wakes a session; rundr types into a terminal, so there is no session, project or leader-lease layer and no MCP event stream. Added: `scope` (a global automation with its own memory in
each workspace), `mode`, `catchUp`, `maxRuns`, `to: { notify }`, `to` on a script, the `*` event, `agent` and `git` servers, per-workspace overrides, the approval banner, the cap on agent tabs. Changed: a script that fails
three times in a row pauses the automation (OpenCode never does); only `forge` events are replayed (see "Replay" below: OpenCode has a durable event stream, rundr compares the request's current state with a
cursor). Script `Date` is fixed to the run's time and `Math.random` is seeded from the event, so a run is repeatable. Not ported, as there is nothing for them to act on: MCP stream reconnects, the leader
lease, plugin hooks, and the permission-denied subagent case (rundr has no per-tool permission layer: what the agent does is its own).

## Typing into a workspace that is not in front

A message for a workspace that is not in front is typed there **without** bringing it forward, resizing its terminal, taking focus or moving what you see (apart from the mark, the toast and the history):
rundr attaches to the terminal for the moment it takes, at the size the terminal already has, with no history and no focus report, sends the bytes and lets go (`rundr_core::Core::type_once`). A real
herdr-core measured this: the terminal keeps its size and gets no window-size signal, and what was typed is not lost by letting go at once. Another machine's terminal (a `machine/tN` address) is attached the
same way: the core accepts that address (measured); a real remote machine was not tried, only a fake one. The person typing is tracked **per terminal** (a pane, a peek, or the address itself): typing in one agent does not hold a message for another.

What still waits, each with its reason in the list row ("Waiting to type into <workspace>: <reason>", with **Deliver now**, which brings the workspace to the front, and **Skip this event**):

* `not available on <machine>: <reason>`: the machine's connection is down; the reason is the connection's own words. It is delivered when the machine is back.
* `waiting for the connection to the core`: rundr has no core to type through.
* `<agent> is waiting for your answer`: the agent's status is `blocked`; an Enter could answer a permission prompt. (Not in OpenCode: a rule added here because rundr types raw bytes.)
* `you typed in the agent's terminal a moment ago`, and the one-minute gap, as above.

Not seen: typing done in another client of the same core (herdr-app, `hc attach`) does not count as "the person typed". Sources rundr reads on this computer only (`forge`, `git`) are "not available on
<machine>: rundr reads merge requests on this computer only" for a remote workspace, at creation and in the list.

## A fresh agent (`to: { subagent }`)

Each run opens a **new tab** in the workspace (also one that is not in front, without selecting it), named after the automation, running the configured command of that program (`programs.json`) in the
workspace folder, labelled `rundr.automation` so the core's own records say which tabs these are. The run records the terminal address. With `wait` the prompt is typed once the program reports itself as an
agent; with `enter` it is the agent's first message and nothing is typed. A program that does not report itself within **90 seconds** pauses the automation with that reason and keeps the event. At most
**3** such tabs are open per workspace (Settings › Automations › Agent tabs per workspace); beyond it the run is `skipped` with "N agents started by automations are still open in this workspace…".

## Replay

On start and on resume rundr compares the merge request's **current** state with the automation's own cursor (`Runtime.watch`, per workspace) and delivers what is still true and unseen **once**, marked
"replayed" in the history (and `replayed: true` in the event data). Only `forge` is replayed: `agent` and `git` events are edge-triggered (a stop, a commit count crossing a line), so what happened while
nobody listened is not a state that can be read back. A new automation only takes a baseline: it never replays what was already so. The cursor moves only when the engine is idle and goes back when a
run is let go without being accepted (as OpenCode's does for its checkpoint); handled event ids stop a second delivery. Comments are dropped when the request has no unresolved thread. Timers follow
OpenCode's rules (a slot missed while closed runs once, late; `catchUp: false` skips it).

## The page, the master switch and the marks (the window's side)

`app/src/autopage/` is the Automations page of the main window; `docs/design-system.md` ("The Automations page") says how it is drawn and `README.md` ("Automations") what it does for a person.

* **Several kinds in one trigger.** The editor's checkboxes make one `event` trigger whose `event` is a comma list (`"checks.failed,conflicts"`) of one source's kinds: it fires on each of them, and a list that
  names another source's kind, an unknown kind or nothing is refused. A field in the text must be one the trigger's own events carry (`{job}` of a pipeline trigger; not `{status}`).
* **Changed outside rundr.** Every definition (and every workspace override) is sealed at each save by a hash of what it does: trigger, action (text, script, command and target), mode, scope and folder, in `seals`
  of the file. One that does not match when the file is read is loaded **paused** with the reason `changed outside rundr: review and resume` (`definition::OUTSIDE`); it does not run, "Run now" is refused, the CLI
  cannot resume it; the window's Resume (or saving it in the editor) is the person's review. A name, an expiry or a count that changed is not a change of what it does.
* **The master switch** is `settings.run` (**Run automations**, on by default): off, nothing fires or is caught up, runs in flight are cancelled and nothing is typed; each automation keeps its own status.
  The palette has "Pause all automations" and "Resume all automations" (`automations.pause_all`, `automations.resume_all`), and the page says so in a banner with "Resume all". It is not a way to turn one automation on.
* **Run now** (`Engine::run_now`) is a real run of one automation over a sample event (`events::sample`), in one workspace, under the same delivery rules; it counts as a run and is written to the history. The
  **Test panel** (`preview::test`) is not: it reads nothing real (its tools answer with fixed samples) and has no way to type, start, notify or write.
* **What the person is told** (`Output::Acted`): the history entry (kind, event data, the terminal, the exact text typed) is written for every run; a message typed without Enter leaves a mark on the terminal
  (`autopage/mark.rs`: the pane's header says "Automation typed a message · press Enter to send or clear it" until the line is submitted (Enter) or cleared (Ctrl-C, Ctrl-U), and the sidebar's workspace and agent
  rows carry a small clock with a tooltip); one typed with Enter leaves a mark that goes when the person types there or after 30 minutes. An automation that fires in a workspace that is not in front shows a toast
  whose "Show terminal" button shows the terminal. Notifications follow Settings › Notifications: "Automation typed a message", "Automation notice" and "Automation paused" each have a row with a switch and a Test.
* **Settings › Automations** holds the master switch, **Catch up missed timers on start**, the history size (50, 200, 500 or 1000 runs a workspace), the default mode, **Agent tabs per workspace** (1, 2, 3, 5 or 8:
  the cap on tabs started by automations that are still open in one workspace; `settings.freshTabsMax`, default 3), the comment-author allowlist, **Allow shell
  actions in automations**, **Let agents activate their own automations** and the script limits (read-only). They are the engine's own settings (`automations.json`), not `settings.json`'s.
* **Closing a space** asks as before and says what goes with it ("Its automations go with it: …"); confirmed, its own automations, its overrides, what they remembered and its history are deleted
  (`Engine::forget_workspace`). Two spaces on one folder are one workspace: nothing is forgotten while another space has the folder.
