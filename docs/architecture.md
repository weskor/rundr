# rundr architecture notes

## Explicit state machines

The rule is OpenCode (Rune)'s ("Explicit state machines" in its `AGENTS.md`): behaviour with modes or phases is **one `enum State`** whose variants carry only the data that is valid in
them, and **one pure `step(&mut State, Event) -> Effects`**. No mode is encoded in a bool, an `Option`, a timestamp or a counter that is read together with others. The caller (the
*driver*) runs the effects; timers, async completions and key presses arrive as events.

What that buys: an illegal combination (`checking` and `refreshing` at once, a recorder that is "recording" and "refused", a popover that is open for a space with no notices) cannot be
written down, and what happens to every pair of state and event is one line of a table that a test reads.

### Shape

```
module.rs          pub enum State, pub enum Event, pub enum Effect, pub fn step   (no Rundr, no Tx, no clock, no I/O: `now` comes in an event)
module_tests.rs    every_state_meets_every_event: the transition table; then the cases that tell a story
the owner's file   the driver: builds the Event, calls step, runs each Effect (a redraw, a timer, a command, a write), nothing else
```

- `step` is pure: the same state and event give the same state and effects. Time is an event field (`Turn { now }`, `Tick { now, .. }`); a wake-up is an effect (`WakeIn(secs)`) the driver
  turns into `Tx::wake_after`. A machine that asked for frames every tick is a machine whose `Tick` effects must be empty when nothing is due: say so in the table.
- Effects are data (`Look`, `Blur`, `Animate`, `FocusTerminal`, `Run`, `Ask`, `Edit(..)`), never closures. An effect that fails answers with an event, it does not set a flag.
- A state belongs to the thing that owns the behaviour, not to the window: one instance per target, per pane, per page. A behaviour that has independent halves is two machines
  (the Settings wash behind a revealed row and the scroll the page owes it are not one).
- Leaving is an event. A machine whose owner can go away (the Settings page closes, the view is left) hears `Leave`, so nothing stale survives to the next time.
- Do not mirror a machine's state into a second field. If the view needs a bool, read it off the state (`is_open()`, `Mac::setting_open`).

### The table test

`crates/rundr-testkit/src/machine_table.rs` (`rundr_testkit::machine_table`, test code) is the helper: a `Spec` lists the representative states and events with labels, two exhaustive `match`es (`state_variant`, `event_variant`) and
the list of variant names, and a table of `state × event → outcome` (`"ignored"` or `"<After> [Effects]"`, or `machine_table::matrix` to write one line per state). `check` fails when

- a state or event variant has no representative (adding a variant without deciding what it does fails to compile or to match),
- a pair has no row, an extra row, or a duplicate,
- an outcome differs from what `step` does. A pair that does nothing is written `ignored`, on purpose.

### The machines

