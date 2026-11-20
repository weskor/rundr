import { describe, expect, it } from 'vitest';
import { buildPrompt } from '../../../src/core/gen/prompt';
import { extractJson, validateWalkthrough } from '../../../src/core/gen/validate';
import { changeOf, diffOf, excerptOf, fileOf, hunkOf, NARRATION } from './helpers';

// H1, by index: 0 context, 1 removed, 2 added, 3 blank added, 4 blank context, 5 context, 6 context.
const h1 = hunkOf('H1', [
  ' async function drain() {',
  '-  await job.run();',
  '+  await retry(job.run);',
  '+',
  ' ',
  '   return done;',
  ' }',
]);
const h2 = hunkOf('H2', ['+export function retry() {', '+  return 1;', '+}']);
const hLock = hunkOf('H3', ['-  "version": 1', '+  "version": 2']);
const hGone = hunkOf('H4', ['-export const legacy = true;']);
const hOmitted = hunkOf('H5', ['+export const big = 1;']);
const hLong = hunkOf('H6', Array.from({ length: 45 }, (_, i) => `+const v${i} = ${i};`));
const hRepeat = hunkOf('H7', ['+a();', '+b();', '+a();', '+b();']);

const diff = diffOf(
  fileOf('src/queue.ts', [h1]),
  fileOf('src/retry.ts', [h2], { status: 'added' }),
  fileOf('package-lock.json', [hLock], { isLock: true }),
  fileOf('src/old.ts', [hGone], { status: 'deleted' }),
  fileOf('src/big.ts', [hOmitted]),
  fileOf('src/long.ts', [hLong], { status: 'added' }),
  fileOf('src/repeat.ts', [hRepeat], { status: 'added' }),
);
/** What the prompt showed: everything except the lockfile, the deleted file and H5 (dropped for size). */
const included = new Set(['H1', 'H2', 'H6', 'H7']);

interface RawStep { title?: unknown; narration?: unknown; hunk?: unknown; excerpt?: unknown; focus?: unknown; edges?: unknown }
interface RawAnswer { title?: unknown; summary?: unknown; nodes?: unknown; edges?: unknown; steps: RawStep[] }

function valid(): RawAnswer {
  return {
    title: 'Retry failed jobs',
    summary: 'The queue retries a failing job.',
    nodes: [
      { id: 'queue', label: 'Queue', kind: 'module' },
      { id: 'retry', label: 'Retry helper', kind: 'function', detail: 'Three tries.' },
    ],
    edges: [{ from: 'queue', to: 'retry', label: 'calls' }],
    steps: [
      { title: 'Call the helper', narration: NARRATION, hunk: 'H1', excerpt: '-  await job.run();\n+  await retry(job.run);', focus: ['queue'], edges: [['queue', 'retry']] },
      { title: 'The helper', narration: NARRATION, hunk: 'H2', excerpt: '+export function retry() {\n+  return 1;\n+}', focus: ['retry'], edges: [] },
      { title: 'After the loop', narration: NARRATION, hunk: 'H1', excerpt: '   return done;\n }', focus: ['queue', 'retry'] },
    ],
  };
}

/** A valid answer with step 2 (index 1) patched. */
function withStep(patch: RawStep): RawAnswer {
  const answer = valid();
  answer.steps[1] = { ...answer.steps[1], ...patch };
  return answer;
}

function reasonsOf(raw: unknown): string[] {
  const result = validateWalkthrough(raw, diff, included);
  return result.ok ? [] : result.reasons;
}

function words(count: number): string {
  return Array.from({ length: count }, (_, i) => `word${i}`).join(' ');
}

