// The contract between the renderer and the main process. The preload script exposes one
// object, `window.emr`, that implements `EmrApi`; main handles the channels in `IPC`.
// After `open`, the renderer only ever sends a session id, never a path or a revision.

import type { ChangeSpec, CoverageFile, NotesFile, ResolvedChange, SessionData, Walkthrough } from './types';

export interface RecentSession { id: string; change: ResolvedChange; openedAt: string }
export interface FileContent { text: string; binary: boolean; truncated: boolean }
export interface GrepMatch { path: string; line: number; col: number; text: string }
export interface GrepResult { matches: GrepMatch[]; truncated: boolean }
export interface NotesExport { path: string; markdown: string }

/** One line of the generator's stderr progress: resolve, diff, call, validate, retry, write. */
export interface GenerateProgress { phase: string; detail?: string }
export interface GenerateResult {
  status: 'walkthrough' | 'summary' | 'kept-existing';
  walkthrough: Walkthrough | null;
  reasons: string[];
}
/**
 * What `generate()` rejects with on any non-zero exit of the CLI: 1 usage or change resolution,
 * 2 model CLI failure (cancel included), 3 a walkthrough exists and `force` was false.
 * The preload must reject with this plain object: an `Error` loses `code` on the way through
 * `ipcRenderer.invoke` and the context bridge.
 */
export interface GenerateRejection { code: 1 | 2 | 3; message: string }

export function isGenerateRejection(value: unknown): value is GenerateRejection {
  if (typeof value !== 'object' || value === null) return false;
  if (!('code' in value) || !('message' in value)) return false;
  const { code, message } = value;
  return (code === 1 || code === 2 || code === 3) && typeof message === 'string';
}

/** Test and tuning switches the preload reads from the environment once, at load. */
export interface EmrEnv {
  assumeFocus: boolean;              // EXPLAIN_MR_ASSUME_FOCUS=1, tests only: see hasFocus() in the store
  wpm: number | null;                // EXPLAIN_MR_WPM: overrides the narration speed when set
}

export interface EmrApi {
  env: EmrEnv;
  launchSpec(): Promise<ChangeSpec | null>;                      // from argv
  recent(): Promise<RecentSession[]>;
  open(spec: ChangeSpec): Promise<SessionData>;                  // rejects with a readable message
  files(id: string): Promise<string[]>;
  readFile(id: string, path: string, rev: 'head' | 'base'): Promise<FileContent>;
  grep(id: string, query: string, opts: { regex: boolean; ignoreCase: boolean }): Promise<GrepResult>;
  saveCoverage(id: string, c: CoverageFile): Promise<void>;
  saveNotes(id: string, n: NotesFile): Promise<void>;
  /** `name` is a file name inside the session dir (default `notes.md`). Also puts the markdown on the clipboard. */
  exportNotes(id: string, name?: string): Promise<NotesExport>;
  /** Rejects with a `GenerateRejection`. */
  generate(id: string, opts: { force: boolean }): Promise<GenerateResult>;
  cancelGenerate(id: string): Promise<void>;
  onGenerateProgress(cb: (p: GenerateProgress) => void): () => void;
  /** One handler; main waits for its promise (at most 1 s) before the window closes. */
  onFlushRequest(cb: () => Promise<void>): void;
}

/** Channel names. The first group is `ipcRenderer.invoke` / `ipcMain.handle`; the rest are one-way sends. */
export const IPC = {
  launchSpec: 'emr:launch-spec',
  recent: 'emr:recent',
  open: 'emr:open',
  files: 'emr:files',
  readFile: 'emr:read-file',
  grep: 'emr:grep',
  saveCoverage: 'emr:save-coverage',
  saveNotes: 'emr:save-notes',
  exportNotes: 'emr:export-notes',
  generate: 'emr:generate',
  cancelGenerate: 'emr:cancel-generate',
  /** main → renderer, payload `GenerateProgress`. */
  generateProgress: 'emr:generate-progress',
  /** main → renderer, no payload: save everything now. */
  flushRequest: 'emr:flush-request',
  /** renderer → main, no payload: the flush handler has settled. */
  flushDone: 'emr:flush-done',
} as const;

export type IpcChannel = (typeof IPC)[keyof typeof IPC];
