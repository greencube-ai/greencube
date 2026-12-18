import { X, type LucideIcon } from "lucide-react";
import { useEffect, useRef, type CSSProperties, type ReactNode } from "react";
import { t } from "../../i18n";

// Dealing a list out one item at a time reads as "here is what arrived".
// Past ~10 items it stops reading as anything and just delays the page, so
// the ladder flattens instead of growing with the list.
const STAGGER_CAP = 10;

export function stagger(index: number): CSSProperties {
  return { "--wb-i": Math.min(index, STAGGER_CAP) } as CSSProperties;
}

export function WbButton({
  children,
  onClick,
  variant = "primary",
  disabled,
  type = "button",
  className = "",
}: {
  children: ReactNode;
  onClick?: () => void;
  variant?: "primary" | "secondary" | "quiet" | "danger";
  disabled?: boolean;
  type?: "button" | "submit";
  className?: string;
}) {
  const styles = {
    primary:
      "bg-[var(--ink-rich)] text-white shadow-sm hover:-translate-y-0.5 hover:shadow-md active:translate-y-0 active:scale-[0.98]",
    secondary:
      "border border-[var(--border)] bg-[var(--surface-card)] text-ink hover:border-[var(--border-selected)] hover:bg-[var(--surface-warm)] active:scale-[0.98]",
    quiet: "bg-transparent text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink active:scale-[0.98]",
    danger:
      "border border-[var(--danger-border)] bg-[var(--danger-bg)] text-[var(--danger-strong)] hover:border-[var(--danger)] active:scale-[0.98]",
  };
  return (
    <button
      type={type}
      onClick={onClick}
      disabled={disabled}
      className={`inline-flex h-[36px] shrink-0 cursor-pointer items-center justify-center gap-2 whitespace-nowrap rounded-xl px-3.5 text-[13px] font-medium transition-all duration-base ease-spring disabled:cursor-not-allowed disabled:opacity-40 disabled:hover:translate-y-0 disabled:active:scale-100 ${styles[variant]} ${className}`}
    >
      {children}
    </button>
  );
}

// One page shell for every Workbench tab. Before this each view hand-rolled
// its own max-width (1440 here, 1280 there) and its own non-wrapping title
// row, so switching tabs visibly re-flowed the whole column and a narrow
// window collided the title into the action buttons. Both are structural, so
// they are fixed here once rather than per screen.
export function WbPage({
  eyebrow,
  title,
  description,
  actions,
  children,
}: {
  /** Optional. The sidebar already says where you are, so pages rarely need it. */
  eyebrow?: ReactNode;
  title: string;
  description: string;
  actions?: ReactNode;
  children: ReactNode;
}) {
  return (
    /* These pages now sit beside the app sidebar rather than under their own
       tab rail, so they use a measured, centred column like Memory and
       Artifacts instead of stretching across a maximised window. */
    <div className="animate-wb-view mx-auto w-full max-w-[1180px] px-6 py-8 min-[900px]:px-8">
      <div className="flex flex-wrap items-end justify-between gap-x-6 gap-y-4">
        <div className="min-w-0">
          {eyebrow ? (
            <div className="mb-2 flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.12em] text-[var(--accent-strong)]">
              {eyebrow}
            </div>
          ) : null}
          <h1
            className="text-[28px] text-ink"
            style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
          >
            {title}
          </h1>
          <p className="mt-1.5 max-w-[680px] text-[14px] text-ink-soft">{description}</p>
        </div>
        {actions && <div className="flex shrink-0 flex-wrap items-center gap-2">{actions}</div>}
      </div>
      {children}
    </div>
  );
}

export function WbModal({
  open,
  title,
  description,
  onClose,
  children,
  footer,
  width = "max-w-[620px]",
}: {
  open: boolean;
  title: string;
  description?: string;
  onClose: () => void;
  children: ReactNode;
  /** Pinned under the scroll area. Wizard and form actions belong here — put
   *  inside `children` they scroll away with the content, which is what hid
   *  "Continue" below the fold on a short window. */
  footer?: ReactNode;
  width?: string;
}) {
  const dialogRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const previousFocus = document.activeElement;
    const dialog = dialogRef.current;
    (dialog?.querySelector<HTMLElement>("input:not([disabled]), textarea:not([disabled]), select:not([disabled])") ?? dialog)?.focus();
    return () => {
      if (previousFocus instanceof HTMLElement && previousFocus.isConnected) previousFocus.focus();
    };
  }, [open]);

  if (!open) return null;
  return (
    <div
      className="animate-wb-scrim fixed inset-0 z-[80] flex items-center justify-center bg-[rgba(24,23,21,0.38)] p-6 backdrop-blur-[2px]"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        ref={dialogRef}
        tabIndex={-1}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        onKeyDown={(event) => {
          if (event.key === "Escape") {
            event.stopPropagation();
            onClose();
          }
          if (event.key !== "Tab") return;
          const controls = Array.from(event.currentTarget.querySelectorAll<HTMLElement>(
            'button:not([disabled]), input:not([disabled]), textarea:not([disabled]), select:not([disabled]), a[href], [tabindex="0"]',
          )).filter((control) => control.getClientRects().length > 0);
          const first = controls[0];
          const last = controls[controls.length - 1];
          if (!first) {
            event.preventDefault();
          } else if (event.shiftKey && (document.activeElement === first || document.activeElement === event.currentTarget)) {
            event.preventDefault();
            last.focus();
          } else if (!event.shiftKey && (document.activeElement === last || document.activeElement === event.currentTarget)) {
            event.preventDefault();
            first.focus();
          }
        }}
        className={`animate-wb-panel flex max-h-[88vh] w-full ${width} flex-col overflow-hidden rounded-[24px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xl`}
      >
        <div className="flex shrink-0 items-start justify-between gap-4 border-b border-[var(--divider)] px-6 py-5">
          <div className="min-w-0">
            <h2 className="text-[22px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{title}</h2>
            {description && <p className="mt-1 text-[13px] leading-5 text-ink-soft">{description}</p>}
          </div>
          <button
            type="button"
            onClick={onClose}
            aria-label={t("Close")}
            className="flex h-[32px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 bg-transparent text-ink-faint transition-all duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink active:scale-90"
          >
            <X size={16} />
          </button>
        </div>
        <div className="no-scrollbar min-h-0 flex-1 overflow-y-auto">{children}</div>
        {footer && (
          <div className="shrink-0 border-t border-[var(--divider)] bg-[var(--surface-card)] px-6 py-4">
            {footer}
          </div>
        )}
      </div>
    </div>
  );
}

