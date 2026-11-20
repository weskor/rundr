#!/usr/bin/env node
// Entry for the `explain-mr` command: runs the built CLI bundle.

import { existsSync } from 'node:fs';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const cli = fileURLToPath(new URL('../dist/cli.js', import.meta.url));
if (!existsSync(cli)) {
  process.stderr.write('explain-mr: dist/cli.js is missing. Run `npm run build` in tools/explain-mr first.\n');
  process.exit(1);
}
createRequire(import.meta.url)(cli);