describe('validateWalkthrough: a valid answer', () => {
  it('passes and sets hunkId, path, lineStart, lineEnd and the excerpt from the hunk', () => {
    const result = validateWalkthrough(valid(), diff, included);
    expect(result.ok).toBe(true);
    if (!result.ok) return;
    expect(result.value.title).toBe('Retry failed jobs');
    expect(result.value.nodes).toEqual(valid().nodes);
    expect(result.value.edges).toEqual(valid().edges);
    expect(result.value.steps).toEqual([
      {
        id: 's1', title: 'Call the helper', narration: NARRATION, hunkId: 'id-h1', hunkRef: 'H1', path: 'src/queue.ts',
        lineStart: 1, lineEnd: 2, excerpt: '-  await job.run();\n+  await retry(job.run);', focus: ['queue'], edges: [['queue', 'retry']],
      },
      {
        id: 's2', title: 'The helper', narration: NARRATION, hunkId: 'id-h2', hunkRef: 'H2', path: 'src/retry.ts',
        lineStart: 0, lineEnd: 2, excerpt: '+export function retry() {\n+  return 1;\n+}', focus: ['retry'], edges: [],
      },
      {
        id: 's3', title: 'After the loop', narration: NARRATION, hunkId: 'id-h1', hunkRef: 'H1', path: 'src/queue.ts',
        lineStart: 5, lineEnd: 6, excerpt: '   return done;\n }', focus: ['queue', 'retry'], edges: [],
      },
    ]);
  });

  it('refuses anything that is not an object', () => {
    expect(reasonsOf('a walkthrough')).toEqual(['the answer is not a JSON object']);
    expect(reasonsOf([valid()])).toEqual(['the answer is not a JSON object']);
    expect(reasonsOf(null)).toEqual(['the answer is not a JSON object']);
  });
});

describe('validateWalkthrough, check 1: counts, ids, kinds and text', () => {
  it('passes with 3 and with 6 steps, 2 and 12 nodes, 12 and 120 words', () => {
    const six = valid();
    six.steps = [...six.steps, ...valid().steps];
    six.nodes = Array.from({ length: 12 }, (_, i) => ({ id: i === 0 ? 'queue' : i === 1 ? 'retry' : `n${i}`, label: `Node ${i}`, kind: 'file' }));
    six.steps[0].narration = words(12);
    six.steps[1].narration = words(120);
    expect(reasonsOf(six)).toEqual([]);
    expect(reasonsOf(valid())).toEqual([]);
  });

  it('fails with 2 steps and with 7 steps', () => {
    const two = valid();
    two.steps = two.steps.slice(0, 2);
    expect(reasonsOf(two)).toEqual(['there are 2 steps; 3 to 6 are needed']);
    const seven = valid();
    seven.steps = [...seven.steps, ...valid().steps, valid().steps[0]];
    expect(reasonsOf(seven)).toEqual(['there are 7 steps; 3 to 6 are needed']);
    expect(reasonsOf({ ...valid(), steps: 'none' })).toEqual(['steps must be a list of 3 to 6 steps']);
  });

  it('fails with 1 node and with 13 nodes', () => {
    const one = valid();
    one.nodes = [{ id: 'queue', label: 'Queue', kind: 'module' }];
    one.edges = [];
    one.steps = one.steps.map((step) => ({ ...step, focus: ['queue'], edges: [] }));
    expect(reasonsOf(one)).toEqual(['there are 1 nodes; 2 to 12 are needed']);
    const thirteen = valid();
    thirteen.nodes = Array.from({ length: 13 }, (_, i) => ({ id: i === 0 ? 'queue' : i === 1 ? 'retry' : `n${i}`, label: `Node ${i}`, kind: 'file' }));
    expect(reasonsOf(thirteen)).toEqual(['there are 13 nodes; 2 to 12 are needed']);
  });

  it('fails on a node id used twice', () => {
    const answer = valid();
    answer.nodes = [...(valid().nodes as unknown[]), { id: 'queue', label: 'Again', kind: 'module' }];
    expect(reasonsOf(answer)).toEqual(['node 3: id "queue" is used by more than one node']);
  });

  it('fails on a kind outside NodeKind and passes on every kind inside it', () => {
    const bad = valid();
    bad.nodes = [{ id: 'queue', label: 'Queue', kind: 'service' }, { id: 'retry', label: 'Retry', kind: 'function' }];
    expect(reasonsOf(bad)).toEqual(['node 1: kind "service" is not one of file, module, function, type, data, actor, external, test, config']);
    const kinds = ['file', 'module', 'function', 'type', 'data', 'actor', 'external', 'test', 'config'];
    const all = valid();
    all.nodes = kinds.map((kind, i) => ({ id: i === 0 ? 'queue' : i === 1 ? 'retry' : kind, label: kind, kind }));
    expect(reasonsOf(all)).toEqual([]);
  });

  it('fails on an empty title, summary, step title or narration', () => {
    expect(reasonsOf({ ...valid(), title: '  ' })).toEqual(['title is missing or empty']);
    expect(reasonsOf({ ...valid(), summary: undefined })).toEqual(['summary is missing or empty']);
    expect(reasonsOf(withStep({ title: '' }))).toEqual(['step 2: title is missing or empty']);
    expect(reasonsOf(withStep({ narration: ' \n ' }))).toEqual(['step 2: narration is missing or empty']);
  });

  it('fails on a narration of 11 or of 121 words', () => {
    expect(reasonsOf(withStep({ narration: words(11) }))).toEqual(['step 2: narration has 11 words; 12 to 120 are accepted, 20 to 90 asked for']);
    expect(reasonsOf(withStep({ narration: words(121) }))).toEqual(['step 2: narration has 121 words; 12 to 120 are accepted, 20 to 90 asked for']);
  });
});