| Module | Behaviour | Driver |
|---|---|---|
| `crates/rundr-core/src/nav.rs` | back and forward history (`Nav`) | `app/src/nav.rs` |
| `crates/rundr-core/src/boot.rs` | the start of the window: connecting (nothing saved: the card), preview (the saved window, quiet), marked (`Connecting…` in the titlebar after 300 ms), live, failed (its card over the dimmed preview) | `app/src/boot/mod.rs` |
| `crates/rundr-ui/src/loading.rs` | a loading indicator's minimum time: hidden, waiting (0.25 s before it shows), holding (0.3 s once shown, after its work has ended) | `app/src/views/mod.rs` (`take_wake`), `app/src/main.rs` (`poll`) |
| `crates/rundr-core/src/drag/mod.rs` | dragging a tab or a pane (with what the pointer is over, `drag/hit.rs`) | `app/src/drag/mod.rs` |
| `crates/features/tips/src/lib.rs` | the tips' pacing (`Phase`, `History`) | `lib.rs` |
| `crates/features/dictation/src/machine.rs` | dictation (`Phase`) | `lib.rs` |
| `crates/rundr-core/src/narrow.rs` | the narrow window and its sidebar drawer | `app/src/narrow.rs`, `dispatch.rs` |
| `crates/features/ports/src/poll.rs` | when the window looks for the ports a terminal listens on: resting (a look at most every 2 s), looking (one at a time), hidden (nothing is looked at), hidden with a look out | `lib.rs` (`poll`, `visibility`), `app/src/toolbox/mod.rs` |
| `crates/features/side/src/machine.rs` | a space's side region beside its terminals: closed, open (the keyboard in the terminals or in the panel), maximised (by the person or by a narrow window); which panels are open and which is in front; who has the keyboard is its one answer (`owner`) | `app/src/side/mod.rs` |
| `crates/features/float/src/machine.rs` | a space's floating pane: docked (remembering where its card was), floating (a rect in the main area's points, and whether the card has the keyboard), minimised (a capsule); a second pane cannot float over the first, a rect is held to the area, every way a card stops floating gives the keyboard back | `app/src/float/mod.rs` |
| `crates/features/float/src/grip.rs` | the gesture on the floating card: idle, moving it by its header or sizing it by an edge or a corner (the 320 by 200 floor and the area's edges hold; a cancelled release puts the rect back) | `app/src/float/mod.rs` (`float_grip`) |
| `crates/features/side/src/resize.rs` | the divider between the terminals and the side panel: idle, dragging (a double press resets the width) | `app/src/side/mod.rs` (`side_drag`) |
| `crates/rundr-settings/src/recorder.rs` | the shortcut recorder and the line under its row (the Settings page's row and the command palette's row each own one) | `crates/features/settings/src/shortcuts.rs`, `app/src/views/palette.rs` |
| `crates/features/settings/src/lit.rs` | the wash behind a revealed Settings row | `reveal.rs` |
| `crates/features/settings/src/scroll.rs` | the scroll the Settings page owes a row | `reveal.rs` |
| `crates/rundr-change/src/notices/popover.rs` | the Changes view's notices popover | `app/src/change/notices.rs` |
| `crates/rundr-change/src/refresh/drift.rs` | a view's pinned range against the repository's: a look, a refresh | `crates/features/review/src/refresh.rs` |
| `crates/rundr-core/src/machine_add/target.rs` | one machine being added (one instance per target) | `app/src/machine_add.rs` |
| `crates/features/files/src/pass.rs` | when the Files pane looks at the disk again | `fresh.rs` |
| `crates/rundr-automations/src/{ledger,sendstore,listening,requests}.rs` | the send records (`sends.json` beside the working tree's snapshots: kept, followed by the core's turns, resolved when a window opens again), **whether an automation is listening** (one function every surface asks: the engine runs, is not older, is not handing over, the source works, no trouble), and the request facts the engine's one forge poller writes for the windows to read (the `requests.json` file of the engine's folder) | `app/src/requests/records.rs`, `app/src/requests.rs`, `crates/rundr-service/src/{run,forge}.rs` |
| `crates/rundr-automations/src/phase.rs` | how a space's request polls are going: back-off, given up after 8 hard failures (the window's sidebar watcher and the engine's poller both run it) | `crates/rundr-change/src/watcher.rs`, `crates/rundr-service/src/forge.rs` |
| `crates/rundr-service/src/link.rs` | the engine's connection to herdr-core: away (waiting, 2 s growing to 30 s, never starting a core), connecting, up; the loss of a connection is away again | `run.rs` |
| `crates/rundr-service/src/life.rs` | the engine's own life: running, draining (no new run; a handover waits up to 2 minutes for the runs in flight, a stop 3 s), done (stopped, handed over, lease lost) | `run.rs` |
| `crates/features/automations-ui/src/start.rs` | starting the engine from the window: idle, starting (a worker asks herdr-core for one), failed and why; one ask at a time | `app/src/automations.rs` |
| `crates/features/automations-ui/src/notice.rs` | the first-quit notice that automations keep running without the window: pending, owed (a close that could not hold it), showing, done | `app/src/automations/keep.rs` |
| `crates/rundr-core/src/overlays.rs` | the window's overlays: what is open, in what order, where the keyboard goes when each closes (the opener, the view's root when it is gone, nothing for a close that did the work) | `app/src/overlay/mod.rs` (the table test is beside the machine, `crates/rundr-core/src/overlays_tests.rs`) |
| `crates/rundr-change/src/generate/machine.rs` | making a walkthrough (one per view): idle, starting, running (and stopping), and what a run left: a summary, a kept walkthrough, a failed model CLI; a second run is refused, a kept walkthrough needs one to keep | `crates/features/walkthrough/src/generate.rs` |
| `crates/rundr-change/src/plan/machine.rs` | which model a walkthrough run will use, found before the run: idle, loading, redo, found, stale, looking again (one look at a time per settings; an answer for an older look is dropped) | `crates/features/walkthrough/src/plan.rs` |
| `crates/rundr-change/src/uncommitted/look.rs` | the look at the working tree: idle, or looking for one load of the range (a look for a load a refresh replaced is let go of) | `crates/features/review/src/uncommitted.rs` |
| `crates/rundr-change/src/uncommitted/fresh.rs` | whether the uncommitted changes a view shows are the disk's: fresh (at a fingerprint), behind (a reload is wanted, and waits while a composer is open), reloading | `crates/features/review/src/uncommitted.rs` |
| `crates/rundr-automations/src/timer.rs` | an automation's timer: due, late, retry, expired | `engine/route.rs` |
| `crates/rundr-automations/src/run.rs` | one run of an automation: prepare (a script may stop in `Asking` while a person answers `ui.pick` / `ui.input`: the engine holds the question, `engine/asks.rs`), deliver or shell, commit | `engine/route.rs` |
| `crates/rundr-automations/src/deliver.rs` | an automation's delivery (one a minute, join, wait, check the core's record and the screen guard, one `terminal.send` (`if: idle` for an agent that says `idle`, none for one that says `done`, whose answer is checked), start a fresh agent from a template or its command, follow it) (`gate.rs`: the reasons a message waits, as data, and the words of each; `screen.rs`: the one screen guard; `report.rs`: when a status is good enough (`idle` or `done`); `why.rs`: the same judgement printed, `rundr automation why`; all pure) | `engine/route.rs` |
| `crates/rundr-automations/src/held.rs` | a message held for a terminal, one queue per terminal: held, checking (the screen of an agent found at rest is read), editing (all, or one message), sending, sent, discarded, expired, failed. An automation's wait-mode message waits for the person (Send, Edit, Discard); **the person's own queue** ("Send when it's idle") waits for the agent: the core's record puts it at rest (`Rest`), the screen asks nothing (`Screen`), one message goes (`if: idle`, never forced), the next waits for the next rest; Edit, Send now, Remove and Move work on one message | `engine/holds.rs`, `app/src/automations/{held,queue}.rs` |
| `crates/rundr-automations/src/sendrec.rs` | what came of a note or question sent to an agent (the send record): queued, sent, working, answered, needs you, not started, gone, superseded, unknown; `answered` only from the core's turn ending in its own record of the terminal | `ledger.rs`, `app/src/requests/records.rs` |
| `crates/rundr-automations/src/explicit.rs` | a person's own send (ask, notes, Rewind, Deliver now): one `terminal.send` without `if` or `force`, confirmed first where the core has no status, refused where the program asks something; in flight it is *sending*, after 2 s *waiting* (the core holds it for the person's draft: the pane says so, with Cancel) and after 75 s or a Cancel *unsure*: "It may have been sent: check the terminal", never offered again (`terminal.send` has no message id), and an answer that comes late still lands | `app/src/requests/send.rs` |
| `crates/rundr-core/src/start.rs` | one pane that is starting a terminal (`starts.rs` keeps the set, the placeholder, and the rules for a late or doubled terminal): starting (what is typed into it is held for it: 256 bytes, 2 s), slow ("Still starting…" after 2 s, with Cancel), failed (the core said no, or said nothing in 10 s: why, "Try again", "Close"); a pane closed while its request is out is cancelled and the terminal that comes is killed | `app/src/starts/mod.rs` |
| `crates/rundr-automations/src/sources/agent.rs` | an agent's events: stopped, needs input, idle for minutes | `engine/route.rs` |
| `crates/rundr-automations/src/sources/git.rs` | a checkout's git events: target moved, behind, tree dirty or clean | `engine/route.rs` |
| `crates/features/automations-ui/src/calls.rs` | one command to the automation engine, by control: idle, pending (sent off the UI thread: the control is disabled, the busy glyph after the loading delay; 2 s to answer), timed out (no answer in 2 s: **unknown**, the row says it may have been done; the window looks for the request in the engine's done ones, `rundr_automations::once`, and a found one is a yes), failed (the engine refused: the row's inline error with "Try again"; a late yes forgets it); one at a time per control, a ticket tells an answer's command from an older one's, and a request id made once for a press is what "Try again" sends again | `crates/features/automations-ui/src/actions.rs` (`autos_send`, `autos_answered`), `app/src/automations.rs` (the worker) |
| `crates/features/automations-ui/src/mode.rs` | what the Automations page is doing: browsing, editing, asking to discard, delete, run now, show an output, forget a workspace, resume one that sends, trying one (nothing sent), describing a new one to an agent | `crates/features/automations-ui/src/actions.rs` |
| `crates/rundr-settings/src/rendering.rs` | which mode the windows draw their text in (Appearance › Text rendering, OpenCode's): unapplied, applied (the choice draws as named), fell back (it draws another mode, and why); the default is the text without font smoothing on a Mac. Told what the machine says (`Facts`: the system's smoothing, Windows or not, what the renderer can draw), so no process-wide state | `app/src/hosts/settings.rs` (`text_rendering_poll`) |
| `crates/rundr-core/src/closed.rs` | a pending close (a pane, tab or space closed, its terminals still running for a while, then ended, or put back by Undo); `Closed` is the list, `Model::{cut_*, restore}` take and put back | `app/src/closed/mod.rs` |
| `crates/rundr-ui/src/tab_preview.rs` | a tab's hover card: waiting for the pointer to rest on the tab, shown, a streak (the next tab's card comes at once) after the pointer leaves, kept away until the pointer returns after a key or a press | `views/tab_preview.rs` |

### Guardrail

`scripts/guardrails.sh machines` keeps this list honest: each module in `scripts/guardrails/machines.txt` must export `State` (or `Phase`, `Nav`), `Event` and `step` and have its
`every_state_meets_every_event` test; a file with an `enum Event` and a `fn step` that is not listed fails. The bool fields in a phase's name that are left in `app/src` (the behaviours that
are not machines yet) are a ratchet in `scripts/guardrails/machines-flags.txt`: a new one fails, a conversion lowers the number.

### Adding a machine

1. Write down the states a person could see and what is valid in each. If two flags are never both true, they are one enum.
2. `<module>.rs`: `State`, `Event`, `Effect`, `step`. Every arm is explicit; the `_ =>` arm is for `ignored` pairs and the table says so.
3. `<module>_tests.rs`: `every_state_meets_every_event` first, then a test for each bug the old flags allowed.
4. The driver: replace each flag read with a read of the state, each flag write with an event.
5. List it in `scripts/guardrails/machines.txt` and in the table above; `scripts/guardrails.sh machines --update` lowers the flag ratchet.

## Crate map

The workspace is layered the way OpenCode (Rune) is (`AGENTS.md`, "Layout"; `ARCHITECTURE.md`; `opencode-rune:scripts/arch-check.sh`): features are crates with **no dependency on each other**, they talk to the window through small
`<Feature>Host` traits, every feature may use the foundation under it, and the app crate is the wiring. The rules are `scripts/guardrails.sh arch`'s (`scripts/guardrails/arch-layers.txt` is the table
it reads, with `cargo metadata`).

