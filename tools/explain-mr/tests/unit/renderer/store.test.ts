// @vitest-environment jsdom
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type * as StoreModule from '../../../src/renderer/state/store';
import type { EmrApi, GenerateProgress, GenerateResult } from '../../../src/shared/ipc';
import type { Hunk, Marker, SessionData, Walkthrough } from '../../../src/shared/types';

function hunk(id: string, markers: string): Hunk {
  const lines = [...markers].map((marker, i) => ({ marker: marker as Marker, text: `line ${i}`, oldNo: i + 1, newNo: i + 1 }));
  return { id, ref: id, header: '@@ -1,4 +1,4 @@', oldStart: 1, oldLines: 4, newStart: 1, newLines: 4, section: '', lines };
}

const SHA_A = 'a'.repeat(40);
const SHA_B = 'b'.repeat(40);

function walkthrough(title: string): Walkthrough {
  const step = (n: number) => ({
    id: `s${n}`, title: `Step ${n}`, narration: 'words', hunkId: 'h1', hunkRef: 'H1', path: 'src/app.ts',
    lineStart: 1, lineEnd: 2, excerpt: '', focus: [], edges: [],
  });
  return {
    version: 1, kind: 'walkthrough', title, summary: '', nodes: [], edges: [], steps: [step(1), step(2), step(3)],
    meta: { generatedAt: '', cli: 'claude', model: null, attempts: 1, base: SHA_A, head: SHA_B },
  };
}

function session(over: Partial<SessionData> = {}): SessionData {
  return {
    id: 'demo-12345678/aaaaaaaaaaaa..bbbbbbbbbbbb',
    change: {
      repoRoot: '/repo', repoKey: 'demo-12345678', base: SHA_A, head: SHA_B, title: 'A change', description: '',
      commits: [], pr: null, forge: null, label: 'demo aaaaaaa',
    },
    diff: {
      base: SHA_A, head: SHA_B,
      files: [{
        path: 'src/app.ts', oldPath: null, status: 'modified', binary: false, isLock: false, additions: 2, deletions: 1,
        hunks: [hunk('h1', ' +- '), hunk('h2', '+  ')],
      }],
    },
    walkthrough: walkthrough('first'),
    coverage: { version: 1, hunks: {} },
    notes: { version: 1, notes: [] },
    dwellMs: { line: 600, step: 1500 },
    ...over,
  };
}

interface Fake {
  api: EmrApi;
  progress(line: GenerateProgress): void;
  flushRequest(): Promise<void>;
  /** Settles the generate() call that is waiting. */
  settle: { resolve(result: GenerateResult): void; reject(reason: unknown): void };
}

function fakeEmr(data: SessionData): Fake {
  let onProgress: (line: GenerateProgress) => void = () => {};
  let onFlush: () => Promise<void> = async () => {};
  const fake: Fake = {
    progress: (line) => onProgress(line),
    flushRequest: () => onFlush(),
    settle: { resolve: () => {}, reject: () => {} },
    api: {
      env: { assumeFocus: false, wpm: null },
      launchSpec: vi.fn(async () => null),
      recent: vi.fn(async () => []),
      open: vi.fn(async () => data),
      files: vi.fn(async () => []),
      readFile: vi.fn(async () => ({ text: '', binary: false, truncated: false })),
      grep: vi.fn(async () => ({ matches: [], truncated: false })),
      saveCoverage: vi.fn(async () => {}),
      saveNotes: vi.fn(async () => {}),
      exportNotes: vi.fn(async (_id: string, name?: string) => ({ path: `/session/${name ?? 'notes.md'}`, markdown: '' })),
      generate: vi.fn(() => {
        const { promise, resolve, reject } = Promise.withResolvers<GenerateResult>();
        fake.settle = { resolve, reject };
        return promise;
      }),
      cancelGenerate: vi.fn(async () => {}),
      onGenerateProgress: (cb) => {
        onProgress = cb;
        return () => {};
      },
      onFlushRequest: (cb) => {
        onFlush = cb;
      },
    },
  };
  return fake;
}

interface Opened { fake: Fake; store: typeof StoreModule; state: () => StoreModule.State }

/** A fresh store module wired to a fresh fake, with the session already open. */
async function openStore(data = session()): Promise<Opened> {
  vi.resetModules();
  const fake = fakeEmr(data);
  window.emr = fake.api;
  // Loaded per test on purpose: the module holds the save timers and binds to window.emr at load.
  const store = await import('../../../src/renderer/state/store');
  await store.useStore.getState().openSession({ repo: '/repo', range: 'a..b' });
  return { fake, store, state: () => store.useStore.getState() };
}

