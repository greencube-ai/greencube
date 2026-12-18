// Ten more slide styles, after the first five in slideScene.ts (Hector,
// 2026-10-20: "go even deeper and more, then we cut it down"). Each one takes
// any deck theme's colours, so every style works in every colour, and draws
// with the same blocks as the rest, so the preview and the saved file agree.

import type { DeckTheme } from "./deckThemes";
import { splitFigure } from "./deckThemes";
import {
  FONTS,
  PAGE_H,
  PAGE_W,
  bulletBoxes,
  ellipse,
  fit,
  halves,
  inkOn,
  luminance,
  mix,
  pad,
  palette,
  readable,
  rect,
  text,
  textHeight,
  type Content,
  type SceneItem,
  type SceneShape,
  type SceneText,
  type SlideScene,
} from "./sceneKit";

export type StyleMood = "Clean" | "Bold" | "Fun" | "School" | "Dark";

export interface StyleBuilder {
  id: string;
  name: string;
  mood: StyleMood;
  build: (c: Content, theme: DeckTheme) => SlideScene;
}

const figureParts = (bullet: string) => splitFigure(bullet) ?? { figure: "", label: bullet };
const statementOf = (c: Content) => c.bullets[0] ?? c.subtitle;
/** Evenly spread columns across x..x+w with `gap` between. */
const columnsOf = (n: number, x: number, w: number, gap: number) => {
  const width = (w - gap * (n - 1)) / n;
  return Array.from({ length: n }, (_, at) => ({ x: x + at * (width + gap), w: width }));
};

// ---- Minimal: Swiss, lots of white, one small square of colour -----------------

function minimal(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const bg = luminance(p.bg) > 0.5 ? mix(p.bg, "FFFFFF", 0.6) : p.bg;
  const { semibold, ui, light } = FONTS;
  const items: SceneItem[] = [];
  const deep = readable(p.deep, bg, 4.5);
  if (c.layout === "cover") {
    items.push(rect(1.0, 1.15, 0.22, 0.22, p.accent));
    items.push(text({ x: 1.0, y: 1.55, w: 7.6, h: 2.3, lines: [c.title], font: semibold, size: 46, color: p.ink, lineSpacing: 0.95 }, 24));
    if (c.subtitle) items.push(text({ x: 1.0, y: 3.95, w: 7.2, h: 0.9, lines: [c.subtitle], font: light, size: 19, color: p.soft }, 12));
    return { background: bg, items };
  }
  items.push(rect(1.0, 0.62, 0.14, 0.14, p.accent));
  items.push(text({ x: 8.2, y: 0.55, w: 1.0, h: 0.3, lines: [pad(c.index + 1)], font: ui, size: 10, color: p.soft, align: "right" }));
  if (c.layout === "statement") {
    items.push(text({ x: 1.0, y: 0.95, w: 8.0, h: 0.4, lines: [c.title], font: semibold, size: 13, color: deep, spacing: 0.5 }, 10));
    items.push(text({ x: 1.0, y: 1.45, w: 8.0, h: 3.4, lines: [statementOf(c)], font: light, size: 38, color: p.ink, valign: "middle", lineSpacing: 1.0 }, 18));
    return { background: bg, items };
  }
  items.push(text({ x: 1.0, y: 0.9, w: 8.0, h: 0.9, lines: [c.title], font: semibold, size: c.layout === "closing" ? 34 : 30, color: p.ink }, 18));
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 1.0, 8.0, 0.4).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push(text({ x, y: 2.05, w, h: 1.35, lines: [parts.figure], font: light, size: 56, color: deep, valign: "bottom" }, 24, 1));
      items.push(rect(x, 3.55, 0.4, 0.035, p.accent));
      items.push(text({ x, y: 3.72, w, h: 1.25, lines: [parts.label], font: ui, size: 15, color: p.soft }, 10));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 2.0, h: 3.1, font: ui, size: 22, color: p.ink, lineSpacing: 1.1, gap: 9, bullet: "–" }, 1.0, 8.0, 11));
  }
  return { background: bg, items };
}

// ---- Split: a block of colour holds the title, the points sit beside it --------

