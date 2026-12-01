//! Reading: folders and files, each on a worker, and what lands in the pane when they are back.
//!
//! A job is a function that makes its answer without touching the window (`work`) and a function that puts the answer in (`land`, on the UI thread, with
//! the answer): [`Rundr::files_job`] runs the first on a thread of its own and posts the second, or, for a scene or a test (`Files.inline`), runs both at
//! once. Every answer carries the number of the ask it is for, and one that is not the current ask of its folder or tab is dropped.
//!
//! - A folder is listed when it is opened, by `list::list`; the first listing is the root's, when the pane opens.
//! - A file is read by [`file`]: resolved inside the folder (a link that leaves it comes back as [`Loaded::Outside`] to be asked about), read to its cap,
//!   decoded and prepared (lines split, highlighted chunks, a table parsed, a picture's bytes kept) all on the worker; the answer is put in the tab.

use super::kind::Kind;
use super::list::{self, Listing};
use super::safe::{self, Got, Place, Refusal};
use super::tabs::{Body, Notice, Pic, Stamp};
use super::tree::Dir;
use crate::state::Rundr;
use opencode_code_view::Prepared;
use opencode_code_view::data::Table;
use opencode_code_view::prepared::Prior;
use rune::Tx;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a worker brings back to land in a pane.
pub type Land = Box<dyn FnOnce(&mut Rundr, &mut Tx) + Send>;

/// What a worker brings back that may find nothing new: it lands, and says whether it changed anything the pane draws.
pub type Check = Box<dyn FnOnce(&mut Rundr, &mut Tx) -> bool + Send>;

/// What a read of a file found.
pub enum Loaded {
    /// Text, split into lines (and a table made of it, or the picture an SVG's bytes are).
    Text { prepared: Box<Prepared>, stamp: Stamp, table: Option<Arc<Table>>, svg: Option<Vec<u8>> },
    Image { bytes: Vec<u8>, stamp: Stamp },
    Binary { size: u64, stamp: Stamp },
    TooLarge { size: u64, stamp: Stamp },
    Missing,
    Refused(String),
    Failed(String),
    /// A link that leaves the folder, not yet allowed: where it goes.
    Outside(PathBuf),
}

/// An answer, and where the file really is when that is outside the folder.
pub struct Done {
    pub loaded: Loaded,
    pub outside: Option<PathBuf>,
}

fn stamp(real: &Path) -> Stamp {
    let meta = fs::metadata(real).ok();
    Stamp { len: meta.as_ref().map_or(0, fs::Metadata::len), modified: meta.and_then(|m| m.modified().ok()) }
}

/// Reads the file `rel` under `root` (or the confirmed `real` path of a link that leaves it) as a `kind`: all the work proportional to its size is here.
pub fn file(root: &Path, rel: &str, real: Option<&Path>, allow: bool, kind: Kind, prior: Prior) -> Done {
    let plain = |loaded| Done { loaded, outside: None };
    let (path, outside) = match real {
        Some(r) => match safe::check_real(r) {
            Ok(()) => (r.to_path_buf(), Some(r.to_path_buf())),
            Err(e) => return plain(refusal(e)),
        },
        None => match safe::resolve(root, rel) {
            Ok(Place::Inside(p)) => (p, None),
            Ok(Place::Outside(p)) if allow => (p.clone(), Some(p)),
            Ok(Place::Outside(p)) => return plain(Loaded::Outside(p)),
            Err(e) => return plain(refusal(e)),
        },
    };
    let stamp = stamp(&path);
    let loaded = match safe::read(&path, kind.cap()) {
        Err(e) => Loaded::Failed(e.to_string()),
        Ok(Got::TooLarge(size)) => Loaded::TooLarge { size, stamp },
        Ok(Got::Bytes(bytes)) if kind == Kind::Image => Loaded::Image { bytes, stamp },
        Ok(Got::Bytes(bytes)) if safe::binary(&bytes) => Loaded::Binary { size: bytes.len() as u64, stamp },
        Ok(Got::Bytes(bytes)) => {
            let svg = (kind == Kind::Svg).then(|| bytes.clone());
            let text = String::from_utf8(bytes).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned());
            let table = matches!(kind, Kind::Table(_)).then(|| Table::parse(rel, &text).map(Arc::new)).flatten();
            Loaded::Text { prepared: Box::new(Prepared::new(text, None, prior)), stamp, table, svg }
        }
    };
    Done { loaded, outside }
}

