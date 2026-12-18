import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { HardwareProfile, ModelStatus } from "../../types";
import { t } from "../../i18n";
import TurtleMood from "../brand/TurtleMood";

// For people who installed GreenCube before setup picked engines this way
// (design 07, approved 2026-11-08): setup only runs when no engine is on disk,
// so someone on an old engine never sees the new engine screen. When the engine
// they use has a better one for THIS PC, one card under the box offers it,
// once. It downloads in the background while they keep chatting on the old one,
// and switches when ready; chats stay where they are.
//
// THE RULE (Hector, 2026-11-09): only offer a swap we have MEASURED to be
// better on that kind of PC, on quality (held-out sets, English and Spanish)
// AND speed on that hardware. A swap that is smarter but noticeably slower, or
// not clearly better, is never offered. So the table below starts empty: each
// entry goes in with its numbers, and until then the card shows nothing.
//
// Candidates waiting for their measurement:
//   phi4-mini  -> gemma4-e2b  (light laptops; E2B reads photos and makes cards)
//   gemma4-e4b -> gemma4-12b  (only where the card holds the 12B whole)
const MEASURED_SWAPS: { from: string; to: string; why: () => string; evidence: string }[] = [];

const DISMISS_KEY = "greencube.betterEngine.dismissed";

function dismissedFor(from: string): boolean {
  try {
    return localStorage.getItem(DISMISS_KEY) === from;
  } catch {
    return true;
  }
}

export default function BetterEngineCard({
  activeId,
  onSwitch,
}: {
  activeId: string | null;
  onSwitch: (id: string) => void;
}) {
  const [offer, setOffer] = useState<{ from: ModelStatus; to: ModelStatus; why: string } | null>(null);
  const [phase, setPhase] = useState<"offer" | "downloading" | "done">("offer");
  const [percent, setPercent] = useState(0);

  useEffect(() => {
    if (!activeId || MEASURED_SWAPS.length === 0) return;
    const swap = MEASURED_SWAPS.find((s) => s.from === activeId);
    if (!swap || dismissedFor(swap.from)) return;
    Promise.all([invoke<HardwareProfile>("get_hardware_profile"), invoke<ModelStatus[]>("list_models")])
      .then(([hw, models]) => {
        const from = models.find((m) => m.id === swap.from);
        const to = models.find((m) => m.id === swap.to);
        // Only where the better one really runs here: on the card whole when it
        // needs a card, never squeezed.
        if (!from || !to || !to.runs_here || to.runs_partly_on_processor) return;
        if (to.min_vram_gb > 0 && hw.gpu_vram_gb > 0 && hw.gpu_vram_gb < to.min_vram_gb) return;
        setOffer({ from, to, why: swap.why() });
      })
      .catch(() => {});
  }, [activeId]);

  useEffect(() => {
    if (phase !== "downloading" || !offer) return;
    const subs = [
      listen<{ model_id: string; downloaded_bytes: number; total_bytes: number }>("download-progress", (event) => {
        if (event.payload.model_id === offer.to.id && event.payload.total_bytes > 0) {
          setPercent(Math.round((event.payload.downloaded_bytes / event.payload.total_bytes) * 100));
        }
      }),
      listen<{ model_id: string }>("download-complete", (event) => {
        if (event.payload.model_id !== offer.to.id) return;
        onSwitch(offer.to.id);
        setPhase("done");
      }),
    ];
    return () => subs.forEach((p) => void p.then((fn) => fn()));
  }, [phase, offer, onSwitch]);

  if (!offer) return null;

  function dismiss() {
    try {
      localStorage.setItem(DISMISS_KEY, offer!.from.id);
    } catch {
      /* it may offer once more */
    }
    setOffer(null);
  }

  const size = (offer.to.size_bytes / 1e9).toFixed(1) + " GB";
  return (
    <div
      className="mt-4 flex w-full max-w-[680px] items-center gap-4 rounded-[18px] border bg-[var(--surface-card)] px-[18px] py-4 shadow-[var(--shadow-md)] animate-fade-up"
      style={{ borderColor: "color-mix(in srgb, var(--m-sage) 50%, var(--border))" }}
    >
      <div className="w-[78px] flex-none">
        <TurtleMood mood={phase === "done" ? "cheer" : "calm"} width={78} />
      </div>
      <div className="min-w-0 flex-1">
        <div className="text-[10.5px] font-semibold uppercase tracking-[.07em] text-[var(--m-sage-deep)]">
          {phase === "offer" ? t("New for this PC") : phase === "downloading" ? t("Getting {engine}", { engine: offer.to.display_name }) : t("Done")}
        </div>
        <h3 className="m-0 mt-0.5 text-[20px] leading-tight" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {phase === "offer"
            ? t("There's a better engine for you: {engine}", { engine: offer.to.display_name })
            : phase === "downloading"
              ? t("Keep chatting, it downloads in the background")
              : t("You're on {engine} now", { engine: offer.to.display_name })}
        </h3>
        {phase === "offer" && <p className="mt-1 text-[13px] leading-snug text-ink-soft">{offer.why}</p>}
        {phase === "downloading" && (
          <>
            <div className="relative mt-2.5 h-1.5 overflow-hidden rounded-full bg-[var(--surface-sunken)]">
              <i className="absolute inset-y-0 left-0 rounded-full bg-[var(--m-sage)]" style={{ width: `${percent}%` }} />
            </div>
            <div className="mt-1.5 text-[12px] text-ink-soft">
              {t("{percent}% of {size} · you're still on {engine} until it's ready", { percent, size, engine: offer.from.display_name })}
            </div>
          </>
        )}
        {phase === "done" && (
          <p className="mt-1 text-[13px] leading-snug text-ink-soft">
            {t("All your chats are still here. Want the space back? {engine} can be removed in Settings.", { engine: offer.from.display_name })}
          </p>
        )}
      </div>
      <div className="flex flex-none flex-col items-stretch gap-1.5">
        {phase === "offer" && (
          <>
            <button
              type="button"
              onClick={() => {
                setPhase("downloading");
                void invoke("download_model", { modelId: offer.to.id }).catch(() => setPhase("offer"));
              }}
              className="cursor-pointer whitespace-nowrap rounded-[11px] border-0 bg-ink-rich px-4 py-[9px] text-[13.5px] text-white"
            >
              {t("Get it · {size}", { size })}
            </button>
            <button type="button" onClick={dismiss} className="cursor-pointer border-0 bg-transparent text-[12.5px] text-ink-soft">
              {t("Not now")}
            </button>
          </>
        )}
        {phase === "done" && (
          <button type="button" onClick={dismiss} className="cursor-pointer rounded-[11px] border-0 bg-ink-rich px-4 py-[9px] text-[13.5px] text-white">
            {t("Nice")}
          </button>
        )}
      </div>
    </div>
  );
}
