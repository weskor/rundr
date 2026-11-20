// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  activeScopes,
  createSequencer,
  installKeys,
  keyToken,
  registerBindings,
  resetPending,
  useBindings,
  usePendingKeys,
  type Bindings,
  type KeyContext,
  type Scope,
} from '../../../src/renderer/keys';

let context: KeyContext;
let cleanups: (() => void)[] = [];
let log: string[];

function bind(scope: Scope, names: string[], extra: Bindings = {}): void {
  const bindings: Bindings = { ...extra };
  for (const name of names) bindings[name] = () => log.push(`${scope}:${name}`);
  cleanups.push(registerBindings(scope, () => bindings));
}

function press(key: string, init: KeyboardEventInit = {}, target: EventTarget = document.body): KeyboardEvent {
  const event = new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  return event;
}

function focused<K extends 'input' | 'textarea' | 'button'>(tag: K): HTMLElementTagNameMap[K] {
  const element = document.createElement(tag);
  document.body.append(element);
  element.focus();
  cleanups.push(() => element.remove());
  return element;
}

beforeEach(() => {
  vi.useFakeTimers();
  context = { mode: 'review', overlay: null };
  log = [];
  cleanups = [installKeys({ getContext: () => context })];
});

afterEach(() => {
  for (const cleanup of cleanups.reverse()) cleanup();
  vi.useRealTimers();
});

describe('sequences', () => {
  it('g g fires on the second g, and a lone g fires nothing', () => {
    bind('review', ['g g', 'G']);
    const first = press('g');
    expect(log).toEqual([]);
    expect(first.defaultPrevented).toBe(true);
    press('g');
    expect(log).toEqual(['review:g g']);

    press('g');
    vi.advanceTimersByTime(10_000);
    expect(log).toEqual(['review:g g']);
  });

  it('] alone fires after the timeout, not before', () => {
    bind('review', [']', '] c']);
    const event = press(']');
    expect(event.defaultPrevented).toBe(true);
    vi.advanceTimersByTime(249);
    expect(log).toEqual([]);
    vi.advanceTimersByTime(1);
    expect(log).toEqual(['review:]']);
    vi.advanceTimersByTime(1000);
    expect(log).toEqual(['review:]']);
  });

  it('] c fires the hunk jump only', () => {
    bind('review', [']', '] c', 'c']);
    press(']');
    press('c');
    expect(log).toEqual(['review:] c']);
    vi.advanceTimersByTime(1000);
    expect(log).toEqual(['review:] c']);
  });

  it('] then j fires the file jump at once, then j', () => {
    bind('review', [']', '] c', 'j']);
    press(']');
    const j = press('j');
    expect(log).toEqual(['review:]', 'review:j']);
    expect(j.defaultPrevented).toBe(true);
    vi.advanceTimersByTime(1000);
    expect(log).toEqual(['review:]', 'review:j']);
  });

  it('] ] fires twice: the first at once, the second when its own wait ends', () => {
    bind('review', [']', '] c']);
    press(']');
    press(']');
    expect(log).toEqual(['review:]']);
    vi.advanceTimersByTime(250);
    expect(log).toEqual(['review:]', 'review:]']);
  });

  it('[ and [ c behave the same way', () => {
    bind('review', ['[', '[ c']);
    press('[');
    press('c');
    press('[');
    vi.advanceTimersByTime(250);
    expect(log).toEqual(['review:[ c', 'review:[']);
  });

  it('] followed by an unbound key fires the file jump and leaves that key alone', () => {
    bind('review', [']', '] c']);
    press(']');
    const x = press('x');
    expect(log).toEqual(['review:]']);
    expect(x.defaultPrevented).toBe(false);
  });

  it('Escape drops pending keys without firing them, then acts as Escape', () => {
    bind('review', [']', '] c', 'Escape']);
    press(']');
    press('Escape');
    vi.advanceTimersByTime(1000);
    expect(log).toEqual(['review:Escape']);
  });

  it('a prefix with no binding of its own lapses after the long wait', () => {
    bind('review', ['Space f', 'f']);
    press(' ');
    vi.advanceTimersByTime(1999);
    press('f');
    expect(log).toEqual(['review:Space f']);

    press(' ');
    vi.advanceTimersByTime(2000);
    press('f');
    expect(log).toEqual(['review:Space f', 'review:f']);
  });

  it('handles three-key sequences and falls back key by key', () => {
    bind('review', ['d', 'd d', 'z a', 'a']);
    press('d');
    press('d');
    press('z');
    press('a');
    press('z');
    press('d');
    expect(log).toEqual(['review:d d', 'review:z a']);
    vi.advanceTimersByTime(250);
    expect(log).toEqual(['review:d d', 'review:z a', 'review:d']);
  });
});

