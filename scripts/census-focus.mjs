// focus-unseen: a pose in which the keyboard's focus is on an element that shows no focus indicator a person can see. The tree says which element has the keyboard (`focusVisible`) but not what is
// drawn for it (the ring is the framework's), so it is decided from two renders of the same pose: with the focus, and with the window not in front (`rundr --pose NAME --pose-blur`: no ring is
// drawn for a window that does not have the keyboard). The pixels within 4 pt of the element's box must differ enough to see: at least MIN_PIXELS of them changed by at least MIN_DELTA in a channel.
//
//   node scripts/census-focus.mjs plan <trees dir>                       prints `pose-name<TAB>theme` for every tree of a pose that has an element with the keyboard visibly on it
//   node scripts/census-focus.mjs again <trees dir> <focused png dir> <blurred png dir>   prints `pose-name<TAB>theme` of every pose that has a blurred render: each is drawn once more without the steps
//                                                                                        that move the keyboard (`--pose-nofocus`), which a lit menu row needs (it stays lit in a window that is not in front) and which is
//                                                                                        what `clipped` compares the ring against (the blurred render of an icon button keeps its ring)
//   node scripts/census-focus.mjs check <trees dir> <focused png dir> <blurred png dir> <plain png dir>   writes `focus.json` in the trees dir: [{name, theme, key, changed}] for the poses that show
//                                                                                        no indicator against either render, and `clipped.json`: [{name, theme, key, sides}] for the poses whose ring is missing
//                                                                                        on a side (`clippedSides`: a scroller that cuts it)
//   node scripts/census-focus.mjs tabs <tabs dir> <trees dir>            writes `tabs.json` in the trees dir: {pose name: Tabs its `Focus` step took} from the numbers scripts/pose-tabs.sh left (`pose-far-stops`)
// Both read the trees `pose@NAME@THEME.json` (and the images of the same stem) that scripts/census.sh makes. The comparison, `unseen`, is exported for the self-test.
import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { decode } from "./census-png.mjs";

export const MARGIN = 4;
export const MIN_DELTA = 24;
export const MIN_PIXELS = 24;

/** The element the keyboard is on (visibly): the focused one first. A tree has the keyboard on its cursor row (`rundr_ui::roving::cursor_row`, keyed `cursor-row`, the row's own box): the tree draws no ring of its own. */
export function focusedElement(tree) {
  const els = (tree.elements ?? []).filter((e) => e.focusVisible && e.rect?.[2] > 0 && e.rect?.[3] > 0);
  const el = els.find((e) => e.focused) ?? els[0] ?? null;
  if (el?.role !== "tree") return el;
  return (tree.elements ?? []).find((e) => e.key === "cursor-row" && e.path?.startsWith(`${el.path}/`) && e.rect?.[2] > 0) ?? el;
}

/** How many pixels within MARGIN pt of `rect` (points) differ between the two images, by at least MIN_DELTA in a channel. */
export function changed(a, b, rect, scale) {
  if (a.w !== b.w || a.h !== b.h) throw new Error("the two renders differ in size");
  const [x0, y0] = [Math.max(0, Math.floor((rect[0] - MARGIN) * scale)), Math.max(0, Math.floor((rect[1] - MARGIN) * scale))];
  const [x1, y1] = [Math.min(a.w, Math.ceil((rect[0] + rect[2] + MARGIN) * scale)), Math.min(a.h, Math.ceil((rect[1] + rect[3] + MARGIN) * scale))];
  let n = 0;
  for (let y = y0; y < y1; y++) {
    for (let x = x0; x < x1; x++) {
      const i = (y * a.w + x) * 4;
      if (Math.max(Math.abs(a.px[i] - b.px[i]), Math.abs(a.px[i + 1] - b.px[i + 1]), Math.abs(a.px[i + 2] - b.px[i + 2])) >= MIN_DELTA) n++;
    }
  }
  return n;
}

export const unseen = (a, b, rect, scale) => changed(a, b, rect, scale) < MIN_PIXELS;

/** A side of the element's box whose edge has no ring: the band MARGIN pt either side of the edge (without the corners) must change along at least this share of its length when the window loses the keyboard. */
export const SIDE_SHARE = 0.5;

/**
 * The sides (`top`, `right`, `bottom`, `left`) of `rect` (points) with no ring in the render with the keyboard (`a`) against the one without (`b`): a ring a scroller clips shows on two sides only. A side whose band
 * lies outside the picture (an element at the window's edge) is not counted, and neither is a box too small to have corners.
 */