describe('validateWalkthrough, check 2: the hunk exists and was shown', () => {
  it('passes for a hunk that is in the diff and in the prompt', () => {
    expect(reasonsOf(withStep({ hunk: 'H2' }))).toEqual([]);
  });

  it('rejects an unknown hunk', () => {
    expect(reasonsOf(withStep({ hunk: 'H99' }))).toEqual(['step 2: hunk "H99" does not exist in the diff']);
    expect(reasonsOf(withStep({ hunk: 7 }))).toEqual(['step 2: hunk must be a hunk ref such as "H1", not 7']);
  });

  it('rejects a hunk from a lockfile or a deleted file, using what the prompt really showed', () => {
    const shown = buildPrompt(changeOf(), diff).includedRefs;
    expect(shown.has('H3')).toBe(false);
    expect(shown.has('H4')).toBe(false);
    const lock = validateWalkthrough(withStep({ hunk: 'H3', excerpt: excerptOf(hLock, 0, 1) }), diff, shown);
    expect(lock).toMatchObject({ ok: false, reasons: ['step 2: hunk H3 was not shown (lockfile, binary, deleted or omitted) and cannot be used'] });
    const gone = validateWalkthrough(withStep({ hunk: 'H4', excerpt: excerptOf(hGone, 0, 0) }), diff, shown);
    expect(gone).toMatchObject({ ok: false, reasons: ['step 2: hunk H4 was not shown (lockfile, binary, deleted or omitted) and cannot be used'] });
  });

  it('rejects a hunk that was dropped from the prompt for its size', () => {
    expect(reasonsOf(withStep({ hunk: 'H5', excerpt: excerptOf(hOmitted, 0, 0) }))).toEqual([
      'step 2: hunk H5 was not shown (lockfile, binary, deleted or omitted) and cannot be used',
    ]);
  });
});