beforeEach(() => {
  vi.useFakeTimers();
});

afterEach(() => {
  vi.useRealTimers();
});

describe('sessions and modes', () => {
  it('opens in Walkthrough when the change has one, in Review when it has none', async () => {
    expect((await openStore()).state().mode).toBe('walkthrough');
    expect((await openStore(session({ walkthrough: null }))).state().mode).toBe('review');
  });

  it('stays on the start screen with a readable message when open fails', async () => {
    const { fake, state } = await openStore();
    vi.mocked(fake.api.open).mockRejectedValueOnce(new Error("Error invoking remote method 'emr:open': Error: not a git repository"));
    state().setMode('start');
    await state().openSession({ repo: '/nowhere', commit: 'abc' });
    expect(state().mode).toBe('start');
    expect(state().openError).toBe('not a git repository');
    expect(state().opening).toBe(false);
  });

  it('pauses playback when leaving Walkthrough and keeps the arrival', async () => {
    const { state } = await openStore();
    state().gotoStep(1, 'manual');
    state().setPlaying(true);
    state().setMode('review');
    expect(state().walk).toEqual({ step: 1, playing: false, arrival: 'manual' });
    state().setMode('walkthrough');
    expect(state().walk).toEqual({ step: 1, playing: false, arrival: 'manual' });
  });

  it('turns an initial arrival manual on play, and clamps gotoStep', async () => {
    const { state } = await openStore();
    expect(state().walk).toEqual({ step: 0, playing: false, arrival: 'initial' });
    state().setPlaying(true);
    expect(state().walk).toEqual({ step: 0, playing: true, arrival: 'manual' });
    state().gotoStep(1, 'auto');
    expect(state().walk).toEqual({ step: 1, playing: true, arrival: 'auto' });
    state().setPlaying(false);
    state().setPlaying(true);
    expect(state().walk.arrival).toBe('auto');
    state().gotoStep(99, 'manual');
    expect(state().walk.step).toBe(2);
    state().gotoStep(-5, 'manual');
    expect(state().walk.step).toBe(0);
  });

  it('jumpToHunk sets a fresh target, closes the overlay and switches to Review', async () => {
    const { state } = await openStore();
    state().setPlaying(true);
    state().openOverlay('help');
    state().jumpToHunk('h1', 2);
    expect(state().reviewTarget).toEqual({ hunkId: 'h1', lineIdx: 2, nonce: 1 });
    expect(state().mode).toBe('review');
    expect(state().overlay).toBeNull();
    expect(state().walk.playing).toBe(false);
    state().jumpToHunk('h1', 2);
    expect(state().reviewTarget?.nonce).toBe(2);
  });

  it('clears the status text on a mode change', async () => {
    const { state } = await openStore();
    state().setStatus({ position: 'Step 1/3' });
    state().setStatus({ hint: 'n next' });
    expect(state().status).toEqual({ position: 'Step 1/3', hint: 'n next' });
    state().setMode('review');
    expect(state().status).toEqual({ position: '', hint: '' });
  });
});

