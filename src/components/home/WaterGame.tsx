import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t } from "../../i18n";

// The water you've saved, as a game you play just by using GreenCube (design 04,
// approved 2026-11-08). Nine levels, each a real amount of water, drawn like the
// turtle. The home screen shows only the drawing reached and the litres; the
// shelf with what's left opens on "See more"; a badge shows once when a new
// level is reached. No streaks, no levels pushed at anyone.
//
// Same honest estimate as before: about 15 ml of data-centre water per answer
// made on this PC instead (with "how we count").
//
// HONESTY, on purpose (Hector, 2026-11-09 22:47): ~5 ml per typical answer,
// labelled "data-center water". That is Ren's 2026 data-center-only figure; the
// old 15 ml was his TOTAL including power-plant water, which a PC at home also
// uses, so it wasn't "saved". Shown as an "~" estimate with a "how we count"
// link, and the website changes the same day this ships. We never claim energy
// or carbon savings: running locally uses MORE energy than the cloud.
//
// Next (App tab, queued): weight each answer by the compute it took (tokens
// written; pictures by a published per-image ratio). When the backend gives
// that number, only useLitresSaved() below changes.
export const WATER_ML_PER_ANSWER = 5;
const LEVEL_KEY = "greencube.water.level";
const WATER_DEEP = "#5E8FC0";

export type WaterLevelKey = "sip" | "mug" | "glass" | "bottle" | "can" | "bucket" | "tank" | "bath" | "barrel" | "hottub" | "pool";

export const WATER_LEVELS: { key: WaterLevelKey; litres: number; name: () => string }[] = [
  { key: "sip", litres: 0.05, name: () => t("an espresso cup") },
  { key: "mug", litres: 0.15, name: () => t("a mug") },
  { key: "glass", litres: 0.25, name: () => t("a glass") },
  { key: "bottle", litres: 1.5, name: () => t("a bottle") },
  { key: "can", litres: 5, name: () => t("a watering can") },
  { key: "bucket", litres: 10, name: () => t("a bucket") },
  { key: "tank", litres: 50, name: () => t("a fish tank") },
  { key: "bath", litres: 150, name: () => t("a bath") },
  { key: "barrel", litres: 300, name: () => t("a rain barrel") },
  { key: "hottub", litres: 1500, name: () => t("a hot tub") },
  { key: "pool", litres: 50000, name: () => t("a swimming pool") },
];

/** Index of the level reached (-1 = not even a glass yet). */
export function levelFor(litres: number): number {
  let reached = -1;
  WATER_LEVELS.forEach((level, i) => {
    if (litres >= level.litres) reached = i;
  });
  return reached;
}

export function formatWater(litres: number): string {
  if (litres < 1) return `${Math.round(litres * 1000)} ml`;
  if (litres < 10) return `${litres.toFixed(1)} L`;
  return `${Math.round(litres).toLocaleString()} L`;
}

// What they saved before this update was counted at the old 15 ml per answer
// and stays theirs (Hector, 2026-11-10: "from now on we count"). The answer
// count at the first open of this version is remembered; only answers after it
// count at the new rate. A fresh install starts at 0, so all of it is new.
const OLD_ML_PER_ANSWER = 15;
const BASELINE_KEY = "greencube.water.countedBefore";

function answersBefore(count: number): number {
  try {
    const raw = localStorage.getItem(BASELINE_KEY);
    if (raw !== null) return Math.min(Number(raw) || 0, count);
    localStorage.setItem(BASELINE_KEY, String(count));
  } catch {
    /* no storage: count everything at the new rate */
    return 0;
  }
  return count;
}

/** True when part of their total was counted the old way (welcome back says so). */
export function countedTheOldWay(): boolean {
  try {
    return Number(localStorage.getItem(BASELINE_KEY) ?? 0) > 0;
  } catch {
    return false;
  }
}

