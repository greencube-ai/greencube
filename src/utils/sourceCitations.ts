export interface ChatSource {
  index: number;
  title: string;
  url: string;
  hostname: string;
}

export interface ParsedSourceFooter {
  body: string;
  sources: ChatSource[];
}

const SOURCE_FOOTER_RE = /(?:^|\n)\s*Sources?:\s*([\s\S]+?)\s*$/i;
const SOURCE_LINK_RE =
  /(\d+)\.\s*\[([^\]]+)\]\((https?:\/\/(?:[^()\s]|\([^()\s]*\))+)\)/gi;

function safeWebUrl(value: string): URL | null {
  try {
    const parsed = new URL(value);
    return parsed.protocol === "http:" || parsed.protocol === "https:" ? parsed : null;
  } catch {
    return null;
  }
}

function displayHostname(url: URL): string {
  return url.hostname.replace(/^www\./i, "") || url.hostname;
}

/**
 * Pulls the deterministic live-search footer out of an assistant response.
 * If the footer is incomplete or contains unexpected text, it is left alone
 * so rendering can never make source information disappear.
 */
export function parseSourceFooter(markdown: string): ParsedSourceFooter {
  const match = SOURCE_FOOTER_RE.exec(markdown);
  if (!match || match.index === undefined) return { body: markdown, sources: [] };

  const rawFooter = match[1];
  const sources: ChatSource[] = [];
  const seenUrls = new Set<string>();
  let parsedText = "";
  let cursor = 0;

  SOURCE_LINK_RE.lastIndex = 0;
  for (let link = SOURCE_LINK_RE.exec(rawFooter); link; link = SOURCE_LINK_RE.exec(rawFooter)) {
    parsedText += rawFooter.slice(cursor, link.index);
    cursor = link.index + link[0].length;

    const parsedUrl = safeWebUrl(link[3]);
    const title = link[2].replace(/\\([\\`*_[\]{}()#+\-.!])/g, "$1").trim();
    if (!parsedUrl || !title) {
      parsedText += link[0];
      continue;
    }
    if (seenUrls.has(parsedUrl.href)) continue;
    seenUrls.add(parsedUrl.href);
    sources.push({
      index: Number(link[1]) || sources.length + 1,
      title,
      url: parsedUrl.href,
      hostname: displayHostname(parsedUrl),
    });
  }
  parsedText += rawFooter.slice(cursor);

  // The backend separates entries with a middle dot. Accept newlines and a
  // couple of legacy separators too, but fail open on any actual prose.
  const unexpected = parsedText.replace(/[\s·Â|,;]+/g, "");
  if (sources.length === 0 || unexpected.length > 0) {
    return { body: markdown, sources: [] };
  }

  return {
    body: markdown.slice(0, match.index).trimEnd(),
    sources: sources.sort((left, right) => left.index - right.index),
  };
}

export function citationNumber(label: string): number | null {
  const match = /^\[(\d+)\]$/.exec(label.trim());
  if (!match) return null;
  const value = Number(match[1]);
  return Number.isFinite(value) && value > 0 ? value : null;
}
