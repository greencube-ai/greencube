import { useEffect, useRef, useState } from "react";
import { LoaderCircle, Minimize2 } from "lucide-react";
import { t } from "../i18n";

export interface ConversationContextStatus {
  used_tokens: number;
  context_window: number;
  fill_percent: number;
  auto_compact_threshold_percent: number | null;
  total_messages: number;
  active_messages: number;
  compacted_messages: number;
  has_summary: boolean;
  can_compact: boolean;
  summary_preview: string | null;
}

interface ContextMeterProps {
  status: ConversationContextStatus | null;
  fallbackContextSize?: number;
  draftTokens?: number;
  compacting?: boolean;
  disabled?: boolean;
  compactError?: string | null;
  onCompact?: () => void;
}

export function formatTokenCount(tokens: number): string {
  if (!Number.isFinite(tokens) || tokens <= 0) return "0";
  if (tokens >= 100_000) return `${Math.round(tokens / 1_000)}K`;
  if (tokens >= 10_000) {
    const k = tokens / 1_000;
    return Number.isInteger(k) ? `${k}K` : `${k.toFixed(1).replace(/\.0$/, "")}K`;
  }
  if (tokens >= 1_000) {
    return `${(tokens / 1_000).toFixed(1).replace(/\.0$/, "")}K`;
  }
  return tokens.toLocaleString();
}

export function formatWindowSize(windowTokens: number): string {
  if (!Number.isFinite(windowTokens) || windowTokens <= 0) return "—";
  // Standard power-of-two context sizes (4096 -> 4K, 8192 -> 8K, 32768 -> 32K, 65536 -> 64K, 131072 -> 128K)
  if (windowTokens % 1024 === 0 && windowTokens >= 4096) {
    return `${windowTokens / 1024}K`;
  }
  return formatTokenCount(windowTokens);
}

/**
 * Always-visible live context-window meter in the composer bar.
 * Reflects THIS machine's flexible RAM/VRAM window, auto-compaction threshold (80%),
 * and offers an optional one-click manual Compact action inside its popover.
 */
