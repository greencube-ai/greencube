// Build the .pptx itself, from the same slide scenes the chat preview draws
// (see slideScene.ts). pptxgenjs is about a megabyte, so this file is imported
// only when someone actually saves a deck: nobody pays for it in startup time
// for a feature they never touch.
//
// SECURITY NOTE (2026-09-12, rechecked 2026-09-16): pptxgenjs depends on
// image-size, which carries two DoS advisories (GHSA-w3rx-r6r6-pgpr,
// GHSA-5p2g-fcmc-qvqq — infinite loops in its ICNS/JXL/HEIF parsers).
// image-size 2.0.3 now fixes them, but pptxgenjs 4.0.1 (the latest) still asks
// for ^1.2.1, and image-size 2 dropped the default export pptxgenjs imports, so
// forcing it through an override would break the deck writer to close a hole
// that cannot be reached. npm's only offered "fix" is pptxgenjs 1.1.5, three
// majors back and flagged by the same audit.
//
// It is not reachable here: those parsers run only when an IMAGE is added to a
// slide, and this builds decks from text and shapes alone. If a future version
// adds pictures to slides, that decision re-opens this, so check the advisory
// before calling addImage.

import PptxGenJS from "pptxgenjs";
import { deckTheme, type DeckSlide, type DeckThemeId } from "./deckThemes";
import { slideScene, type DeckStyleId } from "./slideScene";

export async function buildPptxBytes(title: string, slides: DeckSlide[], themeId: DeckThemeId, styleId: DeckStyleId): Promise<Uint8Array> {
  const deck = new PptxGenJS();
  deck.layout = "LAYOUT_16x9"; // 10 x 5.625 in, the scene's page
  deck.title = title;
  const theme = deckTheme(themeId);

  slides.forEach((slide, index) => {
    const scene = slideScene(slide, index, slides.length, theme, styleId);
    const page = deck.addSlide();
    page.background = { color: scene.background };
    for (const item of scene.items) {
      if (item.kind === "text") {
        const lines = item.lines.filter((line) => line.trim());
        if (!lines.length) continue;
        const runs = lines.map((line) => ({
          text: line,
          options: {
            breakLine: true,
            ...(item.bullet ? { bullet: { characterCode: item.bullet.charCodeAt(0).toString(16).toUpperCase().padStart(4, "0"), indent: item.size * 1.4 } } : {}),
            ...(item.gap ? { paraSpaceAfter: item.gap } : {}),
          },
        }));
        page.addText(runs, {
          x: item.x,
          y: item.y,
          w: item.w,
          h: item.h,
          margin: [0, 0, 0, 0],
          fontFace: item.font,
          fontSize: item.size,
          color: item.color,
          bold: item.bold,
          italic: item.italic,
          align: item.align ?? "left",
          valign: item.valign ?? "top",
          charSpacing: item.spacing,
          lineSpacingMultiple: item.lineSpacing,
          rotate: item.rotate,
        });
        continue;
      }
      const shape = item.kind === "ellipse" ? deck.ShapeType.ellipse : item.radius ? deck.ShapeType.roundRect : deck.ShapeType.rect;
      const transparency = Math.round((1 - (item.opacity ?? 1)) * 100);
      page.addShape(shape, {
        x: item.x,
        y: item.y,
        w: item.w,
        h: item.h,
        ...(item.radius ? { rectRadius: item.radius } : {}),
        fill: item.fill ? { color: item.fill, transparency } : { type: "none" },
        line: item.outline ? { color: item.outline.color, width: item.outline.width } : { type: "none" },
        rotate: item.rotate,
      });
    }
  });

  const buffer = (await deck.write({ outputType: "arraybuffer" })) as ArrayBuffer;
  return new Uint8Array(buffer);
}
