// Key sequencer and binding registry. One sequencer serves the whole window.
//
// Public API
//   useBindings(scope, bindings)   register handlers while a component is mounted
//   usePendingKeys()               the keys typed so far in an unfinished sequence, for the status line
//   installKeys({ getContext })    attach the one keydown listener (main.tsx does this once)
//   resetPending()                 drop pending keys (main.tsx calls it on every mode or overlay change)
//   createSequencer, keyToken, registerBindings, activeScopes: the pure parts, exported for tests
//
// Binding names
//   One key or several separated by spaces: "j", "G", "g g", "] c", "Space f", "Ctrl-d", "Escape", "ArrowLeft".
//   A key is `KeyboardEvent.key` as the layout produced it, so "]" matches however it was typed and
//   Shift is never written ("G", "?", "<"). The space bar is "Space". Ctrl and Meta are explicit
//   prefixes ("Ctrl-d", "Meta-k"); Alt is ignored. Tab can not be bound.
//
// Scopes
//   With an overlay open only `overlay:<name>` is active. Otherwise the mode scope ('start',
//   'walkthrough', 'review') merged with 'global'; where both bind a key the mode wins.
//   'file' replaces 'review' for as long as any component has 'file' bindings registered, so the
//   file buffer component should call useBindings('file', …) and mount only while a file is open.
//
// Sequences
//   A binding that is also the start of a longer one ("]" next to "] c") waits `timeoutMs` (250 ms)
//   for the next key. When that key does not continue the sequence, the short binding fires at once
//   and the key is then handled on its own: "] j" is next file then down, "] ]" is next file twice.
//   A prefix with no binding of its own ("g", "Space") waits `prefixTimeoutMs` and then lapses.
//   Escape drops pending keys without firing them, then acts as Escape.
//
// Text fields
//   While focus is in an input, textarea, select or contenteditable element, only Escape reaches
//   the bindings, plus Enter when an overlay is open and binds it. A key whose keydown was already
//   `preventDefault`ed (a component's own onKeyDown) is skipped as well.
//
// Buttons
//   Enter and Space on a button that got its focus from the keyboard (`:focus-visible`, so Tab)
//   are left to the browser: they press that button. A button focused by a mouse click does not
//   take them, so clicking a control never changes what Space or Enter do afterwards.

import { useEffect, useRef, useSyncExternalStore } from 'react';

export type KeyHandler = (e: KeyboardEvent) => void;
export type Bindings = Record<string, KeyHandler>;
export type Scope = 'global' | 'start' | 'walkthrough' | 'review' | 'file' | `overlay:${string}`;
export interface KeyContext { mode: string; overlay: string | null }

// Keys that are never part of a binding. Tab stays with the browser for focus traversal.
const UNBOUND_KEYS: Record<string, true> = {
  Tab: true, Shift: true, Control: true, Alt: true, Meta: true, AltGraph: true, OS: true,
  CapsLock: true, NumLock: true, ScrollLock: true, Fn: true, FnLock: true, Hyper: true, Super: true,
  Symbol: true, SymbolLock: true, Dead: true, Process: true, Unidentified: true,
};

type KeyLike = Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'metaKey' | 'getModifierState'>;

/** The binding name of one key press, or null for keys that are never bound (Tab, bare modifiers). */
export function keyToken(e: KeyLike): string | null {
  const { key } = e;
  if (Object.hasOwn(UNBOUND_KEYS, key)) return null;
  const printable = [...key].length === 1;
  // AltGr reports as Ctrl+Alt on Windows. A character typed that way ("]" on many layouts) is
  // plain; Ctrl+Alt with a letter or digit is a real chord.
  const altGraph = e.getModifierState('AltGraph') || (e.ctrlKey && e.altKey && !/^[a-z0-9]$/i.test(key));
  let token = '';
  if (e.ctrlKey && !(printable && altGraph)) token += 'Ctrl-';
  if (e.metaKey) token += 'Meta-';
  return token + (key === ' ' ? 'Space' : key);
}

export interface SequencerOptions {
  timeoutMs?: number;                // wait after a binding that is also a prefix, default 250
  prefixTimeoutMs?: number;          // wait after a prefix with no binding of its own, default 2000
  onPending?: (pending: string) => void;
}
export interface Sequencer {
  /** Feeds one key. True when it was consumed (a binding fired or the key is held as a prefix). */
  feed(token: string, e: KeyboardEvent): boolean;
  /** The held keys, space separated; empty when nothing is pending. */
  pending(): string;
  /** Drops the held keys without firing anything. */
  reset(): void;
}

