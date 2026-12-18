// One slide, drawn once: every box, shape and line of text in inches on a
// 10 x 5.625 page. The chat preview and the saved PowerPoint both draw this
// same list, so what someone sees is what they save, in every style. A style
// is fonts and shapes; the colours come from the deck theme, so each style
// works with every colour (Hector, 2026-10-20: "all of them, a big collection,
// not too big"). Decided in code: no prompt words, the same for every engine.

import { cleanSlideTitle, slideLayout, splitFigure, type DeckSlide, type DeckTheme } from "./deckThemes";
import {
  FONTS,
  PAGE_H,
  PAGE_W,
  bulletBoxes,
  darkPalette,
  ellipse,
  inkOn,
  luminance,
  mix,
  pad,
  palette,
  plain,
  readable,
  rect,
  text,
  textHeight,
  type Content,
  type Palette,
  type SceneItem,
  type SlideScene,
} from "./sceneKit";
import { MORE_STYLES, type StyleBuilder, type StyleMood } from "./moreSlideStyles";

export { CSS_FONTS, PAGE_H, PAGE_W, contrast, mix } from "./sceneKit";
export type { SceneItem, SceneShape, SceneText, SlideScene } from "./sceneKit";

export type DeckStyleId = string;
export type DeckStyle = StyleBuilder;

/** Every style, grouped by mood in the picker so choosing is quick. */
export const DECK_STYLES: DeckStyle[] = [
  { id: "classic", name: "Classic", mood: "Clean", build: (c, theme) => classic(c, palette(theme)) },
  { id: "editorial", name: "Editorial", mood: "Clean", build: (c, theme) => editorial(c, palette(theme)) },
  { id: "bold", name: "Bold", mood: "Bold", build: (c, theme) => bold(c, palette(theme)) },
  { id: "playful", name: "Playful", mood: "Fun", build: (c, theme) => playful(c, palette(theme)) },
  { id: "tech", name: "Tech", mood: "Dark", build: (c, theme) => tech(c, darkPalette(theme)) },
  ...MORE_STYLES,
];

export const STYLE_MOODS: StyleMood[] = ["Clean", "Bold", "Fun", "School", "Dark"];

export function deckStyle(id: string | null | undefined): DeckStyle {
  return DECK_STYLES.find((style) => style.id === id) ?? DECK_STYLES[0];
}

