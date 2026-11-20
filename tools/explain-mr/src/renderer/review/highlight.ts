// Per-line syntax colour. A line is highlighted the first time a row shows it and the markup is
// kept: by line object for diff lines, by line index for a file buffer (see FileBuffer). Lines
// are highlighted one at a time, so a construct that spans lines (a block comment, a template
// string) is coloured as far as one line can tell.

import hljs from 'highlight.js/lib/common';
import type { DiffLine } from '../../shared/types';
import { escapeHtml } from './html';

/** Longer lines are shown without colour: minified code is not worth the time. */
export const MAX_HIGHLIGHT_CHARS = 500;
/** Longer lines are cut for display. Search still looks through all of the text. */
export const MAX_DISPLAY_CHARS = 2000;

const languages = new Map<string, string | null>();

/** The highlight.js language for a path, from its extension or its whole name; null when unknown. */
export function languageFor(path: string): string | null {
  const base = path.slice(path.lastIndexOf('/') + 1);
  const dot = base.lastIndexOf('.');
  const key = (dot > 0 ? base.slice(dot + 1) : base).toLowerCase();
  let language = languages.get(key);
  if (language === undefined) {
    // Names every plain object answers to ("constructor") are not languages.
    language = !(key in Object.prototype) && hljs.getLanguage(key) ? key : null;
    languages.set(key, language);
  }
  return language;
}

/** One line as escaped HTML, with highlight.js spans when the language is known. */
export function highlightLine(text: string, language: string | null): string {
  const shown = text.length > MAX_DISPLAY_CHARS ? `${text.slice(0, MAX_DISPLAY_CHARS)}…` : text;
  if (language === null || text.length > MAX_HIGHLIGHT_CHARS) return escapeHtml(shown);
  try {
    return hljs.highlight(shown, { language, ignoreIllegals: true }).value;
  } catch {
    return escapeHtml(shown);
  }
}

const diffLines = new WeakMap<DiffLine, string>();

/** `highlightLine` for a diff line, computed once per line. */
export function highlightDiffLine(line: DiffLine, language: string | null): string {
  let html = diffLines.get(line);
  if (html === undefined) {
    html = highlightLine(line.text, language);
    diffLines.set(line, html);
  }
  return html;
}
