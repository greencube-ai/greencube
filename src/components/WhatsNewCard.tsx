import { useEffect, useState } from "react";
import { getVersion } from "@tauri-apps/api/app";
import { InlineMarkdown } from "./Markdown";
import { EARLIER, WHATS_NEW, olderVersion } from "../whatsNew";
import { hasSeenTour } from "./OnboardingTour";
import { t } from "../i18n";
import Present from "./update/Present";
import { HighlightDrawing } from "./update/Highlights";
import { TRY_PROMPT_EVENT } from "../lib/firstTry";
import ThemeChoice, { markThemeIntroSeen, themeIntroSeen } from "../themes/ThemeChoice";

// Renamed from "greencube.whatsNew.seenVersion": the first 0.1.39 test build
// wrote that key without showing the card, so the old name would hide it forever
// on the one machine that ran that build.
const SEEN_VERSION_KEY = "greencube.whatsNew.lastSeenVersion";

// Read once, when the app starts — before a first-time user can finish the tour
// and set the flag. Set at startup means this install was used before this
// launch, so a missing seen-version is an update from a build that predates the
// card (0.1.38 and earlier), not a fresh install.
const USED_BEFORE_THIS_LAUNCH = hasSeenTour();

function readSeenVersion(): string | null {
  try {
    return localStorage.getItem(SEEN_VERSION_KEY);
  } catch {
    return null; // storage unavailable: treat as never seen, and never save
  }
}

function rememberSeenVersion(version: string): void {
  try {
    localStorage.setItem(SEEN_VERSION_KEY, version);
  } catch {
    // Storage unavailable. The card may appear again next launch; that is a far
    // smaller problem than refusing to show it at all.
  }
}

