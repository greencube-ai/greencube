// The building blocks every slide style draws with: the page, the fonts, the
// shapes and text boxes, colours, and fitting text into its box. See
// slideScene.ts for what a style is and why the preview and the file share it.

import type { DeckTheme, SlideLayout } from "./deckThemes";

export const PAGE_W = 10;
export const PAGE_H = 5.625;

/** Fonts every Windows PC has, so PowerPoint opens the file as it was shown. */
export const FONTS = {
  serif: "Georgia",
  sans: "Arial",
  black: "Arial Black",
  book: "Palatino Linotype",
  round: "Trebuchet MS",
  display: "Bahnschrift",
  ui: "Segoe UI",
  mono: "Consolas",
  hand: "Ink Free",
  print: "Segoe Print",
  impact: "Impact",
  condensed: "Bahnschrift Condensed",
  heavy: "Segoe UI Black",
  light: "Segoe UI Light",
  semibold: "Segoe UI Semibold",
} as const;

/** The same fonts for the preview, with what to use where one is missing. */
export const CSS_FONTS: Record<string, string> = {
  Georgia: 'Georgia, "Times New Roman", serif',
  Arial: "Arial, Helvetica, sans-serif",
  "Arial Black": '"Arial Black", "Arial Bold", Arial, sans-serif',
  "Palatino Linotype": '"Palatino Linotype", Palatino, Georgia, serif',
  "Trebuchet MS": '"Trebuchet MS", "Segoe UI", sans-serif',
  Bahnschrift: 'Bahnschrift, "DIN Alternate", "Segoe UI", sans-serif',
  "Segoe UI": '"Segoe UI", -apple-system, Arial, sans-serif',
  Consolas: 'Consolas, "SF Mono", Menlo, monospace',
  "Ink Free": '"Ink Free", "Segoe Print", "Bradley Hand", "Comic Sans MS", cursive',
  "Segoe Print": '"Segoe Print", "Bradley Hand", "Comic Sans MS", cursive',
  Impact: 'Impact, "Arial Black", sans-serif',
  "Bahnschrift Condensed": '"Bahnschrift Condensed", "Arial Narrow", sans-serif',
  "Segoe UI Black": '"Segoe UI Black", "Arial Black", sans-serif',
  "Segoe UI Light": '"Segoe UI Light", "Helvetica Neue", Arial, sans-serif',
  "Segoe UI Semibold": '"Segoe UI Semibold", "Segoe UI", Arial, sans-serif',
};

export interface SceneShape {
  kind: "rect" | "ellipse";
  x: number;
  y: number;
  w: number;
  h: number;
  fill?: string;
  /** 0 (invisible) to 1 (solid). */
  opacity?: number;
  /** Corner radius in inches (rect only). */
  radius?: number;
  outline?: { color: string; width: number };
  /** Degrees, clockwise, about the middle. */
  rotate?: number;
}

export interface SceneText {
  kind: "text";
  x: number;
  y: number;
  w: number;
  h: number;
  /** One paragraph, or one bullet per line when `bullet` is set. */
  lines: string[];
  font: string;
  /** Points. */
  size: number;
  color: string;
  bold?: boolean;
  italic?: boolean;
  align?: "left" | "center" | "right";
  valign?: "top" | "middle" | "bottom";
  /** Extra space between letters, in points. */
  spacing?: number;
  lineSpacing?: number;
  /** Space after each paragraph, in points. */
  gap?: number;
  /** The bullet character, drawn in the text's colour, as PowerPoint does. */
  bullet?: string;
  /** Degrees, clockwise, about the middle. */
  rotate?: number;
}

export type SceneItem = SceneShape | SceneText;

export interface SlideScene {
  background: string;
  items: SceneItem[];
}

// ---- colours ---------------------------------------------------------------

export const rgb = (hex: string) => [0, 2, 4].map((at) => parseInt(hex.slice(at, at + 2), 16));
export const hexOf = (parts: number[]) => parts.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("").toUpperCase();

/** `a` moved toward `b` by `t` (0 keeps a, 1 gives b). */
export function mix(a: string, b: string, t: number): string {
  const [x, y] = [rgb(a), rgb(b)];
  return hexOf(x.map((v, i) => v + (y[i] - v) * t));
}

