import { useEffect, useRef, useState } from "react";
import { check } from "@tauri-apps/plugin-updater";
import { relaunch } from "@tauri-apps/plugin-process";
import {
  isPermissionGranted,
  requestPermission,
  sendNotification,
} from "@tauri-apps/plugin-notification";
import { t } from "../i18n";
import Present from "./update/Present";
import TurtleMood from "./brand/TurtleMood";
import TurtleRunner from "./brand/TurtleRunner";
import { HighlightDrawing, parseReleaseNotes, type Highlight } from "./update/Highlights";

// Fire a native OS toast (the bottom-right laptop notification), requesting
// permission the first time. Silent no-op if the user declined.
async function notifyOs(title: string, body: string) {
  try {
    let granted = await isPermissionGranted();
    if (!granted) granted = (await requestPermission()) === "granted";
    if (granted) sendNotification({ title, body });
  } catch {
    /* notifications unavailable — the in-app banner still shows */
  }
}

// Update UI. On launch it asks the updater endpoint
// (models.greencube.app/updates/latest.json) whether a newer signed build
// exists. Stays completely silent (renders nothing) when the app is up to date,
// offline, or the endpoint isn't reachable — so a failed check never disrupts a
// normal session.
//
// IT ASKS BEFORE IT DOWNLOADS. This used to fetch and install by itself and
// only then say so, which meant the app quietly consumed someone's bandwidth
// and modified itself while they were mid-conversation — on a metered
// connection, or a slow one already struggling to run the model, that is a
// thing done TO them. "GreenCube is updating" is also exactly the sort of
// unexplained activity that makes a privacy-first app look like it is up to
// something.
//
// Declining is "After this chat": it asks again when they start a new chat, or
// on the next launch, never twice in the same chat.
//
// Drawn as a present (design 11, approved 2026-11-09): what's inside and the
// real size, then the box unwrapping while it downloads (they keep chatting),
// then the lid popping off when it's ready.
type Phase = "checking" | "none" | "offered" | "snoozed" | "downloading" | "ready" | "failed" | "error";

/** App says a new chat started: a snoozed update may ask again. */
export const NEW_CHAT_STARTED = "gc-new-chat";

/// Settings asks for a check with the first event and hears the outcome on the second.
export const CHECK_FOR_UPDATE = "greencube-check-update";
export const UPDATE_CHECKED = "greencube-update-checked";