/// Shown ONCE after GreenCube updates itself, so the work in an update is not
/// invisible: before this, an update announced itself as a version number and
/// nothing else, and nobody found what had changed.
///
/// Two rules keep it from becoming a nuisance:
///   * Never on a fresh install. A first-time user gets the tour, not a list of
///     changes to an app they have never used. First launch records the version
///     silently.
///   * Never twice for the same version, and never for a version with nothing
///     worth saying (an empty list in whatsNew.ts).
export default function WhatsNewCard() {
  const [show, setShow] = useState(false);
  // Themes came in an update (Hector, 19 Nov): after the news, one more page to pick
  // a look, or that page alone when the update has no news to show this time.
  const [page, setPage] = useState<"news" | "themes">("news");
  // Versions between the one last seen and this one.
  const [skipped, setSkipped] = useState<{ version: string; headline: string }[]>([]);

  useEffect(() => {
    let cancelled = false;
    getVersion()
      .then((version) => {
        if (cancelled) return;
        const seen = readSeenVersion();
        // First run of a fresh install: remember where we are, say nothing.
        // (An update from a build without this card also has no seen-version;
        // it is told apart by the tour flag and falls through to the card.)
        if (seen === null && !USED_BEFORE_THIS_LAUNCH) {
          rememberSeenVersion(version);
          markThemeIntroSeen(); // a fresh install picks its look in the first start
          return;
        }
        const themesOnly = () => {
          if (themeIntroSeen()) return;
          setPage("themes");
          setShow(true);
        };
        if (seen === version) {
          themesOnly();
          return;
        }
        // The notes are written for a specific version; if this build is newer
        // than the notes, the update still happened — record it and stay quiet
        // rather than showing notes for the wrong version.
        // A quiet patch (0.1.51 after 0.1.50) keeps the notes it follows: shown to whoever
        // has not seen them yet (coming from 0.1.49), silent for whoever has (11-11).
        const notesNotSeen = olderVersion(seen ?? "0.0.0", WHATS_NEW.version);
        const notesApply = !olderVersion(version, WHATS_NEW.version);
        if (!notesNotSeen || !notesApply || WHATS_NEW.items.length === 0) {
          rememberSeenVersion(version);
          themesOnly();
          return;
        }
        setSkipped(seen ? EARLIER.filter((earlier) => olderVersion(seen, earlier.version)) : []);
        setShow(true);
      })
      .catch(() => {
        // Version unknown (not running under the app shell) — show nothing.
      });
    return () => {
      cancelled = true;
    };
  }, []);

  function dismiss() {
    void getVersion()
      .then(rememberSeenVersion)
      .catch(() => {});
    if (page === "news" && !themeIntroSeen()) {
      setPage("themes");
      return;
    }
    markThemeIntroSeen();
    setShow(false);
  }

  if (!show) return null;

  if (page === "themes") {
    return (
      <div className="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(20,20,18,0.28)] px-4">
        <div className="flex max-h-[86vh] w-full max-w-[640px] flex-col rounded-[22px] border border-[var(--border)] bg-[var(--surface-card)] px-[22px] pb-5 pt-5 shadow-[var(--shadow-lg)] animate-fade-up">
          <div className="text-[10.5px] font-semibold uppercase tracking-[.08em] text-[var(--m-sage-deep)]">{t("New: themes")}</div>
          <h2 className="m-0 mt-0.5 text-[23px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
            {t("Pick a look for your home screen")}
          </h2>
          <p className="mt-1.5 text-[13.5px] leading-[1.5] text-ink-soft">
            {t("It changes each time you open GreenCube. Have a favourite? Pick it. Chats always stay plain.")}
          </p>
          <div className="no-scrollbar mt-3.5 min-h-0 overflow-y-auto p-1">
            <ThemeChoice />
          </div>
          <div className="mt-4 flex shrink-0 items-center justify-between gap-3">
            <span className="text-[11.5px] text-ink-faint">{t("More looks and your own picture: Settings > You.")}</span>
            <button
              type="button"
              onClick={dismiss}
              className="cursor-pointer rounded-xl border-0 bg-ink-rich px-4 py-2 text-[13px] text-white"
            >
              {t("Done")}
            </button>
          </div>
        </div>
      </div>
    );
  }

  // Up to three things, each with a drawing; a "Try it" puts a ready prompt in
  // the box (nothing is sent until they press Enter). Design 11.
  const highlights = WHATS_NEW.highlights ?? [];

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-[rgba(20,20,18,0.28)] px-4">
      <div className="flex max-h-[80vh] w-full max-w-[600px] flex-col rounded-[22px] border border-[var(--border)] bg-[var(--surface-card)] px-[22px] pb-5 pt-5 shadow-[var(--shadow-lg)] animate-fade-up">
        <div className="flex items-center gap-3.5">
          <div className="w-[70px] flex-none">
            <Present width={70} open />
          </div>
          <div>
            <div className="text-[10.5px] font-semibold uppercase tracking-[.08em] text-[var(--m-sage-deep)]">
              {t("Just unwrapped")}
            </div>
            <h2 className="m-0 mt-0.5 text-[23px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
              {t(WHATS_NEW.headline)}
            </h2>
          </div>
        </div>

        {highlights.length > 0 ? (
          <div className="no-scrollbar mt-3.5 grid min-h-0 gap-2.5 overflow-y-auto">
            {highlights.map((h) => (
              <div key={h.title} className="flex items-center gap-3 rounded-[14px] border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-[11px] text-[13.5px]">
                <span className="w-[34px] flex-none">
                  <HighlightDrawing icon={h.icon} />
                </span>
                <span className="min-w-0 flex-1">
                  <b className="font-semibold text-ink">{t(h.title)}</b>
                  <br />
                  <span className="text-ink-soft">{t(h.text)}</span>
                </span>
                {h.tryPrompt && (
                  <button
                    type="button"
                    onClick={() => {
                      window.dispatchEvent(new CustomEvent(TRY_PROMPT_EVENT, { detail: t(h.tryPrompt!) }));
                      dismiss();
                    }}
                    className="shrink-0 cursor-pointer whitespace-nowrap rounded-full border border-[var(--border)] bg-white px-[11px] py-1 text-[12.5px] text-ink"
                  >
                    {t("Try it")}
                  </button>
                )}
              </div>
            ))}
          </div>
        ) : (
          <ul className="no-scrollbar mt-4 grid min-h-0 gap-2 overflow-y-auto">
            {WHATS_NEW.items.map((item, index) => (
              <li key={index} className="flex gap-2.5 text-[13px] leading-[1.55] text-ink-soft">
                <span aria-hidden="true" className="mt-[8px] h-[5px] w-[5px] shrink-0 rounded-full bg-[var(--accent)]" />
                <span>
                  <InlineMarkdown content={t(item)} />
                </span>
              </li>
            ))}
          </ul>
        )}

        {skipped.length > 0 && (
          <div className="mt-4 shrink-0 border-t border-[var(--divider)] pt-3 text-[12px] leading-[1.5] text-ink-faint">
            <div>{t("Also since you last updated:")}</div>
            {skipped.map((earlier) => (
              <div key={earlier.version}>
                {earlier.version} — {t(earlier.headline)}
              </div>
            ))}
          </div>
        )}
        <div className="mt-4 flex shrink-0 items-center justify-between gap-3">
          <span className="text-[11.5px] text-ink-faint">{highlights.some((h) => h.tryPrompt) ? t("Try it puts a ready prompt in the box. Nothing is sent until you press Enter.") : ""}</span>
          <button
            type="button"
            onClick={dismiss}
            className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-4 py-2 text-[13px] text-ink"
          >
            {t("Got it")}
          </button>
        </div>
      </div>
    </div>
  );
}
