# Where the `gh` review-thread fixtures come from

`graphql_threads_cli_14952.json` and `graphql_threads_cli_15081.json` are real answers of this machine's `gh` 2.104.0 to the review-thread query
of `forge::discussions` (`gh api graphql -f query=… -f owner=cli -f name=cli -F number=<n>`; read-only), for pull requests of
<https://github.com/cli/cli> (MIT licence, Copyright (c) GitHub, Inc.).

| File | Pull request | What it keeps |
|---|---|---|
| `graphql_threads_cli_14952.json` | cli/cli #14952 | four of its seven threads: one not outdated whose line moved since it was made (`line` 243, `originalLine` 165, the commit it stands at is the head), two outdated (one with `line: null`, one still carrying a `line` at a commit that is neither the head nor the first) and one more on a range |
| `graphql_threads_cli_15081.json` | cli/cli #15081 | two of its six threads: an unresolved one on a range (`startLine` 33, `line` 35) and a resolved one |

Trimmed to those threads, comment bodies cut to 140 characters. The logins of people are reduced to their first letter and `…`; bots keep theirs.