describe('validateWalkthrough, check 3: the excerpt is one contiguous run of the hunk', () => {
  const notARun = 'step 2: excerpt is not a run of consecutive lines of H1; copy the lines exactly, in order, with their markers, skipping none';

  it('passes for any contiguous run, the whole hunk included', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: excerptOf(h1, 0, 6) }))).toEqual([]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: excerptOf(h1, 2, 2) }))).toEqual([]);
  });

  it('must-pass rule 4: an excerpt with its lines reordered is rejected', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+  await retry(job.run);\n-  await job.run();' }))).toEqual([notARun]);
  });

  it('must-pass rule 4: an excerpt that skips a line is rejected', () => {
    // Lines 1 and 5 of H1, both real, with 2, 3 and 4 left out.
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '-  await job.run();\n   return done;' }))).toEqual([notARun]);
    // Lines 0 and 2, with only line 1 left out.
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: ' async function drain() {\n+  await retry(job.run);' }))).toEqual([notARun]);
  });

  it('must-pass rule 4: an excerpt with the right text and the wrong marker is rejected', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+  await job.run();' }))).toEqual([notARun]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '   await retry(job.run);' }))).toEqual([notARun]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '-  await job.run();\n-  await retry(job.run);' }))).toEqual([notARun]);
  });

  it('rejects lines that exist in the diff but in another hunk', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+export function retry() {' }))).toEqual([notARun]);
  });

  it('normalises nothing but a trailing carriage return', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '-  await job.run();\r\n+  await retry(job.run);\r' }))).toEqual([]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '- await job.run();' }))).toEqual([notARun]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '-  await job.run(); ' }))).toEqual([notARun]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '-  AWAIT job.run();' }))).toEqual([notARun]);
  });

  it('rejects a line without a marker, an empty line and a trailing newline', () => {
    const unmarked = (line: number): string =>
      `step 2: excerpt line ${line} does not start with "+", "-" or a space (an empty unchanged line is one space)`;
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: 'await retry(job.run);' }))).toEqual([unmarked(1)]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+\n\n   return done;' }))).toEqual([unmarked(2)]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+  await retry(job.run);\n' }))).toEqual([unmarked(2)]);
    expect(reasonsOf(withStep({ excerpt: '' }))).toEqual([unmarked(1)]);
    expect(reasonsOf(withStep({ excerpt: ['+}'] }))).toEqual(['step 2: excerpt must be text, not ["+}"]']);
  });

  it('accepts 40 lines and rejects 41', () => {
    expect(reasonsOf(withStep({ hunk: 'H6', excerpt: excerptOf(hLong, 2, 41) }))).toEqual([]);
    expect(reasonsOf(withStep({ hunk: 'H6', excerpt: excerptOf(hLong, 2, 42) }))).toEqual(['step 2: excerpt has 41 lines; 1 to 40 are allowed']);
  });

  it('takes the first occurrence when the run occurs more than once', () => {
    const result = validateWalkthrough(withStep({ hunk: 'H7', excerpt: '+a();\n+b();' }), diff, included);
    expect(result.ok).toBe(true);
    if (result.ok) expect(result.value.steps[1]).toMatchObject({ hunkRef: 'H7', lineStart: 0, lineEnd: 1 });
  });
});

describe('validateWalkthrough, check 4: no blank-only excerpt', () => {
  const blank = 'step 2: excerpt is blank; at least one line needs text after its marker';

  it('rejects an excerpt of blank lines even though they are a real run of the hunk', () => {
    // Lines 3 and 4 of H1: a blank added line and a blank context line.
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+\n ' }))).toEqual([blank]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+' }))).toEqual([blank]);
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: ' ' }))).toEqual([blank]);
  });

  it('passes when a blank line comes with a line of text', () => {
    expect(reasonsOf(withStep({ hunk: 'H1', excerpt: '+\n \n   return done;' }))).toEqual([]);
  });
});

describe('validateWalkthrough, check 5: every node named exists', () => {
  it('passes when focus and edges use node ids and the edge is a top-level edge', () => {
    expect(reasonsOf(withStep({ focus: ['retry', 'queue'], edges: [['queue', 'retry']] }))).toEqual([]);
  });

  it('rejects an unknown node in focus, and an empty or missing focus', () => {
    expect(reasonsOf(withStep({ focus: ['queue', 'scheduler'] }))).toEqual(['step 2: focus names "scheduler", not a node id']);
    expect(reasonsOf(withStep({ focus: [] }))).toEqual(['step 2: focus needs at least one node id']);
    expect(reasonsOf(withStep({ focus: undefined }))).toEqual(['step 2: focus needs at least one node id']);
  });

  it('rejects a step edge with an unknown node, or one that is not a top-level edge', () => {
    expect(reasonsOf(withStep({ edges: [['queue', 'scheduler']] }))).toEqual(['step 2: edges: ["queue", "scheduler"] names a node that does not exist']);
    // The top-level edge runs queue -> retry; the reverse is not in it.
    expect(reasonsOf(withStep({ edges: [['retry', 'queue']] }))).toEqual(['step 2: edges: ["retry", "queue"] is not in the top-level edges']);
    expect(reasonsOf(withStep({ edges: ['queue'] }))).toEqual(['step 2: edges: an entry is not a [from, to] pair of node ids']);
  });

  it('rejects a top-level edge whose end is not a node', () => {
    const answer = valid();
    answer.edges = [{ from: 'queue', to: 'retry' }, { from: 'queue', to: 'scheduler' }];
    expect(reasonsOf(answer)).toEqual(['edge 2: "scheduler" is not a node id']);
  });
});

