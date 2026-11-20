// The renderer's one store (zustand). Shell-owned; both modes read and act through it.
//
// Reading
//   const mode = useStore((s) => s.mode);          one field per selector keeps re-renders narrow
//   useStore.getState().markSeen(...)              outside React, and inside key handlers
//
// State
//   data            SessionData | null   the open change: change, diff, walkthrough, dwellMs
//   mode            'start' | 'walkthrough' | 'review'
//   coverage        CoverageFile         live copy, saved 150 ms after the last change
//   notes           NotesFile            live copy, saved the same way
//   overlay         null | 'help' | 'command' | 'confirm' | 'generate'      (shell renders these)
//                        | 'notes' | 'fuzzy' | 'grep' | 'search' | 'composer' (Review renders these)
//   reviewTarget    { hunkId, lineIdx, nonce } | null   where Review should put its cursor; a new
//                   nonce means "go there again", even when hunkId and lineIdx are unchanged
//   walk            { step, playing, arrival }   arrival: 'initial' | 'manual' | 'auto'
//   generating      GenerateRun | null   a generator run in flight, with its progress lines
//   toast           Toast | null
//   confirm         ConfirmRequest | null   what the confirm overlay asks
//   status          { position, hint }   the mode's own text for the status line
//   opening, openError                   start screen feedback for openSession
//
// Actions
//   openSession(spec)             open a change; lands in Walkthrough when one exists, else Review
//   setMode(mode)                 leaving Walkthrough pauses playback; arrival is left as it was
//   markSeen(hunkId, lineIdxs, via)   via: 'review' | 'walkthrough'; context-line indices are dropped
//   toggleMarked(hunkIds)         one id for `m`, a file's ids for `M` (all marked → all unmarked)
//   addNote(draft) → Note, updateNote(id, body), deleteNote(id)
//   jumpToHunk(hunkId, lineIdx)   sets reviewTarget, closes any overlay, switches to Review
//   gotoStep(i, arrival)          'manual' | 'auto'; i is clamped to the walkthrough's steps
//   setPlaying(p)                 play on an 'initial' step turns it 'manual'
//   openOverlay(o), closeOverlay()
//   askConfirm(request)           opens the confirm overlay; `y` runs request.run, Enter never does
//   requestGenerate()             the only way to start the generator, see below
//   cancelGenerate()              stops the run; the walkthrough on disk is untouched
//   exportNotes(name?)            name is a file name inside the session dir, default notes.md
//   showToast(text, kind?), dismissToast()
//   setStatus({ position?, hint? })   cleared on every mode change
//   flush()                       save pending coverage and notes now; main calls it before close
//
// Helpers
//   hasFocus()                    the one focus test for dwell timers (tests can force it true)
//   getHunk(hunkId)               hunk lookup in the open diff
//   useCoverageSummary()          summarize(diff, coverage), computed once per change of either
//
// Generating: requestGenerate() calls generate({ force: false }). When main rejects with code 3
// (a walkthrough exists) the "Replace walkthrough" confirm opens; only `y` or its button calls
// generate({ force: true }). No key binding anywhere reaches `force` another way.
//
// Mounting: once a session is open, Walkthrough and Review both stay mounted and the inactive one
// is `hidden`, so cursors and scroll positions survive a mode switch. Gate timers on `mode`.

import { create } from 'zustand';
import { EMPTY_COVERAGE, markSeenIn, summarize, toggleMarkedIn, type CoverageSummary, type SeenVia } from '../../shared/coverage';
import { isGenerateRejection, type GenerateProgress } from '../../shared/ipc';
import type { ChangeSpec, CoverageFile, DiffModel, Hunk, HunkId, Note, NotesFile, SessionData } from '../../shared/types';
import { emr, errorMessage } from './emr';

export type Mode = 'start' | 'walkthrough' | 'review';
export type Overlay =
  | null
  | 'help' | 'command' | 'confirm' | 'generate'
  | 'notes' | 'fuzzy' | 'grep' | 'search' | 'composer';
