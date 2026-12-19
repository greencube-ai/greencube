import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import type { DownloadComplete, DownloadError, HardwareProfile, ModelStatus } from "../types";
import { t, tr } from "../i18n";
import TurtleMood from "./brand/TurtleMood";
import TurtleRunner from "./brand/TurtleRunner";
import { FIRST_TRY_READY_EVENT, firstTryCards, rememberPickedPrompt, type FirstTryKind } from "../lib/firstTry";
import ThemeChoice from "../themes/ThemeChoice";

// Setup, in three steps (designs 01 + 02, approved 2026-11-08):
//   1. The engine: "This PC gets X", why, what it does, Download. A different
//      one is a click away (Light / Balanced / Strong, plus Deep on big cards).
//   2. The download: the turtle runs the real bytes; meanwhile three optional
//      things (your name, a note from Hector, the first thing to try). Then the
//      engine is warmed up here, so the first message doesn't pay for it.
//   3. Ready.
//
// What it replaced: Welcome, a two-card Quick/All-rounder choice (which threw
// away the recommender's pick on strong PCs and said E2B couldn't read images),
// a download list that silently added a 31B and a coding model on big PCs,
// a one-minute timing step, a name step and a refund page.

interface Props {
  onDone: () => void;
  dlProgress: Record<string, number>;
  onDownloadStarted: (modelId: string) => void;
}

type Tier = "light" | "balanced" | "strong" | "deep";
type OnboardingFocus = "everyday" | "coding";

// Build the 4-rung onboarding ladder dynamically for THIS PC's actual hardware so
// every tier from 6 GB GPUs through 32 GB RTX 5090s and 48-256 GB+ multi-GPU or
// unified-memory workstations gets its benchmark-winning engines cleanly.
function ladderForHardware(hw: HardwareProfile | null): { tier: Tier; id: string }[] {
  const vram = hw?.gpu_vram_gb ?? 0;
  const strongId =
    vram >= 28
      ? "gemma4-31b"
      : vram >= 20
        ? "gemma4-26b-moe"
        : vram >= 16
          ? "qwen4-35b-a3b"
          : vram >= 8
            ? "gemma4-12b"
            : vram >= 6
              ? "gemma4-12b-compact"
              : "gemma4-12b";
  // On 20 GB+ cards and workstations, surface Inkling 2 Mini (text-only looped
  // MoE; see catalog notes in src-tauri/src/models.rs for Dec 11 blind tally)
  // as the optional Deep companion alongside native-vision Cube 26B / Cube 31B.
  const deepId = vram >= 20 ? "inkling2-mini" : "gemma4-26b-moe";
  return [
    { tier: "light", id: "gemma4-e2b" },
    { tier: "balanced", id: "gemma4-e4b" },
    { tier: "strong", id: strongId },
    { tier: "deep", id: deepId },
  ];
}

// Deep is only shown on cards big enough that it is a real optional upgrade over Strong.
const DEEP_SHOWN_FROM_VRAM_GB = 20;
// Room kept free on the disk after a download, so Windows isn't left gasping.
const DISK_MARGIN_BYTES = 1.5e9;


function gb(bytes: number): string {
  return (bytes / 1e9).toFixed(1) + " GB";
}

function tierTitle(tier: Tier): string {
  return tier === "light" ? t("Light") : tier === "balanced" ? t("Balanced") : tier === "strong" ? t("Strong") : t("Deep");
}

function tierText(tier: Tier): string {
  switch (tier) {
    case "light":
      return t("Lightest. Leaves the most room for your other apps.");
    case "balanced":
      return t("More careful answers. Best on a 6 GB graphics card or 16 GB of memory.");
    case "strong":
      return t("Our larger engine. Needs a graphics card that can hold it.");
    case "deep":
      return t("Our biggest. Thinks longest, for the hardest questions. Optional, on top of your main one.");
  }
}

/** Can this PC run this rung? Light and Balanced always run (Balanced is only
 *  slower without a card); the big ones need a card that holds them. */
function fits(model: ModelStatus | undefined, tier: Tier, hw: HardwareProfile): boolean {
  if (!model) return false;
  if (tier === "light" || tier === "balanced") return model.runs_here !== false;
  return model.runs_here && hw.gpu_vram_gb >= model.min_vram_gb;
}

/** The recommender's pick, placed on the ladder. Matches 6/8/16/20+ GB GPU
 *  winners directly to Strong so big GPUs get their benchmark champion cleanly. */
function pickedTier(hw: HardwareProfile, models: ModelStatus[]): Tier {
  const ladder = ladderForHardware(hw);
  const rung = ladder.find((r) => r.id === hw.recommended_model_id && r.tier !== "deep");
  if (rung) return rung.tier;
  const strongId = ladder.find((r) => r.tier === "strong")?.id ?? "gemma4-12b";
  const recommended = models.find((m) => m.id === hw.recommended_model_id);
  const strong = models.find((m) => m.id === strongId);
  if (recommended && strong && recommended.size_bytes >= strong.size_bytes && fits(strong, "strong", hw)) return "strong";
  return hw.recommended_model_id === hw.full_engine_id ? "balanced" : "light";
}

