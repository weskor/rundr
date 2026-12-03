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

`app/src/machine_table.rs` (test code) is the helper: a `Spec` lists the representative states and events with labels, two exhaustive `match`es (`state_variant`, `event_variant`) and
the list of variant names, and a table of `state × event → outcome` (`"ignored"` or `"<After> [Effects]"`, or `machine_table::matrix` to write one line per state). `check` fails when

- a state or event variant has no representative (adding a variant without deciding what it does fails to compile or to match),
- a pair has no row, an extra row, or a duplicate,
- an outcome differs from what `step` does. A pair that does nothing is written `ignored`, on purpose.

### The machines

| Module | Behaviour | Driver |
|---|---|---|
| `app/src/nav.rs` | back and forward history (`Nav`) | `nav.rs` |
| `app/src/drag/machine.rs` | dragging a tab or a pane | `drag/mod.rs` |
| `app/src/toolbox/tips.rs` | the tips' pacing (`Phase`) | `toolbox/tips.rs` |
| `app/src/toolbox/dictation/machine.rs` | dictation (`Phase`) | `toolbox/dictation/mod.rs` |
| `app/src/narrow/machine.rs` | the narrow window and its sidebar drawer | `narrow.rs`, `dispatch.rs` |
| `app/src/settings_page/recorder.rs` | the shortcut recorder and the line under its row | `settings_page/shortcuts.rs` |
| `app/src/settings_page/lit.rs` | the wash behind a revealed Settings row | `settings_page/reveal.rs` |
| `app/src/settings_page/scroll.rs` | the scroll the Settings page owes a row | `settings_page/reveal.rs` |
| `app/src/change/notices/popover.rs` | the Changes view's notices popover | `change/notices.rs` |
| `app/src/change/refresh/drift.rs` | a view's pinned range against the repository's: a look, a refresh | `change/refresh.rs` |
| `app/src/machine_add/target.rs` | one machine being added (one instance per target) | `machine_add.rs` |
| `app/src/files/pass.rs` | when the Files pane looks at the disk again | `files/fresh.rs` |
| `app/src/requests/phase.rs` | how a space's request polls are going: back-off, given up after 8 hard failures | `requests.rs` |
| `app/src/overlay/machine.rs` | the window's overlays: what is open, in what order, where the keyboard goes when each closes (the opener, the view's root when it is gone, nothing for a close that did the work) | `overlay/mod.rs` |
| `app/src/change/generate/machine.rs` | making a walkthrough (one per view): idle, starting, running (and stopping), and what a run left: a summary, a kept walkthrough, a failed model CLI; a second run is refused, a kept walkthrough needs one to keep | `change/generate.rs` |
| `app/src/change/plan/machine.rs` | which model a walkthrough run will use, found before the run: idle, loading, redo, found, stale, looking again (one look at a time per settings; an answer for an older look is dropped) | `change/plan.rs` |
| `app/src/change/uncommitted/look.rs` | the look at the working tree: idle, or looking for one load of the range (a look for a load a refresh replaced is let go of) | `change/uncommitted.rs` |
| `app/src/change/uncommitted/fresh.rs` | whether the uncommitted changes a view shows are the disk's: fresh (at a fingerprint), behind (a reload is wanted, and waits while a composer is open), reloading | `change/uncommitted.rs` |
| `crates/rundr-automations/src/timer.rs` | an automation's timer: due, late, retry, expired | `engine/route.rs` |
| `crates/rundr-automations/src/run.rs` | one run of an automation: prepare, deliver or shell, commit | `engine/route.rs` |
| `crates/rundr-automations/src/deliver.rs` | a workspace's delivery, an automation's (one a minute, quiet while you type, join, wait, check the agent's report and screen, type, confirm, press Enter, start an agent) and a person's own send (`Dest::Explicit`: the same checks, then type or ask what to do: copy, type anyway, cancel) (`gate.rs`: what differs between the two, as data, and the words of each refusal; `screen.rs`: the pattern table and input lines; `report.rs`: when a status is good enough; `why.rs`: the same judgement printed, `rundr automation why`; all pure) | `engine/route.rs`, `app/src/requests/send.rs` |
| `crates/rundr-automations/src/sources/agent.rs` | an agent's events: stopped, needs input, idle for minutes | `engine/route.rs` |
| `crates/rundr-automations/src/sources/git.rs` | a checkout's git events: target moved, behind, tree dirty or clean | `engine/route.rs` |
| `app/src/autopage/mode.rs` | what the Automations page is doing: browsing, editing, asking to discard, delete, run now, show an output, forget a workspace, resume one that presses Enter | `autopage/actions.rs` |
| `app/src/autopage/mark.rs` | the mark an automation leaves on a terminal: a typed line that waits, a sent one; cleared when the person submits or clears the line | `automations.rs`, `autopage/actions.rs` |
| `crates/rundr-ui/src/tab_preview.rs` | a tab's hover card: waiting for the pointer to rest on the tab, shown, a streak (the next tab's card comes at once) after the pointer leaves, kept away until the pointer returns after a key or a press | `views/tab_preview.rs` |