function split(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const { semibold, ui, light } = FONTS;
  const items: SceneItem[] = [];
  if (c.layout === "cover") {
    const on = inkOn(p.deep, p);
    items.push(rect(0, 0, 6.2, PAGE_H, p.deep));
    items.push(rect(6.2, 0, PAGE_W - 6.2, PAGE_H, p.accent));
    items.push(ellipse(6.85, 1.45, 2.6, 2.6, mix(p.accent, "FFFFFF", 0.35)));
    items.push(ellipse(7.55, 2.15, 1.2, 1.2, p.deep, 0.9));
    items.push(text({ x: 0.7, y: 0.9, w: 5.0, h: 2.7, lines: [c.title], font: semibold, size: 40, color: on, valign: "bottom", lineSpacing: 0.95 }, 22));
    items.push(rect(0.7, 3.8, 0.8, 0.06, p.accent));
    if (c.subtitle) items.push(text({ x: 0.7, y: 4.0, w: 5.0, h: 1.0, lines: [c.subtitle], font: light, size: 17, color: on }, 11));
    return { background: p.bg, items };
  }
  const panel = c.layout === "statement" || c.layout === "closing" ? p.accent : p.deep;
  const on = inkOn(panel, p);
  items.push(rect(0, 0, 3.4, PAGE_H, panel));
  items.push(text({ x: 0.5, y: 0.65, w: 2.5, h: 3.2, lines: [c.title], font: semibold, size: 26, color: on, lineSpacing: 1.0 }, 14));
  items.push(text({ x: 0.5, y: 4.4, w: 2.5, h: 0.75, lines: [pad(c.index + 1)], font: light, size: 40, color: on, valign: "bottom" }));
  if (c.layout === "statement") {
    items.push(text({ x: 3.95, y: 0.8, w: 5.5, h: 4.0, lines: [statementOf(c)], font: semibold, size: 30, color: p.ink, valign: "middle" }, 16));
  } else if (c.layout === "figures") {
    const rowH = 4.2 / c.bullets.length;
    c.bullets.forEach((bullet, at) => {
      const parts = figureParts(bullet);
      const y = 0.7 + at * rowH;
      if (at > 0) items.push(rect(3.95, y, 5.5, 0.012, p.soft, { opacity: 0.5 }));
      items.push(text({ x: 3.95, y, w: 2.3, h: rowH, lines: [parts.figure], font: semibold, size: 34, color: readable(p.deep, p.bg, 4.5), valign: "middle" }, 16, 1));
      items.push(text({ x: 6.35, y, w: 3.1, h: rowH, lines: [parts.label], font: ui, size: 16, color: p.soft, valign: "middle" }, 10));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 0.7, h: 4.3, font: ui, size: 21, color: p.ink, lineSpacing: 1.1, gap: 10, bullet: "•", valign: "middle" }, 3.95, 5.5, 11));
  }
  return { background: p.bg, items };
}

// ---- Newspaper: rules, a headline, columns -------------------------------------

function newspaper(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const paper = mix(luminance(p.bg) > 0.5 ? p.bg : "F4EFE3", "F4EFE3", 0.6);
  const ink = readable(mix(p.ink, "111111", 0.5), paper, 10);
  const soft = mix(ink, paper, 0.3);
  const deep = readable(p.deep, paper, 4.5);
  const { serif, sans } = FONTS;
  const items: SceneItem[] = [];
  const rule = (y: number, thick = false, x = 0.6, w = 8.8) => rect(x, y, w, thick ? 0.06 : 0.014, ink);
  const kicker = (s: string, x: number, y: number, w: number, align: "left" | "center" | "right" = "left") =>
    text({ x, y, w, h: 0.26, lines: [s.toLocaleUpperCase()], font: sans, size: 9, bold: true, color: deep, spacing: 1.5, align, valign: "bottom" });
  if (c.layout === "cover") {
    items.push(rule(0.55, true), rule(0.66));
    items.push(text({ x: 0.6, y: 0.85, w: 8.8, h: 2.55, lines: [c.title], font: serif, size: 52, bold: true, color: ink, align: "center", valign: "middle", lineSpacing: 0.95 }, 26));
    items.push(rule(3.55));
    if (c.subtitle) items.push(text({ x: 0.9, y: 3.7, w: 8.2, h: 0.85, lines: [c.subtitle], font: serif, size: 18, italic: true, color: soft, align: "center" }, 12));
    items.push(rule(4.75), rule(4.86, true));
    return { background: paper, items };
  }
  items.push(rule(0.45, true), rule(0.56));
  items.push(kicker(`Nº ${c.index + 1}`, 0.6, 0.12, 2));
  if (c.layout === "statement") {
    items.push(rule(1.35, false, 2.0, 6.0));
    items.push(text({ x: 1.2, y: 1.5, w: 7.6, h: 2.6, lines: [`“${statementOf(c)}”`], font: serif, size: 32, italic: true, color: ink, align: "center", valign: "middle" }, 16));
    items.push(rule(4.25, false, 2.0, 6.0));
    items.push(kicker(c.title, 1.2, 4.38, 7.6, "center"));
    return { background: paper, items };
  }
  items.push(text({ x: 0.6, y: 0.72, w: 8.8, h: 0.95, lines: [c.title], font: serif, size: c.layout === "closing" ? 34 : 30, bold: true, color: ink, valign: "bottom" }, 18));
  items.push(rule(1.78));
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.6, 8.8, 0.5).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      if (at > 0) items.push(rect(x - 0.25, 2.05, 0.012, 2.8, ink, { opacity: 0.6 }));
      items.push(text({ x, y: 2.0, w, h: 1.3, lines: [parts.figure], font: serif, size: 44, bold: true, color: deep, valign: "bottom" }, 20, 1));
      items.push(text({ x, y: 3.45, w, h: 1.45, lines: [parts.label], font: serif, size: 15, color: soft }, 10));
    });
    return { background: paper, items };
  }
  // Three points or more read as newspaper columns.
  const cols = c.bullets.length >= 3 ? 2 : 1;
  const parts = cols === 2 ? halves(c.bullets) : [c.bullets];
  const spots = columnsOf(cols, 0.6, 8.8, 0.5);
  const boxes = parts.map((lines, at) => fit({ kind: "text", x: spots[at].x, y: 2.0, w: spots[at].w, h: 3.1, lines, font: serif, size: 20, color: ink, lineSpacing: 1.15, gap: 8, bullet: "▪" }, 11));
  const shared = Math.min(...boxes.map((box) => box.size));
  if (cols === 2) items.push(rect(spots[1].x - 0.25, 2.05, 0.012, 2.9, ink, { opacity: 0.6 }));
  items.push(...boxes.map((box) => ({ ...box, size: shared })));
  return { background: paper, items };
}

