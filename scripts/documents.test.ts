import assert from "node:assert/strict";
import test from "node:test";
import { isGreeting, startsLikeALetter } from "../src/lib/documentShape";
import JSZip from "jszip";
import { buildDocxBytes, markdownToDocumentBody, paperColours } from "../src/lib/docx";
import { DOC_STYLES } from "../src/lib/docStyles";
import { deckTheme } from "../src/lib/deckThemes";

const SPANISH_LETTER = `**[Tu Nombre Completo]**
**[Tu Dirección]**
**[Tu Ciudad, Código Postal]**
**[Tu Correo Electrónico]**
**[Tu Número de Teléfono]**

**[Fecha]**

**Comité de Admisiones**
**[Nombre de la Universidad]**
**[Dirección de la Universidad]**

**Asunto: Carta de Motivación**

Estimados miembros del Comité de Admisiones,

Escribo esta carta para decirles que quiero estudiar el grado.`;

test("a letter is told from an essay by its greeting, even after an address block", () => {
  assert.equal(startsLikeALetter("Motivation Letter", "Dear Admissions Committee,\n\nI am writing to apply."), true);
  assert.equal(startsLikeALetter("Carta", "# Carta de Motivación\n\nEstimado Comité de Admisiones,\n\nMe dirijo a ustedes."), true);
  assert.equal(startsLikeALetter("Carta de Motivación B1", SPANISH_LETTER), true, "greeting on line 11");
  assert.equal(startsLikeALetter("Volcanoes", "# Volcanoes\n\nVolcanoes are openings in the crust.\n\n## Types"), false);
  assert.equal(startsLikeALetter("Bread", "Bread is one of humanity's oldest foods, dear to every culture."), false);
  assert.equal(isGreeting("**Estimado Comité,**"), true);
});

test("Word: a table becomes a real table; a letter gets no title and no label above the greeting", () => {
  const essay = markdownToDocumentBody("Volcanoes", "## Compared\n\n| A | B |\n|---|---|\n| 1 | 2 |", deckTheme("paper"));
  assert.match(essay, /<w:tbl>/);
  assert.match(essay, /w:val="Title"/);
  assert.doesNotMatch(essay, /\|/, "no raw pipes left");

  const letter = markdownToDocumentBody("Carta de Motivación Universitaria", "# Carta de Motivación\n\nEstimado Comité de Admisiones,\n\nMe dirijo a ustedes.", deckTheme("paper"));
  assert.doesNotMatch(letter, /w:val="Title"/);
  assert.doesNotMatch(letter, /Heading1/);
  assert.match(letter, /Estimado Comité/);
});

test("Word is printable in every look: dark themes fall back to dark ink on white", () => {
  const night = paperColours(deckTheme("night"));
  assert.equal(night.ink, "1C1F19");
  const plain = paperColours(deckTheme("paper"));
  assert.equal(plain.rule, "B5B8AF", "Plain gets a thin grey rule, not a black bar");
  assert.equal(plain.ruleSize, 6);
});

test("Word: invisible control characters never reach the file (Word refuses XML that holds them)", () => {
  // A form feed from PDF text, a vertical tab from Word, a stray NUL.
  const body = markdownToDocumentBody("Notes\u0000", "Page one\u000cPage two\u000b and \u0007more.", deckTheme("paper"));
  assert.doesNotMatch(body, /[\u0000-\u0008\u000b\u000c\u000e-\u001f]/);
  assert.match(body, /Page one/);
  assert.match(body, /more\./);
});

test("a web picture in a reply is a link, a local one is shown", async () => {
  const { isWebImage } = await import("../src/lib/webImage");
  assert.equal(isWebImage("https://upload.example.org/cell.png"), true);
  assert.equal(isWebImage("//cdn.example.org/a.png"), true);
  assert.equal(isWebImage("data:image/png;base64,AAAA"), false);
  assert.equal(isWebImage("asset://localhost/C%3A/pic.png"), false);
  assert.equal(isWebImage(undefined), false);
});

test("Word: every document style builds a file in its own fonts", async () => {
  for (const style of DOC_STYLES) {
    const zip = await JSZip.loadAsync(await buildDocxBytes("Rome", "## Causes\n\nText.", deckTheme("sage"), style));
    const styles = await zip.file("word/styles.xml")!.async("string");
    assert.ok(styles.includes(`w:ascii="${style.titleFont}"`), `${style.id}: title font`);
    assert.ok(styles.includes(`w:ascii="${style.bodyFont ?? "Calibri"}"`), `${style.id}: body font`);
    assert.equal(styles.includes('<w:jc w:val="center"/></w:pPr><w:rPr>'), !!style.titleCenter, `${style.id}: title alignment`);
  }
});
