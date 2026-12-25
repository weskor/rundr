<div align="center">

<img src="app/assets/app-icon/rundr.svg" alt="" width="112">

# rundr

**A desktop home for your coding agents: watch them work, and read what they changed.**

[Download](https://github.com/weskor/rundr/releases) ·
[Guide](docs/guide.md) ·
[Changelog](CHANGELOG.md) ·
[Contributing](CONTRIBUTING.md)

</div>

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/window-dark.webp">
  <img alt="rundr: the spaces and agents at the left, an agent's terminal in the middle, and what it changed at the right" src="docs/images/window-light.webp">
</picture>

Run several coding agents at once and you lose track: which one is waiting for you, which one is done, and what did it actually change? rundr puts them in one window. Every agent runs in a real terminal, sorted by whether it needs
you, and its changes open right beside it. Terminals keep running when you close the window.

It works with the agents you already use, such as Claude Code, Codex, OpenCode and Gemini. rundr is a client for [herdr-core](https://github.com/herdrdev/herdr-core), which runs the terminals.

## What it does

- **Agents at a glance.** The sidebar groups them: needs you, done, working, idle. A notification takes you to the right terminal.
- **Review beside the terminal.** Read the diff, leave notes on lines and send them to the agent.
- **Repositories, files and worktrees.** Browse a space's files, start a worktree for a branch, and split terminals as you like.
- **Yours to shape.** 47 colour themes in light and dark, every shortcut can be changed, and there is a command palette for everything.

### A walkthrough instead of a wall of diff

A model orders a change into steps, explains each one and draws how the parts fit, with the code next to the words. It can read it to you on a Mac.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/walkthrough-dark.webp">
  <img alt="A walkthrough: the steps at the left, the explanation with a diagram and the code at the right" src="docs/images/walkthrough-light.webp">
</picture>

### Every open request in one place

See the open pull and merge requests of all your repositories, check one out in a worktree with one press, and catch up on what was merged. It reads GitHub and GitLab through `gh` and `glab`.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/repositories-dark.webp">
  <img alt="The Repositories page: the requests that need you, then each repository's, with a summary of what was merged" src="docs/images/repositories-light.webp">
</picture>

### Automations

When a pipeline fails, tell the agent that owns the branch. Every weekday at nine, ask for a summary. Automations keep running with the window closed, and each run is kept so you can see what happened.

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/images/automations-dark.webp">
  <img alt="The Automations page: the automations at the left, one of them with what it did at the right" src="docs/images/automations-light.webp">
</picture>

## Install

Get rundr from the [releases page](https://github.com/weskor/rundr/releases):

- **macOS** (Apple silicon): open the `.dmg` and drag rundr to Applications.
- **Linux** (x86-64, glibc 2.39 or newer: Ubuntu 24.04, Debian 13, Fedora 40): unpack the archive and let rundr install itself, in `~/.local/lib/rundr`. Then start it from your launcher or a terminal.

  ```sh
  mkdir rundr-download && tar -xf rundr-*-linux-x86_64.tar.zst -C rundr-download
  rundr-download/bin/rundr --install-linux && rm -r rundr-download
  ```

rundr needs [herdr-core](https://github.com/herdrdev/herdr-core), which keeps your terminals. If you do not have it, rundr offers to install it when it starts. Or do it yourself:

```sh
curl -fsSL https://releases.herdr.dev/core/install.sh | sh
```

rundr looks for a newer version every few hours and installs it when you say so; Settings › Updates turns that off.

Or build it yourself. You need Rust and [mise](https://mise.jdx.dev) (or Zig 0.16); the first build takes several minutes.

```sh
git clone https://github.com/weskor/rundr && cd rundr
scripts/install-app.sh
```

rundr is young: expect rough edges, and please [report them](https://github.com/weskor/rundr/issues).

## Documentation

| | |
|---|---|
| [Guide](docs/guide.md) | everything rundr does, part by part |
| [Automations](docs/automations.md) | triggers, conditions, actions and the command line |
| [Agent panel](docs/agent-panel.md) and [skills](docs/skills.md) | how an agent shows you a page or asks you a question |
| [Development](docs/development.md) | building, checking and releasing |
| [Architecture](docs/architecture.md) and [design system](docs/design-system.md) | how the code and the window are put together |

## Contributing

Bug reports, ideas and pull requests are welcome. [CONTRIBUTING.md](CONTRIBUTING.md) says how to start; security problems go through [SECURITY.md](SECURITY.md).

## Thanks

rundr stands on [herdr](https://github.com/herdrdev), [Rune](https://github.com/anomalyco/rune), [OpenCode](https://github.com/anomalyco/opencode-rune), whose interface much of the window is adapted from, and [Ghostty](https://github.com/ghostty-org/ghostty)'s terminal core.

## Licence

[MIT](LICENSE). What rundr takes from others is listed in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
