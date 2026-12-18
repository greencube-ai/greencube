import type { ReactNode } from "react";
import { DECK_THEMES } from "../lib/deckThemes";
import { t } from "../i18n";

// One place to change how any card looks, the same on every kind: a panel
// beside the card with big previews, the card itself changing as a choice is
// pointed at, and one click to keep it (Hector, 2026-10-27: "super simple and
// easy to choose", a side panel like Canva).

export interface LookOption {
  id: string;
  name: string;
  preview: ReactNode;
}

export function StyleButton({ open, onClick }: { open: boolean; onClick: () => void }) {
  return (
    <button
      type="button"
      onClick={onClick}
      aria-expanded={open}
      className={`flex items-center gap-1.5 rounded-full border px-3 py-1 text-[12px] font-medium transition-colors ${
        open ? "border-ink bg-ink text-[var(--surface-card)]" : "border-[var(--border-strong)] text-ink hover:bg-[var(--surface-sunken)]"
      }`}
    >
      <svg aria-hidden="true" width="13" height="13" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round">
        <path d="M12 3a9 9 0 1 0 0 18c1.1 0 1.8-.9 1.8-1.9 0-.5-.2-.9-.5-1.3-.3-.3-.5-.8-.5-1.3 0-1 .8-1.8 1.8-1.8H17a4 4 0 0 0 4-4c0-4.2-4-7.7-9-7.7Z" />
        <circle cx="7.5" cy="11.5" r="1" />
        <circle cx="10.5" cy="7.5" r="1" />
        <circle cx="15" cy="7.5" r="1" />
      </svg>
      {t("Style")}
    </button>
  );
}

export default function StylePanel({
  looks,
  lookId,
  themeId,
  onLook,
  onTheme,
  onTryLook,
  onTryTheme,
  onStopTrying,
  onClose,
}: {
  looks?: LookOption[];
  lookId?: string;
  themeId: string;
  onLook?: (id: string) => void;
  onTheme: (id: string) => void;
  onTryLook?: (id: string) => void;
  onTryTheme: (id: string) => void;
  onStopTrying: () => void;
  onClose: () => void;
}) {
  const heading = "px-1 text-[11px] font-semibold uppercase tracking-[0.14em] text-ink-soft";
  return (
    <aside
      onMouseLeave={onStopTrying}
      className="flex max-h-[70vh] w-[248px] shrink-0 flex-col border-l border-[var(--divider)] bg-[var(--surface-sunken)]"
    >
      <div className="flex items-center justify-between px-4 pb-2 pt-3">
        <div className="text-[13px] font-semibold text-ink">{t("Style")}</div>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("Close")}
          className="flex h-6 w-6 items-center justify-center rounded-full text-ink-soft hover:bg-[var(--surface-card)] hover:text-ink"
        >
          ×
        </button>
      </div>
      <div className="flex-1 overflow-y-auto px-3 pb-4">
        <div className={heading}>{t("Colours")}</div>
        <div className="mt-2 grid grid-cols-2 gap-2" role="radiogroup" aria-label={t("Colours")}>
          {DECK_THEMES.map((option) => {
            const active = option.id === themeId;
            return (
              <button
                key={option.id}
                type="button"
                role="radio"
                aria-checked={active}
                onClick={() => onTheme(option.id)}
                onMouseEnter={() => onTryTheme(option.id)}
                onFocus={() => onTryTheme(option.id)}
                className={`overflow-hidden rounded-lg border text-left transition-transform duration-base ease-spring hover:-translate-y-0.5 ${
                  active ? "border-ink ring-2 ring-ink" : "border-[var(--divider)]"
                }`}
              >
                <div className="flex h-9" aria-hidden="true">
                  <div className="flex-1" style={{ background: `#${option.background}` }} />
                  <div className="w-1/3" style={{ background: `#${option.coverBackground}` }} />
                  <div className="w-2" style={{ background: `#${option.accent}` }} />
                </div>
                <div className={`bg-[var(--surface-card)] px-2 py-1 text-[11.5px] ${active ? "font-semibold text-ink" : "text-ink-soft"}`}>{t(option.name)}</div>
              </button>
            );
          })}
        </div>
        {looks && looks.length > 0 && (
          <>
            <div className={`${heading} mt-4`}>{t("Look")}</div>
            <div className="mt-2 grid grid-cols-1 gap-2.5">
              {looks.map((look) => {
                const active = look.id === lookId;
                return (
                  <button
                    key={look.id}
                    type="button"
                    aria-pressed={active}
                    onClick={() => onLook?.(look.id)}
                    onMouseEnter={() => onTryLook?.(look.id)}
                    onFocus={() => onTryLook?.(look.id)}
                    className="group text-left"
                  >
                    <div
                      className={`overflow-hidden rounded-lg border transition-transform duration-base ease-spring group-hover:-translate-y-0.5 ${
                        active ? "border-ink ring-2 ring-ink" : "border-[var(--divider)]"
                      }`}
                    >
                      {look.preview}
                    </div>
                    <div className={`mt-1 px-0.5 text-[11.5px] ${active ? "font-semibold text-ink" : "text-ink-soft"}`}>{t(look.name)}</div>
                  </button>
                );
              })}
            </div>
          </>
        )}
      </div>
    </aside>
  );
}
