import { t } from "../i18n";

function normalizeConversationText(text: string): string {
  return text
    .replace(/<file[^>]*>[\s\S]*?<\/file>/gi, " ")
    .replace(/\[(Attached|Image)[^\]]*\]/gi, " ")
    .replace(/\s+/g, " ")
    .trim();
}

export function getConversationDisplayLabel(title: string, snippet = ""): string {
  const primary = normalizeConversationText(title);
  const fallback = normalizeConversationText(snippet);
  const source = primary || fallback;

  if (!source) return t("New chat");
  if (source.length <= 30) return source;

  const words = source.split(" ");
  const chosen: string[] = [];
  let currentLength = 0;

  for (const word of words) {
    const extra = chosen.length === 0 ? word.length : word.length + 1;
    if (chosen.length >= 5 || currentLength + extra > 30) break;
    chosen.push(word);
    currentLength += extra;
  }

  const short = chosen.join(" ").trim();
  if (!short) {
    return `${source.slice(0, 27).trimEnd()}...`;
  }

  return short.length < source.length ? `${short}...` : short;
}
