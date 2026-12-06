// The rule of scripts/census-focus.mjs, both ways: a ring is seen, nothing drawn is not, a change far from the element does not count. Run by scripts/guardrails/selftest.sh.
import { changed, unseen, focusedElement } from "./census-focus.mjs";
import { decode, encode } from "./census-png.mjs";

const image = (w, h, rgb) => ({ w, h, px: Buffer.from(Array.from({ length: w * h }, () => [...rgb, 255]).flat()) });
const ring = (img, [x, y, w, h], scale, rgb, width) => {
  for (let py = 0; py < img.h; py++) {
    for (let px = 0; px < img.w; px++) {
      const [ux, uy] = [px / scale, py / scale];
      const outer = ux >= x - 2 - width && ux < x + w + 2 + width && uy >= y - 2 - width && uy < y + h + 2 + width;
      const inner = ux >= x - 2 && ux < x + w + 2 && uy >= y - 2 && uy < y + h + 2;
      if (outer && !inner) img.px.set([...rgb, 255], (py * img.w + px) * 4);
    }
  }
};
const rect = [40, 40, 20, 20];
const quiet = image(200, 200, [30, 30, 30]);
const cases = [];
const withRing = image(200, 200, [30, 30, 30]);
ring(withRing, rect, 2, [90, 150, 255], 2);
cases.push(["a 2 pt ring of the focus colour round the element is seen", unseen(withRing, quiet, rect, 2), false]);
const faint = image(200, 200, [30, 30, 30]);
ring(faint, rect, 2, [32, 32, 33], 2);
cases.push(["a ring one step from its ground is not seen", unseen(faint, quiet, rect, 2), true]);
const nothing = image(200, 200, [30, 30, 30]);
cases.push(["nothing drawn is not seen", unseen(nothing, quiet, rect, 2), true]);
const away = image(200, 200, [30, 30, 30]);
ring(away, [150, 150, 20, 20], 2, [90, 150, 255], 2);
cases.push(["a change far from the element does not count", unseen(away, quiet, rect, 2), true]);
const thin = image(200, 200, [30, 30, 30]);
for (let x = 80; x < 85; x++) thin.px.set([255, 255, 255, 255], (80 * 200 + x) * 4);
cases.push(["five stray pixels are under what a person sees", changed(thin, quiet, rect, 2) < 24, true]);
cases.push(["the element with the keyboard visibly on it is the one the tree marks", focusedElement({ elements: [{ key: "a", rect: [0, 0, 1, 1], focusVisible: false }, { key: "b", rect: [0, 0, 5, 5], focusVisible: true, focused: true }] })?.key, "b"]);
cases.push(["a tree with no element in focus has none", focusedElement({ elements: [{ key: "a", rect: [0, 0, 5, 5], focused: true, focusVisible: false }] }), null]);
const round = decode(encode(withRing));
cases.push(["a PNG written and read back is the same pixels", Buffer.compare(round.px, withRing.px) === 0 && round.w === 200, true]);

let failed = 0;
for (const [name, got, want] of cases) {
  if (got === want) console.log(`ok ${name}`);
  else {
    failed++;
    console.log(`FAIL ${name}: wanted ${want}, got ${got}`);
  }
}
process.exit(failed ? 1 : 0);