export default function WizardScreen({ onDone, dlProgress, onDownloadStarted }: Props) {
  const [hardware, setHardware] = useState<HardwareProfile | null>(null);
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [view, setView] = useState<"pick" | "ladder" | "own" | "download">("pick");
  const [focus, setFocus] = useState<OnboardingFocus>("everyday");
  const [tier, setTier] = useState<Tier | null>(null);
  const [customPickId, setCustomPickId] = useState<string | null>(null);
  const [withDeep, setWithDeep] = useState(false);
  const [ready, setReady] = useState(false);

  async function refreshModels(): Promise<ModelStatus[]> {
    try {
      const list = await invoke<ModelStatus[]>("list_models");
      setModels(list);
      return list;
    } catch {
      return models;
    }
  }

  useEffect(() => {
    invoke<HardwareProfile>("get_hardware_profile").then(setHardware).catch(() => {});
    void refreshModels();
  }, []);

  const ladder = useMemo(() => ladderForHardware(hardware), [hardware]);

  const byTier = useMemo(() => {
    const map = {} as Record<Tier, ModelStatus | undefined>;
    for (const rung of ladder) map[rung.tier] = models.find((m) => m.id === rung.id);
    return map;
  }, [models, ladder]);

  const best = hardware && models.length ? pickedTier(hardware, models) : null;
  const chosen = tier ?? best;
  const everydayEngine = useMemo(() => {
    if (!hardware || !models.length) return undefined;
    const rawEveryday = models.find((m) => m.id === (hardware.everyday_model_id || hardware.recommended_model_id));
    // If Everyday and Coding resolved to the same visionless model (e.g. 16 GB GPU -> Qwen 4 35B),
    // pair Everyday with Cube 12B (native vision) so the two onboarding cards stay distinct.
    if (rawEveryday && rawEveryday.id === hardware.coding_model_id && !rawEveryday.native_vision) {
      return models.find((m) => m.id === "gemma4-12b") ?? rawEveryday;
    }
    return rawEveryday ?? (best ? byTier[best] : undefined);
  }, [hardware, models, best, byTier]);
  const codingEngine = useMemo(() => {
    if (!hardware || !models.length) return undefined;
    return models.find((m) => m.id === hardware.coding_model_id);
  }, [hardware, models]);
  const cpuFastMoeEngine = useMemo(() => {
    if (!hardware?.cpu_fast_moe_id || !models.length) return undefined;
    return models.find((m) => m.id === hardware.cpu_fast_moe_id);
  }, [hardware, models]);
  const customEngine = customPickId ? models.find((m) => m.id === customPickId) : undefined;
  const focusEngine = focus === "coding" && codingEngine ? codingEngine : everydayEngine;
  const engine = customEngine ?? (tier ? byTier[tier] : focusEngine) ?? (chosen ? byTier[chosen] : undefined);
  const deepModel = byTier.deep && byTier.deep.id !== byTier.strong?.id ? byTier.deep : undefined;
  const deepShown = !!hardware && hardware.gpu_vram_gb >= DEEP_SHOWN_FROM_VRAM_GB && !!deepModel;
  const deepFits = !!hardware && deepShown && fits(deepModel, "deep", hardware);

  function startDownload(override?: ModelStatus) {
    const target = override ?? engine;
    if (!target) return;
    if (override) setCustomPickId(override.id);
    // Recorded before the download, so the machine fetches and later warms the
    // engine they actually chose.
    void invoke("set_active_model", { modelId: target.id }).catch(() => {});
    setView("download");
  }

  const step = ready ? 3 : view === "download" ? 2 : 1;

  return (
    <div className="fixed inset-0 z-50 flex flex-col overflow-hidden bg-cream">
      <div className="gc-grain" aria-hidden="true" />
      <div className="relative z-[2] flex shrink-0 items-center justify-between px-7 py-[18px]">
        <span className="select-none text-[19px] text-[var(--logo)]" style={{ fontFamily: "var(--serif)" }}>
          GreenCube
        </span>
        <StepDots step={step} />
        <span className="w-[90px]" />
      </div>

      <div key={view} className="relative z-[2] flex min-h-0 flex-1 animate-fade-up items-center justify-center overflow-y-auto px-10 pb-[70px]">
        {!hardware || !engine || !chosen ? (
          <div className="flex flex-col items-center gap-3 text-[13.5px] text-ink-soft">
            <TurtleMood mood="calm" width={120} />
            {t("Looking at this PC…")}
          </div>
        ) : view === "pick" ? (
          <PickView
            hw={hardware}
            engine={engine}
            everydayEngine={everydayEngine ?? engine}
            codingEngine={codingEngine}
            focus={focus}
            onFocus={(next) => {
              setFocus(next);
              setTier(null);
              setCustomPickId(null);
            }}
            tier={chosen}
            deep={deepFits ? deepModel : undefined}
            onDownload={() => startDownload()}
            onOther={() => setView("ladder")}
            onOwn={() => setView("own")}
          />
        ) : view === "ladder" ? (
          <LadderView
            hw={hardware}
            models={models}
            byTier={byTier}
            cpuFastMoeEngine={cpuFastMoeEngine}
            best={best!}
            chosen={chosen}
            customPickId={customPickId}
            onChoose={(nextTier) => {
              setCustomPickId(null);
              setTier(nextTier);
            }}
            onChooseCatalog={(id) => setCustomPickId(id)}
            deepShown={deepShown}
            deepFits={deepFits}
            withDeep={withDeep}
            onDeep={setWithDeep}
            engine={engine}
            onDownload={() => startDownload()}
            onOwn={() => setView("own")}
            onBack={() => setView("pick")}
          />
        ) : view === "own" ? (
          <BringOwnView
            models={models}
            onRefresh={refreshModels}
            onUseModel={(model) => startDownload(model)}
            onBack={() => setView("pick")}
          />
        ) : (
          <DownloadView
            hw={hardware}
            engine={engine}
            deep={withDeep && deepFits ? deepModel : undefined}
            dlProgress={dlProgress}
            onDownloadStarted={onDownloadStarted}
            onReady={() => setReady(true)}
            onDone={onDone}
          />
        )}
      </div>

      <Hills />
    </div>
  );
}

// ---------------------------------------------------------------------------
// Step 1: the pick
// ---------------------------------------------------------------------------

function PickView({
  hw,
  engine,
  everydayEngine,
  codingEngine,
  focus,
  onFocus,
  tier,
  deep,
  onDownload,
  onOther,
  onOwn,
}: {
  hw: HardwareProfile;
  engine: ModelStatus;
  everydayEngine: ModelStatus;
  codingEngine?: ModelStatus;
  focus: OnboardingFocus;
  onFocus: (next: OnboardingFocus) => void;
  tier: Tier;
  deep?: ModelStatus;
  onDownload: () => void;
  onOther: () => void;
  onOwn: () => void;
}) {
  const hasCard = hw.gpu_acceleration_enabled && hw.gpu_vram_gb > 0;
  const showTwoChoices = !!codingEngine && codingEngine.id !== everydayEngine.id;
  // Only what is true of this PC and this file: the card holding it is the
  // catalog's own test; nothing here promises a speed.
  const cardHoldsIt = hasCard && hw.gpu_vram_gb >= engine.min_vram_gb;
  const lede = showTwoChoices
    ? t("Pick what fits you best. Both engines are matched to this PC, and you can switch any time.")
    : tier === "light"
      ? t("The best fit for {ram} GB: light enough that your other apps keep running, and it still does all of this.", { ram: hw.total_ram_gb })
      : tier === "strong"
        ? t("Your graphics card is big enough for our larger engine, so you get it. It does all of this, with more depth.")
        : cardHoldsIt
          ? t("Your graphics card can hold it, so it answers quickly and does all of this.")
          : t("The best fit for this PC's memory. It does all of this.");

  return (
    <div className="grid w-full max-w-[920px] grid-cols-[240px_1fr] items-center gap-10">
      <div className="grid h-[230px] place-items-center">
        <TurtleMood mood="calm" width={190} />
      </div>
      <div className="rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] px-7 py-[26px] shadow-[var(--shadow-md)]">
        <h1 className="m-0 text-[32px] leading-[1.15]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {showTwoChoices
            ? tr("What will you use GreenCube for {most}?", {
                most: <em className="text-[var(--m-sage-deep)]">{t("most")}</em>,
              })
            : tr("This PC gets {engine}", {
                engine: <em className="text-[var(--m-sage-deep)]">{engine.display_name}</em>,
              })}
        </h1>
        <p className="mt-2.5 text-[14.5px] leading-relaxed text-ink-soft">{lede}</p>
        <div className="mt-3 flex flex-wrap gap-1.5">
          <Chip icon="mem">{t("{count} GB memory", { count: hw.total_ram_gb })}</Chip>
          <Chip icon="card">
            {hasCard
              ? (hw.gpu_count ?? 1) > 1
                ? t("{cards} graphics cards · {count} GB", { cards: hw.gpu_count ?? 1, count: hw.gpu_vram_gb })
                : t("{count} GB graphics card", { count: hw.gpu_vram_gb })
              : t("No graphics card")}
          </Chip>
        </div>

        {showTwoChoices ? (
          <div className="mt-6 grid grid-cols-2 gap-3.5">
            {([
              {
                key: "everyday" as const,
                selected: focus === "everyday" && engine.id === everydayEngine.id,
                badge: t("Recommended"),
                color: "var(--m-sage)",
                icon: "chat" as const,
                title: t("Everyday"),
                model: everydayEngine,
                body: t("Chat, writing, photos, slides and study help."),
              },
              {
                key: "coding" as const,
                selected: focus === "coding" && engine.id === codingEngine.id,
                badge: null,
                color: "var(--m-wisteria)",
                icon: "code" as const,
                title: t("Mostly coding"),
                model: codingEngine,
                body: t("Writing code, fixing bugs and building apps."),
              },
            ]).map((opt) => (
              <button
                key={opt.key}
                type="button"
                aria-pressed={opt.selected}
                onClick={() => onFocus(opt.key)}
                className={
                  "relative rounded-[18px] border px-[18px] pb-4 pt-[18px] text-left transition-spring " +
                  (opt.selected
                    ? "-translate-y-[3px] cursor-pointer border-ink-rich bg-[var(--surface-card)] shadow-[var(--shadow-md)]"
                    : "cursor-pointer border-[var(--border)] bg-transparent hover:-translate-y-0.5 hover:shadow-[var(--shadow-sm)]")
                }
              >
                {opt.badge && (
                  <span className="absolute -top-2.5 left-4 rounded-full bg-[var(--m-jasmine)] px-[9px] py-[3px] text-[11px] font-semibold text-[var(--m-jasmine-deep)]">
                    {opt.badge}
                  </span>
                )}
                <span
                  aria-hidden="true"
                  className={
                    "absolute right-4 top-4 grid h-5 w-5 place-items-center rounded-full border text-[11px] " +
                    (opt.selected ? "border-ink-rich bg-ink-rich text-white" : "border-[var(--border)] text-transparent")
                  }
                >
                  ✓
                </span>
                <span
                  className="inline-flex h-9 w-9 items-center justify-center rounded-[12px] border"
                  style={{
                    background: `color-mix(in srgb, ${opt.color} 22%, var(--surface-card))`,
                    borderColor: `color-mix(in srgb, ${opt.color} 40%, transparent)`,
                  }}
                >
                  <Icon name={opt.icon} size={18} />
                </span>
                <h3 className="m-0 mt-3 text-[23px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
                  {opt.title}
                </h3>
                <div className="mt-1 text-[14.5px] font-semibold text-ink">{opt.model.display_name}</div>
                <div className="mt-px text-[12px] text-ink-faint">{gb(opt.model.size_bytes)}</div>
                <p className="mt-2.5 text-[13px] leading-snug text-ink-soft">{opt.body}</p>
              </button>
            ))}
          </div>
        ) : (
          <WhatItDoes />
        )}

        <div className="mt-[22px] flex flex-wrap items-center gap-x-[18px] gap-y-2">
          <DownloadButton engine={engine} onClick={onDownload} />
          <LinkButton onClick={onOther}>{t("Choose another model")}</LinkButton>
          <LinkButton onClick={onOwn}>{t("Bring my own (.gguf)")}</LinkButton>
        </div>
        <p className="mt-3.5 text-[12px] leading-normal text-ink-faint">
          {deep
            ? tr("This PC can also run {deep} ({engine}, {size}) for the hardest questions. {add}", {
                deep: <b className="font-semibold text-ink-soft">{t("Deep")}</b>,
                engine: deep.display_name,
                size: gb(deep.size_bytes),
                add: <LinkButton onClick={onOther}>{t("Add it")}</LinkButton>,
              })
            : t("You can switch or add a second model any time in Settings.")}
        </p>
      </div>
    </div>
  );
}

