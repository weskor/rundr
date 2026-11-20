import type { MouseEvent } from 'react';

/**
 * For `onMouseDown` on the mode's buttons: a mouse press does not move focus onto the button,
 * so a later Enter or Space never presses it again by accident. Tab still reaches it.
 */
export const keepFocus = (e: MouseEvent): void => e.preventDefault();
