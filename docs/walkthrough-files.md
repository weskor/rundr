# Walkthrough files and `rundr explain`

The files the Changes view keeps, the command that makes a walkthrough without the window, and how a run shows that the model has no tools. It is for the person
who changes the code or scripts the command. How the view behaves is in [changes-view.md](changes-view.md); what a person does with it is in
[the guide](guide.md#the-changes-view).

| Part | Code |
|---|---|
| the walkthrough's fields | `crates/rundr-explain/src/model.rs` |
| what an answer must satisfy | `crates/rundr-explain/src/gen/validate.rs` |
| the command and its options | `crates/rundr-explain/src/cli.rs`, `crates/rundr-explain/src/args.rs` |
| the model run: environment, omp, custom providers, the local endpoint | `crates/rundr-explain/src/gen/` |

## Where the files are

Everything is under `$RUNDR_HOME/explain` (by default `~/.config/rundr/explain`), never in the reviewed repository.

| Path | What it is |
|---|---|
| `sessions/<repoKey>/<base12>..<head12>/` | one folder for each range. `<head12>..worktree` is the uncommitted changes, `<snapshot12>..since` a "Since…" source |
| `session.json` in it | the change as it was resolved, with the branch when there was one |
| `walkthrough.json` | the walkthrough or summary |
| `coverage.json` | which lines were seen, which files are viewed |
| `notes.json` | the person's notes |
| `instructions/<repoKey>.md` | the person's walkthrough instructions for one repository |
| `omp-preflight.json`, `omp-preflight-custom.json` | tools checks that passed, so they are not made again for the same omp, flags and model |

All session files have `version: 1` and camelCase names. Any other version is refused. A field that is empty is left out, and an older file is written back
without new fields.

## `walkthrough.json`

| Field | What it holds |
|---|---|
| `version` | `1` |
| `kind` | `walkthrough` or `summary` (a summary has no steps) |
| `title`, `summary` | text |
| `nodes` | the diagram's boxes: `id`, `label`, `kind` (`file`, `module`, `function`, `type`, `data`, `actor`, `external`, `test`, `config`), optional `detail` |
| `edges` | the diagram's lines: `from`, `to`, optional `label` |
| `steps` | 3 to 6 in a generated walkthrough (below) |
| `rest` | optional, up to 6 groups from the model: `title`, `note`, `files` |
| `meta` | how it was made (below) |

**A step:**

| Field | What it holds |
|---|---|
| `id`, `title`, `narration` | text |
| `hunkId`, `hunkRef`, `path`, `lineStart`, `lineEnd`, `excerpt` | the first excerpt, repeated for older readers |
| `focus`, `edges` | the node ids and the `[from, to]` pairs this step lights up |
| `look` | `reason` (10 to 200 characters) and optional `kind` |
| `excerpts` | 1 to 4: `hunkId`, `hunkRef`, `path`, `lineStart`, `lineEnd`, `excerpt`, optional `caption`, `notes` and `stale` |
| `also` | up to 8 of `path` with an optional `note` |
| `questions` | up to 3 |

- `lineStart` and `lineEnd` are inclusive indexes into the hunk's lines, not line numbers of the file.
- A note in an excerpt has `line` (counted from 0 within the excerpt), `title` and `body`.
- The other limits are in [What a step holds](changes-view.md#what-a-step-holds).
- An excerpt's text must equal the diff's, and every changed file must be placed. The generator adds the group "Not covered by the steps" for files the model
  forgot, and "Not shown to the model" for files it was not sent. A carried walkthrough gets "New since the walkthrough".

**`meta`:**

| Field | What it holds |
|---|---|
| `generatedAt`, `attempts` | when, and how many model calls |
| `cli`, `model` | `claude`, `omp` or `none`, and the model that ran |
| `base`, `head` | the range |
| `toolsOff` | omp only: `reported` or `loopback` ([below](#how-omps-tools-are-shown-to-be-off)) |
| `fallbackReasons` | why it is only a summary |
| `omittedHunks`, `cutHunks`, `appendedFiles` | what the model did not see, saw cut short, or did not place |
| `staleFrom` | for a carried walkthrough: `base`, `head`, `generatedAt` of the original |
| `instructions` | `scope` (`global`, `repo`, `file`) and `sha256`, **never the text** |

## `coverage.json` and `notes.json`

```text
coverage.json  { version, hunks: { <hunkId>: { seen: [index], marked?, via? } }, files?: { <path>: { viewed, digest } } }
notes.json     { version, notes: [ { id, hunkId, path, scope, lineIdx, lineEnd?, oldNo, newNo, quote, body, createdAt, updatedAt, told? } ] }
```

- `seen` lists the changed lines of the hunk that were seen. `via` says whether `review` or `walkthrough` saw them. Credit from a commit is worked out each time
  and never stored.
- `digest` is made from the ids of the file's hunks, in order. When it differs, the file was changed after it was viewed ("Updated").
- `scope` is `line` or `hunk`. `told` has the time and the agent a note was sent to.

## The command

```text
rundr explain generate --repo=<path> (--ref=<commit | a..b | a...b> | --pr=<digits>) [options]
rundr explain generate --change=<session.json> [options]
rundr explain import <dir> [--json]
rundr explain models [--json]
```

`generate` runs a model. `import` copies the sessions of an explain-mr data folder and never replaces a file. `models` lists what a run could use: omp's
providers and models, how each is logged in and how its tools are checked, and whether claude is ready. It calls no model and shows no account name.

| Option of `generate` | Meaning |
|---|---|
| `--title=<t>`, `--description=<d>` | the change's title and description (not with `--change`) |
| `--cli=auto\|claude\|omp` | which model CLI; `auto` is the default |
| `--model=<m>` | `provider/name` is omp's, a name without `/` is claude's |
| `--timeout=<seconds>` | for each attempt; 300 by default, at most 3600 |
| `--out=<file>` | where to write, in place of the session's folder |
| `--force` | replace a walkthrough that is there, and only with one that passed its checks |
| `--explain-env=<NAME,NAME>` | more environment variables for a custom provider |
| `--instructions-file=<path>` | your instructions, at most 2000 characters. A file inside the reviewed repository, or another checkout of it, is refused |
| `--no-instructions` | ignore all instructions; not together with the option above |
| `--json` | the result as one object on stdout |

**Instructions**: the file named, else the repository's own, else the global text, else none. They go in the prompt behind a random delimiter, before the fixed
rules, and the rules win. They cannot change the answer's shape, its checks or which files are covered.

| Exit | Meaning |
|---|---|
| 0 | written, also a summary for a change with nothing to quote |
| 1 | wrong use, or the change could not be read |
| 2 | the model CLI failed, or the run was cancelled |
| 3 | a walkthrough is there, a carried one too, and `--force` was not given |
| 4 | the answer failed its checks twice: a summary was written, or the walkthrough that was there was kept, `--force` or not |

**Output.** stderr has one JSON object a line: `phase`, and maybe `detail` and `attempt`. After a failure the last one has `phase: "error"`, `code`, `reason` and
`message`. With `--json`, stdout has `status`, `path`, `attempts`, `reasons`, `cli`, and where they apply `model`, `notes` and `toolsOff`.

## The scratch folder

- Every model call runs in a new folder of mode 0700 in the temp folder. It is removed on every way out: success, failure, cancel, timeout and a signal.
- The prompt goes in on stdin only. The model CLI leads its own process group, so stopping a run stops all of it.
- For omp the folder holds **links** to `agent.db` and `models.db` with their `-wal` and `-shm` files. No `mcp.json`, `config.yml`, extension, skill or session of
  the person's can be reached. Removing the folder never touches what a link points at.
- omp runs with `--no-tools --no-session --no-extensions --no-skills --no-rules --no-context-files --no-lsp --offline --no-judge --no-spotlight` and a settings
  overlay that turns off `dev.autoqa`, `goal.enabled`, `mcp.enableProjectConfig`, `memory.backend` and `telemetry.otlpExportEnabled`. `--no-tools` alone is **not
  enough**: it leaves MCP tools and some of omp's own on. The lists are `OMP_ARGS` and `OVERLAY` in `crates/rundr-explain/src/gen/omp.rs`.

## Which login omp may use

- A provider must have an OAuth login, or be a **custom provider**: one that the person's own `models.yml` gives models of its own. Any other is refused with
  `not-subscription`, because rundr never spends a paid API key by itself.
- `omp token <provider> --list` is read only for whether there is an account. The identity is not kept, logged or shown.
- omp's default model is the `default` role of `omp config get modelRoles`: `provider/name`, with an optional thinking level after a colon.
- A login that omp keeps elsewhere cannot be seen: at an auth broker (`OMP_AUTH_BROKER_URL`, or `auth.broker.url` in omp's settings), or under an
  `XDG_DATA_HOME` with an `omp` folder. The error says which.
- **Known gap:** when every OAuth account of a provider is unusable at that moment, omp may fall back to an API key it has stored. rundr cannot see that.

**A custom provider's credential** may come from a helper command, so its run gets the person's own `HOME` and these variables when they are set:
`AZURE_CONFIG_DIR`, `AZURE_TENANT_ID`, `AZURE_CLIENT_ID`, `AZURE_SUBSCRIPTION_ID`, `AWS_PROFILE`, `AWS_REGION`, `AWS_CONFIG_FILE`, `AWS_SHARED_CREDENTIALS_FILE`,
`CLOUDSDK_CONFIG`, `GOOGLE_CLOUD_PROJECT`, `KUBECONFIG`, `SSH_AUTH_SOCK`, and the names in `explain_env`. `HOME`, `PI_*` and `OMP_*` cannot be named there.

`models.yml` (or `models.yaml`) is read as block YAML or JSON. Written another way, rundr says that custom providers could not be told.

## How omp's tools are shown to be off

The check is made **before the diff is sent**. When it cannot be made, nothing is sent.

1. `omp --help` must list `--no-tools`, `--mode` and `--config`.
2. A probe with the same flags and the prompt "Reply with exactly: ok" must report that no tool was declared, deferred or active (`reported`).
3. When omp does not report that, the same run is made against a local endpoint on `127.0.0.1` that records the request (`loopback`). A request that carries any
   kind of tool fails.
4. After the real run its events are looked at again. A tool call or a declared tool discards the answer.

| Reason | Meaning |
|---|---|
| `tools-not-off` | a tool was declared or called; only its name is shown |
| `probe-unavailable` | the check could not be made |
| `not-subscription` | the provider has no OAuth login and is not a custom one |

**The local endpoint** (`crates/rundr-explain/src/gen/loopback.rs`):

- It is reached through a copy of `models.yml` in the scratch folder, mode 0600, with one provider `rundr-loopback` added. The person's file is never opened for
  writing.
- It answers the APIs `anthropic-messages`, `openai-completions` and `openai-responses`. A model of another API is checked as `anthropic-messages`, and the run
  says so.
- It does not cover what a gateway, or a provider's own `compat` settings, do to a request after omp built it.

This was found with omp 19.1.0 and local stand-ins, not with a real gateway.
