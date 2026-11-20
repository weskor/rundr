// The Electron main process: one locked-down window on the built renderer, the IPC handlers
// (ipc.ts), and the lifecycle around them: single instance, flush before close and quit, and no
// generator child left running after the app.

import { mkdirSync } from 'node:fs';
import { join, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { app, BrowserWindow, ipcMain, nativeTheme, type IpcMainEvent } from 'electron';
import { dataHome } from '../core/paths';
import { IPC } from '../shared/ipc';
import type { ChangeSpec } from '../shared/types';
import { GenerateRuns } from './generate';
import { registerIpc } from './ipc';
import { launchSpecFromArgv } from './launch';
import { asChangeSpec, isRecord } from './validate';

const RENDERER_DIR = join(__dirname, 'renderer');
const FLUSH_CAP_MS = 1000;
const BACKGROUND = { dark: '#0e0f11', light: '#f7f6f3' }; // --bg in styles/tokens.css

const runs = new GenerateRuns();
let mainWindow: BrowserWindow | null = null;
let launchSpec: ChangeSpec | null = null;
let pendingFlush: Promise<void> | null = null;
/** The window may close only once the renderer has saved: 'ready' lets the close through. */
let closeState: 'open' | 'flushing' | 'ready' = 'open';
/** The app may quit only once the renderer has saved and no generator child is left. */
let quitState: 'running' | 'stopping' | 'ready' = 'running';

/**
 * Asks the renderer to save coverage and notes now, and waits for it for at most one second.
 * A window that has no page to ask (gone, crashed, still loading) is done at once.
 */
function requestFlush(win: BrowserWindow): Promise<void> {
  if (pendingFlush) return pendingFlush;
  if (win.isDestroyed()) return Promise.resolve();
  const contents = win.webContents;
  if (contents.isDestroyed() || contents.isCrashed() || contents.isLoadingMainFrame()) return Promise.resolve();

  const { promise, resolve } = Promise.withResolvers<void>();
  const senderId = contents.id;
  const finish = (): void => {
    clearTimeout(timer);
    ipcMain.off(IPC.flushDone, onDone);
    if (!contents.isDestroyed()) contents.off('destroyed', finish);
    pendingFlush = null;
    resolve();
  };
  const onDone = (event: IpcMainEvent): void => {
    if (event.sender.id === senderId) finish();
  };
  const timer = setTimeout(finish, FLUSH_CAP_MS);
  ipcMain.on(IPC.flushDone, onDone);
  contents.once('destroyed', finish);
  pendingFlush = promise;
  contents.send(IPC.flushRequest);
  return promise;
}

/** Only the built renderer's own files load; devtools and inline data are local too. */
function isLocalUrl(raw: string): boolean {
  try {
    const url = new URL(raw);
    if (url.protocol === 'devtools:' || url.protocol === 'data:' || url.protocol === 'blob:') return true;
    return url.protocol === 'file:' && fileURLToPath(url).startsWith(RENDERER_DIR + sep);
  } catch {
    return false;
  }
}

function createWindow(): void {
  const win = new BrowserWindow({
    width: 1440,
    height: 900,
    minWidth: 1100,
    minHeight: 700,
    show: false,
    backgroundColor: nativeTheme.shouldUseDarkColors ? BACKGROUND.dark : BACKGROUND.light,
    autoHideMenuBar: true,
    webPreferences: {
      preload: join(__dirname, 'preload.js'),
      contextIsolation: true,
      nodeIntegration: false,
      sandbox: true,
      backgroundThrottling: false,
    },
  });
  mainWindow = win;
  closeState = 'open';

  // No navigation, no new windows, no permissions, and nothing fetched from outside dist/renderer.
  const { webContents } = win;
  webContents.setWindowOpenHandler(() => ({ action: 'deny' }));
  webContents.on('will-navigate', (event) => event.preventDefault());
  webContents.session.setPermissionRequestHandler((_contents, _permission, callback) => callback(false));
  webContents.session.setPermissionCheckHandler(() => false);
  webContents.session.webRequest.onBeforeRequest((details, callback) => callback({ cancel: !isLocalUrl(details.url) }));

  win.once('ready-to-show', () => {
    win.show();
    win.focus();
  });
  win.on('close', (event) => {
    if (closeState === 'ready') return;
    event.preventDefault();
    if (closeState === 'flushing') return;
    closeState = 'flushing';
    void requestFlush(win).then(() => {
      closeState = 'ready';
      if (!win.isDestroyed()) win.close();
    });
  });
  win.on('closed', () => {
    if (mainWindow === win) mainWindow = null;
  });

  win.loadFile(join(RENDERER_DIR, 'index.html')).catch((err: unknown) => {
    const reason = err instanceof Error ? err.message : String(err);
    process.stderr.write(`explain-mr: the window could not load (${reason}). Run \`npm run build\` first.\n`);
  });
}

/** Before the app quits: the renderer saves (1 s cap) and every running generation is stopped. */
async function shutdown(): Promise<void> {
  const win = mainWindow;
  const flushed =
    win && closeState !== 'ready'
      ? requestFlush(win).then(() => {
          closeState = 'ready';
        })
      : Promise.resolve();
  await Promise.all([flushed, runs.cancelAll()]);
}

/** A second launch: bring the window forward and, when it named a change, reload onto that change. */
async function takeOver(spec: ChangeSpec | null): Promise<void> {
  if (spec) launchSpec = spec;
  const win = mainWindow;
  // With no window yet, the one about to be created asks for the launch spec when it loads.
  if (!win || win.isDestroyed() || closeState !== 'open' || quitState !== 'running') return;
  if (win.isMinimized()) win.restore();
  if (win.isVisible()) win.focus();
  if (!spec) return;
  await requestFlush(win);
  void runs.cancelAll();
  if (!win.isDestroyed()) win.webContents.reload();
}

function startPrimary(): void {
  registerIpc({
    contents: () => (mainWindow && !mainWindow.isDestroyed() ? mainWindow.webContents : null),
    launchSpec: () => launchSpec,
    runs,
    cliPath: join(__dirname, 'cli.js'),
  });

  // The other instance parsed its own argv against its own cwd and sent the result along.
  app.on('second-instance', (_event, _argv, _cwd, additionalData) => {
    let spec: ChangeSpec | null = null;
    if (isRecord(additionalData) && additionalData.launchSpec != null) {
      try {
        spec = asChangeSpec(additionalData.launchSpec);
      } catch {
        spec = null;
      }
    }
    void takeOver(spec);
  });

  app.on('before-quit', (event) => {
    if (quitState === 'ready') return;
    event.preventDefault();
    if (quitState === 'stopping') return;
    quitState = 'stopping';
    void shutdown().finally(() => {
      quitState = 'ready';
      app.quit();
    });
  });

  app.on('window-all-closed', () => app.quit());

  void app.whenReady().then(() => {
    const theme = process.env.EXPLAIN_MR_THEME;
    nativeTheme.themeSource = theme === 'dark' || theme === 'light' ? theme : 'system';
    createWindow();
  });
}

// Electron's own state (and with it the single-instance lock) lives under the app's data home,
// so a run with EXPLAIN_MR_HOME set shares nothing with the user's real sessions.
const userData = join(dataHome(), 'electron');
mkdirSync(userData, { recursive: true });
app.setPath('userData', userData);

const launch = launchSpecFromArgv(process.argv, process.cwd());
if (launch.error !== null) process.stderr.write(`explain-mr: ${launch.error}\n`);
launchSpec = launch.spec;

if (app.requestSingleInstanceLock({ launchSpec: launch.spec })) startPrimary();
else app.quit();
