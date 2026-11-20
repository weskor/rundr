import { createHash } from 'node:crypto';
import { chmodSync, renameSync, rmSync } from 'node:fs';
import { join } from 'node:path';
import { afterAll, beforeAll, describe, expect, it } from 'vitest';
import { loadDiff, parseDiff } from '../../../src/core/diff';
import type { DiffFile, DiffModel } from '../../../src/shared/types';
import { cleanup, commitAll, lines, makeRepo, write } from './helpers';

const BASE = 'a'.repeat(40);
const HEAD = 'b'.repeat(40);

function patchFor(path: string, body: string[], header = '@@ -1,3 +1,3 @@ function f() {'): string {
  return [`diff --git a/${path} b/${path}`, 'index 1111111..2222222 100644', `--- a/${path}`, `+++ b/${path}`, header, ...body, ''].join('\n');
}
const rawFor = (path: string): string => `:100644 100644 1111111 2222222 M\0${path}\0`;

describe('parseDiff on patch text', () => {
  const body = [' one', '-two', '+TWO', ' three'];

  it('reads a hunk: header numbers, section, markers and line numbers', () => {
    const model = parseDiff(patchFor('src/a b.ts', body), rawFor('src/a b.ts'), BASE, HEAD);
    expect(model.base).toBe(BASE);
    expect(model.head).toBe(HEAD);
    expect(model.files).toHaveLength(1);
    const file = model.files[0];
    expect(file).toMatchObject({ path: 'src/a b.ts', oldPath: null, status: 'modified', binary: false, isLock: false, additions: 1, deletions: 1 });
    const hunk = file.hunks[0];
    expect(hunk).toMatchObject({
      ref: 'H1', header: '@@ -1,3 +1,3 @@ function f() {', oldStart: 1, oldLines: 3, newStart: 1, newLines: 3, section: 'function f() {',
    });
    expect(hunk.lines).toEqual([
      { marker: ' ', text: 'one', oldNo: 1, newNo: 1 },
      { marker: '-', text: 'two', oldNo: 2, newNo: null },
      { marker: '+', text: 'TWO', oldNo: null, newNo: 2 },
      { marker: ' ', text: 'three', oldNo: 3, newNo: 3 },
    ]);
  });

  it('hashes the path, the header and the raw body lines into a 12-hex id', () => {
    const model = parseDiff(patchFor('src/a b.ts', body), rawFor('src/a b.ts'), BASE, HEAD);
    const expected = createHash('sha1')
      .update('src/a b.ts\n@@ -1,3 +1,3 @@ function f() {\n one\n-two\n+TWO\n three')
      .digest('hex')
      .slice(0, 12);
    expect(model.files[0].hunks[0].id).toBe(expected);
  });

  it('gives the same id on a second parse and another id for other content, path or header', () => {
    const id = (path: string, b: string[], header?: string): string =>
      parseDiff(patchFor(path, b, header), rawFor(path), BASE, HEAD).files[0].hunks[0].id;
    const first = id('x.ts', body);
    expect(id('x.ts', body)).toBe(first);
    expect(id('x.ts', [' one', '-two', '+2', ' three'])).not.toBe(first);
    expect(id('y.ts', body)).not.toBe(first);
    expect(id('x.ts', body, '@@ -5,3 +5,3 @@ function f() {')).not.toBe(first);
  });

  it('reads the body by the header counts, so a changed line that looks like a header stays a line', () => {
    const tricky = ['-diff --git a/x b/x', '+@@ -1,2 +1,2 @@', ' keep'];
    const model = parseDiff(patchFor('t.txt', tricky, '@@ -1,2 +1,2 @@'), rawFor('t.txt'), BASE, HEAD);
    expect(model.files).toHaveLength(1);
    expect(model.files[0].hunks).toHaveLength(1);
    expect(model.files[0].hunks[0].lines.map((l) => l.marker + l.text)).toEqual(tricky);
  });

  it('defaults a missing count in the header to one line', () => {
    const model = parseDiff(patchFor('one.txt', ['-a', '+b'], '@@ -1 +1 @@'), rawFor('one.txt'), BASE, HEAD);
    expect(model.files[0].hunks[0]).toMatchObject({ oldStart: 1, oldLines: 1, newStart: 1, newLines: 1, section: '' });
  });

  it('joins the two sections git prints for a type change into one file', () => {
    const patch = [
      'diff --git a/link b/link', 'deleted file mode 100644', '--- a/link', '+++ /dev/null', '@@ -1 +0,0 @@', '-text',
      'diff --git a/link b/link', 'new file mode 120000', '--- /dev/null', '+++ b/link', '@@ -0,0 +1 @@', '+target', '\\ No newline at end of file',
      patchFor('next.txt', body),
    ].join('\n');
    const raw = ':100644 120000 1111111 2222222 T\0link\0:100644 100644 1111111 2222222 M\0next.txt\0';
    const model = parseDiff(patch, raw, BASE, HEAD);
    expect(model.files.map((f) => [f.path, f.status, f.hunks.map((h) => h.ref)])).toEqual([
      ['link', 'modified', ['H1', 'H2']],
      ['next.txt', 'modified', ['H3']],
    ]);
    expect(model.files[0].hunks[1].lines).toEqual([{ marker: '+', text: 'target', oldNo: null, newNo: 1, noEol: true }]);
  });

  it('returns no files for an empty diff', () => {
    expect(parseDiff('', '', BASE, HEAD)).toEqual({ base: BASE, head: HEAD, files: [] });
  });
});