export function createSequencer(bindings: Bindings | (() => Bindings), opts: SequencerOptions = {}): Sequencer {
  const { timeoutMs = 250, prefixTimeoutMs = 2000, onPending } = opts;
  const current = typeof bindings === 'function' ? bindings : () => bindings;

  /** A complete binding waiting to see whether the next key continues it. */
  interface Held { handler: KeyHandler; event: KeyboardEvent }

  let keys: string[] = [];
  let held: Held | null = null;
  let timer: ReturnType<typeof setTimeout> | undefined; // the platform's timer handle

  function setPending(next: string[], nextHeld: Held | null): void {
    clearTimeout(timer);
    timer = undefined;
    const changed = next.length !== keys.length || next.some((key, i) => key !== keys[i]);
    keys = next;
    held = nextHeld;
    if (changed) onPending?.(keys.join(' '));
  }

  function lapse(): void {
    const waiting = held;
    setPending([], null);
    waiting?.handler(waiting.event);
  }

  function step(map: Bindings, sequence: string[], e: KeyboardEvent): boolean {
    const name = sequence.join(' ');
    const exact = Object.hasOwn(map, name) ? map[name] : undefined;
    const prefix = `${name} `;
    if (Object.keys(map).some((other) => other.startsWith(prefix))) {
      setPending(sequence, exact ? { handler: exact, event: e } : null);
      timer = setTimeout(lapse, exact ? timeoutMs : prefixTimeoutMs);
      return true;
    }
    if (!exact) return false;
    setPending([], null);
    exact(e);
    return true;
  }

  return {
    feed(token, e) {
      if (keys.length > 0) {
        if (step(current(), [...keys, token], e)) return true;
        const waiting = held;
        setPending([], null);
        if (waiting && token !== 'Escape') waiting.handler(waiting.event);
      }
      return step(current(), [token], e);
    },
    pending: () => keys.join(' '),
    reset: () => setPending([], null),
  };
}

// ---------------------------------------------------------------------------------------------
// Window registry

const registry = new Map<Scope, Set<() => Bindings>>();
const pendingListeners = new Set<() => void>();
let pendingText = '';
let installed: { sequencer: Sequencer; getContext: () => KeyContext } | null = null;

/** The scopes consulted for a key, highest priority first. */
export function activeScopes(context: KeyContext, fileOpen: boolean): Scope[] {
  if (context.overlay !== null) return [`overlay:${context.overlay}`];
  const modeScope = context.mode === 'review' && fileOpen ? 'file' : context.mode;
  return [modeScope as Scope, 'global'];
}

function activeBindings(context: KeyContext): Bindings {
  const merged: Bindings = {};
  const fileOpen = (registry.get('file')?.size ?? 0) > 0;
  // Lowest priority first, so later assignments win.
  for (const scope of activeScopes(context, fileOpen).reverse()) {
    for (const get of registry.get(scope) ?? []) Object.assign(merged, get());
  }
  return merged;
}

/** Registers bindings for a scope without React. Returns the function that removes them. */
export function registerBindings(scope: Scope, get: () => Bindings): () => void {
  let entries = registry.get(scope);
  if (!entries) {
    entries = new Set();
    registry.set(scope, entries);
  }
  entries.add(get);
  if (scope === 'file') resetPending();
  return () => {
    entries.delete(get);
    if (scope === 'file') resetPending();
  };
}

/** Binds keys for `scope` while the calling component is mounted. Handlers may change every render. */
export function useBindings(scope: Scope, bindings: Bindings): void {
  const latest = useRef(bindings);
  useEffect(() => {
    latest.current = bindings;
  });
  useEffect(() => registerBindings(scope, () => latest.current), [scope]);
}

function subscribePending(listener: () => void): () => void {
  pendingListeners.add(listener);
  return () => pendingListeners.delete(listener);
}

/** The pending keys of an unfinished sequence ("g", "Space", "]"), or an empty string. */
export function usePendingKeys(): string {
  return useSyncExternalStore(subscribePending, () => pendingText);
}

export function resetPending(): void {
  installed?.sequencer.reset();
}

function isTextEntry(target: EventTarget | null): boolean {
  if (!(target instanceof HTMLElement)) return false;
  return target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT' || target.isContentEditable;
}

function isKeyboardFocusedButton(target: EventTarget | null): boolean {
  return target instanceof HTMLElement && target.matches('button:focus-visible, a[href]:focus-visible, summary:focus-visible');
}

function onKeyDown(e: KeyboardEvent): void {
  if (!installed || e.defaultPrevented || e.isComposing) return;
  const token = keyToken(e);
  if (token === null) return;
  const { sequencer, getContext } = installed;

  if (isTextEntry(e.target)) {
    sequencer.reset();
    const context = getContext();
    if (token !== 'Escape' && !(token === 'Enter' && context.overlay !== null)) return;
    const map = activeBindings(context);
    if (!Object.hasOwn(map, token)) return;
    e.preventDefault();
    map[token](e);
    return;
  }

  if ((token === 'Enter' || token === 'Space') && isKeyboardFocusedButton(e.target)) {
    sequencer.reset();
    return;
  }

  if (sequencer.feed(token, e)) e.preventDefault();
}

export interface InstallOptions {
  getContext: () => KeyContext;
  target?: Window;
  timeoutMs?: number;
  prefixTimeoutMs?: number;
}

/** Attaches the window's keydown listener. Returns the function that detaches it. */
export function installKeys({ getContext, target = window, timeoutMs, prefixTimeoutMs }: InstallOptions): () => void {
  const sequencer = createSequencer(() => activeBindings(getContext()), {
    timeoutMs,
    prefixTimeoutMs,
    onPending: (pending) => {
      pendingText = pending;
      for (const listener of pendingListeners) listener();
    },
  });
  const mine = { sequencer, getContext };
  installed?.sequencer.reset();
  installed = mine;
  target.addEventListener('keydown', onKeyDown);
  return () => {
    sequencer.reset();
    if (installed !== mine) return;
    installed = null;
    target.removeEventListener('keydown', onKeyDown);
  };
}
