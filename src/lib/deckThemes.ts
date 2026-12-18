// Slide decks: the engine writes titles and bullets, and everything about the
// look is decided here, in code — the theme and, slide by slide, the layout.
// It costs no prompt words and no engine time, works the same for every
// engine, and the chat preview and the saved PowerPoint read the same choices,
// so what someone sees is what they save.

export interface DeckSlide {
  title: string;
  subtitle?: string;
  bullets?: string[];
}

export type DeckThemeId = "sage" | "tangerine" | "wisteria" | "jasmine" | "night" | "paper";

/** Colours as six-digit hex without "#", the form PowerPoint files take. */
export interface DeckTheme {
  id: DeckThemeId;
  name: string;
  background: string;
  ink: string;
  soft: string;
  accent: string;
  accentDeep: string;
  coverBackground: string;
  coverInk: string;
  coverSoft: string;
}

export const DECK_THEMES: DeckTheme[] = [
  {
    id: "sage",
    name: "Sage",
    background: "F6F4EC",
    ink: "1F2A17",
    soft: "4E5A45",
    accent: "8EA674",
    accentDeep: "4E5F3A",
    coverBackground: "4E5F3A",
    coverInk: "F6F4EC",
    coverSoft: "D5DEC7",
  },
  {
    id: "tangerine",
    name: "Tangerine",
    background: "FFF7F1",
    ink: "2B1B12",
    soft: "6B4A3A",
    accent: "FA9F75",
    accentDeep: "A8492A",
    coverBackground: "A8492A",
    coverInk: "FFF7F1",
    coverSoft: "FBD3BF",
  },
  {
    id: "wisteria",
    name: "Wisteria",
    background: "F4F7FD",
    ink: "15213A",
    soft: "4A5874",
    accent: "8EABE1",
    accentDeep: "3D5E93",
    coverBackground: "3D5E93",
    coverInk: "F4F7FD",
    coverSoft: "C9D7F2",
  },
  {
    id: "jasmine",
    name: "Jasmine",
    background: "FFFBEA",
    ink: "2A220C",
    soft: "6A5A2E",
    accent: "E9C54A",
    accentDeep: "8A6B1C",
    coverBackground: "FAE289",
    coverInk: "2A220C",
    coverSoft: "6A5A2E",
  },
  {
    id: "night",
    name: "Night",
    background: "1C1F19",
    ink: "F2F0E6",
    soft: "B9BDAE",
    accent: "8EA674",
    accentDeep: "B5CB9C",
    coverBackground: "0F120D",
    coverInk: "F2F0E6",
    coverSoft: "B9BDAE",
  },
  {
    id: "paper",
    name: "Plain",
    background: "FFFFFF",
    ink: "1C1F19",
    soft: "5A6152",
    accent: "1C1F19",
    accentDeep: "1C1F19",
    coverBackground: "FFFFFF",
    coverInk: "1C1F19",
    coverSoft: "5A6152",
  },
];

export function deckTheme(id: string | null | undefined): DeckTheme {
  return DECK_THEMES.find((theme) => theme.id === id) ?? DECK_THEMES[0];
}

const THEME_KEY = "gc-deck-theme";

/** The look last picked, remembered on this computer only. */
export function savedDeckThemeId(): DeckThemeId {
  try {
    return deckTheme(localStorage.getItem(THEME_KEY)).id;
  } catch {
    return DECK_THEMES[0].id;
  }
}

export function saveDeckThemeId(id: DeckThemeId) {
  try {
    localStorage.setItem(THEME_KEY, id);
  } catch {
    // Private window or blocked storage: the pick lasts until the app closes.
  }
}

const DOC_THEME_KEY = "gc-doc-theme";

/** A document's look, kept apart from the slides' and cards': a document is
 *  often handed in (an essay, a letter), so it starts Plain — black text, a
 *  serif title — and only takes colour when someone picks it for a document
 *  (Hector, 2026-10-16). */
export function savedDocThemeId(): DeckThemeId {
  try {
    const id = localStorage.getItem(DOC_THEME_KEY);
    return id ? deckTheme(id).id : "paper";
  } catch {
    return "paper";
  }
}

export function saveDocThemeId(id: DeckThemeId) {
  try {
    localStorage.setItem(DOC_THEME_KEY, id);
  } catch {
    // Private window or blocked storage: the pick lasts until the app closes.
  }
}

/** "Slide 2: Causes" → "Causes": the number is the slide's place, which the
 *  deck already shows. E2B numbered its titles in three decks of eight. */
export function cleanSlideTitle(title: string): string {
  const cleaned = title.replace(/^\s*(?:slide|diapositiva|dia)\s*\d+\s*[:.\-–—]\s*/i, "").trim();
  return cleaned || title.trim();
}

export type SlideLayout = "cover" | "statement" | "figures" | "columns" | "bullets" | "closing";

/** A bullet that opens with a figure: "72% of …", "€4.5 billion — …", "1789: …". */
export function splitFigure(bullet: string): { figure: string; label: string } | null {
  const match = bullet
    .trim()
    .match(/^([$€£]?\d[\d.,]*\s?(?:%|(?:billion|million|millones|mil|years|años|bn|k|m)(?![\p{L}]))?)\s*[:\-–—]?\s*(.+)$/iu);
  if (!match || match[1].length > 14) return null;
  return { figure: match[1].trim(), label: match[2].trim() };
}

// Every language the app speaks: "Conclusão", "Riassunto", "Fazit", "Merci", "Gràcies" (11-11).
const CLOSING_TITLE = /conclu|summary|recap|takeaway|thank|next steps|resumen|gracias|cierre|en resumen|claves|questions|preguntas|the end|^fin$|merci|obrigad|grazie|gr[àa]cies|riassunto|zusammenfassung|fazit|danke|resum|r[ée]sum[ée]|para recordar|key points/i;

/** How one slide is laid out, from its content and its place in the deck. */
export function slideLayout(slide: DeckSlide, index: number, total: number): SlideLayout {
  const bullets = slide.bullets?.filter((bullet) => bullet.trim()) ?? [];
  if (index === 0 && bullets.length === 0) return "cover";
  if (index === total - 1 && total > 2 && CLOSING_TITLE.test(slide.title)) return "closing";
  if (bullets.length <= 1) return "statement";
  if (bullets.length <= 4 && bullets.every((bullet) => splitFigure(bullet))) return "figures";
  if (bullets.length >= 6) return "columns";
  return "bullets";
}
