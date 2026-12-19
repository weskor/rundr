// census-cover.mjs: when a box covers a control (scripts/census.mjs: `covered-controls`, `covered-by-floating`). A press on a covered control lands on the cover; the rule decides what is
// a cover and what is an edge that happens to touch. Boxes are [x, y, w, h] in points, as far as they show. With fx and fy the shares of the control's width and height the cover overlaps, the cover takes the
// control when
//   - it holds the control's CENTRE point (the point a person aims at), or
//   - fx x fy is a QUARTER or more (a quarter of the control's box), or
//   - fx and fy are both a THIRD or more (a corner of a button, or a strip across a third of a row: a press in it is lost).
// Whatever the control's size: no clause is for a small control only. What an element PINNED OVER A SCROLLER paints opaque over a control that scrolls in it (a pinned header over the rows scrolled under it) is no
// cover: a person cannot see or aim at that part and scrolls the row out from under it, so the rule reads such a control as far as it shows (`pinnedOver`, `visibleBox`): one the painters hide is not counted, and
// what shows of one is covered only by what takes it from there. An opaque element anywhere else (a revealed button over another control of its row) is a cover like any other.
// A 6 pt edge along the top of a 28 pt header (fy 0.21) is not a cover; a 14 by 14 corner on a 33 by 24 button (0.42 and 0.58) is; a 10 pt
// strip along a 28 pt row (fy 0.36) is. Two boxes that overlap by under 1 pt in a direction only touch (layout rounding) and cover nothing.
const EPS = 1e-6;
const TOUCH = 1;

// The clause that says `cover` covers `control`, or null.
export function coverClause(control, cover) {
  const [ax, ay, aw, ah] = control;
  const [bx, by, bw, bh] = cover;
  const iw = Math.min(ax + aw, bx + bw) - Math.max(ax, bx);
  const ih = Math.min(ay + ah, by + bh) - Math.max(ay, by);
  if (iw < TOUCH || ih < TOUCH) return null;
  const [cx, cy] = [ax + aw / 2, ay + ah / 2];
  if (cx >= bx && cx <= bx + bw && cy >= by && cy <= by + bh) return "centre";
  const [fx, fy] = [iw / aw, ih / ah];
  if (fx * fy >= 0.25 - EPS) return "quarter";
  if (fx >= 1 / 3 - EPS && fy >= 1 / 3 - EPS) return "third";
  return null;
}

// Whether the element at the path `painter` is pinned over a scroller its control scrolls in: `scrollers` are the paths (each ending in `/`) of the scrollers the control is inside, and the painter is outside
// one of them. A painter in every scroller the control is in moves with it and hides nothing for the rule; a control in no scroller has nothing pinned over it.
export function pinnedOver(painter, scrollers) {
  return scrollers.some((s) => !painter.startsWith(s));
}

// The smallest side a control keeps as far as it shows, in points (the census reads no box under it).
const SHOWN = 4;

// The part of `control` that none of `painters` (boxes an element paints opaque, later and in front of it) hides: the largest of the pieces each painter leaves (a strip above, below, left or right of it),
// or null when under 4 pt is left in either direction (the control is hidden for the eye).
export function visibleBox(control, painters) {
  let [x, y, w, h] = control;
  for (const [px, py, pw, ph] of painters) {
    const [x2, y2] = [x + w, y + h];
    const [ix, ix2, iy, iy2] = [Math.max(x, px), Math.min(x2, px + pw), Math.max(y, py), Math.min(y2, py + ph)];
    if (ix2 - ix <= 0 || iy2 - iy <= 0) continue;
    const pieces = [[x, y, ix - x, h], [ix2, y, x2 - ix2, h], [x, y, w, iy - y], [x, iy2, w, y2 - iy2]].filter(([, , a, b]) => a > 0 && b > 0);
    if (pieces.length === 0) return null;
    [x, y, w, h] = pieces.reduce((best, c) => (c[2] * c[3] > best[2] * best[3] ? c : best));
  }
  return w >= SHOWN && h >= SHOWN ? [x, y, w, h] : null;
}
