// The `:` commands. Generation is reachable here and from the Generate buttons, and nowhere else.

import { useStore } from '../state/store';

export interface Command {
  name: string;
  args?: string;                     // shown after the name, e.g. "[name]"
  summary: string;
  needsSession: boolean;
  run(arg: string): void;
}

const store = () => useStore.getState();

export const COMMANDS: readonly Command[] = [
  {
    name: 'generate',
    summary: 'Generate the walkthrough for this change',
    needsSession: true,
    run: () => void store().requestGenerate(),
  },
  {
    name: 'cancel',
    summary: 'Cancel the running generation',
    needsSession: true,
    run: () => {
      if (store().generating) void store().cancelGenerate();
      else store().showToast('No generation is running');
    },
  },
  {
    name: 'export',
    args: '[name]',
    summary: 'Write the notes as markdown and copy them',
    needsSession: true,
    run: (arg) => void store().exportNotes(arg === '' ? undefined : arg),
  },
  {
    name: 'notes',
    summary: 'Open the notes list',
    needsSession: true,
    run: () => {
      store().setMode('review');
      store().openOverlay('notes');
    },
  },
  { name: 'walk', summary: 'Go to Walkthrough', needsSession: true, run: () => store().setMode('walkthrough') },
  { name: 'review', summary: 'Go to Review', needsSession: true, run: () => store().setMode('review') },
  { name: 'open', summary: 'Open another change', needsSession: false, run: () => store().setMode('start') },
  {
    name: 'q',
    summary: 'Save and quit',
    needsSession: false,
    run: () => void store().flush().finally(() => window.close()),
  },
];

/** The command word and the rest of a command line, both trimmed. */
export function splitCommandLine(text: string): { word: string; arg: string } {
  const trimmed = text.trim();
  const space = trimmed.search(/\s/);
  if (space === -1) return { word: trimmed, arg: '' };
  return { word: trimmed.slice(0, space), arg: trimmed.slice(space).trim() };
}

/** Commands whose name starts with the word typed so far; all of them for an empty line. */
export function completions(text: string): Command[] {
  const { word } = splitCommandLine(text);
  return COMMANDS.filter((command) => command.name.startsWith(word));
}

/** Runs a full command line. Returns a message when it can not run, else null. */
export function runCommandLine(text: string): string | null {
  const { word, arg } = splitCommandLine(text);
  const command = COMMANDS.find((candidate) => candidate.name === word);
  if (!command) return `Not a command: ${word}`;
  if (command.needsSession && !store().data) return 'Open a change first';
  command.run(arg);
  return null;
}
