import { describe, expect, it } from 'vitest';
import { buildSummary } from '../../../src/core/gen/fallback';
import { changeOf, diffOf, fileOf, hunkOf } from './helpers';

const diff = diffOf(
  fileOf('src/queue.ts', [hunkOf('H1', [' a', '-b', '+c', '+d'])]),
  fileOf('package-lock.json', [hunkOf('H2', ['-1', '+2'])], { isLock: true }),
  fileOf('logo.png', [], { binary: true, status: 'added' }),
);
const reasons = ['step 1: hunk "H9" does not exist in the diff'];
const now = new Date('2026-11-18T22:00:00.000Z');

describe('buildSummary', () => {
  it("uses the model's own title and summary when those parsed", () => {
    const summary = buildSummary(changeOf(), diff, { title: 'Model title', summary: 'Model summary.' }, reasons, { model: 'claude-fake-1', attempts: 2, now });
    expect(summary).toEqual({
      version: 1,
      kind: 'summary',
      title: 'Model title',
      summary: 'Model summary.',
      nodes: [],
      edges: [],
      steps: [],
      meta: {
        generatedAt: '2026-11-18T22:00:00.000Z',
        cli: 'claude',
        model: 'claude-fake-1',
        attempts: 2,
        base: 'a'.repeat(40),
        head: 'b'.repeat(40),
        fallbackReasons: reasons,
      },
    });
  });

  it('falls back to the change title, description, commit subjects and file stats', () => {
    const change = changeOf({
      commits: [
        { sha: 'c'.repeat(40), subject: 'Add the retry helper', body: '' },
        { sha: 'b'.repeat(40), subject: 'Use it in the queue', body: '' },
      ],
    });
    const summary = buildSummary(change, diff, undefined, reasons, { model: 'claude-fake-1', attempts: 2, now });
    expect(summary.kind).toBe('summary');
    expect(summary.title).toBe('Retry failed jobs');
    expect(summary.summary).toBe([
      'Jobs that fail are now retried before the queue gives up.',
      '',
      'Commits (2):',
      '- Add the retry helper',
      '- Use it in the queue',
      '',
      'Files changed (3), +3 -2:',
      '- modified src/queue.ts (+2 -1)',
      '- modified package-lock.json (+1 -1, lockfile)',
      '- added logo.png (+0 -0, binary)',
    ].join('\n'));
    // No model text went into it, so it does not claim a model.
    expect(summary.meta).toMatchObject({ cli: 'none', model: null, attempts: 2, fallbackReasons: reasons });
    expect(summary.nodes).toEqual([]);
    expect(summary.edges).toEqual([]);
    expect(summary.steps).toEqual([]);
  });

  it('mixes them per field and names the change by its label when it has no title', () => {
    const onlyTitle = buildSummary(changeOf(), diff, { title: 'Model title' }, reasons, { now });
    expect(onlyTitle.title).toBe('Model title');
    expect(onlyTitle.summary).toContain('Files changed (3), +3 -2:');
    expect(onlyTitle.meta.cli).toBe('claude');

    const untitled = buildSummary(changeOf({ title: '  ', description: '' }), diff, {}, reasons, { now });
    expect(untitled.title).toBe('fixture bbbbbbb');
    expect(untitled.summary.startsWith('Commits (1):')).toBe(true);
  });
});