export function useWaterSaved(): { litres: number; answers: number } | null {
  const [saved, setSaved] = useState<{ litres: number; answers: number } | null>(null);
  useEffect(() => {
    invoke<number>("get_local_query_count")
      .then((count) => {
        const before = answersBefore(count);
        const ml = before * OLD_ML_PER_ANSWER + (count - before) * WATER_ML_PER_ANSWER;
        setSaved({ litres: ml / 1000, answers: count });
      })
      .catch(() => {});
  }, []);
  return saved;
}

export function useLitresSaved(): number | null {
  return useWaterSaved()?.litres ?? null;
}

function storedLevel(): number | null {
  try {
    const raw = localStorage.getItem(LEVEL_KEY);
    return raw === null ? null : Number(raw);
  } catch {
    return null;
  }
}

export function rememberLevel(level: number): void {
  try {
    localStorage.setItem(LEVEL_KEY, String(level));
  } catch {
    /* storage unavailable: the badge may show again, nothing breaks */
  }
}

function openHowWeCount() {
  void invoke("open_external_url", { url: "https://greencube.app/how-much-water-does-ai-use" }).catch(() => {});
}

/** On the home screen, under the box. */
export default function WaterHome() {
  const saved = useWaterSaved();
  const litres = saved?.litres ?? null;
  const [open, setOpen] = useState(false);
  const [badge, setBadge] = useState<number | null>(null);

  useEffect(() => {
    if (litres === null) return;
    const reached = levelFor(litres);
    const seen = storedLevel();
    // First time this install shows the game: start from where they are,
    // without a badge for levels reached before it existed (the welcome back
    // after the update shows that one).
    if (seen === null) rememberLevel(reached);
    else if (reached > seen) setBadge(reached);
  }, [litres]);

  if (litres === null || litres <= 0) return null;
  const reached = levelFor(litres);

  return (
    <div className="mt-4 flex w-full max-w-[680px] flex-col items-center">
      {badge !== null && (
        <WaterBadge
          level={badge}
          answers={saved?.answers ?? 0}
          onDone={() => {
            rememberLevel(badge);
            setBadge(null);
          }}
        />
      )}
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        aria-expanded={open}
        className="gc-water flex cursor-pointer items-center gap-3.5 rounded-2xl border-0 bg-transparent py-2.5 pl-2.5 pr-3.5 text-left transition-colors hover:bg-[var(--surface-card)]"
      >
        <span className="h-14 w-16 flex-none">
          <Vessel level={reached >= 0 ? WATER_LEVELS[reached].key : "glass"} fill={reached >= 0 ? 1 : litres / WATER_LEVELS[0].litres} />
        </span>
        <span>
          <span className="block text-[26px] leading-none" style={{ fontFamily: "var(--serif)", color: WATER_DEEP }}>
            ~{formatWater(litres)}
          </span>
          <span className="mt-[3px] block text-[12.5px] text-ink-soft">{t("of data-center water saved")}</span>
        </span>
        <span className="ml-2 self-center text-[12px]" style={{ color: WATER_DEEP }}>
          {open ? t("Hide") : t("See more")}
        </span>
      </button>

      {open && <WaterShelf litres={litres} />}
    </div>
  );
}

/** The shelf: every level, the ones reached filled in, and how far to the
 *  next. Opened from the home screen's "See more" and from Settings. */