function classic(c: Content, p: Palette): SlideScene {
  const { serif, sans } = FONTS;
  const items: SceneItem[] = [];
  const dark = c.layout === "cover" || c.layout === "closing";
  const heading = () => text({ x: 0.7, y: 0.45, w: 8.6, h: 0.8, lines: [c.title], font: serif, size: 26, color: p.ink, valign: "bottom" }, 18);
  if (c.layout === "cover") {
    items.push(text({ x: 0.7, y: 0.9, w: 8.6, h: 1.6, lines: [c.title], font: serif, size: 38, color: p.coverInk, valign: "bottom" }, 24));
    items.push(rect(0.7, 2.7, 1.1, 0.07, p.accent));
    if (c.subtitle) items.push(text({ x: 0.7, y: 2.95, w: 8.6, h: 0.9, lines: [c.subtitle], font: sans, size: 18, color: p.coverSoft }, 12));
    return { background: p.coverBg, items };
  }
  if (c.layout === "closing") {
    items.push(text({ x: 0.7, y: 0.6, w: 8.6, h: 0.9, lines: [c.title], font: serif, size: 30, color: p.coverInk, valign: "bottom" }, 20));
    items.push(rect(0.7, 1.65, 1.1, 0.07, p.accent));
    items.push(...bulletBoxes(c, { y: 1.9, h: 3.2, font: sans, size: 21, color: p.coverSoft, lineSpacing: 1.15, gap: 8, bullet: "•" }, 0.7, 8.6, 11));
  } else if (c.layout === "statement") {
    items.push(rect(0, 0, 0.18, PAGE_H, p.accent));
    items.push(text({ x: 0.7, y: 0.5, w: 8.6, h: 0.6, lines: [c.title], font: sans, size: 15, bold: true, color: p.deep }, 11));
    items.push(text({ x: 0.7, y: 1.3, w: 8.4, h: 3.4, lines: [c.bullets[0] ?? c.subtitle], font: serif, size: 30, color: p.ink, valign: "middle" }, 16));
  } else if (c.layout === "figures") {
    items.push(heading());
    const gap = 0.25;
    const width = (8.6 - gap * (c.bullets.length - 1)) / c.bullets.length;
    c.bullets.forEach((bullet, at) => {
      const parts = splitFigure(bullet) ?? { figure: "", label: bullet };
      const x = 0.7 + at * (width + gap);
      items.push(rect(x, 1.6, width, 3.2, p.accent, { opacity: 0.22, radius: 0.08 }));
      items.push(text({ x: x + 0.2, y: 1.8, w: width - 0.4, h: 1.1, lines: [parts.figure], font: serif, size: 34, bold: true, color: p.deep, valign: "bottom" }, 20, 1));
      items.push(text({ x: x + 0.2, y: 3.0, w: width - 0.4, h: 1.6, lines: [parts.label], font: sans, size: 13, color: p.soft }, 9));
    });
  } else {
    items.push(heading());
    items.push(rect(0.7, 1.32, 0.9, 0.06, p.accent));
    items.push(...bulletBoxes(c, { y: 1.6, h: 3.5, font: sans, size: 22, color: p.ink, lineSpacing: 1.1, gap: 8, bullet: "•" }, 0.7, 8.6, 11));
  }
  items.push(text({ x: 9.0, y: 5.15, w: 0.6, h: 0.3, lines: [String(c.index + 1)], font: sans, size: 9, align: "right", color: dark ? p.coverSoft : p.soft }));
  return { background: dark ? p.coverBg : p.bg, items };
}

function bold(c: Content, p: Palette): SlideScene {
  const { black, sans } = FONTS;
  const items: SceneItem[] = [];
  const upper = (s: string) => s.toLocaleUpperCase();
  if (c.layout === "cover") {
    items.push(rect(0, PAGE_H - 0.9, PAGE_W, 0.9, p.accent));
    items.push(rect(8.9, 0.55, 0.45, 0.45, p.accent));
    items.push(text({ x: 0.65, y: 0.5, w: 8.0, h: 3.0, lines: [upper(c.title)], font: black, size: 46, color: p.coverInk, valign: "bottom", lineSpacing: 0.9 }, 24));
    if (c.subtitle) items.push(text({ x: 0.65, y: 3.65, w: 8.6, h: 0.9, lines: [c.subtitle], font: sans, size: 18, bold: true, color: p.coverSoft }, 12));
    return { background: p.coverBg, items };
  }
  if (c.layout === "statement") {
    const ink = inkOn(p.accent, p);
    items.push(text({ x: 0.7, y: 0.55, w: 8.6, h: 0.45, lines: [upper(c.title)], font: black, size: 13, color: ink, spacing: 1.5 }, 10));
    items.push(rect(0.7, 1.1, 1.4, 0.12, ink));
    items.push(text({ x: 0.7, y: 1.45, w: 8.6, h: 3.5, lines: [c.bullets[0] ?? c.subtitle], font: sans, size: 34, bold: true, color: ink, valign: "middle", lineSpacing: 0.95 }, 18));
    return { background: p.accent, items };
  }
  const closing = c.layout === "closing";
  const band = closing ? p.accent : p.deep;
  const bandInk = inkOn(band, p);
  items.push(rect(0, 0, PAGE_W, 1.4, band));
  items.push(text({ x: 0.7, y: 0.2, w: 8.0, h: 1.0, lines: [upper(c.title)], font: black, size: 26, color: bandInk, valign: "middle", lineSpacing: 0.9 }, 15));
  const bg = closing ? p.coverBg : p.bg;
  const ink = closing ? p.coverInk : p.ink;
  if (c.layout === "figures") {
    const gap = 0.2;
    const width = (8.6 - gap * (c.bullets.length - 1)) / c.bullets.length;
    c.bullets.forEach((bullet, at) => {
      const parts = splitFigure(bullet) ?? { figure: "", label: bullet };
      const x = 0.7 + at * (width + gap);
      const fill = at % 2 === 0 ? p.accent : p.deep;
      const on = inkOn(fill, p);
      items.push(rect(x, 1.85, width, 3.0, fill));
      items.push(text({ x: x + 0.25, y: 2.1, w: width - 0.5, h: 1.25, lines: [parts.figure], font: black, size: 40, color: on, valign: "bottom" }, 18, 1));
      items.push(rect(x + 0.25, 3.5, 0.5, 0.06, on));
      items.push(text({ x: x + 0.25, y: 3.7, w: width - 0.5, h: 1.0, lines: [parts.label], font: sans, size: 15, bold: true, color: on }, 9));
    });
  } else {
    items.push(...bulletBoxes(c, { y: 1.85, h: 3.25, font: sans, size: 23, color: ink, bold: true, lineSpacing: 1.05, gap: 10, bullet: "■" }, 0.7, 8.4, 11));
  }
  const tag = closing ? p.deep : p.accent;
  items.push(rect(PAGE_W - 0.75, PAGE_H - 0.55, 0.75, 0.55, tag));
  items.push(text({ x: PAGE_W - 0.75, y: PAGE_H - 0.55, w: 0.75, h: 0.55, lines: [String(c.index + 1)], font: black, size: 12, color: inkOn(tag, p), align: "center", valign: "middle" }));
  return { background: bg, items };
}

