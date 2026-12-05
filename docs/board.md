# The board

A queue of tasks the person hands to agents. Its model and its words follow [Vercel Board](https://github.com/vercel/board)'s spec (Apache-2.0: `tasks`, the claim, the dependencies, the holds), on rundr's own
transport: no HTTP, no tokens, no grants, no sync, no watchers, no schemas. This page is the core, `crates/rundr-board`: pure, with no clock, no random source and no socket. The engine owns it and `rundr board` talks to the engine (below); the page in the window builds on its files.

## The model, on one page

- **A board is one log of events** (`board.jsonl`, one line of JSON each); everything read is a fold of it (`Board::replay`). An id, and the cursor, is an event's position in the log, in decimal. They are
  opaque: nothing counts with them outside the crate (`Board::cursor` says where the board stands). An event of a type this build does not know keeps its position and changes nothing.
- **The board is never ahead of its log.** `Board::plan(command, by, now)` is pure: it answers `(Reply, events)` or a `Refusal` and changes nothing. The owner of the log appends the events, and
  `Board::fold(&events)`s them only once they are on disk; `Board::due(now)` is the same for leases that ran out. `Log::append` cuts the file back to its last whole line when a write fails. `Board::apply`
  is `plan` then `fold`, for tests and for a tool with no log: an engine does not use it.
- **A task is a thread with a state**, not an entity of its own. Its root message says what, its replies are the work log, its id is its root's. The state is also the root's label `board.task`; a write that
  sets a label under `board.` is refused (`reserved_label`).
- **States:** `waiting` (a task it needs has not completed), `ready`, `claimed`, `blocked` (held for a person), `completed`, `failed`, `canceled`. They are one machine (`machine.rs`, with its table test).
- **A claim is a lease with a fence.** Claiming answers `{ epoch, token, until }` once; each claim raises the task's epoch. `renew`, `release`, `complete`, `fail` and a claimed task's `block` carry both, and
  one from a claim that is over (the lease ran out, it was released, held, canceled, or another claim holds the task) is `claim_lost` and changes nothing. The engine makes the token and answers it once; the log keeps only
  its SHA-256. **Who keeps a token:** the command line, in files only the user can read, with the epoch; the engine keeps only a request's token in memory, for a retry. A claim keeps the request id it was asked with
  (`task.claimed` has `request`, and a claim asked again by the same actor with the same id is found by it, in any engine's life): with the token of the claim it answers that claim; with a token that is not the claim's (a new engine
  made it) the claim is ended as the engine (`task.expired` with the reason `answer_lost`: nothing is said in the thread, no notification) and claimed again, so the caller gets one claim and no second task is taken (`Board::plan_for`). A lease is 30 s to 1 h, 15 minutes when not asked. **Nothing is armed:** a lapsed claim is claimable at once, a snapshot shows it `ready`, and `task.expired` is written by the next write or
  `Board::due` that sees it (`Board::next_due` says when the engine should look). Of claims that race, one lands; the rest are `task_claimed`.
- **Dependencies:** `needs` makes a task wait until each has completed; completing one readies what waited only for it (`task.ready`, in the same append). A failed or canceled prerequisite readies nothing;
  `reopen` makes a failed task ready again and its dependents keep waiting. The owner replaces `needs` while no one holds the task and it is not finished. A cycle, a task that needs itself, or one that
  needs a canceled task is `invalid_needs`.
- **Holds:** `block` holds a task for a person (with the claim you hold it ends the claim; with none, its owner holds an unclaimed one); `unblock` returns it to `ready` or `waiting`.
- **The engine's two commands:** the engine knows what the command line's token would tell it: whether the holder's terminal is working. `Extend { id, epoch, lease_ms }` gives the claim a lease from now;
  `End { id, epoch, reason }` ends it at once, written as `task.expired` with the reason. Both are fenced by the epoch and need no token; any actor but an `engine` gets `task_not_owned`.
- **Whose task it is:** the owner is the actor that made it a task. The owner (a person as themselves for any of their profiles, and for every task the engine made, as on one machine they stand where the
  reference's `manage` stands; a profile only for its own) assigns, holds, reopens, cancels and changes needs; anyone else gets `task_not_owned`. A task may be assigned to one agent, by its whole actor id
  (`local:user:wes+fixer`: the wire field is the id; the CLI turns a bare word into `<the caller's person>+<word>`, `cli::assignee`); only that actor claims it, also after a lease ran out (`task_assigned`).
- **A task's text is instructions for whoever claims it,** so `claim --ready` offers an actor only the tasks whose text it may follow (`offer::instructs`, with its table test; the reference's rule, with one addition).
  An instruction is two acts: someone wrote the text (the author of the root message) and someone made it a task (the owner), and the rule looks at both. A task is offered to an actor when
  1. a person let it through and `--from` names that person's id; or
  2. both its owner and the author of its text are ones the actor trusts: the actor itself, or an id `--from` names by its whole id (`--from local:user:wes` is what wes made and wrote himself, **not** what his agents did; `--from local:user:wes+claude-t1` is that agent's).

  With no `--from`, only what the actor made of its own text. **A task that waits for the person (see Proposed) is offered to nobody**, its maker included: an agent keeps a task for itself with `--for <its own profile>`
  (assigned to its maker, it is not proposed, and rule 2 offers it to that agent only). An assignment orders and narrows and never widens: of the offered tasks one assigned to the caller comes first, and one assigned to another is not offered.
  `tasks claim <id>` is a deliberate act on one task and asks none of this. A person who makes a task of an agent's post, as themselves, has acted on it: the plan writes `task.approved` beside the task (a let-through).
- **Letting through.** `Approve { id }` (`rundr board tasks approve <id>`, the event `task.approved { by, at }`: a build that does not know it reads it as `Unknown`) is for the person who may act as the task's owner, as themselves and not as a profile; anyone else
  gets `task_not_owned`. It is idempotent, and changes nothing (`outcome: unchanged`, no event) for a task no agent made or wrote. A person's `assign` of such a task to a profile other than its maker lets it through as well, since they acted on it (the plan writes the approval beside the assignment); an assignment to its maker, or of a task that needs none, writes none.
  A let-through is a fact of the task and not a state: it stays when the task goes back to the pool with `assign --pool`, and its maker claims it before or after.
- **Proposed.** A task is *proposed* when an agent made it a task or wrote its text, nobody let it through, it is not assigned to the agent that made it a task (`--for <its own profile>` keeps one for itself) and it is `ready` or `waiting`: it waits for the person.
  `TaskRow::proposed` says so and `TaskRow::text_by` names whose text it is when that is not the owner (an older snapshot without either field reads as not proposed, no other author), so `rundr board tasks` ("proposed by claude-t1", or "proposed by claude-t2, text by claude-t1")
  and the page (under **Needs you**, "Proposed by claude-t1", with `rundr board tasks approve <id>` and `rundr board tasks cancel <id> "<reason>"` in the detail) agree. A proposed task that also waits shows both, and a task that waits on a proposed one says so ("Waits on #14, which waits for you"). The stall notice and the places are untouched.
  When `claim --ready` has nothing for the caller, it says how many proposed tasks of the channel wait for the person ("2 tasks another agent made wait for wes to let them through"); it names no way round them.
  **How an agent hands work on:** `tasks create <channel> "<text>"` proposes it to the person; `--for <own profile>` keeps one for itself; never `--as me`.
- **The rules' number.** The engine decides who is offered what, so a task is handed out by the rule of the engine that runs. `rundr_board::RULES` (2 now: the offer rule above) is the number of the board's rules, written into the engine's lease record
  (`rules`; an engine from before has none, read as 0). `rundr board tasks claim --ready` (with or without `--wait`) is refused before it is sent when the running engine's number is lower than this rundr's: "The rundr engine that is running is older than this rundr and hands out tasks by its
  old rule. A person restarts it: `rundr automation engine restart`." (exit 1). Nothing else is refused, whatever build the command line is: an agent that holds a claim must always be able to settle it (`renew`, `release`, `complete`, `fail`, `block` are fenced by the claim's token and
  ask nothing of the offer rule), and reads, `whoami` and `help` work. A rebuilt binary with the same rules is not refused at all. Change the number whenever a rule that decides what a writer is offered changes. An agent never restarts the engine itself: it tells the person.
- **Reserved labels:** `board.` is the board's (the state); `rundr.` is the engine's: only an `engine` actor sets or removes a label under it (the engine writes `rundr.folder` and `rundr.branch` on a
  claimed task), anyone else gets `reserved_label`. A `claim --ready` label filter on `board.task` is `reserved_label` too: the label is drawn from the state, not stored.
- **Idempotency:** a create, a post or a reply with a client `id` lands once; the same `id` again answers what landed (before anything is checked against today's board); the same `id` with other content is
  `duplicate_id`. Client ids are a person's own (the caller's person and the id), shared by their profiles.
- **Actors:** `{ id, name, kind }` with kind `person`, `agent` or `engine`. A person is `local:user:<login>`, an agent a profile of that person, `local:user:<login>+<profile>`, with the herdr terminal it runs in;
  the engine is `rundr:engine`. The crate trusts the actor it is given.
- **Refusals** are `Refusal { code, words }`: `task_claimed`, `claim_lost`, `claim_not_held` (the transport's, when it holds no claim), `task_finished`, `task_not_owned`, `task_assigned`, `invalid_needs`,
  `reserved_label`, `label_conflict`, `message_not_found`, `nothing_ready`, `duplicate_id`, `invalid_request`, and from Vercel's spec `not_a_task`, `already_a_task`, `task_waiting`, `task_blocked`.

## Files

`store::Log` appends events to `board.jsonl` (synced before it returns); a torn last line is dropped with a note and cut off on `open`, while a bad line in the middle is an error (ids are positions).
`Log::open` holds an exclusive lock on the file for as long as the `Log` lives and fails, saying so, when another process has it: one writer. `store::read` takes no lock. `snapshot_file` writes
`snapshot.json` atomically: the tasks as `TaskRow`s, what a window reads (`read` answers `Result<Option<Loaded<_>>, String>`, so a reader can say why it has none; fields it lacks read as defaults).
`places_file` writes `places.json` beside it the same way: where each claimed task works (`Place`: folder, branch, base, files, lines and uncommitted changes, `Overlap`s with other tasks); the engine fills it (see "Places").
`snapshot.json` leaves out the tasks finished more than 30 days ago and says how many (`omitted`): the log keeps them and `rundr board read <id>` still answers them; the list and the page say "N older finished tasks are not listed". One tolerant reader (`rundr_board::read`, with the 8 MiB cap, a task or place that does not read counted and left out) serves the page and `rundr board tasks`. All the files are 0600, written under a temporary name of their own, and the folder is synced after a create or a rename.

## The engine keeps the board

`rundr-service` (`board.rs`) is the board's one owner: its folder is `<engine dir>/board/` (`board.jsonl`, `snapshot.json`, `requests-done.json`), the log is replayed at start (what `Log::open` dropped goes to the engine's log) and
`Log::open`'s lock is the one writer. A command is `Ask::Board { command, login, profile, terminal, request }` on the engine's socket (`rundr-automations`' `ipc`); every board command may come from the command line, and
none needs a window's session. For each: `Board::plan`, then `Log::append`, then `fold` of what is on disk, then the answer (`Answer::board`: the `Reply` or the `Refusal`), then the snapshot. A failed append answers an error and
changes nothing. A post, a reply or a create asked again with its request id lands once (the done list, `rundr_automations::once`, in `board/`); an answer that holds a claim's token is never kept in it.

**Who is calling** is the caller's word, as a profile is in the reference (every local process is the same user): `--as me` is the person, anywhere; `--as <profile>` or `RUNDR_BOARD_PROFILE` makes that profile of the person;
else, inside a herdr terminal (`HC_TERMINAL_ID`), the core's record of that terminal decides: an agent is `<app>-<terminal>` (`claude-t3`; `agent-t3` when the core has no record yet), with `terminal` on the actor, so two
agents of one program are two actors; a program that is not an agent (the person's own shell) is the person; outside a terminal, the person.

**Claims on disk.** The engine makes a claim's token (128 random bits from the system, fresh for each claim, never derived from anything a caller sent) and answers it once, with the actor it took the caller to be. It keeps
an in-memory map from request id to token for this life of the engine only, forgotten by age (the command line's retry time and a minute, oldest first), so that a claim asked again with the same request id (the answer was lost) is answered with the same claim; in another engine the claim is found by its request id and replaced (see "A claim is a lease"). The command line keeps
`{ epoch, token, actor, terminal }` in `<rundr home>/board/claims/<task>.<actor>.json`, one file per task and actor (a claim belongs to an actor, not to a terminal: whatever runs next in the terminal does not find it),
mode 0600 in a folder of 0700 that must not be a link, and sends it with `renew`, `release`, `complete`, `fail` and `block`. The board's fence needs the token **and** the actor that made the claim. With no file the command
answers `claim_not_held` without asking the engine (a `block` with none is the owner's block of an unclaimed task); `claim_lost` forgets the file, but only when the engine says the caller is the file's actor. When the file
cannot be written the command releases the claim at once with the token it still holds, then says so. The token is printed nowhere (`--json` included) and written to no log.

**A claim is asked for once.** A claim attempt has one request id. When the answer is lost (the read timeout is 10 s, a broken socket) the command asks again, on a new connection and with the same id, for 90 seconds in all;
the engine answers the same claim, and an engine that was started after the first one answers it with one claim again (the first is ended quietly). When it gives up it says that the claim may have landed with nobody holding its token, and what settles that (the lease, or the owner's `tasks cancel`). A claim is never taken twice for it.

**What identity and tokens are.** Between processes of one user they are advisory. Any process of that user can read `<rundr home>/board/claims/*.json`, send `--as claude-t3` with `HC_TERMINAL_ID=t3`, unset `HC_TERMINAL_ID`
to be the person, or append to `board.jsonl` (0600, the same user's) directly. The token is a fence against a stale or replaced holder settling a task by accident, not a wall against a process that means to.
The same holds for letting a task through: an agent that runs `--as me` can approve its own task. That guard is against accident and against an agent that follows the skill, not a wall (the page's own button, through the window's session, would be the stronger one: not built here).

**Leases follow the agent.** The engine hears each terminal's state from herdr-core. At each look, for a claim whose terminal it has itself seen live on this machine, it compares the claim's actor with who is in the terminal now
(like with like: what the record of the terminal names its agent by now against what it named it by at the claim, kept as the label `rundr.agent`, one shared word being the same agent): another agent, or none (a shell), ends the claim at once (`End`, "its agent is gone"); a claim made with `--as`, or with no reading at the claim, is never ended for a different agent, and one made with `--as` not for a shell either (it may have been claimed from that shell): only its terminal going ends it; the first reading a claim without one gets is adopted; a terminal gone from the core ends it ("its terminal is gone"). The same agent `working`: it gives
`Extend` as `rundr:engine` once less than 10 minutes of the lease is left, at most once a minute for a task, but not for ever: after 4 hours without a write of the holder's own (a reply, a renew; `HOLDER_SILENCE` in
`board.rs`, `Timing::board_silence`) it stops extending and the lease runs out as usual, said as "was working but wrote nothing for 4 hours: rundr stopped extending its lease". A claim whose terminal the engine never saw (another machine's, or one that was gone before the engine started) is left to its lease. At every new claim (not a renew, not a retry that answers its claim) it writes one label event that sets what it knows of `rundr.folder`, `rundr.branch` (the workspace of the holder's terminal, for a terminal of this machine only) and `rundr.agent`, and removes each it does not know: no place of an earlier claim is this claim's. No event when nothing changes. An agent that is idle, done or blocked extends nothing: the lease runs out as in the reference. The engine's timer
wakes for `Board::next_due()` and the next extension, never by polling.

**The board never ends a lease for time the engine did not watch.** A lease runs out only by time during which the engine was running, awake and connected to herdr-core. At each look the claims of working holders are
extended first (a lease that lapsed with no expiry written is extended too: the engine's `Extend` accepts it) and only then is anything due looked at; with no view of the core (before it connects, while the link is down) the
engine ends and expires nothing, and it looks at the claims before it plans any command that arrives. After a start, a wake from sleep (`Msg::Woke`) or a link that came back it looks again at once. A lease that ended before the
engine began to watch is said so ("…'s lease ended while rundr was not watching … and its agent was not working when rundr looked"), and "ran out after N minutes without activity" only when that is what the engine saw. One
limit: a caller's own claim command can still take a lapsed task while the engine has no view of the core, as the board's rule is that a lapsed lease is claimable.

**One writer, kept.** The log's lock is held for the engine's life. When it is held by another process at start (a handover not finished) the engine keeps running, says so once, and tries again every 5 seconds until it has the
board; on a handover (or a lost lease) the old engine closes the log before it releases the lease. After an append the engine folds exactly the events it wrote, with no read of the log (`Keeper::write`). The snapshot is written when the log
moved, not on every push from the core. A write of the engine's own that fails (disk full) is tried again after 5 seconds, doubling to a minute, and said once until the error changes.

**A stalled task is said once.** When a claim's lease runs out or its agent or terminal is gone, the engine posts one reply in the task's thread as `rundr:engine` ("claude-t3's lease ran out after 15 minutes without activity",
"claude-t3's terminal is gone", "claude-t3's agent is gone") and one notification of the `Notice` kind (the Settings switch "Automation notice"). A rate-limited screen is not told apart from an idle agent yet: the screen guard
has no such pattern.

## Places

`places.json` says, for every task that is `claimed` or `blocked` and has a `rundr.folder` label, what it changed there. Only tasks whose folder is on this machine are given to the module (the label is
written for those and no others). The engine **never reads the content of a file in an agent's worktree and runs no git command that hashes working-tree content**: such a read refreshes the index (an
`index.lock` in the agent's worktree, stale if git is killed in it), runs a filter or textconv command from the repository's config, and costs the size of the files. What it compares:

- **The base** is the best common ancestor of `HEAD` with `refs/remotes/origin/main` and `refs/heads/main` together (so a local `main` ahead of a stale `origin/main` wins), else the same with `master`;
  `base` names the ref that holds it. No base: no place.
- **Lines** (`insertions`, `deletions`): the commits on the branch against the base, tree against tree (`diff-tree`, renames detected). Nothing that is not committed has lines.
- **Names** (`files`: every file of the place, committed or not; and the overlaps): those of the commits, plus the staged changes (`diff-index --cached` against `HEAD`), the unstaged changes by stat
  (`diff-files`: a tracked file whose size or time differs from the index, listed without looking at its content, so a file only touched counts) and the untracked names that are not ignored
  (`ls-files --others --exclude-standard`, at most 2,000 per folder: `more_untracked` says the cap was hit). A rename names both paths. Names are compared as bytes (where the repository sets
  `core.ignorecase`, without regard to case); a name that is not UTF-8 is written with a replacement character.
- **`uncommitted`**: the tracked files changed but not committed (staged, or different by stat) plus the untracked files: what the lines above do not cover.
- **`at`**: when the place was read. A folder whose git did not answer in time, one the refresh did not get to within its minute, or one under a wait (it waits one, two, four minutes up to ten after each
  silence) keeps its last good place with the `at` of that read; a folder that is gone, is not a repository or has no base has none, and the engine's log says so once.

Every command runs with `--no-optional-locks`, git's own deadline and the refresh's (one minute in all); the diffs also read no `.gitattributes`, switch off every filter the config names, take no external
diff or textconv, and ignore submodules. Two tasks **overlap** when their folders are different checkouts (worktrees) of one repository and both changed the same file; each place lists, per other task, at
most ten paths, sorted, and how many more. Tasks in one checkout share it: they are not said to overlap. Nothing is compared across repositories, and nothing in a repository is written.

The facts are read again when the set of (task, folder) changes and otherwise 30 seconds after the last read landed (never sooner than 30 seconds after it began) while a task is claimed or blocked, one read at a time, on a worker. A read out for five minutes is given up
and its late answer dropped; an answer for a set that is no longer the current one is not written. `places.json` is written when the places differ from the last written (and every five minutes for places that did
not, so their `at` stays recent). A board with no such task is not read at all (once, when the last one leaves, the file is emptied).

## The CLI

`rundr board`, with their verbs (`cli::parse`, `cli::render`; pure, the transport runs them):

```text
post <channel> "<text>"      reply <id> "<text>"      read <id|channel>
tasks [channel] [--state s|all] [--label k=v]
tasks create <channel> "<text>" [--label k=v]… [--needs id]… [--for profile] [--idempotency-key k]
tasks create <id>            tasks claim <id> [--lease 30s..1h]
tasks claim --ready <channel> [--label k=v]… [--from id]… [--wait 10m]
tasks renew|release <id>     tasks complete <id> ["<result>"]    tasks fail <id> "<reason>"
tasks block <id> "<reason>" [--kind k]    tasks unblock|reopen|approve <id>
tasks assign <id> <profile|actor id>|--pool    tasks needs <id> <id>…|--none    tasks cancel <id> "<reason>"
```

`rundr board`, `help`, `--help` and `-h` print the help (exit 0); `rundr board whoami` says who the engine takes the caller to be (the actor, its name, the terminal, and why), or what the command line alone knows when no engine runs. `--as <profile>` and `--json` go with every verb; each verb takes exactly its words (a text with spaces is one quoted word: extra words are usage, not a shorter text) and only its own flags. A word after
`tasks` that is no command is a channel by the grammar's rule (a path of words without spaces; a trailing slash for everything under it), unless it is five letters or more and one letter from a command
(`tasks claimm`): that is usage, and `tasks claimm` with a trailing slash lists the channel. `tasks` and `read <channel>` read the snapshot file and need no engine; `read <id>` and every write ask the running engine and fail with "the automation engine is not running" (exit 1) without one. `tasks claim --ready
--wait 10m` asks again every second until one is ready or the time is up (exit 1, `reason: "timeout"` in `--json`). A channel left out of `tasks` or `claim --ready` is the workspace of the current folder, by the name the Automations page shows (spaces made `-`), and the command says which on stderr (`channel: …`); tasks for it are created in that channel. Without an engine `tasks` and `read <channel>` say on stderr that it is not running and as of when the snapshot is. An older engine that does not know the board is told apart (`rundr automation engine restart`). Exit codes: 0, 1 for a refusal or nothing ready, 2 for usage.
`skills/board/SKILL.md` is the agent's side. A refusal prints three parts: what failed, why, and the command that is the way out. Every text another actor wrote is printed through `rundr_board::plain` (control characters, line breaks and bidirectional overrides are replaced; the lines of a reply after its first are indented), unless `--json`, which escapes them itself. The command line removes the claim files of claims that are over (the snapshot's epoch is higher, or the task is finished) whenever it reads the folder. An age is said four ways, one for each surface (this CLI, the engine's stall words, the page, the Automations page): they stay four.

## The page

The window's Board page (`crates/features/board`, `docs/window-features.md`, "Board") shows every task and who holds it, read-only: the engine writes `snapshot.json` and `places.json` in the `board` folder of its own and the
window reads them with its other engine files (`rundr_automations::client`, `Client::board()`). Tasks are grouped by what needs the person (needs you: held, or proposed by an agent; working, ready, waiting, finished); the page changes no task.

## Out of this slice

Board events as automation triggers.

Batch plans, edits, deletes, reactions, mentions, attachments, schedules, search, and channels as a tree with grants. `channel` stays an opaque path string on every root and `version` is kept on messages, so
they can come later. Also out: `tasks run`, `--claim` on create, and paging of lists (`--wait` is the command line's loop).