export function clippedSides(a, b, rect, scale) {
  const [x, y, w, h] = rect;
  if (w <= 4 * MARGIN || h <= 4 * MARGIN) return [];
  const bands = {
    top: [x + MARGIN, y - MARGIN, x + w - MARGIN, y + MARGIN],
    bottom: [x + MARGIN, y + h - MARGIN, x + w - MARGIN, y + h + MARGIN],
    left: [x - MARGIN, y + MARGIN, x + MARGIN, y + h - MARGIN],
    right: [x + w - MARGIN, y + MARGIN, x + w + MARGIN, y + h - MARGIN],
  };
  const out = [];
  for (const [side, [x0, y0, x1, y1]] of Object.entries(bands)) {
    if (x0 < 0 || y0 < 0 || x1 * scale > a.w || y1 * scale > a.h) continue;
    const horizontal = side === "top" || side === "bottom";
    let n = 0;
    for (let py = Math.floor(y0 * scale); py < Math.ceil(y1 * scale); py++) {
      for (let px = Math.floor(x0 * scale); px < Math.ceil(x1 * scale); px++) {
        const i = (py * a.w + px) * 4;
        if (Math.max(Math.abs(a.px[i] - b.px[i]), Math.abs(a.px[i + 1] - b.px[i + 1]), Math.abs(a.px[i + 2] - b.px[i + 2])) >= MIN_DELTA) n++;
      }
    }
    // Columns (or rows) of the band that changed somewhere: the ring's length along the side.
    void horizontal;
    if (n < SIDE_SHARE * (horizontal ? x1 - x0 : y1 - y0) * scale) out.push(side);
  }
  return out;
}

const trees = (dir) => readdirSync(dir).filter((f) => f.startsWith("pose@") && f.endsWith(".json") && !f.includes("@860"));

if (process.argv[1]?.endsWith("census-focus.mjs") && process.argv[2]) {
  const [mode, dir, shown, blurred, plain] = process.argv.slice(2);
  if (mode === "tabs") {
    // `dir` holds a file per pose (`scene+label`) with its number (empty: no Focus step); `shown` is the trees dir.
    const taken = {};
    for (const f of readdirSync(dir)) {
      const n = readFileSync(join(dir, f), "utf8").trim();
      if (n !== "") taken[f] = Number(n);
    }
    writeFileSync(join(shown, "tabs.json"), JSON.stringify(taken));
    process.exit(0);
  }
  const found = [];
  const clipped = [];
  for (const f of trees(dir)) {
    const [, name, theme] = f.slice(0, -5).split("@");
    const el = focusedElement(JSON.parse(readFileSync(join(dir, f), "utf8")));
    if (!el) continue;
    if (mode === "plan") {
      console.log(`${name}\t${theme}`);
      continue;
    }
    if (mode === "again" && !existsSync(join(blurred, `${name}@${theme}.png`))) continue;
    const stem = `${name}@${theme}.png`;
    if (!existsSync(join(shown, stem)) || !existsSync(join(blurred, stem))) {
      console.error(`census: focus-unseen: no render of ${name} (${theme}) to compare`);
      process.exit(2);
    }
    const tree = JSON.parse(readFileSync(join(dir, f), "utf8"));
    const a = decode(readFileSync(join(shown, stem)));
    const b = decode(readFileSync(join(blurred, stem)));
    const scale = a.w / (tree.viewport?.[0] ?? a.w);
    let n = changed(a, b, el.rect, scale);
    // The render the ring is told from: the window not in front, or (a lit menu row stays lit there) the pose without the steps that move the keyboard.
    let without = b;
    // Every focus pose is drawn once more without the steps that move the keyboard: a lit menu row stays lit in a window that is not in front, and the ring of an element is told from this render, which has none.
    if (mode === "again") console.log(`${name}\t${theme}`);
    if (mode === "check" && plain && existsSync(join(plain, stem))) {
      const plainImage = decode(readFileSync(join(plain, stem)));
      without = plainImage;
      if (n < MIN_PIXELS) n = changed(a, plainImage, el.rect, scale);
    }
    if (n < MIN_PIXELS) found.push({ name, theme, key: el.key, changed: n });
    else if (mode === "check") {
      const sides = clippedSides(a, without, el.rect, scale);
      if (sides.length) clipped.push({ name, theme, key: el.key, sides });
    }
  }
  if (mode === "check") {
    writeFileSync(join(dir, "focus.json"), JSON.stringify(found));
    writeFileSync(join(dir, "clipped.json"), JSON.stringify(clipped));
  }
}
