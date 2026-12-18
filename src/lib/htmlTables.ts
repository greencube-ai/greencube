// A table an engine wrote as HTML, shown as a table. The chat does not render raw HTML (see `Markdown`), so a
// "<table><thead><tr><th>…" reply came out as its tags (Cube 2B, robot, 18 Dec). Only a whole <table> with at least a
// header row and one more, rebuilt as a Markdown table from the text of its cells; anything else stays as written.

const ENTITIES: Record<string, string> = { nbsp: " ", lt: "<", gt: ">", quot: '"', "#39": "'", apos: "'", amp: "&" };

function cellText(html: string): string {
  return html
    .replace(/<br\s*\/?>/gi, " ")
    .replace(/<[^>]*>/g, "")
    .replace(/&(nbsp|lt|gt|quot|#39|apos|amp);/g, (_m, name: string) => ENTITIES[name])
    .replace(/\|/g, "\\|")
    .replace(/\s+/g, " ")
    .trim();
}

export function htmlTablesAsMarkdown(text: string): string {
  if (!/<table\b/i.test(text)) return text;
  return text.replace(/<table\b[^>]*>([\s\S]*?)<\/table\s*>/gi, (whole, inner: string) => {
    const rows = [...inner.matchAll(/<tr\b[^>]*>([\s\S]*?)<\/tr\s*>/gi)]
      .map((row) => [...row[1].matchAll(/<t([hd])\b[^>]*>([\s\S]*?)<\/t\1\s*>/gi)].map((cell) => cellText(cell[2])))
      .filter((cells) => cells.length > 0);
    const width = Math.max(0, ...rows.map((cells) => cells.length));
    if (rows.length < 2 || width < 2) return whole;
    const line = (cells: string[]) => `| ${Array.from({ length: width }, (_, i) => cells[i] ?? "").join(" | ")} |`;
    return `\n\n${[line(rows[0]), line(Array(width).fill("---")), ...rows.slice(1).map(line)].join("\n")}\n\n`;
  });
}
