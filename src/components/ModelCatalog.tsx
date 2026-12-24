import { useMemo, useState } from "react";
import { t } from "../i18n";
import { machineMemoryGb, memoryNeededGb, runsOnThisPc } from "../lib/modelFit";
import { byPopularity } from "../lib/modelPopularity";
import type { HardwareProfile, ModelStatus } from "../types";
import { gb } from "./settings/ui";

// Every engine GreenCube offers, in one list: most popular first, the ones this
// PC can run before the ones it can't. The recommended ones keep their place in
// the order and carry a badge; they are never repeated on top (Hector, 22 Dec).

type Filter = "all" | "photos" | "code";

// Reading a photo needs a second model in memory: same limit as VISION_MIN_TOTAL_RAM_GB in commands.rs.
const PHOTOS_ABOVE_RAM_GB = 8;

/** The engines a person can pick to answer them (not the helpers behind the scenes). */
export function chatModels(models: ModelStatus[]): ModelStatus[] {
  return models.filter((m) => !m.vision_action && !m.vision_captioner && !m.id.startsWith("custom:"));
}

export default function ModelCatalog({
  models,
  hw,
  recommendedIds,
  selectedId,
  onChoose,
}: {
  models: ModelStatus[];
  hw: HardwareProfile;
  recommendedIds: string[];
  selectedId: string;
  onChoose: (modelId: string) => void;
}) {
  const [filter, setFilter] = useState<Filter>("all");
  const sorted = useMemo(() => chatModels(models).sort(byPopularity), [models]);
  const shown = sorted.filter((m) =>
    filter === "photos" ? m.native_vision
    : filter === "code" ? m.coding_specialist || m.agent_coding || m.id === hw.coding_model_id
    : true,
  );
  const runs = (m: ModelStatus) => runsOnThisPc(m, hw, models);
  const groups: [string, ModelStatus[]][] = [
    [t("Runs on this PC"), shown.filter(runs)],
    [t("Needs a stronger PC"), shown.filter((m) => !runs(m))],
  ];
  const photosHere = hw.total_ram_gb > PHOTOS_ABOVE_RAM_GB;
  const filters: [Filter, string][] = [
    ["all", t("All")],
    ...(photosHere ? [["photos", t("Reads photos")] as [Filter, string]] : []),
    ["code", t("Made for code")],
  ];

  return (
    <>
      <div className="flex flex-wrap gap-1.5">
        {filters.map(([key, label]) => (
          <button
            key={key}
            type="button"
            aria-pressed={filter === key}
            onClick={() => setFilter(key)}
            className={
              "cursor-pointer rounded-full border px-3.5 py-1.5 text-[12.5px] transition-colors " +
              (filter === key
                ? "border-ink-rich bg-ink-rich text-white"
                : "border-[var(--border)] bg-transparent text-ink-soft hover:border-[var(--border-strong)]")
            }
          >
            {label}
          </button>
        ))}
      </div>
      <div className="-mx-1 mt-3 min-h-0 flex-1 overflow-y-auto px-1 pb-2" style={{ scrollbarWidth: "thin" }}>
        {groups.filter(([, list]) => list.length > 0).map(([label, list]) => (
          <section key={label} className="mb-5">
            <div className="mb-2 text-[11.5px] font-semibold uppercase tracking-[.06em] text-ink-faint">{label}</div>
            <div className="grid grid-cols-2 gap-3 min-[1000px]:grid-cols-3">
              {list.map((m) => (
                <ModelCard
                  key={m.id}
                  model={m}
                  hw={hw}
                  canRun={runs(m)}
                  readsPhotos={m.native_vision && photosHere}
                  recommended={recommendedIds.includes(m.id)}
                  fast={m.id === hw.cpu_fast_moe_id}
                  selected={m.id === selectedId}
                  onChoose={() => onChoose(m.id)}
                />
              ))}
            </div>
          </section>
        ))}
      </div>
    </>
  );
}

function ModelCard({
  model,
  hw,
  canRun,
  readsPhotos,
  recommended,
  fast,
  selected,
  onChoose,
}: {
  model: ModelStatus;
  hw: HardwareProfile;
  canRun: boolean;
  readsPhotos: boolean;
  recommended: boolean;
  fast: boolean;
  selected: boolean;
  onChoose: () => void;
}) {
  // "Cube 26B" is our name for it: say which model it is, without the size.
  const fullName = model.name.replace(/\s*\([^)]*\)$/, "");
  return (
    <button
      type="button"
      disabled={!canRun}
      aria-pressed={selected}
      onClick={onChoose}
      className={
        "flex flex-col rounded-[16px] border px-4 py-3.5 text-left transition-colors " +
        (!canRun
          ? "cursor-default border-[var(--divider)] bg-transparent opacity-55"
          : selected
            ? "cursor-pointer border-ink-rich bg-[var(--surface-card)] shadow-[var(--shadow-md)]"
            : "cursor-pointer border-[var(--border)] bg-[var(--surface-card)] hover:border-[var(--border-strong)]")
      }
    >
      <span className="flex w-full items-baseline justify-between gap-2">
        <span className="truncate text-[15px] font-semibold text-ink">{model.display_name}</span>
        <span className="shrink-0 text-[12px] text-ink-faint">{gb(model.size_bytes)}</span>
      </span>
      {!fullName.startsWith(model.display_name) && <span className="truncate text-[12px] text-ink-faint">{fullName}</span>}
      <span className="mt-1.5 text-[12.5px] leading-snug text-ink-soft">{t(model.blurb)}</span>
      {!canRun ? (
        <span className="mt-2 text-[11.5px] text-ink-soft">
          {t("Needs about {ram} GB of memory. This PC has {have} GB.", { ram: memoryNeededGb(model), have: machineMemoryGb(hw) })}
        </span>
      ) : (
        (recommended || fast || readsPhotos || model.coding_specialist) && (
          <span className="mt-auto flex flex-wrap gap-1.5 pt-2.5">
            {recommended && <Tag color="--m-jasmine">{t("Recommended")}</Tag>}
            {fast && <Tag color="--m-sage">{t("Faster on laptops")}</Tag>}
            {readsPhotos && <Tag>{t("Reads photos")}</Tag>}
            {model.coding_specialist && <Tag>{t("Made for code")}</Tag>}
          </span>
        )
      )}
    </button>
  );
}

function Tag({ children, color }: { children: string; color?: string }) {
  return (
    <span
      className={"rounded-full px-2 py-[2px] text-[11px] " + (color ? "font-semibold" : "bg-[var(--surface-sunken)] text-ink-soft")}
      style={color ? { background: `color-mix(in srgb, var(${color}) 55%, var(--surface-card))`, color: `var(${color}-deep)` } : undefined}
    >
      {children}
    </span>
  );
}
