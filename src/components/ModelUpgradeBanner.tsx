import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import type { ModelStatus } from "../types";
import { t } from "../i18n";
import { upgradeDismissKey, upgradeFor, type UpgradeOffer } from "../lib/modelUpgrade";
import TurtleMood from "./brand/TurtleMood";
import { gb } from "./settings/ui";

type Phase = "idle" | "offer" | "downloading" | "done" | "error";

// Two kinds of upgrade after an app update. A newer file of the SAME model is
// fetched and checked in the background while the current one stays usable, then
// swapped. A DIFFERENT model is only offered: it is a big download and it deletes
// the model in use, which may be one the person picked. Silent when offline, up to
// date, or once the person said no.
export default function ModelUpgradeBanner() {
  const [phase, setPhase] = useState<Phase>("idle");
  const [offer, setOffer] = useState<UpgradeOffer | null>(null);
  const [pct, setPct] = useState(0);
  const [errMsg, setErrMsg] = useState("");
  const startedRef = useRef(false);

  async function runUpgrade(candidate: UpgradeOffer) {
    setOffer(candidate);
    setPhase("downloading");
    setPct(0);
    setErrMsg("");
    try {
      await invoke("replace_model", {
        newModelId: candidate.newModel.id,
        oldModelId: candidate.oldModel.id,
      });
    } catch (err) {
      setErrMsg(String(err));
      setPhase("error");
    }
  }

  useEffect(() => {
    if (import.meta.env.VITE_DISABLE_AUTO_UPDATE === "1") return;
    if (typeof navigator !== "undefined" && !navigator.onLine) return;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      void (async () => {
        try {
          if (startedRef.current || cancelled) return;
          const models = await invoke<ModelStatus[]>("list_models");
          if (cancelled) return;
          const active = await invoke<string | null>("get_active_model", { conversationId: null });
          if (cancelled) return;
          const candidate = upgradeFor(models, active);
          if (!candidate) return;
          if (localStorage.getItem(upgradeDismissKey(candidate.newModel)) === "1") return;
          startedRef.current = true;
          if (candidate.sameModel) {
            await runUpgrade(candidate);
          } else {
            setOffer(candidate);
            setPhase("offer");
          }
        } catch {
          /* never disrupt startup */
        }
      })();
    }, 2000);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, []);

  useEffect(() => {
    if (phase !== "downloading" || !offer) return;
    const targetId = offer.newModel.id;
    const unlistenProgress = listen<{
      model_id: string;
      downloaded_bytes: number;
      total_bytes: number;
    }>("download-progress", (ev) => {
      if (ev.payload.model_id !== targetId) return;
      const p = ev.payload.total_bytes > 0
        ? Math.min(99, Math.round((ev.payload.downloaded_bytes / ev.payload.total_bytes) * 100))
        : 0;
      setPct(p);
    });
    const unlistenReplaced = listen<{ model_id: string; freed_bytes: number; active: boolean }>(
      "model-replaced",
      (ev) => {
        if (ev.payload.model_id !== targetId) return;
        setPct(100);
        // They picked another model meanwhile: "your new engine is active" would not be true.
        setPhase(ev.payload.active ? "done" : "idle");
        window.dispatchEvent(new Event("gc-model-changed"));
      },
    );
    const unlistenError = listen<{ model_id: string; error: string }>(
      "download-error",
      (ev) => {
        if (ev.payload.model_id !== targetId) return;
        setErrMsg(ev.payload.error || t("Download interrupted. Your current model was kept."));
        setPhase("error");
      },
    );
    return () => {
      void unlistenProgress.then((u) => u());
      void unlistenReplaced.then((u) => u());
      void unlistenError.then((u) => u());
    };
  }, [phase, offer]);

  useEffect(() => {
    if (phase !== "done") return;
    const tmr = window.setTimeout(() => setPhase("idle"), 9000);
    return () => window.clearTimeout(tmr);
  }, [phase]);

  if (phase === "idle" || !offer) return null;

  function dismiss() {
    // "Later" on a newer file of the same model means the next start, not never.
    if (offer && !offer.sameModel) localStorage.setItem(upgradeDismissKey(offer.newModel), "1");
    setPhase("idle");
  }

  return (
    <div className="fixed bottom-4 right-4 z-[9990] w-[360px] max-w-[calc(100vw-2rem)] rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-4 shadow-xl">
      {phase === "offer" && (
        <>
          <div className="text-[14px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
            {t("{engine} suits this PC better", { engine: offer.newModel.display_name })}
          </div>
          <p className="mt-1 text-[12px] leading-snug text-ink-soft">
            {t("It's a {size} download. Once it's ready, {old} is deleted to save space.", {
              size: gb(offer.newModel.size_bytes),
              old: offer.oldModel.display_name,
            })}
          </p>
          <div className="mt-3 flex justify-end gap-2">
            <button
              type="button"
              onClick={dismiss}
              className="rounded-lg px-3 py-1.5 text-[12px] text-ink-soft hover:bg-[var(--surface-sunken)] cursor-pointer"
            >
              {t("Keep {engine}", { engine: offer.oldModel.display_name })}
            </button>
            <button
              type="button"
              onClick={() => void runUpgrade(offer)}
              className="rounded-lg border border-[var(--ink-rich)] bg-ink-rich px-3 py-1.5 text-[12px] font-medium text-white hover:brightness-110 cursor-pointer"
            >
              {t("Switch")}
            </button>
          </div>
        </>
      )}

      {phase === "downloading" && (
        <div className="flex items-start gap-3">
          <div className="w-10 shrink-0 pt-0.5">
            <TurtleMood mood="calm" width={40} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="flex items-baseline justify-between gap-2">
              <span className="text-[14px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
                {t("Upgrading to {engine}…", { engine: offer.newModel.display_name })}
              </span>
              <span className="text-[12px] font-medium text-[var(--m-sage-deep)]">{pct}%</span>
            </div>
            <div className="mt-2 h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-sunken)]">
              <div
                className="h-full rounded-full bg-[var(--m-sage)] transition-all duration-300"
                style={{ width: `${pct}%` }}
              />
            </div>
            <p className="mt-2 text-[11.5px] leading-snug text-ink-soft">
              {t(
                "Installing the faster, smarter engine ({size}). Keep chatting — we'll switch automatically and remove the old file once it's verified.",
                { size: gb(offer.newModel.size_bytes) },
              )}
            </p>
          </div>
        </div>
      )}

      {phase === "done" && (
        <div className="flex items-start gap-3">
          <div className="w-10 shrink-0 pt-0.5">
            <TurtleMood mood="calm" width={40} />
          </div>
          <div className="min-w-0 flex-1">
            <div className="text-[15px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
              {t("Upgraded to {engine}", { engine: offer.newModel.display_name })}
            </div>
            <p className="mt-1 text-[12px] leading-snug text-ink-soft">
              {t("Your new engine is active and the old file was cleaned up to save space.")}
            </p>
            <div className="mt-2.5 flex justify-end">
              <button
                type="button"
                onClick={() => setPhase("idle")}
                className="rounded-lg border border-[var(--ink-rich)] bg-ink-rich px-3 py-1 text-[12px] font-medium text-white hover:brightness-110 cursor-pointer"
              >
                {t("Got it")}
              </button>
            </div>
          </div>
        </div>
      )}

      {phase === "error" && (
        <>
          <div className="text-[14px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
            {t("Model upgrade paused")}
          </div>
          <p className="mt-1 text-[12px] leading-snug text-ink-soft">
            {errMsg || t("Could not finish downloading. Your current engine is untouched.")}
          </p>
          <div className="mt-3 flex justify-end gap-2">
            <button
              type="button"
              onClick={dismiss}
              className="rounded-lg px-3 py-1.5 text-[12px] text-ink-soft hover:bg-[var(--surface-sunken)] cursor-pointer"
            >
              {t("Later")}
            </button>
            <button
              type="button"
              onClick={() => void runUpgrade(offer)}
              className="rounded-lg border border-[var(--ink-rich)] bg-ink-rich px-3 py-1.5 text-[12px] font-medium text-white hover:brightness-110 cursor-pointer"
            >
              {t("Try again")}
            </button>
          </div>
        </>
      )}
    </div>
  );
}