### Guardrail

`scripts/guardrails.sh machines` keeps this list honest: each module in `scripts/guardrails/machines.txt` must export `State` (or `Phase`, `Nav`), `Event` and `step` and have its
`every_state_meets_every_event` test; a file with an `enum Event` and a `fn step` that is not listed fails. The bool fields in a phase's name that are left in `app/src` (the behaviours that
are not machines yet) are a ratchet in `scripts/guardrails/machines-flags.txt`: a new one fails, a conversion lowers the number.

### Adding a machine

1. Write down the states a person could see and what is valid in each. If two flags are never both true, they are one enum.
2. `module.rs`: `State`, `Event`, `Effect`, `step`. Every arm is explicit; the `_ =>` arm is for `ignored` pairs and the table says so.
3. `module_tests.rs`: `every_state_meets_every_event` first, then a test for each bug the old flags allowed.
4. The driver: replace each flag read with a read of the state, each flag write with an event.
5. List it in `scripts/guardrails/machines.txt` and in the table above; `scripts/guardrails.sh machines --update` lowers the flag ratchet.

## Crate map

The workspace is layered the way OpenCode (Rune) is (`AGENTS.md`, "Layout"; `ARCHITECTURE.md`; `scripts/arch-check.sh`): features are crates with **no dependency on each other**, they talk to the window through small
non-generic `&mut dyn <Feature>Host` traits, every feature may use the foundation under it, and the app crate is the wiring. The rules are `scripts/guardrails.sh arch`'s (`scripts/guardrails/arch-layers.txt` is the table
it reads, with `cargo metadata`).