describe('key names', () => {
  it('matches ] typed with AltGr, however the platform reports it', () => {
    bind('review', [']', '] c', 'Ctrl-]']);
    press(']', { ctrlKey: true, altKey: true }); // Windows: AltGr is Ctrl+Alt
    vi.advanceTimersByTime(250);
    press(']', { modifierAltGraph: true }); // Linux
    vi.advanceTimersByTime(250);
    press(']', { altKey: true }); // macOS: Option
    vi.advanceTimersByTime(250);
    expect(log).toEqual(['review:]', 'review:]', 'review:]']);
  });

  it('AltGr-typed ] still continues into ] c', () => {
    bind('review', [']', '] c']);
    press(']', { ctrlKey: true, altKey: true });
    press('c');
    expect(log).toEqual(['review:] c']);
  });

  it('names Ctrl and Meta chords, the space bar and shifted keys', () => {
    bind('review', ['Ctrl-d', 'd', 'Meta-k', 'Space', 'G', 'g', '?', 'ArrowLeft']);
    press('d', { ctrlKey: true });
    press('k', { metaKey: true });
    press(' ');
    press('G', { shiftKey: true });
    press('?', { shiftKey: true });
    press('ArrowLeft');
    expect(log).toEqual(['review:Ctrl-d', 'review:Meta-k', 'review:Space', 'review:G', 'review:?', 'review:ArrowLeft']);
  });

  it('keeps Ctrl+Alt with a letter as a Ctrl chord', () => {
    expect(keyToken(new KeyboardEvent('keydown', { key: 'd', ctrlKey: true, altKey: true }))).toBe('Ctrl-d');
    expect(keyToken(new KeyboardEvent('keydown', { key: '@', ctrlKey: true, altKey: true }))).toBe('@');
  });

  it('ignores bare modifiers and dead keys without disturbing a pending sequence', () => {
    bind('review', ['g g']);
    press('g');
    for (const key of ['Shift', 'Control', 'Alt', 'AltGraph', 'Meta', 'CapsLock', 'Dead']) {
      expect(press(key).defaultPrevented).toBe(false);
    }
    press('g');
    expect(log).toEqual(['review:g g']);
  });
});

describe('Tab', () => {
  it('is never handled and never preventDefaulted, even when something tries to bind it', () => {
    bind('review', ['Tab', 'Shift-Tab', 'g g']);
    bind('global', ['Tab']);
    expect(press('Tab').defaultPrevented).toBe(false);
    expect(press('Tab', { shiftKey: true }).defaultPrevented).toBe(false);
    expect(log).toEqual([]);
    expect(keyToken(new KeyboardEvent('keydown', { key: 'Tab' }))).toBeNull();
  });

  it('is left alone inside an overlay and inside an input', () => {
    context = { mode: 'review', overlay: 'confirm' };
    bind('overlay:confirm', ['Tab', 'y']);
    expect(press('Tab').defaultPrevented).toBe(false);
    expect(press('Tab', {}, focused('input')).defaultPrevented).toBe(false);
    expect(press('Tab', {}, focused('button')).defaultPrevented).toBe(false);
    expect(log).toEqual([]);
  });

  it('does not break a pending sequence', () => {
    bind('review', ['g g']);
    press('g');
    press('Tab');
    press('g');
    expect(log).toEqual(['review:g g']);
  });
});

describe('text fields', () => {
  it.each(['input', 'textarea'] as const)('ignores keys while focus is in an %s, except Escape', (tag) => {
    bind('review', ['j', 'g g', ']', 'Enter', 'Escape', 'Ctrl-d', 'Space']);
    bind('global', [':', '1']);
    const field = focused(tag);
    for (const key of ['j', 'g', 'g', ']', ':', '1', 'Enter', ' ']) {
      expect(press(key, {}, field).defaultPrevented).toBe(false);
    }
    expect(press('d', { ctrlKey: true }, field).defaultPrevented).toBe(false);
    vi.advanceTimersByTime(1000);
    expect(log).toEqual([]);

    const escape = press('Escape', {}, field);
    expect(log).toEqual(['review:Escape']);
    expect(escape.defaultPrevented).toBe(true);
  });

  it('passes Enter from an input only when an overlay is open and binds it', () => {
    const field = focused('input');
    bind('review', ['Enter']);
    bind('overlay:search', ['Enter', 'Escape']);
    bind('overlay:composer', ['Escape']);

    press('Enter', {}, field);
    expect(log).toEqual([]);

    context = { mode: 'review', overlay: 'composer' };
    expect(press('Enter', {}, field).defaultPrevented).toBe(false);
    expect(log).toEqual([]);

    context = { mode: 'review', overlay: 'search' };
    expect(press('Enter', {}, field).defaultPrevented).toBe(true);
    expect(log).toEqual(['overlay:search:Enter']);
  });

  it('drops pending keys when typing moves into an input', () => {
    bind('review', ['g g']);
    press('g');
    press('g', {}, focused('input'));
    press('g');
    expect(log).toEqual([]);
  });

  it('skips a key that a component already handled', () => {
    bind('review', ['j']);
    const stop = (e: Event) => e.preventDefault();
    document.body.addEventListener('keydown', stop);
    cleanups.push(() => document.body.removeEventListener('keydown', stop));
    press('j');
    expect(log).toEqual([]);
  });
});

