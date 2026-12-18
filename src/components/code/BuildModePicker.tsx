import { useEffect, useRef, useState } from "react";
import { ChevronDown, ClipboardList, Hand, Zap } from "lucide-react";
import { useBuildMode, type BuildMode } from "../../lib/buildMode";
import { t, msg } from "../../i18n";

const MODES: { mode: BuildMode; label: string; line: string; icon: typeof Hand }[] = [
  { mode: "manual", label: msg("Manual"), line: msg("You accept every change before it's saved."), icon: Hand },
  { mode: "auto", label: msg("Auto"), line: msg("Keeps going until the task is done."), icon: Zap },
  { mode: "plan", label: msg("Plan"), line: msg("Only plans. Nothing changes until you switch."), icon: ClipboardList },
];

// The mode switch in the Code composers, like Claude Code's. One setting for
// both Vibecoder and Developer.
// `compact` is still accepted from callers; the pill is one size everywhere now.
export default function BuildModePicker(_props: { compact?: boolean }) {
  const [mode, setMode] = useBuildMode();
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const active = MODES.find((entry) => entry.mode === mode) ?? MODES[0];
  const Icon = active.icon;

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (ref.current && !ref.current.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div ref={ref} className="relative shrink-0">
      <button
        type="button"
        onClick={() => setOpen((value) => !value)}
        title={t(active.line)}
        aria-haspopup="menu"
        aria-expanded={open}
        // The same quiet pill as the engine picker and the Online switch
        // beside it (Hector, 2026-09-24: the boxed button looked out of place).
        className="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--hairline)] bg-transparent px-2.5 py-1 text-[11px] text-ink-soft transition-colors duration-base hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink"
      >
        <Icon size={11} className="opacity-70" />
        <span>{t(active.label)}</span>
        <ChevronDown size={10} className="opacity-50" />
      </button>
      {open ? (
        <div
          role="menu"
          className="absolute bottom-full left-0 z-30 mb-2 w-[250px] overflow-hidden rounded-xl border border-[var(--hairline)] bg-[var(--surface-card)] py-1 shadow-lg"
        >
          {MODES.map((entry) => {
            const EntryIcon = entry.icon;
            const selected = entry.mode === mode;
            return (
              <button
                key={entry.mode}
                type="button"
                role="menuitemradio"
                aria-checked={selected}
                onClick={() => {
                  setMode(entry.mode);
                  setOpen(false);
                }}
                className={`flex w-full cursor-pointer items-start gap-2.5 border-0 px-3 py-2 text-left transition-colors ${
                  selected ? "bg-[var(--accent-tint)]" : "bg-transparent hover:bg-[var(--chip-warm)]"
                }`}
              >
                <EntryIcon size={13} className="mt-0.5 shrink-0 text-ink-soft" />
                <span className="min-w-0">
                  <span className="block text-[13px] font-medium text-ink">{t(entry.label)}</span>
                  <span className="mt-0.5 block text-[11.5px] leading-4 text-ink-soft">{t(entry.line)}</span>
                </span>
              </button>
            );
          })}
        </div>
      ) : null}
    </div>
  );
}