fn refusal(e: Refusal) -> Loaded {
    match e {
        Refusal::Missing => Loaded::Missing,
        other => Loaded::Refused(other.words()),
    }
}

impl Rundr {
    /// Runs `work` on a worker and `land`s what it made on the UI thread, or both at once where the pane's jobs are inline.
    pub fn files_job(&mut self, name: &'static str, tx: &mut Tx, work: impl FnOnce() -> Land + Send + 'static) {
        if self.files.inline || crate::scenes::requested() {
            let land = work();
            land(self, tx);
        } else {
            self.host.spawn(name, move |host| {
                let land = work();
                host.post(move |s: &mut Rundr, tx: &mut Tx| land(s, tx));
            });
        }
    }

    /// [`Self::files_job`] for a look that usually finds nothing new (the freshness pass every two seconds): a landing that changed nothing the pane draws
    /// asks for no frame (`AppHandle::update_if`). True when the job was inline (a scene or a test) and what it landed changed something.
    pub fn files_check(&mut self, name: &'static str, tx: &mut Tx, work: impl FnOnce() -> Check + Send + 'static) -> bool {
        if self.files.inline || crate::scenes::requested() {
            let land = work();
            land(self, tx)
        } else {
            self.host.spawn(name, move |host| {
                let land = work();
                host.handle.update_if(move |s: &mut Rundr, tx: &mut Tx| {
                    tx.animated();
                    land(s, tx)
                });
            });
            false
        }
    }

    /// What the pane does when it first opens: the root folder, the folders that were open, and git's status.
    pub fn files_start(&mut self, space: &str, tx: &mut Tx) {
        self.files_ensure_dir(space, "", tx);
        let open: Vec<String> = self.files.panes.get(space).map(|p| p.tree.expanded.iter().cloned().collect()).unwrap_or_default();
        for dir in open {
            self.files_ensure_dir(space, &dir, tx);
        }
        self.files_status(space, tx);
    }

    /// Reads the folder `rel` of the pane if it is not read (or being read).
    pub fn files_ensure_dir(&mut self, space: &str, rel: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        if !pane.tree.wants(rel) {
            return;
        }
        let n = pane.tree.ask();
        pane.tree.dirs.insert(rel.to_owned(), Dir::Loading(n));
        let (root, hidden, ignored) = (pane.root.clone(), pane.tree.show_hidden, pane.tree.show_ignored);
        let (space, rel) = (space.to_owned(), rel.to_owned());
        self.files_job("rundr-files-list", tx, move || {
            let listed = list::list(&root, &rel, hidden, ignored);
            Box::new(move |s: &mut Rundr, tx: &mut Tx| s.files_listed(&space, &rel, n, listed, tx))
        });
    }

    /// A folder's listing is back.
    pub fn files_listed(&mut self, space: &str, rel: &str, n: u64, listed: Result<Listing, String>, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        if !matches!(pane.tree.dirs.get(rel), Some(Dir::Loading(m)) if *m == n) {
            return;
        }
        let need = match listed {
            Ok(listing) => pane.tree.landed(rel, listing),
            Err(why) => {
                pane.tree.dirs.insert(rel.to_owned(), Dir::Failed(why));
                // A folder that was open and is not there any more is not open.
                if !rel.is_empty() {
                    pane.tree.expanded.remove(rel);
                }
                pane.tree.rebuild();
                Vec::new()
            }
        };
        for dir in need {
            self.files_ensure_dir(space, &dir, tx);
        }
        self.files_remember(space);
    }

