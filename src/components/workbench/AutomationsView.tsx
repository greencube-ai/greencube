import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useConnectApps } from "../ConnectApps";
import {
  Bot,
  CalendarClock,
  CheckCircle2,
  CircleAlert,
  Clock3,
  Cpu,
  Edit3,
  MonitorCheck,
  Pencil,
  Play,
  Plus,
  Square,
  Trash2,
  Workflow,
  Zap,
} from "lucide-react";
import {
  formatAutomationSchedule,
  formatNextAutomationRun,
  nextAutomationRunAt,
} from "../../workbench/automationSchedule";
import type { AutomationCategory, AutomationDraft, AutomationOutput, AutomationTrigger, WorkbenchAgent, WorkbenchAutomation, WorkbenchRun } from "../../workbench/types";
import ConfirmDialog from "../ConfirmDialog";
import AutomationDetail from "./AutomationDetail";
import { CategoryLogo, CategoryPickerModal, categoryDef, type AutomationCategoryDef } from "./AutomationCategories";
import { OUTPUT_OPTIONS, OutputLogo, TASKS_BY_CATEGORY, TaskPickerModal, OutputPickerModal, assembleAutomationPrompt, type AutomationTaskTemplate, type AutomationOutputOption } from "./AutomationTemplates";
import {
  WbButton,
  WbEmptyState,
  WbField,
  WbModal,
  WbPage,
  WbStat,
  WbStatusDot,
  WbToggle,
  stagger,
  wbInputClass,
} from "./WorkbenchUi";
import { t } from "../../i18n";

// What the 3-step wizard (category -> task -> output) hands to the editor:
// a pre-assembled name/prompt/category, still fully editable from here on.
interface AutomationSeed {
  category: AutomationCategory;
  name: string;
  prompt: string;
  output: AutomationOutput;
}

const EMPTY_AUTOMATION: AutomationDraft = {
  name: "",
  description: "",
  category: "custom",
  agentId: null,
  output: "chat",
  deliveryAgentId: null,
  prompt: "",
  trigger: "manual",
  schedule: "09:00",
  enabled: true,
};

const WEEKDAYS = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];

function defaultOneTimeSchedule(): string {
  const value = new Date();
  value.setDate(value.getDate() + 1);
  value.setHours(9, 0, 0, 0);
  const local = new Date(value.getTime() - value.getTimezoneOffset() * 60_000);
  return local.toISOString().slice(0, 16);
}

function runStatusLabel(run: WorkbenchRun | undefined): string {
  if (!run) return "Never run";
  switch (run.status) {
    case "queued":
      return "Queued";
    case "running":
      return "Running";
    case "completed":
      return "Succeeded";
    case "failed":
      return "Failed";
    case "cancelled":
      return "Cancelled";
    case "needs_attention":
      return "Needs attention";
  }
}

function runStatusClass(run: WorkbenchRun | undefined): string {
  if (!run) return "bg-[var(--surface-sunken)] text-ink-faint";
  if (run.status === "completed") return "bg-[var(--success-bg)] text-[var(--success-ink)]";
  if (run.status === "failed") return "bg-[var(--danger-bg)] text-[var(--danger-strong)]";
  if (run.status === "needs_attention") return "bg-[var(--info-bg)] text-[var(--accent-ink)]";
  if (run.status === "running") return "bg-[var(--accent-tint)] text-[var(--accent-ink)]";
  if (run.status === "queued") return "bg-[var(--info-bg)] text-[var(--info)]";
  return "bg-[var(--surface-sunken)] text-ink-soft";
}

/** Opens another part of the app from inside Automations without threading
 *  callbacks through the Workbench. App listens for both. */
function openAppSection(section: "agents") {
  window.dispatchEvent(new CustomEvent("gc-navigate", { detail: section }));
}
function openConnectedApps() {
  window.dispatchEvent(new CustomEvent("gc-open-settings", { detail: "apps" }));
}

const CONNECT_APP_FOR_OUTPUT: Partial<Record<AutomationOutput, string>> = {
  email: "google-workspace",
  notion: "notion",
};

