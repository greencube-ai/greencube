import { useCallback, useEffect, useLayoutEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { HardwareProfile } from "../types";
import type { Section } from "../lib/sections";
import { t, msg } from "../i18n";
import { hasPickedPrompt } from "../lib/firstTry";

// First-run tour: a spotlight on each real place, one or two short lines, and
// Next. Three steps since 2026-11-08 (design 05): the box, Offline/Online, and
// one look at the sidebar. It used to walk 11 places (Code, Images, Artifacts
// and four Settings pages) before anyone had asked anything; engine, speed,
// memory and help are where people look when they need them.
//
// Scripted text, deliberately: it runs before any engine is loaded.

type SettingsTab = "general" | "models" | "admin" | "apps" | "memory" | "ai" | "machine" | "code" | "account" | "help";

interface Beat {
  /** DOM ids to light up; the first one found wins. None = centred. */
  target?: string[];
  /** Open this section first, so the words land on the thing itself. */
  section?: Section;
  title: string;
  /** One short sentence. Two at most. */
  text: string;
}

const BEATS: Beat[] = [
  {
    target: ["tour-composer"],
    section: "chat",
    title: msg("Ask anything here"),
    text: msg("Write what you want, or press Enter on a ready one. Add files or photos with +."),
  },
  {
    // Two ids: the switch sits on the home view and on an open chat.
    target: ["tour-online-home", "tour-online"],
    section: "chat",
    title: msg("Offline or Online"),
    text: msg("Offline is private and quickest. Turn Online on for today's news, prices or weather."),
  },
  {
    target: ["app-sidebar"],
    section: "chat",
    title: msg("Everything else is here"),
    text: msg("Code builds apps and games, Images draws pictures, Artifacts keeps what it made for you. Your engine and help are in Settings."),
  },
];

// The first step says so when the thing they picked during setup is waiting.
const FIRST_BEAT_WITH_PICK = msg("The one you picked is ready. Press Enter to see it, or write your own. Add files or photos with +.");

const STORAGE_KEY = "gc_tour_seen";
const MAX_MEASURE_ATTEMPTS = 30;
/** Room kept for the words: the longest step in the longest language. */
const BUBBLE_HEIGHT = 200;

interface Rect {
  top: number;
  left: number;
  width: number;
  height: number;
}

function measure(id: string): Rect | null {
  const el = document.getElementById(id);
  if (!el) return null;
  const r = el.getBoundingClientRect();
  if (r.width === 0 && r.height === 0) return null;
  return { top: r.top, left: r.left, width: r.width, height: r.height };
}

function sameRect(a: Rect | null, b: Rect | null): boolean {
  if (!a || !b) return a === b;
  return a.top === b.top && a.left === b.left && a.width === b.width && a.height === b.height;
}

// Seen-state lives in the database, not localStorage. The webview keeps
// localStorage beside the install, so reinstalling or repairing a bad update
// made someone who has used GreenCube for months sit through the whole
// unskippable welcome again. localStorage is still read once, so anybody who
// saw the tour before this change is not shown it a second time.
export async function hasSeenTour(): Promise<boolean> {
  try {
    if (localStorage.getItem(STORAGE_KEY) === "1") return true;
  } catch {
    // Storage unavailable; the database is the real answer anyway.
  }
  try {
    return await invoke<boolean>("welcome_was_seen");
  } catch {
    // If we cannot tell, do not trap someone in an unskippable tour.
    return true;
  }
}

export function markTourSeen(): void {
  try {
    localStorage.setItem(STORAGE_KEY, "1");
  } catch {
    // Storage unavailable — the database below is what matters.
  }
  void invoke("mark_welcome_seen").catch(() => {});
}

// "16 GB of memory and a graphics card with 8 GB" — their machine, in words
// they'd use. Never a tier name, never a verdict, and no number we did not
// actually read off this computer.
export function describeMachine(hardware: HardwareProfile | null): string {
  if (!hardware || hardware.total_ram_gb <= 0) {
    return t("whatever you've got in there");
  }
  if (hardware.gpu_vram_gb > 0) {
    return t("{memory} GB of memory and a graphics card with {card} GB", { memory: hardware.total_ram_gb, card: hardware.gpu_vram_gb });
  }
  return t("{memory} GB of memory, no graphics card", { memory: hardware.total_ram_gb });
}

export default function OnboardingTour({
  onDone,
  onNavigate,
  onCloseSettings,
}: {
  onDone: () => void;
  /** Open a section of the app so the words land on the thing itself. */
  onNavigate?: (section: Section) => void;
  /** Kept for callers; no step opens Settings any more. */
  onOpenSettings?: (tab: SettingsTab) => void;
  /** Close Settings when the tour moves back out of it. */
  onCloseSettings?: () => void;
}) {
  const [beatIndex, setBeatIndex] = useState(0);
  const [rect, setRect] = useState<Rect | null>(null);

  const beat = BEATS[beatIndex];
  const isLast = beatIndex + 1 === BEATS.length;

  // Walk to the room before talking about it. Guarded so a build without Code
  // simply stays where it is instead of navigating nowhere.
  useEffect(() => {
    onCloseSettings?.();
    if (beat.section) onNavigate?.(beat.section);
  }, [beat.section, beatIndex, onNavigate, onCloseSettings]);

  const finish = useCallback(() => {
    markTourSeen();
    onDone();
  }, [onDone]);

  const goNext = useCallback(() => {
    setBeatIndex((index) => {
      if (index + 1 >= BEATS.length) {
        finish();
        return index;
      }
      return index + 1;
    });
  }, [finish]);

  // Find what this beat points at, if anything. A beat whose target is missing
  // — the water line before you have asked anything, Code on a build without
  // it — keeps its words and simply stands in the middle, rather than being
  // skipped. The words are the point; the spotlight is decoration.
  useLayoutEffect(() => {
    if (!beat.target) {
      setRect(null);
      return;
    }
    let cancelled = false;
    let raf = 0;
    let attempts = 0;
    const find = () => beat.target!.map(measure).find((r) => r !== null) ?? null;

    // Looked at on every frame while the tour is open: the chat box is still
    // growing and sliding in when the first step appears, and a box measured
    // once stayed smaller than the real one.
    const follow = () => {
      if (cancelled) return;
      const found = find();
      attempts = found ? 0 : attempts + 1;
      if (found || attempts >= MAX_MEASURE_ATTEMPTS) {
        setRect((now) => (sameRect(now, found) ? now : found));
      }
      raf = requestAnimationFrame(follow);
    };

    follow();
    return () => {
      cancelled = true;
      cancelAnimationFrame(raf);
    };
  }, [beat.target, beatIndex]);

  useEffect(() => {
    function onKey(event: KeyboardEvent) {
      if (event.key === "Enter" || event.key === "ArrowRight" || event.key === " ") {
        event.preventDefault();
        goNext();
      }
      // Three short steps, with Skip on the card; Escape skips too.
      if (event.key === "Escape") finish();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [goNext, finish]);

  const pad = 10;
  const spot = rect
    ? {
        top: rect.top - pad,
        left: rect.left - pad,
        width: rect.width + pad * 2,
        height: rect.height + pad * 2,
      }
    : null;

  // Where the cube stands. Beside whatever it is pointing at, and in the middle
  // of the room when it is just talking.
  const bubbleWidth = 340;
  const margin = 24;
  let bubbleStyle: React.CSSProperties;
  if (spot) {
    const sidebar = document.getElementById("app-sidebar");
    const sidebarRight = sidebar?.getBoundingClientRect().right ?? 60;
    const beside = Math.max(spot.left + spot.width + 28, sidebarRight + 28);
    const furthestLeft = window.innerWidth - bubbleWidth - margin;
    const lowest = window.innerHeight - BUBBLE_HEIGHT - margin;
    if (beside <= furthestLeft) {
      bubbleStyle = { top: Math.min(Math.max(spot.top - 20, margin), lowest), left: beside, width: bubbleWidth };
    } else {
      // No room beside it: under it, or above it, never on top of it.
      const under = spot.top + spot.height + 16;
      const top = under <= lowest ? under : Math.max(spot.top - BUBBLE_HEIGHT - 16, margin);
      bubbleStyle = { top, left: Math.min(Math.max(spot.left, margin), furthestLeft), width: bubbleWidth };
    }
  } else {
    bubbleStyle = {
      top: "50%",
      left: "50%",
      width: bubbleWidth,
      transform: "translate(-50%, -50%)",
    };
  }

  const glide =
    "top 520ms var(--ease-spring), left 520ms var(--ease-spring), width 520ms var(--ease-spring), height 520ms var(--ease-spring)";

  return (
    <div className="fixed inset-0 z-[80]" role="dialog" aria-label={t("Welcome to GreenCube")}>
      {/* The room dims. With nothing to point at, it dims evenly. */}
      {spot ? (
        <>
          <div
            className="absolute rounded-[36px]"
            style={{
              top: spot.top,
              left: spot.left,
              width: spot.width,
              height: spot.height,
              boxShadow: "0 0 0 9999px rgba(20, 18, 14, 0.62)",
              transition: glide,
            }}
          />
          <div
            className="absolute rounded-[36px] pointer-events-none animate-tour-pulse"
            style={{
              top: spot.top,
              left: spot.left,
              width: spot.width,
              height: spot.height,
              boxShadow: "0 0 0 2px var(--accent), 0 0 26px 6px var(--accent-tint-strong)",
              transition: glide,
            }}
          />
        </>
      ) : (
        <div className="absolute inset-0" style={{ background: "rgba(20, 18, 14, 0.62)" }} />
      )}

      <div
        className="absolute"
        style={{ ...bubbleStyle, transition: spot ? "top 520ms var(--ease-spring), left 520ms var(--ease-spring)" : undefined }}
      >
        <div>
          <div
            className="rounded-2xl bg-[var(--surface-card)] p-5"
            style={{ boxShadow: "var(--shadow-lg)" }}
          >
            <div key={beatIndex} className="animate-fade-up">
              <div className="text-[17px] text-ink" style={{ fontFamily: "var(--serif)" }}>{t(beat.title)}</div>
              <p className="mt-1.5 text-[13.5px] leading-relaxed text-ink-soft">
                {t(beatIndex === 0 && hasPickedPrompt() ? FIRST_BEAT_WITH_PICK : beat.text)}
              </p>
            </div>

            <div className="mt-4 flex items-center justify-between">
              <div className="flex items-center gap-1.5">
                {BEATS.map((_, index) => (
                  <div
                    key={index}
                    className={`h-1.5 rounded-full transition-all duration-300 ${
                      index === beatIndex
                        ? "w-[18px] bg-[var(--accent)]"
                        : index < beatIndex
                          ? "w-1.5 bg-[var(--accent)] opacity-50"
                          : "w-1.5 bg-[var(--border)]"
                    }`}
                  />
                ))}
              </div>
              <div className="flex items-center gap-3">
                {!isLast && (
                  <button
                    type="button"
                    onClick={finish}
                    className="cursor-pointer border-0 bg-transparent p-0 text-[12.5px] text-ink-soft hover:text-ink"
                  >
                    {t("Skip")}
                  </button>
                )}
                <button
                  type="button"
                  onClick={goNext}
                  // Deliberately NOT autofocused: the window key handler below
                  // already advances on Enter/Space, and a focused button would
                  // take the same keypress as a click, skipping two beats.
                  className="cursor-pointer rounded-xl border-0 bg-ink-rich px-5 py-2 text-[12.5px] text-white transition-spring hover:brightness-110 active:brightness-95"
                  style={{ boxShadow: "var(--shadow-sm)" }}
                >
                  {isLast ? t("Let's go") : t("Next")}
                </button>
              </div>
            </div>
          </div>
        </div>
      </div>
    </div>
  );
}
