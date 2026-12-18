// What changed in this version, in the words someone who uses GreenCube would
// use. Shown once after an update (see WhatsNewCard) — never on a fresh
// install, where it would be a list of changes to an app they have never seen.
//
// Keep it SHORT and about them: what they can do now that they could not do
// before, or what stopped being annoying. No internal names, no commit talk.
// If a version changes nothing worth their attention, leave the list empty and
// nothing is shown.

import { msg } from "./i18n";
import type { Highlight } from "./components/update/Highlights";

export interface WhatsNewEntry {
  version: string;
  headline: string;
  items: string[];
  /** Up to three, shown with drawings (and "Try it" when there is a prompt).
   *  ONLY measured things: a speed or quality line needs GreenCube's own
   *  before/after number. Each text goes through msg() so it is translated. */
  highlights?: Highlight[];
}

export const WHATS_NEW: WhatsNewEntry = {
  version: "0.1.55",
  headline: msg("Talk to it, code with it, and sign in with any email"),
  items: [
    msg("**Talk to GreenCube.** Press the mic and speak instead of typing, on engines that can hear. Any answer can be read aloud, and your voice never leaves your PC."),
    msg("**Your coding agent, on your PC.** The Code tab sets up OpenCode, Pi or your own coding agent to run on a model on this PC."),
    msg("**Sign in with any email.** We email you a 6-digit code to type in. No password to remember."),
    msg("**Longer chats on laptops.** GreenCube now sizes the chat's memory to what your PC really has free, and fits models better on graphics cards, even two of them."),
    msg("**Slide decks on every PC.** The smallest laptops can now make slide decks too."),
  ],
};

/// Earlier versions' headlines, newest first: someone who skipped versions
/// (0.1.43 straight to 0.1.46) is told what else changed since they last
/// updated, one line each. Move WHATS_NEW here when writing the next one.
export const EARLIER: { version: string; headline: string }[] = [
  { version: "0.1.54", headline: msg("Up to 2x faster replies, smarter models, and bring your own") },
  { version: "0.1.53", headline: msg("Easier to ask, however you type it") },
  { version: "0.1.52", headline: msg("Your email, WhatsApp and files, handled on your PC") },
  { version: "0.1.50", headline: msg("Cards that change the way you ask") },
  { version: "0.1.49", headline: msg("Drawings that teach, and files read to the end") },
  { version: "0.1.48", headline: msg("Websites in about a minute, and real drawings") },
  { version: "0.1.47", headline: msg("Meet the turtle, and flashcards worth studying") },
  { version: "0.1.46", headline: msg("Online answers that read the whole page") },
  { version: "0.1.45", headline: msg("Online answers you can trust, and pictures that just work") },
  { version: "0.1.44", headline: msg("Slides that look great, and answers from your files") },
  { version: "0.1.43", headline: msg("Easier to read, and it knows more") },
  { version: "0.1.42", headline: msg("Better answers, in your language") },
];

/// Whether version `a` is older than `b` ("0.1.43" < "0.1.45").
export function olderVersion(a: string, b: string): boolean {
  const parts = (v: string) => v.split(".").map((n) => parseInt(n, 10) || 0);
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    if ((x[i] ?? 0) !== (y[i] ?? 0)) return (x[i] ?? 0) < (y[i] ?? 0);
  }
  return false;
}
