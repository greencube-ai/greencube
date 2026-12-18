import { useEffect, useRef, useState } from "react";
import type { ModelStatus } from "../types";
import { t } from "../i18n";

// Which model is answering — shown, and changeable, right where you type.
//
// It lives in the composer rather than buried in Settings because the choice is
// per-message in spirit: "this one's being slow, try the small one" is a thought
// you have mid-conversation, not something you go hunting through preferences
// for. Each option carries one honest line about the trade-off, since "Qwen3.5
// 9B" means nothing to the person we built this for.

interface ModelPickerProps {
  /** Every catalog entry; this component decides what is pickable. */
  models: ModelStatus[];
  /** The user's explicit choice, or null when selection is automatic. */
  selectedId: string | null;
  onSelect: (id: string | null) => void;
  disabled?: boolean;
  /** Opens Settings, where models are downloaded and removed. */
  onManage?: () => void;
}

export default function ModelPicker({
  models,
  selectedId,
  onSelect,
  disabled,
  onManage,
}: ModelPickerProps) {
  const [open, setOpen] = useState(false);
  const [query, setQuery] = useState("");
  const containerRef = useRef<HTMLDivElement>(null);

  // A fresh search each time it opens.
  useEffect(() => {
    if (!open) setQuery("");
    // Notices over the screen (low memory) step aside for the engine list.
    else window.dispatchEvent(new Event("gc-engine-menu-open"));
  }, [open]);

  useEffect(() => {
    if (!open) return;
    function onClickOutside(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
      }
    }
    function onEscape(e: KeyboardEvent) {
      if (e.key === "Escape") setOpen(false);
    }
    document.addEventListener("mousedown", onClickOutside);
    document.addEventListener("keydown", onEscape);
    return () => {
      document.removeEventListener("mousedown", onClickOutside);
      document.removeEventListener("keydown", onEscape);
    };
  }, [open]);

  // Only what can actually answer a chat message right now: on this disk, and
  // not one of the behind-the-scenes helpers (the image reader, the screen
  // reader). Offering a model that isn't downloaded would be a dead end.
  const choices = models.filter(
    (m) => m.downloaded && !m.vision_captioner && !m.vision_action,
  );
  const autoModel = models.find((m) => m.recommended);
  const active = choices.find((m) => m.id === selectedId) ?? null;

  // Shown even with a single model installed.
  //
  // It used to hide below two, on the reasoning that a picker with one entry is
  // noise. But it is the only place that says which model is answering you, and
  // the only route to getting another — so hiding it taught nobody it existed.
  // Someone who never installs a second engine never learns they could, and
  // "which model am I even using?" has no answer anywhere in the app.
  //
  // With one model the menu lists that model and the line about adding more,
  // which is exactly the information a person in that position is missing.
  // Nothing downloaded at all is still nothing to show.
  if (choices.length === 0) return null;

  // The recommended engine's name only when it is here to answer: Marcello's
  // button said E4B while LFM, the one he had, answered (2026-10-01).
  const autoReady = autoModel?.downloaded ? autoModel : undefined;
  const label = active ? active.display_name : autoReady?.display_name ?? "Automatic";
  // A search box once the list is long enough to scroll. With eight engines
  // installed the menu ran past its fixed height with the scrollbar hidden,
  // so Mellum, last in the list, looked missing (Hector, 2026-09-27).
  const searchable = choices.length > 4;
  const needle = query.trim().toLowerCase();
  const shown = needle
    ? choices.filter((m) =>
        [m.display_name, m.name, m.blurb, m.coding_specialist ? "code coding" : ""]
          .join(" ")
          .toLowerCase()
          .includes(needle),
      )
    : choices;

  return (
    <div ref={containerRef} className="relative shrink-0">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        disabled={disabled}
        title={t("Choose which model answers")}
        aria-haspopup="listbox"
        aria-expanded={open}
        className="flex items-center gap-1 rounded-full border border-[var(--hairline)] bg-transparent px-2.5 py-1 text-[11px] text-ink-soft transition-colors duration-base hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink disabled:opacity-40 cursor-pointer"
      >
        <span className="max-w-[120px] truncate">{label}</span>
        {!active && <span className="text-ink-faint">{t("· auto")}</span>}
        <svg width="8" height="8" viewBox="0 0 10 10" fill="none" className="opacity-50">
          <path d="M2 3.5L5 6.5L8 3.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round" />
        </svg>
      </button>

      {open && (
        <div
          role="listbox"
          className="absolute bottom-full left-0 z-20 mb-2 flex max-h-[min(340px,46vh)] w-[300px] flex-col overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-card)] py-1 shadow-lg"
        >
          <div className="shrink-0 px-3 pb-1.5 pt-1.5 text-[10.5px] leading-snug text-ink-faint">
            {t("Bigger models know more but reply more slowly.")}
          </div>
          {searchable && (
            <div className="shrink-0 px-2 pb-1">
              <input
                type="text"
                autoFocus
                value={query}
                onChange={(event) => setQuery(event.target.value)}
                placeholder={`Search ${choices.length} models`}
                aria-label={t("Search models")}
                className="w-full rounded-lg border border-[var(--hairline)] bg-transparent px-2.5 py-1.5 text-[12px] text-ink outline-none placeholder:text-ink-faint focus:border-[var(--accent)]"
              />
            </div>
          )}
          <div className="min-h-0 flex-1 overflow-y-auto" style={{ scrollbarWidth: "thin" }}>

          {!needle && <Row
            title={t("Automatic")}
            blurb={
              autoReady
                ? t("Picks the best fit for this computer — currently {engine}.", { engine: autoReady.display_name })
                : autoModel
                  ? t("Uses the models you have. The best one for this computer, {engine}, isn't downloaded yet — get it in Settings.", { engine: autoModel.display_name })
                  : t("Picks the best fit for this computer.")
            }
            selected={!selectedId}
            onClick={() => {
              onSelect(null);
              setOpen(false);
            }}
          />}

          {!needle && <div className="my-1 h-px bg-[var(--surface-sunken)]" />}

          {shown.length === 0 && (
            <div className="px-3 py-2 text-[11.5px] text-ink-faint">{t("No model matches “{query}”.", { query: query.trim() })}</div>
          )}
          {shown.map((m) => (
            <Row
              key={m.id}
              title={m.display_name}
              tag={m.coding_specialist ? "Code" : undefined}
              blurb={m.blurb}
              selected={selectedId === m.id}
              onClick={() => {
                onSelect(m.id);
                setOpen(false);
              }}
            />
          ))}

          </div>

          {onManage && (
            <>
              <div className="my-1 h-px bg-[var(--surface-sunken)]" />
              <button
                type="button"
                onClick={() => {
                  setOpen(false);
                  onManage();
                }}
                className="w-full cursor-pointer border-0 bg-transparent px-3 py-1.5 text-left text-[11.5px] text-ink-soft transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
              >
                {t("Add or remove models in Settings →")}
              </button>
            </>
          )}
        </div>
      )}
    </div>
  );
}

