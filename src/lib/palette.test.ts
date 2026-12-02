// The palette's contrast: WCAG AA over the token pairs of src/styles.css, in every theme; the
// reading theme's text within its band.
import { describe, expect, it } from "vitest";
import css from "../styles.css?raw";
import tree from "../components/Tree.svelte?raw";

const SELECTORS = { light: ":root", reading: ':root[data-theme="reading"]', dark: ':root[data-theme="dark"]' };

function block(selector: string): string {
  const at = css.indexOf(`${selector} {`);
  if (at < 0) throw new Error(`no ${selector} in src/styles.css`);
  return css.slice(at, css.indexOf("\n}", at));
}
/** the tokens a theme sets */
const declared = (selector: string): string[] => [...block(selector).matchAll(/--([\w-]+):/g)].map((m) => m[1]);
/** its colours: the hex and rgba tokens */
function tokens(selector: string): Record<string, string> {
  const colours = block(selector).matchAll(/--([\w-]+):\s*(#[0-9a-f]{6}|rgba\([^)]*\));/g);
  return Object.fromEntries([...colours].map((m) => [m[1], m[2]]));
}
const light = tokens(SELECTORS.light);
// a theme sets its own tokens over the light one's (the same element, :root)
const themes = Object.fromEntries(
  Object.entries(SELECTORS).map(([name, selector]) => [name, { ...light, ...tokens(selector) }]),
);

const channels = (hex: string): number[] => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16));
function luminance(hex: string): number {
  const [r, g, b] = channels(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}
function contrast(a: string, b: string): number {
  const [x, y] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (x + 0.05) / (y + 0.05);
}
/** a glass (an rgba token) over the ground: the colour read on it */
function over(rgba: string, ground: string): string {
  const [r, g, b, a] = rgba.slice(5, -1).split(",").map(Number);
  const under = channels(ground);
  return `#${[r, g, b].map((c, i) => Math.round(c * a + under[i] * (1 - a)).toString(16).padStart(2, "0")).join("")}`;
}
/** where the text is read: the ground and the cards' two glasses over it */
const grounds = (t: Record<string, string>): string[] => [t.bg, over(t.surface, t.bg), over(t["surface-2"], t.bg)];

// body text 4.5:1; large text (the greyed variants, set large) and UI parts (the accent's rings and borders) 3:1
const PAIRS: [string, number][] = [
  ["fg", 4.5],
  ["muted", 4.5],
  ["branch", 4.5],
  ["alert", 4.5],
  ["grey", 3],
  ["glow", 3],
  ["ray", 3],
];

describe.each(Object.entries(themes))("the %s theme", (_, t) => {
  it.each(PAIRS)("--%s on the ground meets %s:1", (name, min) => {
    expect(contrast(t[name], t.bg)).toBeGreaterThanOrEqual(min);
  });
  it("draws the text on a highlight (<mark>) at 4.5:1", () => {
    expect(contrast(t.fg, t.mark)).toBeGreaterThanOrEqual(4.5);
  });
  it("is never pure black on white or white on black, the cards included", () => {
    for (const c of [...grounds(t), t.fg]) expect(["#000000", "#ffffff"]).not.toContain(c);
  });
});

// the greyed variants are drawn on the item's card, over the cards' glasses, not on the bare ground: 3:1 there
// too (the dark theme's earlier --grey #4f6762 read 2.26:1 on its lighter glass; #617e78, the same
// hue, reads 3.12:1)
it.each(["light", "reading", "dark"] as const)(
  "the %s theme's greyed variants meet 3:1 on the cards' glasses too",
  (name) => {
    for (const g of grounds(themes[name])) expect(contrast(themes[name].grey, g)).toBeGreaterThanOrEqual(3);
  },
);

// every surface in each theme: none left with the light theme's colour; the font and the card (which names the
// surface) are not colours of their own

it.each(["reading", "dark"] as const)("the %s theme sets every token of the light one", (name) => {
  const own = declared(SELECTORS[name]);
  expect(declared(SELECTORS.light).filter((k) => !["arabic", "card"].includes(k) && !own.includes(k))).toEqual([]);
});

// and every surface drawn in the tokens: no colour written in a component's style but the orb's white shine, a glint
// in every theme
it("draws the components in the palette's tokens alone", () => {
  const styles = import.meta.glob("../**/*.svelte", { query: "?raw", import: "default", eager: true });
  const written = Object.entries(styles).flatMap(([file, source]) =>
    [...String(source).matchAll(/<style>([\s\S]*?)<\/style>/g)].flatMap(([, style]) =>
      [...style.matchAll(/#[0-9a-f]{3,8}\b|\b(rgba?|hsla?|color-mix)\(/gi)].map((m) => `${file}: ${m[0]}`),
    ),
  );
  expect(written).toEqual(["../components/Tree.svelte: #fff"]);
});

// the reading theme's text at 10 to 12:1 wherever it is read, AAA (7:1) without the glare of 21:1
it("reads the reading theme's text at 10 to 12:1 on its ground and on the cards", () => {
  for (const ground of grounds(themes.reading)) {
    const c = contrast(themes.reading.fg, ground);
    expect(c, ground).toBeGreaterThanOrEqual(10);
    expect(c, ground).toBeLessThanOrEqual(12);
  }
});

// the searched word is text, so 4.5:1 in every theme (its warm ring is a UI part, 3:1)
it("draws the searched word's text in a token at 4.5:1 on the ground, in every theme", () => {
  const rule = tree.slice(tree.indexOf("  .hit {"), tree.indexOf("}", tree.indexOf("  .hit {")));
  const token = /\bcolor: var\(--([\w-]+)\)/.exec(rule)?.[1] ?? "";
  for (const t of Object.values(themes)) expect(contrast(t[token], t.bg)).toBeGreaterThanOrEqual(4.5);
});

// the orb green in every theme, each its own, set by the theme itself; the reading one's centre ivory (warm, as its
// paper), the others' a green-white
it("gives each theme its own green orb", () => {
  const hue = (hex: string): number => {
    const [r, g, b] = channels(hex);
    const [max, min] = [Math.max(r, g, b), Math.min(r, g, b)];
    expect(max, hex).toBe(g);
    return 120 + (60 * (b - r)) / (max - min);
  };
  for (const name of ["reading", "dark"] as const)
    expect(declared(SELECTORS[name])).toEqual(expect.arrayContaining(["orb", "orb-2"]));
  const greens = Object.values(themes).map((t) => t["orb-2"]);
  expect(new Set(greens).size).toBe(3);
  for (const green of greens) {
    expect(hue(green), green).toBeGreaterThanOrEqual(100);
    expect(hue(green), green).toBeLessThanOrEqual(170);
  }
  // apart at a glance: their lightness differs by 1.8:1 or more (measured 1.86 to 3.64; the greens before, 1.53)
  for (const [i, a] of greens.entries())
    for (const b of greens.slice(i + 1)) expect(contrast(a, b), `${a} ${b}`).toBeGreaterThanOrEqual(1.8);
  // the centre: lighter than its green; ivory in the reading theme (red, then green, then blue), green-white elsewhere
  for (const t of Object.values(themes)) expect(luminance(t.orb)).toBeGreaterThan(luminance(t["orb-2"]));
  const [r, g, b] = channels(themes.reading.orb);
  expect(r >= g && g > b, themes.reading.orb).toBe(true);
  for (const t of [themes.light, themes.dark]) expect(hue(t.orb), t.orb).toBeGreaterThanOrEqual(100);
});