export function WaterShelf({ litres }: { litres: number }) {
  const reached = levelFor(litres);
  const next = WATER_LEVELS[reached + 1];
  const base = reached >= 0 ? WATER_LEVELS[reached].litres : 0;
  const toNext = next ? (litres - base) / (next.litres - base) : 1;
  return (
    <div className="mt-2 w-full rounded-[18px] border border-[var(--border)] bg-[var(--surface-card)] px-[18px] pb-3 pt-4 shadow-[var(--shadow-sm)] animate-fade-up">
      <div className="flex items-end gap-2">
        {WATER_LEVELS.map((level, i) => {
          const got = i <= reached;
          const isNext = i === reached + 1;
          return (
            <div
              key={level.key}
              className="flex-1 text-center text-[11px]"
              style={{ color: got ? WATER_DEEP : isNext ? "var(--ink)" : "var(--ink-faint)", fontWeight: got ? 600 : 400 }}
            >
              <div className="h-[46px]" style={{ opacity: got ? 1 : isNext ? 0.5 : 0.2, filter: got || isNext ? undefined : "grayscale(1)" }}>
                <Vessel level={level.key} fill={got ? 1 : isNext ? toNext : 0} />
              </div>
              {level.key === "pool" && (
                <div className="text-[10px] uppercase tracking-[.06em] text-[var(--m-jasmine-deep)]">{t("Legend")}</div>
              )}
              <div>{formatWater(level.litres)}</div>
            </div>
          );
        })}
      </div>
      <div className="mt-2.5 text-center text-[12px] text-ink-soft">
        {next
          ? t("{percent}% of the way to {thing} ({amount})", {
              percent: Math.round(toNext * 100),
              thing: next.name(),
              amount: formatWater(next.litres),
            })
          : t("You've reached the legend.")}
        {" · "}
        <button
          type="button"
          onClick={openHowWeCount}
          className="cursor-pointer border-0 bg-transparent p-0 text-[12px] text-ink-soft underline underline-offset-[3px]"
        >
          {t("how we count")}
        </button>
      </div>
    </div>
  );
}

/** The badge, once, when a new level is reached. Also used by the welcome back. */
export function WaterBadge({ level, answers, onDone }: { level: number; answers: number; onDone: () => void }) {
  const reached = WATER_LEVELS[level];
  const next = WATER_LEVELS[level + 1];
  return (
    <div
      className="relative mb-2 flex w-full max-w-[560px] items-center gap-4 overflow-hidden rounded-[18px] border-[1.5px] bg-[var(--surface-card)] px-5 py-[18px] shadow-[var(--shadow-md)] animate-fade-up"
      style={{ borderColor: WATER_DEEP }}
      role="status"
    >
      <Drops />
      <div className="relative h-[72px] w-24 flex-none">
        <Vessel level={reached.key} fill={1} />
      </div>
      <div className="relative">
        <div className="text-[11px] font-semibold uppercase tracking-[.06em]" style={{ color: WATER_DEEP }}>
          {t("New on your shelf")}
        </div>
        <h3 className="m-0 text-[22px]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {t("You've saved {thing} of water", { thing: reached.name() })}
        </h3>
        <p className="mt-1 text-[13px] leading-snug text-ink-soft">
          {t("About {count} answers made on your own PC instead of in a data centre.", {
            count: answers.toLocaleString(),
          })}{" "}
          {next ? t("Next up: {thing}.", { thing: next.name() }) : t("That's the legend. Wow.")}
        </p>
      </div>
      <button
        type="button"
        onClick={onDone}
        className="relative ml-auto shrink-0 cursor-pointer rounded-[10px] border-0 bg-ink-rich px-3.5 py-2 text-[13px] text-white"
      >
        {t("Nice")}
      </button>
    </div>
  );
}

function Drops() {
  return (
    <svg className="pointer-events-none absolute inset-0 h-full w-full" viewBox="0 0 100 100" preserveAspectRatio="none" aria-hidden="true">
      {Array.from({ length: 14 }, (_, i) => {
        const x = 8 + ((i * 37) % 92);
        const y = 6 + ((i * 53) % 80);
        const r = 2 + (i % 3);
        return (
          <path
            key={i}
            d={`M${x} ${y} c${r} ${r * 1.4} ${r} ${r * 2.4} 0 ${r * 2.4} c-${r} 0 -${r} -${r} 0 -${r * 2.4}z`}
            fill={i % 4 ? "#9CC3E6" : "#FAE289"}
            opacity=".8"
          />
        );
      })}
    </svg>
  );
}

