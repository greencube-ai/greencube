import { t } from "../i18n";

// The first thing to try (approved 2026-11-08): picked during setup's download,
// waiting in the box when GreenCube opens, and shown as three big cards on the
// home screen until the person's first message. Full prompts, ready to send.

const PICKED_KEY = "greencube.firstTry";
const SENT_KEY = "greencube.firstMessageSent";

export type FirstTryKind = "deck" | "cards" | "drawing";

export function firstTryCards(): { kind: FirstTryKind; title: string; prompt: string; color: string }[] {
  return [
    { kind: "deck", title: t("A slide deck"), prompt: t("Make a 5-slide presentation on the history of video games."), color: "var(--m-tangerine)" },
    { kind: "cards", title: t("Flashcards"), prompt: t("Make flashcards of the 8 planets, with one mind-blowing fact each."), color: "var(--m-jasmine)" },
    { kind: "drawing", title: t("Explained with a drawing"), prompt: t("Explain how a volcano erupts, with a drawing."), color: "var(--m-sage)" },
  ];
}

export function rememberPickedPrompt(prompt: string): void {
  try {
    localStorage.setItem(PICKED_KEY, prompt);
  } catch {
    /* storage unavailable: the home cards still show */
  }
}

export function hasPickedPrompt(): boolean {
  try {
    return !!localStorage.getItem(PICKED_KEY);
  } catch {
    return false;
  }
}

/** The prompt picked in setup. Kept until the first message, so the tour can
 *  say it's waiting and a restart still finds it in the box. */
export function pickedPrompt(): string | null {
  try {
    return localStorage.getItem(PICKED_KEY);
  } catch {
    return null;
  }
}

/** Setup tells the home screen, already open behind it, to fill the box. */
export const FIRST_TRY_READY_EVENT = "gc-first-try-ready";

/** "Try it" on the What's new card: put this prompt in the box (not sent). */
export const TRY_PROMPT_EVENT = "gc-try-prompt";

/** The cards are a beginning: gone for good after the first message. */
export function firstMessageSent(): boolean {
  try {
    return localStorage.getItem(SENT_KEY) === "1";
  } catch {
    return true;
  }
}

export function markFirstMessageSent(): void {
  try {
    localStorage.setItem(SENT_KEY, "1");
    localStorage.removeItem(PICKED_KEY);
  } catch {
    /* storage unavailable: the cards may show again, nothing breaks */
  }
}

const MADE_ON_PC_KEY = "greencube.madeOnPcShown";

/** "Made on this PC in N s" shows under the very first offline answer, once. */
export function madeOnPcShown(): boolean {
  try {
    return localStorage.getItem(MADE_ON_PC_KEY) === "1";
  } catch {
    return true;
  }
}

export function markMadeOnPcShown(): void {
  try {
    localStorage.setItem(MADE_ON_PC_KEY, "1");
  } catch {
    /* storage unavailable: it may show once more, nothing breaks */
  }
}
