//! Syntax colour for the kit's view, lexed off the UI thread. The kit asks a provider for a line's colours while it builds its rows; a line whose chunk is not lexed yet is drawn plain and asked for, once.
//! The asks of a build are handed to one worker afterwards (`Highlights::dispatch`, from the view), which lexes them with `HighlightChunk::lines_worker` and posts one message back through the window's
//! own way back (`Effects::spawn`): the message is the redraw, so the colour arrives with one frame for what came and none after (an idle window draws no frames: the kit has no "highlights arrived"
//! signal of its own, the post is it).

use crate::prelude::*;
use opencode_code_view::{CHUNK_LINES, HighlightChunk};
use rune_kit::diff::{DiffHighlightProvider, FileDiff, LineRef, ProvidedHighlights, Side};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};

/// A chunk of 128 lines of one side of one file.
type Key = (usize, Side, u32);

#[derive(Default)]
pub struct Highlights {
    /// The chunks that have been lexed.
    done: Arc<Mutex<HashMap<Key, Arc<HighlightChunk>>>>,
    /// The chunks that were asked for, and those of them not handed to the worker yet.
    asked: RefCell<HashSet<Key>>,
    queue: RefCell<Vec<Key>>,
}

impl Highlights {
    fn chunk(&self, file: usize, at: LineRef) -> Option<Arc<HighlightChunk>> {
        let key = (file, at.side, (at.line.max(1) - 1) / CHUNK_LINES);
        let found = self.done.lock().expect("the highlight map").get(&key).cloned();
        if found.is_none() && self.asked.borrow_mut().insert(key) {
            self.queue.borrow_mut().push(key);
        }
        found
    }

    /// Hands what the last build asked for to a worker, and tells the view of `space` when it is done. Nothing is spawned when nothing was asked for.
    pub fn dispatch<H: ReviewHost>(&self, s: &H, space: &str, files: &[FileDiff]) {
        let want = std::mem::take(&mut *self.queue.borrow_mut());
        if want.is_empty() {
            return;
        }
        let mut sources: HashMap<usize, FileDiff> = HashMap::new();
        for &(f, _, _) in &want {
            if let Some(file) = files.get(f) {
                sources.entry(f).or_insert_with(|| file.clone());
            }
        }
        let (done, space) = (self.done.clone(), space.to_owned());
        s.spawn(
            "rundr-diff-highlight",
            Box::new(move |post| {
                for (f, side, chunk) in want {
                    let Some(file) = sources.get(&f) else { continue };
                    let first = chunk * CHUNK_LINES + 1;
                    let built = HighlightChunk::lines_worker(opencode_code_view::lang_for_path(file.path()), first, first + CHUNK_LINES - 1, |m| file.line_text(LineRef::new(side, m)).unwrap_or(""));
                    done.lock().expect("the highlight map").insert((f, side, chunk), built);
                }
                // The post is the redraw: a row whose chunk arrived asks again by its own `line_version`, so the kit's revision is not bumped (that rebuilds every row in view, whatever it holds).
                post(Box::new(move |s: &mut H, _| {
                    let _ = s.view_mut(&space);
                }));
            }),
        );
    }
}

impl DiffHighlightProvider for Highlights {
    fn line_version(&self, file: usize, at: LineRef) -> u64 {
        self.chunk(file, at).map_or(0, |c| c.line_hash(((at.line.max(1) - 1) % CHUNK_LINES) as usize) | 1)
    }

    fn line_highlights(&self, file: usize, at: LineRef, _text: &str) -> ProvidedHighlights {
        match self.chunk(file, at) {
            Some(c) => ProvidedHighlights { runs: c.line_highlights(((at.line.max(1) - 1) % CHUNK_LINES) as usize), pending: false },
            None => ProvidedHighlights { runs: Vec::new(), pending: true },
        }
    }
}
