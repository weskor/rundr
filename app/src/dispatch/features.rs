//! The commands of the features, by name: each is handed to its feature, or to what the window does for it (its host). The names are the features' own (their `register`), so this is a match on words; the test
//! `every_command_in_the_table_reaches_its_handler` holds it to the table.

use super::Rundr;
use crate::state::Overlay;
use rundr_change::Mode;
use rundr_feature_review::traits::*;
use rundr_feature_walkthrough::traits::*;
use rundr_kernel::command::{arg, owned};
use rundr_settings::seq::Act;
use rune::Tx;
use serde_json::{Value, json};

impl Rundr {
    pub(super) fn dispatch_feature(&mut self, name: &str, a: &Value, tx: &mut Tx) {
        match name {
            "space.fold" | "folder.new" | "folder.rename" | "folder.remove" | "folder.put" | "folder.move" | "folder.shift" => {
                let r = rundr_feature_spaces::run(self, name, a);
                self.answer(r);
            }
            // The terminals' colours (Settings › Terminal › Colours): an import with no path asks for the file first.
            "terminal.colors" | "terminal.colors-import" | "terminal.colors-ghostty" => {
                if name == "terminal.colors-import" && arg(a, "path").is_none() {
                    self.over.prompt = rune::TextEdit::new("");
                    self.over.prompt.focused = true;
                    return self.open_overlay(Overlay::Prompt { title: "Import a colour scheme".into(), hint: "The path of a Ghostty theme or config, or an iTerm2 .itermcolors file".into(), command: name.into(), args: json!({}) });
                }
                if let Err(e) = rundr_feature_settings::colours::run(self, name, a) {
                    return self.fail(e);
                }
                return;
            }
            // The tools of the window (`toolbox`): frame rewind, search in files (before the Files pane's own `files.*`), dictation.
            "app.rewind" | "files.search" | "app.dictate" | "terminal.open-port" | "repositories.open" | "app.update" => {
                if let Err(e) = crate::toolbox::run(self, name, tx) {
                    return self.fail(e);
                }
                return;
            }
            // ---- the Change view
            name if name.starts_with("files.") => {
                if let Err(e) = rundr_feature_files::files_command(self, name, a, tx) {
                    return self.fail(e);
                }
                return;
            }
            "agent.open" | "agent.close" => {
                if let Err(e) = rundr_feature_agent_panel::agent_command(self, name, tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.instructions" => {
                if let Err(e) = self.open_instructions(owned(a, "space"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.generate" => {
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                let confirmed = a.get("confirmed").and_then(Value::as_bool) == Some(true);
                if let Err(e) = self.change_generate(confirmed) {
                    return self.fail(e);
                }
                return;
            }
            "change.refresh" => {
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                if let Err(e) = self.change_refresh() {
                    return self.fail(e);
                }
                return;
            }
            // `q` takes off what Escape would and, with none of it left, closes the panel; Escape with none of it left gives the keyboard back to the terminals and keeps the panel.
            "change.back" | "change.peel" => {
                let close = name == "change.back";
                let peeled = if rundr_feature_files::files_front(self).is_some() {
                    rundr_feature_files::files_back(self, close, tx)
                } else if self.change_front().is_some() {
                    if close {
                        self.change_back(tx);
                        true
                    } else {
                        self.change_peel(tx)
                    }
                } else {
                    return self.fail("no Change view is shown");
                };
                if !peeled {
                    self.side_leave(tx);
                }
                return;
            }
            "change.move" | "change.search" | "change.expand" | "change.toggle_file" | "change.mark" | "change.select" | "change.note" | "change.notes" | "change.ask" | "change.files" | "change.grep" | "change.summary" | "change.tree" => {
                let act = match name {
                    "change.move" => arg(a, "to").and_then(Act::motion),
                    "change.search" => arg(a, "to").and_then(Act::search),
                    "change.mark" => arg(a, "scope").and_then(Act::mark),
                    "change.select" => arg(a, "to").and_then(Act::select),
                    "change.note" => arg(a, "scope").and_then(Act::note),
                    "change.notes" => Some(Act::OpenNotes),
                    "change.ask" => Some(Act::Ask),
                    "change.files" => Some(Act::OpenFiles),
                    "change.grep" => Some(Act::OpenGrep),
                    "change.summary" => Some(Act::OpenSummary),
                    "change.tree" => match arg(a, "to") {
                        None | Some("toggle") => Some(Act::TreeToggle),
                        Some("focus") => Some(Act::TreeFocus),
                        _ => None,
                    },
                    "change.expand" => Some(Act::Activate),
                    _ => Some(Act::FoldFile),
                };
                let Some(act) = act else { return self.fail(format!("{name}: no such motion {:?}", arg(a, "to").or_else(|| arg(a, "scope")).unwrap_or_default())) };
                if rundr_feature_files::files_front(self).is_some() {
                    rundr_feature_files::files_act(self, act, tx);
                    return;
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_act(act, tx);
                return;
            }
            "change.note_delete" => {
                self.change_note_delete_cmd(a, tx);
                return;
            }
            "change.option" => {
                let Some(opt) = arg(a, "name").and_then(rundr_change::options::Opt::parse) else { return self.fail("change.option: name is \"whitespace\", \"tests\", \"wrap\", \"style\", \"layout\" or \"discussion\"") };
                if arg(a, "name") == Some("wrap") && let Some(space) = rundr_feature_files::files_front(self).map(str::to_owned) {
                    rundr_feature_files::files_toggle_wrap(self, &space, tx);
                    return;
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                if let Err(e) = self.change_set_option(opt, arg(a, "value"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.commits" => {
                let Some(id) = self.change_front().map(str::to_owned) else { return self.fail("no Change view is shown") };
                self.change_open_commits(&id);
                return;
            }
            "change.reload" => {
                if let Err(e) = self.change_reload_uncommitted() {
                    return self.fail(e);
                }
                return;
            }
            "sends.show_changes" | "sends.show_terminal" => {
                if let Err(e) = self.record_command(name, arg(a, "record"), tx) {
                    return self.fail(e);
                }
                return;
            }
            "sends.queue" => {
                let held = self.focused_address().and_then(|address| self.automations.as_ref()?.client.queued_for(&address)).or_else(|| {
                    let space = self.model.active_space()?;
                    let key = self.auto_workspace(space).key;
                    self.automations.as_ref()?.client.queued_in(&key).into_iter().next()
                });
                match held {
                    Some(held) => self.queue_open(&held.workspace, &held.terminal, tx),
                    None => self.toast("Nothing is queued", "Send a note or a question to an agent that is working and choose Send when it\u{2019}s idle", false, None),
                }
                return;
            }
            "change.tell_notes" => {
                self.change_tell_notes(None, tx);
                return;
            }
            "change.commit" => {
                if let Err(e) = self.change_commit_command(arg(a, "to").unwrap_or_default(), tx) {
                    return self.fail(e);
                }
                return;
            }
            "change.discussion" => {
                if arg(a, "to").is_some_and(|to| to != "unresolved") {
                    return self.fail("change.discussion: to is \"unresolved\"");
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                return self.change_discussion_jump(tx);
            }
            "change.unseen" => return rundr_feature_review::summary::show_unseen(self, tx),
            "change.overview" => {
                let Some(section) = arg(a, "section").and_then(rundr_feature_overview::Section::parse) else { return self.fail("change.overview: section is \"description\", \"discussion\", \"checks\" or \"commits\"") };
                let Some(id) = self.change_front().map(str::to_owned) else { return self.fail("no Change view is shown") };
                // The page is shown first; the jump is made once it has been laid out.
                if self.changes.get(&id).is_none_or(|v| v.mode != Mode::Overview) {
                    self.change_mode(Mode::Overview, tx);
                }
                if let Some(v) = self.changes.get_mut(&id) {
                    v.views.overview.pending = Some(section);
                }
                return;
            }
            "change.walk" => {
                let to = arg(a, "to").unwrap_or_default();
                if rundr_feature_walkthrough::playback::WalkAct::parse(to).is_none() {
                    return self.fail(format!("change.walk: no such action {to:?}: layout, layout-read, layout-play, map, steps, up, down, play, next, previous, replay, faster, slower, speed, mute, open, pan-left, pan-right, pan-up, pan-down, recentre, code-grow, code-shrink, code-auto, here"));
                }
                if self.change_front().is_none() {
                    return self.fail("no Change view is shown");
                }
                self.change_walk(to, tx);
                return;
            }
            "app.open_in" => {
                if rundr_feature_open_in::menu::open_given(self, a) { return; }
                if let Err(e) = self.open_in_command(arg(a, "with")) {
                    return self.fail(e);
                }
                return;
            }
            "worktree.new" => {
                if let Err(e) = self.open_worktree(owned(a, "space")) {
                    return self.fail(e);
                }
                return;
            }
            other => return self.fail(format!("command {other:?} is listed but not handled")),
        }
        self.sync(tx);
    }
}
