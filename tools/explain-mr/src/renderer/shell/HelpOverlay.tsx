import { useEffect, useRef } from 'react';
import { useBindings } from '../keys';
import { useStore } from '../state/store';
import { COMMANDS } from './commands';

type KeyRow = [keys: string[], what: string];

const GLOBAL_KEYS: KeyRow[] = [
  [['1'], 'Walkthrough'],
  [['2'], 'Review'],
  [[':'], 'Command line'],
  [['?'], 'This help'],
  [['Esc'], 'Close, drop pending keys'],
  [['Tab'], 'Move focus in a dialog or form'],
];

const WALKTHROUGH_KEYS: KeyRow[] = [
  [['Space'], 'Pause or continue'],
  [['l', '→', 'n'], 'Next step'],
  [['h', '←', 'p'], 'Previous step'],
  [['r'], 'Replay the step'],
  [['<', '>'], 'Slower, faster'],
  [['j', 'k'], 'Scroll the code by a line'],
  [['Ctrl-d', 'Ctrl-u'], 'Scroll the code by half a panel'],
  [['Enter', 'o'], "Open the step's hunk in Review"],
];

const REVIEW_KEYS: KeyRow[] = [
  [['j', 'k'], 'Line down, up'],
  [['g g', 'G'], 'Top, bottom'],
  [['Ctrl-d', 'Ctrl-u'], 'Half a page down, up'],
  [['] c', '[ c'], 'Next, previous hunk'],
  [[']', '['], 'Next, previous file'],
  [['/'], 'Search this buffer'],
  [['n', 'N'], 'Next, previous match'],
  [['z l', 'z h', '0'], 'Scroll right, left, to column 0'],
  [['Enter', 'z a'], 'Fold or unfold the file'],
  [['m', 'M'], 'Mark the hunk, the file as read'],
  [['c', 'C'], 'Note on the line, on the hunk'],
  [['Space n'], 'Notes list'],
  [['Space f', 'Ctrl-p'], 'Jump to any file in the repo'],
  [['Space g'], 'Grep the repo'],
  [['w'], 'To the walkthrough step for this hunk'],
];

// A file at head, opened from the fuzzy jump or grep. The Review motions, search and pickers work there too.
const FILE_KEYS: KeyRow[] = [
  [['] c', '[ c'], 'Next, previous changed block'],
  [['Enter'], 'Go to this line in the diff'],
  [['Esc', 'q'], 'Back to the diff'],
];

const PICKER_KEYS: KeyRow[] = [
  [['↓', '↑'], 'Choose a file or a grep match'],
  [['Ctrl-n', 'Ctrl-p'], 'The same, from the home row'],
  [['Enter'], 'Open the choice; in grep, search first'],
  [['Esc'], 'Close; in search, back to where you were'],
  [['Shift+Enter'], 'New line in a note; Enter saves it'],
];

const START_KEYS: KeyRow[] = [
  [['j', 'k', 'g g', 'G'], 'Move in the recent changes'],
  [['Enter'], 'Open the chosen change'],
  [['o'], 'Type a new change'],
];

const NOTES_KEYS: KeyRow[] = [
  [['j', 'k', '↓', '↑'], 'Move'],
  [['Enter'], 'Jump to the note'],
  [['e'], 'Edit'],
  [['d d'], 'Delete'],
  [['Esc', 'q'], 'Close'],
];

function KeyTable({ title, index, rows }: { title: string; index: string; rows: KeyRow[] }) {
  return (
    <section className="help-group">
      <div className="eyebrow help-title">
        <span className="faint">{index}</span> {title}
      </div>
      <dl className="help-rows">
        {rows.map(([keys, what]) => (
          <div key={what} className="help-row">
            <dt>
              {keys.map((key) => (
                <span key={key} className="kbd">
                  {key}
                </span>
              ))}
            </dt>
            <dd className="muted">{what}</dd>
          </div>
        ))}
      </dl>
    </section>
  );
}

/** Keys per mode. `n` is next step in Walkthrough and next match in Review; that is intended. */
export function HelpOverlay() {
  const closeOverlay = useStore((s) => s.closeOverlay);
  const dialog = useRef<HTMLDivElement>(null);
  useEffect(() => dialog.current?.focus(), []);
  // On a small window the sheet is taller than the screen: it scrolls from the keyboard too.
  const scroll = (rows: number) => (): void => dialog.current?.scrollBy({ top: rows * 24 });
  useBindings('overlay:help', {
    Escape: closeOverlay,
    '?': closeOverlay,
    q: closeOverlay,
    j: scroll(1),
    k: scroll(-1),
    'Ctrl-d': scroll(12),
    'Ctrl-u': scroll(-12),
  });

  return (
    <div className="scrim">
      <div
        ref={dialog}
        className="sheet sheet-help"
        role="dialog"
        aria-modal="true"
        aria-labelledby="help-title"
        tabIndex={-1}
        data-testid="help-overlay"
      >
        <div className="sheet-head">
          <span className="eyebrow">Help</span>
          <span className="muted">
            <span className="kbd">j</span> <span className="kbd">k</span> scroll, <span className="kbd">Esc</span> closes
          </span>
        </div>
        <h2 id="help-title">Keys</h2>
        <hr className="rule" />
        <div className="help-grid">
          <div className="help-col">
            <KeyTable index="01" title="Everywhere" rows={GLOBAL_KEYS} />
            <section className="help-group">
              <div className="eyebrow help-title">
                <span className="faint">02</span> Commands
              </div>
              <dl className="help-rows">
                {COMMANDS.map((command) => (
                  <div key={command.name} className="help-row">
                    <dt>
                      <span className="kbd">
                        :{command.name}
                        {command.args ? ` ${command.args}` : ''}
                      </span>
                    </dt>
                    <dd className="muted">{command.summary}</dd>
                  </div>
                ))}
              </dl>
            </section>
          </div>
          <div className="help-col">
            <KeyTable index="03" title="Walkthrough" rows={WALKTHROUGH_KEYS} />
            <KeyTable index="04" title="Notes list" rows={NOTES_KEYS} />
            <KeyTable index="05" title="Start screen" rows={START_KEYS} />
          </div>
          <div className="help-col">
            <KeyTable index="06" title="Review" rows={REVIEW_KEYS} />
          </div>
          <div className="help-col">
            <KeyTable index="07" title="File buffer" rows={FILE_KEYS} />
            <KeyTable index="08" title="Pickers, search and notes" rows={PICKER_KEYS} />
          </div>
        </div>
      </div>
    </div>
  );
}
