// census-cover.mjs: when a box covers a control (scripts/census.mjs: `covered-controls`, `covered-by-floating`). A press on a covered control lands on the cover; the rule decides what is
// a cover and what is an edge that happens to touch. Boxes are [x, y, w, h] in points, as far as they show. The cover takes the control when it
//   - takes the control's CENTRE point (the point a person aims at), or
//   - takes a QUARTER or more of the control's box, or
//   - for a SMALL control (32 pt or less across in both directions: a button, a chip, a handle), takes a THIRD or more of either side (a strip or a corner along a small button: a press
//     along that side is lost).
// A 6 pt resize edge along the end of a 300 pt by 28 pt header takes none of the three (a wide bar is not small); the same edge along the side of a 24 pt button takes all of that side, and
// counts. Two boxes that overlap by under 1 pt in a direction only touch (layout rounding) and cover nothing.
export const SMALL = 32;
const EPS = 0.01;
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
  if (iw * ih >= (aw * ah) / 4 - EPS) return "quarter";
  if (aw <= SMALL && ah <= SMALL && (iw >= aw / 3 - EPS || ih >= ah / 3 - EPS)) return "side";
  return null;
}
