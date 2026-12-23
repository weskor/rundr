# Contributing

Thank you for wanting to help. Small fixes can go straight to a pull request. For a new feature or a change in how something works, please open an issue first, so you don't build something that won't be merged.

## Getting started

```sh
cargo build -p rundr --features dev   # the first build takes several minutes
scripts/test.sh fast                  # the tests to run while you work
scripts/look.sh --changed             # draws the parts of the window you changed, dark and light, into a folder
```

You need Rust and [mise](https://mise.jdx.dev) (or Zig 0.16). [docs/development.md](docs/development.md) has the details, and [AGENTS.md](AGENTS.md) says which crate holds what.

Trying your build next to the rundr you use? Give it a core session and settings of its own:

```sh
HC_SESSION=rundr-dev RUNDR_HOME=$(mktemp -d) cargo run -p rundr
```

## Before you open a pull request

- Run `scripts/test.sh gate`: the tests, the linter and the project's own rules. It takes a few minutes.
- If the window looks different, add a picture before and after.
- If people will notice the change, add a line to [CHANGELOG.md](CHANGELOG.md) and update the docs.
- Keep it to one subject, and say why in the description.

You may use a coding agent. You are still the author: read what it wrote, and be able to explain it.

## Reporting a bug

Open an issue with what you did, what you expected and what happened. `rundr --version`, your system and a screenshot help most. Check a screenshot for private code or names first.

By contributing you agree that your work is under the [MIT licence](LICENSE).
