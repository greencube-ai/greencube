import { useEffect, useState } from "react";
import { Bot, CalendarClock, CheckCircle2, CircleAlert, Clock3, Cpu, Edit3, ExternalLink, ListTodo, MonitorCheck, Play, Quote, RotateCcw, Square, Trash2, X } from "lucide-react";
import {
  formatAutomationSchedule,
  formatNextAutomationRun,
} from "../../workbench/automationSchedule";
import type { WorkbenchAgent, WorkbenchAutomation, WorkbenchRun } from "../../workbench/types";
import { CategoryLogo, categoryDef } from "./AutomationCategories";
import { OUTPUT_OPTIONS, OutputLogo } from "./AutomationTemplates";
import { WbButton, WbStatusDot } from "./WorkbenchUi";
import { t } from "../../i18n";

// The panel a click on an automation opens. Everything here is deliberately
// framed as a RULE that runs — a trigger, an action, a model, a history of
// past runs — never as "here is the prompt we typed for you". The prompt
// text still exists underneath (it's the only execution path GreenCube has),
// but this view never surfaces it as if the user is looking at a chat draft.

function relativeTime(timestamp: number): string {
  const delta = Date.now() - timestamp;
  if (delta < 60_000) return "just now";
  if (delta < 3_600_000) return `${Math.floor(delta / 60_000)}m ago`;
  if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)}h ago`;
  return `${Math.floor(delta / 86_400_000)}d ago`;
}

function statusStyle(status: WorkbenchRun["status"]): {
  label: string;
  icon: typeof CheckCircle2;
  className: string;
} {
  switch (status) {
    case "queued":
      return { label: "Queued", icon: ListTodo, className: "text-[var(--info)] bg-[var(--info-bg)]" };
    case "running":
      return { label: "Running", icon: Clock3, className: "text-[var(--accent-ink)] bg-[var(--accent-tint)]" };
    case "completed":
      return { label: "Succeeded", icon: CheckCircle2, className: "text-[var(--success-ink)] bg-[var(--success-bg)]" };
    case "failed":
      return { label: "Failed", icon: CircleAlert, className: "text-[var(--danger-strong)] bg-[var(--danger-bg)]" };
    case "cancelled":
      return { label: "Cancelled", icon: CircleAlert, className: "text-ink-soft bg-[var(--surface-sunken)]" };
    case "needs_attention":
      return { label: "Needs attention", icon: CircleAlert, className: "text-[var(--accent-ink)] bg-[var(--info-bg)]" };
  }
}

export default function AutomationDetail({
  automation,
  agent,
  deliveryAgent,
  runs,
  onClose,
  onEdit,
  onDelete,
  onRun,
  onCancel,
  onToggle,
  onOpenChats,
}: {
  automation: WorkbenchAutomation;
  agent: WorkbenchAgent | undefined;
  deliveryAgent: WorkbenchAgent | undefined;
  runs: WorkbenchRun[];
  onClose: () => void;
  onEdit: () => void;
  onDelete: () => void;
  onRun: () => boolean;
  onCancel: () => Promise<boolean>;
  onToggle: () => void;
  onOpenChats: () => void;
}) {
  const [busy, setBusy] = useState(false);
  const latestRun = runs[0];
  const inProgress = latestRun?.status === "queued" || latestRun?.status === "running";
  const output = OUTPUT_OPTIONS.find((option) => option.id === automation.output);

  // The parent only ever mounts this panel while it's open, so the effect's
  // own lifecycle is the listener's correct lifetime.
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onClose]);

  async function handleRun() {
    if (inProgress) {
      const cancelled = await onCancel();
      setBusy(!cancelled);
      return;
    }
    const started = onRun();
    setBusy(!started);
  }

  return (
    <div
      className="animate-wb-scrim fixed inset-0 z-[80] flex items-center justify-center bg-[rgba(24,23,21,0.38)] p-6 backdrop-blur-[2px]"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={automation.name}
        className="animate-wb-panel flex max-h-[88vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[24px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xl"
      >
        <div className="flex items-start justify-between gap-4 border-b border-[var(--divider)] px-6 py-5">
          <div className="min-w-0">
            <div className="flex items-center gap-2.5">
              <span className="flex h-[32px] w-[32px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)]"><CategoryLogo category={automation.category} size={16} /></span>
              <WbStatusDot active={automation.enabled} />
              <h2 className="truncate text-[22px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{automation.name}</h2>
            </div>
            <p className="mt-1 pl-[42px] text-[12.5px] text-ink-faint">{categoryDef(automation.category).label} · {formatAutomationSchedule(automation)}</p>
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

        <div className="no-scrollbar space-y-5 overflow-y-auto px-6 py-5">
          {/* The rule, read as a sentence — not an editable prompt box. */}
          <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] p-4">
            <div className="flex items-start gap-2.5">
              <Quote size={15} className="mt-0.5 shrink-0 text-ink-faint" />
              <div className="min-w-0">
                <div className="text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-faint">{t("What happens")}</div>
                <p className="mt-1 whitespace-pre-wrap text-[13px] leading-relaxed text-ink">
                  {automation.description.trim() || automation.prompt}
                </p>
              </div>
            </div>
          </div>

          <div className="flex items-center justify-between gap-4 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3.5">
            <div className="flex min-w-0 items-center gap-3">
              <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--info-bg)] text-[var(--info)]"><CalendarClock size={16} /></span>
              <div className="min-w-0">
                <div className="text-[10.5px] font-semibold uppercase tracking-[0.08em] text-ink-faint">{t("Next run")}</div>
                <div className="mt-0.5 truncate text-[12.5px] font-medium text-ink">{formatNextAutomationRun(automation)}</div>
              </div>
            </div>
            <span className={`shrink-0 rounded-full px-2.5 py-1 text-[10.5px] font-semibold ${automation.enabled ? "bg-[var(--success-bg)] text-[var(--success-ink)]" : "bg-[var(--surface-sunken)] text-ink-faint"}`}>{automation.enabled ? t("Active") : t("Paused")}</span>
          </div>

          {/* Who runs it and on what — the "auto selected model" reassurance. */}
          <div className="grid grid-cols-1 gap-3 min-[520px]:grid-cols-3">
            <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3.5">
              <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-faint"><Cpu size={12} /> {t("Model")}</div>
              <div className="mt-1.5 text-[12.5px] text-ink">{t("Chosen automatically")}</div>
              <div className="mt-0.5 text-[10.5px] text-ink-faint">{t("Nothing to configure — GreenCube picks the local model for this task.")}</div>
            </div>
            <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3.5">
              <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-faint"><Bot size={12} /> {t("Persona")}</div>
              <div className="mt-1.5 truncate text-[12.5px] text-ink">{agent?.name ?? t("GreenCube default")}</div>
              <div className="mt-0.5 text-[10.5px] text-ink-faint">{agent ? t("Borrows this agent's instructions and tone.") : t("No messaging agent assigned.")}</div>
            </div>
            <div className="rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3.5">
              <div className="flex items-center gap-2 text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                <OutputLogo id={automation.output} size={12} /> {t("Delivery")}
              </div>
              <div className="mt-1.5 truncate text-[12.5px] text-ink">{output?.label ?? automation.output}</div>
              <div className="mt-0.5 text-[10.5px] text-ink-faint">
                {deliveryAgent ? `Through ${deliveryAgent.name}.` : output?.hint}
              </div>
            </div>
          </div>

          {/* The PC-must-be-on warning — prominent, not a footnote. */}
          <div className="flex items-start gap-2.5 rounded-2xl border border-[var(--border)] bg-[var(--info-bg)] px-4 py-3.5 text-[12px] leading-relaxed text-ink-soft">
            <MonitorCheck size={16} className="mt-0.5 shrink-0 text-[var(--info)]" />
            <span>
              <strong className="font-semibold text-ink">{t("This PC needs to be on and GreenCube running.")}</strong> There is
              no cloud worker behind this. {automation.trigger !== "manual"
                ? t("If a scheduled time is missed, one catch-up run is queued when GreenCube reopens.")
                : t("Manual runs are queued immediately.")} You can leave this screen while it runs; because the local
              model is shared, a new chat message waits until the automation finishes.
            </span>
          </div>

          {/* History — a log of what happened, not a chat transcript. */}
          <div>
            <div className="mb-2 flex items-center justify-between">
              <span className="text-[11px] font-semibold uppercase tracking-[0.08em] text-ink-faint">{t("Activity")}</span>
              <button type="button" onClick={onOpenChats} className="flex cursor-pointer items-center gap-1 border-0 bg-transparent text-[11px] text-ink-faint hover:text-ink">
                {t("View in Chats")} <ExternalLink size={11} />
              </button>
            </div>
            {runs.length === 0 ? (
              <div className="rounded-2xl border border-dashed border-[var(--border-strong)] px-4 py-5 text-center text-[12px] text-ink-faint">
                {t("Nothing has run yet.")}
              </div>
            ) : (
              <div className="overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface-card)]">
                {runs.slice(0, 8).map((run) => {
                  const visual = statusStyle(run.status);
                  const StatusIcon = visual.icon;
                  return (
                    <div key={run.id} className="flex items-start gap-3 border-b border-[var(--divider)] px-4 py-3 last:border-0">
                      <span className={`mt-0.5 flex h-6 w-6 shrink-0 items-center justify-center rounded-lg ${visual.className}`}><StatusIcon size={12} /></span>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-2">
                          <span className="truncate text-[12px] text-ink">{run.summary}</span>
                          <span className={`shrink-0 rounded-full px-1.5 py-0.5 text-[9.5px] font-semibold ${visual.className}`}>{visual.label}</span>
                        </div>
                        {run.error && <div className="mt-1 line-clamp-2 text-[10.5px] leading-4 text-[var(--danger-strong)]">{run.error}</div>}
                        {run.cause === "catch-up" && <div className="mt-1 text-[10px] text-ink-faint">{t("Catch-up after downtime")}</div>}
                      </div>
                      <div className="flex shrink-0 items-center gap-2">
                        {(run.status === "failed" || run.status === "needs_attention") && !inProgress && (automation.enabled || automation.trigger === "once") && (
                          <button
                            type="button"
                            onClick={handleRun}
                            className="flex cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-transparent px-2 py-1 text-[10px] font-medium text-ink-soft transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
                          >
                            <RotateCcw size={10} /> {t("Retry")}
                          </button>
                        )}
                        <span className="text-[10.5px] text-ink-faint">{relativeTime(run.createdAt)}</span>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {busy && (
            <div className="rounded-2xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[11.5px] text-[var(--danger-strong)]">
              {t("Delivery has already started or the run just finished. Check Activity for its final state.")}
            </div>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-[var(--divider)] px-6 py-4">
          <div className="flex items-center gap-2">
            <WbButton variant="quiet" disabled={inProgress} onClick={onEdit}><Edit3 size={13} /> {t("Edit")}</WbButton>
            <WbButton variant="danger" disabled={inProgress} onClick={onDelete}><Trash2 size={13} /> {t("Delete")}</WbButton>
          </div>
          <div className="flex items-center gap-2">
            <WbButton variant="secondary" onClick={onToggle}>{automation.enabled ? t("Disable") : t("Enable")}</WbButton>
            <WbButton
              onClick={() => void handleRun()}
              disabled={!inProgress && !automation.enabled}
              variant={inProgress ? "danger" : undefined}
            >
              {inProgress
                ? <><Square size={12} fill="currentColor" /> {t("Stop run")}</>
                : <><Play size={13} fill="currentColor" stroke="none" /> {t("Run now")}</>}
            </WbButton>
          </div>
        </div>
      </div>
    </div>
  );
}
