// HTML strings for code rows, pure. Rows are filled with highlight.js markup; search matches are
// wrapped into that markup afterwards, by text offset, without parsing it into a tree.

import type { Hit } from './rows';

const ENTITIES: Record<string, string> = { '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#x27;' };

export function escapeHtml(text: string): string {
  return text.replace(/[&<>"']/g, (char) => ENTITIES[char]);
}

/**
 * Wraps the text ranges `hits` of an escaped HTML string in `<mark class="rv-hit">`. Offsets
 * count characters of the text the markup shows (an entity is one character, a tag none). The
 * hit that starts at `currentCol` gets `is-current`. A mark is closed and reopened around any
 * tag inside it, so the result nests properly whatever spans the highlighter produced.
 * `hits` must be sorted, non-empty ranges that do not overlap.
 */
export function markHtml(html: string, hits: readonly Hit[], currentCol: number): string {
  let out = '';
  let i = 0;
  let pos = 0; // text offset of the character at `i`
  let next = 0; // the hit being looked for, or being filled while `open` is set
  let open = '';
  while (i < html.length && (next < hits.length || open !== '')) {
    if (html[i] === '<') {
      const end = html.indexOf('>', i) + 1 || html.length;
      const tag = html.slice(i, end);
      out += open === '' ? tag : `</mark>${tag}${open}`;
      i = end;
      continue;
    }
    if (open === '' && pos === hits[next].col) {
      open = hits[next].col === currentCol ? '<mark class="rv-hit is-current">' : '<mark class="rv-hit">';
      out += open;
    }
    const end = html[i] === '&' ? html.indexOf(';', i) + 1 || i + 1 : i + 1;
    out += html.slice(i, end);
    i = end;
    pos += 1;
    if (open !== '' && pos === hits[next].col + hits[next].len) {
      out += '</mark>';
      open = '';
      next += 1;
    }
  }
  // Either every hit is closed and the rest is copied as it is, or the markup ended inside a
  // hit (a line cut for display) and the mark is closed there.
  return (open === '' ? out : `${out}</mark>`) + html.slice(i);
}
