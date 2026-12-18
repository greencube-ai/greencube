import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t } from "../i18n";

type LowMemory = { engine: string; free_gb: number; needed_gb: number };

// Told when an engine is bigger than the memory free as it loads. It still
// runs (the rest is paged), but slowly, and with a browser and an editor open
// Mellum closed the app halfway through a build (robot, 2026-10-28). So the
// person hears it plainly and gets the way out: a smaller engine.
export default function LowMemoryNotice({ onSwitchEngine }: { onSwitchEngine: () => void }) {
  const [note, setNote] = useState<LowMemory | null>(null);

  useEffect(() => {
    const unlisteners: (() => void)[] = [];
    let cancelled = false;
    const keep = (fn: () => void) => {
      if (cancelled) fn();
      else unlisteners.push(fn);
    };
    // An engine loaded at startup warned before this listened.
    invoke<LowMemory | null>("take_low_memory_warning")
      .then((n) => {
        if (!cancelled && n) setNote(n);
      })
      .catch(() => {});
    listen<LowMemory>("low-memory", (e) => {
      setNote(e.payload);
      invoke("take_low_memory_warning").catch(() => {});
    }).then(keep);
    // Another engine answering: the warning is about one no longer in use.
    listen<string>("chat-model", (e) => {
      setNote((current) => (current && !e.payload.includes(current.engine) ? null : current));
    }).then(keep);
    // An answer written: the engine loaded and runs, and the notice had its say.
    // It stayed up over a whole conversation the engine was answering (Hector,
    // 19 Nov: "if the model is loaded, that popup has to disappear").
    listen("chat-done", () => setNote(null)).then(keep);
    // The engine list opening: the person is doing what the notice says, and
    // in the Code tab the list ran under it whatever its layer (robot,
    // 2026-10-28).
    const close = () => setNote(null);
    window.addEventListener("gc-engine-menu-open", close);
    unlisteners.push(() => window.removeEventListener("gc-engine-menu-open", close));
    return () => {
      cancelled = true;
      unlisteners.forEach((fn) => fn());
    };
  }, []);

  if (!note) return null;

  // Under menus (z-10): the engine menu opens upward and reached under the
  // notice, so "pick another engine" was blocked by the notice saying to
  // (robot, 2026-10-28).
  return (
    <div className="fixed top-4 left-1/2 z-10 w-[calc(100%-32px)] max-w-[460px] -translate-x-1/2">
      <div
        role="alert"
        className="rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] px-5 py-4 text-[13px] text-ink shadow-[0_12px_32px_rgba(26,34,29,0.16)]"
      >
        <div className="font-semibold">{t("Not enough free memory for {engine}", { engine: note.engine })}</div>
        <div className="mt-1 leading-relaxed text-ink-soft">
          {t(
            "About {free} GB free, it needs about {needed} GB. It may be slow or stop. Close other apps, or switch to a smaller engine.",
            { free: note.free_gb, needed: note.needed_gb },
          )}
        </div>
        <div className="mt-3 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={() => setNote(null)}
            className="cursor-pointer rounded-lg border border-[var(--hairline)] bg-transparent px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:text-ink"
          >
            {t("Got it")}
          </button>
          <button
            type="button"
            onClick={() => {
              setNote(null);
              onSwitchEngine();
            }}
            className="cursor-pointer rounded-lg border-0 bg-ink-rich px-3 py-1.5 text-[12px] font-medium text-white transition-opacity hover:opacity-90"
          >
            {t("Switch engine")}
          </button>
        </div>
      </div>
    </div>
  );
}