function editorial(c: Content, p: Palette): SlideScene {
  const { book, serif, sans } = FONTS;
  const items: SceneItem[] = [];
  const hair = (y: number, x = 0.7, w = 8.6) => rect(x, y, w, 0.012, p.ink, { opacity: 0.55 });
  const label = (s: string, x: number, y: number, w: number, align: "left" | "right" = "left", color = p.soft) =>
    text({ x, y, w, h: 0.25, lines: [s.toLocaleUpperCase()], font: sans, size: 9, color, spacing: 2, align, valign: "bottom" });
  if (c.layout === "cover") {
    items.push(hair(0.75), hair(PAGE_H - 0.7));
    items.push(text({ x: 0.7, y: 1.0, w: 8.2, h: 2.75, lines: [c.title], font: book, size: 48, color: p.ink, valign: "bottom", lineSpacing: 0.95 }, 26));
    items.push(rect(0.7, 3.95, 0.7, 0.035, p.accent));
    if (c.subtitle) items.push(text({ x: 0.7, y: 4.12, w: 7.6, h: 0.7, lines: [c.subtitle], font: serif, size: 16, italic: true, color: p.soft }, 11));
    return { background: p.bg, items };
  }
  items.push(hair(0.6));
  items.push(label(pad(c.index + 1), 7.3, 0.3, 2, "right", p.deep));
  if (c.layout === "statement") {
    items.push(text({ x: 0.55, y: 0.75, w: 1.2, h: 1.3, lines: ["“"], font: book, size: 110, color: readable(p.accent, p.bg), valign: "top", lineSpacing: 0.8 }));
    items.push(text({ x: 1.3, y: 1.15, w: 7.6, h: 3.1, lines: [c.bullets[0] ?? c.subtitle], font: book, size: 30, italic: true, color: p.ink, valign: "middle", lineSpacing: 1.05 }, 16));
    items.push(rect(1.3, 4.45, 0.45, 0.025, p.accent));
    items.push(label(c.title, 1.3, 4.55, 7.6, "left", p.deep));
    return { background: p.bg, items };
  }
  items.push(text({ x: 0.7, y: 0.72, w: 8.6, h: 1.0, lines: [c.title], font: book, size: c.layout === "closing" ? 34 : 30, color: p.ink, valign: "bottom", lineSpacing: 0.95 }, 18));
  if (c.layout === "figures") {
    const n = c.bullets.length;
    const width = 8.6 / n;
    c.bullets.forEach((bullet, at) => {
      const parts = splitFigure(bullet) ?? { figure: "", label: bullet };
      const x = 0.7 + at * width;
      if (at > 0) items.push(rect(x, 2.1, 0.01, 2.2, p.ink, { opacity: 0.35 }));
      const inset = at > 0 ? 0.3 : 0;
      items.push(text({ x: x + inset, y: 2.0, w: width - inset - 0.2, h: 1.25, lines: [parts.figure], font: book, size: 46, color: p.deep, valign: "bottom" }, 22, 1));
      items.push(text({ x: x + inset, y: 3.4, w: width - inset - 0.2, h: 1.5, lines: [parts.label], font: serif, size: 13, color: p.soft }, 9));
    });
  } else {
    items.push(rect(0.7, 1.9, 0.45, 0.025, p.accent));
    const boxes = bulletBoxes(c, { y: 2.15, h: 2.95, font: serif, size: 20, color: p.ink, lineSpacing: 1.15, gap: 8, bullet: "—" }, 0.7, 8.6, 10);
    if (boxes.length === 2) items.push(rect(0.7 + (8.6 - 0.35) / 2 + 0.17, 2.2, 0.01, 2.8, p.ink, { opacity: 0.3 }));
    items.push(...boxes);
  }
  return { background: p.bg, items };
}