// ---- Elegant: a fine frame, centred serif, a small ornament --------------------

function elegant(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const { book, serif } = FONTS;
  const items: SceneItem[] = [];
  const dark = c.layout === "cover" || c.layout === "closing";
  const bg = dark ? p.coverBg : p.bg;
  const ink = dark ? p.coverInk : p.ink;
  const soft = dark ? p.coverSoft : p.soft;
  const gold = readable(p.accent, bg);
  items.push({ kind: "rect", x: 0.28, y: 0.28, w: PAGE_W - 0.56, h: PAGE_H - 0.56, outline: { color: gold, width: 1.25 } });
  items.push({ kind: "rect", x: 0.38, y: 0.38, w: PAGE_W - 0.76, h: PAGE_H - 0.76, outline: { color: mix(gold, bg, 0.45), width: 0.5 } });
  const ornament = (y: number) => {
    items.push(rect(3.85, y + 0.12, 0.95, 0.012, gold));
    items.push(text({ x: 4.8, y, w: 0.4, h: 0.26, lines: ["◆"], font: serif, size: 9, color: gold, align: "center", valign: "middle" }));
    items.push(rect(5.2, y + 0.12, 0.95, 0.012, gold));
  };
  if (c.layout === "cover") {
    items.push(text({ x: 1.0, y: 1.0, w: 8.0, h: 2.35, lines: [c.title], font: book, size: 42, color: ink, align: "center", valign: "bottom", lineSpacing: 1.0 }, 24));
    ornament(3.5);
    if (c.subtitle) items.push(text({ x: 1.2, y: 3.9, w: 7.6, h: 0.85, lines: [c.subtitle], font: serif, size: 17, italic: true, color: soft, align: "center" }, 11));
    return { background: bg, items };
  }
  if (c.layout === "statement") {
    ornament(1.0);
    items.push(text({ x: 1.2, y: 1.35, w: 7.6, h: 2.9, lines: [statementOf(c)], font: book, size: 30, italic: true, color: ink, align: "center", valign: "middle" }, 16));
    items.push(text({ x: 1.2, y: 4.35, w: 7.6, h: 0.35, lines: [c.title.toLocaleUpperCase()], font: serif, size: 11, color: soft, align: "center", spacing: 2 }, 9));
    return { background: bg, items };
  }
  items.push(text({ x: 1.0, y: 0.65, w: 8.0, h: 0.9, lines: [c.title], font: book, size: dark ? 32 : 30, color: ink, align: "center", valign: "bottom" }, 18));
  ornament(1.65);
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 1.0, 8.0, 0.4).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push(text({ x, y: 2.15, w, h: 1.2, lines: [parts.figure], font: book, size: 44, color: readable(p.deep, bg, 4.5), align: "center", valign: "bottom" }, 20, 1));
      items.push(text({ x, y: 3.5, w, h: 1.3, lines: [parts.label], font: serif, size: 15, color: soft, align: "center" }, 10));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 2.1, h: 2.85, font: serif, size: 20, color: dark ? soft : ink, lineSpacing: 1.15, gap: 8, bullet: "◦" }, 1.5, 7.0, 11));
  }
  return { background: bg, items };
}

// ---- Retro: stripes and a setting sun ------------------------------------------