| Layer | Crate | What it is | Depends on |
|---|---|---|---|
| vendor | `opencode-ui`, `opencode-code-view`, `opencode-kit`, `opencode-i18n` (`vendor/opencode/`), `rune-parts` (`vendor/rune-parts/`) | OpenCode (Rune)'s design system, the Files pane's file viewer (and what the diff shares: the find bar, the plus button), two kit modules and the words of their labels (English only), vendored with patches (less what `vendor/opencode/DROPPED` lists: its diff viewer) | rune |
| base | `rundr-when` | the one way a time is written (`when`: `ago`, `until`, `left`, `duration`, `short`, `full`), pure, so the engine and the window say a time alike; `rundr_kernel::when` and `rundr_ui::when` re-export it | jiff |
| domain | `rundr-core`, `rundr-term`, `rundr-explain`, `rundr-power` | the herdr-core client, the layout model, the panes that are starting a terminal (`rundr_core::start`, `starts`: a machine, the placeholder, and what keeps a late terminal from being orphaned or doubled), the goodbye of a quitting window (`goodbye`: at most a second), the git looks at the terminals' folders (`folders`), what an agent's row unfolds (`activity`), the drag of a tab or a pane (`rundr_core::drag`: a machine and what the pointer is over), pane geometry (`rundr_core::geometry`: the neighbour in a direction, where a drag would land, how a seam resizes two siblings) and the git runner (`rundr_core::git`: the one place `git` is started, with a deadline), the alert sound's player (`rundr_core::sound`: the one place an MP3 player is started, `RUNDR_NO_SOUND` its seam), the TCP ports a terminal's process tree listens on (`rundr_core::ports`: `/proc` on Linux, `libproc` on macOS, pure parsers); the terminal grid and renderer; the walkthrough model, generator, store and coverage; the machine's wake from the system (`rundr-power`, IOKit by hand: the one crate with `unsafe`). No window | std, rune (term only) |
| domain | `rundr-show` | what an agent shows in the Agent panel (`docs/agent-panel.md`): the spec and its check against the catalog, the answer and its check against the spec, one terminal's content as a machine, the table of them and its snapshot; no window, no socket, no clock, no disk | serde, serde_json |
| domain | `rundr-skills` | the skills rundr carries (`skills/`, embedded; `docs/skills.md`), the agents it can teach and how (each way with its source), the grammar and lines of `rundr skill`, and the plan that installs a skill into an agent's own folder over a file-system trait; no window, no socket, no process | serde_json, sha2 |
| engine | `rundr-automations` | the automation engine (pure machines, the store, the lease, the socket's protocol, the window's `Client`) | domain |
| service | `rundr-service` | the automation engine as a process with no window (`rundr automation serve`): the host loop over the engine, the link to herdr-core, the forge and git polls, delivery through the core, the command socket, the log, the notifications; no GPU, no rune | domain, engine |
| kernel | `rundr-kernel` | what a feature may count on from the window with no UI: `Command` descriptors and the window's own command table and palette list as data (`window_commands`), the `Registry<H, S>` a feature lists its commands, palette entries, scenes, stories and `look.sh` area in, `Area`, the host traits every feature host extends (`Background`, `ShellHost`, `SceneHost`, `Opener`), the clock (`clock`) and the one way a time is written (`when`, from `rundr-when`: pure, so the model and the UI write times alike; `rundr_ui::when` re-exports it). No UI | rundr-core, rundr-when, serde_json |
| kernel | `rundr-perf` | what a frame costs and how long the window takes to be there: the headless measurement (`rundr --scene NAME --measure`, `--measure-startup`) and the ring of frame times the developer overlay draws; it holds no window state, the app gives it what it measures ("Performance"). **Developer builds only** (`rundr`'s `dev` feature): a release build has none of it, nor the fake core it links | domain (the fake core of the tests, for the start's measurement) |
| ui | `rundr-ui` | what every feature draws with: the theme (`theme`: the kit and `Pal` of the theme in force), the tokens (`tokens`: the colours, borders, elevation, radii, spacing, type and motion every value of a design is, named as OpenCode names them; a guardrail keeps a literal out of the views), the card every surface is (`card`), the mode switch of the Changes view's one bar (`view_bar`), which cut of a bundled font a weight asks for (`fonts`), a pane's 24 pt header and the seam between cards with its resize pill (`pane`), skeleton rows for a list that loads (`skeleton`), what the Review and the walkthrough's excerpts share of the kit's diff view (`kitdiff`: the look, syntax colour from a worker, the marks of a line), the scroller (`scrolls`), the progress row (`progress_row`), keycaps, elevation, the modal, tooltips and the busy ring (`widgets`), the motion policy (`motion`: the window is instant unless a place is listed, keys and commands land at once, Reduce motion resolved once), what a feature asks the window to start or keep (`window`: `Commands`, `Effects`), the 28 pt buttons (`buttons`), the one 28 pt row of the sidebars and its marks (`rows`: `Row`, `Mark`, `Head`, the sliding selection), the tab hover card (`tab_preview` the machine, `preview` the card), the empty-window card (`empty`), the dialog presets generic over the window's state (`dialog`: `Spec`, `layer`, `cancel`, `primary`, `field_box`, `DialogHost`), the fuzzy match (`fuzzy`), the stories (`story`: `Story<H>`, `Ctx<H>`, the registry a feature lists them in), the posts a thread hands back (`post`), the icons (`icons`), the quick-open list (`quick_open`), the pane layout (`layout`), the menu rows (`menu`), the empty states (`empty`) and the diagram views (`mermaid`, `mermaid_view`). No window state, no settings, no terminal | rune, rune-kit, rune-theme-opencode, opencode-ui |
| settings | `rundr-settings` | what every feature may read of the person's choices: the typed `settings.json` (`Settings`), rundr's own folder and the files in it (`file`, `home_dir`, `write_atomic`), the keymap (`keys`) with its sequences (`seq`) and the Changes grammar (`grammar`), the notification kinds (`alerts`), the rows a settings-like page is made of (`rows`) and `SettingsHost`, the host trait that gives a feature its settings | kernel, ui, domain |
| model | `rundr-change` | the Changes view's model, headless (it draws and starts nothing; the one item of `rune` it names is `Tx`, in the signatures of `host::ChangeHost`): `bar` (the Changes view's one bar: what gives way at each width, pure and table-tested), `Change` (what a change is: the diff index and the rows over it, the sources (the range, a commit, the uncommitted changes, a snapshot), coverage and the dwell that counts lines as seen, the notes, the threads, the walkthrough and its player, the file tree and the repository read from the view), split into per-concern structs (`parts`), the machines of its loads (`refresh::drift`, `uncommitted::{fresh, look}`, `generate::machine`, `plan::machine`, `notices::popover`), what the features that draw the view share of the window (`host`: `ChangeHost` with `Around` and `Place` as data; `request`: `RequestFacts` with `Facts` as data), the pure rules (`rows`, `split`, `cover`, `notes`, `walk`, `reveal`, `steps`, `caveat`'s words, `safe`: what may be done with text and addresses from a forge) and the fixtures the `change-*` scenes and the model's tests are made of. No `rune` item in its code (the one thing it takes from the kit is the parsed diff, `rune_kit::diff`, the file tree's model and a combobox option, all plain data); what the window keeps beside each view is its `Views` parameter, which the model asks two things of | explain, settings, automations (the ask state), kernel, rune-kit |
| feature | `crates/features/<id>` (`rundr-feature-<id>`): `open-in`, `worktree`, `tips`, `dictation`, `rewind`, `find-files`, `files`, `automations-ui`, `agent-panel`, `settings`, `terminal-safety`, `overview`, `walkthrough`, `review`, `side`, `ports`, `float` | one feature each: its state, its views, its host trait, its `register` | kernel, settings, ui, model, domain, vendor |
| app | `rundr` (`app/`) | the window (`main.rs`, `views/`), the state root (`state.rs`, `Rundr`), the command table's `match` (`dispatch.rs`), the Changes view's composition (`change/`: the three modes in one card, opening and closing it, the one `match` over its keys, the sub-bar's notices, the poll), the scenes that need the window, and the host impls (`hosts.rs`, `hosts/<feature>.rs`) | everything |
| testkit | `rundr-testkit` | test helpers (the scratch-folder guard `tmp::Tmp`): a dev-dependency only | tempfile, libc |

```mermaid
graph TD
  app[rundr: window, state root, command table, Changes view's composition, side region's driver, hosts] --> features[features: open-in, worktree, tips, dictation, rewind, find-files, files, automations-ui, settings, terminal-safety, overview, walkthrough, review, side, float]
  app --> settings[rundr-settings] & model[rundr-change] & ui[rundr-ui] & kernel[rundr-kernel] & engine[rundr-automations] & service[rundr-service] & domain[rundr-core, rundr-term, rundr-explain, rundr-power]
  features --> settings & ui & kernel & model & domain
  model --> settings & engine & kernel & domain
  settings --> ui & kernel & domain
  ui --> vendor[opencode-ui, opencode-kit, opencode-code-view, opencode-i18n, rune-parts]
  ui --> kernel
  engine --> domain
  service --> engine & domain
```

### The automation engine is a process

Automations run **without the window**: `rundr automation serve` (the same binary; no window, no GPU, no rune runtime) is a terminal in herdr-core (`terminal.run`, name `rundr-automations`, label `rundr.role=engine`, no parent, not kept), so the core is its process manager and `hc attach rundr-automations` is its screen. It owns the timers, the `forge` poller (`gh` and `glab`, read-only; the same back-off and sign-in handling as the sidebar's watcher), the `git` and `agent` sources (`events.subscribe` on the core), the cursors, the runs and the history, and it sends through `terminal.send` / `terminal.run`. It never starts a core. One engine per user holds a **lease** (the `lease.json` file in the store's `engine` folder: owner, version, heartbeat, a 60 s TTL renewed every 20 s, taken again before each run); a second `serve` exits with status 3. A send is written down (`inflight` in the workspace's state file) before the call, so an engine that stops between the call and its commit settles it at the next start as "may have been sent" and never sends it again: `terminal.send` has no message id to de-duplicate on.

The window is a client: the store is the truth, `live.json` in the same folder carries the volatile facts (why a message waits, the engine's build and core) with a revision, and the window's poll is two `stat`s; commands go over `engine.sock` there (a Unix socket, 0600, JSON lines), and with no engine running the commands that need none (a pause, a new automation) are done over the store itself. The window ensures an engine at launch (`rundr automation serve --ensure` does the same from a shell), hands over from an older build, and says on the Automations page first whether one runs. `docs/automations.md`, "Runs without the window", has the person's side.

### Rules (all checked by `scripts/guardrails.sh arch`, with a self-test for each)

1. A crate depends only on a lower layer (normal and build dependencies). No cycle.
2. **No feature depends on another feature**, transitively, of any kind of dependency (a dev-dependency too). Features share the foundation and ask the window for each other's work through their host trait (`FilesHost::open_in_editor`, never `use rundr_feature_open_in`).
3. No crate but `rundr` depends on `rundr`; a feature never does.
4. `#![forbid(unsafe_code)]` at the root of every kernel, ui and feature crate (a crate that cannot says why in `arch-exceptions.txt`, `unsafe:<crate> | 1 | reason`). The testkit is the only crate with `unsafe` (a signal handler).
5. Three numbers of the app do not grow on a branch: `.rs` files directly in `app/src` (the root), the lines of `app/src`, and the fields of `struct Rundr`. Each is compared with its value at the branch's base (`git merge-base HEAD <main>`, `<main>` the first that exists of `$RUNDR_RATCHET_BASE`, `origin/main`, `main`; the working tree counts), not with a number in a file, so branches never conflict on one. A move into a crate lowers them; a value that shrank needs no action.
6. `theme-tokens` (no colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`), `tokens` (no border, radius, shadow, duration, type style (size, weight, line height, tracking) or hex literal chosen at a call site outside `crates/rundr-ui/src/tokens/`: the one module every value of a design is), `motion` (the window is instant unless a place is listed: no hand-made `tx.animated()` and no curve or spring at a call site, and every element or commit that moves is a listed line with its reason), `no-direct-spawn`, `dialog-size` and `file-size` look at `crates/features/` as they do at `app/src/`; `tables-check` reads each feature's `register`.
7. **What exists for tests and measurement is not in a release build** (`arch`, "dev-only", `scripts/guardrails/arch-dev-only.txt`). `rundr`'s `dev` feature (off by default) turns on `rundr-perf` (`--measure`, `--measure-startup`, the frame-time ring), the fake core (`rundr-core/fake`), the stress scenes and the motion and
   frame-time scenes (`app/src/scenes/perf.rs`), their fixtures (`rundr-change/test-support`) and the overlay's command and view (`rundr-ui/dev`, `app/src/dev/`: one seam with the same names with and without the feature). `scripts/test.sh`, `scripts/look.sh` and `scripts/perf.sh` build with it; `cargo build --release -p rundr` does not (`scripts/lint.sh` lints both). The check fails when a crate of the shipping graph
   depends on a dev-only crate without `optional = true`, turns on a dev-only feature outright or from `default` or from a feature that is not itself dev-only, or declares a dev-only module without its `#[cfg]`. Scenes and stories ship in release builds too (rune's `tooling`: `--scene`, `--snap`, `--tree`); the stress scenes do not.
8. `no-blocking-ui`: nothing the window's thread runs blocks on a socket, herdr-core (any blocking function of its client: `call`, `run`, `send`, `label`, `read`, `wait`, `templates`, `start`, `attach`, `subscribe`, `get`, and the layout's `round`), a process or the disk outside the listed seams ("Performance", "No socket, process or disk on the UI thread").
9. The size of every host trait (`pub trait` with a required method, under `crates/`) is a ratchet in `scripts/guardrails/arch-hosts.txt` that only shrinks; a new trait has at most 20 methods. Every path a `docs/*.md` file names in backticks exists (`repo:path` for another repository's).

### How a feature is built

- **State** is a plain struct the crate owns; the app holds it as one field of `Rundr` and hands out `&mut` through the host trait. Nothing in the crate names `Rundr`.
- **The Host trait** is `pub trait <Feature>Host: SettingsHost + DialogHost` (what it needs) with the few methods the feature cannot know, each there for a call site (`FilesHost::open_in_editor`, `FindFilesHost::hit_menu`); a feature that needs more than a handful says it as one trait for each capability (see "How a host trait is kept small"). A feature's entry points are free functions over the host (`files_open_path(s: &mut dyn FilesHost, …)`); rune's handlers are `Fn(&mut S)` on the window's state type, so a view builder is the one place that is
  generic: `fn view<H: …View>(s: &H, …) -> El`, closures `|s: &mut H, tx| …` (`…View` adds `PopupHost` where a drawn menu is used, which a trait object cannot be). A feature that needs another's work asks the window (a host method), never the other crate.
- **What the window gives every feature**: `ShellHost` (`toast`, `dark`, `seam`, the clock), `SettingsHost` (`settings`, `settings_mut`, `settings_changed`, `keymap`), `DialogHost`, `Background::background`, `Opener::open_url`, and, for a scene, `SceneHost` (`scene_base`, `scene_listing`, `scene_screen`, …).
- **Registration**: `pub fn register<H: …Host + SceneHost + 'static>(r: &mut Registry<H>)` lists the feature's commands (`r.command(cmd("name", ARGS, "about"))`), palette entries (`r.palette("Title", "action", Some("the action it follows"))`, which keep the palette's order), scenes (`r.scene("name", scenes::x::<H>)`), stories and the `look.sh` area (`r.area(Area { … })`).
  The app calls them in one order (`hosts::registry`); `commands::all()`, `scenes::table()`, `stories::all()` and `scenes::areas` read the result; `tables-check` reads the `r.scene(…)` lines of every feature.
- **Tests** move with the crate: the table, safety and pure-logic tests (`rundr_testkit::machine_table`, the paste rule, the Files pane's "never writes" scan). A window test, one that draws a scene or starts `Rundr`, stays in the app as `app/src/hosts/<feature>_tests.rs` and says so.
- **Where the window needs more than the feature knows** (the overlay stack, the model of spaces, `space.new`, the engine's client, the narration voices) it is a method of the host, written once in `app/src/hosts/<feature>.rs`.
- **The app contributes rows to a feature's page** where the rows need what only the window has: the Settings page lists its entries through `PageView::registry()` (the feature's sections, and among them the window's: Open in, Walkthrough, the tools, Automations, `app/src/settings_page/`).

### Which crate do I touch

| To change … | Touch |
|---|---|
| a setting, `settings.json`, the keymap, a notification kind, a row of a settings page | `crates/rundr-settings` |
| a colour, a token, the card, a button, a dialog preset, a story's frame, the icons, the diagram views | `crates/rundr-ui` |
| what a feature may list or ask of the window (`Command`, `Registry`, the host traits) | `crates/rundr-kernel` |
| the Files pane (tree, tabs, previews, file jump, "ask the agent" about lines) | `crates/features/files` |
| Search in files, Rewind, Tips, Dictation | `crates/features/{find-files,rewind,tips,dictation}` |
| the folders of the sidebar's Spaces list and the fold of a repository's worktrees (commands, menu rows, heads; the model is `rundr_core::space_folders`) | `crates/features/spaces`, `crates/rundr-core/src/space_folders.rs`; the list is `app/src/views/sidebar/spaces.rs` |
| the Repositories page (the open requests of every repository with a space, the poll, the checkout of a request; git's half is `rundr_core::worktree`, shared with New worktree) | `crates/features/repositories`, `crates/rundr-core/src/worktree.rs`, `crates/rundr-explain/src/forge/open_requests.rs` |
| updates (the updater, its feed and key, `--install-linux`, the sidebar's row, the dialog, the version row of Settings) | `crates/features/updates` over Rune's `rune-update`; the window's part is one start in `app/src/main.rs` |
| the ports a terminal listens on (the chip in the pane's header, its poll, the finding is `rundr_core::ports`) | `crates/features/ports`, `crates/rundr-core/src/ports.rs` |
| Open in (editors, the menu rows), the New worktree dialog | `crates/features/{open-in,worktree}` |
| the Automations page (list, inspector, editor, Test panel, marks) | `crates/features/automations-ui`; the engine is `crates/rundr-automations` and runs as its own process (`crates/rundr-service`, `rundr automation serve`); the window is its client (`app/src/automations.rs`: it reads the store, watches it and sends commands over one channel) |
| the skills rundr carries, `rundr skill …`, installing them for agents | `crates/rundr-skills` (`docs/skills.md`); the window's part is one line in `app/src/main.rs` |
| the Agent panel (what an agent shows in the side region and the answers a person gives, `docs/agent-panel.md`) | `crates/features/agent-panel` (the window's half: `app/src/hosts/agent_panel.rs`); the content is `crates/rundr-show`, the engine keeps it (`crates/rundr-automations/src/engine/show.rs`, `src/showfile.rs`) and `rundr show` is `crates/rundr-service/src/show.rs`, `show_cli.rs` |
| the Settings page, its search, the shortcut editor, `keys.json` | `crates/features/settings`; the rows of Open in, Walkthrough, tools and Automations are `app/src/settings_page/` |
| the paste rule and its question, the link question, find in a terminal | `crates/features/terminal-safety` |
| what a change is: the rows, the sources, coverage, notes, threads, the walkthrough's state and player, what is safe to draw of a forge's text, the machines of a load | `crates/rundr-change` |
| the Overview of the Changes view (the request, its checks, the discussion, the description, the commits) | `crates/features/overview` |
| Review (the diff, the file tree and filter, notes, threads and the composer, the sources: commits, "Since…", the uncommitted changes, telling the agent) | `crates/features/review` |
| the Walkthrough (Read, Play, the steps and the rest, the figures, making a walkthrough, the person's instructions for it) | `crates/features/walkthrough` |
| the side region (the Changes and Files panels beside the terminals: its machine, the divider, the widths, the held resizes, what `ui.json` keeps of it, its strip and card) | `crates/features/side`; its driver in the window is `app/src/side/` |
| the floating pane (its machine, the gesture on its card, what `ui.json` keeps, the card and the capsule); its driver in the window is `app/src/float/` | `crates/features/float` |
| how the three modes make one view (the card's content and its header, the keys' one `match`, the notices, the poll), the sidebar, the command table | `app/src/` (`change/`, `views/`, `commands.rs`, `dispatch.rs`) |

### What is a crate and what is not (yet)

| Crate | Host trait (what each method is for) |
|---|---|
| `rundr-feature-open-in` | `OpenInHost: SettingsHost`: `open_in_pane` (the "Open in rundr" row asks the Files pane) |
| `rundr-feature-worktree` | `WorktreeHost: ShellHost + DialogHost`: the state, the overlay stack, the model of spaces, `space.new`, the work off the UI thread |
| `rundr-feature-tips`, `-rewind`, `-dictation`, `-find-files` | `TipsHost`, `RewindHost` (`send_to_agent`), `DictationHost` (`input_field`, `paste_into_terminal`, `spawn`), `FindFilesHost` (`hit_menu`, `open_file`, `space_folder`, the overlay) |
| `rundr-feature-files` | `FilesHost: SettingsHost + DialogHost + DiagramHost`: the pane's state and what `ui.json` keeps, where a space's folder is, the drawn menus, the open-in rows (`open_in_rows`, `open_in_pick`, `open_in_editor`), the agent prompt's shared field, the threads (`spawn`, `spawn_check`) |
| `rundr-feature-automations-ui` | `AutosHost: SettingsHost + DialogHost + Commands`: the page's state, the engine, the clock, the engine as a `Client` (a read-only copy of the store and the one way to ask for a change), starting it, the terminals that are live, the menus |
| `rundr-feature-settings` | `PageHost: SettingsHost + DialogHost` and `PageView` (the page's entries): the page's state (`Page<A>`), what happens when it opens, the machines, the keys the editor made the window's (`set_keys`); the keys' commands are `rundr_settings::keys::Catalog`, installed by the window |
| `rundr-feature-overview` | `OverviewHost: ChangeHost + RequestFacts + Commands + Opener + SettingsHost + DiagramHost` (3 methods): what a row opens in Review (`goto_thread`, `pick_commit`, `open_worktree`). The Change view of a space, the request watcher's facts (`request(space)`: one value), "Try again" and the request in the browser (`run`) and the system's opener are the shared traits; the page's own state and the diagrams' zoom are data of the view (`OverviewViews`); the scenes' state is `OverviewScenes` |
| `rundr-feature-walkthrough` | `WalkHost: ChangeHost + Effects + WalkReview + WalkSpeech + WalkDialogs + SettingsHost + DialogHost + DiagramHost + PopupHost` (6 methods): the window-level state (`walk`), the keyboard's rule (`view_is_free`), the Play divider (`set_walk_split`), the note field it shares with Review (`note_edit`). `WalkReview` (10): what Review shows for it (`show_step`, `open_in_review` and its kin, `change_step`, `open_summary`, `ask_the_agent`, `line_card`); `WalkSpeech` (2): the narration's voice (`speech_sync`, `voice`: AVSpeech stays in the window); `WalkDialogs` (4): the dialogs on the overlay stack; `WalkScenes` (1): the scenes' state |
| `rundr-feature-review` | `ReviewHost: ChangeHost + RequestFacts + ReviewRequests + ReviewAgents + ReviewDialogs + ReviewModes + Effects + Opener + SettingsHost + DialogHost + PopupHost` (12 methods): the window-level state and the map of Change views (`review`, `views_map`, `change_fresh_view`, `next_load`, `forget_chips`), the folders of spaces (`folder_for`), what floats over the view (`window_floats`), Open in (`open_in_menu`), the view's keys (`close_change`, `change_key`, `change_sequence`). `ReviewRequests` (3): reading and refreshing the request, the account's login; `ReviewAgents` (8): the agents a question reaches; `ReviewDialogs` (8): the preview of telling the agent, the review being sent; `ReviewModes` (5): what Review asks of the Walkthrough and the Overview; `ReviewScenes` (1): the scenes' state |
| `rundr-feature-spaces` | `SpacesHost` (5 methods): the model, the folders and folds `ui.json` keeps, saving them, and which spaces move with a space |
| `rundr-feature-ports` | `PortsHost: Effects + Opener + ShellHost` (5 methods): the state (`ports`, `ports_mut`), which terminals are worth looking at (`port_targets`: the space on screen, this computer's, with the core's pid), the pane that has the keyboard (`focused`), the worker whose answer draws a frame only on a change (`spawn_check`) |
| `rundr-feature-terminal-safety` | `SafetyHost: SettingsHost + DialogHost`: the state, the terminal of a slot, the keyboard, the two questions on the overlay stack (`Gate`) |
| `rundr-feature-side` | `SideHost` (8 methods: the region's own controls, each a verb the window turns into events of the machine) and, below it, `rundr_ui::window::Panels` (5: which panel is in front, whether the keyboard is in the region, how wide it is laid out, open and close a panel), which `FilesHost` extends and the Changes features reach through `ChangeHost::change_front`. The state is `Ui.side` (what `ui.json` keeps, per space) and `Rundr.side` (the divider's gesture, the held resizes); the hooks of a panel that comes in front or goes (`panel_shown`, `panel_hidden`, `panel_closed`) are the window's, in `app/src/side/mod.rs` |

What the three features that draw the Changes view share is declared once, below them, and implemented once in `app/src/hosts/change.rs`:

| Trait | Where | What it is (methods) |
|---|---|---|
| `ChangeHost` | `rundr-change::host` | the Change views and which is in front, where a space is (`place`: gone, here, remote), the window's facts as one value (`around`: scene run, active, selected space, sidebar width, tree width, the Play divider), the `ui.json` entry of a view, the mode and "remember where I am" (11) |
| `RequestFacts` | `rundr-change::request` | the request watcher's facts of a space as one value (`request`: the fetch, the details, the sidebar's line, the latest event, its trouble, given up, where it is, the repository's top) (1) |
| `Commands`, `Effects` | `rundr-ui::window` | run a command of the table (1: also `AutosHost`, `PageHost`); open a menu, start a thread, write `ui.json` and `settings.json` (4) |
| `Opener` | `rundr-kernel::host` | an address that may be opened goes to the system's opener (1) |

### How a host trait is kept small

A feature's dependence on the window is what its host traits declare, so each reads as one capability and is as short as the call sites need (the `hosts` guardrail below keeps the numbers from growing).

- **A fact is data**, not a method each: what the window says of itself is one value (`ChangeHost::around`), what the watcher has of a request is one value (`RequestFacts::request`), the Read layout's state is `WalkRead`, the voice is `Voice`. A fact that is computed and costs something (`window_floats`, `view_is_free`) stays a method.
- **What a feature asks the window to do is an effect**: a command (`Commands::run`), a menu, a thread, a save (`Effects`), the overlay stack's dialogs (`<Feature>Dialogs`), the agents (`ReviewAgents`), the other features' work (`ReviewModes`, `WalkReview`). One trait for each, named for the capability; no `fn call(what: Enum)`.
- **Scene plumbing is never in the runtime host**: `<Feature>Scenes` has the one method a scene asks (the feature's `register` needs it, nothing else does).
- **A method two features declare goes down** into `rundr-kernel`, `rundr-ui` or `rundr-change`, never sideways. What stays declared twice is what has a different shape (`FilesHost::ask_*` and `ReviewAgents::ask_*` name the same three methods: the shared trait names `Tx` and the engine's `Agent`, so it would make `rundr-ui` depend on the automation engine, which was not done).
- **The `arch` guardrail** lists the number of methods of every host trait in `scripts/guardrails/arch-hosts.txt`: it only shrinks, and a new trait has at most 20.

Still in `app/src`, and why:

- **The Changes view's composition** (`change/`, about 2.2 k lines of code and the window's own tests: opening, closing and leaving the view and its strip places, the load of a view and the sidebar's chips, `change_act` (the one `match` over the keys' acts, which asks the feature whose mode is shown), the mode switch, the card with its header and menu, the sub-bar's notices, the poll that calls each feature's, and the menus and toasts the model's views ask the window for (`host.rs`)). The window's own confirmation, prompt and keys-help dialogs are `views/dialogs.rs`, next to the overlay layer (`views/overlays.rs`) that draws them. The three modes are feature crates on the model (`crates/rundr-change`, `Change<V: Views>`; `ChangeView` in the app is `Change<change::views::Views>`, with one piece of view state for each feature): `crates/features/overview`, `walkthrough` and `review`, each with its host trait (`hosts/{overview,walkthrough,review}.rs`). A feature's methods on the window and on a view are blanket-implemented extension traits over its host (`rundr_feature_review::traits`), so a call site still reads `s.change_send_open(..)`; the host traits themselves are imported only where they are implemented, since two hosts share method names (`view`, `change_front`).
- **The scenes** of the Automations page, the Settings page and the Files pane's `files-remote-menu`, `files-help` and `files-link` need the window around them (the engine's store, the agents behind the terminals, the Settings page's models and voices); they are registered in `app/src/scenes.rs`.
- **The engine's client** (`automations.rs`: the store it watches, the toasts of what the engine did, the keyboard's presence, starting the engine; `automations/reach.rs`: a person's own send; `automations/cli.rs`: `rundr automation serve` and `engine …`; `automations/keep.rs`: the first-quit notice) — the engine itself is not the window's (`rundr-service`), **the clipboard and drop plumbing** (`paste.rs`: the clipboard's image, the drop's files, the remote put) and **the window's own sections of Settings** (`settings_page/`: Open in, Walkthrough models and voices, the tools, Automations) are the window's, behind the hosts above.

`node scripts/arch-facts.mjs` and `--state` measure what each reaches into.

## Testing

rundr follows OpenCode (Rune) here: its position is that the app is checked by running it headless and looking at it, and by guardrails, not by a pile of tests. A test earns its place when its failure means
**harm, loss or a silent wrong answer**, and for nothing else.

**What is tested.**

- *Harm and loss*: what the model may see and do (tools off, no keys, the prompt on stdin only, instructions never from the reviewed repository), what is sent to a forge and what a send does to the notes, what
  is written and where (nothing overwritten unasked, atomic writes, a store survives a corrupt or older file), what a script may do (the sandbox's limits), what is typed into a terminal and what is never typed,
  that the repository is only read, that a path, a ref or a model name cannot become an option, that untrusted text is inert, that no process outlives its owner and no test leaves a folder behind.
  Each is a test whose failure would be harm, loss or a silent wrong answer, and it is kept by name and by rule when the suite is trimmed.
- *Silent wrong answers*: pure logic with a rule (coverage and what counts as read, the diff and hunk ids, the walkthrough's validation, the forge readers, the caveat marks that say what a figure leaves out
  (`rundr_change::caveat` holds the words, `rundr_ui::caveat::mark` draws the mark: the figure and its mark come from one function)); a figure that is not the whole thing carries its mark.
- *State machines*: behaviour with phases is one `enum State`, one `enum Event` and one `step`; a table test meets every state with every event (`rundr_testkit::machine_table::check`).
- *Guardrails*: tokens only, the crate layers, file sizes, the commands/palette/keys/Settings tables, the scenes, the ratchets; and the contrast of every text role on every surface in all 47 themes, computed
  from the theme tokens (`scripts/guardrails/contrast.mjs`). Each has a self-test (`scripts/guardrails/selftest.sh`) that plants a violation and watches it fail.
- *One smoke test*: every registered scene and story, dark and light, drawn in process; a panic or an empty frame fails it (`app/src/stories/smoke_tests.rs`, in the `slow` tier).
- *One rule of motion*: an idle window draws no frames, and a terminal's grid changes size once per layout change (`app/tests/all/slow/idle.rs`; the GPU's frame statistics need a real process).

**What is checked by looking.** How the window looks and how a key journey feels: `scripts/look.sh <area>|--all|--changed` renders the scenes and stories of an area (the table in `app/src/scenes/areas.rs`),
dark and light, headless, into a folder under `/var/tmp`; `rundr --story NAME` draws a component alone. This is how a UI change is verified (`docs/development.md`, "Checking a change"). The risks that moved from tests to
looking are the ones the removed tests used to catch: a dialog that stops giving the keyboard back, a row that overflows, a theme with unreadable text (the contrast guardrail has that one), a key journey in the Changes view, Reduce Motion; `scripts/look.sh` on the area shows each.

**Poses.** The states that only exist under the pointer or the keyboard (hover, focus, pressed, a menu open with a row lit) are looked at and measured as poses: a scene plus a short script of input by element key, named `scene@label`,
declared **beside the scenes of its area**: a feature's in `crates/features/<feature>/src/poses.rs` (listed by its `register` with `r.poses_from(poses::POSES)`), the window's areas' in `crates/rundr-kernel/src/poses.rs` (`WINDOW`).
A pose belongs to the area of its scene; `rundr --list-area` lists it as `pose NAME`, `scripts/look.sh` and `scripts/census.sh` render and measure it like a scene (the census in lines of its own, `pose-…`, with `focus-unseen`). **A new
hover-revealed or focusable piece of the window gets a pose.** Poses are not tests: they are looked at (`scripts/look.sh <area>`) and counted (`scripts/census.sh <area>`).

**What is not added back.** A test of a position, a size, a colour, a count of pixels, a label, an order of rows, a string of the interface, a key journey through a spawned window, or a sweep over themes and
sizes. Those pinned incidental numbers (every design pass re-pinned them), cost most of a 13-minute suite and caught nothing a person looking would not. A new design rule goes
into a token, a guardrail or a story, not into a test of the window.

**How the suite runs.** `scripts/test.sh fast|full|gate` (and `perf`, below) build the developer build (`--features rundr/dev`: the fake core, the stress scenes and the measurement are in the tests' binary and not in a release one):

| Tier | What | Costs |
|---|---|---|
| `fast` | every unit test and every integration test that starts no `rundr` process and waits no second (`-- --skip slow::`) | under a minute on a warm tree |
| `full` | everything, `slow` included | a couple of minutes |
| `gate` | `full` once with a fresh `TMPDIR` and the leak check on the same run, the tripwire's log, the guardrails, their self-test, clippy (on its own target folder, at the same time) and the macOS check (`mac`: seventh part) | before a push |
| `mac` | `cargo check` of the whole workspace for macOS (`aarch64-apple-darwin`; `scripts/mac.sh`), the shipping build and then the developer build with every target, on its own target folder (`target/mac`). Possible from any host with no Apple SDK: `CARGO_FEATURE_PURE=1` (blake3 compiles no C), Zig for libghostty-vt and as the Mac's C compiler (`scripts/zig`, `scripts/zig-cc-mac`). A check is not a link or a run | cold about two minutes (Zig builds libghostty-vt once), warm seconds: a part of the gate |
| `perf` | the frame, startup and engine budgets (`scripts/perf.sh`): not a part of the gate (a release build, then about two minutes of measuring) | before a push that touches a view, a list or the start |

**No test starts a real agent or forge tool.** The fake core (`rundr_core::fake`) starts only a stub on `Options::path` (any name, `claude` too), a file in a folder the test owns, or one of a few system programs (`crates/rundr-core/src/fake/program.rs`: `sh` and `sleep`, found in `/usr/bin` and `/bin`, never on the caller's `PATH`), gives it a `PATH` of the stubs and those two folders and an environment without the agent and forge credentials (`ANTHROPIC_*`, `CLAUDE*`, `OPENAI_*`, `GH_*`, `GITHUB_*`, `GITLAB_*`, `GLAB_*`, `OMP_*`, `HC_*`, the XDG folders), and answers anything else `spawn_failed: … not found`; a test of what the window does with an agent records a terminal that runs `claude` (`Fake::add_terminal`) instead of starting one. `scripts/test.sh` (every tier), `scripts/look.sh` and `scripts/perf.sh` put a tripwire first on `PATH` (`scripts/tripwire.sh`: a `claude`, `omp`, `codex`, `opencode`, `gemini`, `aider`, `amp`, `cursor-agent`, `gh`, `glab` and `hc` that log their argv, folder and parent and exit 97) and fail with the log (`FAIL  tripwire`, "a test tried to start a real `claude`: …") when it is not empty. It sees a program started by name, so a test never names a real binary by path, and a test of a seam that would start one gets a stub on a `PATH` of its own (`rundr-explain`'s `fake_claude`, the service's `FAKE_CLAUDE`).

A test is `slow` when a module called `slow` is in its path: put a test that starts the real binary, a fake `claude` in a loop, or waits a second or more in a `slow` module (`app/tests/all/slow/`,
`stories::smoke_tests::slow`). Each crate has one integration-test binary (`tests/all/main.rs`, one module a file, so `cargo test <file>` still filters); a file of tests that changes the process's environment
while it runs is its own binary (`rundr-explain/tests/forge.rs` and three more, which hold a lock every test of theirs takes). A lib crate has `doctest = false`: documentation examples are text, not tests.
A model that ignores SIGTERM is killed after a grace of 3 s; tests set it to 200 ms (`generator::llm::set_kill_grace`, `RUNDR_EXPLAIN_KILL_GRACE_MS`).

## Performance

The window is held to a frame budget the way it is held to a layer rule: it is measured, the number is in a file, and a change that makes it worse fails. What is measured is the **CPU work of a frame**, not the GPU's.

**What is measured** (`crates/rundr-perf`; `scripts/perf.sh`):

- *A frame*: `rundr --scene NAME --measure` is rune's headless run with a hook after each frame (`App::on_frame_encoded`). For a stress scene (`perf-…`, `app/src/scenes/perf.rs`: 10 of them, from a 10,000-line diff to a
  200 by 60 terminal grid, 300 automations and 2,000 commands) the script gives input at every frame, or a drive changes the state at every frame, so every frame measured did work. The figures are the
  thread's CPU time (poll, view, commit, layout, text, paint, and the encode into an offscreen target) per frame, the first frame (cold) apart from the rest (warm: p50, p95, max), the phase each frame
  spent it in (rune's `frame-profile` clocks) and the allocations (a counting allocator). Not measured: the GPU, presenting, a real 120 Hz display, macOS.
- *The start*: `rundr --measure-startup` (headless, in real time, a fake core in the process, `RUNDR_HOME` required): the marks `state_read`, `first_view_built`, `first_frame_drawn`, `first_content_frame`,
  `connected`, `layout_applied`, `complete_ready`, `first_complete_frame`; the binary's size and the resident memory. `--connect-delay MS` makes the fake core slow, which is how a slow core is stood in for.
- *The engine*: `crates/rundr-service/examples/measure.rs` starts the engine (`rundr automation serve`'s host loop) on a fake core of the tests in its process with its production timings: the time to be up on
  the core with its workspaces, then its CPU and wakeups by thread over 10 s of nothing.

**Budgets** (`scripts/perf/budgets.json`). A frame: p95 under 4 ms and max under 8.3 ms of CPU (half of a 120 Hz frame, the rest being the GPU's and the compositor's). The start: the first frame in 150 ms, the
first complete frame in 400 ms. The engine: ready in 300 ms, idle under 0.2 % of a core and 1 wakeup a second. **A budget is a ratio** to a calibration loop the same process runs (a fixed piece of
frame-like work: allocations, strings, a tree walk, a sort), so a slower or busier machine moves the figure and the loop together; the milliseconds are the report. **A scene is run 5 times** (`--runs`, `--per-frame`: one record
for each frame) and **a frame costs the second lowest of its 5 runs**: the script is the same, so frame k is the same work in each, a preemption, a cold cache or a stepped clock only add time, and one run that came cheap (a first frame that skipped something) must not decide a scene's max. The p50, p95 and max
are those of the frames so made, over the lowest calibration of the runs (`scripts/perf/report.mjs`). Twenty passes of the gate on a quiet machine moved every scene's p95 and max by under 2 % (the lowest of each
run's own figures, which this replaced, moved them by up to 9 %: the calibration loop's own jitter and one preempted frame). The table's `margin` is how far the nearer of p95 and max is from its limit. A scene that cannot
meet the target has a **ceiling** in the file with its reason: a ratchet that `--update` only lowers, and that is dropped when the scene meets the target. `scripts/perf/budgets.json` lists the scenes that have one now.

**How to run it.** `scripts/test.sh perf` (the same as `scripts/perf.sh`; `--no-build`, `--runs N`, `--out DIR`, one scene by name, `--startup-only`; `--update` lowers a budget, never raises one). It builds
`--release` (about 30 s warm, 3 minutes cold), measures every stress scene in its own process with a temporary `RUNDR_HOME` and `TMPDIR`, no sound, no notification and no window, and prints a table. It takes about three
minutes, which is too long for the gate: it is its own command, run before a push that touches a view, a list or the start. **Where a measurement writes:** every measuring mode (`--measure`, `--measure-startup`, the engine's `crates/rundr-service/examples/measure.rs`) takes `--measure-out FILE`, is refused without it, and writes its JSON there (whole, through `FILE.part`) and nowhere else: nothing goes to the system's temp folder, a stress scene's script is written beside the file (`FILE.script`), and the engine's store goes in `RUNDR_HOME`. `scripts/perf.sh` keeps everything it makes (the tripwire, each run's home and `TMPDIR`) in one work folder under `/var/tmp`, with the JSON in its `--out` folder (a new `/var/tmp/rundr-perf.*` when none is given); on exit, INT or TERM it stops the measuring processes by the pids they recorded, removes the work folder and a folder it made itself (a folder given with `--out` is kept, with no half-written file in it), and a normal run ends with `ok    tmp-clean`, which fails when a recorded path or a file named for a recorded pid is left. To look at one frame's cost in a debug build or a real window, **Developer: frame times**
(the palette; `RUNDR_DEVELOPER=1` in a release build) draws the last second of frames as a graph with p50, p95 and max against the budget, how many built the view again and what animated. It asks for
no frame of its own.

**What not to do in view code** (each of these was found by the numbers):

- *Do not build what is not on the screen.* A list that can grow past a screenful is a `virtual_rows` list (the palette, the Automations list, the Overview's threads, checks and commits; a keyed row each, an
  estimated height), not a column of everything. The palette's 2,000 rows cost 46 ms a frame before; 3.5 ms now. The Overview's 400 threads were 7 elements and 58 allocations a row built and laid out at every
  frame the page changed (4.7 ms at p95, 26,500 allocations); they are 41 to 69 rows now (2.3 ms, 5,400). A rule between the rows of such a list is the row's own top border (`ruled`), not an element of its own:
  a virtual list holds no other children, and a border on the row is one element less in the layout.
- *A `memo` of a row names everything the row shows in its version*, the palette among it (`std::ptr::from_ref(p)`: a theme or an accent that changes while the window's appearance does not is a new `Pal`, and a row
  kept from before the change would be drawn in the old one) and the minutes since a time it shows; what it reads from the window at build time (the cursor) joins it. A handler in a kept row sees what it captured:
  it holds the row's place and the space's id, never a reference.
- *Do not rank, sort, parse or format what has not changed.* Cache it where it is made, by a key of what it came from (the palette's rows and fuzzysort targets, the Automations history). A view may run on
  every frame the window draws; a cache keyed by the data makes that cheap (the Overview's thread order is kept with the list it is the order of, `Threads::listed`; the checks are an index into the request's, not
  a copy of each).
- *No socket, process or disk on the UI thread, and none in a view.* What a view build, a key or pointer handler and a poll tick run never waits for the automation engine, herdr-core, a process or the
  disk, except where `scripts/guardrails/no-blocking-ui-seams.txt` says why that one site is bounded (`scripts/guardrails.sh no-blocking-ui`: a new site fails, the list only shrinks). The engine is a
  **worker's**: its files are looked at on a thread of their own (`rundr_automations::client::Look`, once a second, posted back only when something changed, and the copy of the store the views read is
  built there, histories included), and every command is sent by a worker and **answered as an event** (`crates/features/automations-ui/src/calls.rs`: the control is disabled the moment it is
  pressed, shows the busy glyph after the loading delay, and its row says why with "Try again" when the engine refuses or does not answer in two seconds). The Automations history was read and
  parsed from its files at every frame of its page, then cached by the files' signatures, and is now read with the rest of the copy. What the UI thread still does is the seam list.
  **herdr-core joins the engine in "never on the UI thread"**: every call to it is a worker's. Starting a terminal (a new space, tab or split, an agent, a worktree's first terminal) puts a **placeholder pane** in the window in the frame the key was pressed and asks the core on the `rundr-start` worker (`rundr_core::start`, `app/src/starts/`); the answer returns as an event, and the pane becomes the terminal in the same card, in the same place (instant, as every change of the window's content is). A pane that has waited 2 s says "Still starting…" with Cancel; the core's own 10 s is the outer bound, and past it the pane says why, with "Try again" and "Close". A closed tab or pane is gone at once and its `terminal.kill` goes on a worker (a kill the core refuses is a toast, and the terminal, still running, comes back in its tab by the adoption of terminals by their labels). Quitting writes what is the window's (the saved window, the view, `ui.json`, the notes) on the UI thread and leaves the last layout write and the notice that stops an engine this window started to threads of the exiting process that it waits for at most one second (`rundr_core::goodbye`).
- *Do not clone the model to draw it.* A view takes `&Rundr` and borrows; a structure built for many rows is an `Rc` made once (`Rc<Vec<Group>>`), not a `Vec` copied for each.
- *A timer is a cost.* An idle window draws no frames and wakes once a second. A new timer names its period and its reason in the table under "Timers", and a `wake_after` that repeats while nothing happens is a bug.
- *A loading indicator is a machine* (`rundr_ui::loading`: hidden, waiting, holding), not a boolean: it shows only after 0.25 s and, once it shows, stays for 0.3 s, so a result that lands just after it appeared
  does not make it flash. Use `loading::held(key, working)` where a spinner or skeleton is drawn.

**Timers** (what wakes an idle window or its helpers):

| Period | What | Why |
|---|---|---|
| 1 s | `sync.rs` `POLL`, on the UI thread | settings.json and keys.json (a stat each), space colours, requests, a worker's look at the engine's files (`Client::look_if_due`: stats and reads there, posted back only on a change), the records' look likewise, the agents' ages (every 30 s), the activity feed; the one timer of an idle window |
| 2.5 s | the machine poll's worker, posting to the UI | what other machines' layouts say; a failed one is retried |
| 1 s | the reconnect loop, only after the core is lost | the core coming back |
| 1 s | `folders.rs` repository stamp, on a worker | the branch and state of a folder a terminal is in |
| 20 s | the automations `PRESENT_EVERY`, on a worker | the engine's lease |
| 90 s, 300 s, 30 min | the forge watcher of `rundr-change` | the merge request of a space (back-off) |
| 2 s | the ports' poll (`rundr_feature_ports`), on a worker, only while the window is shown and only for the terminals of the space on screen | the ports a terminal's programs listen on |
| 2 s | the Files pane's `POLL`, only while a Files pane is open | an open file changed on disk |
| 100 ms | a Walkthrough being generated, only then | its progress |
| 30 s | dictation, only while dictating | the Hex app's answer |
| 0.3 s once | `boot::MARK_AFTER` and `LOADING_HOLD`, one wake each, only when due | the `Connecting…` mark, a held loading indicator |

The core's event stream wakes the window on change only. The engine, idle, has no timer under 20 s: 0 CPU and 0 wakeups in 10 s measured.

**The window is there at once** (`rundr_core::boot`, `app/src/boot/mod.rs`; `docs/design-system.md`, "Boot"). The window saves a small snapshot of what it showed (`boot.json` in rundr's own folder, mode 0600, versioned,
local machine's spaces, tabs, panes' titles and each terminal's title, status word, program and folder; **no terminal contents**) when it changes (at most every 5 s) and when it closes, and draws it in the first frame of
the next launch, not yet live, until the core's layout arrives and replaces it in one frame. A snapshot of another version or one that does not read is ignored, and the first launch shows the card that says it is
connecting. While it is not live the window attaches no terminal and writes nothing to the core or the disk, a key is dropped (never held and typed into whichever terminal has the keyboard when the core
answers) and says so in the titlebar, and only the window's own commands (`app.*`, the sidebar toggle) run. The measurements are in the table of `scripts/perf.sh`: the first content frame is the preview's, in
the 30s of ms, whatever the core's time to connect.
