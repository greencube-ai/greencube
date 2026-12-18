import { type DeckSlide, type DeckThemeId, deckTheme } from "../lib/deckThemes";
import { DECK_STYLES, slideScene } from "../lib/slideScene";
import SlideView from "./SlideView";
import { DOC_STYLES, cssFont } from "../lib/docStyles";
import { t } from "../i18n";
import type { LookOption } from "./StylePanel";

// The looks for the style panel (StylePanel.tsx): each shown on the card's own
// content, so a look is chosen by seeing it (Hector, 2026-10-20: "super easy to
// choose and pick").

/** Every slide look, each as the deck's own first slide in it, for the style panel. */
export function slideLookOptions(slides: DeckSlide[], themeId: DeckThemeId): LookOption[] {
  const theme = deckTheme(themeId);
  const sample = slides[0] ?? { title: "" };
  return DECK_STYLES.map((style) => ({
    id: style.id,
    name: style.name,
    preview: <SlideView scene={slideScene(sample, 0, Math.max(slides.length, 1), theme, style.id)} />,
  }));
}

/** Every document look, each as a small page in its own fonts, for the style panel. */
export function docLookOptions(themeId: DeckThemeId): LookOption[] {
  const theme = deckTheme(themeId);
  const c = (hex: string) => `#${hex}`;
  return DOC_STYLES.map((style) => {
    const classic = style.bodyFont === null;
    return {
      id: style.id,
      name: style.name,
      preview: (
        <div className="p-3" style={{ background: c(theme.background) }}>
          <div
            className={`truncate text-[15px] leading-5 ${style.titleCenter ? "text-center" : ""}`}
            style={{
              fontFamily: classic ? "var(--serif)" : cssFont(style.titleFont),
              fontWeight: style.titleBold ? 700 : 400,
              textTransform: style.titleUpper ? "uppercase" : undefined,
              color: c(theme.ink),
            }}
          >
            {t(style.name)}
          </div>
          <div
            className={`mt-1.5 ${style.rule === "bar" ? "h-[2px] w-6 rounded-full" : style.rule === "double" ? "h-[3px] w-full border-y" : style.rule === "thin" ? "h-px w-full" : "h-0"}`}
            style={{ background: style.rule === "double" ? undefined : c(theme.accent), borderColor: c(theme.ink) }}
          />
          {[0.92, 0.78, 0.86].map((width, at) => (
            <div key={at} className="mt-1.5 h-[3px] rounded-full" style={{ width: `${width * 100}%`, background: c(theme.soft), opacity: 0.35 }} />
          ))}
        </div>
      ),
    };
  });
}
