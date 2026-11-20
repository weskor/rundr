#!/usr/bin/env node
// A stand-in for the `claude` CLI in the generator tests. The tests copy this file into a temp
// bin directory as an executable named `claude` and write `scenario.json` next to it; the
// child environment is stripped to an allowlist, so the scenario cannot come from env vars.
//
// scenario.json:
//   record   file that gets one JSON line per invocation: { kind, argv, stdin, env, cwd, cwdEntries, pid },
//            plus { kind: "sigterm", pid } when a hanging call handles SIGTERM
//   help     "with-tools" (default) | "without-tools"
//   auth     "subscription" (default) | "api-key" | "logged-out" | "garbage"
//   calls    what the n-th `-p` invocation does (the last entry repeats):
//     { mode: "answer", text }                  exit 0, a result envelope holding `text`
//     { mode: "error-envelope", message }       exit 0, an envelope with is_error: true
//     { mode: "exit", code, stderr, stdout }    prints, then exits with `code`
//     { mode: "empty" }                         exit 0, prints nothing
//     { mode: "raw", stdout }                   exit 0, prints `stdout` as it is
//     { mode: "flood", bytes }                  prints `bytes` bytes, then hangs
//     { mode: "hang", grandchild, onSigterm }   never exits on its own;
//         grandchild: { pidFile, ignoreSigterm }  starts a child that shares stdout; once it is up
//                                                 (and ignoring SIGTERM if asked) it writes its pid
//         onSigterm:  { stdout }                  on SIGTERM prints `stdout` and exits 0

'use strict';

const fs = require('node:fs');
const path = require('node:path');
const { spawn } = require('node:child_process');

const home = path.dirname(process.argv[1]);
const scenario = JSON.parse(fs.readFileSync(path.join(home, 'scenario.json'), 'utf8'));
const recordFile = scenario.record || path.join(home, 'record.jsonl');
const argv = process.argv.slice(2);

function previousPrints() {
  if (!fs.existsSync(recordFile)) return 0;
  return fs.readFileSync(recordFile, 'utf8').split('\n').filter((line) => line.includes('"kind":"print"')).length;
}

function record(kind, stdin) {
  const entry = { kind, argv, stdin, env: process.env, cwd: process.cwd(), cwdEntries: fs.readdirSync(process.cwd()), pid: process.pid };
  fs.appendFileSync(recordFile, `${JSON.stringify(entry)}\n`);
}

function envelope(fields) {
  return `${JSON.stringify({
    type: 'result',
    subtype: 'success',
    is_error: false,
    duration_ms: 1,
    num_turns: 1,
    session_id: 'fake-session',
    total_cost_usd: 0,
    modelUsage: { 'claude-fake-1': { inputTokens: 1, outputTokens: 1 } },
    ...fields,
  })}\n`;
}

function finish(code, stdout, stderr) {
  if (stderr) process.stderr.write(stderr);
  process.stdout.write(stdout || '', () => process.exit(code));
}

function hang(call) {
  if (call.onSigterm) {
    process.on('SIGTERM', () => {
      fs.appendFileSync(recordFile, `${JSON.stringify({ kind: 'sigterm', pid: process.pid })}\n`);
      finish(0, call.onSigterm.stdout);
    });
  }
  if (call.grandchild) {
    const body = [
      call.grandchild.ignoreSigterm ? "process.on('SIGTERM', () => {});" : '',
      `require('node:fs').writeFileSync(${JSON.stringify(call.grandchild.pidFile)}, String(process.pid));`,
      'setInterval(() => {}, 1000);',
    ].join('\n');
    spawn(process.execPath, ['-e', body], { stdio: ['ignore', 'inherit', 'inherit'] });
  }
  setInterval(() => {}, 1000);
}

function print(stdin) {
  const calls = Array.isArray(scenario.calls) && scenario.calls.length > 0 ? scenario.calls : [{ mode: 'empty' }];
  const call = calls[Math.min(previousPrints(), calls.length - 1)];
  record('print', stdin);
  switch (call.mode) {
    case 'answer':
      finish(0, envelope({ result: call.text }));
      break;
    case 'error-envelope':
      finish(0, envelope({ subtype: 'error_during_execution', is_error: true, result: call.message || 'Something went wrong' }));
      break;
    case 'exit':
      finish(call.code, call.stdout, call.stderr);
      break;
    case 'empty':
      finish(0);
      break;
    case 'raw':
      finish(0, call.stdout);
      break;
    case 'flood':
      process.stdout.write('x'.repeat(call.bytes));
      setInterval(() => {}, 1000);
      break;
    case 'hang':
      hang(call);
      break;
    default:
      finish(70, '', `fake claude: unknown mode ${JSON.stringify(call.mode)}\n`);
  }
}

if (argv.includes('--help')) {
  record('help', '');
  const toolsLine = scenario.help === 'without-tools'
    ? ''
    : '  --tools <tools...>                    Built-in tools to make available: "" for none\n';
  finish(0, [
    'Usage: claude [options] [command] [prompt]\n',
    '\n',
    'Options:\n',
    '  --allowedTools, --allowed-tools <tools...>\n',
    '      Comma or space-separated list of tool names to allow\n',
    '  --mcp-config <configs...>             Load MCP servers; the docs also describe --tools\n',
    '  -p, --print                           Print response and exit\n',
    toolsLine,
    '  --model <model>                       Model for the current session\n',
  ].join(''));
} else if (argv[0] === 'auth' && argv[1] === 'status') {
  record('auth', '');
  if (scenario.auth === 'api-key') {
    finish(0, `${JSON.stringify({ loggedIn: true, authMethod: 'api_key', apiProvider: 'firstParty' }, null, 2)}\n`);
  } else if (scenario.auth === 'logged-out') {
    finish(1, `${JSON.stringify({ loggedIn: false, authMethod: 'none', apiProvider: 'firstParty' }, null, 2)}\n`);
  } else if (scenario.auth === 'garbage') {
    finish(0, 'Not logged in\n');
  } else {
    finish(0, `${JSON.stringify({ loggedIn: true, authMethod: 'claude.ai', apiProvider: 'firstParty', subscriptionType: 'max' }, null, 2)}\n`);
  }
} else if (argv.includes('-p')) {
  const chunks = [];
  process.stdin.on('data', (chunk) => chunks.push(chunk));
  process.stdin.on('end', () => print(Buffer.concat(chunks).toString('utf8')));
} else {
  record('other', '');
  finish(64, '', 'fake claude: unexpected arguments\n');
}