export default function UpdateBanner() {
  const [phase, setPhase] = useState<Phase>("checking");
  const [version, setVersion] = useState("");
  const [received, setReceived] = useState(0);
  const [total, setTotal] = useState(0);
  const [notes, setNotes] = useState<{ highlights: Highlight[]; sizeBytes: number | null }>({ highlights: [], sizeBytes: null });
  // The pending update, held until the person says yes. A ref rather than
  // state: it is a handle to act on, not something the UI renders.
  const pending = useRef<Awaited<ReturnType<typeof check>> | null>(null);

  useEffect(() => {
    // Local release builds still have PROD semantics, so they need an explicit
    // escape hatch for QA when a newer published build would replace them.
    if (import.meta.env.DEV || import.meta.env.VITE_DISABLE_AUTO_UPDATE === "1") return;
    let cancelled = false;
    (async () => {
      try {
        const update = await check();
        if (cancelled) return;
        if (!update) {
          setPhase("none");
          return;
        }
        pending.current = update;
        setVersion(update.version);
        setNotes(parseReleaseNotes(update.body));
        setPhase("offered");
      } catch (err) {
        // Offline, no endpoint yet, or a transient failure — never block the app.
        console.warn("[updater] check skipped:", err);
        if (!cancelled) setPhase("none");
      }
    })();
    return () => {
      cancelled = true;
    };
  }, []);

  // Asked from Settings: someone who said "Not now" can change their mind
  // without restarting the app.
  useEffect(() => {
    const onAsked = async () => {
      let outcome: "found" | "latest" | "failed" = "failed";
      try {
        const update = await check();
        if (update) {
          pending.current = update;
          setVersion(update.version);
          setNotes(parseReleaseNotes(update.body));
          setPhase("offered");
          outcome = "found";
        } else {
          outcome = "latest";
        }
      } catch (err) {
        console.warn("[updater] check failed:", err);
      }
      window.dispatchEvent(new CustomEvent(UPDATE_CHECKED, { detail: outcome }));
    };
    window.addEventListener(CHECK_FOR_UPDATE, onAsked);
    return () => window.removeEventListener(CHECK_FOR_UPDATE, onAsked);
  }, []);

  // "After this chat": ask again once a new chat starts.
  useEffect(() => {
    if (phase !== "snoozed") return;
    const again = () => setPhase("offered");
    window.addEventListener(NEW_CHAT_STARTED, again);
    return () => window.removeEventListener(NEW_CHAT_STARTED, again);
  }, [phase]);

  async function installNow() {
    const update = pending.current;
    if (!update) return;
    setPhase("downloading");
    try {
      let got = 0;
      await update.downloadAndInstall((event) => {
        if (event.event === "Started") {
          setTotal(event.data.contentLength ?? 0);
        } else if (event.event === "Progress") {
          got += event.data.chunkLength;
          setReceived(got);
        }
      });
      setPhase("ready");
      void notifyOs(t("GreenCube update ready"), t("Version {version} is installed — restart to finish.", { version: update.version }));
    } catch (err) {
      // A failed update must never cost someone their session, and must not
      // vanish silently either (it used to): say so, offer it again later.
      console.warn("[updater] install failed:", err);
      setPhase("failed");
    }
  }

  if (phase === "none" || phase === "checking" || phase === "error" || phase === "snoozed") return null;

  const sizeMb = (bytes: number) => Math.max(1, Math.round(bytes / 1e6));

  // Unwrapping, ready, or it didn't finish: a card in the middle of the screen,
  // not a modal, so they keep chatting while it downloads.
  if (phase === "downloading" || phase === "ready" || phase === "failed") {
    const pct = total > 0 ? Math.min(100, (received / total) * 100) : 0;
    return (
      <div className="pointer-events-none fixed inset-0 z-[9999] flex items-center justify-center">
        <div className="pointer-events-auto flex w-[540px] max-w-[calc(100%-32px)] items-center gap-4 rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] px-[22px] py-[18px] shadow-[var(--shadow-md)] animate-fade-up">
          <div className="w-[78px] flex-none">
            {phase === "ready" ? (
              <Present width={78} open />
            ) : phase === "failed" ? (
              <TurtleMood mood="sad" width={78} />
            ) : (
              <Present width={78} shaking />
            )}
          </div>
          <div className="min-w-0 flex-1 text-[13px]">
            {phase === "downloading" && (
              <>
                <b className="block text-[15px] font-semibold text-ink">{t("Unwrapping your update…")}</b>
                <div className="relative mt-1 h-14">
                  <div className="absolute inset-x-0 bottom-1 h-1 rounded bg-[var(--surface-sunken)]" />
                  <div
                    className="absolute bottom-1 left-0 h-1 rounded bg-[var(--m-sage)] transition-[width] duration-300"
                    style={{ width: `${pct}%` }}
                  />
                  <div
                    className="absolute bottom-1 -translate-x-[70%] transition-[left] duration-300"
                    style={{ left: `${Math.max(9, pct)}%` }}
                  >
                    <TurtleRunner width={58} />
                  </div>
                </div>
                <div className="text-[11.5px] tabular-nums text-ink-soft">
                  {total > 0
                    ? t("{done} of {total} MB · keep chatting", { done: sizeMb(received), total: sizeMb(total) })
                    : t("Starting… keep chatting")}
                </div>
              </>
            )}
            {phase === "ready" && (
              <>
                <b className="block text-[15px] font-semibold text-ink">{t("Your update is ready")}</b>
                <div className="mt-1 text-[11.5px] text-ink-soft">
                  {t("It opens when GreenCube restarts, and you come back to this chat.")}
                </div>
                <div className="mt-2.5 flex gap-2">
                  <button
                    type="button"
                    onClick={() => void relaunch()}
                    className="cursor-pointer rounded-xl border-0 bg-ink-rich px-3.5 py-[7px] text-[13px] text-white"
                  >
                    {t("Restart now")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPhase("none")}
                    className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-3 py-[7px] text-[12.5px] text-ink-soft"
                  >
                    {t("Next time I open GreenCube")}
                  </button>
                </div>
              </>
            )}
            {phase === "failed" && (
              <>
                <b className="block text-[15px] font-semibold text-ink">{t("The update didn't finish")}</b>
                <div className="mt-1 text-[11.5px] text-ink-soft">
                  {t("Nothing changed, and your chats are safe. It will ask again next time you open GreenCube.")}
                </div>
                <div className="mt-2.5 flex gap-2">
                  <button
                    type="button"
                    onClick={() => void installNow()}
                    className="cursor-pointer rounded-xl border-0 bg-ink-rich px-3.5 py-[7px] text-[13px] text-white"
                  >
                    {t("Try again")}
                  </button>
                  <button
                    type="button"
                    onClick={() => setPhase("none")}
                    className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-3 py-[7px] text-[12.5px] text-ink-soft"
                  >
                    {t("Later")}
                  </button>
                </div>
              </>
            )}
          </div>
        </div>
      </div>
    );
  }

  // The present: asked on launch (or from Settings), in the middle of the screen.
  return (
    <div className="fixed inset-0 z-[9999] flex items-center justify-center bg-[rgba(31,27,22,.30)] px-6">
      <div
        role="dialog"
        aria-modal="true"
        className="w-[470px] max-w-full overflow-hidden rounded-[22px] border border-[var(--border)] bg-[var(--surface-card)] px-[26px] pb-[22px] pt-3.5 text-center shadow-[0_30px_70px_rgba(26,34,29,.22)] animate-fade-up"
      >
        <div className="flex items-end justify-center">
          <div className="-mb-1.5">
            <TurtleMood mood="calm" width={116} />
          </div>
          <div className="-ml-[30px] mb-1.5">
            <Present width={92} />
          </div>
        </div>
        <div className="mt-1.5 text-[10.5px] font-semibold uppercase tracking-[.08em] text-[var(--m-sage-deep)]">
          {t("Something new for you")}
        </div>
        <h2 className="m-0 mt-1.5 text-[27px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {t("A new GreenCube is ready")}
        </h2>
        {notes.highlights.length > 0 && (
          <>
            <p className="mx-auto mt-1 max-w-[380px] text-[13.5px] text-ink-soft">{t("Here's what's inside:")}</p>
            <div
              className="mb-3.5 mt-4 grid gap-2 text-left"
              style={{ gridTemplateColumns: `repeat(${notes.highlights.length}, 1fr)` }}
            >
              {notes.highlights.map((h) => (
                <div key={h.title} className="rounded-[13px] border border-[var(--border)] bg-white px-2.5 pb-[9px] pt-2.5 text-[12.5px] leading-snug">
                  <div className="mb-1.5">
                    <HighlightDrawing icon={h.icon} />
                  </div>
                  <b className="mb-0.5 block text-[12.5px] font-semibold text-ink">{h.title}</b>
                  <span className="text-[11.5px] text-ink-soft">{h.text}</span>
                </div>
              ))}
            </div>
          </>
        )}
        <div
          className="mt-3 inline-flex items-center gap-1.5 rounded-full px-3 py-1.5 text-[12px] text-[var(--m-sage-deep)]"
          style={{ background: "color-mix(in srgb, var(--m-sage) 14%, transparent)" }}
        >
          ✓ {t("Your chats, memories and engine stay exactly as they are")}
        </div>
        <div className="mt-4 flex justify-center gap-2">
          <button
            type="button"
            autoFocus
            onClick={() => void installNow()}
            className="cursor-pointer rounded-xl border-0 bg-ink-rich px-5 py-2.5 text-[14px] text-white"
          >
            {t("Open it")}
          </button>
          <button
            type="button"
            onClick={() => setPhase("snoozed")}
            className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-4 py-2.5 text-[13.5px] text-ink-soft"
          >
            {t("After this chat")}
          </button>
        </div>
        <div className="mt-2.5 text-[11.5px] text-ink-faint">
          {notes.sizeBytes ? `${sizeMb(notes.sizeBytes)} MB · ` : ""}
          {t("version {version}", { version })}
        </div>
      </div>
    </div>
  );
}
