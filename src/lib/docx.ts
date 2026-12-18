// A real Word document from a GreenCube document artifact.
//
// A document used to have exactly one way out: "Save as PowerPoint", which turns
// its headings into slides. That exists on purpose — a slow machine writes prose
// far faster than it builds a deck, so converting prose is how everyone gets a
// PowerPoint — but it meant an essay could not be saved as the thing it is.
//
// A .docx is a ZIP of a few XML files. Only what a model's Markdown actually
// uses is written: headings, paragraphs, bullet and numbered lists, tables,
// quotes, bold, italic and inline code. Lists are written as indented
// paragraphs with their marker as text rather than through Word's numbering
// definitions, which keeps the file small and means a list can never lose its
// bullets when opened in Pages, LibreOffice or Google Docs.
//
// It is styled in the look picked for slides, cards and documents (Hector,
// 2026-10-16: the files were plain black Calibri): a serif title with an accent
// rule, coloured headings, real tables with a shaded header row, quotes with an
// accent bar, and page numbers. Always on a white page, so it prints.

import JSZip from "jszip";
import { deckTheme, type DeckTheme } from "./deckThemes";
import { docStyle, type DocStyle } from "./docStyles";
import { isGreeting, startsLikeALetter } from "./documentShape";

const W_NS = "http://schemas.openxmlformats.org/wordprocessingml/2006/main";
const R_NS = "http://schemas.openxmlformats.org/officeDocument/2006/relationships";

function escapeXml(text: string): string {
  return text
    // XML cannot hold these at all and Word refuses the whole file: a form
    // feed from PDF text, a vertical tab from copied Word text. A page or line
    // break becomes a space.
    .replace(/[\u000b\u000c]/g, " ")
    // eslint-disable-next-line no-control-regex
    .replace(/[\u0000-\u0008\u000e-\u001f￾￿]/g, "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;");
}

type Run = { text: string; bold?: boolean; italic?: boolean; code?: boolean; color?: string };

/** Split one line of Markdown into styled runs: **bold**, *italic* / _italic_, `code`. */
export function parseInline(line: string): Run[] {
  const runs: Run[] = [];
  const pattern = /(\*\*[^*]+\*\*|__[^_]+__|`[^`]+`|\*[^*\s][^*]*\*|_[^_\s][^_]*_)/g;
  let last = 0;
  for (const match of line.matchAll(pattern)) {
    const index = match.index ?? 0;
    if (index > last) runs.push({ text: line.slice(last, index) });
    const token = match[0];
    if (token.startsWith("**") || token.startsWith("__")) {
      runs.push({ text: token.slice(2, -2), bold: true });
    } else if (token.startsWith("`")) {
      runs.push({ text: token.slice(1, -1), code: true });
    } else {
      runs.push({ text: token.slice(1, -1), italic: true });
    }
    last = index + token.length;
  }
  if (last < line.length) runs.push({ text: line.slice(last) });
  return runs.filter((run) => run.text.length > 0);
}

/** The look's colours for a white page: a dark theme's light ink and light
 *  accent would vanish on paper, so they fall back to readable ones. */
export interface PaperColours {
  ink: string;
  soft: string;
  accent: string;
  heading: string;
  tint: string; // light accent for table headers and quotes
  rule: string; // the line under the title
  ruleSize: number; // eighths of a point
}

