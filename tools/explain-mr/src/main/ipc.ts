// The main side of `window.emr`: one `ipcMain.handle` per `EmrApi` method, on the channels in
// shared/ipc.ts. Main keeps the open sessions by id; after `open` the renderer sends only that
// id, never a repository path or a revision. Every argument arrives as `unknown` and goes
// through a check in validate.ts before it is used.

import { join } from 'node:path';
import { clipboard, ipcMain, type WebContents } from 'electron';
import { resolveChange } from '../core/change';
import { sessionDir, sessionId } from '../core/paths';
import { grep, listFiles, readFileAt } from '../core/search';
import { loadSession, readWalkthrough, recentSessions, saveCoverage, saveNotes, writeTextAtomic } from '../core/store';
import { IPC, type EmrApi, type GenerateProgress } from '../shared/ipc';
import { notesToMarkdown } from '../shared/notesExport';
import type { ChangeSpec, DiffModel, NotesFile, ResolvedChange } from '../shared/types';
import { GenerateFailure, type GenerateRuns } from './generate';
import {
  asChangeSpec,
  asCoverageFile,
  asExportName,
  asGenerateOptions,
  asGrepOptions,
  asGrepQuery,
  asNotesFile,
  asRepoPath,
  asSide,
} from './validate';
import type { Reply } from './wire';

export interface IpcHost {
  /** The window's contents while it exists: the only caller the handlers answer. */
  contents(): WebContents | null;
  /** The change named on the command line, or handed over by a second launch. */
  launchSpec(): ChangeSpec | null;
  runs: GenerateRuns;
  cliPath: string;                   // the built dist/cli.js
}

/** What main remembers of an open session. `notes` is what was last loaded or saved, for the export. */
interface OpenSession {
  change: ResolvedChange;
  diff: DiffModel;
  notes: NotesFile;
}

/** The request and response methods of `EmrApi`: everything but `env` and the two subscriptions. */
type Method = Exclude<keyof EmrApi, 'env' | 'onGenerateProgress' | 'onFlushRequest'>;
type Handlers = { [K in Method]: (...args: unknown[]) => ReturnType<EmrApi[K]> };

/**
 * Reopening from the recent list sends the stored `base..head` as a plain range, which on its
 * own resolves to a generic label and no PR. When the spec is exactly a stored session's range,
 * the stored title, description, label and PR are kept instead of being recomputed.
 */
async function withStoredDetails(spec: ChangeSpec, change: ResolvedChange): Promise<ResolvedChange> {
  if (!('range' in spec)) return change;
  const id = sessionId(change);
  const stored = (await recentSessions()).find((session) => session.id === id)?.change;
  if (!stored || spec.range !== `${stored.base}..${stored.head}`) return change;
  return {
    ...change,
    title: spec.title ?? stored.title,
    description: spec.description ?? stored.description,
    label: stored.label,
    pr: stored.pr,
    forge: stored.forge,
  };
}

export function registerIpc(host: IpcHost): void {
  const sessions = new Map<string, OpenSession>();

  const lookup = (rawId: unknown): { id: string; session: OpenSession } => {
    const session = typeof rawId === 'string' ? sessions.get(rawId) : undefined;
    if (typeof rawId !== 'string' || !session) throw new Error('This change is not open. Open it again.');
    return { id: rawId, session };
  };

  const sendProgress = (progress: GenerateProgress): void => {
    const contents = host.contents();
    if (contents && !contents.isDestroyed()) contents.send(IPC.generateProgress, progress);
  };

  const handlers: Handlers = {
    launchSpec: async () => host.launchSpec(),

    recent: () => recentSessions(),

    open: async (rawSpec) => {
      const spec = asChangeSpec(rawSpec);
      const change = await withStoredDetails(spec, await resolveChange(spec));
      const data = await loadSession(change, process.env);
      sessions.set(data.id, { change: data.change, diff: data.diff, notes: data.notes });
      return data;
    },

    files: async (rawId) => {
      const { change } = lookup(rawId).session;
      return listFiles(change.repoRoot, change.head);
    },

    readFile: async (rawId, rawPath, rawSide) => {
      const { change } = lookup(rawId).session;
      const path = asRepoPath(rawPath);
      const rev = asSide(rawSide) === 'head' ? change.head : change.base;
      return readFileAt(change.repoRoot, rev, path);
    },

    grep: async (rawId, rawQuery, rawOpts) => {
      const { change } = lookup(rawId).session;
      const query = asGrepQuery(rawQuery);
      return grep(change.repoRoot, change.head, query, asGrepOptions(rawOpts));
    },

    saveCoverage: async (rawId, rawCoverage) => {
      const { change } = lookup(rawId).session;
      await saveCoverage(change, asCoverageFile(rawCoverage));
    },

    saveNotes: async (rawId, rawNotes) => {
      const { session } = lookup(rawId);
      const notes = asNotesFile(rawNotes);
      await saveNotes(session.change, notes);
      session.notes = notes;
    },

    exportNotes: async (rawId, rawName) => {
      const { session } = lookup(rawId);
      const name = asExportName(rawName);
      const markdown = notesToMarkdown(session.change, session.diff, session.notes);
      const path = join(sessionDir(session.change), name);
      await writeTextAtomic(path, markdown);
      clipboard.writeText(markdown);
      return { path, markdown };
    },

    generate: async (rawId, rawOpts) => {
      try {
        const { id, session } = lookup(rawId);
        const { force } = asGenerateOptions(rawOpts);
        const dir = sessionDir(session.change);
        const outcome = await host.runs.start(id, {
          cliPath: host.cliPath,
          changeFile: join(dir, 'session.json'),
          force,
          onProgress: sendProgress,
        });
        return { status: outcome.status, walkthrough: await readWalkthrough(dir), reasons: outcome.reasons };
      } catch (err) {
        // Whatever goes wrong here leaves as `{ code, message }`; anything that is not the CLI's own exit is 1.
        if (err instanceof GenerateFailure) throw err;
        throw new GenerateFailure(1, err instanceof Error ? err.message : String(err));
      }
    },

    cancelGenerate: async (rawId) => {
      if (typeof rawId !== 'string') throw new Error('This change is not open. Open it again.');
      await host.runs.cancel(rawId);
    },
  };

  for (const name of Object.keys(handlers) as Method[]) {
    const handler: (...args: unknown[]) => Promise<unknown> = handlers[name];
    ipcMain.handle(IPC[name], async (event, ...args: unknown[]): Promise<Reply<unknown>> => {
      try {
        if (event.sender.id !== host.contents()?.id) throw new Error('Only the explain-mr window can call this.');
        return { ok: true, value: await handler(...args) };
      } catch (err) {
        const message = err instanceof Error ? err.message : String(err);
        return err instanceof GenerateFailure ? { ok: false, message, code: err.code } : { ok: false, message };
      }
    });
  }
}