function playful(c: Content, p: Palette): SlideScene {
  const { round } = FONTS;
  const items: SceneItem[] = [];
  const tint = mix(p.accent, p.bg, 0.8);
  const card = luminance(p.bg) > 0.5 ? mix(p.bg, "FFFFFF", 0.7) : mix(p.bg, "FFFFFF", 0.06);
  const pageDot = () => {
    items.push(ellipse(9.1, 4.9, 0.48, 0.48, p.deep));
    items.push(text({ x: 9.1, y: 4.9, w: 0.48, h: 0.48, lines: [String(c.index + 1)], font: round, size: 11, bold: true, color: inkOn(p.deep, p), align: "center", valign: "middle" }));
  };
  if (c.layout === "cover" || c.layout === "closing") {
    const bg = mix(p.accent, p.bg, 0.45);
    const ink = inkOn(bg, p);
    items.push(ellipse(6.3, 0.55, 4.6, 4.6, p.accent, 0.85));
    items.push(ellipse(5.7, 3.7, 1.5, 1.5, p.deep, 0.35));
    items.push(ellipse(-0.6, -0.7, 1.8, 1.8, card, 0.6));
    if (c.layout === "cover") {
      items.push(text({ x: 0.7, y: 0.9, w: 6.3, h: 2.6, lines: [c.title], font: round, size: 42, bold: true, color: ink, valign: "bottom", lineSpacing: 0.95 }, 22));
      items.push(rect(0.7, 3.7, 1.0, 0.14, p.deep, { radius: 0.07 }));
      if (c.subtitle) items.push(text({ x: 0.7, y: 4.0, w: 6.0, h: 0.9, lines: [c.subtitle], font: round, size: 17, color: ink }, 11));
      return { background: bg, items };
    }
    items.push(rect(0.5, 0.45, 6.6, 4.7, card, { radius: 0.3 }));
    items.push(text({ x: 0.9, y: 0.7, w: 5.9, h: 0.9, lines: [c.title], font: round, size: 30, bold: true, color: p.ink, valign: "bottom" }, 16));
    items.push(rect(0.9, 1.72, 0.8, 0.11, p.accent, { radius: 0.055 }));
    items.push(...bulletBoxes({ ...c, layout: "bullets" }, { y: 2.0, h: 2.9, font: round, size: 20, color: p.ink, lineSpacing: 1.1, gap: 8, bullet: "●" }, 0.9, 5.9, 10));
    pageDot();
    return { background: bg, items };
  }
  items.push(ellipse(8.2, -0.9, 2.6, 2.6, p.accent, 0.75));
  items.push(ellipse(-0.7, 4.2, 1.9, 1.9, p.deep, 0.25));
  if (c.layout === "statement") {
    items.push(text({ x: 1.0, y: 0.35, w: 7.0, h: 0.45, lines: [c.title.toLocaleUpperCase()], font: round, size: 13, bold: true, color: p.deep, spacing: 1 }, 10));
    items.push(rect(0.9, 0.9, 8.0, 3.55, card, { radius: 0.4 }));
    items.push(ellipse(1.55, 4.35, 0.48, 0.48, card));
    items.push(ellipse(1.15, 4.9, 0.26, 0.26, card));
    items.push(text({ x: 1.35, y: 1.15, w: 7.1, h: 3.05, lines: [c.bullets[0] ?? c.subtitle], font: round, size: 28, bold: true, color: p.ink, align: "center", valign: "middle" }, 15));
    pageDot();
    return { background: tint, items };
  }
  if (c.layout === "figures") {
    items.push(text({ x: 0.7, y: 0.35, w: 7.4, h: 0.95, lines: [c.title], font: round, size: 28, bold: true, color: p.ink, valign: "bottom" }, 16));
    const gap = 0.25;
    const width = (8.6 - gap * (c.bullets.length - 1)) / c.bullets.length;
    c.bullets.forEach((bullet, at) => {
      const parts = splitFigure(bullet) ?? { figure: "", label: bullet };
      const x = 0.7 + at * (width + gap);
      items.push(rect(x, 1.6, width, 3.15, card, { radius: 0.25 }));
      items.push(ellipse(x + 0.25, 1.85, 0.32, 0.32, at % 2 ? p.deep : p.accent));
      items.push(text({ x: x + 0.25, y: 2.25, w: width - 0.5, h: 1.05, lines: [parts.figure], font: round, size: 34, bold: true, color: p.deep, valign: "bottom" }, 18, 1));
      items.push(text({ x: x + 0.25, y: 3.4, w: width - 0.5, h: 1.25, lines: [parts.label], font: round, size: 13, color: p.soft }, 9));
    });
    pageDot();
    return { background: tint, items };
  }
  items.push(rect(0.45, 0.4, 8.6, 4.85, card, { radius: 0.3 }));
  items.push(text({ x: 0.85, y: 0.55, w: 7.8, h: 0.9, lines: [c.title], font: round, size: 27, bold: true, color: p.ink, valign: "bottom" }, 16));
  items.push(rect(0.85, 1.55, 0.8, 0.11, p.accent, { radius: 0.055 }));
  items.push(...bulletBoxes(c, { y: 1.85, h: 3.2, font: round, size: 21, color: p.ink, lineSpacing: 1.1, gap: 8, bullet: "●" }, 0.85, 7.8, 10));
  pageDot();
  return { background: tint, items };
}