export type Arrival = 'initial' | 'manual' | 'auto';
export interface WalkState { step: number; playing: boolean; arrival: Arrival }
export interface ReviewTarget { hunkId: HunkId; lineIdx: number; nonce: number }
export interface GenerateRun {
  force: boolean;
  startedAt: number;                 // Date.now() when the run began
  progress: GenerateProgress[];      // every progress line so far, oldest first
  cancelling: boolean;
  revealed: boolean;                 // the progress overlay has been opened for this run
}
export interface Toast { id: number; kind: 'info' | 'error'; text: string }
export interface ConfirmRequest {
  title: string;                     // names the action: "Replace walkthrough"
  body: string;
  action: string;                    // the confirm button's label, the same action
  run: () => void;
}
export interface StatusText { position: string; hint: string }
export type NoteDraft = Pick<Note, 'hunkId' | 'path' | 'scope' | 'lineIdx' | 'oldNo' | 'newNo' | 'quote' | 'body'>;

export interface State {
  data: SessionData | null;
  mode: Mode;
  coverage: CoverageFile;
  notes: NotesFile;
  overlay: Overlay;
  reviewTarget: ReviewTarget | null;
  walk: WalkState;
  generating: GenerateRun | null;
  toast: Toast | null;
  confirm: ConfirmRequest | null;
  status: StatusText;
  opening: boolean;
  openError: string | null;

  openSession(spec: ChangeSpec): Promise<void>;
  setMode(mode: Mode): void;
  markSeen(hunkId: HunkId, lineIdxs: readonly number[], via: SeenVia): void;
  toggleMarked(hunkIds: readonly HunkId[]): void;
  addNote(draft: NoteDraft): Note;
  updateNote(id: string, body: string): void;
  deleteNote(id: string): void;
  jumpToHunk(hunkId: HunkId, lineIdx: number): void;
  gotoStep(i: number, arrival: 'manual' | 'auto'): void;
  setPlaying(playing: boolean): void;
  openOverlay(overlay: Exclude<Overlay, null>): void;
  closeOverlay(): void;
  askConfirm(request: ConfirmRequest): void;
  requestGenerate(): Promise<void>;
  cancelGenerate(): Promise<void>;
  exportNotes(name?: string): Promise<void>;
  showToast(text: string, kind?: Toast['kind']): void;
  dismissToast(): void;
  setStatus(status: Partial<StatusText>): void;
  flush(): Promise<void>;
}

const SAVE_DEBOUNCE_MS = 150;
const INITIAL_WALK: WalkState = { step: 0, playing: false, arrival: 'initial' };
const NO_STATUS: StatusText = { position: '', hint: '' };
const EMPTY_NOTES: NotesFile = { version: 1, notes: [] };

// ---------------------------------------------------------------------------------------------
// Saving. One debounce timer per file; writes go out one at a time so an older copy can never
// land after a newer one, and flush() waits for whatever is still on its way.

type Saved = 'coverage' | 'notes';
const saveTimers: Record<Saved, ReturnType<typeof setTimeout> | undefined> = { coverage: undefined, notes: undefined };
let writes: Promise<void> = Promise.resolve();

function saveNow(kind: Saved): void {
  if (saveTimers[kind] === undefined) return;
  clearTimeout(saveTimers[kind]);
  saveTimers[kind] = undefined;
  const { data, coverage, notes, showToast } = useStore.getState();
  if (!data) return;
  const write = () => (kind === 'coverage' ? emr.saveCoverage(data.id, coverage) : emr.saveNotes(data.id, notes));
  writes = writes.then(write).catch((err: unknown) => {
    showToast(`Could not save ${kind}: ${errorMessage(err)}`, 'error');
  });
}

function scheduleSave(kind: Saved): void {
  clearTimeout(saveTimers[kind]);
  saveTimers[kind] = setTimeout(() => saveNow(kind), SAVE_DEBOUNCE_MS);
}

// ---------------------------------------------------------------------------------------------
// Lookups derived from the open session.

let hunkIndex = new Map<HunkId, Hunk>();

/** The hunk with this id in the open diff. */
export function getHunk(hunkId: HunkId): Hunk | undefined {
  return hunkIndex.get(hunkId);
}

let summaryCache: { diff: DiffModel; coverage: CoverageFile; summary: CoverageSummary } | null = null;

function selectSummary(s: State): CoverageSummary | null {
  if (!s.data) return null;
  if (summaryCache?.diff !== s.data.diff || summaryCache.coverage !== s.coverage) {
    summaryCache = { diff: s.data.diff, coverage: s.coverage, summary: summarize(s.data.diff, s.coverage) };
  }
  return summaryCache.summary;
}

