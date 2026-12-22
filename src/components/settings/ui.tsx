import type { ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t } from "../../i18n";

// The small pieces every Settings page is built from (design 10, approved
// 2026-11-08): a serif title, one plain line under it, cards of rows, and the
// segmented control. One family, so the six pages read as one screen.

export function PageTitle({ children }: { children: ReactNode }) {
  return (
    <h2 className="m-0 pr-10 text-[28px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
      {children}
    </h2>
  );
}

export function Lead({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <p className={`mb-[18px] mt-1 text-[13.5px] leading-normal text-ink-soft ${className}`}>{children}</p>;
}

export function SubTitle({ children }: { children: ReactNode }) {
  return (
    <h3 className="mb-0.5 mt-[22px] text-[20px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
      {children}
    </h3>
  );
}

export function Card({ children, className = "" }: { children: ReactNode; className?: string }) {
  return (
    <div className={`mb-3 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-[18px] py-4 ${className}`}>
      {children}
    </div>
  );
}

/** One setting: what it is on the left, the control on the right. Rows that
 *  follow each other inside a card get a divider between them. */
export function Row({
  label,
  sub,
  children,
  below,
}: {
  label: ReactNode;
  sub?: ReactNode;
  children?: ReactNode;
  below?: ReactNode;
}) {
  return (
    <div className="mt-3 border-t border-[var(--divider)] pt-3 first:mt-0 first:border-t-0 first:pt-0">
      <div className="flex items-center justify-between gap-[18px]">
        <div className="min-w-0">
          <div className="text-[14px] font-semibold text-ink">{label}</div>
          {sub && <div className="mt-0.5 max-w-[440px] text-[12.5px] leading-[1.45] text-ink-soft">{sub}</div>}
        </div>
        {children && <div className="flex shrink-0 items-center gap-2">{children}</div>}
      </div>
      {below}
    </div>
  );
}

export function Seg<T extends string | boolean>({
  options,
  value,
  onChange,
  label,
  disabled = false,
}: {
  options: { value: T; label: string }[];
  value: T | null;
  onChange: (value: T) => void;
  label: string;
  disabled?: boolean;
}) {
  return (
    <span role="radiogroup" aria-label={label} className="inline-flex flex-none rounded-[10px] bg-[var(--surface-sunken)] p-[3px]">
      {options.map((option) => {
        const on = option.value === value;
        return (
          <button
            key={String(option.value)}
            type="button"
            role="radio"
            aria-checked={on}
            disabled={disabled}
            onClick={() => {
              if (!on) onChange(option.value);
            }}
            className={
              "whitespace-nowrap rounded-lg border-0 px-[11px] py-1.5 text-[12.5px] transition-colors disabled:cursor-default " +
              (on ? "bg-white text-ink shadow-[var(--shadow-sm)]" : "cursor-pointer bg-transparent text-ink-soft hover:text-ink")
            }
          >
            {option.label}
          </button>
        );
      })}
    </span>
  );
}

export function Btn({
  children,
  onClick,
  kind = "plain",
  disabled = false,
  title,
}: {
  children: ReactNode;
  onClick?: () => void;
  kind?: "plain" | "main" | "red";
  disabled?: boolean;
  title?: string;
}) {
  const look =
    kind === "main"
      ? "border-[var(--ink-rich)] bg-ink-rich text-white hover:brightness-110"
      : kind === "red"
        ? "border-[#E2B7B7] bg-[var(--surface-card)] text-[#B33A3A] hover:border-[#B33A3A]"
        : "border-[var(--border)] bg-[var(--surface-card)] text-ink hover:border-[var(--border-selected)]";
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={title}
      className={`cursor-pointer whitespace-nowrap rounded-[10px] border px-3.5 py-2 text-[13px] transition-spring disabled:cursor-default disabled:opacity-50 ${look}`}
    >
      {children}
    </button>
  );
}

export function LinkBtn({ children, onClick, disabled }: { children: ReactNode; onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      className="cursor-pointer border-0 bg-transparent p-0 text-[12.5px] text-ink-soft underline decoration-[var(--border)] underline-offset-[3px] hover:text-ink disabled:cursor-default disabled:opacity-50"
    >
      {children}
    </button>
  );
}

export function Chip({ children, ok = false }: { children: ReactNode; ok?: boolean }) {
  return (
    <span
      className={
        "mr-1 inline-flex rounded-full px-[9px] py-[3px] text-[11.5px] " +
        (ok ? "text-[var(--m-sage-deep)]" : "bg-[var(--surface-sunken)] text-ink-soft")
      }
      style={ok ? { background: "color-mix(in srgb, var(--m-sage) 22%, var(--surface-card))" } : undefined}
    >
      {children}
    </span>
  );
}

export function Fine({ children, className = "" }: { children: ReactNode; className?: string }) {
  return <div className={`text-[12px] leading-normal text-ink-faint ${className}`}>{children}</div>;
}

/** Something went wrong: what happened and what is safe, in one plain line,
 *  one way out, and the raw text only under "Details". */
export function Problem({ children, action, detail }: { children: ReactNode; action?: ReactNode; detail?: string | null }) {
  return (
    <div
      role="alert"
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

/** "4.2 GB" from a byte count. */
export function gb(bytes: number): string {
  return `${(bytes / 1e9).toFixed(1)} GB`;
}

/** The raw text of anything a command threw (Tauri rejects with a string). */
export function rawError(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (error && typeof error === "object" && "message" in error) {
    const message = (error as { message?: unknown }).message;
    if (typeof message === "string") return message;
  }
  return String(error);
}

/** Opens the mail app on our address. Falls back to the clipboard and says
 *  so, because a machine with no mail app makes the mailto: fail silently. */
export async function emailUs(subject: string): Promise<string | null> {
  try {
    await invoke("open_external_url", {
      url: `mailto:support@greencube.app?subject=${encodeURIComponent(subject)}`,
    });
    return null;
  } catch {
    try {
      await navigator.clipboard.writeText("support@greencube.app");
      return t("No mail app opened, so the address is on your clipboard.");
    } catch {
      return t("Couldn't open your mail app. Email support@greencube.app directly.");
    }
  }
}
