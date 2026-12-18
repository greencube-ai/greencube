import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import MemoryVaultTab from "./MemoryVaultTab";
import { t } from "../i18n";

// Memory, promoted out of Settings and onto the sidebar: what GreenCube knows
// about you is something you look at, not something you configure. The vault
// itself (search / add / edit / delete) is MemoryVaultTab unchanged — this is the
// shell around it that says, in plain words, what it actually knows.

interface Memory {
  id: number;
  topic: string;
  content: string;
  source: string;
  created_at: number;
  updated_at: number;
}

// One number, plain words. An earlier version split this into "things you told it"
// vs "things it picked up" — accurate, but it made the user think about where a
// memory came from when all they want is to see what it knows. Where it came from
// is our problem, not theirs; the fix for junk is not to remember junk.
function knowsLine(total: number): string {
  if (total === 0) return t("GreenCube doesn't know anything about you yet.");
  if (total === 1) return t("GreenCube knows one thing about you.");
  return t("GreenCube knows {count} things about you.", { count: total });
}

export default function MemoryScreen({ onClose }: { onClose: () => void }) {
  const [memories, setMemories] = useState<Memory[]>([]);

  useEffect(() => {
    const load = () =>
      invoke<Memory[]>("list_memories")
        .then(setMemories)
        .catch(() => {});
    load();
    // The vault edits memories under us, so follow the same event it does rather
    // than let this header drift out of step with the list below it.
    let dispose: (() => void) | undefined;
    listen("memory-updated", load)
      .then((fn) => {
        dispose = fn;
      })
      .catch(() => {});
    return () => dispose?.();
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  const total = memories.length;

  return (
    <div className="flex h-full flex-col bg-cream">
      <div className="shrink-0 px-6 pt-8 pb-1">
        <div className="mx-auto flex max-w-[680px] items-start justify-between gap-4">
          <div className="min-w-0">
            <h1
              className="text-[32px] text-ink"
              style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
            >
              {t("Memories")}
            </h1>
            <p className="mt-1 text-[13.5px] leading-relaxed text-ink-soft">
              {knowsLine(total)}
              {total > 0 && t(" It is stored on this device.")}
            </p>
          </div>
        </div>
      </div>

      <div className="min-h-0 flex-1">
        <MemoryVaultTab />
      </div>
    </div>
  );
}
