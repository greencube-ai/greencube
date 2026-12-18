// A document's style: its fonts and how its title sits, on the page in the app
// and in the saved Word file alike. The colours stay the document's own pick
// (deckThemes.ts); the Word page stays white so it prints. Fonts are ones every
// Windows PC has, so Word opens the file as it was shown.

import { CSS_FONTS } from "./sceneKit";

export interface DocStyle {
  id: string;
  name: string;
  /** Word font names; the app shows the same through CSS_FONTS. */
  titleFont: string;
  headingFont: string;
  /** Null keeps the app's own reading font, and Calibri in Word (Classic). */
  bodyFont: string | null;
  titleUpper?: boolean;
  titleCenter?: boolean;
  titleBold?: boolean;
  /** The line under the title. */
  rule: "bar" | "thin" | "double" | "none";
}

export const DOC_STYLES: DocStyle[] = [
  { id: "classic", name: "Classic", titleFont: "Georgia", headingFont: "Georgia", bodyFont: null, rule: "bar" },
  { id: "modern", name: "Modern", titleFont: "Segoe UI Semibold", headingFont: "Segoe UI Semibold", bodyFont: "Segoe UI", rule: "thin" },
  { id: "editorial", name: "Editorial", titleFont: "Palatino Linotype", headingFont: "Palatino Linotype", bodyFont: "Georgia", rule: "thin" },
  { id: "bold", name: "Bold", titleFont: "Arial Black", headingFont: "Arial Black", bodyFont: "Arial", titleUpper: true, rule: "bar" },
  { id: "newspaper", name: "Newspaper", titleFont: "Georgia", headingFont: "Georgia", bodyFont: "Georgia", titleBold: true, titleCenter: true, rule: "double" },
  { id: "elegant", name: "Elegant", titleFont: "Palatino Linotype", headingFont: "Palatino Linotype", bodyFont: "Georgia", titleCenter: true, rule: "thin" },
  { id: "notebook", name: "Notebook", titleFont: "Ink Free", headingFont: "Ink Free", bodyFont: "Ink Free", titleBold: true, rule: "none" },
  { id: "tech", name: "Tech", titleFont: "Bahnschrift", headingFont: "Bahnschrift", bodyFont: "Segoe UI", rule: "thin" },
];

export function docStyle(id: string | null | undefined): DocStyle {
  return DOC_STYLES.find((style) => style.id === id) ?? DOC_STYLES[0];
}

/** The font for the page in the app, with what to fall back on. */
export function cssFont(font: string): string {
  return CSS_FONTS[font] ?? font;
}

const DOC_STYLE_KEY = "gc-doc-style";

export function savedDocStyleId(): string {
  try {
    return docStyle(localStorage.getItem(DOC_STYLE_KEY)).id;
  } catch {
    return DOC_STYLES[0].id;
  }
}

export function saveDocStyleId(id: string) {
  try {
    localStorage.setItem(DOC_STYLE_KEY, id);
  } catch {
    // Private window or blocked storage: the pick lasts until the app closes.
  }
}