function WhatItDoes() {
  // True of every engine on the ladder: all four Gemmas read photos and make
  // slides, documents and apps. (Setup used to say the light one couldn't.)
  const tiles: [string, IconName, string, string][] = [
    ["var(--m-sage)", "chat", t("Chat and study"), t("Questions, homework, explanations")],
    ["var(--m-jasmine)", "photo", t("Reads photos"), t("Paste a picture, ask about it")],
    ["var(--m-tangerine)", "doc", t("Slides and documents"), t("Decks, essays, study guides")],
    ["var(--m-wisteria)", "code", t("Builds apps"), t("Websites, games, tools")],
  ];
  return (
    <div className="mt-5 grid grid-cols-4 gap-2.5">
      {tiles.map(([color, icon, title, text]) => (
        <div
          key={title}
          className="rounded-[14px] border px-3 pb-[13px] pt-3 text-[12.5px] leading-snug"
          style={{
            background: `color-mix(in srgb, ${color} 22%, var(--surface-card))`,
            borderColor: `color-mix(in srgb, ${color} 40%, transparent)`,
          }}
        >
          <Icon name={icon} />
          <b className="mb-0.5 mt-2 block text-[13px] font-semibold text-ink">{title}</b>
          <span className="text-ink-soft">{text}</span>
        </div>
      ))}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Step 1b: the ladder
// ---------------------------------------------------------------------------

function LadderView({
  hw,
  models,
  byTier,
  cpuFastMoeEngine,
  best,
  chosen,
  customPickId,
  onChoose,
  onChooseCatalog,
  deepShown,
  deepFits,
  withDeep,
  onDeep,
  engine,
  onDownload,
  onOwn,
  onBack,
}: {
  hw: HardwareProfile;
  models: ModelStatus[];
  byTier: Record<Tier, ModelStatus | undefined>;
  cpuFastMoeEngine?: ModelStatus;
  best: Tier;
  chosen: Tier;
  customPickId: string | null;
  onChoose: (tier: Tier) => void;
  onChooseCatalog: (modelId: string) => void;
  deepShown: boolean;
  deepFits: boolean;
  withDeep: boolean;
  onDeep: (value: boolean) => void;
  engine: ModelStatus;
  onDownload: () => void;
  onOwn: () => void;
  onBack: () => void;
}) {
  const [showCatalog, setShowCatalog] = useState(false);
  const rungs = ladderForHardware(hw).filter((r) => r.tier !== "deep" || deepShown).filter((r) => byTier[r.tier]);
  const rungIds = new Set(rungs.map((r) => byTier[r.tier]?.id).filter(Boolean));
  const extraCatalog = models
    .filter((m) => !m.vision_action && !m.vision_captioner && !m.id.startsWith("custom:") && !rungIds.has(m.id))
    .sort((a, b) => a.size_bytes - b.size_bytes);
  const haveCard = hw.gpu_vram_gb > 0 ? t("{count} GB", { count: hw.gpu_vram_gb }) : t("none");
  return (
    <div className="w-full max-w-[940px]">
      <div className="text-center">
        <h1 className="m-0 text-[34px] leading-[1.15]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {t("Which one should answer you?")}
        </h1>
        <p className="mt-2.5 text-[14.5px] leading-relaxed text-ink-soft">
          {t("Pick one of our recommendations, browse the full catalog, or bring your own .gguf file.")}
        </p>
      </div>
      <div className="mt-[26px] grid gap-3.5" style={{ gridTemplateColumns: `repeat(${rungs.length}, 1fr)` }}>
        {rungs.map(({ tier }) => {
          const model = byTier[tier]!;
          const isDeep = tier === "deep";
          const ok = isDeep ? deepFits : fits(model, tier, hw);
          const selected = ok && (isDeep ? withDeep : !customPickId && tier === chosen);
          return (
            <button
              key={tier}
              type="button"
              disabled={!ok}
              aria-pressed={selected}
              onClick={() => (isDeep ? onDeep(!withDeep) : onChoose(tier))}
              className={
                "relative rounded-[18px] border px-[18px] pb-4 pt-[18px] text-left transition-spring " +
                (!ok
                  ? "cursor-default border-[var(--border)] bg-transparent opacity-55"
                  : selected
                    ? "-translate-y-[3px] cursor-pointer border-ink-rich bg-[var(--surface-card)] shadow-[var(--shadow-md)]"
                    : "cursor-pointer border-[var(--border)] bg-transparent hover:-translate-y-0.5 hover:shadow-[var(--shadow-sm)]")
              }
            >
              {tier === best && (
                <span className="absolute -top-2.5 left-4 rounded-full bg-[var(--m-jasmine)] px-[9px] py-[3px] text-[11px] font-semibold text-[var(--m-jasmine-deep)]">
                  {t("Best for this PC")}
                </span>
              )}
              {isDeep && (
                <span
                  className="absolute -top-2.5 left-4 rounded-full px-[9px] py-[3px] text-[11px] font-semibold text-[var(--m-wisteria-deep)]"
                  style={{ background: "color-mix(in srgb, var(--m-wisteria) 45%, var(--surface-card))" }}
                >
                  {t("Optional extra")}
                </span>
              )}
              <span
                aria-hidden="true"
                className={
                  "absolute right-4 top-4 grid h-5 w-5 place-items-center rounded-full border text-[11px] " +
                  (selected ? "border-ink-rich bg-ink-rich text-white" : "border-[var(--border)] text-transparent")
                }
              >
                ✓
              </span>
              <h3 className="m-0 mt-1 text-[26px]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
                {tierTitle(tier)}
              </h3>
              <div className="mt-1 text-[15.5px] font-semibold text-ink">{model.display_name}</div>
              <div className="mt-px text-[12px] text-ink-faint">{gb(model.size_bytes)}</div>
              <p className="mt-2.5 text-[13px] leading-snug text-ink-soft">
                {isDeep && !model.native_vision
                  ? t("Optional extra for the hardest questions. Text only (does not read photos).")
                  : tierText(tier)}
              </p>
              {!ok && (
                <div className="mt-3 border-t border-dashed border-[var(--border)] pt-[9px] text-[11.5px] text-ink-soft">
                  {t("Needs a graphics card with {need} GB. This PC has {have}.", { need: model.min_vram_gb, have: haveCard })}
                </div>
              )}
            </button>
          );
        })}
      </div>

      {cpuFastMoeEngine && (
        <button
          type="button"
          onClick={() => onChooseCatalog(cpuFastMoeEngine.id)}
          aria-pressed={customPickId === cpuFastMoeEngine.id}
          className={
            "mt-4 flex w-full items-center justify-between gap-4 rounded-[18px] border px-5 py-3.5 text-left transition-spring " +
            (customPickId === cpuFastMoeEngine.id
              ? "-translate-y-0.5 cursor-pointer border-ink-rich bg-[var(--surface-card)] shadow-[var(--shadow-md)]"
              : "cursor-pointer border-[var(--border)] bg-transparent hover:-translate-y-0.5 hover:shadow-[var(--shadow-sm)]")
          }
        >
          <div>
            <div className="flex items-center gap-2">
              <span
                className="rounded-full px-[9px] py-[2px] text-[11px] font-semibold text-[var(--m-sage-deep)]"
                style={{ background: "color-mix(in srgb, var(--m-sage) 26%, var(--surface-card))" }}
              >
                {t("Faster on laptops")}
              </span>
              <span className="text-[14.5px] font-semibold text-ink">{cpuFastMoeEngine.display_name}</span>
              <span className="text-[12px] text-ink-faint">{gb(cpuFastMoeEngine.size_bytes)}</span>
            </div>
            <div className="mt-1 text-[12.5px] text-ink-soft">
              {t("Answers quicker on laptops without a graphics card.")}
            </div>
          </div>
          <span
            aria-hidden="true"
            className={
              "grid h-5 w-5 shrink-0 place-items-center rounded-full border text-[11px] " +
              (customPickId === cpuFastMoeEngine.id
                ? "border-ink-rich bg-ink-rich text-white"
                : "border-[var(--border)] text-transparent")
            }
          >
            ✓
          </span>
        </button>
      )}

      {extraCatalog.length > 0 && (
        <div className="mt-4 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-5 py-3.5">
          <div className="flex items-center justify-between gap-3">
            <div>
              <div className="text-[13.5px] font-semibold text-ink">
                {t("Full model catalog ({count} more)", { count: extraCatalog.length })}
              </div>
              <div className="text-[12px] text-ink-soft">
                {t("Specialized models for coding, languages, and larger graphics cards.")}
              </div>
            </div>
            <LinkButton onClick={() => setShowCatalog((v) => !v)}>
              {showCatalog ? t("Hide catalog") : t("Browse all")}
            </LinkButton>
          </div>
          {showCatalog && (
            <div className="mt-3 grid max-h-[210px] grid-cols-2 gap-2 overflow-y-auto pr-1" style={{ scrollbarWidth: "thin" }}>
              {extraCatalog.map((m) => {
                const selected = customPickId === m.id;
                const canRun = m.runs_here || m.min_ram_gb <= hw.total_ram_gb;
                return (
                  <button
                    key={m.id}
                    type="button"
                    disabled={!canRun}
                    onClick={() => onChooseCatalog(m.id)}
                    className={
                      "rounded-xl border px-3.5 py-2.5 text-left transition-colors " +
                      (!canRun
                        ? "cursor-default border-[var(--divider)] opacity-50"
                        : selected
                          ? "cursor-pointer border-ink-rich bg-[var(--surface-sunken)]"
                          : "cursor-pointer border-[var(--divider)] hover:border-[var(--border-strong)]")
                    }
                  >
                    <div className="flex items-center justify-between gap-2 text-[13px] font-semibold text-ink">
                      <span className="truncate">{m.display_name}</span>
                      <span className="shrink-0 text-[11.5px] font-normal text-ink-faint">{gb(m.size_bytes)}</span>
                    </div>
                    <div className="mt-0.5 line-clamp-2 text-[11.5px] leading-snug text-ink-soft">
                      {t(m.blurb)}
                    </div>
                    {!canRun && (
                      <div className="mt-1 text-[11px] text-ink-faint">
                        {t("Needs ~{ram} GB memory", { ram: m.min_ram_gb })}
                      </div>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>
      )}

      <div className="mt-[22px] flex items-center justify-between gap-4">
        <div className="flex items-center gap-5">
          <LinkButton onClick={onBack}>{t("Back")}</LinkButton>
          <LinkButton onClick={onOwn}>{t("Bring my own (.gguf) →")}</LinkButton>
        </div>
        <DownloadButton engine={engine} extra={withDeep && deepFits ? byTier.deep : undefined} onClick={onDownload} />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Step 1c: bring your own .gguf model right in onboarding
// ---------------------------------------------------------------------------

function BringOwnView({
  models,
  onRefresh,
  onUseModel,
  onBack,
}: {
  models: ModelStatus[];
  onRefresh: () => Promise<ModelStatus[]>;
  onUseModel: (model: ModelStatus) => void;
  onBack: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const found = models.filter((m) => m.downloaded && !m.vision_action && !m.vision_captioner);

  async function pickFile() {
    setNote(null);
    const picked = await open({
      multiple: false,
      directory: false,
      filters: [{ name: "GGUF model", extensions: ["gguf"] }],
    }).catch(() => null);
    if (typeof picked !== "string") return;
    const normalized = picked.replace(/\\/g, "/");
    const lastSlash = normalized.lastIndexOf("/");
    const folder = lastSlash > 0 ? picked.slice(0, lastSlash) : picked;
    const fileName = normalized.slice(lastSlash + 1).toLowerCase();
    setBusy(true);
    try {
      await invoke("add_model_folder", { path: folder });
      const updated = await onRefresh();
      const match = updated.find(
        (m) => m.downloaded && m.path.replace(/\\/g, "/").toLowerCase().endsWith("/" + fileName),
      );
      if (match) {
        onUseModel(match);
      } else {
        setNote(t("Added that folder. If the file is a valid chat .gguf (250 MB+), pick it from the list below."));
      }
    } catch {
      setNote(t("Couldn't read that file. Make sure it's a valid .gguf model and try again."));
    } finally {
      setBusy(false);
    }
  }

  async function pickFolder() {
    setNote(null);
    const picked = await open({ directory: true, multiple: false }).catch(() => null);
    if (typeof picked !== "string") return;
    setBusy(true);
    try {
      await invoke("add_model_folder", { path: picked });
      await onRefresh();
      setNote(t("Scanned that folder. Any compatible .gguf models appear below."));
    } catch {
      setNote(t("Couldn't scan that folder. Try another one."));
    } finally {
      setBusy(false);
    }
  }

  async function rescan() {
    setBusy(true);
    setNote(null);
    try {
      await invoke("rescan_models");
      await onRefresh();
      setNote(t("Scanned Downloads, Desktop, Documents, LM Studio, Ollama, Jan and GPT4All."));
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="w-full max-w-[780px] rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] px-7 py-[26px] shadow-[var(--shadow-md)]">
      <div className="flex items-center gap-4">
        <TurtleMood mood="calm" width={68} />
        <div>
          <h1 className="m-0 text-[30px] leading-[1.15]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
            {t("Bring your own model")}
          </h1>
          <p className="mt-1 text-[14px] text-ink-soft">
            {t("Pick any .gguf file on this computer, or use one you already have from LM Studio, Ollama, Jan or GPT4All.")}
          </p>
        </div>
      </div>

      <div className="mt-5 flex flex-wrap gap-2.5">
        <button
          type="button"
          disabled={busy}
          onClick={() => void pickFile()}
          className="cursor-pointer rounded-xl border border-[var(--ink-rich)] bg-ink-rich px-4 py-2.5 text-[13.5px] font-medium text-white transition-all hover:brightness-110 disabled:opacity-50"
        >
          {t("Choose a .gguf file…")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void pickFolder()}
          className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-4 py-2.5 text-[13.5px] text-ink transition-colors hover:bg-[var(--surface-sunken)] disabled:opacity-50"
        >
          {t("Scan a folder…")}
        </button>
        <button
          type="button"
          disabled={busy}
          onClick={() => void rescan()}
          className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-3.5 py-2.5 text-[13px] text-ink-soft transition-colors hover:bg-[var(--surface-sunken)] disabled:opacity-50"
        >
          {busy ? t("Scanning…") : t("Auto-scan this PC")}
        </button>
      </div>

      {note && <p className="mt-2.5 text-[12.5px] text-[var(--m-sage-deep)]">{note}</p>}

      <div className="mt-5">
        <div className="mb-2 text-[11.5px] font-semibold uppercase tracking-[.06em] text-ink-faint">
          {found.length > 0
            ? t("Ready on this computer ({count})", { count: found.length })
            : t("No local .gguf models found yet")}
        </div>
        {found.length > 0 ? (
          <div className="max-h-[240px] divide-y divide-[var(--divider)] overflow-y-auto rounded-xl border border-[var(--divider)] bg-[var(--surface-sunken)]/40 px-3.5" style={{ scrollbarWidth: "thin" }}>
            {found.map((m) => (
              <div key={m.id} className="flex items-center justify-between gap-3 py-2.5">
                <div className="min-w-0">
                  <div className="truncate text-[13.5px] font-semibold text-ink">{m.display_name}</div>
                  <div className="truncate text-[12px] text-ink-faint">
                    {gb(m.size_bytes)} · {t(m.blurb)}
                  </div>
                </div>
                <button
                  type="button"
                  onClick={() => onUseModel(m)}
                  className="shrink-0 cursor-pointer rounded-lg border border-[var(--ink-rich)] bg-ink-rich px-3 py-1.5 text-[12.5px] font-medium text-white hover:brightness-110"
                >
                  {t("Use this model")}
                </button>
              </div>
            ))}
          </div>
        ) : (
          <div className="rounded-xl bg-[var(--surface-sunken)] px-4 py-3 text-[13px] text-ink-soft">
            {t("Choose a .gguf file above, or go back and let GreenCube download the best engine for your PC automatically.")}
          </div>
        )}
      </div>

      <div className="mt-5 flex items-center justify-between">
        <LinkButton onClick={onBack}>{t("Back to recommendation")}</LinkButton>
        <span className="text-[12px] text-ink-faint">{t("No download needed for models already on this PC.")}</span>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Step 2: the download, and what to do meanwhile
// ---------------------------------------------------------------------------

type Phase = "checking" | "downloading" | "offline" | "stopped" | "no-room" | "warming" | "ready";

function DownloadView({
  hw,
  engine,
  deep,
  dlProgress,
  onDownloadStarted,
  onReady,
  onDone,
}: {
  hw: HardwareProfile;
  engine: ModelStatus;
  deep?: ModelStatus;
  dlProgress: Record<string, number>;
  onDownloadStarted: (modelId: string) => void;
  onReady: () => void;
  onDone: () => void;
}) {
  const [phase, setPhase] = useState<Phase>(engine.downloaded ? "warming" : "checking");
  const [bytes, setBytes] = useState(0);
  const [total, setTotal] = useState(engine.size_bytes);
  const [speed, setSpeed] = useState<number | null>(null); // bytes per second, measured
  const [errorDetail, setErrorDetail] = useState("");
  const [freeBytes, setFreeBytes] = useState(0);
  const [tab, setTab] = useState(0);
  const [seen, setSeen] = useState<Set<number>>(() => new Set([0]));
  const [name, setName] = useState("");
  const [firstTry, setFirstTry] = useState<number | null>(null);
  const samples = useRef<{ at: number; bytes: number }[]>([]);
  const phaseRef = useRef(phase);
  phaseRef.current = phase;

  // Name, pre-filled from the computer as before. Saved as they go, so the
  // ready screen never throws away a half-typed name.
  useEffect(() => {
    invoke<string>("get_user_display_name").then((n) => setName(n ?? "")).catch(() => {});
  }, []);

  function saveName(value: string) {
    void invoke("set_user_display_name", { name: value.trim() })
      .then(() => window.dispatchEvent(new Event("gc-name-changed")))
      .catch(() => {});
  }

  function start() {
    setErrorDetail("");
    invoke<number | null>("engine_disk_free")
      .then((free) => {
        const needed = Math.max(0, engine.size_bytes + engine.mmproj_size_bytes - bytes) + DISK_MARGIN_BYTES;
        if (free != null && free < needed) {
          setFreeBytes(free);
          setPhase("no-room");
          return;
        }
        setPhase(navigator.onLine ? "downloading" : "offline");
        onDownloadStarted(engine.id);
        invoke("download_model", { modelId: engine.id }).catch((e) => fail(String(e)));
      })
      .catch(() => {
        setPhase("downloading");
        onDownloadStarted(engine.id);
        invoke("download_model", { modelId: engine.id }).catch((e) => fail(String(e)));
      });
  }

  function fail(detail: string) {
    setErrorDetail(detail);
    setPhase(navigator.onLine ? "stopped" : "offline");
  }

  // Bytes, speed and the finish, from the downloader's own events.
  useEffect(() => {
    const unsubs: Promise<() => void>[] = [
      listen<{ model_id: string; downloaded_bytes: number; total_bytes: number }>("download-progress", (event) => {
        if (event.payload.model_id !== engine.id) return;
        const now = performance.now();
        setBytes(event.payload.downloaded_bytes);
        if (event.payload.total_bytes > 0) setTotal(event.payload.total_bytes);
        if (phaseRef.current === "offline" || phaseRef.current === "stopped") setPhase("downloading");
        // Speed over the last ten seconds of real bytes: steady, and honest.
        const list = samples.current;
        list.push({ at: now, bytes: event.payload.downloaded_bytes });
        while (list.length > 2 && now - list[0].at > 10_000) list.shift();
        const span = (now - list[0].at) / 1000;
        if (span >= 3) setSpeed((event.payload.downloaded_bytes - list[0].bytes) / span);
      }),
      listen<DownloadComplete>("download-complete", (event) => {
        if (event.payload.model_id === engine.id) {
          setBytes(total);
          setPhase("warming");
        }
      }),
      listen<DownloadError>("download-error", (event) => {
        if (event.payload.model_id === engine.id) fail(event.payload.error);
      }),
    ];
    // No internet: the download waits, and carries on by itself when it's back
    // (the downloader resumes where it stopped).
    const offline = () => {
      if (phaseRef.current === "downloading") setPhase("offline");
    };
    const online = () => {
      if (phaseRef.current === "offline") start();
    };
    window.addEventListener("offline", offline);
    window.addEventListener("online", online);
    if (!engine.downloaded) start();
    return () => {
      window.removeEventListener("offline", offline);
      window.removeEventListener("online", online);
      unsubs.forEach((p) => void p.then((fn) => fn()));
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // Getting it ready: warm the engine now (load + read its instructions, and the
  // first-launch driver warm-up) while they're still on this screen, so their
  // first message doesn't pay it. Deep, if they asked for it, starts after.
  useEffect(() => {
    if (phase !== "warming") return;
    if (deep && !deep.downloaded) {
      onDownloadStarted(deep.id);
      void invoke("download_model", { modelId: deep.id }).catch(() => {});
    }
    void invoke("preload_chosen_engine").catch(() => {});
    const began = Date.now();
    const timer = window.setInterval(() => {
      invoke<string>("engine_warm_state")
        .then((state) => {
          const waited = Date.now() - began;
          // "idle" after a moment = the app chose to load it with the first
          // message (tight memory); two minutes = never keep anyone here.
          if (state === "ready" || (state === "idle" && waited > 4000) || waited > 120_000) {
            window.clearInterval(timer);
            saveName(name);
            setPhase("ready");
            onReady();
          }
        })
        .catch(() => {
          window.clearInterval(timer);
          setPhase("ready");
          onReady();
        });
    }, 1000);
    return () => window.clearInterval(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [phase]);

  if (phase === "ready") {
    return <ReadyView hw={hw} engine={engine} name={name} deep={deep} dlProgress={dlProgress} onDone={onDone} />;
  }

  const pct = total > 0 ? Math.min(100, (bytes / total) * 100) : 0;
  const tabs = [t("Your name"), t("A note from Hector"), t("Your look"), t("First thing to try")];
  const tries = firstTryCards();

  return (
    <div className="w-full max-w-[860px]">
      <div className="rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] px-6 pb-4 pt-[18px] shadow-[var(--shadow-sm)]">
        <div className="flex items-baseline justify-between gap-4">
          <div className="text-[14px] text-ink">
            {phase === "warming" ? (
              <>
                <b className="font-semibold">{t("Getting it ready")}</b>
                <span className="text-ink-soft"> · {t("Waking the engine up on this PC, so your first answer comes quickly.")}</span>
              </>
            ) : (
              tr("Downloading {engine}", { engine: <b className="font-semibold">{engine.display_name}</b> })
            )}
          </div>
          <div className="shrink-0 text-[12.5px] tabular-nums text-ink-soft">
            {phase === "downloading" || phase === "offline" || phase === "stopped" ? progressLine(bytes, total, speed) : null}
          </div>
        </div>
        <div className="relative mt-1 h-16">
          <div className="absolute inset-x-0 bottom-2.5 h-1.5 rounded-full border border-[var(--divider)] bg-[var(--surface-sunken)]" />
          <div
            className="absolute bottom-2.5 left-0 h-1.5 rounded-full bg-[var(--m-sage)] transition-[width] duration-700 ease-linear"
            style={{ width: `${phase === "warming" ? 100 : pct}%` }}
          />
          <div
            className="absolute bottom-2.5 -translate-x-[70%] transition-[left] duration-700 ease-linear"
            style={{ left: `${Math.max(6, phase === "warming" ? 100 : pct)}%` }}
          >
            <TurtleRunner running={phase === "downloading" || phase === "checking"} />
          </div>
        </div>
        {phase === "offline" && (
          <Trouble>{tr("{b} The download is paused and carries on by itself when you're back online.", { b: <b className="font-semibold">{t("No internet right now.")}</b> })}</Trouble>
        )}
        {phase === "stopped" && (
          <Trouble action={<SmallButton onClick={start}>{t("Try again")}</SmallButton>} detail={errorDetail}>
            {tr("{b} It picks up where it left off.", { b: <b className="font-semibold">{t("The download stopped.")}</b> })}
          </Trouble>
        )}
        {phase === "no-room" && (
          <Trouble action={<SmallButton onClick={start}>{t("Try again")}</SmallButton>}>
            {tr("{b} This needs {size} and the drive has {free} free. Free up some space, then press Try again.", {
              b: <b className="font-semibold">{t("Not enough room on this PC.")}</b>,
              size: gb(engine.size_bytes + engine.mmproj_size_bytes + DISK_MARGIN_BYTES),
              free: gb(freeBytes),
            })}
          </Trouble>
        )}
      </div>

      <div className="mt-[18px] grid grid-cols-[180px_1fr] gap-[22px]">
        <div className="flex flex-col gap-1 pt-1.5">
          {tabs.map((label, i) => (
            <button
              key={label}
              type="button"
              onClick={() => {
                setTab(i);
                setSeen((s) => new Set(s).add(i));
              }}
              className={
                "flex cursor-pointer items-center gap-2.5 rounded-[10px] border-0 px-3 py-[9px] text-left text-[13.5px] " +
                (tab === i ? "bg-[var(--surface-card)] text-ink shadow-[var(--shadow-sm)]" : "bg-transparent text-ink-soft")
              }
            >
              <span
                className={
                  "grid h-5 w-5 flex-none place-items-center rounded-full border text-[11px] " +
                  (seen.has(i) && tab !== i ? "border-[var(--m-sage)] bg-[var(--m-sage)] text-white" : "border-[var(--border)]")
                }
              >
                {seen.has(i) && tab !== i ? "✓" : i + 1}
              </span>
              {label}
            </button>
          ))}
          <div className="px-3 py-2.5 text-[11.5px] leading-snug text-ink-faint">{t("All optional. Do them while it downloads.")}</div>
        </div>

        <div className="flex min-h-[330px] flex-col rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] px-7 py-[26px] shadow-[var(--shadow-md)]">
          {tab === 0 && (
            <>
              <PaneTitle>{t("What should GreenCube call you?")}</PaneTitle>
              <p className="mt-2 text-[14px] text-ink-soft">{t("It greets you with it. You can change it any time in Settings.")}</p>
              <input
                autoFocus
                value={name}
                maxLength={40}
                aria-label={t("Your name")}
                placeholder={t("Your name")}
                onChange={(e) => setName(e.target.value)}
                onBlur={() => saveName(name)}
                onKeyDown={(e) => {
                  if (e.key === "Enter") {
                    saveName(name);
                    setTab(1);
                    setSeen((s) => new Set(s).add(1));
                  }
                }}
                className="mt-[18px] w-full rounded-xl border border-[var(--border)] bg-white px-4 py-[13px] text-[18px] text-ink outline-none focus:border-[var(--m-sage)]"
              />
              <div className="mt-4 text-[24px] text-ink-soft" style={{ fontFamily: "var(--serif)" }}>
                {name.trim() ? t("{greeting}, {name}.", { greeting: timeGreeting(), name: name.trim() }) : `${timeGreeting()}.`}
              </div>
              <PaneFoot onNext={() => { saveName(name); setTab(1); setSeen((s) => new Set(s).add(1)); }} />
            </>
          )}
          {tab === 1 && (
            <>
              <FounderNote />
              <PaneFoot onNext={() => { setTab(2); setSeen((s) => new Set(s).add(2)); }} />
            </>
          )}
          {tab === 2 && (
            <>
              {/* Themes (Hector, 19 Nov): "New each time" is already picked; a favourite is one click. */}
              <PaneTitle>{t("Pick a look for your home screen")}</PaneTitle>
              <p className="mt-2 text-[14px] text-ink-soft">{t("It changes each time you open GreenCube, or pick a favourite. Chats always stay plain. Change it any time in Settings.")}</p>
              <div className="mt-[18px] p-1">
                <ThemeChoice />
              </div>
              <PaneFoot onNext={() => { setTab(3); setSeen((s) => new Set(s).add(3)); }} />
            </>
          )}
          {tab === 3 && (
            <>
              <PaneTitle>{t("What do you want to try first?")}</PaneTitle>
              <p className="mt-2 text-[14px] text-ink-soft">{t("Pick one and it'll be ready to send when GreenCube opens. Just press Enter.")}</p>
              <div className="mt-[18px] grid grid-cols-3 gap-3">
                {tries.map((card, i) => (
                  <button
                    key={card.kind}
                    type="button"
                    aria-pressed={firstTry === i}
                    onClick={() => {
                      setFirstTry(i);
                      rememberPickedPrompt(card.prompt);
                    }}
                    className={
                      "cursor-pointer rounded-2xl border-[1.5px] px-[15px] py-3.5 text-left text-ink transition-spring hover:-translate-y-0.5 " +
                      (firstTry === i ? "border-ink-rich shadow-[var(--shadow-md)]" : "border-transparent")
                    }
                    style={{ background: `color-mix(in srgb, ${card.color} 22%, var(--surface-card))` }}
                  >
                    <Icon name={TRY_ICON[card.kind]} />
                    <b className="mt-2 block text-[14px] font-semibold">{card.title}</b>
                    <span className="text-[12.5px] text-ink-soft">“{card.prompt}”</span>
                  </button>
                ))}
              </div>
            </>
          )}
        </div>
      </div>
    </div>
  );
}

function progressLine(bytes: number, total: number, speed: number | null): string {
  const done = (bytes / 1e9).toFixed(1);
  const all = (total / 1e9).toFixed(1);
  if (!speed || speed <= 0) return t("{done} of {total} GB", { done, total: all });
  const mbps = (speed / 1e6).toFixed(speed < 1e7 ? 1 : 0);
  // Cautious on purpose: better to finish early than late.
  const seconds = ((total - bytes) / speed) * 1.15;
  const left =
    seconds < 60 ? t("less than a minute left") : t("about {count} min left", { count: Math.ceil(seconds / 60) });
  return t("{done} of {total} GB · {speed} MB/s · {left}", { done, total: all, speed: mbps, left });
}

function timeGreeting(): string {
  const h = new Date().getHours();
  return h < 5 ? t("Working late") : h < 12 ? t("Good morning") : h < 18 ? t("Good afternoon") : t("Good evening");
}

function FounderNote() {
  return (
    <div
      className="relative mt-1 rounded-md border border-[var(--divider)] px-[26px] pb-[18px] pt-[22px]"
      style={{
        background: "#FFFDF7",
        backgroundImage: "repeating-linear-gradient(transparent 0 27px, #EFE8D8 27px 28px)",
        backgroundPosition: "0 14px",
        boxShadow: "0 1px 0 #EFE9DC, 0 10px 24px rgba(60,50,30,.08)",
      }}
    >
      <span
        aria-hidden="true"
        className="absolute -top-2.5 left-1/2 h-[22px] w-[90px] -translate-x-1/2 rotate-2"
        style={{ background: "color-mix(in srgb, var(--m-jasmine) 70%, transparent)" }}
      />
      <div className="text-[30px]" style={{ fontFamily: "var(--serif)" }}>
        {t("A note from Hector")}
      </div>
      <p className="mt-1 text-[14px] leading-[28px] text-[var(--ink-reading)]">
        {t("I wanted an AI I could own, so I built one. GreenCube runs on your PC: your chats stay on it, it works without internet, and there's no limit on how much you use it. You pay once, and it's yours.")}
      </p>
      <p className="mt-1 text-[14px] leading-[28px] text-[var(--ink-reading)]">
        {t("Every PC is different. If GreenCube isn't right for you, you have 15 days to change your mind: email me and I'll refund you in full.")}
      </p>
      <div className="mt-2.5 flex items-end justify-between">
        <span className="text-[30px] italic leading-none text-[var(--m-sage-deep)]" style={{ fontFamily: "var(--serif)", fontWeight: 500 }}>
          Hector
        </span>
        <span className="text-right text-[12px] leading-normal text-ink-faint">
          {t("Co-founder of GreenCube")}
          <br />
          hector.gras@greencube.app
        </span>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Step 3: ready
// ---------------------------------------------------------------------------

function ReadyView({
  hw,
  engine,
  name,
  deep,
  dlProgress,
  onDone,
}: {
  hw: HardwareProfile;
  engine: ModelStatus;
  name: string;
  deep?: ModelStatus;
  dlProgress: Record<string, number>;
  onDone: () => void;
}) {
  const [autostart, setAutostart] = useState(false);
  const usesCard = hw.gpu_acceleration_enabled && hw.gpu_vram_gb >= engine.min_vram_gb;

  async function go() {
    if (autostart) await invoke("set_autostart", { enabled: true }).catch(() => {});
    window.dispatchEvent(new Event(FIRST_TRY_READY_EVENT));
    onDone();
  }

  return (
    <div className="mt-6 text-center">
      <div className="mx-auto w-[170px]">
        <TurtleMood mood="cheer" width={170} />
      </div>
      <h1 className="m-0 text-[38px] leading-[1.15]" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
        {name.trim()
          ? tr("Ready, {name}.", { name: <em className="text-[var(--m-sage-deep)]">{name.trim()}</em> })
          : t("Ready.")}
      </h1>
      <p className="mt-2.5 text-[14.5px] text-ink-soft">{t("Everything runs on this computer from now on.")}</p>
      <div className="mt-3.5 flex flex-wrap justify-center gap-2">
        <Chip ok>{engine.display_name}</Chip>
        {usesCard && <Chip ok>{t("Uses the graphics card")}</Chip>}
        <Chip ok>{t("Works offline")}</Chip>
      </div>
      {deep && (
        <p className="mt-3 text-[12.5px] text-ink-faint">
          {t("Deep keeps downloading in the background ({percent}%). You can start now.", { percent: dlProgress[deep.id] ?? 0 })}
        </p>
      )}
      <div className="mt-[22px] flex flex-col items-center gap-3">
        <button
          type="button"
          onClick={() => void go()}
          className="cursor-pointer rounded-xl border-0 bg-ink-rich px-[26px] py-[13px] text-[14.5px] text-white shadow-[var(--shadow-sm)] transition-spring hover:brightness-110"
        >
          {t("Start chatting")}
        </button>
        <label className="flex max-w-[460px] cursor-pointer items-start gap-2 text-left text-[12.5px] text-ink-soft">
          <input type="checkbox" checked={autostart} onChange={(e) => setAutostart(e.target.checked)} className="mt-0.5 h-4 w-4 accent-ink-rich" />
          {t("Open GreenCube when I sign in to Windows, so it's ready the moment I need it.")}
        </label>
      </div>
      {/* The brand's sign-off (Hector, 2026-11-10): quiet, never a headline. */}
      <p className="m-0 mt-7 text-[15px] italic text-ink-faint" style={{ fontFamily: "var(--serif)" }}>
        {t("You are infinite.")}
      </p>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Small parts
// ---------------------------------------------------------------------------

function StepDots({ step }: { step: number }) {
  return (
    <div className="flex items-center gap-1.5 text-[11.5px] text-ink-faint">
      {[1, 2, 3].map((i) => (
        <i
          key={i}
          className={"block h-1.5 rounded-full " + (i === step ? "w-[22px] bg-ink-rich" : i < step ? "w-1.5 bg-ink-rich/40" : "w-1.5 bg-[var(--border)]")}
        />
      ))}
      <span className="ml-1.5">{t("Step {step} of 3", { step })}</span>
    </div>
  );
}

function DownloadButton({ engine, extra, onClick }: { engine: ModelStatus; extra?: ModelStatus; onClick: () => void }) {
  const size = engine.size_bytes + (extra?.size_bytes ?? 0);
  return (
    <button
      type="button"
      onClick={onClick}
      className="cursor-pointer rounded-xl border-0 bg-ink-rich px-[26px] py-[13px] text-[14.5px] text-white shadow-[var(--shadow-sm)] transition-spring hover:brightness-110"
    >
      {engine.downloaded && !extra ? t("Use it") : t("Download it")}
      {!(engine.downloaded && !extra) && <small className="ml-1.5 text-[12.5px] opacity-70">{gb(size)}</small>}
    </button>
  );
}

function LinkButton({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className="cursor-pointer border-0 bg-transparent p-0 text-[13px] text-ink-soft underline decoration-[var(--border)] underline-offset-[3px] hover:text-ink"
    >
      {children}
    </button>
  );
}

function SmallButton({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="shrink-0 cursor-pointer rounded-lg border-0 bg-ink-rich px-3 py-1.5 text-[12.5px] text-white">
      {children}
    </button>
  );
}

function Trouble({ children, action, detail }: { children: ReactNode; action?: ReactNode; detail?: string }) {
  return (
    <div
      className="mt-2.5 rounded-xl border px-3.5 py-2.5 text-[13px] leading-snug text-ink"
      style={{
        background: "color-mix(in srgb, var(--m-tangerine) 14%, var(--surface-card))",
        borderColor: "color-mix(in srgb, var(--m-tangerine) 40%, transparent)",
      }}
    >
      <div className="flex items-center justify-between gap-3.5">
        <span>{children}</span>
        {action}
      </div>
      {detail && (
        <details className="mt-1 text-[11.5px] text-ink-soft">
          <summary className="cursor-pointer">{t("Details")}</summary>
          <div className="mt-1 break-words">{detail}</div>
        </details>
      )}
    </div>
  );
}

function PaneTitle({ children }: { children: ReactNode }) {
  return (
    <h2 className="m-0 text-[24px] leading-tight" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
      {children}
    </h2>
  );
}

function PaneFoot({ onNext }: { onNext: () => void }) {
  return (
    <div className="mt-auto flex items-center justify-end pt-[18px]">
      <button type="button" onClick={onNext} className="cursor-pointer rounded-[10px] border-0 bg-ink-rich px-4 py-2 text-[13px] text-white">
        {t("Next")}
      </button>
    </div>
  );
}

function Chip({ children, icon, ok }: { children: ReactNode; icon?: IconName; ok?: boolean }) {
  return (
    <span
      className={
        "inline-flex items-center gap-1.5 rounded-full border px-2.5 py-1 text-[12px] " +
        (ok ? "text-[var(--m-sage-deep)]" : "border-[var(--divider)] bg-[var(--surface-sunken)] text-ink-soft")
      }
      style={
        ok
          ? { background: "color-mix(in srgb, var(--m-sage) 18%, var(--surface-card))", borderColor: "color-mix(in srgb, var(--m-sage) 40%, transparent)" }
          : undefined
      }
    >
      {icon && <Icon name={icon} size={14} />}
      {children}
    </span>
  );
}

const TRY_ICON: Record<FirstTryKind, IconName> = { deck: "doc", cards: "cards", drawing: "draw" };

type IconName = "chat" | "photo" | "doc" | "code" | "mem" | "card" | "cards" | "draw";

function Icon({ name, size = 22 }: { name: IconName; size?: number }) {
  const paths: Record<IconName, ReactNode> = {
    chat: <path d="M4 6.5c0-1.4 1.1-2.5 2.5-2.5h11c1.4 0 2.5 1.1 2.5 2.5v7c0 1.4-1.1 2.5-2.5 2.5H10l-4 3.5V16h0c-1.1 0-2-.9-2-2z" />,
    photo: (
      <>
        <rect x="3.5" y="5" width="17" height="14" rx="2.5" />
        <circle cx="9" cy="10" r="1.8" />
        <path d="M4 17l5-4.5 4 3.5 3-2.5 4 3.5" />
      </>
    ),
    doc: (
      <>
        <path d="M7 3.5h7l4 4v13H7z" />
        <path d="M14 3.5v4h4M9.5 12h6M9.5 15.5h6" />
      </>
    ),
    code: <path d="M8.5 8 4.5 12l4 4M15.5 8l4 4-4 4M13.5 6l-3 12" />,
    mem: (
      <>
        <rect x="3" y="7" width="18" height="10" rx="1.5" />
        <path d="M7 7v10M11 7v10M15 7v10M19 7v10" opacity=".5" />
      </>
    ),
    card: (
      <>
        <rect x="3" y="6" width="18" height="12" rx="2" />
        <circle cx="15" cy="12" r="3" />
        <path d="M6 9h4M6 12h4" />
      </>
    ),
    cards: (
      <>
        <rect x="3.5" y="7" width="13" height="10" rx="2" />
        <path d="M7.5 7V5.5a1.5 1.5 0 0 1 1.5-1.5h10a1.5 1.5 0 0 1 1.5 1.5v8a1.5 1.5 0 0 1-1.5 1.5h-2.5" />
      </>
    ),
    draw: (
      <>
        <path d="M4 20l1.2-4.2L15.5 5.5l3 3L8.2 18.8z" />
        <path d="M13.5 7.5l3 3" />
      </>
    ),
  };
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="#3A3936" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      {paths[name]}
    </svg>
  );
}

// Pencil-drawn hills along the bottom of setup.
function Hills() {
  return (
    <svg className="pointer-events-none absolute inset-x-0 bottom-0 z-[1] h-[110px] w-full" viewBox="0 0 1100 110" preserveAspectRatio="none" aria-hidden="true">
      <defs>
        <filter id="gc-setup-pencil">
          <feTurbulence type="fractalNoise" baseFrequency=".03" numOctaves="2" seed="4" />
          <feDisplacementMap in="SourceGraphic" scale="3" />
        </filter>
      </defs>
      <g filter="url(#gc-setup-pencil)" stroke="#3A3936" strokeWidth="1.6" strokeLinejoin="round">
        <path d="M0,68 C160,30 300,42 420,60 C560,82 640,36 800,40 C930,44 1010,70 1100,56 L1100,110 L0,110 Z" fill="#C9D9A8" />
        <path d="M0,86 C140,62 260,74 380,88 C520,102 640,72 780,76 C920,80 1010,94 1100,84 L1100,110 L0,110 Z" fill="#AFCB7C" />
      </g>
    </svg>
  );
}
