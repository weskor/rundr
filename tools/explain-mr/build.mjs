#!/usr/bin/env node
// Builds everything into dist/:
//   dist/main.js      electron main      (esbuild, cjs)
//   dist/preload.js   sandboxed preload  (esbuild, cjs)
//   dist/cli.js       generator CLI      (esbuild, cjs)
//   dist/renderer/    the window         (vite)
//
//   node build.mjs               build once
//   node build.mjs --if-needed   build only when a source is newer than the last build
//   node build.mjs --dev         build, rebuild on change, and run Electron (Ctrl-R reloads the window)

import { spawn } from 'node:child_process';
import { existsSync, mkdirSync, readdirSync, statSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import * as esbuild from 'esbuild';
import { build as viteBuild } from 'vite';

const root = dirname(fileURLToPath(import.meta.url));
const dist = join(root, 'dist');
const stamp = join(dist, '.stamp');
const flags = new Set(process.argv.slice(2));
const dev = flags.has('--dev');

const outputs = ['main.js', 'preload.js', 'cli.js', 'renderer/index.html'].map((f) => join(dist, f));
const viteConfig = join(root, 'vite.config.mts');
const inputs = ['src', 'build.mjs', 'vite.config.mts', 'tsconfig.json', 'package.json'].map((f) => join(root, f));

function newestMtime(path) {
  const stat = statSync(path);
  if (!stat.isDirectory()) return stat.mtimeMs;
  let newest = stat.mtimeMs;
  for (const entry of readdirSync(path)) newest = Math.max(newest, newestMtime(join(path, entry)));
  return newest;
}

function upToDate() {
  if (!existsSync(stamp) || !outputs.every((f) => existsSync(f))) return false;
  const builtAt = statSync(stamp).mtimeMs;
  return inputs.every((path) => newestMtime(path) <= builtAt);
}

/** @type {import('esbuild').BuildOptions} */
const nodeBundle = {
  bundle: true,
  platform: 'node',
  format: 'cjs',
  target: 'node22',
  sourcemap: true,
  external: ['electron'],
  logLevel: 'info',
  absWorkingDir: root,
};

const nodeBundles = [
  { ...nodeBundle, entryPoints: ['src/main/index.ts'], outfile: 'dist/main.js' },
  { ...nodeBundle, entryPoints: ['src/preload/index.ts'], outfile: 'dist/preload.js' },
  { ...nodeBundle, entryPoints: ['src/cli/main.ts'], outfile: 'dist/cli.js' },
];

async function buildOnce() {
  const started = Date.now();
  await Promise.all(nodeBundles.map((options) => esbuild.build(options)));
  await viteBuild({ configFile: viteConfig, logLevel: 'warn' });
  mkdirSync(dist, { recursive: true });
  writeFileSync(stamp, `${new Date().toISOString()}\n`);
  console.log(`built dist/ in ${Date.now() - started} ms`);
}

async function runDev() {
  const contexts = await Promise.all(nodeBundles.map((options) => esbuild.context(options)));
  await Promise.all(contexts.map((context) => context.watch()));
  const watcher = await viteBuild({
    configFile: viteConfig,
    logLevel: 'warn',
    build: { watch: {} },
  });
  await Promise.all(contexts.map((context) => context.rebuild()));
  if ('on' in watcher) {
    await new Promise((resolve) => {
      const onEvent = (event) => {
        if (event.code !== 'END' && event.code !== 'ERROR') return;
        watcher.off('event', onEvent);
        resolve(undefined);
      };
      watcher.on('event', onEvent);
    });
  }

  const electron = createRequire(import.meta.url)('electron');
  const passthrough = process.argv.slice(2).filter((arg) => arg !== '--dev');
  const child = spawn(electron, [root, '--', ...passthrough], { stdio: 'inherit' });
  child.on('exit', async (code) => {
    if ('close' in watcher) await watcher.close();
    await Promise.all(contexts.map((context) => context.dispose()));
    process.exit(code ?? 0);
  });
}

if (dev) {
  await runDev();
} else if (flags.has('--if-needed') && upToDate()) {
  console.log('dist/ is up to date');
} else {
  await buildOnce();
}