    /// Asks git for the folder's changes (the letters and the marks on folders).
    pub fn files_status(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get(space) else { return };
        let root = pane.root.clone();
        let space = space.to_owned();
        self.files_job("rundr-files-status", tx, move || {
            let status = list::status(&root);
            Box::new(move |s: &mut Rundr, _tx: &mut Tx| {
                if let Some(pane) = s.files.panes.get_mut(&space) {
                    pane.status = status;
                }
            })
        });
    }

    /// Opens `path` (relative to the space's folder) in the pane, at `line` if given: its tab is shown (pinned when `pin`), a new tab is read, the tree
    /// opens the folders above it and marks it. The pane itself opens if it is not. `outside`: the person said a link that leaves the folder may be read.
    pub fn files_open_path(&mut self, space: &str, path: &str, line: Option<u32>, pin: bool, outside: bool, tx: &mut Tx) -> Result<(), String> {
        if !safe::plain(path) || path.is_empty() {
            return Err(Refusal::Escapes.words());
        }
        let was_front = self.files_front() == Some(space);
        if !was_front || !self.files.panes.contains_key(space) {
            self.open_files(Some(space.to_owned()), tx)?;
        }
        // With the preview tab off in the settings every file opens kept, in a tab of its own.
        let pin = pin || !self.settings.files_preview;
        let wrap = self.settings.files_wrap;
        let Some(pane) = self.files.panes.get_mut(space) else { return Err("the Files pane did not open".to_owned()) };
        let (i, created) = pane.tabs.open(path, None, pin, true);
        pane.tree.shown = Some(path.to_owned());
        let need = pane.tree.reveal(path);
        pane.tree.model.select(path);
        pane.focus = super::Focus::Viewer;
        let tab = &mut pane.tabs.list[i];
        tab.doc.set_wrap(wrap);
        if let Some(line) = line {
            tab.goto = Some(line);
            tab.pinned |= pin;
        }
        let reload = !created && line.is_some() && matches!(tab.body, Body::Text | Body::Table(_));
        for dir in need {
            self.files_ensure_dir(space, &dir, tx);
        }
        if created {
            self.files_read(space, path, outside, tx);
        }
        if reload {
            self.files_follow_now(space, tx);
        }
        tx.blur();
        Ok(())
    }

    /// Opens a file by its absolute path, as a link in a terminal or the Changes view's menu gives it: it is made relative to the space's folder, or the
    /// answer says why not.
    pub fn files_open_abs(&mut self, space: &str, abs: &Path, line: Option<u32>, tx: &mut Tx) -> Result<(), String> {
        let rel = self.files_rel_of(space, abs).ok_or_else(|| "that file is not in this space's folder".to_owned())?;
        self.files_open_path(space, &rel, line, false, false, tx)
    }

    /// Reads the tab of `path` again, or for the first time: its answer lands in it.
    pub fn files_read(&mut self, space: &str, path: &str, outside: bool, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let Some(i) = pane.tabs.find(path) else { return };
        let n = pane.tree.ask();
        let root = pane.root.clone();
        let tab = &mut pane.tabs.list[i];
        tab.serial = n;
        let (rel, real, kind, prior) = (tab.path.clone(), tab.real.clone(), tab.kind, tab.doc.prior());
        let (space, path) = (space.to_owned(), path.to_owned());
        self.files_job("rundr-files-read", tx, move || {
            let done = file(&root, &rel, real.as_deref(), outside, kind, prior);
            Box::new(move |s: &mut Rundr, tx: &mut Tx| s.files_read_landed(&space, &path, n, done, tx))
        });
    }

