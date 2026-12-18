import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { currentLanguage, t } from "../../i18n";
import { WATER_ML_PER_ANSWER, formatWater } from "./WaterGame";

// A month with your own AI (design 04): on the first open of a new month, a
// small card on the home screen, dismissable, never a pop-up over their work.
// Every number is counted on this PC; nothing is sent anywhere to make it.
//
// The app keeps one running total of answers, so the month is the difference
// between two snapshots taken at the first open of each month.

const SNAPSHOT_KEY = "greencube.recap.snapshot";

interface Snapshot {
  month: string; // "2026-11"
  count: number; // total answers at the first open of that month
}

function monthKey(date: Date): string {
  return `${date.getFullYear()}-${String(date.getMonth() + 1).padStart(2, "0")}`;
}

function readSnapshot(): Snapshot | null {
  try {
    const raw = localStorage.getItem(SNAPSHOT_KEY);
    return raw ? (JSON.parse(raw) as Snapshot) : null;
  } catch {
    return null;
  }
}

function writeSnapshot(snapshot: Snapshot): void {
  try {
    localStorage.setItem(SNAPSHOT_KEY, JSON.stringify(snapshot));
  } catch {
    /* no recap next month, nothing else breaks */
  }
}

export default function MonthRecap() {
  const [recap, setRecap] = useState<{ month: string; asked: number; made: number } | null>(null);

  useEffect(() => {
    let cancelled = false;
    const now = new Date();
    const thisMonth = monthKey(now);
    const before = readSnapshot();
    if (before?.month === thisMonth) return;
    invoke<number>("get_local_query_count")
      .then(async (total) => {
        writeSnapshot({ month: thisMonth, count: total });
        // Only a recap of the month just gone, and only if there was one.
        const last = new Date(now.getFullYear(), now.getMonth() - 1, 1);
        if (!before || before.month !== monthKey(last)) return;
        const asked = total - before.count;
        if (asked <= 0) return;
        const start = last.getTime() / 1000;
        const end = new Date(now.getFullYear(), now.getMonth(), 1).getTime() / 1000;
        const artifacts = await invoke<{ created_at: number }[]>("list_artifacts", { limit: 200 }).catch(() => []);
        const made = artifacts.filter((a) => a.created_at >= start && a.created_at < end).length;
        const month = last.toLocaleDateString(currentLanguage(), { month: "long" });
        if (!cancelled) setRecap({ month, asked, made });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, []);

  if (!recap) return null;
  const stats: [string, string, string][] = [
    [String(recap.asked), t("things you asked in {month}", { month: recap.month }), "var(--m-sage)"],
    ["0", t("limits hit. There aren't any."), "var(--m-jasmine)"],
    [String(recap.made), t("decks, quizzes and documents made"), "var(--m-tangerine)"],
    [formatWater((recap.asked * WATER_ML_PER_ANSWER) / 1000), t("of data-center water saved"), "var(--m-wisteria)"],
  ];
  return (
    <div className="mt-4 w-full max-w-[720px] rounded-[18px] border border-[var(--border)] bg-[var(--surface-card)] px-4 pb-4 pt-3 shadow-[var(--shadow-sm)] animate-fade-up">
      <div className="mb-2.5 flex items-center justify-between">
        <span className="text-[17px] text-ink" style={{ fontFamily: "var(--serif)" }}>
          {t("Your {month} with your own AI", { month: recap.month })}
        </span>
        <button type="button" onClick={() => setRecap(null)} className="cursor-pointer border-0 bg-transparent text-[12.5px] text-ink-soft">
          {t("Close")}
        </button>
      </div>
      <div className="grid grid-cols-4 gap-2.5">
        {stats.map(([n, label, color]) => (
          <div key={label} className="rounded-2xl p-3.5" style={{ background: `color-mix(in srgb, ${color} 20%, var(--surface-card))` }}>
            <div className="text-[28px] leading-none text-ink" style={{ fontFamily: "var(--serif)" }}>
              {n}
            </div>
            <div className="mt-1.5 text-[12px] leading-snug text-ink-soft">{label}</div>
          </div>
        ))}
      </div>
    </div>
  );
}
