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
  version: "0.1.54",
  headline: msg("Up to 2x faster replies, smarter models, and bring your own"),
  items: [
    msg("**Up to 2x faster on laptops.** Everyday replies run up to 2x faster (and up to 3x faster when editing code or rewriting text), with twice the chat memory on laptops."),
    msg("**Instant restarts.** GreenCube saves its warmed-up memory locally so reopening the app is ready in milliseconds."),
    msg("**Smarter models for every PC.** Better engines matched to your graphics card (from 6 GB to 24 GB cards), upgraded automatically with old files cleaned up for you."),
    msg("**Bring your own model.** Pick any .gguf file on your PC, browse the full catalog, or reuse engines from LM Studio, Ollama, Jan or GPT4All — no accounts needed."),
    msg("**No more surprise interruptions.** Study files and textbooks are never falsely blocked, and normal questions never pull random old files from your hard drive."),
  ],
};

/// Earlier versions' headlines, newest first: someone who skipped versions
/// (0.1.43 straight to 0.1.46) is told what else changed since they last
/// updated, one line each. Move WHATS_NEW here when writing the next one.
export const EARLIER: { version: string; headline: string }[] = [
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
