import { useState } from "react";
import { Check, RotateCcw, X } from "lucide-react";
import { InlineMarkdown } from "./Markdown";
import { t } from "../i18n";

// A quiz, simple and inline in the chat (Hector, 2026-11-10: "it's just a quiz,
// simple; when you're right or wrong you don't even know"): every question in
// the reply, tap an answer and it says so at once — green with a pop when
// right; red with a shake when wrong, and the right one turns green beside it.
// The score sits at the end with a way to try again.

export interface QuizDeckQuestion {
  question: string;
  choices: string[];
  answerIndex: number;
  explanation?: string;
}

const LETTERS = ["A", "B", "C", "D", "E", "F"];

export default function QuizDeck({ questions }: { questions: QuizDeckQuestion[] }) {
  const [picks, setPicks] = useState<Record<number, number>>({});
  if (questions.length === 0) return null;
  const answered = Object.keys(picks).length;
  const right = questions.reduce((n, q, i) => n + (picks[i] === q.answerIndex ? 1 : 0), 0);
  const done = answered === questions.length;

  return (
    <div className="grid gap-[14px]">
      {questions.map((q, qi) => {
        const picked = picks[qi];
        const isAnswered = picked !== undefined;
        const gotIt = isAnswered && picked === q.answerIndex;
        return (
          <div key={`${qi}-${q.question}`} className="grid gap-[8px]">
            <div className="flex gap-[8px] text-[14px] font-semibold leading-6 text-ink">
              <span className="tabular-nums text-ink-soft">{qi + 1}.</span>
              <span className="min-w-0 flex-1">
                <InlineMarkdown content={q.question} />
              </span>
            </div>
            <div className="grid gap-[6px]">
              {q.choices.map((choice, ci) => {
                const isRight = isAnswered && ci === q.answerIndex;
                const isWrongPick = isAnswered && ci === picked && !gotIt;
                const faded = isAnswered && !isRight && !isWrongPick;
                return (
                  <button
                    type="button"
                    key={`${ci}-${choice}`}
                    disabled={isAnswered}
                    onClick={() => setPicks((current) => ({ ...current, [qi]: ci }))}
                    className={`flex items-center gap-[10px] rounded-xl border-2 px-[12px] py-[9px] text-left text-[13.5px] leading-5 transition-colors duration-200 enabled:cursor-pointer enabled:hover:border-ink/40 ${
                      isRight ? "gc-quiz-pop" : isWrongPick ? "gc-quiz-shake" : ""
                    }`}
                    style={{
                      borderColor: isRight ? "#2E9E5B" : isWrongPick ? "#D9483B" : "var(--divider)",
                      background: isRight ? "#E6F6EC" : isWrongPick ? "#FCE9E7" : "var(--surface-card)",
                      color: isRight ? "#14532D" : isWrongPick ? "#7F1D1D" : "var(--ink)",
                      opacity: faded ? 0.5 : 1,
                    }}
                  >
                    <span
                      className="flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-full text-[12px] font-bold"
                      style={{
                        background: isRight ? "#2E9E5B" : isWrongPick ? "#D9483B" : "var(--surface-sunken)",
                        color: isRight || isWrongPick ? "#fff" : "var(--ink-soft)",
                      }}
                    >
                      {isRight ? <Check size={14} strokeWidth={3} /> : isWrongPick ? <X size={14} strokeWidth={3} /> : (LETTERS[ci] ?? ci + 1)}
                    </span>
                    <span className="min-w-0 flex-1">
                      <InlineMarkdown content={choice} />
                    </span>
                    {isRight && !gotIt && <span className="shrink-0 text-[11px] font-semibold uppercase tracking-wide">{t("Right answer")}</span>}
                  </button>
                );
              })}
            </div>
            {isAnswered && (
              <div className="gc-quiz-in text-[13px] leading-5" style={{ color: gotIt ? "#1E7A45" : "#B4372C" }}>
                <span className="font-semibold">{gotIt ? t("Right!") : t("Not quite.")}</span>{" "}
                {q.explanation ? (
                  <span className="text-ink/75">
                    <InlineMarkdown content={q.explanation} />
                  </span>
                ) : null}
              </div>
            )}
          </div>
        );
      })}
      <div className="flex items-center justify-between gap-[10px] border-t border-[var(--divider)] pt-[10px] text-[13px]">
        <span className={`font-semibold tabular-nums ${done ? "gc-quiz-pop" : ""}`} key={done ? "done" : "going"}>
          {done ? t("{right} of {total} right", { right, total: questions.length }) : t("{answered} of {total} answered", { answered, total: questions.length })}
        </span>
        {answered > 0 && (
          <button
            type="button"
            onClick={() => setPicks({})}
            className="flex cursor-pointer items-center gap-[6px] rounded-full border border-[var(--border-strong)] px-[12px] py-[5px] text-[12px] font-semibold text-ink-soft transition-colors hover:text-ink"
          >
            <RotateCcw size={13} strokeWidth={2} />
            {t("Try again")}
          </button>
        )}
      </div>
    </div>
  );
}