function luminance(hex: string): number {
  const [r, g, b] = [0, 2, 4].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function mixWithWhite(hex: string, amount: number): string {
  return [0, 2, 4]
    .map((i) => {
      const channel = parseInt(hex.slice(i, i + 2), 16);
      return Math.round(channel * amount + 255 * (1 - amount)).toString(16).padStart(2, "0");
    })
    .join("")
    .toUpperCase();
}

export function paperColours(theme: DeckTheme): PaperColours {
  const darkPage = luminance(theme.background) < 0.5;
  const ink = darkPage ? "1C1F19" : theme.ink;
  const soft = darkPage ? "5A6152" : theme.soft;
  // Headings in the deep accent, unless it is too light to read on white.
  const heading = luminance(theme.accentDeep) > 0.55 ? (luminance(theme.accent) > 0.55 ? ink : theme.accent) : theme.accentDeep;
  // Plain (the documents' default): a thin grey rule, not a thick black bar.
  const plain = luminance(theme.accent) < 0.15;
  return {
    ink,
    soft,
    accent: theme.accent,
    heading,
    tint: plain ? "EFEFEC" : mixWithWhite(theme.accent, 0.22),
    rule: plain ? "B5B8AF" : theme.accent,
    ruleSize: plain ? 6 : 18,
  };
}

function runXml(run: Run): string {
  const props = [
    run.bold ? "<w:b/>" : "",
    run.italic ? "<w:i/>" : "",
    run.code ? '<w:rFonts w:ascii="Consolas" w:hAnsi="Consolas" w:cs="Consolas"/>' : "",
    run.color ? `<w:color w:val="${run.color}"/>` : "",
  ].join("");
  const rPr = props ? `<w:rPr>${props}</w:rPr>` : "";
  return `<w:r>${rPr}<w:t xml:space="preserve">${escapeXml(run.text)}</w:t></w:r>`;
}

function paragraphXml(runs: Run[], style?: string, indentTwips?: number): string {
  const props = [
    style ? `<w:pStyle w:val="${style}"/>` : "",
    indentTwips ? `<w:ind w:left="${indentTwips}" w:hanging="360"/>` : "",
  ].join("");
  const pPr = props ? `<w:pPr>${props}</w:pPr>` : "";
  return `<w:p>${pPr}${runs.map(runXml).join("")}</w:p>`;
}

/** "| a | b |" -> ["a", "b"]. */
function tableCells(line: string): string[] {
  return line
    .trim()
    .replace(/^\|/, "")
    .replace(/\|$/, "")
    .split("|")
    .map((cell) => cell.trim());
}

const TABLE_RULE = /^\|?\s*:?-{3,}:?\s*(\|\s*:?-{3,}:?\s*)*\|?$/;

function tableXml(rows: string[][], colours: PaperColours): string {
  const columns = Math.max(...rows.map((row) => row.length));
  const border = mixWithWhite(colours.soft, 0.45);
  const cell = (text: string, header: boolean) =>
    `<w:tc><w:tcPr>${header ? `<w:shd w:val="clear" w:color="auto" w:fill="${colours.tint}"/>` : ""}` +
    `<w:tcMar><w:top w:w="80" w:type="dxa"/><w:bottom w:w="80" w:type="dxa"/></w:tcMar></w:tcPr>` +
    `<w:p><w:pPr><w:spacing w:after="0"/></w:pPr>${parseInline(text)
      .map((run) => runXml(header ? { ...run, bold: true } : run))
      .join("")}</w:p></w:tc>`;
  const rowXml = (row: string[], header: boolean) =>
    `<w:tr>${header ? "<w:trPr><w:tblHeader/></w:trPr>" : ""}${Array.from({ length: columns }, (_, i) => cell(row[i] ?? "", header)).join("")}</w:tr>`;
  const edge = (name: string) => `<w:${name} w:val="single" w:sz="4" w:space="0" w:color="${border}"/>`;
  return (
    `<w:tbl><w:tblPr><w:tblW w:w="5000" w:type="pct"/>` +
    `<w:tblBorders>${["top", "left", "bottom", "right", "insideH", "insideV"].map(edge).join("")}</w:tblBorders>` +
    `<w:tblCellMar><w:left w:w="110" w:type="dxa"/><w:right w:w="110" w:type="dxa"/></w:tblCellMar></w:tblPr>` +
    `<w:tblGrid>${Array.from({ length: columns }, () => "<w:gridCol/>").join("")}</w:tblGrid>` +
    rows.map((row, index) => rowXml(row, index === 0)).join("") +
    `</w:tbl><w:p><w:pPr><w:spacing w:after="80"/></w:pPr></w:p>`
  );
}

/**
 * The body of word/document.xml for a Markdown document. Pure, so what a
 * document becomes can be checked without building a ZIP.
 */
export function markdownToDocumentBody(title: string, markdown: string, theme: DeckTheme = deckTheme(null)): string {
  const colours = paperColours(theme);
  const out: string[] = [];
  const cleanTitle = title.trim();
  // A letter is written as a letter: no big title on top of "Dear…".
  if (cleanTitle && !startsLikeALetter(title, markdown)) out.push(paragraphXml([{ text: cleanTitle }], "Title"));

  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  let skippedLeadingTitle = false;
  // In a letter, a heading above "Dear…" is the engine's label for it, not
  // part of the letter (E2B: "# Carta de Motivación" over "Estimado Comité").
  let beforeGreeting = startsLikeALetter(title, markdown);
  for (let at = 0; at < lines.length; at++) {
    const line = lines[at].trimEnd();
    const trimmed = line.trim();
    if (!trimmed) continue;
    // A horizontal rule carries no words; Word does not need it.
    if (/^(-{3,}|\*{3,}|_{3,})$/.test(trimmed)) continue;

    // A table: a row of cells, then a |---|---| rule, then rows.
    if (trimmed.startsWith("|") && at + 1 < lines.length && TABLE_RULE.test(lines[at + 1].trim())) {
      const rows = [tableCells(trimmed)];
      at += 2;
      while (at < lines.length && lines[at].trim().startsWith("|")) {
        rows.push(tableCells(lines[at]));
        at += 1;
      }
      at -= 1;
      out.push(tableXml(rows, colours));
      continue;
    }

    if (beforeGreeting && isGreeting(trimmed)) beforeGreeting = false;
    const heading = /^(#{1,6})\s+(.*)$/.exec(trimmed);
    if (heading && beforeGreeting) continue;
    if (heading) {
      const text = heading[2].trim();
      // Models usually open with the title as a heading. It is already the
      // document's title, so the first one that repeats it is not written twice.
      if (!skippedLeadingTitle && cleanTitle && text.toLowerCase() === cleanTitle.toLowerCase()) {
        skippedLeadingTitle = true;
        continue;
      }
      const level = Math.min(heading[1].length, 3);
      out.push(paragraphXml(parseInline(text), `Heading${level}`));
      continue;
    }

    const indentDepth = Math.floor((line.length - line.trimStart().length) / 2);
    const bullet = /^[-*+]\s+(.*)$/.exec(trimmed);
    if (bullet) {
      out.push(
        paragraphXml([{ text: "•\t", color: colours.accent, bold: true }, ...parseInline(bullet[1])], undefined, 360 + indentDepth * 360)
      );
      continue;
    }
    const numbered = /^(\d+)[.)]\s+(.*)$/.exec(trimmed);
    if (numbered) {
      out.push(
        paragraphXml(
          [{ text: `${numbered[1]}.\t`, color: colours.heading, bold: true }, ...parseInline(numbered[2])],
          undefined,
          360 + indentDepth * 360
        )
      );
      continue;
    }
    const quote = /^>\s?(.*)$/.exec(trimmed);
    if (quote) {
      out.push(paragraphXml(parseInline(quote[1]), "Quote"));
      continue;
    }
    out.push(paragraphXml(parseInline(trimmed)));
  }
  return out.join("");
}

const CONTENT_TYPES = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
<Default Extension="rels" ContentType="application/vnd.openxmlformats-package.relationships+xml"/>
<Default Extension="xml" ContentType="application/xml"/>
<Override PartName="/word/document.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml"/>
<Override PartName="/word/styles.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.styles+xml"/>
<Override PartName="/word/footer1.xml" ContentType="application/vnd.openxmlformats-officedocument.wordprocessingml.footer+xml"/>
</Types>`;

const ROOT_RELS = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument" Target="word/document.xml"/>
</Relationships>`;

const DOCUMENT_RELS = `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Relationships xmlns="http://schemas.openxmlformats.org/package/2006/relationships">
<Relationship Id="rId1" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/styles" Target="styles.xml"/>
<Relationship Id="rId2" Type="http://schemas.openxmlformats.org/officeDocument/2006/relationships/footer" Target="footer1.xml"/>
</Relationships>`;

const fontXml = (font: string) => `<w:rFonts w:ascii="${font}" w:hAnsi="${font}" w:cs="${font}"/>`;

/** The line under the title, in the style's way. */
function titleRule(colours: PaperColours, style: DocStyle): string {
  if (style.rule === "none") return "";
  const [kind, size] = style.rule === "double" ? ["double", 6] : style.rule === "thin" ? ["single", 6] : ["single", colours.ruleSize];
  return `<w:pBdr><w:bottom w:val="${kind}" w:sz="${size}" w:space="8" w:color="${colours.rule}"/></w:pBdr>`;
}

function styles(colours: PaperColours, style: DocStyle): string {
  const title = fontXml(style.titleFont);
  const headingFont = fontXml(style.headingFont);
  // Classic keeps its smaller headings in the body font, as before.
  const subFont = style.bodyFont === null ? "" : headingFont;
  const heading = (id: string, name: string, size: number, before: number, extra: string, runExtra: string) =>
    `<w:style w:type="paragraph" w:styleId="${id}"><w:name w:val="${name}"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/>` +
    `<w:pPr><w:keepNext/><w:spacing w:before="${before}" w:after="120"/>${extra}</w:pPr>` +
    `<w:rPr>${runExtra}<w:color w:val="${colours.heading}"/><w:sz w:val="${size}"/></w:rPr></w:style>`;
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:styles xmlns:w="${W_NS}">
<w:docDefaults><w:rPrDefault><w:rPr>${fontXml(style.bodyFont ?? "Calibri")}<w:color w:val="${colours.ink}"/><w:sz w:val="22"/></w:rPr></w:rPrDefault><w:pPrDefault><w:pPr><w:spacing w:after="160" w:line="300" w:lineRule="auto"/></w:pPr></w:pPrDefault></w:docDefaults>
<w:style w:type="paragraph" w:default="1" w:styleId="Normal"><w:name w:val="Normal"/><w:qFormat/></w:style>
<w:style w:type="paragraph" w:styleId="Title"><w:name w:val="Title"/><w:basedOn w:val="Normal"/><w:next w:val="Normal"/><w:qFormat/><w:pPr><w:spacing w:after="360"/>${titleRule(colours, style)}${style.titleCenter ? '<w:jc w:val="center"/>' : ""}</w:pPr><w:rPr>${title}${style.titleBold ? "<w:b/>" : ""}${style.titleUpper ? "<w:caps/>" : ""}<w:color w:val="${colours.ink}"/><w:sz w:val="48"/></w:rPr></w:style>
${heading("Heading1", "heading 1", 34, 420, `<w:pBdr><w:bottom w:val="single" w:sz="6" w:space="4" w:color="${colours.tint}"/></w:pBdr>`, headingFont)}
${heading("Heading2", "heading 2", 27, 300, "", `${subFont}<w:b/>`)}
${heading("Heading3", "heading 3", 23, 240, "", `${subFont}<w:b/>`)}
<w:style w:type="paragraph" w:styleId="Quote"><w:name w:val="Quote"/><w:basedOn w:val="Normal"/><w:qFormat/><w:pPr><w:pBdr><w:left w:val="single" w:sz="24" w:space="10" w:color="${colours.accent}"/></w:pBdr><w:shd w:val="clear" w:color="auto" w:fill="${colours.tint}"/><w:ind w:left="300" w:right="300"/></w:pPr><w:rPr><w:i/></w:rPr></w:style>
<w:style w:type="paragraph" w:styleId="Footer"><w:name w:val="footer"/><w:basedOn w:val="Normal"/><w:pPr><w:jc w:val="center"/><w:spacing w:after="0"/></w:pPr><w:rPr><w:color w:val="${colours.soft}"/><w:sz w:val="18"/></w:rPr></w:style>
</w:styles>`;
}

/** "Title · 3": the page number is a field, so Word counts the pages. */
function footerXml(title: string): string {
  const field = (code: string) =>
    `<w:r><w:fldChar w:fldCharType="begin"/></w:r><w:r><w:instrText xml:space="preserve"> ${code} </w:instrText></w:r>` +
    `<w:r><w:fldChar w:fldCharType="separate"/></w:r><w:r><w:t>1</w:t></w:r><w:r><w:fldChar w:fldCharType="end"/></w:r>`;
  const label = title.trim() ? `<w:r><w:t xml:space="preserve">${escapeXml(title.trim())}  ·  </w:t></w:r>` : "";
  return `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<w:ftr xmlns:w="${W_NS}" xmlns:r="${R_NS}"><w:p><w:pPr><w:pStyle w:val="Footer"/></w:pPr>${label}${field("PAGE")}</w:p></w:ftr>`;
}

/** The .docx file itself, ready for save_export_file. */
export async function buildDocxBytes(title: string, markdown: string, theme: DeckTheme = deckTheme(null), style: DocStyle = docStyle(null)): Promise<Uint8Array> {
  const colours = paperColours(theme);
  const body = markdownToDocumentBody(title, markdown, theme);
  const documentXml =
    `<?xml version="1.0" encoding="UTF-8" standalone="yes"?>` +
    `<w:document xmlns:w="${W_NS}" xmlns:r="${R_NS}"><w:body>${body}` +
    `<w:sectPr><w:footerReference w:type="default" r:id="rId2"/><w:pgSz w:w="11906" w:h="16838"/>` +
    `<w:pgMar w:top="1300" w:right="1300" w:bottom="1300" w:left="1300" w:header="708" w:footer="600" w:gutter="0"/></w:sectPr>` +
    `</w:body></w:document>`;

  // No folder entries: Word never writes them, and a strict reader can trip on
  // an empty "word/" record where it expects a part.
  const zip = new JSZip();
  const asPart = { createFolders: false };
  zip.file("[Content_Types].xml", CONTENT_TYPES, asPart);
  zip.file("_rels/.rels", ROOT_RELS, asPart);
  zip.file("word/_rels/document.xml.rels", DOCUMENT_RELS, asPart);
  zip.file("word/document.xml", documentXml, asPart);
  zip.file("word/styles.xml", styles(colours, style), asPart);
  // A letter's footer is its page number alone.
  zip.file("word/footer1.xml", footerXml(startsLikeALetter(title, markdown) ? "" : title), asPart);
  return zip.generateAsync({ type: "uint8array", compression: "DEFLATE" });
}