function retro(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const cream = mix(luminance(p.bg) > 0.5 ? p.bg : "FFF4E0", "FFF4E0", 0.5);
  const mid = mix(p.accent, p.deep, 0.5);
  const deep = readable(p.deep, cream, 4.5);
  const ink = readable(p.ink, cream, 7);
  const { round } = FONTS;
  const items: SceneItem[] = [];
  const stripes = (y: number) => [p.accent, mid, p.deep].forEach((fill, at) => items.push(rect(0, y + at * 0.13, PAGE_W, 0.08, fill)));
  const sun = (x: number, y: number, size: number, behind: string) => {
    items.push(ellipse(x, y, size, size, p.accent));
    [0.55, 0.66, 0.76, 0.85].forEach((at, n) => items.push(rect(x - 0.05, y + size * at, size + 0.1, size * (0.025 + n * 0.012), behind)));
  };
  if (c.layout === "cover" || c.layout === "closing") {
    const bg = p.deep;
    const on = inkOn(bg, p);
    sun(5.9, 0.75, 3.6, bg);
    stripes(PAGE_H - 0.55);
    if (c.layout === "cover") {
      items.push(text({ x: 0.7, y: 0.8, w: 5.6, h: 2.8, lines: [c.title.toLocaleUpperCase()], font: round, size: 40, bold: true, italic: true, color: on, valign: "bottom", lineSpacing: 0.95 }, 20));
      if (c.subtitle) items.push(text({ x: 0.7, y: 3.75, w: 5.2, h: 0.95, lines: [c.subtitle], font: round, size: 17, color: on }, 11));
      return { background: bg, items };
    }
    items.push(text({ x: 0.7, y: 0.55, w: 5.2, h: 1.0, lines: [c.title.toLocaleUpperCase()], font: round, size: 32, bold: true, italic: true, color: on, valign: "bottom" }, 18));
    items.push(...bulletBoxes({ ...c, layout: "bullets" }, { y: 1.8, h: 3.1, font: round, size: 20, color: on, lineSpacing: 1.1, gap: 8, bullet: "★" }, 0.7, 5.0, 11));
    return { background: bg, items };
  }
  stripes(0.3);
  if (c.layout === "statement") {
    items.push(ellipse(3.0, 0.95, 4.0, 4.0, p.accent, 0.22));
    items.push(text({ x: 1.0, y: 1.0, w: 8.0, h: 0.4, lines: [c.title.toLocaleUpperCase()], font: round, size: 13, bold: true, color: deep, align: "center", spacing: 2 }, 10));
    items.push(text({ x: 1.2, y: 1.5, w: 7.6, h: 3.2, lines: [statementOf(c)], font: round, size: 32, bold: true, italic: true, color: deep, align: "center", valign: "middle" }, 16));
    return { background: cream, items };
  }
  items.push(text({ x: 0.7, y: 0.85, w: 8.6, h: 0.9, lines: [c.title.toLocaleUpperCase()], font: round, size: 30, bold: true, italic: true, color: deep, valign: "bottom" }, 16));
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.7, 8.6, 0.3).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push(rect(x, 2.0, w, 2.9, mix(p.accent, cream, 0.7), { radius: 0.15 }));
      items.push(rect(x, 2.0, w, 0.16, [p.accent, mid, p.deep][at % 3]));
      items.push(text({ x: x + 0.25, y: 2.35, w: w - 0.5, h: 1.15, lines: [parts.figure], font: round, size: 38, bold: true, italic: true, color: deep, valign: "bottom" }, 18, 1));
      items.push(text({ x: x + 0.25, y: 3.6, w: w - 0.5, h: 1.15, lines: [parts.label], font: round, size: 15, color: ink }, 10));
    });
  } else {
    sun(8.65, 4.3, 1.0, cream);
    items.push(...bulletBoxes(c, { y: 2.0, h: 3.05, font: round, size: 21, color: ink, lineSpacing: 1.1, gap: 9, bullet: "★" }, 0.7, 7.8, 11));
  }
  return { background: cream, items };
}

// ---- Chalkboard: a dark board, chalk writing, a wooden frame ------------------