describe('validateWalkthrough: reasons', () => {
  it('adds one reason per failed rule, each naming its step', () => {
    const answer = valid();
    answer.steps[0] = { ...answer.steps[0], narration: 'Too short.', focus: ['nobody'] };
    answer.steps[2] = { ...answer.steps[2], hunk: 'H42', edges: [['retry', 'queue']] };
    expect(reasonsOf(answer)).toEqual([
      'step 1: narration has 2 words; 12 to 120 are accepted, 20 to 90 asked for',
      'step 1: focus names "nobody", not a node id',
      'step 3: hunk "H42" does not exist in the diff',
      'step 3: edges: ["retry", "queue"] is not in the top-level edges',
    ]);
  });

  it('returns the title and summary that parsed, for the fallback summary', () => {
    const result = validateWalkthrough({ title: 'Retry failed jobs', summary: 'It retries.', steps: [] }, diff, included);
    expect(result).toMatchObject({ ok: false, partial: { title: 'Retry failed jobs', summary: 'It retries.' } });
    const onlyTitle = validateWalkthrough({ title: 'Retry failed jobs' }, diff, included);
    expect(onlyTitle).toMatchObject({ ok: false, partial: { title: 'Retry failed jobs' } });
    expect(onlyTitle.ok === false && onlyTitle.partial).not.toHaveProperty('summary');
    const neither = validateWalkthrough({ steps: [] }, diff, included);
    expect(neither.ok === false && neither.partial).toBeUndefined();
  });

  it('clips what it quotes from the answer and caps the list', () => {
    const long = 'x'.repeat(500);
    const [reason] = reasonsOf(withStep({ hunk: long }));
    expect(reason.length).toBeLessThan(120);
    const many = valid();
    many.steps = Array.from({ length: 60 }, () => ({ title: '', narration: '', hunk: 'H99', excerpt: 'x', focus: [] }));
    const reasons = reasonsOf(many);
    expect(reasons).toHaveLength(41);
    expect(reasons[40]).toMatch(/^and \d+ more failed checks$/);
  });
});

describe('extractJson', () => {
  const object = { title: 'T', steps: [{ excerpt: '+if (a) { b(); }\n+"}"' }] };
  const json = JSON.stringify(object);

  it('reads a bare JSON object', () => {
    expect(extractJson(json)).toEqual(object);
    expect(extractJson(`\n  ${JSON.stringify(object, null, 2)}\n`)).toEqual(object);
  });

  it('strips a code fence and surrounding prose', () => {
    expect(extractJson(`\`\`\`json\n${json}\n\`\`\``)).toEqual(object);
    expect(extractJson(`Here is the walkthrough:\n\n\`\`\`\n${json}\n\`\`\`\nLet me know if it helps.`)).toEqual(object);
  });

  it('matches the closing brace past braces and quotes inside strings', () => {
    expect(extractJson(`${json} and then {"another": 1}`)).toEqual(object);
  });

  it('moves on to a later brace when the first is not JSON', () => {
    expect(extractJson(`I looked at {the diff} first. ${json}`)).toEqual(object);
  });

  it('returns undefined when there is no JSON object', () => {
    expect(extractJson('')).toBeUndefined();
    expect(extractJson('I could not produce a walkthrough.')).toBeUndefined();
    expect(extractJson('{"title": "cut off')).toBeUndefined();
    expect(extractJson('[1, 2, 3]')).toBeUndefined();
  });
});
