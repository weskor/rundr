#!/usr/bin/env node
// Runs a command on a virtual X display, so Electron windows opened by tests never appear on
// the desktop. On Linux with xvfb-run installed the command runs under `xvfb-run -a`;
// everywhere else it runs as given.
//
//   node scripts/xvfb.mjs playwright test
//
// Use this, not a bare `xvfb-run`: on a Wayland session Electron ignores DISPLAY and opens its
// window on the real desktop unless the Wayland variables are taken out of its environment.

import { spawn, spawnSync } from 'node:child_process';

const command = process.argv.slice(2);
if (command.length === 0) {
  process.stderr.write('usage: node scripts/xvfb.mjs <command> [args…]\n');
  process.exit(1);
}

const hasXvfb =
  process.platform === 'linux' && spawnSync('xvfb-run', ['--help'], { stdio: 'ignore' }).error === undefined;

let argv = command;
const env = { ...process.env };
if (hasXvfb) {
  // The screen is larger than the app's default 1440 x 900 window, at 1x whatever the desktop uses.
  argv = ['xvfb-run', '-a', '-s', '-screen 0 1920x1200x24', ...command];
  delete env.WAYLAND_DISPLAY;
  delete env.GDK_SCALE;
  delete env.GDK_DPI_SCALE;
  env.XDG_SESSION_TYPE = 'x11';
  env.GDK_BACKEND = 'x11';
  env.OZONE_PLATFORM = 'x11';
  env.ELECTRON_OZONE_PLATFORM_HINT = 'x11';
}

const child = spawn(argv[0], argv.slice(1), { stdio: 'inherit', env, shell: process.platform === 'win32' });
child.on('error', (err) => {
  process.stderr.write(`${argv[0]}: ${err.message}\n`);
  process.exit(1);
});
child.on('exit', (code, signal) => {
  process.exit(signal ? 1 : (code ?? 1));
});