function chalkboard(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const board = mix(p.deep, "1D2B24", 0.72);
  const chalk = "F2F2EC";
  const dust = mix(chalk, board, 0.25);
  const colour = readable(mix(p.accent, "FFFFFF", 0.35), board, 4.5);
  const { print, hand } = FONTS;
  const items: SceneItem[] = [];
  items.push(ellipse(1.2, 0.9, 3.5, 1.4, chalk, 0.035), ellipse(5.8, 3.6, 3.8, 1.5, chalk, 0.03));
  items.push({ kind: "rect", x: 0, y: 0, w: PAGE_W, h: PAGE_H, outline: { color: mix("8A5A33", p.accent, 0.15), width: 16 } });
  const underline = (x: number, y: number, w: number) => items.push(rect(x, y, w, 0.05, colour, { radius: 0.025, opacity: 0.9 }));
  if (c.layout === "cover") {
    items.push(text({ x: 0.8, y: 1.0, w: 8.4, h: 2.3, lines: [c.title], font: print, size: 40, color: chalk, align: "center", valign: "bottom" }, 20));
    underline(3.4, 3.45, 3.2);
    if (c.subtitle) items.push(text({ x: 1.0, y: 3.7, w: 8.0, h: 1.0, lines: [c.subtitle], font: hand, size: 21, color: dust, align: "center" }, 12));
    return { background: board, items };
  }
  items.push(text({ x: 9.0, y: 5.0, w: 0.6, h: 0.3, lines: [String(c.index + 1)], font: hand, size: 12, color: dust, align: "right" }));
  if (c.layout === "statement") {
    items.push(text({ x: 1.0, y: 0.6, w: 8.0, h: 0.5, lines: [c.title], font: print, size: 17, color: colour, align: "center" }, 11));
    items.push(text({ x: 1.0, y: 1.25, w: 8.0, h: 3.4, lines: [statementOf(c)], font: hand, size: 34, color: chalk, align: "center", valign: "middle" }, 16));
    return { background: board, items };
  }
  items.push(text({ x: 0.8, y: 0.5, w: 8.4, h: 0.9, lines: [c.title], font: print, size: 30, color: chalk, valign: "bottom" }, 16));
  underline(0.8, 1.48, 2.1);
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.8, 8.4, 0.35).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push({ kind: "rect", x, y: 1.85, w, h: 3.0, outline: { color: dust, width: 1.5 }, radius: 0.08 });
      items.push(text({ x: x + 0.2, y: 2.05, w: w - 0.4, h: 1.2, lines: [parts.figure], font: print, size: 36, color: colour, valign: "bottom" }, 16, 1));
      items.push(text({ x: x + 0.2, y: 3.4, w: w - 0.4, h: 1.35, lines: [parts.label], font: hand, size: 17, color: chalk }, 11));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 1.8, h: 3.2, font: hand, size: 24, color: chalk, lineSpacing: 1.05, gap: 9, bullet: "•" }, 0.8, 8.4, 12));
  }
  return { background: board, items };
}

// ---- Notebook: ruled paper, a margin line, a highlighter -------------------------

function notebook(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const paper = mix(luminance(p.bg) > 0.5 ? p.bg : "FDFCF7", "FDFCF7", 0.6);
  const pen = readable(p.deep, paper, 4.5);
  const ink = readable(mix(p.ink, "1E2A44", 0.3), paper, 7);
  const { hand } = FONTS;
  const items: SceneItem[] = [];
  for (let y = 1.12; y < PAGE_H - 0.1; y += 0.38) items.push(rect(0, y, PAGE_W, 0.01, mix(p.accent, "8FB3D9", 0.5), { opacity: 0.45 }));
  items.push(rect(1.15, 0, 0.016, PAGE_H, mix(p.deep, "D04848", 0.55)));
  [1.0, 2.7, 4.4].forEach((y) => items.push(ellipse(0.38, y, 0.3, 0.3, mix(paper, "C9C5B8", 0.6))));
  const highlight = (x: number, y: number, words: string, size: number, maxW: number) =>
    items.push(rect(x - 0.05, y, Math.min(maxW, (words.length * size * 0.5) / 72 + 0.15), size / 72 * 0.55, p.accent, { opacity: 0.38, radius: 0.04 }));
  if (c.layout === "cover") {
    const title = text({ x: 1.5, y: 1.15, w: 7.8, h: 2.1, lines: [c.title], font: hand, size: 44, bold: true, color: pen, valign: "bottom" }, 22);
    highlight(1.5, 2.95, c.title.split("\n").pop() ?? "", title.size, 7.8);
    items.push(title);
    if (c.subtitle) items.push(text({ x: 1.5, y: 3.5, w: 7.8, h: 1.0, lines: [c.subtitle], font: hand, size: 21, color: ink }, 12));
    return { background: paper, items };
  }
  items.push(text({ x: 8.7, y: 5.15, w: 0.9, h: 0.3, lines: [String(c.index + 1)], font: hand, size: 12, color: ink, align: "right" }));
  if (c.layout === "statement") {
    items.push(text({ x: 1.5, y: 0.45, w: 7.8, h: 0.55, lines: [c.title], font: hand, size: 18, bold: true, color: pen }, 11));
    items.push(text({ x: 1.5, y: 1.2, w: 7.8, h: 3.7, lines: [statementOf(c)], font: hand, size: 34, color: ink, valign: "middle" }, 16));
    return { background: paper, items };
  }
  const title = text({ x: 1.5, y: 0.25, w: 7.8, h: 0.8, lines: [c.title], font: hand, size: 32, bold: true, color: pen, valign: "bottom" }, 16);
  if (textHeight(title) < 0.62) highlight(1.5, 0.72, c.title, title.size, 7.8);
  items.push(title);
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 1.5, 7.8, 0.35).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push({ kind: "ellipse", x: x - 0.05, y: 1.55, w: Math.min(w, 2.4), h: 1.25, outline: { color: pen, width: 1.75 } });
      items.push(text({ x, y: 1.6, w: Math.min(w, 2.4) - 0.1, h: 1.15, lines: [parts.figure], font: hand, size: 34, bold: true, color: pen, align: "center", valign: "middle" }, 14, 1));
      items.push(text({ x, y: 3.05, w, h: 1.9, lines: [parts.label], font: hand, size: 19, color: ink }, 11));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 1.3, h: 3.85, font: hand, size: 24, color: ink, lineSpacing: 1.0, gap: 6, bullet: "•" }, 1.5, 7.8, 12));
  }
  return { background: paper, items };
}

