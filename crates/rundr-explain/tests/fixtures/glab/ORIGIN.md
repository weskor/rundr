# Where these `glab` fixtures come from

glab is not installed on the machine these tests are written on, so there is no run of a real `glab` here. These files are the closest thing
to one: the data t3code's tests feed to its `glab` readers, turned into JSON files (and, for `glab auth status` and `glab`'s stderr, text files)
with nothing added to what the readers need. t3code runs `glab` in production, and its tests are written from what `glab` and GitLab printed.

Source: t3code, <https://github.com/pingdotgg/t3code>, MIT licence, Copyright (c) 2026 T3 Tools Inc. (read at `/var/tmp/t3code`,
`packages/source-control-gitlab/src/server/`). Taken as data, not as code.

| File | t3code file and test |
|---|---|
| `mr_list_open.json` | `gitLabMergeRequestJson.test.ts`, `decodeMergeRequestListJson` "reads a merge request as a change request" (two rows; the project ids are added) |
| `mr_list_fork_and_own.json` | `GitLabCli.test.ts` "retries oversized MR lists with smaller pages without losing same-named branches" (a fork's row and the project's own) |
| `mr_list_malformed_row.json` | `gitLabMergeRequestJson.test.ts` "skips a malformed row but still counts it" |
| `mr_view_closed_fork.json` | `GitLabCli.test.ts` "parses merge request view output" |
| `mr_view_pipeline_success.json` | `gitLabMergeRequestJson.test.ts` `decodeMergeRequestDetailJson` "reads the description, file count and pipeline" |
| `mr_view_need_rebase_running.json` | same file, "preserves a required rebase while CI is running or successful" |
| `mr_view_legacy_wip_conflicts.json` | same file, "reads the legacy draft flag" and "calls a conflicted merge request conflicting even while the merge check is pending" (joined) |
| `graphql_fingerprint.json` | same file, `decodeMergeRequestWatchFingerprintJson` (`read({})`) |
| `graphql_no_merge_request.json` | same file, "answers null when GitLab returned no merge request" |
| `graphql_project_not_visible.json` | same file, "answers nothing for a project the token cannot see" |
| `graphql_refused.json` | `GitLabPullRequestCli.test.ts`, the `errors` answer ("Field unknown") |
| `graphql_stages.json` | `gitLabMergeRequestJson.test.ts` `decodePipelineStageChecksJson` "shows every job under its stage" |
| `auth_status_*.txt` | `gitLabDiscovery.test.ts` (what `glab auth status`, `--all` and `--hostname` print) |
| `stderr_*.txt` | `GitLabCli.test.ts` (`classifyFailure` cases, the not-found and rate-limit failures) and `gitLabDiscovery.test.ts` |
| `discussions_mixed.json` | `GET projects/:id/merge_requests/:iid/discussions` (GitLab's documented discussions API, NOT run against a real GitLab): `GitLabPullRequestCli.test.ts` "reads a positioned discussion at its line and an overview discussion as a thread and a finding" (`abc123`, `def456`, `ghi789`, `jkl012`, `file789`: taken as written, shas lengthened to 40 characters) and the `line_range` of its submit-review test (`range01`); `image456`, `old001`, the system notes and the odd rows are written from the documented fields |

`stderr_forbidden.txt` is the one text taken from t3code's `GitLabPullRequestCli.test.ts` ("403 Forbidden"): `glab` prints it for a refused
read, and it is none of the kinds the watcher stops or pauses for.

What these cannot show: that a given GitLab version accepts the GraphQL fields rundr asks beyond t3code's (`discussions`, `Note.createdAt`,
`reviewers.mergeRequestInteraction.approved`), or what a real `glab` exits with. Nothing here has run against a real GitLab.

## Sending a review (`forge/post.rs`, `tests/forge_post.rs`)

Nothing below was run against a real GitLab or a real `glab`; the tests send to the fake `glab` of `tests/common/shim.rs` only.

| File | Where it comes from |
|---|---|
| `mr_view_diff_refs.json` | `glab mr view --output json` of an open request with the `diff_refs` GitLab's merge request object carries: t3code's `GitLabPullRequestCli.test.ts` "sends a review as its comments, then its summary, then the verdict" (`iid: 7`, `title`, `web_url`, `source_branch: "feat"`, `target_branch: "main"`, `diff_refs: { base_sha, head_sha, start_sha }`, shas lengthened to 40 characters and `sha`, `state` added from the documented merge request fields) |
| `draft_note_created.json` | what `POST …/draft_notes` answers: the example of GitLab's Draft Notes API page (docs.gitlab.com/api/draft_notes), taken as written (the test sets `id`) |
| `draft_notes_list_one.json` | the same page's `GET …/draft_notes` example, taken as written |

t3code does not use draft notes (its `submitReview` posts to `/discussions` one comment at a time); the shapes of the draft calls are GitLab's documented ones, and
the position fields (`base_sha`, `head_sha`, `start_sha`, `position_type: "text"`, `old_path`, `new_path`, `new_line`/`old_line`, `line_range` with `line_code`) are
t3code's, whose fixture lines (an added line 12 after a removed one: old counter 11, the context line 9/10, a file hash that is the sha1 of the path) are the
tests' expected `line_range`.

`transcript_five_notes.txt` and `transcript_fail_at_3.txt` are not t3code's: they are what the fake `glab` was asked (argument vectors and the JSON bodies on stdin, in order) by `tests/forge_post.rs` for a five-note
review and for one whose third draft cannot be made, written by that test (`RUNDR_UPDATE_TRANSCRIPTS=1` writes them again) and compared with it on every run.
