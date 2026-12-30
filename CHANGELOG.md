# Changelog

What changed for the people who use rundr, newest first. The text of a version is also the text of its release.

## Unreleased

- **Changes.** Moving through a diff with the keys scrolls only as far as it has to. Before, a file's header near the cursor jumped to the top of the view, and with folded files the cursor could end up outside it.
- **Changes.** Half a page down or up no longer stutters where a new file begins.

## 0.1.3

- **First start.** Without herdr-core, rundr offers to install it: one press, and your terminals open. When herdr-core is too old, one press updates it and your terminals keep running.
- **First start.** "Try again" now finds a herdr-core that was installed while rundr was open.
- **Loading marks** that come after a moment, such as the one in Changes, now really come. Some stayed invisible until something else in the window changed.
- **Changes.** The code starts higher: the tabs and the controls above it are slimmer, and the bands for unchanged lines are softer.
- **Changes.** The Overview starts at the top: the request's number is beside its title, and the branch, the author, the reviewers and the labels are right under it. The `⋯` menu is in the tabs row, in the same place in all three views.
- **Repositories** uses more of the window, and repositories with nothing open are one line at the end instead of a card each.
- **Automations.** The Automations and Activity tabs are in the page's header, and an automation shows what happened before how it is set up.
- **Changes.** The Overview says each thing once, and its sections are separated by space instead of boxes.
- **Repositories** and **Automations.** The Review buttons and the switches in the lists are quieter until you need them, and Repositories has the same frame as the other pages.
- **Selection** looks the same on tabs, spaces and automations, and the buttons for the sidebar and the side panel no longer stay lit.
- **The guide** is shorter and written for the people who use rundr.

## 0.1.2

- **Sidebar.** The line under a space is easier to read, and each state has a mark of its own: a dashed ring for a draft, a ring with a dot in review, a half-filled ring while checks run, a green check for approved, a red cross for what needs work, and a bolt for what an automation did.
- **Sidebar.** Worktrees that are folded away are counted right after the name (`2 ›`), not as a `+2` that looked like a diff.
- **Linux.** After an update, rundr opens again when it was started as a systemd user service. The version you update from does this, so it works for updates after this one: if rundr does not come back after updating to 0.1.2, open it by hand once.

## 0.1.1

- **Linux.** Installing over a rundr you built yourself now moves the launcher to the new copy too. Before, the launcher went on opening the old build.

## 0.1.0

The first release. It needs [herdr-core](https://github.com/herdrdev/herdr-core) (`hc`) on the same computer.

- **Terminals and agents.** Spaces, tabs and split panes of live terminals, which keep running when the window closes. The sidebar sorts the agents by what they are doing: needs you, done, working, idle.
- **Changes.** Read what an agent changed, leave notes and threads on lines, get a generated walkthrough, and follow the pull or merge request.
- **Files.** Browse, search and read a space's files beside the terminals.
- **Repositories.** The open requests of all your repositories, each one press away from a worktree to review it in, and a short summary of what was merged lately.
- **Automations.** Start agents on a schedule or an event, also with the window closed, and see each run.
- **Notifications** that open the terminal they are about.
- **Updates.** A newer version is one press away, and your terminals and agents keep running through it.

Downloads are for Macs with Apple silicon and for Linux on x86-64 (glibc 2.39 or newer: Ubuntu 24.04, Debian 13, Fedora 40). rundr finds and downloads newer versions by itself, and installs one when you say so.
