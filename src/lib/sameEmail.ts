type Card = { kind: string; to: string; body: string; status: string };

/** Lines that say something, letters and digits only: a greeting, a goodbye and a name are the same in many emails.
 *  Thai, Chinese, Japanese and Korean write few spaces or none, so there it is the length that counts. */
function said(text: string): string[] {
  return text
    .split("\n")
    .map((line) => line.toLowerCase().replace(/[^\p{L}\p{M}\p{N}]+/gu, " ").trim())
    .filter((line) => line.split(" ").length > 3 || (/[\u0E00-\u0E7F\u3040-\u30FF\u3400-\u9FFF\uAC00-\uD7AF]/.test(line) && line.length >= 8));
}

/** Who else in this chat has an email with this same text; null when nobody has. Asked for a third email, a small engine
 *  wrote the second one again: the right address over the wrong words. Asked for "the same to Ruth" it is as it should be,
 *  so the card only says it. */
export function sameTextAsTo(body: string, to: string, cards: Card[]): string | null {
  const lines = said(body);
  if (lines.length === 0) return null;
  const same = cards.filter((card) => card.kind === "mail" && card.status !== "replaced" && card.to.toLowerCase() !== to.toLowerCase()).reverse().find((card) => {
    const theirs = ` ${said(card.body).join(" ")} `;
    return lines.every((line) => theirs.includes(` ${line} `));
  });
  return same?.to ?? null;
}
