// focus-unseen: a pose in which the keyboard's focus is on an element that shows no focus indicator a person can see. The tree says which element has the keyboard (`focusVisible`) but not what is
// drawn for it (the ring is the framework's), so it is decided from two renders of the same pose: with the focus, and with the window not in front (`rundr --pose NAME --pose-blur`: no ring is
// drawn for a window that does not have the keyboard). The pixels within 4 pt of the element's box must differ enough to see: at least MIN_PIXELS of them changed by at least MIN_DELTA in a channel.
//
//   node scripts/census-focus.mjs plan <trees dir>                       prints `pose-name<TAB>theme` for every tree of a pose that has an element with the keyboard visibly on it
//   node scripts/census-focus.mjs again <trees dir> <focused png dir> <blurred png dir>   prints `pose-name<TAB>theme` of the poses whose blurred render shows no difference (a lit menu row stays lit in a window
//                                                                                        that is not in front: they are drawn once more without the steps that move the keyboard, `--pose-nofocus`)
//   node scripts/census-focus.mjs check <trees dir> <focused png dir> <blurred png dir> <plain png dir>   writes `focus.json` in the trees dir: [{name, theme, key, changed}] for the poses that show
//                                                                                        no indicator against either render
// Both read the trees `pose@NAME@THEME.json` (and the images of the same stem) that scripts/census.sh makes. The comparison, `unseen`, is exported for the self-test.
import { readFileSync, readdirSync, writeFileSync, existsSync } from "node:fs";
import { join } from "node:path";
import { decode } from "./census-png.mjs";

export const MARGIN = 4;
export const MIN_DELTA = 24;
export const MIN_PIXELS = 24;

/** The element the keyboard is on (visibly): the focused one first. */
export function focusedElement(tree) {
  const els = (tree.elements ?? []).filter((e) => e.focusVisible && e.rect?.[2] > 0 && e.rect?.[3] > 0);
  return els.find((e) => e.focused) ?? els[0] ?? null;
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

const trees = (dir) => readdirSync(dir).filter((f) => f.startsWith("pose@") && f.endsWith(".json") && f !== "focus.json" && !f.includes("@860"));

if (process.argv[1]?.endsWith("census-focus.mjs") && process.argv[2]) {
  const [mode, dir, shown, blurred, plain] = process.argv.slice(2);
  const found = [];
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
    if (n < MIN_PIXELS && mode === "again") console.log(`${name}\t${theme}`);
    if (n < MIN_PIXELS && mode === "check" && plain && existsSync(join(plain, stem))) n = changed(a, decode(readFileSync(join(plain, stem))), el.rect, scale);
    if (n < MIN_PIXELS) found.push({ name, theme, key: el.key, changed: n });
  }
  if (mode === "check") writeFileSync(join(dir, "focus.json"), JSON.stringify(found));
}