function Row({
  title,
  tag,
  blurb,
  selected,
  onClick,
}: {
  title: string;
  /** A short label beside the name, e.g. "Code" for a coding engine. */
  tag?: string;
  blurb: string;
  selected: boolean;
  onClick: () => void;
}) {
  return (
    <button
      type="button"
      role="option"
      aria-selected={selected}
      onClick={onClick}
      className={`flex w-full cursor-pointer items-start gap-2 border-0 bg-transparent px-3 py-2 text-left transition-colors hover:bg-[var(--surface-sunken)] ${
        selected ? "bg-[var(--surface-sunken)]" : ""
      }`}
    >
      <span className="mt-[3px] w-3 shrink-0 text-[11px] text-[var(--accent)]">
        {selected ? "✓" : ""}
      </span>
      <span className="min-w-0">
        <span className={`flex items-center gap-1.5 text-[12.5px] text-ink ${selected ? "font-semibold" : ""}`}>
          {title}
          {tag && (
            <span className="rounded-full bg-[var(--chip-warm)] px-1.5 py-px text-[9.5px] font-medium uppercase tracking-wide text-ink-soft">
              {tag}
            </span>
          )}
        </span>
        <span className="mt-0.5 block text-[11px] leading-snug text-ink-soft">{blurb}</span>
      </span>
    </button>
  );
}
