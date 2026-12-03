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
| `app/src/nav.rs` | back and forward history (`Nav`) | `nav.rs` |
| `app/src/drag/machine.rs` | dragging a tab or a pane | `drag/mod.rs` |
| `crates/features/tips/src/lib.rs` | the tips' pacing (`Phase`, `History`) | `lib.rs` |
| `crates/features/dictation/src/machine.rs` | dictation (`Phase`) | `lib.rs` |
| `app/src/narrow/machine.rs` | the narrow window and its sidebar drawer | `narrow.rs`, `dispatch.rs` |
| `crates/features/settings/src/recorder.rs` | the shortcut recorder and the line under its row | `shortcuts.rs` |
| `crates/features/settings/src/lit.rs` | the wash behind a revealed Settings row | `reveal.rs` |
| `crates/features/settings/src/scroll.rs` | the scroll the Settings page owes a row | `reveal.rs` |
| `crates/rundr-change/src/notices/popover.rs` | the Changes view's notices popover | `app/src/change/notices.rs` |
| `crates/rundr-change/src/refresh/drift.rs` | a view's pinned range against the repository's: a look, a refresh | `crates/features/review/src/refresh.rs` |
| `app/src/machine_add/target.rs` | one machine being added (one instance per target) | `machine_add.rs` |
| `crates/features/files/src/pass.rs` | when the Files pane looks at the disk again | `fresh.rs` |
| `app/src/requests/phase.rs` | how a space's request polls are going: back-off, given up after 8 hard failures | `requests.rs` |
| `app/src/overlay/machine.rs` | the window's overlays: what is open, in what order, where the keyboard goes when each closes (the opener, the view's root when it is gone, nothing for a close that did the work) | `overlay/mod.rs` |
| `crates/rundr-change/src/generate/machine.rs` | making a walkthrough (one per view): idle, starting, running (and stopping), and what a run left: a summary, a kept walkthrough, a failed model CLI; a second run is refused, a kept walkthrough needs one to keep | `crates/features/walkthrough/src/generate.rs` |
| `crates/rundr-change/src/plan/machine.rs` | which model a walkthrough run will use, found before the run: idle, loading, redo, found, stale, looking again (one look at a time per settings; an answer for an older look is dropped) | `crates/features/walkthrough/src/plan.rs` |
| `crates/rundr-change/src/uncommitted/look.rs` | the look at the working tree: idle, or looking for one load of the range (a look for a load a refresh replaced is let go of) | `crates/features/review/src/uncommitted.rs` |
| `crates/rundr-change/src/uncommitted/fresh.rs` | whether the uncommitted changes a view shows are the disk's: fresh (at a fingerprint), behind (a reload is wanted, and waits while a composer is open), reloading | `crates/features/review/src/uncommitted.rs` |
| `crates/rundr-automations/src/timer.rs` | an automation's timer: due, late, retry, expired | `engine/route.rs` |
| `crates/rundr-automations/src/run.rs` | one run of an automation: prepare, deliver or shell, commit | `engine/route.rs` |
| `crates/rundr-automations/src/deliver.rs` | an automation's delivery (one a minute, join, wait, check the core's record and the screen guard, one `terminal.send` (`if: idle` for an agent that says `idle`, none for one that says `done`, whose answer is checked), start a fresh agent from a template or its command, follow it) (`gate.rs`: the reasons a message waits, as data, and the words of each; `screen.rs`: the one screen guard; `report.rs`: when a status is good enough (`idle` or `done`); `why.rs`: the same judgement printed, `rundr automation why`; all pure) | `engine/route.rs` |
| `crates/rundr-automations/src/held.rs` | a message held for the person (wait mode): held, editing, sending, sent, discarded, expired, failed | `engine/holds.rs`, `app/src/automations/held.rs` |
| `crates/rundr-automations/src/explicit.rs` | a person's own send (ask, notes, Rewind, Deliver now): one `terminal.send` without `if` or `force`, confirmed first where the core has no status, refused where the program asks something | `app/src/requests/send.rs` |
| `crates/rundr-automations/src/sources/agent.rs` | an agent's events: stopped, needs input, idle for minutes | `engine/route.rs` |
| `crates/rundr-automations/src/sources/git.rs` | a checkout's git events: target moved, behind, tree dirty or clean | `engine/route.rs` |
| `crates/features/automations-ui/src/mode.rs` | what the Automations page is doing: browsing, editing, asking to discard, delete, run now, show an output, forget a workspace, resume one that presses Enter | `crates/features/automations-ui/src/actions.rs` |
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
| vendor | `opencode-ui`, `opencode-code-view`, `opencode-kit` (`vendor/opencode/`) | OpenCode (Rune)'s design system, viewer and two kit modules, vendored with patches | rune |
| domain | `rundr-core`, `rundr-term`, `rundr-explain` | the herdr-core client, the layout model, pane geometry (`rundr_core::geometry`: the neighbour in a direction, where a drag would land, how a seam resizes two siblings) and the git runner (`rundr_core::git`: the one place `git` is started, with a deadline); the terminal grid and renderer; the walkthrough model, generator, store and coverage. No window | std, rune (term only) |
| engine | `rundr-automations` | the automation engine | domain |
| kernel | `rundr-kernel` | what a feature may count on from the window with no UI: `Command` descriptors, the `Registry<H, S>` a feature lists its commands, palette entries, scenes, stories and `look.sh` area in, `Area`, the host traits every feature host extends (`Background`, `ShellHost`, `SceneHost`, `Opener`) and the clock (`clock`). No UI | rundr-core, serde_json |
| ui | `rundr-ui` | what every feature draws with: the theme (`theme`: the kit and `Pal` of the theme in force), the tokens (`tokens`: the colours, borders, elevation, radii, spacing, type and motion every value of a design is, named as OpenCode names them; a guardrail keeps a literal out of the views), the card every surface is (`card`), a pane's 24 pt header and the seam between cards with its resize pill (`pane`), skeleton rows for a list that loads (`skeleton`), the scroller (`scrolls`), the progress row (`progress_row`), keycaps, elevation, modal and presence transitions, tooltips and the busy ring (`widgets`), what a feature asks the window to start or keep (`window`: `Commands`, `Effects`), the 28 pt buttons (`buttons`), the one 28 pt row of the sidebars and its marks (`rows`: `Row`, `Mark`, `Head`, the sliding selection), the tab hover card (`tab_preview` the machine, `preview` the card), the empty-window card (`empty`), the dialog presets generic over the window's state (`dialog`: `Spec`, `layer`, `cancel`, `primary`, `field_box`, `DialogHost`), the fuzzy match (`fuzzy`), the stories (`story`: `Story<H>`, `Ctx<H>`, the registry a feature lists them in), the posts a thread hands back (`post`), the icons (`icons`), the quick-open list (`quick_open`), the pane layout (`layout`), the menu rows (`menu`), the empty states (`empty`) and the diagram views (`mermaid`, `mermaid_view`). No window state, no settings, no terminal | rune, rune-kit, rune-theme-opencode, opencode-ui |
| settings | `rundr-settings` | what every feature may read of the person's choices: the typed `settings.json` (`Settings`), rundr's own folder and the files in it (`file`, `home_dir`, `write_atomic`), the keymap (`keys`) with its sequences (`seq`) and the Changes grammar (`grammar`), the notification kinds (`alerts`), the rows a settings-like page is made of (`rows`) and `SettingsHost`, the host trait that gives a feature its settings | kernel, ui, domain |
| model | `rundr-change` | the Changes view's model, headless (it draws and starts nothing; the one item of `rune` it names is `Tx`, in the signatures of `host::ChangeHost`): `Change` (what a change is: the diff index and the rows over it, the sources (the range, a commit, the uncommitted changes, a snapshot), coverage and the dwell that counts lines as seen, the notes, the threads, the walkthrough and its player, the file tree and the repository read from the view), split into per-concern structs (`parts`), the machines of its loads (`refresh::drift`, `uncommitted::{fresh, look}`, `generate::machine`, `plan::machine`, `notices::popover`), what the features that draw the view share of the window (`host`: `ChangeHost` with `Around` and `Place` as data; `request`: `RequestFacts` with `Facts` as data), the pure rules (`rows`, `split`, `cover`, `notes`, `walk`, `reveal`, `steps`, `caveat`'s words, `safe`: what may be done with text and addresses from a forge) and the fixtures the `change-*` scenes and the model's tests are made of. No `rune` item in its code (the one thing it takes from the kit is the parsed diff, `rune_kit::diff`, the file tree's model and a combobox option, all plain data); what the window keeps beside each view is its `Views` parameter, which the model asks two things of | explain, settings, automations (the ask state), kernel, rune-kit |
| feature | `crates/features/<id>` (`rundr-feature-<id>`): `open-in`, `worktree`, `tips`, `dictation`, `rewind`, `find-files`, `files`, `automations-ui`, `settings`, `terminal-safety`, `overview`, `walkthrough`, `review` | one feature each: its state, its views, its host trait, its `register` | kernel, settings, ui, model, domain, vendor |
| app | `rundr` (`app/`) | the window (`main.rs`, `views/`), the state root (`state.rs`, `Rundr`), the command table's `match` (`dispatch.rs`), the Changes view's composition (`change/`: the three modes in one card, opening and closing it, the one `match` over its keys, the sub-bar's notices, the poll), the scenes that need the window, and the host impls (`hosts.rs`, `hosts/<feature>.rs`) | everything |
| testkit | `rundr-testkit` | test helpers (the scratch-folder guard `tmp::Tmp`): a dev-dependency only | tempfile, libc |

```mermaid
graph TD
  app[rundr: window, state root, command table, Changes view's composition, hosts] --> features[features: open-in, worktree, tips, dictation, rewind, find-files, files, automations-ui, settings, terminal-safety, overview, walkthrough, review]
  app --> settings[rundr-settings] & model[rundr-change] & ui[rundr-ui] & kernel[rundr-kernel] & engine[rundr-automations] & domain[rundr-core, rundr-term, rundr-explain]
  features --> settings & ui & kernel & model & domain
  model --> settings & engine & kernel & domain
  settings --> ui & kernel & domain
  ui --> vendor[opencode-ui, opencode-kit, opencode-code-view]
  ui --> kernel
  engine --> domain
```

### Rules (all checked by `scripts/guardrails.sh arch`, with a self-test for each)

1. A crate depends only on a lower layer (normal and build dependencies). No cycle.
2. **No feature depends on another feature**, transitively, of any kind of dependency (a dev-dependency too). Features share the foundation and ask the window for each other's work through their host trait (`FilesHost::open_in_editor`, never `use rundr_feature_open_in`).
3. No crate but `rundr` depends on `rundr`; a feature never does.
4. `#![forbid(unsafe_code)]` at the root of every kernel, ui and feature crate (a crate that cannot says why in `arch-exceptions.txt`, `unsafe:<crate> | 1 | reason`). The testkit is the only crate with `unsafe` (a signal handler).
5. Three numbers only shrink (`arch-exceptions.txt`): `.rs` files directly in `app/src` (the root), the lines of `app/src`, and the fields of `struct Rundr`. A move into a crate lowers them.
6. `theme-tokens` (no colour literal outside `crates/rundr-ui/src/theme.rs` and `app/src/look.rs`), `tokens` (no border, radius, shadow, duration or hex literal chosen at a call site outside `crates/rundr-ui/src/tokens/`: the one module every value of a design is), `no-direct-spawn`, `dialog-size` and `file-size` look at `crates/features/` as they do at `app/src/`; `tables-check` reads each feature's `register`.
7. The size of every host trait (`pub trait` with a required method, under `crates/`) is a ratchet in `scripts/guardrails/arch-hosts.txt` that only shrinks; a new trait has at most 20 methods. Every path a `docs/*.md` file names in backticks exists (`repo:path` for another repository's).

### How a feature is built

- **State** is a plain struct the crate owns; the app holds it as one field of `Rundr` and hands out `&mut` through the host trait. Nothing in the crate names `Rundr`.
- **The Host trait** is `pub trait <Feature>Host: SettingsHost + DialogHost` (what it needs) with the few methods the feature cannot know, each there for a call site (`FilesHost::open_in_editor`, `FindFilesHost::hit_menu`); a feature that needs more than a handful says it as one trait for each capability (see "How a host trait is kept small"). A feature's entry points are free functions over the host (`files_open_path(s: &mut dyn FilesHost, …)`); rune's handlers are `Fn(&mut S)` on the window's state type, so a view builder is the one place that is
  generic: `fn view<H: …View>(s: &H, …) -> El`, closures `|s: &mut H, tx| …` (`…View` adds `PopupHost` where a drawn menu is used, which a trait object cannot be). A feature that needs another's work asks the window (a host method), never the other crate.
- **What the window gives every feature**: `ShellHost` (`toast`, `dark`, `seam`, the clock), `SettingsHost` (`settings`, `settings_mut`, `settings_changed`, `keymap`), `DialogHost`, `Background::background`, `Opener::open_url`, and, for a scene, `SceneHost` (`scene_base`, `scene_listing`, `scene_screen`, …).
- **Registration**: `pub fn register<H: …Host + SceneHost + 'static>(r: &mut Registry<H>)` lists the feature's commands (`r.command(cmd("name", ARGS, "about"))`), palette entries (`r.palette("Title", "action", Some("the action it follows"))`, which keep the palette's order), scenes (`r.scene("name", scenes::x::<H>)`), stories and the `look.sh` area (`r.area(Area { … })`).
  The app calls them in one order (`hosts::registry`); `commands::all()`, `scenes::table()`, `stories::all()` and `scenes::areas` read the result; `tables-check` reads the `r.scene(…)` lines of every feature.
- **Tests** move with the crate: the table, safety and pure-logic tests (`rundr_testkit::machine_table`, the paste rule, the Files pane's "never writes" scan). A window test, one that draws a scene or starts `Rundr`, stays in the app as `app/src/hosts/<feature>_tests.rs` and says so.
- **Where the window needs more than the feature knows** (the overlay stack, the model of spaces, `space.new`, the engine's driver, the narration voices) it is a method of the host, written once in `app/src/hosts/<feature>.rs`.
- **The app contributes rows to a feature's page** where the rows need what only the window has: the Settings page lists its entries through `PageView::registry()` (the feature's sections, and among them the window's: Open in, Walkthrough, the tools, Automations, `app/src/settings_page/`).

### Which crate do I touch

| To change … | Touch |
|---|---|
| a setting, `settings.json`, the keymap, a notification kind, a row of a settings page | `crates/rundr-settings` |
| a colour, a token, the card, a button, a dialog preset, a story's frame, the icons, the diagram views | `crates/rundr-ui` |
| what a feature may list or ask of the window (`Command`, `Registry`, the host traits) | `crates/rundr-kernel` |
| the Files pane (tree, tabs, previews, file jump, "ask the agent" about lines) | `crates/features/files` |
| Search in files, Rewind, Tips, Dictation | `crates/features/{find-files,rewind,tips,dictation}` |
| Open in (editors, the menu rows), the New worktree dialog | `crates/features/{open-in,worktree}` |
| the Automations page (list, inspector, editor, Test panel, marks) | `crates/features/automations-ui`; the engine is `crates/rundr-automations`; its driver in the window is `app/src/automations.rs` |
| the Settings page, its search, the shortcut editor, `keys.json` | `crates/features/settings`; the rows of Open in, Walkthrough, tools and Automations are `app/src/settings_page/` |
| the paste rule and its question, the link question, find in a terminal | `crates/features/terminal-safety` |
| what a change is: the rows, the sources, coverage, notes, threads, the walkthrough's state and player, what is safe to draw of a forge's text, the machines of a load | `crates/rundr-change` |
| the Overview of the Changes view (the request, its checks, the discussion, the description, the commits) | `crates/features/overview` |
| Review (the diff, the file tree and filter, notes, threads and the composer, the sources: commits, "Since…", the uncommitted changes, sending a review, telling the agent) | `crates/features/review` |
| the Walkthrough (Read, Play, the steps and the rest, the figures, making a walkthrough, the person's instructions for it) | `crates/features/walkthrough` |
| how the three modes make one view (opening and closing it, the card and its header, the keys' one `match`, the notices, the poll), the sidebar, the command table | `app/src/` (`change/`, `views/`, `commands.rs`, `dispatch.rs`) |

### What is a crate and what is not (yet)

| Crate | Host trait (what each method is for) |
|---|---|
| `rundr-feature-open-in` | `OpenInHost: SettingsHost`: `open_in_pane` (the "Open in rundr" row asks the Files pane) |
| `rundr-feature-worktree` | `WorktreeHost: ShellHost + DialogHost`: the state, the overlay stack, the model of spaces, `space.new`, the work off the UI thread |
| `rundr-feature-tips`, `-rewind`, `-dictation`, `-find-files` | `TipsHost`, `RewindHost` (`send_to_agent`), `DictationHost` (`input_field`, `paste_into_terminal`, `spawn`), `FindFilesHost` (`hit_menu`, `open_file`, `space_folder`, the overlay) |
| `rundr-feature-files` | `FilesHost: SettingsHost + DialogHost + DiagramHost`: the pane's state and what `ui.json` keeps, where a space's folder is, the drawn menus, the open-in rows (`open_in_rows`, `open_in_pick`, `open_in_editor`), the agent prompt's shared field, the threads (`spawn`, `spawn_check`) |
| `rundr-feature-automations-ui` | `AutosHost: SettingsHost + DialogHost + Commands`: the page's state, the engine, the clock, the engine's answers (`auto_apply`), the terminals that are live, the menus |
| `rundr-feature-settings` | `PageHost: SettingsHost + DialogHost` and `PageView` (the page's entries): the page's state (`Page<A>`), what happens when it opens, the machines, the keys the editor made the window's (`set_keys`); the keys' commands are `rundr_settings::keys::Catalog`, installed by the window |
| `rundr-feature-overview` | `OverviewHost: ChangeHost + RequestFacts + Commands + Opener + SettingsHost + DiagramHost` (3 methods): what a row opens in Review (`goto_thread`, `pick_commit`, `open_worktree`). The Change view of a space, the request watcher's facts (`request(space)`: one value), "Try again" and the request in the browser (`run`) and the system's opener are the shared traits; the page's own state and the diagrams' zoom are data of the view (`OverviewViews`); the scenes' state is `OverviewScenes` |
| `rundr-feature-walkthrough` | `WalkHost: ChangeHost + Effects + WalkReview + WalkSpeech + WalkDialogs + SettingsHost + DialogHost + DiagramHost + PopupHost` (6 methods): the window-level state (`walk`), the keyboard's rule (`view_is_free`), the Play divider (`set_walk_split`), the note field it shares with Review (`note_edit`). `WalkReview` (10): what Review shows for it (`show_step`, `open_in_review` and its kin, `change_step`, `open_summary`, `ask_the_agent`, `line_card`); `WalkSpeech` (2): the narration's voice (`speech_sync`, `voice`: AVSpeech stays in the window); `WalkDialogs` (4): the dialogs on the overlay stack; `WalkScenes` (1): the scenes' state |
| `rundr-feature-review` | `ReviewHost: ChangeHost + RequestFacts + ReviewRequests + ReviewAgents + ReviewDialogs + ReviewModes + Effects + Opener + SettingsHost + DialogHost + PopupHost` (12 methods): the window-level state and the map of Change views (`review`, `views_map`, `change_fresh_view`, `next_load`, `forget_chips`), the folders of spaces (`folder_for`), what floats over the view (`window_floats`), Open in (`open_in_menu`), the view's keys (`close_change`, `change_key`, `change_sequence`). `ReviewRequests` (3): reading and refreshing the request, the account's login; `ReviewAgents` (8): the agents a question reaches; `ReviewDialogs` (8): the preview of telling the agent, the review being sent; `ReviewModes` (5): what Review asks of the Walkthrough and the Overview; `ReviewScenes` (1): the scenes' state |
| `rundr-feature-terminal-safety` | `SafetyHost: SettingsHost + DialogHost`: the state, the terminal of a slot, the keyboard, the two questions on the overlay stack (`Gate`) |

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
- **The engine's driver** (`automations.rs`, `automations/reach.rs`: the request watcher's events, the agents' tracker, typing, the spawn path), **the clipboard and drop plumbing** (`paste.rs`: the clipboard's image, the drop's files, the remote put) and **the window's own sections of Settings** (`settings_page/`: Open in, Walkthrough models and voices, the tools, Automations) are the window's, behind the hosts above.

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
