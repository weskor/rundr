// The bridge: `window.emr` (shared/ipc.ts) over the channels main handles in main/ipc.ts.
// Sandboxed, so it uses only `electron` and the pure shared module, bundled in.
//
// Main answers every call with a `Reply` and never throws across `invoke`, so a failure reaches
// the page as an `Error` whose `message` is exactly the readable text (the context bridge copies
// the message of an `Error`, and nothing else). `generate` rejects with the plain
// `{ code, message }` object instead, which the bridge copies whole.

import { contextBridge, ipcRenderer, type IpcRendererEvent } from 'electron';
import { IPC, type EmrApi, type GenerateProgress, type GenerateRejection, type GenerateResult } from '../shared/ipc';
import type { Reply } from '../main/wire';

async function call<T>(channel: string, ...args: unknown[]): Promise<T> {
  const reply: Reply<T> = await ipcRenderer.invoke(channel, ...args);
  if (reply.ok) return reply.value;
  throw new Error(reply.message);
}

async function generate(id: string, opts: { force: boolean }): Promise<GenerateResult> {
  let rejection: GenerateRejection;
  try {
    const reply: Reply<GenerateResult> = await ipcRenderer.invoke(IPC.generate, id, opts);
    if (reply.ok) return reply.value;
    rejection = { code: reply.code ?? 1, message: reply.message };
  } catch (err) {
    // The call itself failed (arguments that can not be sent, no handler): still the plain object.
    rejection = { code: 1, message: err instanceof Error ? err.message : String(err) };
  }
  return Promise.reject(rejection);
}

// One flush handler, set by the page. Main always gets its answer, with or without a handler,
// so closing the window never waits for a page that has nothing to save.
let flush: (() => Promise<void>) | null = null;
ipcRenderer.on(IPC.flushRequest, () => {
  const done = (): void => ipcRenderer.send(IPC.flushDone);
  void Promise.resolve()
    .then(() => flush?.())
    .then(done, done);
});

const wpm = Number(process.env.EXPLAIN_MR_WPM);

const api: EmrApi = {
  env: {
    assumeFocus: process.env.EXPLAIN_MR_ASSUME_FOCUS === '1',
    wpm: Number.isFinite(wpm) && wpm > 0 ? wpm : null,
  },
  launchSpec: () => call(IPC.launchSpec),
  recent: () => call(IPC.recent),
  open: (spec) => call(IPC.open, spec),
  files: (id) => call(IPC.files, id),
  readFile: (id, path, rev) => call(IPC.readFile, id, path, rev),
  grep: (id, query, opts) => call(IPC.grep, id, query, opts),
  saveCoverage: (id, c) => call(IPC.saveCoverage, id, c),
  saveNotes: (id, n) => call(IPC.saveNotes, id, n),
  exportNotes: (id, name) => call(IPC.exportNotes, id, name),
  generate,
  cancelGenerate: (id) => call(IPC.cancelGenerate, id),
  onGenerateProgress: (cb) => {
    const listener = (_event: IpcRendererEvent, progress: GenerateProgress): void => cb(progress);
    ipcRenderer.on(IPC.generateProgress, listener);
    return () => {
      ipcRenderer.removeListener(IPC.generateProgress, listener);
    };
  },
  onFlushRequest: (cb) => {
    flush = cb;
  },
};

contextBridge.exposeInMainWorld('emr', api);