| Layer | Crate | What it is | Depends on |
|---|---|---|---|
| vendor | `opencode-ui`, `opencode-code-view`, `opencode-kit` (`vendor/opencode/`) | OpenCode (Rune)'s design system, viewer and two kit modules, vendored with patches | rune |
| domain | `rundr-core`, `rundr-term`, `rundr-explain` | the herdr-core client, the layout model, pane geometry (`rundr_core::geometry`: the neighbour in a direction, where a drag would land, how a seam resizes two siblings) and the git runner (`rundr_core::git`: the one place `git` is started, with a deadline); the terminal grid and renderer; the walkthrough model, generator, store and coverage. No window | std, rune (term only) |
| engine | `rundr-automations` | the automation engine | domain |
| kernel | `rundr-kernel` | what a feature may count on from the window with no UI: `Command` descriptors, the `Registry` a feature lists its commands and palette entries in, the host traits every feature host extends (`Background`, `ShellHost`). No dependencies | none |
| ui | `rundr-ui` | what every feature draws with: the theme (`theme`: the kit and `Pal` of the theme in force), the tokens (`tokens`: the colours, borders, elevation, radii, spacing, type and motion every value of a design is, named as OpenCode names them; a guardrail keeps a literal out of the views), the card every surface is (`card`), a pane's 24 pt header and the seam between cards with its resize pill (`pane`), skeleton rows for a list that loads (`skeleton`), the scroller (`scrolls`), the progress row (`progress_row`), keycaps, elevation, modal and presence transitions, tooltips and the busy ring (`widgets`), the 28 pt buttons (`buttons`), the one 28 pt row of the sidebars and its marks (`rows`: `Row`, `Mark`, `Head`, the sliding selection), the tab hover card (`tab_preview` the machine, `preview` the card), the empty-window card (`empty`), the dialog presets generic over the window's state (`dialog`: `Spec`, `layer`, `cancel`, `primary`, `DialogHost`) and the fuzzy match (`fuzzy`). No window state, no settings, no terminal | rune, rune-kit, rune-theme-opencode, opencode-ui |
| feature | `crates/features/<id>` (`rundr-feature-<id>`): today `open-in` and `worktree` | one feature each: its state, its views, its host trait, its `register` | kernel, ui, domain, vendor |
| app | `rundr` (`app/`) | the window (`main.rs`, `views/`), the state root (`state.rs`, `Rundr`), the command table's `match` (`dispatch.rs`), the scene and story registries, and the host impls (`hosts.rs`, `hosts/<feature>.rs`) | everything |
| testkit | `rundr-testkit` | test helpers (the scratch-folder guard `tmp::Tmp`): a dev-dependency only | tempfile, libc |

```mermaid
graph TD
  app[rundr: window, state root, command table, scene and story registries, hosts] --> openin[features/open-in] & worktree[features/worktree]
  app --> ui[rundr-ui] & kernel[rundr-kernel] & engine[rundr-automations] & domain[rundr-core, rundr-term, rundr-explain]
  openin & worktree --> ui & kernel & domain
  ui --> vendor[opencode-ui, opencode-kit, opencode-code-view]
  engine --> domain
```

### Rules (all checked by `scripts/guardrails.sh arch`, with a self-test for each)

