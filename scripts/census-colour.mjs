// census-colour.mjs: the colour arithmetic of scripts/census.mjs, apart so a check against a render's pixels can import it.

export const rgba = (h) => {
  h = h.replace("#", "");
  if (h.length === 6) h += "ff";
  return [0, 2, 4, 6].map((i) => Number.parseInt(h.slice(i, i + 2), 16) / 255);
};
/** `top` (r, g, b, a) over the opaque `bot`, blended in sRGB as the renderer does. */
export const over = (top, bot) => [0, 1, 2].map((i) => top[i] * top[3] + bot[i] * (1 - top[3]));
const lin = (v) => (v <= 0.04045 ? v / 12.92 : ((v + 0.055) / 1.055) ** 2.4);
const lum = (c) => 0.2126 * lin(c[0]) + 0.7152 * lin(c[1]) + 0.0722 * lin(c[2]);
export const ratio = (a, b) => {
  const [x, y] = [lum(a), lum(b)];
  return (Math.max(x, y) + 0.05) / (Math.min(x, y) + 0.05);
};
export const hex = (c) => `#${c.map((v) => Math.round(v * 255).toString(16).padStart(2, "0")).join("")}`;
// The window's ground under everything (the default theme's `bg_deep`): what shows where no box is painted.
export const GROUND = { dark: [8 / 255, 8 / 255, 8 / 255], light: [250 / 255, 250 / 255, 250 / 255] };

/** The alpha from which a box over a text hides it (a lighter one is composited: a selection wash at 30 % over a row is a real thing a person reads through). */
export const COVERS = 0.9;
/** A box keyed as a modal's scrim hides what is under it whatever its alpha: the page under a dialog is not read. */
const isScrim = (key) => /scrim/i.test(key ?? "");

// Premultiplied layers: `{ c: [r, g, b] (premultiplied), a }`.
const NONE = { c: [0, 0, 0], a: 0 };
const overP = (top, bot) => ({ c: [0, 1, 2].map((i) => top.c[i] + bot.c[i] * (1 - top.a)), a: top.a + bot.a * (1 - top.a) });
const layerOf = (f) => ({ c: [f[0] * f[3], f[1] * f[3], f[2] * f[3]], a: f[3] });
/** A layer faded by `l` and laid over the opaque `bot`: the colour a person sees. */
const settle = (layer, l, bot) => [0, 1, 2].map((i) => layer.c[i] * l + bot[i] * (1 - layer.a * l));

/**
 * The ink of text element `i` and what is under it at the centre (`cx`, `cy`), as painted, in paint order (a pre-order walk; no z-index; shadows left out):
 *  - every box before it that contains the centre is composited over the ground, each fill at its own alpha times its opacity;
 *  - a faded group (`layer_opacity`: the renderer paints the subtree as ONE layer, boxes and text together, and fades the layer: checked on the pixels of a disabled button,
 *    white label on a dark fill, 0.4: the label's brightest pixel is 0.4 of white over the card, not 0.4 of white over the faded fill) is composited inside itself, then at its fade
 *    over what lies under it. The group is the outermost ancestor of the text with a layer opacity under 1; the text's own cumulative layer opacity is the fade (nested fades are one);
 *  - every box AFTER it that contains the centre is drawn over both. One of alpha from `COVERS` (or a keyed scrim) hides the text: `occluded`, it is not read; a lighter one is
 *    composited and the text is judged on the blend.
 */
export function composite(els, i, cx, cy, ground, inkRgba) {
  const text = els[i];
  const fade = text.layerOpacity ?? 1;
  let root = null;
  if (fade < 1) root = els.findIndex((b, j) => j <= i && (b.layerOpacity ?? 1) < 1 && (j === i || (text.path ?? "").startsWith(`${b.path}/`)));
  const rootPath = root !== null && root >= 0 ? els[root].path : null;
  const inGroup = (b) => rootPath !== null && (b.path === rootPath || (b.path ?? "").startsWith(`${rootPath}/`));
  const fillOf = (b, withLayer) => {
    const [bx, by, bw, bh] = b.rect;
    if (cx < bx || cx > bx + bw || cy < by || cy > by + bh) return null;
    const f = rgba(b.fill ?? "#00000000");
    const a = f[3] * (b.opacity ?? 1) * (withLayer ? (b.layerOpacity ?? 1) : 1);
    return a > 0 ? [f[0], f[1], f[2], a] : null;
  };
  let bg = ground;
  let layer = NONE;
  for (let j = 0; j < i; j++) {
    const b = els[j];
    if (b.role === "text") continue;
    if (inGroup(b)) {
      const f = fillOf(b, false);
      if (f) layer = overP(layerOf(f), layer);
    } else {
      const f = fillOf(b, true);
      if (f) bg = over(f, bg);
    }
  }
  const t = [inkRgba[0], inkRgba[1], inkRgba[2], inkRgba[3] / (rootPath !== null ? fade : 1)];
  let layerBg = layer;
  let layerInk = overP(layerOf(t), layer);
  let outBg = null;
  let outInk = null;
  const finish = () => {
    if (rootPath === null) return;
    outBg = settle(layerBg, fade, bg);
    outInk = settle(layerInk, fade, bg);
  };
  if (rootPath === null) {
    outBg = bg;
    outInk = over(inkRgba, bg);
  }
  let settled = rootPath === null;
  for (let j = i + 1; j < els.length; j++) {
    const b = els[j];
    if (b.role === "text") continue;
    if (inGroup(b)) {
      const f = fillOf(b, false);
      if (!f) continue;
      if (f[3] * fade >= COVERS || isScrim(b.key)) return { occluded: true, by: b.key };
      layerBg = overP(layerOf(f), layerBg);
      layerInk = overP(layerOf(f), layerInk);
      continue;
    }
    if (!settled) {
      finish();
      settled = true;
    }
    const f = fillOf(b, true);
    if (!f) continue;
    if (f[3] >= COVERS || (isScrim(b.key) && f[3] > 0)) return { occluded: true, by: b.key };
    outBg = over(f, outBg);
    outInk = over(f, outInk);
  }
  if (!settled) finish();
  return { ink: outInk, bg: outBg, occluded: false };
}
