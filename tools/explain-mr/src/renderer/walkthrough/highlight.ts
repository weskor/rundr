// Syntax colour for one line of an excerpt. highlight.js escapes the text it is given, so the
// returned HTML holds nothing but that text and `hljs-*` spans.

import hljs from 'highlight.js/lib/common';

const CACHE_MAX = 4000;
const LINE_MAX = 1000;               // longer lines (minified code) stay plain
const cache = new Map<string, string>();

/** The highlight.js language for a path, from its extension or bare file name; null when unknown. */
export function languageFor(path: string): string | null {
  const base = path.slice(path.lastIndexOf('/') + 1).toLowerCase();
  const name = base.slice(base.lastIndexOf('.') + 1); // the whole name when there is no dot: "makefile"
  return hljs.getLanguage(name) ? name : null;
}

/** One line as HTML, coloured when the language is known. */
export function highlightLine(text: string, language: string | null): string {
  if (language === null || text.length > LINE_MAX) {
    return text.replace(/[&<>]/g, (char) => (char === '&' ? '&amp;' : char === '<' ? '&lt;' : '&gt;'));
  }
  const key = `${language}\n${text}`;
  let html = cache.get(key);
  if (html === undefined) {
    html = hljs.highlight(text, { language, ignoreIllegals: true }).value;
    if (cache.size >= CACHE_MAX) cache.clear();
    cache.set(key, html);
  }
  return html;
}
