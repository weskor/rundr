# The board

A queue of tasks the person hands to agents. Its model and its words follow [Vercel Board](https://github.com/vercel/board)'s spec (Apache-2.0: `tasks`, the claim, the dependencies, the holds), on rundr's own
transport: no HTTP, no tokens, no grants, no sync, no watchers, no schemas. This page is the core, `crates/rundr-board`: pure, with no clock, no random source and no socket. The engine wiring and the
page in the window build on its exports.

## The model, on one page

- **A board is one log of events** (`board.jsonl`, one line of JSON each); everything read is a fold of it (`Board::replay`). An id, and the cursor, is an event's position in the log, in decimal. They are
  opaque: nothing counts with them outside the crate (`Board::cursor`, and `Log::since(&cursor)` for the events after one). An event of a type this build does not know keeps its position and changes nothing.
- **The board is never ahead of its log.** `Board::plan(command, by, now)` is pure: it answers `(Reply, events)` or a `Refusal` and changes nothing. The owner of the log appends the events, and
  `Board::fold(&events)`s them only once they are on disk; `Board::due(now)` is the same for leases that ran out. `Log::append` cuts the file back to its last whole line when a write fails. `Board::apply`
  is `plan` then `fold`, for tests and for a tool with no log: an engine does not use it.
- **A task is a thread with a state**, not an entity of its own. Its root message says what, its replies are the work log, its id is its root's. The state is also the root's label `board.task`; a write that
  sets a label under `board.` is refused (`reserved_label`).
- **States:** `waiting` (a task it needs has not completed), `ready`, `claimed`, `blocked` (held for a person), `completed`, `failed`, `canceled`. They are one machine (`machine.rs`, with its table test).
- **A claim is a lease with a fence.** Claiming answers `{ epoch, token, until }` once; each claim raises the task's epoch. `renew`, `release`, `complete`, `fail` and a claimed task's `block` carry both, and
  one from a claim that is over (the lease ran out, it was released, held, canceled, or another claim holds the task) is `claim_lost` and changes nothing. The token is made by the caller; the log keeps only
  its SHA-256. **Who keeps a token:** the command line, in files only the user can read, with the epoch; the engine never has one. A retried `claim` or `claim --ready` with the token of a live claim of the
  same actor answers that claim, never a second task. A lease is 30 s to 1 h, 15 minutes when not asked. **Nothing is armed:** a lapsed claim is claimable at once, a snapshot shows it `ready`, and `task.expired` is written by the next write or
  `Board::due` that sees it (`Board::next_due` says when the engine should look). Of claims that race, one lands; the rest are `task_claimed`.
- **Dependencies:** `needs` makes a task wait until each has completed; completing one readies what waited only for it (`task.ready`, in the same append). A failed or canceled prerequisite readies nothing;
  `reopen` makes a failed task ready again and its dependents keep waiting. The owner replaces `needs` while no one holds the task and it is not finished. A cycle, a task that needs itself, or one that
  needs a canceled task is `invalid_needs`.
- **Holds:** `block` holds a task for a person (with the claim you hold it ends the claim; with none, its owner holds an unclaimed one); `unblock` returns it to `ready` or `waiting`.
- **The engine's two commands:** the engine knows what the command line's token would tell it: whether the holder's terminal is working. `Extend { id, epoch, lease_ms }` gives the claim a lease from now;
  `End { id, epoch, reason }` ends it at once, written as `task.expired` with the reason. Both are fenced by the epoch and need no token; any actor but an `engine` gets `task_not_owned`.
- **Whose task it is:** the owner is the actor that made it a task. The owner (a person as themselves for any of their profiles, and for every task the engine made, as on one machine they stand where the
  reference's `manage` stands; a profile only for its own) assigns, holds, reopens, cancels and changes needs; anyone else gets `task_not_owned`. A task may be assigned to one agent, by its whole actor id
  (`local:user:wes+fixer`: the wire field is the id; the CLI turns a bare word into `<the caller's person>+<word>`, `cli::assignee`); only that actor claims it, also after a lease ran out (`task_assigned`). **Taking someone else's task is a
  choice:** `claim --ready` takes only tasks the caller's person owns unless `--from` names other owners by id.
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
`snapshot.json` atomically: every task as a `TaskRow`, what a window reads (`read` answers `io::Result<Option<_>>`, so a reader can say why it has none; fields it lacks read as defaults).
`places_file` writes `places.json` beside it the same way: where each claimed task works (`Place`: folder, branch, base, files and lines changed, `Overlap`s with other tasks); the types and the file only.
All the files are 0600, written under a temporary name of their own, and the folder is synced after a create or a rename.

## The CLI

`rundr board`, with their verbs (`cli::parse`, `cli::render`; pure, the transport runs them):

```text
post <channel> "<text>"      reply <id> "<text>"      read <id|channel>
tasks [channel] [--state s|all] [--label k=v]
tasks create <channel> "<text>" [--label k=v]… [--needs id]… [--for profile] [--idempotency-key k]
tasks create <id>            tasks claim <id> [--lease 30s..1h]
tasks claim --ready <channel> [--label k=v]… [--from id]… [--wait 10m]
tasks renew|release <id>     tasks complete <id> ["<result>"]    tasks fail <id> "<reason>"
tasks block <id> "<reason>" [--kind k]    tasks unblock|reopen <id>
tasks assign <id> <profile|actor id>|--pool    tasks needs <id> <id>…|--none    tasks cancel <id> "<reason>"
```

`--as <profile>` and `--json` go with every verb; each verb takes exactly its words (a text with spaces is one quoted word: extra words are usage, not a shorter text) and only its own flags. A word after
`tasks` that is no command is a channel by the grammar's rule (a path of words without spaces; a trailing slash for everything under it), unless it is five letters or more and one letter from a command
(`tasks claimm`): that is usage, and `tasks claimm` with a trailing slash lists the channel. Exit codes: 0, 1 for a refusal or nothing ready, 2 for usage. A refusal prints three parts: what failed, why, and the command that is the way out.

## Out of this slice

Batch plans, edits, deletes, reactions, mentions, attachments, schedules, search, and channels as a tree with grants. `channel` stays an opaque path string on every root and `version` is kept on messages, so
they can come later. Also out: `tasks run`, `--claim` on create, `--wait` (a transport's loop), and paging of lists.
