import { useEffect, useRef, useState, type FormEvent } from 'react';
import type { RecentSession } from '../../shared/ipc';
import type { ChangeSpec } from '../../shared/types';
import { useBindings } from '../keys';
import { emr } from '../state/emr';
import { useStore } from '../state/store';

type RefKind = 'pr' | 'range' | 'commit';

/**
 * How the ref field is read: `#12`, or up to six bare digits, is a PR or MR number; anything
 * with `..` is a range; the rest is one commit. The form shows the reading before you submit.
 */
export function readRef(text: string): { kind: RefKind; value: string } | null {
  const ref = text.trim();
  if (ref === '') return null;
  const pr = /^#(\d{1,9})$/.exec(ref) ?? /^(\d{1,6})$/.exec(ref);
  if (pr) return { kind: 'pr', value: pr[1] };
  return { kind: ref.includes('..') ? 'range' : 'commit', value: ref };
}

const REF_KIND_LABEL: Record<RefKind, string> = { pr: 'PR or MR number', range: 'Range', commit: 'One commit' };

function specFor(session: RecentSession): ChangeSpec {
  const { change } = session;
  // Reopened from the local objects alone: no forge call, so it works offline and at once.
  return {
    repo: change.repoRoot,
    range: `${change.base}..${change.head}`,
    title: change.title,
    description: change.description,
  };
}

export function StartScreen() {
  const openSession = useStore((s) => s.openSession);
  const opening = useStore((s) => s.opening);
  const openError = useStore((s) => s.openError);
  const [recent, setRecent] = useState<RecentSession[] | null>(null);
  const [selected, setSelected] = useState(0);
  const [repo, setRepo] = useState('');
  const [ref, setRef] = useState('');
  const [formError, setFormError] = useState<string | null>(null);
  const repoInput = useRef<HTMLInputElement>(null);
  const list = useRef<HTMLOListElement>(null);

  useEffect(() => {
    let live = true;
    emr.recent().then(
      (sessions) => live && setRecent(sessions),
      () => live && setRecent([]),
    );
    return () => {
      live = false;
    };
  }, []);

  useEffect(() => {
    list.current?.querySelector('[aria-selected="true"]')?.scrollIntoView({ block: 'nearest' });
  }, [selected]);

  const count = recent?.length ?? 0;
  const move = (by: number) => setSelected((i) => Math.min(Math.max(i + by, 0), Math.max(count - 1, 0)));

  useBindings('start', {
    j: () => move(1),
    k: () => move(-1),
    ArrowDown: () => move(1),
    ArrowUp: () => move(-1),
    'g g': () => setSelected(0),
    G: () => setSelected(Math.max(count - 1, 0)),
    Enter: () => {
      const session = recent?.[selected];
      if (session) void openSession(specFor(session));
    },
    o: () => repoInput.current?.focus(),
    Escape: () => {
      if (document.activeElement instanceof HTMLElement) document.activeElement.blur();
    },
  });

  const reading = readRef(ref);

  function submit(e: FormEvent): void {
    e.preventDefault();
    const path = repo.trim();
    if (path === '') return setFormError('Enter the path to a git checkout.');
    if (!reading) return setFormError('Enter a range like main..feature, a commit, or a PR number.');
    setFormError(null);
    const spec: ChangeSpec =
      reading.kind === 'pr'
        ? { repo: path, pr: reading.value }
        : reading.kind === 'range'
          ? { repo: path, range: reading.value }
          : { repo: path, commit: reading.value };
    void openSession(spec);
  }

  const error = formError ?? openError;

  return (
    <div className="start" data-testid="start-screen">
      <header className="start-head">
        <div className="eyebrow">Sheet 00 · Start</div>
        <h1>Open a change</h1>
        <p className="muted">
          Pick up a session where you left it, or point at a local checkout.
        </p>
      </header>

      <section className="start-recent" aria-labelledby="recent-title">
        <div className="start-section-head">
          <span id="recent-title" className="eyebrow">
            <span className="faint">01</span> Recent sessions
          </span>
          <span className="mono faint">{recent === null ? '' : String(count).padStart(2, '0')}</span>
        </div>
        <hr className="rule" />
        {recent !== null && count === 0 && (
          <p className="start-empty muted" data-testid="recent-empty">
            No sessions yet. Open a change with the form, or start the app with{' '}
            <span className="mono">--repo=&lt;path&gt; --ref=&lt;a..b&gt;</span>.
          </p>
        )}
        <ol ref={list} className="start-list" role="listbox" aria-label="Recent sessions">
          {recent?.map((session, i) => (
            <li
              key={session.id}
              className="list-row start-row"
              role="option"
              aria-selected={i === selected}
              onClick={() => {
                setSelected(i);
                void openSession(specFor(session));
              }}
              data-testid="recent-row"
            >
              <span className="mono faint">{String(i + 1).padStart(2, '0')}</span>
              <span className="mono start-row-label truncate">{session.change.label}</span>
              <span className="start-row-title truncate">{session.change.title}</span>
              <span className="mono faint">
                {session.change.base.slice(0, 7)}..{session.change.head.slice(0, 7)}
              </span>
              <span className="mono faint">{session.openedAt.slice(0, 10)}</span>
            </li>
          ))}
        </ol>
      </section>

      <section className="start-open" aria-labelledby="open-title">
        <div className="start-section-head">
          <span id="open-title" className="eyebrow">
            <span className="faint">02</span> New change
          </span>
          <span className="kbd">o</span>
        </div>
        <hr className="rule" />
        <form className="panel start-form" onSubmit={submit} noValidate>
          <label className="field">
            <span className="eyebrow">Repository path</span>
            <input
              ref={repoInput}
              className="input"
              name="repo"
              placeholder="~/workspace/project"
              spellCheck={false}
              autoComplete="off"
              value={repo}
              onChange={(e) => setRepo(e.target.value)}
              data-testid="open-repo"
            />
          </label>
          <label className="field">
            <span className="start-field-head">
              <span className="eyebrow">Ref or PR number</span>
              <span className="eyebrow start-reading" data-testid="open-reading">
                {reading ? REF_KIND_LABEL[reading.kind] : ''}
              </span>
            </span>
            <input
              className="input"
              name="ref"
              placeholder="main..feature, 479b583 or 12"
              spellCheck={false}
              autoComplete="off"
              value={ref}
              onChange={(e) => setRef(e.target.value)}
              data-testid="open-ref"
            />
          </label>
          <div className="start-form-foot">
            <span className={error ? 'start-error selectable' : 'muted'} role={error ? 'alert' : undefined} data-testid="open-status">
              {opening
                ? 'Opening…'
                : (error ??
                  (reading?.kind === 'pr'
                    ? 'Asks gh or glab for the range, then reads the local checkout.'
                    : 'Reads the local checkout only.'))}
            </span>
            <button type="submit" className="btn btn-primary" disabled={opening} data-testid="open-submit">
              Open change
            </button>
          </div>
        </form>
      </section>
    </div>
  );
}
