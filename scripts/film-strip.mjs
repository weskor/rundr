// Lays the frames of a film of a pose side by side, one image: `node scripts/film-strip.mjs <out.png> <tree.json> <ms,ms,...> <frame.png> ... -- <bare.png> ...` (scripts/look.sh --film). The bare
// frames are the same scene at the same times with no input (`--pose-bare`): what the pose changed is where a frame differs from its bare one (the scene's own spinners and cursors cancel), over all
// frames, so a flash that is gone by the last frame is in the box. Every frame is cropped to that box plus 40 pt, the time in milliseconds under each. A film in which nothing differs is cropped around
// the pointer (the tree's `pointer.at`), else the middle, and says so on stderr. Rows wrap at 2400 px. No dependency: the PNG reader and writer of the census.
import { readFileSync, writeFileSync } from "node:fs";
import { decode, encode } from "./census-png.mjs";

const [out, treeFile, times, ...files] = process.argv.slice(2);
const labels = times.split(",");
const cut = files.indexOf("--");
const frames = files.slice(0, cut).map((f) => decode(readFileSync(f)));
const bares = files.slice(cut + 1).map((f) => decode(readFileSync(f)));
const tree = JSON.parse(readFileSync(treeFile, "utf8"));
const { w, h } = frames[0];
const scale = w / (tree.viewport?.[0] ?? w);
// The keys a pose presses are drawn as caps along the bottom edge, up to 140 pt (`--keys bottom`): not what the pose changed, so that band is left out of the box.
const KEYS = Math.round(140 * scale);
const PAD = Math.round(40 * scale), MAX_ROW = 2400, BAND = 22, GAP = 6;

let [x0, y0, x1, y1] = [w, h, -1, -1];
for (const [n, f] of frames.entries()) {
  const b = bares[n];
  for (let y = 0; y < h - KEYS; y++) {
    for (let x = 0; x < w; x++) {
      const i = (y * w + x) * 4;
      if (f.px[i] !== b.px[i] || f.px[i + 1] !== b.px[i + 1] || f.px[i + 2] !== b.px[i + 2]) {
        if (x < x0) x0 = x;
        if (x > x1) x1 = x;
        if (y < y0) y0 = y;
        if (y > y1) y1 = y;
      }
    }
  }
}
if (x1 < 0) {
  const at = tree.pointer?.at;
  console.error(`film: no frame differs from the scene without the input${at ? "; cropped around the pointer" : "; cropped to the middle"}`);
  const [cx, cy] = at ? [at[0] * scale, at[1] * scale] : [w / 2, h / 2];
  [x0, y0, x1, y1] = [cx - 60 * scale, cy - 40 * scale, cx + 60 * scale, cy + 40 * scale];
}
x0 = Math.max(0, Math.floor(x0 - PAD)); y0 = Math.max(0, Math.floor(y0 - PAD));
x1 = Math.min(w - 1, Math.ceil(x1 + PAD)); y1 = Math.min(h - 1, Math.ceil(y1 + PAD));
const cw = x1 - x0 + 1, ch = y1 - y0 + 1;

// 5x7 glyphs of the digits, `m`, `s` and `.`, two pixels to the dot.
const GLYPH = {
  0: "01110 10001 10011 10101 11001 10001 01110", 1: "00100 01100 00100 00100 00100 00100 01110", 2: "01110 10001 00001 00010 00100 01000 11111",
  3: "11110 00001 00001 01110 00001 00001 11110", 4: "00010 00110 01010 10010 11111 00010 00010", 5: "11111 10000 11110 00001 00001 10001 01110",
  6: "00110 01000 10000 11110 10001 10001 01110", 7: "11111 00001 00010 00100 01000 01000 01000", 8: "01110 10001 10001 01110 10001 10001 01110",
  9: "01110 10001 10001 01111 00001 00010 01100", m: "00000 00000 11010 10101 10101 10101 10101", s: "00000 00000 01111 10000 01110 00001 11110", ".": "00000 00000 00000 00000 00000 00110 00110",
};
const text = (img, s, ox, oy) => {
  let x = ox;
  for (const ch of s) {
    const g = GLYPH[ch]?.split(" ");
    if (g) for (let r = 0; r < 7; r++) for (let c = 0; c < 5; c++) if (g[r][c] === "1") for (let dy = 0; dy < 2; dy++) for (let dx = 0; dx < 2; dx++) img.px.set([235, 235, 235, 255], ((oy + r * 2 + dy) * img.w + x + c * 2 + dx) * 4);
    x += 12;
  }
};

const cols = Math.max(1, Math.min(frames.length, Math.floor((MAX_ROW + GAP) / (cw + GAP))));
const rows = Math.ceil(frames.length / cols);
const img = { w: cols * cw + (cols - 1) * GAP, h: rows * (ch + BAND) + (rows - 1) * GAP, px: null };
img.px = Buffer.alloc(img.w * img.h * 4);
for (let i = 0; i < img.px.length; i += 4) img.px.set([24, 24, 28, 255], i);
frames.forEach((f, n) => {
  const ox = (n % cols) * (cw + GAP), oy = Math.floor(n / cols) * (ch + BAND + GAP);
  for (let y = 0; y < ch; y++) img.px.set(f.px.subarray(((y0 + y) * w + x0) * 4, ((y0 + y) * w + x0 + cw) * 4), ((oy + y) * img.w + ox) * 4);
  text(img, `${labels[n]} ms`, ox + 4, oy + ch + 4);
});
writeFileSync(out, encode(img));
