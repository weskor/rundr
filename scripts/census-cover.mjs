// census-cover.mjs: when a box covers a control (scripts/census.mjs: `covered-controls`, `covered-by-floating`). A press on a covered control lands on the cover; the rule decides what is
// a cover and what is an edge that happens to touch. Boxes are [x, y, w, h] in points, as far as they show. With fx and fy the shares of the control's width and height the cover overlaps, the cover takes the
// control when
//   - it holds the control's CENTRE point (the point a person aims at), or
//   - fx x fy is a QUARTER or more (a quarter of the control's box), or
//   - fx and fy are both a THIRD or more (a corner of a button, or a strip across a third of a row: a press in it is lost).
// Whatever the control's size: no clause is for a small control only. A 6 pt edge along the top of a 28 pt header (fy 0.21) is not a cover; a 14 by 14 corner on a 33 by 24 button (0.42 and 0.58) is; a 10 pt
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