// [outline, water top y, water bottom y, extra drawing], drawn like the turtle.
const SHAPES: Record<WaterLevelKey, [string, number, number, string]> = {
  sip: ['<path d="M30 30 H50 V44 a6 6 0 0 1-6 6 H36 a6 6 0 0 1-6-6 Z"/>', 30, 50, '<path d="M50 34 c6 0 6 9 0 9"/><path d="M24 53 H56"/>'],
  mug: ['<path d="M24 16 H52 V50 a4 4 0 0 1-4 4 H28 a4 4 0 0 1-4-4 Z"/>', 16, 54, '<path d="M52 24 c11 0 11 18 0 18"/>'],
  glass: ['<path d="M28 10 L52 10 L48 52 L32 52 Z"/>', 10, 52, ""],
  bottle: ['<path d="M34 6 h12 v6 c6 4 8 8 8 14 v26 a3 3 0 0 1-3 3 h-22 a3 3 0 0 1-3-3 v-26 c0-6 2-10 8-14z"/>', 14, 55, '<path d="M33 6 h14"/>'],
  can: ['<path d="M22 22 H52 V52 a2 2 0 0 1-2 2 H24 a2 2 0 0 1-2-2 Z"/>', 22, 54, '<path d="M52 30 L70 16 M66 13 l7 5"/><path d="M28 22 C28 8 46 8 46 22"/>'],
  bucket: ['<path d="M20 18 L60 18 L55 54 L25 54 Z"/>', 18, 54, '<path d="M20 18 C24 2 56 2 60 18"/>'],
  tank: [
    '<path d="M8 14 H72 V52 H8 Z"/>',
    18,
    52,
    '<path d="M30 36 c4-5 10-5 14 0 c-4 5-10 5-14 0z M44 36 l5-4 v8z" fill="#FA9F75"/><path d="M60 50 c-2-6 2-10 0-16 M18 50 c0-6 3-8 2-12" stroke="#6F8B52"/><circle cx="54" cy="26" r="1.6"/><circle cx="57" cy="21" r="1.2"/>',
  ],
  bath: ['<path d="M8 26 H72 V36 C72 48 64 52 52 52 H28 C16 52 8 48 8 36 Z"/>', 26, 52, '<path d="M14 26 V12 a5 5 0 0 1 10 0"/><path d="M20 52 l-3 5 M60 52 l3 5"/>'],
  barrel: ['<path d="M22 8 C16 22 16 40 22 54 H58 C64 40 64 22 58 8 Z"/>', 8, 54, '<path d="M19 20 H61 M18 42 H62"/>'],
  hottub: [
    '<path d="M4 30 H76 V50 a4 4 0 0 1-4 4 H8 a4 4 0 0 1-4-4 Z"/>',
    32,
    54,
    '<path d="M2 30 H78"/><circle cx="20" cy="25" r="2"/><circle cx="34" cy="21" r="1.6"/><circle cx="50" cy="24" r="2.2"/><circle cx="62" cy="20" r="1.4"/>',
  ],
  pool: [
    '<path d="M4 28 H76 V54 H4 Z"/>',
    30,
    54,
    '<path d="M66 28 V10 M74 28 V10 M66 14 H74 M66 20 H74"/><path d="M10 42 c5-3 10 3 15 0 s10 3 15 0 s10 3 15 0" stroke="#5E8FC0"/>',
  ],
};

let clipCounter = 0;

/** One water level's drawing, filled to `fill` (0..1). Fixed, trusted markup. */
export function Vessel({ level, fill }: { level: WaterLevelKey; fill: number }) {
  const [id] = useState(() => `gc-water-${clipCounter++}`);
  const [outline, top, bottom, extra] = SHAPES[level];
  const height = (bottom - top) * Math.max(0, Math.min(1, fill));
  const markup = `<defs><clipPath id="${id}">${outline}</clipPath></defs>
    <rect clip-path="url(#${id})" x="0" y="${bottom - height}" width="80" height="${height + 2}" fill="#9CC3E6"/>
    <g fill="none" stroke="#3A3936" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round">${outline}${extra}</g>`;
  return <svg viewBox="0 0 80 60" className="h-full w-full" aria-hidden="true" dangerouslySetInnerHTML={{ __html: markup }} />;
}
