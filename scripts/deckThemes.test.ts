import assert from "node:assert/strict";
import test from "node:test";
import { DECK_THEMES, cleanSlideTitle, deckTheme, slideLayout, splitFigure } from "../src/lib/deckThemes";
import { DECK_STYLES, contrast, slideScene, type SceneShape } from "../src/lib/slideScene";

test("each slide's layout comes from its content and its place", () => {
  const deck = [
    { title: "Volcanoes", subtitle: "How the Earth lets off steam" },
    { title: "Why it matters", bullets: ["One in ten people live near an active volcano."] },
    { title: "By the numbers", bullets: ["1,350 active volcanoes on land", "80% of eruptions are under the sea"] },
    { title: "Types", bullets: ["Shield", "Cinder cone", "Stratovolcano"] },
    { title: "Signs", bullets: ["Quakes", "Gas", "Swelling", "Heat", "Ash", "Steam"] },
    { title: "Conclusion", bullets: ["Watch the signs", "Plan a route out"] },
  ];
  const layouts = deck.map((slide, index) => slideLayout(slide, index, deck.length));
  assert.deepEqual(layouts, ["cover", "statement", "figures", "bullets", "columns", "closing"]);
  // A first slide with bullets is content, not a cover.
  assert.equal(slideLayout({ title: "Intro", bullets: ["a", "b"] }, 0, 3), "bullets");
});

test("a figure is split from its label, and plain words are not figures", () => {
  assert.deepEqual(splitFigure("72% of students revise the night before"), {
    figure: "72%",
    label: "of students revise the night before",
  });
  assert.deepEqual(splitFigure("1789: the Bastille falls"), { figure: "1789", label: "the Bastille falls" });
  assert.equal(splitFigure("Water evaporates from the sea"), null);
  // The longest unit wins: "million", not "m" + "illion" (seen in a real deck).
  assert.deepEqual(splitFigure("12.5 million: farms grow it"), { figure: "12.5 million", label: "farms grow it" });
  assert.deepEqual(splitFigure("5 metres high"), { figure: "5", label: "metres high" });
});

const showcase = [
  { title: "Volcanoes", subtitle: "How the Earth lets off steam" },
  { title: "Why it matters", bullets: ["One in ten people live near an active volcano."] },
  { title: "By the numbers", bullets: ["1,350 active volcanoes on land", "80% of eruptions are under the sea"] },
  { title: "Types", bullets: ["Shield", "Cinder cone", "Stratovolcano"] },
  { title: "Signs", bullets: ["Quakes", "Gas", "Swelling", "Heat", "Ash", "Steam"] },
  { title: "Fin" },
  { title: "Conclusion", bullets: ["Watch the signs", "Plan a route out"] },
];

test("every style draws every slide in every colour, all of it readable", () => {
  const unreadable: string[] = [];
  for (const style of DECK_STYLES) {
    for (const theme of DECK_THEMES) {
      showcase.forEach((slide, index) => {
        const scene = slideScene(slide, index, showcase.length, theme, style.id);
        const where = `${style.id}/${theme.id}/${slide.title}`;
        assert.match(scene.background, /^[0-9A-F]{6}$/, where);
        const texts = scene.items.filter((item) => item.kind === "text");
        assert.ok(texts.some((item) => item.lines.join(" ").toLowerCase().includes(slide.title.toLowerCase())), `${where}: title shown`);
        scene.items.forEach((item, at) => {
          assert.ok([item.x, item.y, item.w, item.h].every(Number.isFinite), `${where}: a box has no size`);
          if (item.kind !== "text") return;
          assert.ok(item.size >= 9, `${where}: text under 9 pt`);
          // What the text sits on: the last solid shape under its middle, or the page.
          const [cx, cy] = [item.x + item.w / 2, item.y + item.h / 2];
          const under = scene.items
            .slice(0, at)
            .filter((s): s is SceneShape => s.kind !== "text" && !!s.fill && (s.opacity ?? 1) >= 0.5)
            .filter((s) => cx >= s.x && cx <= s.x + s.w && cy >= s.y && cy <= s.y + s.h)
            .pop();
          const ratio = contrast(item.color, under?.fill ?? scene.background);
          if (ratio < 3) unreadable.push(`${where}: "${item.lines[0]}" ${ratio.toFixed(2)}`);
        });
      });
    }
  }
  assert.deepEqual(unreadable, []);
});

test("a slide with only a title is shown like the cover, not left empty", () => {
  const scene = slideScene({ title: "Questions?" }, 5, 6, deckTheme("sage"), "editorial");
  assert.ok(scene.items.some((item) => item.kind === "text" && item.lines[0] === "Questions?" && item.size >= 26));
});

test("an unknown or missing theme falls back to the first", () => {
  assert.equal(deckTheme("nope").id, DECK_THEMES[0].id);
  assert.equal(deckTheme(null).id, DECK_THEMES[0].id);
  for (const theme of DECK_THEMES) {
    for (const colour of [theme.background, theme.ink, theme.accent, theme.coverBackground, theme.coverInk]) {
      assert.match(colour, /^[0-9A-F]{6}$/, `${theme.id} ${colour}`);
    }
  }
});

test("a slide's number is taken out of its title", () => {
  assert.equal(cleanSlideTitle("Slide 2: Causes of the Revolution"), "Causes of the Revolution");
  assert.equal(cleanSlideTitle("Diapositiva 3: El estallido"), "El estallido");
  assert.equal(cleanSlideTitle("1789: The Bastille falls"), "1789: The Bastille falls");
  assert.equal(cleanSlideTitle("Slide 1"), "Slide 1");
});