function tech(c: Content, p: Palette): SlideScene {
  const { display, ui, mono } = FONTS;
  const items: SceneItem[] = [];
  const corner = (x: number, y: number, flipX: boolean, flipY: boolean) => {
    const s = 0.32;
    const t = 0.03;
    items.push(rect(flipX ? x - s : x, flipY ? y - t : y, s, t, p.accent));
    items.push(rect(flipX ? x - t : x, flipY ? y - s : y, t, s, p.accent));
  };
  const mono9 = (s: string, x: number, y: number, w: number, align: "left" | "right" = "left", color = p.soft) =>
    text({ x, y, w, h: 0.25, lines: [s], font: mono, size: 10, color, align, valign: "bottom" });
  if (c.layout === "cover") {
    corner(0.5, 0.45, false, false);
    corner(PAGE_W - 0.5, PAGE_H - 0.45, true, true);
    items.push(mono9("> _", 0.9, 0.95, 3, "left", p.accent));
    items.push(text({ x: 0.9, y: 1.25, w: 8.2, h: 2.3, lines: [c.title], font: display, size: 42, bold: true, color: p.ink, valign: "bottom", lineSpacing: 0.95 }, 22));
    items.push(rect(0.9, 3.72, 0.55, 0.06, p.accent));
    if (c.subtitle) items.push(text({ x: 0.9, y: 3.92, w: 8.2, h: 0.8, lines: [c.subtitle], font: mono, size: 15, color: p.accent }, 10));
    return { background: p.bg, items };
  }
  items.push(rect(0.6, 0.55, 8.8, 0.01, p.soft, { opacity: 0.5 }));
  items.push(rect(0.6, PAGE_H - 0.5, 8.8, 0.01, p.soft, { opacity: 0.5 }));
  items.push(mono9(`// ${pad(c.index + 1)}`, 0.6, 0.27, 3, "left", p.accent));
  items.push(mono9(`${pad(c.index + 1)}/${pad(c.total)}`, 6.4, 0.27, 3, "right"));
  if (c.layout === "statement") {
    items.push(rect(0.6, 1.2, 0.05, 3.3, p.accent));
    items.push(mono9(c.title, 0.95, 1.05, 8, "left", p.soft));
    items.push(text({ x: 0.95, y: 1.45, w: 8.2, h: 3.0, lines: [c.bullets[0] ?? c.subtitle], font: display, size: 30, color: p.ink, valign: "middle" }, 16));
    return { background: p.bg, items };
  }
  items.push(text({ x: 0.6, y: 0.7, w: 8.8, h: 0.85, lines: [c.title], font: display, size: c.layout === "closing" ? 32 : 27, bold: true, color: p.ink, valign: "bottom" }, 16));
  if (c.layout === "figures") {
    const gap = 0.22;
    const width = (8.8 - gap * (c.bullets.length - 1)) / c.bullets.length;
    c.bullets.forEach((bullet, at) => {
      const parts = splitFigure(bullet) ?? { figure: "", label: bullet };
      const x = 0.6 + at * (width + gap);
      items.push(rect(x, 1.8, width, 3.05, p.accent, { opacity: 0.07, outline: { color: p.accent, width: 1 } }));
      items.push(mono9(`[${pad(at + 1)}]`, x + 0.2, 1.9, width - 0.4, "left", p.accent));
      items.push(text({ x: x + 0.2, y: 2.25, w: width - 0.4, h: 1.0, lines: [parts.figure], font: mono, size: 32, bold: true, color: p.accent, valign: "bottom" }, 16, 1));
      items.push(text({ x: x + 0.2, y: 3.4, w: width - 0.4, h: 1.35, lines: [parts.label], font: ui, size: 12, color: p.soft }, 9));
    });
  } else {
    const boxes = bulletBoxes(c, { y: 1.8, h: 3.15, font: ui, size: 21, color: p.ink, lineSpacing: 1.1, gap: 9, bullet: "›" }, 0.9, 8.5, 10);
    items.push(rect(0.6, 1.8, 0.03, Math.min(3.15, Math.max(...boxes.map((box) => textHeight(box))) + 0.1), p.accent));
    items.push(...boxes);
  }
  return { background: p.bg, items };
}