/** Coverage tallies for the open change: overall, per file path and per hunk id. */
export function useCoverageSummary(): CoverageSummary | null {
  return useStore(selectSummary);
}

/**
 * Is the window focused? Dwell timers in both modes ask this and nothing else.
 * Always true under EXPLAIN_MR_ASSUME_FOCUS=1 (tests: an Xvfb window never has focus).
 */
export function hasFocus(): boolean {
  return emr.env.assumeFocus || document.hasFocus();
}

function newNoteId(): string {
  const bytes = crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
}

// ---------------------------------------------------------------------------------------------

let toastSeq = 0;

export const useStore = create<State>()((set, get) => {
  async function runGenerate(force: boolean): Promise<void> {
    const { data } = get();
    if (!data) return;
    const { id } = data;
    // Without force and with a walkthrough present, main is expected to answer "exists" (code 3)
    // at once: the progress overlay stays closed until the model is really being called.
    const expectRefusal = !force && data.walkthrough !== null;
    set({
      generating: { force, startedAt: Date.now(), progress: [], cancelling: false, revealed: !expectRefusal },
      overlay: expectRefusal ? get().overlay : 'generate',
      confirm: null,
    });

    const finish = (): boolean => {
      if (get().data?.id !== id) return false; // another change was opened meanwhile
      set((s) => ({ generating: null, overlay: s.overlay === 'generate' ? null : s.overlay }));
      return true;
    };

    try {
      const result = await emr.generate(id, { force });
      if (!finish()) return;
      if (result.status === 'kept-existing') {
        get().showToast('The answer failed the checks. The existing walkthrough was kept.', 'error');
        return;
      }
      set((s) => ({
        data: s.data && { ...s.data, walkthrough: result.walkthrough ?? s.data.walkthrough },
        walk: INITIAL_WALK,
      }));
      get().setMode('walkthrough');
      get().showToast(
        result.status === 'walkthrough'
          ? 'Walkthrough ready'
          : 'The answer failed the checks. A plain summary was written instead.',
        result.status === 'walkthrough' ? 'info' : 'error',
      );
    } catch (err) {
      const cancelled = get().generating?.cancelling === true;
      if (!finish()) return;
      if (cancelled) {
        get().showToast('Generation cancelled. Nothing was replaced.');
      } else if (isGenerateRejection(err) && err.code === 3 && !force) {
        get().askConfirm({
          title: 'Replace walkthrough',
          body: 'This change already has a walkthrough. Generating again calls the model and replaces it.',
          action: 'Replace walkthrough',
          run: () => void runGenerate(true),
        });
      } else {
        get().showToast(`Generation failed: ${isGenerateRejection(err) ? err.message : errorMessage(err)}`, 'error');
      }
    }
  }

  return {
    data: null,
    mode: 'start',
    coverage: EMPTY_COVERAGE,
    notes: EMPTY_NOTES,
    overlay: null,
    reviewTarget: null,
    walk: INITIAL_WALK,
    generating: null,
    toast: null,
    confirm: null,
    status: NO_STATUS,
    opening: false,
    openError: null,

    async openSession(spec) {
      const previous = get();
      if (previous.opening) return;
      set({ opening: true, openError: null });
      await previous.flush();
      if (previous.data && previous.generating) await emr.cancelGenerate(previous.data.id).catch(() => {});
      try {
        const data = await emr.open(spec);
        hunkIndex = new Map(data.diff.files.flatMap((file) => file.hunks.map((hunk) => [hunk.id, hunk] as const)));
        set({
          data,
          mode: data.walkthrough ? 'walkthrough' : 'review',
          coverage: data.coverage,
          notes: data.notes,
          overlay: null,
          reviewTarget: null,
          walk: INITIAL_WALK,
          generating: null,
          confirm: null,
          status: NO_STATUS,
          opening: false,
        });
      } catch (err) {
        set({ opening: false, openError: errorMessage(err) });
      }
    },

    setMode(mode) {
      const s = get();
      if (mode === s.mode || (mode !== 'start' && !s.data)) return;
      set({
        mode,
        status: NO_STATUS,
        walk: s.mode === 'walkthrough' && s.walk.playing ? { ...s.walk, playing: false } : s.walk,
      });
    },

    markSeen(hunkId, lineIdxs, via) {
      const hunk = hunkIndex.get(hunkId);
      if (!hunk) return;
      const coverage = markSeenIn(get().coverage, hunk, lineIdxs, via);
      if (coverage === get().coverage) return;
      set({ coverage });
      scheduleSave('coverage');
    },

    toggleMarked(hunkIds) {
      const known = hunkIds.filter((id) => hunkIndex.has(id));
      if (known.length === 0) return;
      set({ coverage: toggleMarkedIn(get().coverage, known) });
      scheduleSave('coverage');
    },

    addNote(draft) {
      const now = new Date().toISOString();
      const note: Note = { ...draft, id: newNoteId(), createdAt: now, updatedAt: now };
      set((s) => ({ notes: { version: 1, notes: [...s.notes.notes, note] } }));
      scheduleSave('notes');
      return note;
    },

    updateNote(id, body) {
      const updatedAt = new Date().toISOString();
      set((s) => ({
        notes: { version: 1, notes: s.notes.notes.map((note) => (note.id === id ? { ...note, body, updatedAt } : note)) },
      }));
      scheduleSave('notes');
    },

    deleteNote(id) {
      set((s) => ({ notes: { version: 1, notes: s.notes.notes.filter((note) => note.id !== id) } }));
      scheduleSave('notes');
    },

    jumpToHunk(hunkId, lineIdx) {
      if (!get().data) return;
      set((s) => ({
        reviewTarget: { hunkId, lineIdx, nonce: (s.reviewTarget?.nonce ?? 0) + 1 },
        overlay: null,
        confirm: null,
      }));
      get().setMode('review');
    },

    gotoStep(i, arrival) {
      const count = get().data?.walkthrough?.steps.length ?? 0;
      if (count === 0) return;
      const step = Math.min(Math.max(Math.trunc(i), 0), count - 1);
      set((s) => ({ walk: { step, playing: s.walk.playing, arrival } }));
    },

    setPlaying(playing) {
      set((s) => ({
        walk: { ...s.walk, playing, arrival: playing && s.walk.arrival === 'initial' ? 'manual' : s.walk.arrival },
      }));
    },

    openOverlay(overlay) {
      set({ overlay });
    },

    closeOverlay() {
      set({ overlay: null, confirm: null });
    },

    askConfirm(request) {
      set({ confirm: request, overlay: 'confirm' });
    },

    async requestGenerate() {
      const s = get();
      if (!s.data) return;
      if (s.generating) {
        set({ overlay: 'generate' }); // a run is already going: show it instead of starting another
        return;
      }
      await runGenerate(false);
    },

    async cancelGenerate() {
      const { data, generating, showToast } = get();
      if (!data || !generating || generating.cancelling) return;
      set({ generating: { ...generating, cancelling: true } });
      try {
        await emr.cancelGenerate(data.id);
      } catch (err) {
        showToast(`Could not cancel: ${errorMessage(err)}`, 'error');
      }
    },

    async exportNotes(name) {
      const { data, flush, showToast } = get();
      if (!data) return;
      try {
        await flush();
        const exported = await emr.exportNotes(data.id, name);
        showToast(`Notes exported to ${exported.path} and copied to the clipboard`);
      } catch (err) {
        showToast(`Could not export notes: ${errorMessage(err)}`, 'error');
      }
    },

    showToast(text, kind = 'info') {
      set({ toast: { id: ++toastSeq, kind, text } });
    },

    dismissToast() {
      set({ toast: null });
    },

    setStatus(status) {
      set((s) => ({ status: { ...s.status, ...status } }));
    },

    async flush() {
      saveNow('coverage');
      saveNow('notes');
      await writes;
    },
  };
});

emr.onGenerateProgress((line) => {
  const { generating, overlay } = useStore.getState();
  if (!generating) return;
  // The first sign of a real model call opens the progress overlay, once, if nothing else is open.
  const reveal = !generating.revealed && line.phase === 'call' && overlay === null;
  useStore.setState({
    generating: { ...generating, progress: [...generating.progress, line], revealed: generating.revealed || reveal },
    overlay: reveal ? 'generate' : overlay,
  });
});

emr.onFlushRequest(() => useStore.getState().flush());