export function ContextMeter({
  status,
  fallbackContextSize = 0,
  draftTokens = 0,
  compacting = false,
  disabled = false,
  compactError = null,
  onCompact,
}: ContextMeterProps) {
  const [open, setOpen] = useState(false);
  const rootRef = useRef<HTMLSpanElement>(null);

  useEffect(() => {
    if (!open) return;
    const onPointerDown = (event: MouseEvent) => {
      if (rootRef.current && !rootRef.current.contains(event.target as Node)) {
        setOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [open]);

  const contextWindow = status?.context_window || fallbackContextSize;
  if (contextWindow <= 0) return null;

  const baseUsed = status?.used_tokens ?? 0;
  const usedTokens = baseUsed + Math.max(0, draftTokens);
  const fillPercent = Math.min(100, Math.round((usedTokens / contextWindow) * 100));
  const autoThreshold = status?.auto_compact_threshold_percent ?? null;
  const highThreshold = autoThreshold ?? 80;
  const canCompact = Boolean(status?.can_compact && onCompact && !disabled && !compacting);

  // Ring geometry (16x16 SVG, r=6, circumference ≈ 37.7)
  const radius = 5.5;
  const circumference = 2 * Math.PI * radius;
  const clampedFill = Math.max(0, Math.min(100, fillPercent));
  const dashOffset = circumference * (1 - clampedFill / 100);

  const isHigh = fillPercent >= highThreshold;
  const isWarm = !isHigh && fillPercent >= 65;

  const ringStroke = isHigh
    ? "var(--accent-strong)"
    : isWarm
      ? "#D97706"
      : "var(--accent)";

  const pillTone = isHigh
    ? "border-[color-mix(in_srgb,var(--accent-strong)_38%,var(--hairline))] text-[var(--accent-strong)] bg-[color-mix(in_srgb,var(--accent-strong)_8%,transparent)]"
    : isWarm
      ? "border-[color-mix(in_srgb,#D97706_38%,var(--hairline))] text-[#B45309] dark:text-[#F59E0B] bg-[color-mix(in_srgb,#D97706_8%,transparent)]"
      : "border-[var(--hairline)] text-ink-soft bg-transparent hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink";

  const tooltip =
    autoThreshold !== null
      ? t("Context window: {pct}% ({used} / {limit} tokens) · Auto-compacts at {threshold}%", {
          pct: fillPercent,
          used: formatTokenCount(usedTokens),
          limit: formatWindowSize(contextWindow),
          threshold: autoThreshold,
        })
      : `${t("Context window")}: ${fillPercent}% (${t("{used} / {limit} tokens", {
          used: formatTokenCount(usedTokens),
          limit: formatWindowSize(contextWindow),
        })})`;

  return (
    <span ref={rootRef} className="relative flex shrink-0 items-center">
      <button
        type="button"
        onClick={() => setOpen((prev) => !prev)}
        title={tooltip}
        aria-label={tooltip}
        aria-expanded={open}
        className={`flex h-[30px] shrink-0 cursor-pointer items-center gap-1.5 rounded-full border px-2 text-[11.5px] font-medium tabular-nums transition-all duration-base ${pillTone}`}
      >
        {compacting ? (
          <LoaderCircle size={13} strokeWidth={2.2} className="animate-spin text-[var(--accent-strong)]" />
        ) : (
          <svg
            width="14"
            height="14"
            viewBox="0 0 14 14"
            className="-rotate-90 shrink-0"
            aria-hidden="true"
          >
            <circle
              cx="7"
              cy="7"
              r={radius}
              fill="none"
              stroke="var(--hairline)"
              strokeWidth="1.8"
            />
            <circle
              cx="7"
              cy="7"
              r={radius}
              fill="none"
              stroke={ringStroke}
              strokeWidth="1.8"
              strokeLinecap="round"
              strokeDasharray={circumference}
              strokeDashoffset={dashOffset}
              className="transition-[stroke-dashoffset] duration-300"
            />
          </svg>
        )}
        <span>{compacting ? t("Compacting…") : `${fillPercent}%`}</span>
      </button>

      {open && (
        <div
          role="dialog"
          aria-label={t("Context window")}
          className="absolute bottom-[calc(100%+10px)] right-0 z-30 w-[290px] rounded-xl border border-[var(--hairline)] bg-[var(--surface-card)] p-3.5 text-left shadow-[var(--shadow-md)]"
        >
          <div className="flex items-center justify-between gap-2">
            <span className="text-[12.5px] font-semibold text-ink">
              {t("Context window")}
            </span>
            <span className="rounded-full bg-[var(--surface-sunken)] px-2 py-0.5 text-[10.5px] font-medium text-ink-soft tabular-nums">
              {formatWindowSize(contextWindow)} {t("on this PC")}
            </span>
          </div>

          <div className="mt-2.5 h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-sunken)]">
            <div
              className="h-full rounded-full transition-all duration-300"
              style={{
                width: `${Math.max(clampedFill, usedTokens > 0 ? 3 : 0)}%`,
                backgroundColor: ringStroke,
              }}
            />
          </div>

          <div className="mt-1.5 flex items-center justify-between text-[11.5px] text-ink-soft tabular-nums">
            <span>
              {t("{used} / {limit} tokens", {
                used: formatTokenCount(usedTokens),
                limit: formatWindowSize(contextWindow),
              })}
            </span>
            <span className="font-medium text-ink">{fillPercent}%</span>
          </div>

          {autoThreshold !== null && (
            <p className="mt-2 text-[11px] leading-relaxed text-ink-faint">
              {t(
                "Adjusts automatically to free RAM on this PC. At {threshold}%, older messages compact automatically so I keep remembering this chat.",
                { threshold: autoThreshold }
              )}
            </p>
          )}

          {status?.has_summary && (
            <div className="mt-2.5 rounded-lg border border-[var(--hairline)] bg-[var(--surface-sunken)] px-2.5 py-2">
              <div className="text-[11px] font-medium text-ink-soft">
                {t("Earlier {count} messages compacted into memory", {
                  count: status.compacted_messages,
                })}
              </div>
              {status.summary_preview && (
                <p className="mt-1 line-clamp-2 text-[10.5px] leading-snug text-ink-faint">
                  {status.summary_preview}
                </p>
              )}
            </div>
          )}

          {compactError && (
            <div className="mt-2 text-[11px] leading-snug text-[var(--danger)]">
              {compactError}
            </div>
          )}

          <div className="mt-3 flex items-center justify-between gap-2">
            <button
              type="button"
              disabled={!canCompact}
              onClick={() => {
                if (!canCompact) return;
                onCompact?.();
              }}
              className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface-sunken)] px-3 py-1.5 text-[12px] font-medium text-ink transition-colors hover:border-[var(--accent)] hover:text-[var(--accent-strong)] disabled:cursor-default disabled:opacity-45"
            >
              {compacting ? (
                <>
                  <LoaderCircle size={13} strokeWidth={2} className="animate-spin" />
                  <span>{t("Compacting earlier messages…")}</span>
                </>
              ) : (
                <>
                  <Minimize2 size={13} strokeWidth={2} />
                  <span>{t("Compact chat now")}</span>
                </>
              )}
            </button>
          </div>
          {!status?.can_compact && !compacting && (
            <p className="mt-1.5 text-center text-[10.5px] text-ink-faint">
              {t("Available after a few turns in this chat.")}
            </p>
          )}
        </div>
      )}
    </span>
  );
}