    /// A file's read is back: it is put in its tab, if the tab is still waiting for this read.
    pub fn files_read_landed(&mut self, space: &str, path: &str, n: u64, done: Done, tx: &mut Tx) {
        let wrap = self.settings.files_wrap;
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let Some(i) = pane.tabs.find(path) else { return };
        if pane.tabs.list[i].serial != n {
            return;
        }
        // A link that leaves the folder is asked about before a byte of it is shown: its tab goes, and the question comes.
        if let Loaded::Outside(real) = &done.loaded {
            let real = real.clone();
            let line = pane.tabs.list[i].goto;
            pane.tabs.list.remove(i);
            pane.tabs.active = (!pane.tabs.list.is_empty()).then(|| i.min(pane.tabs.list.len() - 1));
            self.files_ask_outside(space, path, &real, line);
            return;
        }
        let images = &self.files.images;
        let tab = &mut pane.tabs.list[i];
        if done.outside.is_some() {
            tab.real = done.outside;
        }
        tab.notice = None;
        match done.loaded {
            Loaded::Text { prepared, stamp, table, svg } => {
                tab.doc.refresh(*prepared);
                tab.doc.set_wrap(wrap);
                tab.stamp = Some(stamp);
                tab.body = match (table, svg) {
                    (Some(table), _) => Body::Table(table),
                    (None, Some(bytes)) => Body::Picture(Pic { bytes: bytes.len() as u64, image: images.load(bytes), svg: true }),
                    (None, None) => Body::Text,
                };
            }
            Loaded::Image { bytes, stamp } => {
                tab.stamp = Some(stamp);
                tab.body = Body::Picture(Pic { bytes: bytes.len() as u64, image: images.load(bytes), svg: false });
            }
            Loaded::Binary { size, stamp } => {
                tab.stamp = Some(stamp);
                tab.body = Body::Binary(size);
            }
            Loaded::TooLarge { size, stamp } => {
                tab.stamp = Some(stamp);
                tab.body = Body::TooLarge(size);
            }
            Loaded::Missing => tab.body = Body::Missing,
            Loaded::Refused(why) => tab.body = Body::Refused(why),
            Loaded::Failed(why) => tab.body = Body::Failed(why),
            Loaded::Outside(_) => {}
        }
        self.files_follow_now(space, tx);
    }

    /// The pane is told a line to go to once the file is drawn: `path:line`.
    pub fn files_follow_now(&mut self, space: &str, tx: &mut Tx) {
        let Some(pane) = self.files.panes.get_mut(space) else { return };
        let Some(tab) = pane.tabs.shown_mut() else { return };
        if let (Some(line), true, Body::Text | Body::Table(_) | Body::Picture(Pic { svg: true, .. })) = (tab.goto, tab.laid.get(), &tab.body) {
            tab.goto = None;
            let key = format!("{}-scroll", tab.key());
            tab.doc.set_mark(Some(line));
            tab.doc.scroll_to_line(&key, line, false, tx);
        }
    }

    /// The window's turn for the lines the panes were asked to go to: those whose code view is on the screen now.
    pub fn files_follow(&mut self, tx: &mut Tx) -> bool {
        let Some(space) = self.files_front().map(str::to_owned) else { return false };
        let waiting = self.files.panes.get(&space).and_then(|p| p.tabs.shown()).is_some_and(|t| t.goto.is_some() && t.laid.get());
        if waiting {
            self.files_follow_now(&space, tx);
        }
        waiting
    }

    /// Reads the pane's tab `i` again, because the person asked ("Reload"), keeping where they are in it.
    pub fn files_reload(&mut self, space: &str, path: &str, tx: &mut Tx) {
        if let Some(tab) = self.files.panes.get_mut(space).and_then(|p| p.tabs.find(path).map(|i| &mut p.tabs.list[i])) {
            if tab.notice == Some(Notice::Gone) {
                return;
            }
            tab.notice = None;
        }
        self.files_read(space, path, false, tx);
    }
}
