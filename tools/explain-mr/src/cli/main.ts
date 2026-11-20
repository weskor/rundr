// Entry of the `explain-mr` CLI (bundled to dist/cli.js). Binds the commands in run.ts to the
// process: streams, exit code, the SIGTERM/SIGINT trap and the Electron launcher for `open`.

import { spawn } from 'node:child_process';
import { join } from 'node:path';
import { runCli } from './run';

/** dist/cli.js sits one level under the package root, which is the Electron app directory. */
const APP_DIR = join(__dirname, '..');

/**
 * How long after a signal the process may still be alive. The model's process group gets
 * SIGTERM at once and SIGKILL 3 s later (llm.ts), so a run normally ends well before this;
 * the app waits 4 s after its own SIGTERM.
 */
const HARD_EXIT_MS = 3_800;

const controller = new AbortController();
let hardExit: NodeJS.Timeout | undefined;

function onSignal(): void {
  controller.abort();
  // On exit llm.ts kills whatever is left of the model's group and removes its scratch directory.
  hardExit ??= setTimeout(() => process.exit(2), HARD_EXIT_MS);
}

process.on('SIGTERM', onSignal);
process.on('SIGINT', onSignal);
// A reader that went away (the app cancelled the run) must not turn into a crash.
process.stdout.on('error', () => undefined);
process.stderr.on('error', () => undefined);

function launch(args: string[]): Promise<void> {
  const { promise, resolve, reject } = Promise.withResolvers<void>();
  let electron: unknown;
  try {
    // The npm package exports the path of the binary. Resolved here, not at load, so `generate`
    // never depends on it.
    electron = require('electron');
  } catch {
    electron = undefined;
  }
  if (typeof electron !== 'string') {
    reject(new Error('The Electron binary was not found. Run `npm install` in tools/explain-mr.'));
    return promise;
  }
  const env = { ...process.env };
  delete env.ELECTRON_RUN_AS_NODE;
  const child = spawn(electron, [APP_DIR, '--', ...args], { detached: true, stdio: 'ignore', env });
  child.once('error', (error) => reject(new Error(`The app could not be started: ${error.message}`)));
  child.once('spawn', () => {
    child.unref();
    resolve();
  });
  return promise;
}

function exit(code: number): void {
  process.exitCode = code;
  // Writes to a pipe can still be queued: leave only after both streams have drained.
  process.stdout.write('', () => process.stderr.write('', () => process.exit(code)));
}

runCli(process.argv.slice(2), {
  stdout: (text) => void process.stdout.write(text),
  stderr: (text) => void process.stderr.write(text),
  signal: controller.signal,
  launch,
}).then(exit, (error: unknown) => {
  process.stderr.write(`explain-mr: ${error instanceof Error ? error.message : String(error)}\n`);
  exit(1);
});
