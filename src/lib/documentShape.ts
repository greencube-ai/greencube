// What kind of document a text is, read from the text itself (code, not the
// engine): a letter is written as a letter, without a big title on top.

const SALUTATION =
  /^(dear\b|to whom it may concern|hello\b|hi\b|estimad[oa]s?\b|querid[oa]s?\b|a quien corresponda|apreciad[oa]s?\b|señor|señora|sr\.|sra\.|distinguid[oa]s?\b)/i;

/** The first line that carries words, after a stray rule or a heading that
 *  only repeats the title. */
function firstContentLine(title: string, markdown: string): string {
  for (const raw of markdown.replace(/\r\n?/g, "\n").split("\n")) {
    const line = raw.trim().replace(/^\*\*(.+)\*\*$/, "$1");
    if (!line || /^(-{3,}|\*{3,}|_{3,})$/.test(line)) continue;
    const heading = /^#{1,6}\s+(.*)$/.exec(line);
    if (heading && heading[1].trim().toLowerCase() === title.trim().toLowerCase()) continue;
    return line;
  }
  return "";
}

/** "Dear…", "Estimado Comité…": the line a letter's body starts with. */
export function isGreeting(line: string): boolean {
  return SALUTATION.test(line.trim().replace(/^\*\*(.+)\*\*$/, "$1"));
}

/** A letter opens with a greeting ("Dear…", "Estimado…"), usually within the
 *  first 15 lines: a formal letter opens with an address block, date and
 *  subject before it (Hector's homework letter: the greeting was line 11). */
export function startsLikeALetter(title: string, markdown: string): boolean {
  const first = firstContentLine(title, markdown);
  if (SALUTATION.test(first)) return true;
  const opening = markdown.replace(/\r\n?/g, "\n").split("\n").map((l) => l.trim().replace(/^\*\*(.+)\*\*$/, "$1")).filter(Boolean).slice(0, 15);
  return opening.some((line) => SALUTATION.test(line) && /,|:$/.test(line));
}