export function WbToggle({ checked, onChange, label }: { checked: boolean; onChange: () => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={onChange}
      className={`relative h-[24px] w-11 shrink-0 cursor-pointer rounded-full border-0 p-0 transition-colors duration-base ease-spring ${
        checked ? "bg-[var(--accent)]" : "bg-[var(--chip-warm)]"
      }`}
    >
      <span
        className="absolute top-[3px] h-[18px] w-[18px] rounded-full bg-white shadow-sm transition-all duration-base ease-spring"
        style={{ left: checked ? "23px" : "3px" }}
      />
    </button>
  );
}

export function WbEmptyState({
  icon: Icon,
  title,
  description,
  action,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  action: ReactNode;
}) {
  return (
    <div className="animate-wb-item flex min-h-[360px] flex-col items-center justify-center rounded-[24px] border border-dashed border-[var(--border-strong)] bg-[var(--surface-card)] px-6 text-center">
      <div className="mb-4 flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--accent-tint)] text-[var(--accent-strong)]">
        <Icon size={21} strokeWidth={1.8} />
      </div>
      <h3 className="text-[17px] font-semibold text-ink">{title}</h3>
      <p className="mt-1.5 max-w-[380px] text-[13px] leading-5 text-ink-soft">{description}</p>
      <div className="mt-5">{action}</div>
    </div>
  );
}

// Shared stat tile. Overview and Automations each had their own near-identical
// version at different radii, paddings and type sizes — exactly the drift that
// makes two tabs of one product look like two products.
export function WbStat({
  icon: Icon,
  label,
  value,
  detail,
  index = 0,
}: {
  icon?: LucideIcon;
  label: string;
  value: string;
  detail?: string;
  index?: number;
}) {
  return (
    <div
      style={stagger(index)}
      className="animate-wb-item rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] p-[18px] shadow-xs transition-all duration-base ease-spring hover:border-[var(--border-strong)] hover:shadow-sm"
    >
      <div className="flex min-h-[36px] items-start justify-between gap-2">
        {Icon ? (
          <div className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)] text-ink-soft"><Icon size={16} /></div>
        ) : (
          <span />
        )}
        {detail && <span className="truncate text-[10px] text-ink-faint">{detail}</span>}
      </div>
      {/* Keyed so a changing number swaps rather than silently mutating —
          the one place a metric card genuinely needs to announce itself. */}
      <div key={value} className="animate-swap mt-4 text-[24px] font-semibold tracking-[-0.03em] text-ink">{value}</div>
      <div className="mt-0.5 text-[11px] text-ink-faint">{label}</div>
    </div>
  );
}

export function WbField({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <label className="block">
      <span className="flex items-center justify-between gap-3 text-[12px] font-medium text-ink">
        {label}
        {hint && <span className="text-right font-normal text-ink-faint">{hint}</span>}
      </span>
      <span className="mt-1.5 block">{children}</span>
    </label>
  );
}

export const wbInputClass =
  "w-full rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[13px] text-ink outline-none transition-all duration-fast placeholder:text-ink-faint focus:border-[var(--accent)] focus:shadow-[0_0_0_3px_var(--accent-tint)]";

export function WbStatusDot({ active, live = false }: { active: boolean; live?: boolean }) {
  return (
    <span className="relative flex h-2 w-2 shrink-0 items-center justify-center">
      {live && active && (
        <span className="animate-wb-breathe absolute inset-0 rounded-full bg-[var(--success)]" aria-hidden />
      )}
      <span
        className={`relative h-2 w-2 rounded-full transition-colors duration-base ${active ? "bg-[var(--success)]" : "bg-[var(--ink-faint)] opacity-45"}`}
      />
    </span>
  );
}