// ---- Blueprint: a technical drawing, white lines on blue -------------------------

function blueprint(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  let bg = mix(p.deep, "0E3A6E", 0.55);
  while (luminance(bg) > 0.08) bg = mix(bg, "06142A", 0.25);
  const line = "F4F8FF";
  const ink = mix(line, bg, 0.04);
  const soft = mix(ink, bg, 0.3);
  const accent = readable(mix(p.accent, "FFFFFF", 0.4), bg, 4.5);
  const { condensed, ui, mono, light } = FONTS;
  const items: SceneItem[] = [];
  for (let x = 1; x < PAGE_W; x += 1) items.push(rect(x, 0, 0.008, PAGE_H, line, { opacity: 0.12 }));
  for (let y = 1; y < PAGE_H; y += 1) items.push(rect(0, y, PAGE_W, 0.008, line, { opacity: 0.12 }));
  const dimension = (x: number, y: number, w: number) => {
    items.push(rect(x, y, w, 0.012, accent));
    items.push(rect(x, y - 0.09, 0.012, 0.19, accent), rect(x + w - 0.012, y - 0.09, 0.012, 0.19, accent));
  };
  const titleBlock = () => {
    items.push({ kind: "rect", x: 7.1, y: 4.8, w: 2.5, h: 0.5, outline: { color: soft, width: 0.75 } });
    items.push(text({ x: 7.2, y: 4.85, w: 2.3, h: 0.4, lines: [`${pad(c.index + 1)} / ${pad(c.total)}`], font: mono, size: 11, color: soft, align: "right", valign: "middle" }));
  };
  if (c.layout === "cover") {
    items.push(text({ x: 0.8, y: 1.05, w: 8.4, h: 2.3, lines: [c.title.toLocaleUpperCase()], font: condensed, size: 48, color: ink, spacing: 2, valign: "bottom" }, 24));
    dimension(0.8, 3.55, 6.0);
    if (c.subtitle) items.push(text({ x: 0.8, y: 3.8, w: 8.4, h: 0.8, lines: [c.subtitle], font: mono, size: 15, color: accent }, 10));
    titleBlock();
    return { background: bg, items };
  }
  titleBlock();
  if (c.layout === "statement") {
    items.push({ kind: "rect", x: 0.9, y: 0.9, w: 8.2, h: 3.55, outline: { color: accent, width: 1 } });
    items.push(text({ x: 1.1, y: 0.62, w: 7.8, h: 0.25, lines: [c.title.toLocaleUpperCase()], font: mono, size: 11, color: accent, valign: "bottom" }, 9));
    items.push(text({ x: 1.3, y: 1.2, w: 7.4, h: 2.95, lines: [statementOf(c)], font: light, size: 30, color: ink, align: "center", valign: "middle" }, 16));
    return { background: bg, items };
  }
  items.push(text({ x: 0.7, y: 0.45, w: 8.6, h: 0.85, lines: [c.title.toLocaleUpperCase()], font: condensed, size: 32, color: ink, spacing: 1.5, valign: "bottom" }, 16));
  dimension(0.7, 1.45, 3.2);
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.7, 8.6, 0.3).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      items.push({ kind: "rect", x, y: 1.8, w, h: 2.8, outline: { color: accent, width: 1 } });
      items.push(text({ x: x + 0.2, y: 2.0, w: w - 0.4, h: 1.15, lines: [parts.figure], font: mono, size: 34, bold: true, color: accent, valign: "bottom" }, 16, 1));
      items.push(text({ x: x + 0.2, y: 3.3, w: w - 0.4, h: 1.2, lines: [parts.label], font: ui, size: 14, color: ink }, 9));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 1.75, h: 2.9, font: ui, size: 21, color: ink, lineSpacing: 1.1, gap: 9, bullet: "+" }, 0.7, 8.6, 11));
  }
  return { background: bg, items };
}

// ---- Comic: black outlines, offset shadows, a speech bubble ----------------------

