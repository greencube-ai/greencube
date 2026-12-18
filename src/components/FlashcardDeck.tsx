import { useState, type CSSProperties, type KeyboardEvent } from "react";
import { ArrowLeft, ArrowRight, RotateCcw, Shuffle } from "lucide-react";
import { InlineMarkdown } from "./Markdown";
import type { DeckTheme } from "../lib/deckThemes";
import { t } from "../i18n";

// Flashcards as real cards, in the same looks as the slides (Hector,
// 2026-10-16: "they look ugly"): the question big on the front, a flip to the
// answer on the coloured back, a progress bar, shuffle, and the keyboard
// (Space flips, arrows move) once the card has focus.

export interface FlashcardItem {
  front: string;
  back: string;
}

const c = (hex: string) => `#${hex}`;

// Long text gets a smaller size so a card never overflows.
function sizeFor(text: string): string {
  const n = text.length;
  if (n <= 40) return "text-[24px] leading-8";
  if (n <= 90) return "text-[20px] leading-7";
  if (n <= 180) return "text-[16px] leading-6";
  return "text-[14px] leading-[1.45]";
}

export default function FlashcardDeck({ cards, theme }: { cards: FlashcardItem[]; theme: DeckTheme }) {
  const [order, setOrder] = useState(() => cards.map((_, i) => i));
  const [at, setAt] = useState(0);
  const [flipped, setFlipped] = useState(false);
  const total = cards.length;
  if (total === 0) return null;
  // A deck that grew or shrank (cards added in a later reply) starts over in
  // its own order rather than keep a shuffle that misses the new cards.
  const sequence = order.length === total ? order : cards.map((_, i) => i);
  const card = cards[sequence[Math.min(at, total - 1)]] ?? cards[0];

  const go = (next: number) => {
    setAt(Math.max(0, Math.min(total - 1, next)));
    setFlipped(false);
  };
  const shuffle = () => {
    const next = cards.map((_, i) => i);
    for (let i = next.length - 1; i > 0; i--) {
      const j = Math.floor(Math.random() * (i + 1));
      [next[i], next[j]] = [next[j], next[i]];
    }
    setOrder(next);
    setAt(0);
    setFlipped(false);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (e.key === " " || e.key === "Enter") {
      e.preventDefault();
      setFlipped((f) => !f);
    } else if (e.key === "ArrowRight") {
      e.preventDefault();
      go(at + 1);
    } else if (e.key === "ArrowLeft") {
      e.preventDefault();
      go(at - 1);
    }
  };

  const face: CSSProperties = {
    position: "absolute",
    inset: 0,
    backfaceVisibility: "hidden",
    WebkitBackfaceVisibility: "hidden",
  };
  const serif = { fontFamily: "var(--serif)" };
  const roundButton =
    "flex h-[36px] w-[36px] cursor-pointer items-center justify-center rounded-full border transition-all duration-base ease-spring hover:scale-105 active:scale-95 disabled:cursor-default disabled:opacity-35 disabled:hover:scale-100";

  return (
    <div className="grid gap-[12px]">
      <div
        role="button"
        tabIndex={0}
        aria-label={flipped ? t("Answer — click to see the question") : t("Question — click to see the answer")}
        onClick={() => setFlipped((f) => !f)}
        onKeyDown={onKey}
        className="group cursor-pointer rounded-2xl outline-none focus-visible:ring-2 focus-visible:ring-offset-2"
        style={{ perspective: "1200px" }}
      >
        <div
          className="relative aspect-[16/10] w-full transition-transform duration-500"
          style={{
            transformStyle: "preserve-3d",
            transform: flipped ? "rotateY(180deg)" : "none",
            transitionTimingFunction: "cubic-bezier(.2,.8,.2,1)",
          }}
        >
          {/* Front: the question on the theme's page colour. */}
          <div
            className="flex flex-col overflow-hidden rounded-2xl border px-[8%] py-[6%] shadow-[0_10px_30px_-14px_rgba(0,0,0,0.35)]"
            style={{ ...face, background: c(theme.background), borderColor: `${c(theme.soft)}33` }}
          >
            <span aria-hidden="true" className="absolute inset-y-0 left-0 w-[1.6%]" style={{ background: c(theme.accent) }} />
            <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-[0.14em]" style={{ color: c(theme.accentDeep) }}>
              <span>{t("Question")}</span>
              <span className="tabular-nums">
                {at + 1} / {total}
              </span>
            </div>
            <div className={`flex flex-1 items-center justify-center text-center ${sizeFor(card.front)}`} style={{ ...serif, color: c(theme.ink) }}>
              <InlineMarkdown content={card.front} />
            </div>
            <div className="text-center text-[11px] transition-opacity group-hover:opacity-100" style={{ color: c(theme.soft), opacity: 0.7 }}>
              {t("Click or press Space to flip")}
            </div>
          </div>
          {/* Back: the answer on the cover colour. */}
          <div
            className="flex flex-col overflow-hidden rounded-2xl px-[8%] py-[6%] shadow-[0_10px_30px_-14px_rgba(0,0,0,0.35)]"
            style={{ ...face, transform: "rotateY(180deg)", background: c(theme.coverBackground) }}
          >
            <div className="flex items-center justify-between text-[11px] font-semibold uppercase tracking-[0.14em]" style={{ color: c(theme.coverSoft) }}>
              <span>{t("Answer")}</span>
              <span className="tabular-nums">
                {at + 1} / {total}
              </span>
            </div>
            <div className="mx-auto mt-[12px] h-[3px] w-[48px] rounded-full" style={{ background: c(theme.accent) }} />
            <div className={`flex flex-1 items-center justify-center text-center ${sizeFor(card.back)}`} style={{ ...serif, color: c(theme.coverInk) }}>
              <InlineMarkdown content={card.back} />
            </div>
          </div>
        </div>
      </div>

      {/* Progress through the deck. */}
      <div className="h-[6px] w-full overflow-hidden rounded-full" style={{ background: `${c(theme.accent)}33` }}>
        <div
          className="h-full rounded-full transition-[width] duration-300"
          style={{ width: `${((at + 1) / total) * 100}%`, background: c(theme.accentDeep) }}
        />
      </div>

      <div className="flex items-center justify-center gap-[8px]">
        <button
          type="button"
          onClick={shuffle}
          title={t("Shuffle the cards")}
          aria-label={t("Shuffle the cards")}
          className={roundButton}
          style={{ borderColor: "var(--border-strong)", color: "var(--ink-soft)" }}
        >
          <Shuffle size={15} strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={() => go(at - 1)}
          disabled={at === 0}
          title={t("Previous card")}
          aria-label={t("Previous card")}
          className={roundButton}
          style={{ borderColor: "var(--border-strong)", color: "var(--ink)" }}
        >
          <ArrowLeft size={16} strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={() => setFlipped((f) => !f)}
          className="h-[36px] cursor-pointer rounded-full border-0 px-[20px] text-[13px] font-semibold transition-all duration-base ease-spring hover:brightness-110 active:scale-95"
          style={{ background: c(theme.accentDeep), color: c(theme.background) }}
        >
          {flipped ? t("Show question") : t("Show answer")}
        </button>
        <button
          type="button"
          onClick={() => go(at + 1)}
          disabled={at === total - 1}
          title={t("Next card")}
          aria-label={t("Next card")}
          className={roundButton}
          style={{ borderColor: "var(--border-strong)", color: "var(--ink)" }}
        >
          <ArrowRight size={16} strokeWidth={2} />
        </button>
        <button
          type="button"
          onClick={() => go(0)}
          disabled={at === 0}
          title={t("Back to the first card")}
          aria-label={t("Back to the first card")}
          className={roundButton}
          style={{ borderColor: "var(--border-strong)", color: "var(--ink-soft)" }}
        >
          <RotateCcw size={15} strokeWidth={2} />
        </button>
      </div>
    </div>
  );
}