/** Everything one slide shows, in the chosen style and colours. */
export function slideScene(slide: DeckSlide, index: number, total: number, theme: DeckTheme, styleId: DeckStyleId): SlideScene {
  const bullets = (slide.bullets ?? []).map(plain).filter(Boolean);
  const subtitle = plain(slide.subtitle ?? "");
  let layout = slideLayout(slide, index, total);
  // Only a title ("Fin", "Questions?"): shown like the cover, not as an empty
  // slide. A closing slide with a subtitle and no points keeps the subtitle.
  if (!bullets.length && !subtitle) layout = "cover";
  if (layout === "closing" && !bullets.length) bullets.push(subtitle);
  const content: Content = { title: plain(cleanSlideTitle(slide.title)), subtitle, bullets, layout, index, total };
  return deckStyle(styleId).build(content, theme);
}

const STYLE_KEY = "gc-deck-style";

/** The style last picked, remembered on this computer only. */
export function savedDeckStyleId(): DeckStyleId {
  try {
    return deckStyle(localStorage.getItem(STYLE_KEY)).id;
  } catch {
    return DECK_STYLES[0].id;
  }
}

export function saveDeckStyleId(id: DeckStyleId) {
  try {
    localStorage.setItem(STYLE_KEY, id);
  } catch {
    // Private window or blocked storage: the pick lasts until the app closes.
  }
}