export function luminance(hex: string): number {
  const [r, g, b] = rgb(hex).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

export function contrast(a: string, b: string): number {
  const [la, lb] = [luminance(a), luminance(b)].sort((p, q) => q - p);
  return (la + 0.05) / (lb + 0.05);
}

/** `colour`, lightened or darkened only as far as it takes to read on `on`. */
export function readable(colour: string, on: string, ratio = 3): string {
  const toward = luminance(on) < 0.4 ? "FFFFFF" : "000000";
  for (let t = 0; t <= 1; t += 0.1) {
    const tried = mix(colour, toward, t);
    if (contrast(tried, on) >= ratio) return tried;
  }
  return toward;
}

/** Whichever of the theme's text colours reads best on `fill`. */
export function inkOn(fill: string, p: Palette): string {
  return [p.ink, p.coverInk, "FFFFFF", "141414"].reduce((best, c) => (contrast(c, fill) > contrast(best, fill) + 0.5 ? c : best));
}

export interface Palette {
  bg: string;
  ink: string;
  soft: string;
  accent: string;
  deep: string;
  coverBg: string;
  coverInk: string;
  coverSoft: string;
}

export function palette(theme: DeckTheme): Palette {
  return {
    bg: theme.background,
    ink: theme.ink,
    soft: theme.soft,
    accent: theme.accent,
    deep: theme.accentDeep,
    coverBg: theme.coverBackground,
    coverInk: theme.coverInk,
    coverSoft: theme.coverSoft,
  };
}

/** Tech is always dark: the theme's deepest colour, nearly black. */
export function darkPalette(theme: DeckTheme): Palette {
  const base = luminance(theme.coverBackground) < luminance(theme.accentDeep) ? theme.coverBackground : theme.accentDeep;
  const bg = mix(base, "0B0D10", 0.82);
  const ink = mix(luminance(theme.background) > 0.5 ? theme.background : theme.ink, "FFFFFF", 0.4);
  const accent = readable(theme.accent, bg, 4.5);
  return { bg, ink, soft: mix(ink, bg, 0.38), accent, deep: accent, coverBg: bg, coverInk: ink, coverSoft: mix(ink, bg, 0.3) };
}

// ---- text fitting ------------------------------------------------------------

/** Average letter width as a share of the font size: enough to guess wraps. */
export const CHAR_WIDTH: Record<string, number> = {
  Georgia: 0.5,
  Arial: 0.5,
  "Arial Black": 0.64,
  "Palatino Linotype": 0.48,
  "Trebuchet MS": 0.5,
  Bahnschrift: 0.47,
  "Segoe UI": 0.5,
  Consolas: 0.55,
  "Ink Free": 0.5,
  "Segoe Print": 0.58,
  Impact: 0.45,
  "Bahnschrift Condensed": 0.4,
  "Segoe UI Black": 0.6,
  "Segoe UI Light": 0.48,
  "Segoe UI Semibold": 0.52,
};

export function linesFor(text: string, size: number, font: string, width: number, bold = false, spacing = 0): number {
  const perLine = Math.max(1, Math.floor((width * 72) / (size * (CHAR_WIDTH[font] ?? 0.5) * (bold ? 1.06 : 1) + spacing)));
  let lines = 0;
  for (const part of text.split("\n")) {
    let used = 0;
    let count = 1;
    for (const word of part.split(/\s+/).filter(Boolean)) {
      const len = word.length + (used ? 1 : 0);
      if (used + len > perLine && used > 0) {
        count += Math.ceil(word.length / perLine);
        used = word.length % perLine;
      } else used += len;
    }
    lines += count;
  }
  return lines;
}

/** About how tall the text runs at `size`, in inches. */
export function textHeight(t: SceneText, size = t.size): number {
  const width = t.w - (t.bullet ? (1.4 * size) / 72 : 0);
  const lines = t.lines.reduce((sum, line) => sum + linesFor(line, size, t.font, width, t.bold, t.spacing), 0);
  return (lines * size * 1.2 * (t.lineSpacing ?? 1) + (t.lines.length - 1) * (t.gap ?? 0)) / 72;
}

/** The largest size from `size` down to `min` at which the text fits its box,
 *  and in no more than `maxLines` lines when given (a figure reads best whole). */
export function fit(t: SceneText, min: number, maxLines?: number): SceneText {
  for (let size = t.size; size >= min; size -= 1) {
    const lines = t.lines.reduce((sum, line) => sum + linesFor(line, size, t.font, t.w, t.bold, t.spacing), 0);
    if (textHeight(t, size) <= t.h && (!maxLines || lines <= maxLines)) return { ...t, size };
  }
  return maxLines ? fit(t, min) : { ...t, size: min };
}

// ---- building blocks ------------------------------------------------------

export interface Content {
  title: string;
  subtitle: string;
  bullets: string[];
  layout: SlideLayout;
  index: number;
  total: number;
}

export const plain = (text: string) => text.replace(/\*\*|__|`/g, "").replace(/(^|[^*])\*([^*]+)\*/g, "$1$2").trim();
export const pad = (n: number) => String(n).padStart(2, "0");
export const halves = (items: string[]) => [items.slice(0, Math.ceil(items.length / 2)), items.slice(Math.ceil(items.length / 2))];

export const text = (t: Omit<SceneText, "kind">, min?: number, maxLines?: number): SceneText => {
  const item: SceneText = { kind: "text", ...t };
  return min ? fit(item, min, maxLines) : item;
};
export const rect = (x: number, y: number, w: number, h: number, fill: string, more: Partial<SceneShape> = {}): SceneShape => ({ kind: "rect", x, y, w, h, fill, ...more });
export const ellipse = (x: number, y: number, w: number, h: number, fill: string, opacity = 1): SceneShape => ({ kind: "ellipse", x, y, w, h, fill, opacity });

/** Bullets in one box, or two side by side, inside x..x+w from y to y+h. */
export function bulletBoxes(c: Content, base: Omit<SceneText, "kind" | "lines" | "x" | "w">, x: number, w: number, min: number): SceneText[] {
  const columns = c.layout === "columns" ? halves(c.bullets) : [c.bullets];
  const gutter = 0.35;
  const width = columns.length === 1 ? w : (w - gutter) / 2;
  const size = columns.length === 1 ? base.size : base.size - 3;
  const boxes = columns.map((lines, at) => text({ ...base, size, lines, x: x + at * (width + gutter), w: width }, min));
  // Both columns at one size, the smaller, so the slide reads as one.
  const shared = Math.min(...boxes.map((box) => box.size));
  return boxes.map((box) => ({ ...box, size: shared }));
}