1. A crate depends only on a lower layer (normal and build dependencies). No cycle.
2. **No feature depends on another feature**, transitively, of any kind of dependency (a dev-dependency too). Features share the foundation and ask the window for each other's work through their host trait (`FilesHost::open_in_editor`, never `use rundr_feature_open_in`).
3. No crate but `rundr` depends on `rundr`; a feature never does.
4. `#![forbid(unsafe_code)]` at the root of every kernel, ui and feature crate (a crate that cannot says why in `arch-exceptions.txt`, `unsafe:<crate> | 1 | reason`). The testkit is the only crate with `unsafe` (a signal handler).
5. Three numbers only shrink (`arch-exceptions.txt`): `.rs` files directly in `app/src` (the root), the lines of `app/src`, and the fields of `struct Rundr`. A move into a crate lowers them.
6. `theme-tokens` (no colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`), `tokens` (no border, radius, shadow, duration or hex literal chosen at a call site outside `crates/rundr-ui/src/tokens/`: the one module every value of a design is), `no-direct-spawn`, `dialog-size` and `file-size` look at `crates/features/` as they do at `app/src/`; `tables-check` reads each feature's `register`.

### How a feature is built

- **State** is a plain struct the crate owns; the app holds it as one field of `Rundr` and hands out `&mut` through the host trait. Nothing in the crate names `Rundr`.
- **The Host trait** is `pub trait <Feature>Host: ShellHost` with the few methods the feature cannot know, each there for a call site (`open_in_settings`, `open_in_pane`). Entry points take `&dyn …Host` / `&mut dyn …Host` (rune's handlers are `Fn(&mut S)` on the window's state type, so a view builder is the one place that
  is generic: `fn view<H: …Host + 'static>(s: &H, …) -> El`, closures `|s: &mut H, tx| …`; a handler that reads no state is `on_layout_any` / `on_press_tx_any`).
- **What the window gives every feature** (`ShellHost`): `toast`, `seam` and `seams_allowed` (the `RUNDR_TEST_*` seams are read by the window: `cfg!(test)` of a feature crate says nothing about the window's tests), and `Background::background` (work off the UI thread, then draw again).
- **Registration**: `pub fn register(r: &mut Registry)` lists the feature's commands (`r.command(cmd("name", ARGS, "about"))`) and palette entries (`r.palette("Title", "action", Some("the action it follows"))`; the palette keeps its order). The app calls it once (`hosts::registry`); `commands::all()` is the app's table and every feature's,
  `commands::palette_entries()` places the registered entries. Scenes and stories need the window's state, so a feature's scenes stay in the app (`app/src/hosts/worktree_scene.rs`, listed in `scenes.rs`) until a `SceneHost` exists.
- **Tests** move with the crate (a window test, one that draws a scene or starts `Rundr`, stays in the app and says so). A crate's tests make folders with `rundr_testkit::tmp::Tmp`.
- **Mount points**: the app keeps the paths its code already names by mounting a crate or module at its root (`use rundr_ui::{progress_row, scrolls, theme}; use rundr_core::git; use rundr_feature_open_in as open_in;` in `main.rs`), `views` re-exports the widgets, `change::next` the dialog presets (`pub use rundr_ui::dialog;`) and the buttons (`frame`); the places where the window needs more
  than the feature knows (`hosts/open_in.rs`: where a menu is opened from, the Changes view's own rows; `hosts/worktree.rs`: the overlay stack, the model of spaces, `space.new`) are in the app, as thin `impl <Feature>Host for Rundr` and the verbs (`Rundr::open_worktree`) the command table, the menus, the scenes and the tests call.

### What is a crate and what is not (yet)

| Crate | Host trait methods (each for a call site) |
|---|---|
| `rundr-feature-open-in` | `OpenInHost: ShellHost`: `open_in_settings() -> (&str, &str)` (the `open_in` and `open_in_custom` settings: `menu::state`, `menu::run`), `open_in_pane(&InPane, tx) -> Result<(), String>` (the "Open in rundr" row: `menu::pick` asks the Files pane) |
| `rundr-feature-worktree` | `WorktreeHost: ShellHost + DialogHost`: `worktree()` / `worktree_mut()` (the state the window owns), `worktree_is_open()` (`dialog::read` drops an answer for a closed dialog), `worktree_overlay_open()` / `_cancel()` / `_finish()` (the overlay stack: `dialog::open`, `close`, `made`), `worktree_folder_of(space) -> Result<String, String>` (`dialog::open`: the model of spaces, a space on another machine is refused), `worktree_work(name, work)` (`dialog::open` reads the repository and `dialog::create` runs git off the UI thread; what they return runs on it), `worktree_open_space(folder, tx)` (`dialog::made`: `space.new`), `worktree_folder_info(terminal, info)` (`dialog::made`: the sidebar nests the new space at once). `DialogHost`: `dialog_scroll()`, `window_size()`, `dismiss_top()` |

Still in `app/src`, in the order they come out (each is blocked on what is named): the Files pane (`files/`; needs `change::next::*`'s menu and toast pieces, `FilesUi` of `ui.json`, and `Settings`), the toolbox's four tools (`toolbox/`; one crate each),
the Automations page (`autopage/`, `automations/`; needs the merge-request/agent send, `requests/`, behind a host method), the Settings page (`settings_page/`; needs `Settings` in the kernel: every feature reads it), the Changes view (`change/`, 55 k lines; last, as a whole or not at all). `node scripts/arch-facts.mjs` and `--state` measure what each reaches into.

## Testing

rundr follows OpenCode (Rune) here: its position is that the app is checked by running it headless and looking at it, and by guardrails, not by a pile of tests. A test earns its place when its failure means
**harm, loss or a silent wrong answer**, and for nothing else.

**What is tested.**

- *Harm and loss*: what the model may see and do (tools off, no keys, the prompt on stdin only, instructions never from the reviewed repository), what is sent to a forge and what a send does to the notes, what
  is written and where (nothing overwritten unasked, atomic writes, a store survives a corrupt or older file), what a script may do (the sandbox's limits), what is typed into a terminal and what is never typed,
  that the repository is only read, that a path, a ref or a model name cannot become an option, that untrusted text is inert, that no process outlives its owner and no test leaves a folder behind.
  Each is a test whose failure would be harm, loss or a silent wrong answer, and it is kept by name and by rule when the suite is trimmed.
- *Silent wrong answers*: pure logic with a rule (coverage and what counts as read, the diff and hunk ids, the walkthrough's validation, the forge readers, the caveat marks that say what a figure leaves out
  (`change/caveat.rs`: the figure and its mark come from one function)); a figure that is not the whole thing carries its mark.
- *State machines*: behaviour with phases is one `enum State`, one `enum Event` and one `step`; a table test meets every state with every event (`machine_table::check`).
- *Guardrails*: tokens only, the crate layers, file sizes, the commands/palette/keys/Settings tables, the scenes, the ratchets; and the contrast of every text role on every surface in all 47 themes, computed
  from the theme tokens (`scripts/guardrails/contrast.mjs`). Each has a self-test (`scripts/guardrails/selftest.sh`) that plants a violation and watches it fail.
- *One smoke test*: every registered scene and story, dark and light, drawn in process; a panic or an empty frame fails it (`app/src/stories/smoke_tests.rs`, in the `slow` tier).
- *One rule of motion*: an idle window draws no frames, and a terminal's grid changes size once per layout change (`app/tests/all/slow/idle.rs`; the GPU's frame statistics need a real process).

**What is checked by looking.** How the window looks and how a key journey feels: `scripts/look.sh <area>|--all|--changed` renders the scenes and stories of an area (the table in `app/src/scenes/areas.rs`),
dark and light, headless, into a folder under `/var/tmp`; `rundr --story NAME` draws a component alone. This is how a UI change is verified (README, "Checking a change"). The risks that moved from tests to
looking are the ones the removed tests used to catch: a dialog that stops giving the keyboard back, a row that overflows, a theme with unreadable text (the contrast guardrail has that one), a key journey in the Changes view, Reduce Motion; `scripts/look.sh` on the area shows each.

**What is not added back.** A test of a position, a size, a colour, a count of pixels, a label, an order of rows, a string of the interface, a key journey through a spawned window, or a sweep over themes and
sizes. Those pinned incidental numbers (every design pass re-pinned them), cost most of a 13-minute suite and caught nothing a person looking would not. A new design rule goes
into a token, a guardrail or a story, not into a test of the window.

**How the suite runs.** `scripts/test.sh fast|full|gate`:

| Tier | What | Costs |
|---|---|---|
| `fast` | every unit test and every integration test that starts no `rundr` process and waits no second (`-- --skip slow::`) | under a minute on a warm tree |
| `full` | everything, `slow` included | a couple of minutes |
| `gate` | `full` once with a fresh `TMPDIR` and the leak check on the same run, the guardrails, their self-test and clippy (on its own target folder, at the same time) | before a push |

A test is `slow` when a module called `slow` is in its path: put a test that starts the real binary, a fake `claude` in a loop, or waits a second or more in a `slow` module (`app/tests/all/slow/`,
`stories::smoke_tests::slow`). Each crate has one integration-test binary (`tests/all/main.rs`, one module a file, so `cargo test <file>` still filters); a file of tests that changes the process's environment
while it runs is its own binary (`rundr-explain/tests/forge.rs` and three more, which hold a lock every test of theirs takes). A lib crate has `doctest = false`: documentation examples are text, not tests.
A model that ignores SIGTERM is killed after a grace of 3 s; tests set it to 200 ms (`generator::llm::set_kill_grace`, `RUNDR_EXPLAIN_KILL_GRACE_MS`).