function comic(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const black = "141414";
  const bg = readable(mix(p.accent, "FFFFFF", 0.3), black, 7);
  const card = readable(p.accent, black, 7);
  const paperWhite = "FFFDF7";
  const { impact, sans } = FONTS;
  const items: SceneItem[] = [];
  const panel = (x: number, y: number, w: number, h: number, fill: string, more: Partial<SceneShape> = {}) => {
    items.push(rect(x + 0.09, y + 0.09, w, h, black, more));
    items.push(rect(x, y, w, h, fill, { outline: { color: black, width: 2.5 }, ...more }));
  };
  const badge = () => {
    items.push(ellipse(9.1, 4.92, 0.5, 0.5, black));
    items.push({ ...ellipse(9.05, 4.87, 0.5, 0.5, p.accent), outline: { color: black, width: 2 } });
    items.push(text({ x: 9.05, y: 4.87, w: 0.5, h: 0.5, lines: [String(c.index + 1)], font: impact, size: 14, color: inkOn(p.accent, p), align: "center", valign: "middle" }));
  };
  if (c.layout === "cover") {
    panel(0.7, 0.75, 8.4, 2.9, paperWhite, { rotate: -2 });
    items.push(text({ x: 1.0, y: 0.95, w: 7.8, h: 2.5, lines: [c.title.toLocaleUpperCase()], font: impact, size: 56, color: black, align: "center", valign: "middle", rotate: -2, lineSpacing: 0.95 }, 26));
    if (c.subtitle) {
      panel(1.6, 3.95, 6.6, 0.85, p.deep, { rotate: 1 });
      items.push(text({ x: 1.8, y: 4.0, w: 6.2, h: 0.75, lines: [c.subtitle], font: sans, size: 17, bold: true, color: inkOn(p.deep, p), align: "center", valign: "middle", rotate: 1 }, 10));
    }
    return { background: bg, items };
  }
  if (c.layout === "statement") {
    items.push(ellipse(1.9, 4.2, 0.62, 0.62, black), ellipse(1.35, 4.85, 0.36, 0.36, black));
    items.push({ ...ellipse(1.84, 4.14, 0.62, 0.62, paperWhite), outline: { color: black, width: 2.5 } });
    items.push({ ...ellipse(1.3, 4.79, 0.36, 0.36, paperWhite), outline: { color: black, width: 2.5 } });
    panel(0.8, 0.7, 8.4, 3.45, paperWhite, { radius: 0.45 });
    items.push(text({ x: 1.0, y: 0.25, w: 6, h: 0.38, lines: [c.title.toLocaleUpperCase()], font: impact, size: 16, color: black, spacing: 1 }, 11));
    items.push(text({ x: 1.25, y: 1.0, w: 7.5, h: 2.85, lines: [statementOf(c)], font: sans, size: 30, bold: true, color: black, align: "center", valign: "middle" }, 15));
    badge();
    return { background: bg, items };
  }
  const caption = c.layout === "closing" ? p.accent : p.deep;
  panel(0.5, 0.35, 6.6, 0.95, caption, { rotate: -1 });
  items.push(text({ x: 0.7, y: 0.4, w: 6.2, h: 0.85, lines: [c.title.toLocaleUpperCase()], font: impact, size: 30, color: inkOn(caption, p), valign: "middle", rotate: -1 }, 16));
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.5, 8.9, 0.3).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      const fill = at % 2 ? card : paperWhite;
      panel(x, 1.65, w, 3.2, fill);
      items.push(text({ x: x + 0.2, y: 1.85, w: w - 0.4, h: 1.35, lines: [parts.figure], font: impact, size: 48, color: black, valign: "bottom" }, 20, 1));
      items.push(text({ x: x + 0.2, y: 3.35, w: w - 0.4, h: 1.35, lines: [parts.label], font: sans, size: 15, bold: true, color: black }, 10));
    });
  } else {
    panel(0.5, 1.6, 8.9, 3.35, paperWhite);
    items.push(...bulletBoxes(c, { y: 1.85, h: 2.9, font: sans, size: 22, bold: true, color: black, lineSpacing: 1.05, gap: 9, bullet: "★" }, 0.85, 8.2, 11));
  }
  badge();
  return { background: bg, items };
}

// ---- Sticky notes: notes pinned to a board, a little crooked ---------------------

