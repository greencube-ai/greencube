import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Download, X } from "lucide-react";
import type { ModelStatus } from "../../types";
import { t } from "../../i18n";

const DISMISSED_KEY = "gc-code-engine-note-dismissed";

function wasDismissed(): boolean {
  try {
    return localStorage.getItem(DISMISSED_KEY) === "1";
  } catch {
    return false;
  }
}

/**
 * The Code tab with no code engine: apps came out broken from the chat
 * engine ("the start button doesn't work", a friend, 2026-10-12) and nobody
 * was told a code engine exists. Where this computer can run one, say so and
 * offer it; where it cannot, say that code will be simpler. The app picks the
 * code engine up the moment it is downloaded (find_coding_model, per request).
 */
export default function CodeEngineNote({ models, onDownloaded }: { models: ModelStatus[]; onDownloaded: () => void }) {
  const [dismissed, setDismissed] = useState(wasDismissed);
  const [progress, setProgress] = useState<number | null>(null);
  const [error, setError] = useState<string | null>(null);
  const engine = models.find((model) => model.coding_specialist && !model.vision_action);
  const downloaded = useRef(onDownloaded);
  downloaded.current = onDownloaded;

  useEffect(() => {
    if (!engine) return;
    const stops = [
      listen<{ model_id: string; downloaded_bytes: number; total_bytes: number }>("download-progress", (event) => {
        if (event.payload.model_id === engine.id && event.payload.total_bytes > 0) {
          setProgress(Math.round((event.payload.downloaded_bytes / event.payload.total_bytes) * 100));
        }
      }),
      listen<{ model_id: string }>("download-complete", (event) => {
        if (event.payload.model_id === engine.id) {
          setProgress(null);
          downloaded.current();
        }
      }),
      listen<{ model_id: string; error: string }>("download-error", (event) => {
        if (event.payload.model_id === engine.id) {
          setProgress(null);
          setError(event.payload.error);
        }
      }),
    ];
    return () => stops.forEach((stop) => void stop.then((unlisten) => unlisten()));
  }, [engine?.id]);

  if (!engine || engine.downloaded || dismissed) return null;
  const gigabytes = (engine.size_bytes / 1_073_741_824).toFixed(1);

  const dismiss = () => {
    setDismissed(true);
    try {
      localStorage.setItem(DISMISSED_KEY, "1");
    } catch {
      // Blocked storage: the note comes back next time the tab opens.
    }
  };

  const start = () => {
    setError(null);
    setProgress(0);
    invoke("download_model", { modelId: engine.id }).catch((cause) => {
      setProgress(null);
      setError(String(cause));
    });
  };

  return (
    <div className="mx-5 mt-3 flex items-start gap-3 rounded-xl border border-[var(--border-strong)] bg-[var(--surface-card)] px-4 py-3 text-[12.5px] leading-5 text-ink-soft">
      <div className="min-w-0 flex-1">
        {engine.runs_here ? (
          <>
            <span className="font-semibold text-ink">{t("Apps and games come out much better with the code engine.")}</span>{" "}
            {t("{engine} is made for writing code, and this computer can run it ({size} GB, free). Without it, the chat engine writes the code, and things like buttons may not work.", { engine: engine.display_name, size: gigabytes })}
          </>
        ) : (
          <>
            <span className="font-semibold text-ink">{t("This computer is too small for the code engine.")}</span>{" "}
            {t("The chat engine writes the code instead, so apps will be simpler and may need a fix or two: describe what does not work and GreenCube will try again.")}
          </>
        )}
        {progress !== null && <div className="mt-1 text-ink">{t("Downloading… {percent}%", { percent: progress })}</div>}
        {error && <div className="mt-1 text-[var(--danger,#b4472b)]">{t("Could not download: {error}", { error })}</div>}
      </div>
      {engine.runs_here && progress === null && (
        <button
          type="button"
          onClick={start}
          className="inline-flex shrink-0 items-center gap-1.5 rounded-lg border border-[var(--accent)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] font-medium text-[var(--accent-strong)] hover:bg-[var(--surface-hover)]"
        >
          <Download size={13} /> {t("Get it")}
        </button>
      )}
      {progress === null && (
        <button
          type="button"
          onClick={dismiss}
          aria-label={t("Not now")}
          title={t("Not now")}
          className="shrink-0 rounded-md p-1 text-ink-faint hover:text-ink"
        >
          <X size={13} />
        </button>
      )}
    </div>
  );
}
