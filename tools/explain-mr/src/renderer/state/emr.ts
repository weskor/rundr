// `window.emr`, the preload's API (shared/ipc.ts). Import `emr` from here or use `window.emr`:
// they are the same object.
//
// Outside Electron (the built renderer opened in a plain browser) there is no preload. The
// stand-in below takes its place there: every call rejects with "not implemented", which the
// shell treats like any other failed call and shows the start screen.

import type { EmrApi } from '../../shared/ipc';

declare global {
  interface Window { emr: EmrApi }
}

const notImplemented = (): Promise<never> => Promise.reject(new Error('not implemented'));

const standIn: EmrApi = {
  env: { assumeFocus: false, wpm: null },
  launchSpec: notImplemented,
  recent: notImplemented,
  open: notImplemented,
  files: notImplemented,
  readFile: notImplemented,
  grep: notImplemented,
  saveCoverage: notImplemented,
  saveNotes: notImplemented,
  exportNotes: notImplemented,
  generate: notImplemented,
  cancelGenerate: notImplemented,
  onGenerateProgress: () => () => {},
  onFlushRequest: () => {},
};

window.emr ??= standIn;

export const emr: EmrApi = window.emr;

/** The readable part of a rejected call: Electron wraps handler errors in a fixed prefix. */
export function errorMessage(err: unknown): string {
  const text = err instanceof Error ? err.message : typeof err === 'string' ? err : JSON.stringify(err);
  return text.replace(/^Error invoking remote method '[^']+': (?:Error: )?/, '');
}