function AutomationEditor({
  open,
  automation,
  agents,
  seed,
  onClose,
  onSave,
}: {
  open: boolean;
  automation: WorkbenchAutomation | null;
  agents: WorkbenchAgent[];
  seed: AutomationSeed | null;
  onClose: () => void;
  onSave: (draft: AutomationDraft) => void;
}) {
  const [draft, setDraft] = useState<AutomationDraft>(EMPTY_AUTOMATION);
  const [categoryPickerOpen, setCategoryPickerOpen] = useState(false);
  // Email and Notion need a connected account. Checked when the destination is
  // picked, not only when the automation first runs and fails.
  const connectApps = useConnectApps();
  const [deliveryProblem, setDeliveryProblem] = useState<string | null>(null);
  const [readinessCheck, setReadinessCheck] = useState(0);
  const initializedEditor = useRef<string | null>(null);

  useEffect(() => {
    if (!open) {
      initializedEditor.current = null;
      return;
    }
    const editorId = automation?.id ?? "new";
    if (initializedEditor.current === editorId) return;
    initializedEditor.current = editorId;
    setCategoryPickerOpen(false);
    setDraft(
      automation
        ? {
            name: automation.name,
            description: automation.description,
            category: automation.category,
            agentId: automation.agentId,
            output: automation.output,
            deliveryAgentId: automation.deliveryAgentId,
            prompt: automation.prompt,
            trigger: automation.trigger,
            schedule: automation.schedule,
            enabled: automation.enabled,
          }
        : {
            ...EMPTY_AUTOMATION,
            category: seed?.category ?? "custom",
            name: seed?.name ?? "",
            prompt: seed?.prompt ?? "",
            output: seed?.output ?? "chat",
            deliveryAgentId:
              seed?.output === "telegram" || seed?.output === "whatsapp"
                ? agents.find((agent) =>
                    agent.enabled
                    && agent.mode === "messaging"
                    && agent.channel === seed.output
                    && (seed.output !== "whatsapp" || agent.whatsappMethod === "qr"),
                  )?.id ?? null
                : null,
            agentId: agents.find((agent) => agent.enabled && agent.mode === "messaging")?.id ?? null,
          },
    );
  }, [automation, seed, agents, open]);

  useEffect(() => {
    if (!open || (draft.output !== "email" && draft.output !== "notion")) {
      setDeliveryProblem(null);
      return;
    }
    let cancelled = false;
    invoke<{ ready: boolean; message: string }>("check_automation_readiness", {
      request: { category: draft.category, prompt: draft.prompt, output: draft.output, deliveryAgentId: null },
    })
      .then((readiness) => {
        if (!cancelled) setDeliveryProblem(readiness.ready ? null : readiness.message);
      })
      .catch(() => {
        if (!cancelled) setDeliveryProblem(null);
      });
    return () => {
      cancelled = true;
    };
    // The prompt is read when the check runs; re-checking on every keystroke
    // would hit the backend for nothing.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, draft.output, connectApps.apps, readinessCheck]);

  const connectTarget = connectApps.apps.find((app) => app.id === CONNECT_APP_FOR_OUTPUT[draft.output]) ?? null;
  const messagingAgentsForOutput = agents.filter((agent) =>
    agent.mode === "messaging"
    && agent.channel === draft.output
    && (draft.output !== "whatsapp" || agent.whatsappMethod === "qr"),
  );

  const scheduleValid =
    draft.trigger === "manual"
    || (draft.trigger === "once"
      ? Number.isFinite(new Date(draft.schedule).getTime())
        && (
          automation === null || automation.trigger !== "once" || automation.schedule !== draft.schedule
            ? new Date(draft.schedule).getTime() > Date.now()
            : new Date(draft.schedule).getTime() >= automation.createdAt
        )
      : draft.trigger === "interval"
        ? Number(draft.schedule) >= 5 && Number(draft.schedule) <= 10_080
        : draft.schedule.trim().length > 0);
  const deliveryTargetValid =
    draft.output !== "telegram" && draft.output !== "whatsapp"
      ? true
      : agents.some((agent) =>
          agent.id === draft.deliveryAgentId
          && agent.enabled
          && agent.mode === "messaging"
          && agent.channel === draft.output
          && (draft.output !== "whatsapp" || agent.whatsappMethod === "qr"),
        );
  const valid =
    draft.name.trim().length > 0
    && draft.prompt.trim().length > 0
    && scheduleValid
    && deliveryTargetValid;
  const [weeklyDay, weeklyTime] = draft.trigger === "weekly"
    ? [draft.schedule.split("|")[0] || "Monday", draft.schedule.split("|")[1] || "09:00"]
    : ["Monday", "09:00"];
  const schedulePreview = useMemo(() => {
    if (draft.trigger === "manual" || !draft.enabled) return null;
    const timestamp = Date.now();
    return nextAutomationRunAt({
      ...draft,
      id: automation?.id ?? "preview",
      createdAt: automation?.createdAt ?? timestamp,
      updatedAt: timestamp,
      lastRunAt: automation?.lastRunAt ?? null,
      scheduleCursorAt: automation?.scheduleCursorAt ?? null,
      runCount: automation?.runCount ?? 0,
    }, timestamp);
  }, [automation, draft]);

  return (
    <WbModal
      open={open}
      title={automation ? t("Edit automation") : t("Create an automation")}
      description={t("Describe the rule — when it should run and what should happen. GreenCube handles the model for you.")}
      onClose={onClose}
      footer={
        <div className="flex justify-end gap-2">
          <WbButton variant="quiet" onClick={onClose}>{t("Cancel")}</WbButton>
          <WbButton
            type="button"
            disabled={!valid}
            onClick={() => {
              if (valid) onSave({ ...draft, name: draft.name.trim(), description: draft.description.trim() });
            }}
          >
            {automation ? t("Save changes") : t("Create automation")}
          </WbButton>
        </div>
      }
    >
      {/* Still a form so Enter in a text field submits; the pinned footer
          button calls onSave directly rather than reaching across the
          modal's scroll boundary with a form= attribute. */}
      <form
        className="space-y-5 px-6 py-5"
        onSubmit={(event) => {
          event.preventDefault();
          if (valid) onSave({ ...draft, name: draft.name.trim(), description: draft.description.trim() });
        }}
      >
        <div className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3.5 py-2.5">
          <div className="flex items-center gap-2.5">
            <div className="flex h-[32px] w-[32px] items-center justify-center rounded-lg bg-[var(--surface-sunken)]">
              <CategoryLogo category={draft.category} size={16} />
            </div>
            <span className="text-[12.5px] font-medium text-ink">{categoryDef(draft.category).label}</span>
          </div>
          <button
            type="button"
            onClick={() => setCategoryPickerOpen(true)}
            className="flex cursor-pointer items-center gap-1.5 rounded-lg border-0 bg-transparent px-2 py-1 text-[11.5px] text-ink-faint hover:text-ink"
          >
            <Pencil size={11} /> {t("Change")}
          </button>
        </div>

        <WbField label={t("Name")}>
          <input
            autoFocus
            value={draft.name}
            onChange={(event) => setDraft((current) => ({ ...current, name: event.target.value }))}
            placeholder={t("e.g. Summarize new email")}
            className={wbInputClass}
          />
        </WbField>

        <WbField label={t("What should happen")} hint={t("Required")}>
          <textarea
            value={draft.prompt}
            onChange={(event) => setDraft((current) => ({ ...current, prompt: event.target.value }))}
            placeholder={t("e.g. \"When a new email arrives in Gmail, summarize it and send me the key points.\"")}
            rows={5}
            className={`${wbInputClass} resize-y leading-5`}
          />
        </WbField>

        <WbField label={t("Short summary")} hint={t("Optional — shown instead of the full text on the dashboard")}>
          <input
            value={draft.description}
            onChange={(event) =>
              setDraft((current) => ({ ...current, description: event.target.value }))
            }
            placeholder={t("e.g. Summarizes new email and replies with the highlights")}
            className={wbInputClass}
          />
        </WbField>

        <WbField label={t("Deliver the result")}>
          <div className="grid grid-cols-2 gap-2 min-[620px]:grid-cols-3">
            {OUTPUT_OPTIONS.map((output) => (
              <button
                key={output.id}
                type="button"
                onClick={() =>
                  setDraft((current) => {
                    const deliveryAgentId =
                      output.id === "telegram" || output.id === "whatsapp"
                        ? agents.find((agent) =>
                            agent.enabled
                            && agent.mode === "messaging"
                            && agent.channel === output.id
                            && (output.id !== "whatsapp" || agent.whatsappMethod === "qr"),
                          )?.id ?? null
                        : null;
                    return { ...current, output: output.id, deliveryAgentId };
                  })
                }
                className={`flex cursor-pointer items-center gap-2 rounded-xl border px-3 py-2.5 text-left text-[11px] transition-all ${
                  draft.output === output.id
                    ? "border-[var(--accent)] bg-[var(--accent-tint)] text-[var(--accent-ink)]"
                    : "border-[var(--border)] bg-[var(--surface-warm)] text-ink-soft hover:border-[var(--border-selected)]"
                }`}
              >
                <OutputLogo id={output.id} size={14} />
                <span className="truncate">{output.label}</span>
              </button>
            ))}
          </div>
        </WbField>

        {(draft.output === "telegram" || draft.output === "whatsapp") && (
          <WbField
            label={`${draft.output === "telegram" ? "Telegram" : "WhatsApp"} destination`}
            hint={t("Required — GreenCube performs delivery after a successful run")}
          >
            {messagingAgentsForOutput.length === 0 ? (
              <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[11px] leading-4 text-ink-soft">
                {draft.output === "telegram" ? "Telegram" : "WhatsApp"} isn't set up yet. It takes a couple of minutes, then come back here to pick it.
                <div className="mt-2">
                  <WbButton
                    variant="secondary"
                    onClick={() => {
                      onClose();
                      openAppSection("agents");
                    }}
                  >
                    Set up {draft.output === "telegram" ? "Telegram" : "WhatsApp"}
                  </WbButton>
                </div>
              </div>
            ) : (
            <div>
              <select
                value={draft.deliveryAgentId ?? ""}
                onChange={(event) =>
                  setDraft((current) => ({
                    ...current,
                    deliveryAgentId: event.target.value || null,
                  }))
                }
                className={wbInputClass}
              >
                <option value="">Choose an active {draft.output} agent</option>
                {agents
                  .filter((agent) =>
                    agent.mode === "messaging"
                    && agent.channel === draft.output
                    && (draft.output !== "whatsapp" || agent.whatsappMethod === "qr"),
                  )
                  .map((agent) => (
                    <option key={agent.id} value={agent.id}>
                      {agent.name}{agent.enabled ? "" : t(" (off)")}
                    </option>
                  ))}
              </select>
              {!deliveryTargetValid && (
                <div className="mt-1.5 text-[10.5px] text-[var(--danger-strong)]">
                  {t("Turn on and choose a compatible messaging agent before saving.")}
                </div>
              )}
            </div>
            )}
          </WbField>
        )}

        {deliveryProblem && (
          <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[11px] leading-4 text-ink-soft">
            {deliveryProblem}
            <div className="mt-2 flex flex-wrap items-center gap-2">
              {connectTarget && connectTarget.status !== "ready" && !connectTarget.remembered_on_device ? (
                <WbButton
                  variant="secondary"
                  onClick={() => void connectApps.connect(connectTarget)}
                  disabled={connectApps.busyId !== null}
                >
                  {connectApps.busyId === connectTarget.id ? t("Opening…") : `Connect ${connectTarget.title}`}
                </WbButton>
              ) : null}
              <WbButton
                variant="quiet"
                onClick={() => {
                  onClose();
                  openConnectedApps();
                }}
              >
                {t("Connected apps")}
              </WbButton>
              <button
                type="button"
                onClick={() => {
                  void connectApps.refresh();
                  setReadinessCheck((count) => count + 1);
                }}
                className="cursor-pointer border-0 bg-transparent p-0 text-[11px] text-ink-soft underline hover:text-ink"
              >
                {t("Check again")}
              </button>
            </div>
            {connectApps.statusText ? <div className="mt-1.5">{connectApps.statusText}</div> : null}
            {connectApps.error ? <div className="mt-1.5 text-[var(--danger-strong)]">{connectApps.error}</div> : null}
          </div>
        )}

        {draft.output !== "chat" && (
          <div className="flex items-start gap-2 rounded-xl bg-[var(--info-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--info)]">
            <MonitorCheck size={13} className="mt-0.5 shrink-0" />
            {t("Saving this destination authorizes GreenCube to deliver each successful result there automatically. Any other external action inside the workflow still requires separate confirmation.")}
          </div>
        )}

        <div className="flex items-start gap-2.5 rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3.5 py-3 text-[11.5px] leading-relaxed text-ink-soft">
          <Cpu size={14} className="mt-0.5 shrink-0 text-ink-faint" />
          <span><strong className="font-medium text-ink">{t("Model: chosen automatically.")}</strong> There's nothing to pick here — GreenCube runs this on its local model, same as everywhere else.</span>
        </div>

        <WbField label={t("Runner persona")} hint={t("Optional — uses this agent's instructions while generating")}>
          <select
            value={draft.agentId ?? ""}
            onChange={(event) =>
              setDraft((current) => ({ ...current, agentId: event.target.value || null }))
            }
            className={wbInputClass}
          >
            <option value="">{t("None — runs as GreenCube itself")}</option>
            {agents.filter((agent) => agent.mode === "messaging").map((agent) => (
              <option key={agent.id} value={agent.id}>{agent.name}{agent.enabled ? "" : t(" (disabled)")}</option>
            ))}
          </select>
        </WbField>

        <div>
          <div className="mb-2 text-[12px] font-medium text-ink">{t("Trigger")}</div>
          <div className="grid grid-cols-2 gap-2 min-[620px]:grid-cols-5">
            {([
              ["manual", "Manual", Play],
              ["once", "Once", CalendarClock],
              ["daily", "Daily", Clock3],
              ["weekly", "Weekly", CalendarClock],
              ["interval", "Interval", Zap],
            ] as Array<[AutomationTrigger, string, typeof Play]>).map(([id, label, Icon]) => (
              <button
                key={id}
                type="button"
                onClick={() =>
                  setDraft((current) => ({
                    ...current,
                    trigger: id,
                    schedule:
                      id === "once"
                        ? defaultOneTimeSchedule()
                        : id === "weekly"
                          ? "Monday|09:00"
                          : id === "interval"
                            ? "60"
                            : "09:00",
                  }))
                }
                className={`flex cursor-pointer items-center justify-center gap-2 rounded-xl border px-3 py-2.5 text-[12px] transition-all ${
                  draft.trigger === id
                    ? "border-[var(--accent)] bg-[var(--accent-tint)] text-[var(--accent-ink)]"
                    : "border-[var(--border)] bg-[var(--surface-warm)] text-ink-soft hover:border-[var(--border-selected)]"
                }`}
              >
                <Icon size={14} /> {label}
              </button>
            ))}
          </div>
        </div>

        {draft.trigger === "once" && (
          <WbField label={t("Run once")}>
            <div>
              <input type="datetime-local" value={draft.schedule} onChange={(event) => setDraft((current) => ({ ...current, schedule: event.target.value }))} className={wbInputClass} />
              {!scheduleValid && <div className="mt-1.5 text-[10.5px] text-[var(--danger-strong)]">{automation ? t("Choose a date after this automation was created.") : t("Choose a future date and time.")}</div>}
            </div>
          </WbField>
        )}
        {draft.trigger === "daily" && (
          <WbField label={t("Run every day at")}>
            <input type="time" value={draft.schedule} onChange={(event) => setDraft((current) => ({ ...current, schedule: event.target.value }))} className={wbInputClass} />
          </WbField>
        )}
        {draft.trigger === "weekly" && (
          <div className="grid grid-cols-2 gap-4">
            <WbField label={t("Day")}>
              <select value={weeklyDay} onChange={(event) => setDraft((current) => ({ ...current, schedule: `${event.target.value}|${weeklyTime}` }))} className={wbInputClass}>
                {WEEKDAYS.map((day) => <option key={day}>{day}</option>)}
              </select>
            </WbField>
            <WbField label={t("Time")}>
              <input type="time" value={weeklyTime} onChange={(event) => setDraft((current) => ({ ...current, schedule: `${weeklyDay}|${event.target.value}` }))} className={wbInputClass} />
            </WbField>
          </div>
        )}
        {draft.trigger === "interval" && (
          <WbField label={t("Run every")} hint={t("Minutes while GreenCube is open")}>
            <div className="relative">
              <input type="number" min="5" max="10080" value={draft.schedule} onChange={(event) => setDraft((current) => ({ ...current, schedule: event.target.value }))} className={`${wbInputClass} pr-20`} />
              <span className="pointer-events-none absolute right-3 top-1/2 -translate-y-1/2 text-[12px] text-ink-faint">{t("minutes")}</span>
            </div>
          </WbField>
        )}

        {schedulePreview !== null && (
          <div className="flex items-center gap-2 rounded-xl bg-[var(--info-bg)] px-3.5 py-2.5 text-[11.5px] text-ink-soft">
            <CalendarClock size={13} className="shrink-0 text-[var(--info)]" />
            Next run: <strong className="font-medium text-ink">{new Date(schedulePreview).toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}</strong>
          </div>
        )}

        <div className="flex items-center justify-between rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3.5 py-3">
          <div>
            <div className="text-[12px] font-medium text-ink">{t("Automation enabled")}</div>
            <div className="mt-0.5 text-[11px] text-ink-faint">{t("Keep this automation switched on")}</div>
          </div>
          <WbToggle checked={draft.enabled} onChange={() => setDraft((current) => ({ ...current, enabled: !current.enabled }))} label={t("Automation enabled")} />
        </div>
      </form>

      {/* Changing category here only re-tags the logo — it never overwrites
          name/prompt text you've already written. */}
      <CategoryPickerModal
        open={categoryPickerOpen}
        onClose={() => setCategoryPickerOpen(false)}
        onSelect={(category) => {
          setDraft((current) => ({ ...current, category: category.id }));
          setCategoryPickerOpen(false);
        }}
      />
    </WbModal>
  );
}

export default function AutomationsView({
  automations,
  agents,
  runs,
  onCreate,
  onUpdate,
  onDelete,
  onToggle,
  onRun,
  onCancel,
  onOpenChats,
}: {
  automations: WorkbenchAutomation[];
  agents: WorkbenchAgent[];
  runs: WorkbenchRun[];
  onCreate: (draft: AutomationDraft) => void;
  onUpdate: (id: string, draft: AutomationDraft) => void;
  onDelete: (id: string) => void;
  onToggle: (id: string) => void;
  onRun: (automation: WorkbenchAutomation) => boolean;
  onCancel: (automation: WorkbenchAutomation) => Promise<boolean>;
  onOpenChats: () => void;
}) {
  const [editorOpen, setEditorOpen] = useState(false);
  const [editing, setEditing] = useState<WorkbenchAutomation | null>(null);
  const [deleting, setDeleting] = useState<WorkbenchAutomation | null>(null);
  const [viewingId, setViewingId] = useState<string | null>(null);
  const [busyNotice, setBusyNotice] = useState("");

  // The "new automation" wizard: category -> task (skipped for Custom, which
  // has no template list) -> output. Each stage hands the next one just
  // enough to assemble a seed for the editor; nothing here is persisted until
  // the editor's own Save.
  const [wizardStage, setWizardStage] = useState<"category" | "task" | "output" | null>(null);
  const [wizardCategory, setWizardCategory] = useState<AutomationCategoryDef | null>(null);
  const [wizardTaskName, setWizardTaskName] = useState("");
  const [wizardTaskPrompt, setWizardTaskPrompt] = useState("");
  const [seed, setSeed] = useState<AutomationSeed | null>(null);

  // Derived from the live `automations` prop (not a snapshot) so toggling
  // enabled/disabled from inside the detail panel reflects immediately
  // instead of showing stale state until the panel is reopened.
  const viewing = viewingId ? automations.find((item) => item.id === viewingId) ?? null : null;
  const enabledCount = useMemo(() => automations.filter((item) => item.enabled).length, [automations]);
  const latestRuns = useMemo(() => {
    const latest = new Map<string, WorkbenchRun>();
    for (const run of runs) {
      if (run.kind === "automation" && !latest.has(run.sourceId)) latest.set(run.sourceId, run);
    }
    return latest;
  }, [runs]);
  const inProgressCount = useMemo(
    () => runs.filter((run) => run.kind === "automation" && (run.status === "queued" || run.status === "running")).length,
    [runs],
  );
  const completedCount = useMemo(
    () => runs.filter((run) => run.kind === "automation" && run.status === "completed").length,
    [runs],
  );

  function openCreate() {
    setWizardStage("category");
  }

  function handleCategoryChosen(category: AutomationCategoryDef) {
    setWizardCategory(category);
    const hasTasks = (TASKS_BY_CATEGORY[category.id]?.length ?? 0) > 0;
    setWizardStage(hasTasks ? "task" : "output");
    if (!hasTasks) {
      setWizardTaskName(category.starterName);
      setWizardTaskPrompt(category.starterPrompt);
    }
  }

  function handleTaskChosen(task: AutomationTaskTemplate) {
    setWizardTaskName(task.name);
    setWizardTaskPrompt(task.prompt);
    setWizardStage("output");
  }

  function handleWriteOwnTask() {
    setWizardTaskName("");
    setWizardTaskPrompt("");
    setWizardStage("output");
  }

  function handleOutputChosen(output: AutomationOutputOption) {
    if (!wizardCategory) return;
    setSeed({
      category: wizardCategory.id,
      name: wizardTaskName,
      prompt: assembleAutomationPrompt(wizardTaskPrompt),
      output: output.id,
    });
    setWizardStage(null);
    setEditing(null);
    setEditorOpen(true);
  }

  function runWithFeedback(automation: WorkbenchAutomation) {
    const started = onRun(automation);
    setBusyNotice(started ? "" : "That workflow is already queued or running. Its live state is shown below.");
  }

  async function cancelWithFeedback(automation: WorkbenchAutomation) {
    const cancelled = await onCancel(automation);
    setBusyNotice(
      cancelled
        ? ""
        : "Delivery has already started or the run just finished. Check Activity for its final state.",
    );
  }

  return (
    <WbPage
      title={t("Automations")}
      description={t("Things GreenCube does for you on a schedule, like a morning summary of your inbox.")}
      actions={<WbButton onClick={openCreate}><Plus size={15} /> {t("New automation")}</WbButton>}
    >
      <div className="mt-5 flex items-start gap-2.5 rounded-2xl border border-[var(--border)] bg-[var(--info-bg)] px-4 py-3 text-[11.5px] leading-relaxed text-ink-soft">
        <MonitorCheck size={15} className="mt-0.5 shrink-0 text-[var(--info)]" />
        <span>{t("They run on this computer while GreenCube is open, even when you are in another section. If it was closed, anything missed runs once when you open it again.")}</span>
      </div>

      {busyNotice && (
        <div className="animate-wb-item mt-3 flex flex-wrap items-center justify-between gap-2.5 rounded-2xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[11.5px] text-[var(--danger-strong)]">
          <span>{busyNotice}</span>
          <button type="button" onClick={() => setBusyNotice("")} className="shrink-0 cursor-pointer border-0 bg-transparent text-[11px] underline transition-opacity duration-fast hover:opacity-70">{t("Dismiss")}</button>
        </div>
      )}

      {automations.length > 0 && (
        <div className="mt-7 grid grid-cols-2 gap-3 min-[760px]:grid-cols-4">
          <WbStat index={0} icon={Workflow} label={t("Total workflows")} value={String(automations.length)} />
          <WbStat index={1} icon={Zap} label={t("Active")} value={String(enabledCount)} detail={enabledCount === automations.length ? t("All enabled") : `${automations.length - enabledCount} off`} />
          <WbStat index={2} icon={Clock3} label={t("In progress")} value={String(inProgressCount)} detail={t("Queued or running")} />
          <WbStat index={3} icon={CheckCircle2} label={t("Successful")} value={String(completedCount)} detail={t("Recorded outcomes")} />
        </div>
      )}

      <div className="mt-6">
        {automations.length === 0 ? (
          <WbEmptyState
            icon={Workflow}
            title={t("Nothing automated yet")}
            description={t("Tell GreenCube what to do and when. You can see every run, and whether it worked, right here.")}
            action={<WbButton onClick={openCreate}><Plus size={15} /> {t("Create automation")}</WbButton>}
          />
        ) : (
          <div className="overflow-x-auto rounded-[22px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xs">
            <div className="min-w-[840px]">
            {/* --surface-sunken, not --surface-warm: the header was lighter
                than the rows it sat above, so it read as a floating band
                instead of a column header. */}
            <div className="grid grid-cols-[minmax(220px,1.5fr)_minmax(150px,.8fr)_minmax(170px,1fr)_minmax(170px,1fr)_170px] border-b border-[var(--divider)] bg-[var(--surface-sunken)] px-5 py-2.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
              <span>{t("Workflow")}</span><span>{t("Runner")}</span><span>{t("Schedule")}</span><span>{t("Next / status")}</span><span className="text-right">{t("Actions")}</span>
            </div>
            {automations.map((automation, index) => {
              const agent = agents.find((item) => item.id === automation.agentId);
              const latestRun = latestRuns.get(automation.id);
              const inProgress = latestRun?.status === "queued" || latestRun?.status === "running";
              return (
                <div
                  key={automation.id}
                  onClick={() => setViewingId(automation.id)}
                  style={stagger(index)}
                  className="animate-wb-item grid min-h-[82px] cursor-pointer grid-cols-[minmax(220px,1.5fr)_minmax(150px,.8fr)_minmax(170px,1fr)_minmax(170px,1fr)_170px] items-center border-b border-[var(--divider)] px-5 py-3 transition-colors duration-base last:border-0 hover:bg-[var(--surface-warm)]"
                >
                  <div className="min-w-0 pr-4">
                    <div className="flex items-center gap-2">
                      <span className="flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-lg bg-[var(--surface-sunken)]"><CategoryLogo category={automation.category} size={13} /></span>
                      <WbStatusDot active={automation.enabled} />
                      <span className="truncate text-[13px] font-semibold text-ink">{automation.name}</span>
                    </div>
                    <div className="mt-1 truncate pl-8 text-[11px] text-ink-faint">{automation.description || automation.prompt}</div>
                  </div>
                  <div className="flex min-w-0 items-center gap-2 pr-3 text-[12px] text-ink-soft"><span className="flex h-[28px] w-[28px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)] text-ink-faint">{agent ? <Bot size={13} /> : <Cpu size={13} />}</span><span className="truncate">{agent?.name ?? "GreenCube"}</span></div>
                  <div className="flex items-center gap-2 pr-3 text-[11px] text-ink-soft"><Clock3 size={13} className="shrink-0 text-ink-faint" />{formatAutomationSchedule(automation)}</div>
                  <div className="min-w-0 pr-3">
                    {inProgress || latestRun?.status === "failed" || latestRun?.status === "needs_attention" ? (
                      <span className={`inline-flex items-center gap-1.5 rounded-full px-2 py-1 text-[10.5px] font-semibold ${runStatusClass(latestRun)}`}>
                        {(latestRun?.status === "failed" || latestRun?.status === "needs_attention") && <CircleAlert size={11} />}
                        {runStatusLabel(latestRun)}
                      </span>
                    ) : (
                      <>
                        <div className="truncate text-[11px] font-medium text-ink-soft">{formatNextAutomationRun(automation)}</div>
                        <div className="mt-0.5 text-[10px] text-ink-faint">{runStatusLabel(latestRun)}</div>
                      </>
                    )}
                  </div>
                  <div className="flex items-center justify-end gap-1.5" onClick={(event) => event.stopPropagation()}>
                    <WbToggle checked={automation.enabled} onChange={() => onToggle(automation.id)} label={`${automation.name} enabled`} />
                    <button
                      type="button"
                      onClick={() => {
                        if (inProgress) void cancelWithFeedback(automation);
                        else runWithFeedback(automation);
                      }}
                      disabled={!inProgress && !automation.enabled}
                      title={inProgress ? t("Stop this run") : t("Run now")}
                      aria-label={`${inProgress ? "Stop" : "Run"} ${automation.name}`}
                      className={`flex h-[32px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 transition-all duration-base ease-spring hover:scale-105 active:scale-95 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:scale-100 ${inProgress ? "bg-[var(--danger-bg)] text-[var(--danger-strong)]" : "bg-[var(--ink-rich)] text-white"}`}
                    >
                      {inProgress ? <Square size={11} fill="currentColor" /> : <Play size={12} fill="currentColor" stroke="none" />}
                    </button>
                    <button type="button" onClick={() => { setEditing(automation); setSeed(null); setEditorOpen(true); }} title={t("Edit")} aria-label={`Edit ${automation.name}`} className="flex h-[32px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 bg-transparent text-ink-faint transition-colors duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink"><Edit3 size={13} /></button>
                    <button type="button" onClick={() => setDeleting(automation)} title={t("Delete")} aria-label={`Delete ${automation.name}`} className="flex h-[32px] w-[32px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 bg-transparent text-ink-faint transition-colors duration-fast hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"><Trash2 size={13} /></button>
                  </div>
                </div>
              );
            })}
            </div>
          </div>
        )}
      </div>

      {viewing && (
        <AutomationDetail
          automation={viewing}
          agent={agents.find((item) => item.id === viewing.agentId)}
          deliveryAgent={agents.find((item) => item.id === viewing.deliveryAgentId)}
          runs={runs.filter((run) => run.sourceId === viewing.id)}
          onClose={() => setViewingId(null)}
          onEdit={() => { setEditing(viewing); setSeed(null); setEditorOpen(true); setViewingId(null); }}
          onDelete={() => { setDeleting(viewing); setViewingId(null); }}
          onRun={() => onRun(viewing)}
          onCancel={() => onCancel(viewing)}
          onToggle={() => onToggle(viewing.id)}
          onOpenChats={onOpenChats}
        />
      )}

      {/* New-automation wizard: category -> task -> output. Only one stage is
          ever open at once, so back/forward just moves wizardStage around. */}
      <CategoryPickerModal
        open={wizardStage === "category"}
        onClose={() => setWizardStage(null)}
        onSelect={handleCategoryChosen}
      />
      <TaskPickerModal
        open={wizardStage === "task"}
        category={wizardCategory}
        onBack={() => setWizardStage("category")}
        onClose={() => setWizardStage(null)}
        onSelect={handleTaskChosen}
        onWriteOwn={handleWriteOwnTask}
      />
      <OutputPickerModal
        open={wizardStage === "output"}
        onBack={() => setWizardStage(wizardCategory && (TASKS_BY_CATEGORY[wizardCategory.id]?.length ?? 0) > 0 ? "task" : "category")}
        onClose={() => setWizardStage(null)}
        onSelect={handleOutputChosen}
      />

      <AutomationEditor
        open={editorOpen}
        automation={editing}
        agents={agents}
        seed={seed}
        onClose={() => setEditorOpen(false)}
        onSave={(draft) => {
          if (editing && runs.some((run) => run.sourceId === editing.id
            && (run.status === "queued" || run.status === "running"))) {
            setBusyNotice("Stop this automation and wait for its run to finish before editing it.");
            return;
          }
          if (editing) onUpdate(editing.id, draft);
          else onCreate(draft);
          setEditorOpen(false);
        }}
      />
      <ConfirmDialog
        open={deleting !== null}
        title={t("Delete automation")}
        message={deleting ? `Delete “${deleting.name}”? Its run history will remain in your activity feed.` : ""}
        confirmLabel={t("Delete")}
        danger
        onConfirm={() => {
          if (deleting) {
            const active = runs.some((run) => run.sourceId === deleting.id
              && (run.status === "queued" || run.status === "running"));
            if (active) setBusyNotice("Stop this automation and wait for its run to finish before deleting it.");
            else onDelete(deleting.id);
          }
          setDeleting(null);
        }}
        onCancel={() => setDeleting(null)}
      />
    </WbPage>
  );
}
