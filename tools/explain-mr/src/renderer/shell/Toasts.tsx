import { useEffect } from 'react';
import { useStore } from '../state/store';

const INFO_MS = 4000;
const ERROR_MS = 8000;

/** One toast at a time, above the status line. It leaves on its own; errors stay longer. */
export function Toasts() {
  const toast = useStore((s) => s.toast);
  const dismissToast = useStore((s) => s.dismissToast);

  useEffect(() => {
    if (!toast) return;
    const timer = setTimeout(dismissToast, toast.kind === 'error' ? ERROR_MS : INFO_MS);
    return () => clearTimeout(timer);
  }, [toast, dismissToast]);

  return (
    <div className="toasts" role="status" aria-live="polite">
      {toast && (
        <div key={toast.id} className="toast selectable" data-kind={toast.kind} data-testid="toast">
          <span className="eyebrow">{toast.kind === 'error' ? 'Error' : 'Notice'}</span>
          <span>{toast.text}</span>
        </div>
      )}
    </div>
  );
}