describe('coverage and notes', () => {
  it('saves coverage once, 150 ms after the last change, and keeps only changed lines', async () => {
    const { fake, state } = await openStore();
    state().markSeen('h1', [0, 1], 'review');
    vi.advanceTimersByTime(100);
    state().markSeen('h1', [2, 3], 'walkthrough');
    vi.advanceTimersByTime(149);
    expect(fake.api.saveCoverage).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);
    expect(fake.api.saveCoverage).toHaveBeenCalledTimes(1);
    expect(fake.api.saveCoverage).toHaveBeenCalledWith(session().id, {
      version: 1,
      hunks: { h1: { seen: [1, 2], via: { review: true, walkthrough: true } } },
    });
  });

  it('does not save when nothing new was seen or the hunk is unknown', async () => {
    const { fake, state } = await openStore();
    state().markSeen('h1', [0, 3], 'review');
    state().markSeen('nope', [1], 'review');
    state().toggleMarked(['nope']);
    await vi.advanceTimersByTimeAsync(1000);
    expect(fake.api.saveCoverage).not.toHaveBeenCalled();
  });

  it('toggles marks for one hunk and for a group', async () => {
    const { state } = await openStore();
    state().toggleMarked(['h1']);
    expect(state().coverage.hunks.h1.marked).toBe(true);
    state().toggleMarked(['h1', 'h2']);
    expect(state().coverage.hunks.h2.marked).toBe(true);
    state().toggleMarked(['h1', 'h2']);
    expect(state().coverage.hunks).toEqual({});
  });

  it('flush saves pending coverage and notes at once, and the flush request from main reaches it', async () => {
    const { fake, state } = await openStore();
    state().markSeen('h1', [1], 'review');
    const note = state().addNote({ hunkId: 'h1', path: 'src/app.ts', scope: 'line', lineIdx: 1, oldNo: null, newNo: 2, quote: '+line 1', body: 'why?' });
    await fake.flushRequest();
    expect(fake.api.saveCoverage).toHaveBeenCalledTimes(1);
    expect(fake.api.saveNotes).toHaveBeenCalledTimes(1);
    expect(vi.mocked(fake.api.saveNotes).mock.calls[0][1].notes).toEqual([note]);
    await vi.advanceTimersByTimeAsync(1000);
    expect(fake.api.saveCoverage).toHaveBeenCalledTimes(1);
    expect(fake.api.saveNotes).toHaveBeenCalledTimes(1);
  });

  it('adds, updates and deletes notes', async () => {
    const { fake, state } = await openStore();
    const note = state().addNote({ hunkId: 'h2', path: 'src/app.ts', scope: 'hunk', lineIdx: null, oldNo: null, newNo: null, quote: null, body: 'first' });
    expect(note.id).toMatch(/^[0-9a-f]{16}$/);
    expect(note.createdAt).toBe(note.updatedAt);
    vi.advanceTimersByTime(5);
    state().updateNote(note.id, 'second');
    expect(state().notes.notes).toHaveLength(1);
    expect(state().notes.notes[0]).toMatchObject({ id: note.id, body: 'second', createdAt: note.createdAt });
    expect(state().notes.notes[0].updatedAt).not.toBe(note.createdAt);
    state().deleteNote(note.id);
    expect(state().notes.notes).toEqual([]);
    await vi.advanceTimersByTimeAsync(150);
    expect(fake.api.saveNotes).toHaveBeenCalledTimes(1);
    expect(fake.api.saveNotes).toHaveBeenCalledWith(session().id, { version: 1, notes: [] });
  });

  it('reports a failed save as an error toast', async () => {
    const { fake, state } = await openStore();
    vi.mocked(fake.api.saveCoverage).mockRejectedValueOnce(new Error('disk full'));
    state().markSeen('h1', [1], 'review');
    await state().flush();
    expect(state().toast).toMatchObject({ kind: 'error', text: 'Could not save coverage: disk full' });
  });

  it('exports notes after saving them, passing the name through', async () => {
    const { fake, state } = await openStore();
    state().addNote({ hunkId: 'h1', path: 'src/app.ts', scope: 'hunk', lineIdx: null, oldNo: null, newNo: null, quote: null, body: 'x' });
    await state().exportNotes('review.md');
    expect(fake.api.saveNotes).toHaveBeenCalledTimes(1);
    expect(fake.api.exportNotes).toHaveBeenCalledWith(session().id, 'review.md');
    expect(state().toast?.text).toContain('/session/review.md');
  });

  it('looks hunks up by id in the open diff', async () => {
    const { store } = await openStore();
    expect(store.getHunk('h2')?.lines).toHaveLength(3);
    expect(store.getHunk('nope')).toBeUndefined();
  });
});

