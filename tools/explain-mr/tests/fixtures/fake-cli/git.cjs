#!/usr/bin/env node
// A `git` that writes down how it was called and then runs the real one. The tests copy it into
// a temp bin directory as `git` with `git-logger.json` next to it: { log, git } where `log`
// gets one JSON array of arguments per call and `git` is the real binary.

'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawnSync } = require('node:child_process');

const config = JSON.parse(fs.readFileSync(path.join(path.dirname(process.argv[1]), 'git-logger.json'), 'utf8'));
const args = process.argv.slice(2);
fs.appendFileSync(config.log, `${JSON.stringify(args)}\n`);
const result = spawnSync(config.git, args, { stdio: 'inherit' });
process.exit(result.status === null ? 1 : result.status);
