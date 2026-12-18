import { t } from "../i18n";
import { useEffect } from "react";

interface ConfirmDialogProps {
  open: boolean;
  title: string;
  message: string;
  confirmLabel?: string;
  cancelLabel?: string;
  danger?: boolean;
  onConfirm: () => void;
  onCancel: () => void;
}

// Reusable confirmation modal — replaces native window.confirm() so every
// destructive action shares one styled, on-brand dialog. Escape or a click
// on the backdrop cancels.
export default function ConfirmDialog({
  open,
  title,
  message,
  confirmLabel,
  cancelLabel,
  danger = false,
  onConfirm,
  onCancel,
}: ConfirmDialogProps) {
  useEffect(() => {
    if (!open) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") onCancel();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onCancel]);

  if (!open) return null;

  return (
    <div
      className="fixed inset-0 z-[60] flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6"
      onClick={onCancel}
    >
      <div
        role="dialog"
        aria-modal="true"
        onClick={(e) => e.stopPropagation()}
        className="w-full max-w-[420px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]"
      >
        <div className="text-[18px] font-semibold text-ink">{title}</div>
        <div className="mt-2 text-[13px] leading-relaxed text-ink-soft">{message}</div>
        <div className="mt-5 flex items-center justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="px-4 py-2 bg-transparent border border-[var(--hairline)] text-ink-soft text-[13px] rounded-lg cursor-pointer hover:text-ink transition-colors"
          >
            {cancelLabel ?? t("Cancel")}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            className={`px-4 py-2 text-white text-[13px] rounded-xl border-0 cursor-pointer transition-opacity shadow-[0_1px_2px_rgba(0,0,0,0.06)] ${
              danger ? "bg-[#b33a3a] hover:bg-[#a03232]" : "bg-ink-rich hover:opacity-90"
            }`}
          >
            {confirmLabel ?? t("Confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}
