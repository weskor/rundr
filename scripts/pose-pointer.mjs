// Draws the pointer into the render of a pose, where the run left it: a still of a hover must show WHERE the pointer is. Called by scripts/look.sh after `rundr --pose NAME --snap IN --tree TREE`:
//   node scripts/pose-pointer.mjs <image.png> <tree.json> <pose-script.json>
// The pointer is drawn only when the pose's script moves or presses the pointer (a keyboard pose has none to show); a script that does and a tree with no pointer fails (the input never landed). The
// position is the tree's `pointer.at` (points); the arrow is white with a black edge.
import { readFileSync, writeFileSync } from "node:fs";
import { decode, encode } from "./census-png.mjs";

const [image, treeFile, scriptFile] = process.argv.slice(2);
const events = JSON.parse(readFileSync(scriptFile, "utf8"));
if (!events.some((e) => ["move", "down", "tap", "drag", "up"].includes(e.type))) process.exit(0);
const tree = JSON.parse(readFileSync(treeFile, "utf8"));
const at = tree.pointer?.at;
if (!at) {
  console.error("pose: the script moves or presses the pointer and the tree has no pointer: the input never landed, so the render is the scene at rest");
  process.exit(1);
}
const img = decode(readFileSync(image));
const scale = img.w / (tree.viewport?.[0] ?? img.w);
const ARROW = [[0, 0], [0, 16], [4, 12.2], [7, 19], [9.6, 18], [6.8, 11.2], [12, 11]];
const inside = (px, py, poly) => {
  let c = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, yi] = poly[i], [xj, yj] = poly[j];
    if (yi > py !== yj > py && px < ((xj - xi) * (py - yi)) / (yj - yi) + xi) c = !c;
  }
  return c;
};
const paint = (shift, rgb) => {
  const poly = ARROW.map(([x, y]) => [at[0] * scale + (x + shift[0]) * scale, at[1] * scale + (y + shift[1]) * scale]);
  const [x0, x1] = [Math.floor(Math.min(...poly.map((p) => p[0]))), Math.ceil(Math.max(...poly.map((p) => p[0])))];
  const [y0, y1] = [Math.floor(Math.min(...poly.map((p) => p[1]))), Math.ceil(Math.max(...poly.map((p) => p[1])))];
  for (let y = Math.max(0, y0); y < Math.min(img.h, y1 + 1); y++) {
    for (let x = Math.max(0, x0); x < Math.min(img.w, x1 + 1); x++) {
      if (inside(x + 0.5, y + 0.5, poly)) img.px.set(rgb, (y * img.w + x) * 4);
    }
  }
};
for (const [dx, dy] of [[-1, -1], [1, -1], [-1, 1], [1, 1], [0, -1.2], [0, 1.2], [-1.2, 0], [1.2, 0]]) paint([dx * 0.8, dy * 0.8], [0, 0, 0, 255]);
paint([0, 0], [255, 255, 255, 255]);
writeFileSync(image, encode(img));