describe('generate', () => {
  it('asks before replacing: code 3 opens the confirm, and only its run() calls with force', async () => {
    const { fake, state } = await openStore();
    const request = state().requestGenerate();
    expect(fake.api.generate).toHaveBeenCalledTimes(1);
    expect(fake.api.generate).toHaveBeenLastCalledWith(session().id, { force: false });
    expect(state().overlay).toBeNull(); // no progress overlay while the refusal is expected
    fake.settle.reject({ code: 3, message: 'a walkthrough exists' });
    await request;

    expect(state().generating).toBeNull();
    expect(state().overlay).toBe('confirm');
    expect(state().confirm).toMatchObject({ title: 'Replace walkthrough', action: 'Replace walkthrough' });
    expect(fake.api.generate).toHaveBeenCalledTimes(1);

    state().confirm?.run();
    expect(fake.api.generate).toHaveBeenCalledTimes(2);
    expect(fake.api.generate).toHaveBeenLastCalledWith(session().id, { force: true });
    expect(state().overlay).toBe('generate');
    expect(state().generating).toMatchObject({ force: true, cancelling: false });
  });

  it('closing the confirm drops the request without a second call', async () => {
    const { fake, state } = await openStore();
    const request = state().requestGenerate();
    fake.settle.reject({ code: 3, message: 'exists' });
    await request;
    state().closeOverlay();
    expect(state().confirm).toBeNull();
    expect(state().overlay).toBeNull();
    expect(fake.api.generate).toHaveBeenCalledTimes(1);
  });

  it('with no walkthrough it runs at once, shows progress, and lands on the new walkthrough', async () => {
    const { fake, state } = await openStore(session({ walkthrough: null }));
    const request = state().requestGenerate();
    expect(state().overlay).toBe('generate');
    fake.progress({ phase: 'diff' });
    fake.progress({ phase: 'call', detail: 'attempt 1' });
    expect(state().generating?.progress).toEqual([{ phase: 'diff' }, { phase: 'call', detail: 'attempt 1' }]);
    fake.settle.resolve({ status: 'walkthrough', walkthrough: walkthrough('new'), reasons: [] });
    await request;

    expect(state().generating).toBeNull();
    expect(state().overlay).toBeNull();
    expect(state().data?.walkthrough?.title).toBe('new');
    expect(state().mode).toBe('walkthrough');
    expect(state().walk).toEqual({ step: 0, playing: false, arrival: 'initial' });
    expect(state().toast).toMatchObject({ kind: 'info', text: 'Walkthrough ready' });
  });

  it('a hidden progress overlay stays hidden, and a second request shows the run instead of starting another', async () => {
    const { fake, state } = await openStore(session({ walkthrough: null }));
    void state().requestGenerate();
    state().closeOverlay();
    fake.progress({ phase: 'call' });
    fake.progress({ phase: 'retry' });
    fake.progress({ phase: 'call' });
    expect(state().overlay).toBeNull();
    expect(state().generating).not.toBeNull();
    await state().requestGenerate();
    expect(state().overlay).toBe('generate');
    expect(fake.api.generate).toHaveBeenCalledTimes(1);
  });

  it('reveals the progress overlay once if main starts a real run where a refusal was expected', async () => {
    const { fake, state } = await openStore();
    void state().requestGenerate();
    fake.progress({ phase: 'diff' });
    expect(state().overlay).toBeNull();
    fake.progress({ phase: 'call' });
    expect(state().overlay).toBe('generate');
  });

  it('keeps the existing walkthrough on kept-existing and on failure', async () => {
    const { fake, state } = await openStore();
    void state().requestGenerate();
    fake.settle.reject({ code: 3, message: 'exists' });
    await vi.advanceTimersByTimeAsync(0);
    state().confirm?.run();
    fake.settle.resolve({ status: 'kept-existing', walkthrough: null, reasons: ['step 2: excerpt not found'] });
    await vi.advanceTimersByTimeAsync(0);
    expect(state().data?.walkthrough?.title).toBe('first');
    expect(state().toast?.kind).toBe('error');
    expect(state().generating).toBeNull();

    const request = state().requestGenerate();
    fake.settle.reject({ code: 2, message: 'claude was not found on PATH' });
    await request;
    expect(state().overlay).toBeNull();
    expect(state().data?.walkthrough?.title).toBe('first');
    expect(state().toast).toMatchObject({ kind: 'error', text: 'Generation failed: claude was not found on PATH' });
  });

  it('cancel asks main once and reports the cancellation, not a failure', async () => {
    const { fake, state } = await openStore(session({ walkthrough: null }));
    const request = state().requestGenerate();
    await state().cancelGenerate();
    await state().cancelGenerate();
    expect(fake.api.cancelGenerate).toHaveBeenCalledTimes(1);
    expect(state().generating?.cancelling).toBe(true);
    fake.settle.reject({ code: 2, message: 'terminated' });
    await request;
    expect(state().generating).toBeNull();
    expect(state().overlay).toBeNull();
    expect(state().toast).toMatchObject({ kind: 'info', text: 'Generation cancelled. Nothing was replaced.' });
  });
});

describe('hasFocus', () => {
  it('follows the document unless the test switch is on', async () => {
    const { fake, store } = await openStore();
    const focus = vi.spyOn(document, 'hasFocus').mockReturnValue(false);
    expect(store.hasFocus()).toBe(false);
    focus.mockReturnValue(true);
    expect(store.hasFocus()).toBe(true);
    focus.mockReturnValue(false);
    fake.api.env.assumeFocus = true;
    expect(store.hasFocus()).toBe(true);
    focus.mockRestore();
  });
});