describe('scopes', () => {
  it('lists the mode scope before global, and only the overlay scope while one is open', () => {
    expect(activeScopes({ mode: 'review', overlay: null }, false)).toEqual(['review', 'global']);
    expect(activeScopes({ mode: 'review', overlay: null }, true)).toEqual(['file', 'global']);
    expect(activeScopes({ mode: 'walkthrough', overlay: null }, true)).toEqual(['walkthrough', 'global']);
    expect(activeScopes({ mode: 'start', overlay: null }, false)).toEqual(['start', 'global']);
    expect(activeScopes({ mode: 'review', overlay: 'help' }, true)).toEqual(['overlay:help']);
  });

  it('prefers the mode binding over the global one and falls through to global', () => {
    bind('global', ['n', ':']);
    bind('review', ['n']);
    bind('walkthrough', ['n']);
    press('n');
    press(':');
    context = { mode: 'walkthrough', overlay: null };
    press('n');
    expect(log).toEqual(['review:n', 'global::', 'walkthrough:n']);
  });

  it('routes keys to the overlay alone while one is open', () => {
    bind('global', ['1', ':']);
    bind('review', ['j', 'y']);
    bind('overlay:confirm', ['y', 'n', 'Escape']);
    context = { mode: 'review', overlay: 'confirm' };
    expect(press('j').defaultPrevented).toBe(false);
    expect(press('1').defaultPrevented).toBe(false);
    expect(press('Enter').defaultPrevented).toBe(false);
    press('y');
    expect(log).toEqual(['overlay:confirm:y']);
  });

  it("replaces 'review' with 'file' while file bindings are registered", () => {
    bind('review', ['j', 'm']);
    press('j');
    const closeFile = registerBindings('file', () => ({ j: () => log.push('file:j') }));
    press('j');
    expect(press('m').defaultPrevented).toBe(false);
    closeFile();
    press('j');
    expect(log).toEqual(['review:j', 'file:j', 'review:j']);
  });

  it('clears pending keys on reset, so a mode or overlay change never completes an old sequence', () => {
    bind('review', [']', '] c', 'g g']);
    bind('walkthrough', ['g']);
    press(']');
    context = { mode: 'walkthrough', overlay: null };
    resetPending();
    vi.advanceTimersByTime(1000);
    expect(log).toEqual([]);

    context = { mode: 'review', overlay: null };
    press('g');
    resetPending();
    press('g');
    expect(log).toEqual([]);
    press('g');
    expect(log).toEqual(['review:g g']);
  });
});

describe('buttons', () => {
  it('leaves Enter and Space to a button that was focused from the keyboard', () => {
    bind('review', ['Enter', 'Space', 'j']);
    const button = focused('button');
    const keyboardFocus = vi.spyOn(button, 'matches').mockReturnValue(true);
    expect(press('Enter', {}, button).defaultPrevented).toBe(false);
    expect(press(' ', {}, button).defaultPrevented).toBe(false);
    press('j', {}, button);
    expect(log).toEqual(['review:j']);

    keyboardFocus.mockReturnValue(false); // focused by a mouse click
    press('Enter', {}, button);
    expect(log).toEqual(['review:j', 'review:Enter']);
  });
});

describe('createSequencer', () => {
  it('reports pending keys and accepts a fixed binding map', () => {
    const pending: string[] = [];
    const fired: string[] = [];
    const sequencer = createSequencer(
      { ']': () => fired.push(']'), '] c': () => fired.push('] c') },
      { timeoutMs: 100, onPending: (keys) => pending.push(keys) },
    );
    const event = new KeyboardEvent('keydown', { key: ']' });
    expect(sequencer.feed(']', event)).toBe(true);
    expect(sequencer.pending()).toBe(']');
    vi.advanceTimersByTime(100);
    expect(sequencer.pending()).toBe('');
    expect(sequencer.feed('x', event)).toBe(false);
    expect(fired).toEqual([']']);
    expect(pending).toEqual([']', '']);
  });
});

describe('React hooks', () => {
  it('useBindings follows the latest handlers and unbinds on unmount; usePendingKeys shows the pending keys', async () => {
    vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
    cleanups.push(() => vi.unstubAllGlobals());
    const host = document.createElement('div');
    document.body.append(host);
    cleanups.push(() => host.remove());

    function Probe({ tag }: { tag: string }) {
      useBindings('review', { j: () => log.push(`j:${tag}`), 'g g': () => log.push('top') });
      return createElement('output', null, usePendingKeys());
    }

    const root = createRoot(host);
    await act(async () => root.render(createElement(Probe, { tag: 'a' })));
    press('j');
    await act(async () => root.render(createElement(Probe, { tag: 'b' })));
    press('j');
    expect(log).toEqual(['j:a', 'j:b']);

    await act(async () => void press('g'));
    expect(host.textContent).toBe('g');
    await act(async () => void press('g'));
    expect(host.textContent).toBe('');
    expect(log).toEqual(['j:a', 'j:b', 'top']);

    await act(async () => root.unmount());
    expect(press('j').defaultPrevented).toBe(false);
    expect(log).toEqual(['j:a', 'j:b', 'top']);
  });
});
