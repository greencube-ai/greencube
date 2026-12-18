import { currentLanguage } from "../../i18n";

// What's inside an update: up to three things, one line and a drawing each.
// The present (before it downloads) reads them from the release's notes; the
// What's new card (after) from whatsNew.ts. ONLY MEASURED THINGS go in here:
// a speed or quality line ships with GreenCube's own before/after number.

export type HighlightIcon = "look" | "water" | "cards" | "faster" | "draw";

export interface Highlight {
  icon: HighlightIcon;
  title: string;
  text: string;
  /** A ready prompt "Try it" puts in the box (never sent by itself). */
  tryPrompt?: string;
}

/**
 * The release's notes (latest.json "notes"), when the release wrote them as
 * JSON: {"size_bytes": 36819648, "highlights": {"en": [...], "es": [...]}}.
 * Plain text, or a language the release didn't write, falls back to English,
 * then to no list at all: the present still opens.
 */
export function parseReleaseNotes(body: string | undefined): { highlights: Highlight[]; sizeBytes: number | null } {
  try {
    const notes = JSON.parse(body ?? "");
    const byLanguage = notes?.highlights ?? {};
    const list: unknown = byLanguage[currentLanguage()] ?? byLanguage.en ?? [];
    const highlights = Array.isArray(list)
      ? list
          .filter((h): h is Highlight => !!h && typeof h.title === "string" && typeof h.text === "string")
          .slice(0, 3)
      : [];
    const sizeBytes = typeof notes?.size_bytes === "number" && notes.size_bytes > 0 ? notes.size_bytes : null;
    return { highlights, sizeBytes };
  } catch {
    return { highlights: [], sizeBytes: null };
  }
}

export function HighlightDrawing({ icon }: { icon: HighlightIcon }) {
  const INK = "#3A3936";
  switch (icon) {
    case "look":
      return (
        <svg viewBox="0 0 40 30" className="block h-[30px]" aria-hidden="true">
          <g fill="none" stroke={INK} strokeWidth="2" strokeLinecap="round">
            <rect x="3" y="4" width="34" height="22" rx="3" fill="#F4ECD6" />
            <path d="M9 12 h14 M9 18 h20" />
          </g>
          <circle cx="31" cy="11" r="3" fill="#FA9F75" />
        </svg>
      );
    case "water":
      return (
        <svg viewBox="0 0 40 30" className="block h-[30px]" aria-hidden="true">
          <path d="M20 3 C26 12 30 16 30 20 a10 8 0 0 1-20 0 c0-4 4-8 10-17z" fill="#9CC3E6" stroke={INK} strokeWidth="2" />
        </svg>
      );
    case "cards":
      return (
        <svg viewBox="0 0 40 30" className="block h-[30px]" aria-hidden="true">
          <g stroke={INK} strokeWidth="2">
            <rect x="4" y="7" width="20" height="16" rx="2" fill="#FAE289" transform="rotate(-8 14 15)" />
            <rect x="15" y="6" width="20" height="16" rx="2" fill="#8EABE1" />
          </g>
        </svg>
      );
    case "faster":
      return (
        <svg viewBox="0 0 40 30" className="block h-[30px]" aria-hidden="true">
          <g fill="none" stroke={INK} strokeWidth="2" strokeLinecap="round">
            <circle cx="22" cy="17" r="10" fill="#E3EBD6" />
            <path d="M22 17 l5-4" />
            <path d="M3 12 h7 M2 18 h7 M4 24 h6" />
          </g>
        </svg>
      );
    case "draw":
      return (
        <svg viewBox="0 0 40 30" className="block h-[30px]" aria-hidden="true">
          <g stroke={INK} strokeWidth="2" strokeLinejoin="round">
            <path d="M6 26 L16 8 L26 26 Z" fill="#FA9F75" />
            <path d="M22 26 L30 14 L38 26 Z" fill="#8EA674" />
          </g>
        </svg>
      );
  }
}