function sticky(c: Content, theme: DeckTheme): SlideScene {
  const p = palette(theme);
  const board = mix("C8A27A", p.accent, 0.12);
  const ink = "2A2620";
  const notes = [mix("FFE97A", p.accent, 0.15), mix(p.accent, "FFFFFF", 0.45), mix("FFC2D4", p.accent, 0.2), mix("BDEBC7", p.accent, 0.2), mix(p.deep, "FFFFFF", 0.62)];
  const tilt = [-2.2, 1.6, -1.2, 2.4, -1.8, 1.1];
  const { hand, print } = FONTS;
  const items: SceneItem[] = [];
  items.push(ellipse(-1.0, -0.8, 3.2, 2.0, "FFFFFF", 0.08), ellipse(6.8, 3.9, 4.0, 2.4, "000000", 0.05));
  const note = (x: number, y: number, w: number, h: number, at: number, lines: string[], size: number, font: string = hand, more: Partial<SceneText> = {}) => {
    const rotate = tilt[at % tilt.length];
    items.push(rect(x + 0.06, y + 0.08, w, h, "000000", { opacity: 0.18, rotate }));
    items.push(rect(x, y, w, h, notes[at % notes.length], { rotate }));
    items.push(ellipse(x + w / 2 - 0.09, y + 0.08, 0.18, 0.18, p.deep));
    items.push(text({ x: x + 0.22, y: y + 0.32, w: w - 0.44, h: h - 0.5, lines, font, size, color: ink, valign: "middle", align: "center", rotate, ...more }, 10));
  };
  if (c.layout === "cover") {
    note(1.7, 0.6, 6.6, 3.6, 0, [c.title], 38, print);
    if (c.subtitle) {
      items.push(rect(2.6, 4.45, 4.8, 0.7, "FFFDF7", { rotate: 1 }));
      items.push(text({ x: 2.75, y: 4.5, w: 4.5, h: 0.6, lines: [c.subtitle], font: hand, size: 17, color: ink, align: "center", valign: "middle", rotate: 1 }, 10));
    }
    return { background: board, items };
  }
  items.push(ellipse(9.1, 0.42, 0.46, 0.46, "FFFDF7"));
  items.push(text({ x: 9.1, y: 0.42, w: 0.46, h: 0.46, lines: [String(c.index + 1)], font: hand, size: 13, bold: true, color: ink, align: "center", valign: "middle" }));
  if (c.layout === "statement") {
    items.push(rect(0.7, 0.3, 4.5, 0.55, "FFFDF7", { rotate: -1.5 }));
    items.push(text({ x: 0.85, y: 0.33, w: 4.2, h: 0.5, lines: [c.title], font: hand, size: 17, bold: true, color: ink, valign: "middle", rotate: -1.5 }, 10));
    note(1.6, 1.05, 6.8, 3.9, 1, [statementOf(c)], 30, hand, { bold: true });
    return { background: board, items };
  }
  // The title on a strip of paper; each point on its own note.
  items.push(rect(0.6, 0.3, 6.8, 0.85, "FFFDF7", { rotate: -1 }));
  items.push(text({ x: 0.8, y: 0.35, w: 6.4, h: 0.75, lines: [c.title], font: print, size: 26, color: ink, valign: "middle", rotate: -1 }, 14));
  if (c.layout === "figures") {
    columnsOf(c.bullets.length, 0.7, 8.6, 0.45).forEach(({ x, w }, at) => {
      const parts = figureParts(c.bullets[at]);
      const rotate = tilt[at % tilt.length];
      items.push(rect(x + 0.06, 1.68, w, 3.2, "000000", { opacity: 0.18, rotate }));
      items.push(rect(x, 1.6, w, 3.2, notes[at % notes.length], { rotate }));
      items.push(ellipse(x + w / 2 - 0.09, 1.68, 0.18, 0.18, p.deep));
      items.push(text({ x: x + 0.2, y: 2.0, w: w - 0.4, h: 1.2, lines: [parts.figure], font: print, size: 34, color: ink, align: "center", valign: "bottom", rotate }, 14, 1));
      items.push(text({ x: x + 0.2, y: 3.35, w: w - 0.4, h: 1.3, lines: [parts.label], font: hand, size: 16, color: ink, align: "center", rotate }, 10));
    });
    return { background: board, items };
  }
  const points = c.bullets;
  if (points.length > 6) {
    note(0.8, 1.45, 8.4, 3.8, 1, points, 22, hand, { bullet: "•", align: "left", valign: "top" });
    return { background: board, items };
  }
  const perRow = points.length <= 3 ? points.length : points.length === 4 ? 2 : 3;
  const rows = Math.ceil(points.length / perRow);
  const rowH = (5.25 - 1.5 - 0.3 * (rows - 1)) / rows;
  points.forEach((point, at) => {
    const row = Math.floor(at / perRow);
    const inRow = Math.min(perRow, points.length - row * perRow);
    const spot = columnsOf(inRow, 0.7 + (perRow - inRow) * 1.45, 8.6 - (perRow - inRow) * 2.9, 0.45)[at - row * perRow];
    note(spot.x, 1.5 + row * (rowH + 0.3), spot.w, rowH, at + 1, [point], rows > 1 ? 21 : 24);
  });
  return { background: board, items };
}

export const MORE_STYLES: StyleBuilder[] = [
  { id: "minimal", name: "Minimal", mood: "Clean", build: minimal },
  { id: "split", name: "Split", mood: "Clean", build: split },
  { id: "elegant", name: "Elegant", mood: "Clean", build: elegant },
  { id: "newspaper", name: "Newspaper", mood: "Bold", build: newspaper },
  { id: "retro", name: "Retro", mood: "Bold", build: retro },
  { id: "comic", name: "Comic", mood: "Fun", build: comic },
  { id: "sticky", name: "Sticky notes", mood: "Fun", build: sticky },
  { id: "notebook", name: "Notebook", mood: "School", build: notebook },
  { id: "chalkboard", name: "Chalkboard", mood: "School", build: chalkboard },
  { id: "blueprint", name: "Blueprint", mood: "Dark", build: blueprint },
];

