#!/usr/bin/env node
// Game and load probe for this machine, which is also a gaming PC.
//
//   node scripts/loadcheck.mjs          prints jobs=N
//   node scripts/loadcheck.mjs --why    also prints the reason on stderr
//
// jobs=1 when a game is running or the 1-minute load is above half the cores,
// otherwise jobs=<cores / 2>. A game is a process whose exe or cwd is under a
// steamapps/common directory, gamescope, or a Proton/Wine .exe. The Steam
// client alone is not a game.

import { execFileSync } from 'node:child_process';
import { readdirSync, readFileSync, readlinkSync } from 'node:fs';
import os from 'node:os';
import { basename } from 'node:path';
import { pathToFileURL } from 'node:url';

const STEAM_GAME_DIR = /[\\/]steamapps[\\/]common[\\/]/i;
const GAMESCOPE = /^gamescope(-wl)?$/;
const WINDOWS_EXE = /\.exe$/i;

/** Pure: is this process a game? `argv0` is the first command line word. */
export function isGameProcess({ exe, cwd, argv0 }) {
  if (exe && STEAM_GAME_DIR.test(exe)) return true;
  if (cwd && STEAM_GAME_DIR.test(cwd)) return true;
  if (exe && GAMESCOPE.test(basename(exe))) return true;
  if (!argv0) return false;
  return GAMESCOPE.test(basename(argv0)) || STEAM_GAME_DIR.test(argv0) || WINDOWS_EXE.test(argv0);
}

function tryRead(fn) {
  try {
    return fn();
  } catch {
    return null;
  }
}

function linuxProcesses() {
  const out = [];
  for (const pid of readdirSync('/proc')) {
    if (!/^\d+$/.test(pid)) continue;
    const cmdline = tryRead(() => readFileSync(`/proc/${pid}/cmdline`, 'utf8'));
    if (!cmdline) continue; // kernel thread, or gone
    out.push({
      exe: tryRead(() => readlinkSync(`/proc/${pid}/exe`)),
      cwd: tryRead(() => readlinkSync(`/proc/${pid}/cwd`)),
      argv0: cmdline.split('\0')[0],
    });
  }
  return out;
}

function psProcesses() {
  const text = tryRead(() => execFileSync('ps', ['-axww', '-o', 'comm='], { encoding: 'utf8' }));
  if (!text) return [];
  return text
    .split('\n')
    .filter(Boolean)
    .map((line) => ({ exe: line.trim(), cwd: null, argv0: line.trim() }));
}

/** The first running game process, or null. */
export function findGame() {
  const processes = process.platform === 'linux' ? linuxProcesses() : psProcesses();
  const game = processes.find(isGameProcess);
  return game ? (game.exe ?? game.argv0) : null;
}

/** Pure: the job count for a given machine state. */
export function jobsFor({ cores, load1, game }) {
  if (game || load1 > cores / 2) return 1;
  return Math.max(1, Math.floor(cores / 2));
}

export function probe() {
  const cores = os.availableParallelism();
  const load1 = os.loadavg()[0];
  const game = findGame();
  const jobs = jobsFor({ cores, load1, game });
  let reason = `idle: ${cores} cores, 1-minute load ${load1.toFixed(2)}`;
  if (game) reason = `game running: ${game}`;
  else if (jobs === 1 && cores > 2) reason = `1-minute load ${load1.toFixed(2)} is above half of ${cores} cores`;
  return { jobs, cores, load1, game, reason };
}

/** Worker count for builds and test runs. */
export function jobs() {
  return probe().jobs;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const result = probe();
  if (process.argv.includes('--why')) process.stderr.write(`${result.reason}\n`);
  process.stdout.write(`jobs=${result.jobs}\n`);
}