describe('loadDiff on a real repository', () => {
  let repo: string;
  let base: string;
  let head: string;
  let model: DiffModel;
  const file = (path: string): DiffFile => {
    const found = model.files.find((f) => f.path === path);
    if (found === undefined) throw new Error(`no ${path} in the diff`);
    return found;
  };

  beforeAll(async () => {
    repo = makeRepo();
    write(repo, 'mod.txt', lines('line', 30));
    write(repo, 'gone.txt', 'bye\nfor now\n');
    write(repo, 'old name.txt', lines('moved', 10));
    write(repo, 'ren-old.ts', lines('const v', 10));
    write(repo, 'bin.dat', Buffer.from([0, 1, 2, 0, 255, 0, 7]));
    write(repo, 'mode.sh', 'echo hi\n');
    write(repo, 'noeol.txt', 'a\nb');
    write(repo, 'dir with space/file name.txt', 'x\n');
    write(repo, 'package-lock.json', '{}\n');
    base = commitAll(repo, 'base');

    write(repo, 'mod.txt', lines('line', 30).replace('line 2\n', 'line 2 changed\n').replace('line 28\n', 'line 28 changed\n'));
    rmSync(join(repo, 'gone.txt'));
    renameSync(join(repo, 'old name.txt'), join(repo, 'new name.txt'));
    renameSync(join(repo, 'ren-old.ts'), join(repo, 'ren-new.ts'));
    write(repo, 'ren-new.ts', lines('const v', 10).replace('const v 5\n', 'const v five\n'));
    write(repo, 'bin.dat', Buffer.from([0, 9, 9, 0, 255, 0, 8, 0]));
    write(repo, 'noeol.txt', 'a\nc');
    write(repo, 'dir with space/file name.txt', 'y\n');
    write(repo, 'package-lock.json', '{ "lockfileVersion": 3 }\n');
    write(repo, 'added.txt', 'new one\nnew two\n');
    chmodSync(join(repo, 'mode.sh'), 0o755);
    head = commitAll(repo, 'head');
    model = await loadDiff(repo, base, head);
  });
  afterAll(cleanup);

  it('lists every changed file once, with base and head', () => {
    expect(model.base).toBe(base);
    expect(model.head).toBe(head);
    expect(model.files.map((f) => f.path).sort()).toEqual([
      'added.txt', 'bin.dat', 'dir with space/file name.txt', 'gone.txt', 'mod.txt', 'mode.sh',
      'new name.txt', 'noeol.txt', 'package-lock.json', 'ren-new.ts',
    ]);
  });

  it('modified: two hunks in one file, with old and new line numbers', () => {
    const f = file('mod.txt');
    expect(f).toMatchObject({ status: 'modified', oldPath: null, binary: false, additions: 2, deletions: 2 });
    expect(f.hunks).toHaveLength(2);
    expect(f.hunks[0]).toMatchObject({ oldStart: 1, oldLines: 5, newStart: 1, newLines: 5 });
    expect(f.hunks[1]).toMatchObject({ oldStart: 25, oldLines: 6, newStart: 25, newLines: 6 });
    expect(f.hunks[1].header.startsWith('@@ -25,6 +25,6 @@')).toBe(true);
    expect(f.hunks[0].lines).toEqual([
      { marker: ' ', text: 'line 1', oldNo: 1, newNo: 1 },
      { marker: '-', text: 'line 2', oldNo: 2, newNo: null },
      { marker: '+', text: 'line 2 changed', oldNo: null, newNo: 2 },
      { marker: ' ', text: 'line 3', oldNo: 3, newNo: 3 },
      { marker: ' ', text: 'line 4', oldNo: 4, newNo: 4 },
      { marker: ' ', text: 'line 5', oldNo: 5, newNo: 5 },
    ]);
    expect(f.hunks[1].lines.find((l) => l.marker === '+')).toEqual({ marker: '+', text: 'line 28 changed', oldNo: null, newNo: 28 });
  });

  it('added: every line is an addition numbered on the new side', () => {
    const f = file('added.txt');
    expect(f).toMatchObject({ status: 'added', oldPath: null, additions: 2, deletions: 0 });
    expect(f.hunks[0].lines).toEqual([
      { marker: '+', text: 'new one', oldNo: null, newNo: 1 },
      { marker: '+', text: 'new two', oldNo: null, newNo: 2 },
    ]);
  });

  it('deleted: every line is a deletion numbered on the old side', () => {
    const f = file('gone.txt');
    expect(f).toMatchObject({ status: 'deleted', additions: 0, deletions: 2 });
    expect(f.hunks[0].lines.map((l) => [l.marker, l.oldNo, l.newNo])).toEqual([['-', 1, null], ['-', 2, null]]);
  });

  it('renamed without edits: both paths, no hunks', () => {
    expect(file('new name.txt')).toMatchObject({ status: 'renamed', oldPath: 'old name.txt', binary: false, hunks: [], additions: 0, deletions: 0 });
  });

  it('renamed with edits: both paths and the hunk', () => {
    const f = file('ren-new.ts');
    expect(f).toMatchObject({ status: 'renamed', oldPath: 'ren-old.ts', additions: 1, deletions: 1 });
    expect(f.hunks).toHaveLength(1);
    expect(f.hunks[0].lines.filter((l) => l.marker !== ' ').map((l) => l.marker + l.text)).toEqual(['-const v 5', '+const v five']);
  });

  it('binary: flagged, no hunks', () => {
    expect(file('bin.dat')).toMatchObject({ status: 'modified', binary: true, hunks: [], additions: 0, deletions: 0 });
  });

  it('mode-only change: a modified file with no hunks that is not binary', () => {
    expect(file('mode.sh')).toMatchObject({ status: 'modified', binary: false, hunks: [] });
  });

  it('no newline at end of file: sets noEol on the line before, and is not a line itself', () => {
    const hunk = file('noeol.txt').hunks[0];
    expect(hunk.lines).toEqual([
      { marker: ' ', text: 'a', oldNo: 1, newNo: 1 },
      { marker: '-', text: 'b', oldNo: 2, newNo: null, noEol: true },
      { marker: '+', text: 'c', oldNo: null, newNo: 2, noEol: true },
    ]);
  });

  it('keeps a path with spaces whole', () => {
    const f = file('dir with space/file name.txt');
    expect(f.status).toBe('modified');
    expect(f.hunks[0].lines.map((l) => l.marker + l.text)).toEqual(['-x', '+y']);
  });

  it('flags lockfiles', () => {
    expect(file('package-lock.json').isLock).toBe(true);
    expect(file('mod.txt').isLock).toBe(false);
  });

  it('numbers hunk refs H1..Hn over the whole diff in order', () => {
    const refs = model.files.flatMap((f) => f.hunks.map((h) => h.ref));
    expect(refs.length).toBeGreaterThanOrEqual(8);
    expect(refs).toEqual(refs.map((_, i) => `H${i + 1}`));
  });

  it('gives every hunk its own 12-hex id, the same on a second load', async () => {
    const ids = model.files.flatMap((f) => f.hunks.map((h) => h.id));
    for (const id of ids) expect(id).toMatch(/^[0-9a-f]{12}$/);
    expect(new Set(ids).size).toBe(ids.length);
    const again = await loadDiff(repo, base, head);
    expect(again.files.flatMap((f) => f.hunks.map((h) => h.id))).toEqual(ids);
    expect(again).toEqual(model);
  });

  it('refuses anything but full commit ids', async () => {
    await expect(loadDiff(repo, 'HEAD~1', head)).rejects.toThrow();
    await expect(loadDiff(repo, base, '--output=/tmp/x')).rejects.toThrow();
  });
});
