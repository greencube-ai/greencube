import { invoke } from "@tauri-apps/api/core";
import {
  DEV_FORGET_FOLDER_EVENT,
  DEV_OPEN_FOLDER_EVENT,
  DEV_PROJECTS_EVENT,
  type DevProjectsDetail,
} from "../code/DevProjectList";
import { listen } from "@tauri-apps/api/event";
import {
  lazy,
  Suspense,
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import {
  Activity,
  ArrowRight,
  Bot,
  Boxes,
  CheckCircle2,
  CircleAlert,
  Clock3,
  Code2,
  LayoutDashboard,
  Play,
  Plus,
  Square,
  Sparkles,
  Workflow,
  Zap,
  type LucideIcon,
} from "lucide-react";
import { useWorkbenchStore } from "../../workbench/storage";
import {
  automationDueAt,
  isCatchUpRun,
} from "../../workbench/automationSchedule";
import type {
  WorkbenchAgent,
  WorkbenchAutomation,
  WorkbenchRun,
  WorkbenchRunOutcome,
  WorkbenchView,
} from "../../workbench/types";
import { WbButton, WbPage, WbStat, WbStatusDot, stagger } from "./WorkbenchUi";
import { t } from "../../i18n";

// Pre-rename key name, kept so the last-open tab survives the upgrade.
const VIEW_KEY = "greencube.pro.activeView";
const CodeWorkspace = lazy(() => import("./CodeWorkspace"));
const AgentsView = lazy(() => import("./AgentsView"));
const AutomationsView = lazy(() => import("./AutomationsView"));

type WorkRuntimeState = "inactive" | "active" | "waiting" | "working";

interface WorkQueueItem {
  id: string;
  kind: "agent" | "automation" | "code";
  sourceId: string;
  sourceName: string;
  detail: string;
  runtimeState: WorkRuntimeState;
  queuePosition: number;
  queuedAtMs: number;
  startedAtMs: number | null;
}

interface WorkQueueSnapshot {
  revision: number;
  runtimeState: WorkRuntimeState;
  items: WorkQueueItem[];
}

interface EnqueuedWork {
  ticketId: string;
  snapshot: WorkQueueSnapshot;
}

interface AutomationReadiness {
  ready: boolean;
  requiresOnline: boolean;
  message: string;
}

interface AutomationDeliveryResult {
  channel: string;
  destination: string;
  detail: string;
}

interface AgentRuntimeStatus {
  agent_id: string;
  running: boolean;
  connected: boolean;
  owner_claimed: boolean;
  pairing_code: string | null;
}

function initialView(): WorkbenchView {
  const saved = localStorage.getItem(VIEW_KEY);
  return saved === "agents" || saved === "automations" || saved === "code" ? saved : "overview";
}

function relativeTime(timestamp: number): string {
  const delta = Date.now() - timestamp;
  if (delta < 60_000) return "just now";
  if (delta < 3_600_000) return `${Math.floor(delta / 60_000)}m ago`;
  if (delta < 86_400_000) return `${Math.floor(delta / 3_600_000)}h ago`;
  return `${Math.floor(delta / 86_400_000)}d ago`;
}

function promptForAutomation(automation: WorkbenchAutomation, agent: WorkbenchAgent | undefined): string {
  const agentBlock = agent
    ? `Assigned agent: ${agent.name}\nAgent instructions:\n${agent.instructions}\n\n`
    : "Assigned agent: GreenCube default\n\n";
  return `Run this saved Workbench automation.

Automation: ${automation.name}
${automation.description ? `Purpose: ${automation.description}\n` : ""}Previous run: ${automation.lastRunAt === null ? "Never" : new Date(automation.lastRunAt).toLocaleString()}
${agentBlock}Workflow task:
${automation.prompt}

Generate the complete result as your final response. GreenCube will perform the saved ${automation.output} delivery after generation, so do not try to send, save, or deliver the result yourself.
Complete the workflow locally where possible. For any other irreversible or external action requested inside the workflow, show exactly what will happen and ask for confirmation.`;
}

function runResultSummary(result: string | undefined, fallback: string): string {
  const compact = result?.replace(/\s+/g, " ").trim();
  if (!compact) return fallback;
  return compact.length > 220 ? `${compact.slice(0, 217)}…` : compact;
}

// Horizontal pill tabs — the same pattern Settings uses for its Models/Admin
// tabs (a centered card with pills under the title, not a side nav). The
// Workbench's own persistent left sidebar duplicated the main app's rail AND
// ate ~200px of width the default 1100px window can't spare, so it's gone;
// this is one slim row instead of two nested sidebars.
//
// The selected pill is a single element that slides between tabs rather than
// one background per button snapping on and off. Measuring beats a CSS-only
// approach here because the tabs are content-width (labels plus optional
// count badges), so their widths aren't knowable ahead of time.
const WORKBENCH_TABS: Array<{ id: WorkbenchView; icon: LucideIcon; label: string }> = [
  { id: "overview", icon: LayoutDashboard, label: "Overview" },
  { id: "agents", icon: Bot, label: "Agents" },
  { id: "automations", icon: Workflow, label: "Automations" },
  { id: "code", icon: Code2, label: "Code" },
];

function WorkbenchTabs({
  view,
  badges,
  onNavigate,
}: {
  view: WorkbenchView;
  badges: Partial<Record<WorkbenchView, number>>;
  onNavigate: (next: WorkbenchView) => void;
}) {
  const navRef = useRef<HTMLDivElement | null>(null);
  const tabRefs = useRef(new Map<WorkbenchView, HTMLButtonElement>());
  const [pill, setPill] = useState<{ left: number; width: number } | null>(null);

  // Depend on the badge NUMBERS, not the object. `badges` is a fresh literal
  // every render, so using it directly re-ran the effect on every render —
  // and since measure() set a new state object each time, that was an
  // unbounded render loop, not just observer churn.
  const badgeKey = WORKBENCH_TABS.map((tab) => badges[tab.id] ?? 0).join(",");

  useLayoutEffect(() => {
    const nav = navRef.current;
    const active = tabRefs.current.get(view);
    if (!nav || !active) return;
    const measure = () => {
      const left = active.offsetLeft;
      const width = active.offsetWidth;
      // Bail on an unchanged measurement so a ResizeObserver callback can
      // never feed itself another render.
      setPill((current) => (current?.left === left && current.width === width ? current : { left, width }));
    };
    measure();
    // Labels shift once the webfont swaps in and when a count badge appears,
    // so re-measure instead of trusting the first frame.
    const observer = new ResizeObserver(measure);
    observer.observe(nav);
    observer.observe(active);
    return () => observer.disconnect();
  }, [view, badgeKey]);

  return (
    <div ref={navRef} role="tablist" aria-label={t("Workbench sections")} className="no-scrollbar relative flex items-center gap-1 overflow-x-auto">
      {/* First in DOM order, so it paints under the labels without needing a
          negative z-index (which Tailwind has no default utility for). */}
      {pill && (
        <span
          aria-hidden
          className="absolute top-1/2 h-[30px] -translate-y-1/2 rounded-full bg-[var(--ink-rich)] transition-all duration-base ease-spring"
          style={{ left: pill.left, width: pill.width }}
        />
      )}
      {WORKBENCH_TABS.map((tab) => {
        const active = view === tab.id;
        const badge = badges[tab.id];
        return (
          <button
            key={tab.id}
            ref={(node) => {
              if (node) tabRefs.current.set(tab.id, node);
              else tabRefs.current.delete(tab.id);
            }}
            type="button"
            role="tab"
            aria-selected={active}
            onClick={() => onNavigate(tab.id)}
            className={`relative z-[1] flex cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-full border-0 bg-transparent px-3 py-1.5 text-[12.5px] transition-colors duration-fast ${
              active ? "text-white" : "text-ink-soft hover:text-ink"
            }`}
          >
            <tab.icon size={13} strokeWidth={active ? 2.1 : 1.8} />
            {tab.label}
            {badge !== undefined && badge > 0 && (
              <span className={`rounded-full px-1.5 py-0.5 text-[10px] font-medium transition-colors duration-fast ${active ? "bg-white/20 text-white" : "bg-[var(--surface-sunken)] text-ink-faint"}`}>{badge}</span>
            )}
          </button>
        );
      })}
    </div>
  );
}

function QuickAction({ icon: Icon, title, description, onClick, index = 0 }: { icon: LucideIcon; title: string; description: string; onClick: () => void; index?: number }) {
  return (
    <button type="button" onClick={onClick} style={stagger(index)} className="animate-wb-item group flex cursor-pointer items-center gap-3.5 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-4 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--border-selected)] hover:shadow-md active:translate-y-0">
      <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-[var(--accent-tint)] text-[var(--accent-ink)] transition-transform duration-base ease-spring group-hover:scale-105"><Icon size={18} /></div>
      <div className="min-w-0 flex-1"><div className="text-[13px] font-semibold text-ink">{title}</div><div className="mt-0.5 truncate text-[11px] text-ink-faint">{description}</div></div>
      <ArrowRight size={14} className="shrink-0 text-ink-faint transition-transform duration-base ease-spring group-hover:translate-x-1 group-hover:text-ink" />
    </button>
  );
}

function RecentRun({ run, index }: { run: WorkbenchRun; index: number }) {
  const terminal = run.status === "completed" || run.status === "failed" || run.status === "cancelled" || run.status === "needs_attention";
  const statusLabel =
    run.status === "completed"
      ? "Succeeded"
      : run.status === "failed"
        ? "Failed"
        : run.status === "cancelled"
          ? "Cancelled"
          : run.status === "needs_attention"
            ? "Needs attention"
          : run.status === "running"
            ? "Running"
            : "Queued";
  const statusClass =
    run.status === "completed"
      ? "text-[var(--success)]"
      : run.status === "failed"
        ? "text-[var(--danger)]"
        : run.status === "needs_attention"
          ? "text-[var(--accent-ink)]"
        : run.status === "running"
          ? "text-[var(--accent)]"
          : "text-[var(--info)]";
  return (
    <div style={stagger(index)} className="animate-wb-item flex items-center gap-3 border-b border-[var(--divider)] px-4 py-3.5 last:border-0">
      <div className={`flex h-[32px] w-[32px] shrink-0 items-center justify-center rounded-xl ${run.kind === "agent" ? "bg-[var(--accent-tint)] text-[var(--accent-ink)]" : "bg-[var(--success-bg)] text-[var(--success-ink)]"}`}>
        {run.kind === "agent" ? <Bot size={14} /> : <Workflow size={14} />}
      </div>
      <div className="min-w-0 flex-1"><div className="truncate text-[12px] font-medium text-ink">{run.sourceName}</div><div className="mt-0.5 truncate text-[10.5px] text-ink-faint">{run.error || run.summary}</div></div>
      <div className="flex shrink-0 items-center gap-1.5 text-[10px] text-ink-faint">
        {run.status === "failed" || run.status === "needs_attention" ? <CircleAlert size={11} className={statusClass} /> : <CheckCircle2 size={11} className={statusClass} />}
        <span className={terminal ? "" : statusClass}>{statusLabel}</span>
        <span>· {relativeTime(run.createdAt)}</span>
      </div>
    </div>
  );
}

function Section({ title, action, children }: { title: string; action?: ReactNode; children: ReactNode }) {
  return (
    <section>
      <div className="mb-3 flex items-center justify-between">
        <h2 className="text-[16px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{title}</h2>
        {action}
      </div>
      {children}
    </section>
  );
}

function RuntimeBadge({ state, position }: { state: WorkRuntimeState; position?: number }) {
  const styles: Record<WorkRuntimeState, string> = {
    inactive: "bg-[var(--surface-sunken)] text-ink-faint",
    active: "bg-[var(--success-bg)] text-[var(--success-ink)]",
    waiting: "bg-[var(--info-bg)] text-[var(--info)]",
    working: "bg-[var(--accent-tint)] text-[var(--accent-ink)]",
  };
  return (
    <span className={`inline-flex min-w-[76px] shrink-0 items-center justify-center gap-1.5 rounded-full px-2 py-1 text-[10px] font-semibold capitalize transition-colors duration-base ${styles[state]}`}>
      {/* Only "working" moves. A badge that animates while nothing runs
          teaches you to ignore the one that means something. */}
      {state === "working" && (
        <span className="relative flex h-1.5 w-1.5 shrink-0">
          <span className="animate-wb-breathe absolute inset-0 rounded-full bg-[var(--accent)]" />
          <span className="relative h-1.5 w-1.5 rounded-full bg-[var(--accent)]" />
        </span>
      )}
      {state === "waiting" && position ? `Waiting #${position}` : state}
    </span>
  );
}

function LiveOperations({
  agents,
  automations,
  codeProjectFolder,
  queue,
  agentRuntime,
}: {
  agents: WorkbenchAgent[];
  automations: WorkbenchAutomation[];
  codeProjectFolder: string | null;
  queue: WorkQueueSnapshot;
  agentRuntime: Record<string, AgentRuntimeStatus>;
}) {
  const rows = [
    ...agents.map((agent) => {
      const queued = queue.items.find((item) => item.sourceId === agent.id);
      const runtime = agentRuntime[agent.id];
      const available = runtime
        ? runtime.running && runtime.connected
        : agent.enabled;
      const readyDetail =
        agent.mode === "coding" && runtime?.pairing_code && !runtime.owner_claimed
          ? "Listening — Telegram pairing required"
          : "Listening and ready";
      return {
        id: `agent-${agent.id}`,
        icon: agent.mode === "coding" ? Code2 : Bot,
        kind: agent.mode === "coding" ? "Coding agent" : "Messaging agent",
        name: agent.name,
        state: queued?.runtimeState ?? (available ? "active" : "inactive"),
        position: queued?.queuePosition,
        detail: queued?.detail ?? (available ? readyDetail : "Turned off or disconnected"),
      };
    }),
    ...automations.map((automation) => {
      const queued = queue.items.find((item) => item.sourceId === automation.id);
      return {
        id: `automation-${automation.id}`,
        icon: Workflow,
        kind: "Automation",
        name: automation.name,
        state: queued?.runtimeState ?? (automation.enabled ? "active" : "inactive"),
        position: queued?.queuePosition,
        detail: queued?.detail ?? (automation.enabled ? "Enabled and ready" : "Disabled"),
      };
    }),
    ...(codeProjectFolder
      ? [{
          id: "code-workspace",
          icon: Code2,
          kind: "Code workspace",
          name: codeProjectFolder.split(/[\\/]/).filter(Boolean).pop() ?? "Project",
          state: (queue.items.find((item) => item.kind === "code" && item.sourceId === "code-workspace")?.runtimeState ?? "active") as WorkRuntimeState,
          position: queue.items.find((item) => item.kind === "code" && item.sourceId === "code-workspace")?.queuePosition,
          detail: queue.items.find((item) => item.kind === "code" && item.sourceId === "code-workspace")?.detail ?? "Ready for local coding",
        }]
      : []),
  ] satisfies Array<{
    id: string;
    icon: LucideIcon;
    kind: string;
    name: string;
    state: WorkRuntimeState;
    position?: number;
    detail: string;
  }>;

  return (
    <div className="overflow-hidden rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xs">
      {rows.length === 0 ? (
        <div className="px-5 py-6 text-center text-[11px] text-ink-faint">{t("Create an agent, automation, or code project to see its live state here.")}</div>
      ) : rows.map((row, index) => {
        const Icon = row.icon;
        const working = row.state === "working";
        return (
          <div
            key={row.id}
            style={stagger(index)}
            className="animate-wb-item relative flex items-center gap-3 overflow-hidden border-b border-[var(--divider)] px-4 py-3 transition-colors duration-base last:border-0 hover:bg-[var(--surface-warm)]"
          >
            {/* A hairline sweeping the top edge is the calmest way to say
                "this row is the one currently holding the local worker". */}
            {working && (
              <span aria-hidden className="pointer-events-none absolute inset-x-0 top-0 h-px overflow-hidden">
                <span className="animate-wb-sweep block h-px w-1/3 bg-[var(--accent)]" />
              </span>
            )}
            <div className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-xl transition-colors duration-base ${working ? "bg-[var(--accent-tint)] text-[var(--accent-ink)]" : "bg-[var(--surface-sunken)] text-ink-soft"}`}><Icon size={14} /></div>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <WbStatusDot active={row.state !== "inactive"} live={working} />
                <span className="truncate text-[12px] font-medium text-ink">{row.name}</span>
                <span className="shrink-0 text-[10px] text-ink-faint">{row.kind}</span>
              </div>
              <div className="mt-0.5 truncate pl-4 text-[10px] text-ink-faint">{row.detail}</div>
            </div>
            <RuntimeBadge state={row.state} position={row.position} />
          </div>
        );
      })}
    </div>
  );
}

function Overview({
  agents,
  automations,
  runs,
  codeProjectFolder,
  workQueue,
  agentRuntime,
  onNavigate,
  onRunAutomation,
  onCancelAutomation,
}: {
  agents: WorkbenchAgent[];
  automations: WorkbenchAutomation[];
  runs: WorkbenchRun[];
  codeProjectFolder: string | null;
  workQueue: WorkQueueSnapshot;
  agentRuntime: Record<string, AgentRuntimeStatus>;
  onNavigate: (view: WorkbenchView) => void;
  onRunAutomation: (automation: WorkbenchAutomation) => void;
  onCancelAutomation: (automation: WorkbenchAutomation) => Promise<boolean>;
}) {
  const activeAgents = agents.filter((agent) => agent.enabled);
  const activeAutomations = automations.filter((automation) => automation.enabled);
  const working = workQueue.items.filter((item) => item.runtimeState === "working").length;
  const waiting = workQueue.items.filter((item) => item.runtimeState === "waiting").length;
  return (
    <WbPage
      eyebrow={<><Sparkles size={13} /> {t("Workbench")}</>}
      title={t("Everything in one place")}
      description={t("Run messaging agents from your PC, automate routines, and work with code.")}
      actions={
        <>
          <WbButton variant="secondary" onClick={() => onNavigate("automations")}><Workflow size={14} /> {t("New automation")}</WbButton>
          <WbButton onClick={() => onNavigate("agents")}><Plus size={14} /> {t("New agent")}</WbButton>
        </>
      }
    >
      <div className="mt-7 grid grid-cols-2 gap-3 min-[1000px]:grid-cols-4">
        <WbStat index={0} icon={Bot} value={String(agents.length)} label={t("Agents")} detail={`${activeAgents.length} active`} />
        <WbStat index={1} icon={Workflow} value={String(automations.length)} label={t("Automations")} detail={`${activeAutomations.length} enabled`} />
        <WbStat index={2} icon={Activity} value={working ? "Working" : "Ready"} label={t("Shared local worker")} detail={waiting ? `${waiting} waiting` : t("Queue clear")} />
        <WbStat
          index={3}
          icon={Code2}
          value={codeProjectFolder ? "Connected" : "None"}
          label={t("Code project")}
          detail={codeProjectFolder ? codeProjectFolder.split(/[\\/]/).filter(Boolean).pop() ?? t("Local") : t("Not set")}
        />
      </div>

      <div className="mt-7 grid grid-cols-1 gap-6 min-[1000px]:grid-cols-[1.4fr_1fr]">
        <div className="space-y-7">
          <Section title={t("Agents, automations & coding")} action={<span className="text-[10px] text-ink-faint">{t("One job works at a time")}</span>}>
            <LiveOperations agents={agents} automations={automations} codeProjectFolder={codeProjectFolder} queue={workQueue} agentRuntime={agentRuntime} />
          </Section>

          <Section title={t("Quick start")}>
            <div className="grid grid-cols-1 gap-3 min-[640px]:grid-cols-2">
              <QuickAction index={0} icon={Bot} title={t("Create a messaging agent")} description={t("Connect Telegram in three steps")} onClick={() => onNavigate("agents")} />
              <QuickAction index={1} icon={Workflow} title={t("Automate a routine")} description={t("Save a repeatable workflow")} onClick={() => onNavigate("automations")} />
              <QuickAction index={2} icon={Code2} title={t("Open code workspace")} description={t("Edit local snippets and files")} onClick={() => onNavigate("code")} />
              <QuickAction index={3} icon={Zap} title={t("Review activity")} description={`${runs.length} recorded attempts`} onClick={() => document.getElementById("workbench-activity")?.scrollIntoView({ behavior: "smooth" })} />
            </div>
          </Section>

          <Section title={t("Agents")} action={<button type="button" onClick={() => onNavigate("agents")} className="cursor-pointer border-0 bg-transparent text-[11px] text-ink-faint transition-colors duration-fast hover:text-ink">{t("View all")}</button>}>
            {agents.length === 0 ? (
              <button type="button" onClick={() => onNavigate("agents")} className="group flex w-full cursor-pointer items-center justify-between gap-4 rounded-2xl border border-dashed border-[var(--border-strong)] bg-transparent px-4 py-5 text-left transition-colors duration-base hover:border-[var(--accent)] hover:bg-[var(--accent-tint)]"><span className="min-w-0"><span className="block text-[12px] font-medium text-ink">{t("No agents yet")}</span><span className="mt-1 block text-[11px] text-ink-faint">{t("Connect Telegram and describe the job in plain language.")}</span></span><Plus size={16} className="shrink-0 text-ink-faint transition-transform duration-base ease-spring group-hover:rotate-90 group-hover:text-[var(--accent-ink)]" /></button>
            ) : (
              <div className="grid grid-cols-1 gap-3 min-[640px]:grid-cols-2">
                {agents.slice(0, 4).map((agent, index) => (
                  <button key={agent.id} type="button" onClick={() => onNavigate("agents")} style={stagger(index)} className="animate-wb-item group flex cursor-pointer items-center gap-3 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-3.5 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--border-selected)] hover:shadow-sm active:translate-y-0">
                    <div className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-xl bg-[var(--accent-tint)] text-[var(--accent-ink)]"><Bot size={16} /></div>
                    <div className="min-w-0 flex-1"><div className="truncate text-[12px] font-semibold text-ink">{agent.name}</div><div className="mt-0.5 truncate text-[10.5px] text-ink-faint">{agent.description || t("Custom agent")}</div></div>
                    <Play size={12} fill="currentColor" stroke="none" className="shrink-0 text-ink-faint transition-all duration-base ease-spring group-hover:translate-x-0.5 group-hover:text-ink" />
                  </button>
                ))}
              </div>
            )}
          </Section>
        </div>

        {/* space-y matches the left column. Without it these two sections
            butted together, which is what the stray mt-6 inside the second
            one was papering over. */}
        <div id="workbench-activity" className="space-y-7">
          <Section title={t("Recent activity")} action={runs.length > 0 ? <span className="text-[10px] text-ink-faint">{t("Private on device")}</span> : undefined}>
            <div className="overflow-hidden rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xs">
              {runs.length === 0 ? (
                <div className="flex min-h-[220px] flex-col items-center justify-center px-6 text-center"><div className="flex h-10 w-10 items-center justify-center rounded-2xl bg-[var(--surface-sunken)] text-ink-faint"><Clock3 size={17} /></div><div className="mt-3 text-[12px] font-medium text-ink">{t("Nothing has run yet")}</div><div className="mt-1 text-[10.5px] leading-4 text-ink-faint">{t("Agent and automation tasks will appear here.")}</div></div>
              ) : runs.slice(0, 7).map((run, index) => <RecentRun key={run.id} run={run} index={index} />)}
            </div>
          </Section>

          <Section title={t("Automations")} action={<button type="button" onClick={() => onNavigate("automations")} className="cursor-pointer border-0 bg-transparent text-[11px] text-ink-faint transition-colors duration-fast hover:text-ink">{t("Manage")}</button>}>
            <div className="space-y-2">
              {automations.length === 0 ? (
                <div className="rounded-2xl border border-dashed border-[var(--border-strong)] px-4 py-5 text-center text-[11px] text-ink-faint">{t("No automations configured")}</div>
              ) : automations.slice(0, 3).map((automation, index) => (
                (() => {
                  const latest = runs.find(
                    (run) => run.kind === "automation" && run.sourceId === automation.id,
                  );
                  const inProgress = latest?.status === "queued" || latest?.status === "running";
                  return (
                    <div key={automation.id} style={stagger(index)} className="animate-wb-item flex items-center gap-3 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-3 transition-colors duration-base hover:border-[var(--border-strong)]">
                      <WbStatusDot active={automation.enabled} />
                      <div className="min-w-0 flex-1"><div className="truncate text-[11.5px] font-medium text-ink">{automation.name}</div><div className="mt-0.5 text-[10px] capitalize text-ink-faint">{automation.trigger}</div></div>
                      <button
                        type="button"
                        disabled={!inProgress && !automation.enabled}
                        onClick={() => {
                          if (inProgress) void onCancelAutomation(automation);
                          else onRunAutomation(automation);
                        }}
                        aria-label={`${inProgress ? "Stop" : "Run"} ${automation.name}`}
                        title={inProgress ? t("Stop this run") : t("Run now")}
                        className={`flex h-[28px] w-[28px] shrink-0 cursor-pointer items-center justify-center rounded-lg border transition-all duration-base ease-spring hover:scale-105 active:scale-95 disabled:cursor-not-allowed disabled:opacity-30 disabled:hover:scale-100 ${inProgress ? "border-[var(--danger-border)] bg-[var(--danger-bg)] text-[var(--danger-strong)]" : "border-[var(--border)] bg-transparent text-ink-faint hover:bg-[var(--surface-sunken)] hover:text-ink"}`}
                      >
                        {inProgress ? <Square size={10} fill="currentColor" /> : <Play size={11} fill="currentColor" stroke="none" />}
                      </button>
                    </div>
                  );
                })()
              ))}
            </div>
          </Section>
        </div>
      </div>
    </WbPage>
  );
}

export default function Workbench({
  onLaunchPrompt,
  onCancelRunningPrompt,
  onOpenChats,
  view: controlledView,
  onNavigate,
  chromeless = false,
  codeDraft = "",
  onCodeDraftConsumed,
}: {
  onLaunchPrompt: (
    prompt: string,
    options?: {
      background?: boolean;
      onComplete?: (outcome: WorkbenchRunOutcome) => void;
      workTicketId?: string;
      onlineAccess?: boolean;
    },
  ) => boolean;
  onCancelRunningPrompt: (ticketId: string) => boolean;
  onOpenChats: () => void;
  /** When given, the app's sidebar decides what shows. The Workbench stays
   *  mounted either way, because its automation scheduler lives in this
   *  component: unmounting it to "close" a section would stop scheduled runs. */
  view?: WorkbenchView;
  onNavigate?: (view: WorkbenchView) => void;
  /** Hide the Workbench header and tabs. In the one-app layout the sidebar is
   *  the navigation, so a second row of tabs would only repeat it. */
  chromeless?: boolean;
  /** A request from the chat's "open it in Code?" offer, for the AI box. */
  codeDraft?: string;
  onCodeDraftConsumed?: () => void;
}) {
  const [ownView, setOwnView] = useState<WorkbenchView>(initialView);
  const view = controlledView ?? ownView;
  const [codeLoaded, setCodeLoaded] = useState(view === "code");
  const [workQueue, setWorkQueue] = useState<WorkQueueSnapshot>({
    revision: 0,
    runtimeState: "inactive",
    items: [],
  });
  const [agentRuntime, setAgentRuntime] = useState<Record<string, AgentRuntimeStatus>>({});
  const workQueueRef = useRef(workQueue);
  const reservingAutomationIdsRef = useRef(new Set<string>());
  const preparingAutomationRunsRef = useRef(new Map<string, string>());
  const cancelledRunIdsRef = useRef(new Set<string>());
  const scheduledRetryAfterRef = useRef(new Map<string, number>());
  const retryJobsRef = useRef(new Map<string, {
    runAfter: number;
    cause: WorkbenchRun["cause"];
    scheduledFor: number | null;
    attempt: number;
  }>());
  const pendingAutomationsRef = useRef(new Map<string, {
    automation: WorkbenchAutomation;
    prompt: string;
    summary: string;
    runId: string;
    launched: boolean;
    phase: "queued" | "generating" | "delivering";
    lastKeepAliveAt: number;
    enqueuedAt: number;
    cause: WorkbenchRun["cause"];
    scheduledFor: number | null;
    retryAttempt: number;
    onlineAccess: boolean;
  }>());
  const store = useWorkbenchStore();

  // The sidebar lists Developer projects and can ask to open one. Requests go
  // through CodeWorkspace so unsaved edits are saved before the folder changes.
  const [openFolderRequest, setOpenFolderRequest] = useState<{ folder: string | null; nonce: number } | null>(null);
  useEffect(() => {
    window.dispatchEvent(new CustomEvent<DevProjectsDetail>(DEV_PROJECTS_EVENT, {
      detail: { folders: store.state.codeRecentFolders, active: store.state.codeProjectFolder },
    }));
  }, [store.state.codeRecentFolders, store.state.codeProjectFolder]);
  useEffect(() => {
    const onOpen = (event: Event) => {
      setOpenFolderRequest({ folder: (event as CustomEvent<string | null>).detail, nonce: Date.now() });
    };
    window.addEventListener(DEV_OPEN_FOLDER_EVENT, onOpen);
    return () => window.removeEventListener(DEV_OPEN_FOLDER_EVENT, onOpen);
  }, []);
  useEffect(() => {
    const onForget = (event: Event) => {
      store.forgetCodeProjectFolder((event as CustomEvent<string>).detail);
    };
    window.addEventListener(DEV_FORGET_FOLDER_EVENT, onForget);
    return () => window.removeEventListener(DEV_FORGET_FOLDER_EVENT, onForget);
  }, [store]);
  const acceptWorkQueue = useCallback((snapshot: WorkQueueSnapshot) => {
    setWorkQueue((current) =>
      snapshot.revision >= current.revision ? snapshot : current,
    );
  }, []);

  useEffect(() => {
    workQueueRef.current = workQueue;
  }, [workQueue]);

  useEffect(() => {
    let disposed = false;
    const unlistenPromise = listen<WorkQueueSnapshot>("work-queue-status", (event) => {
      if (!disposed) acceptWorkQueue(event.payload);
    });
    invoke<WorkQueueSnapshot>("get_work_queue_status")
      .then((snapshot) => {
        if (!disposed) acceptWorkQueue(snapshot);
      })
      .catch(() => {});
    return () => {
      disposed = true;
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [acceptWorkQueue]);

  useEffect(() => {
    let disposed = false;
    const refresh = () => {
      void Promise.all([
        invoke<AgentRuntimeStatus[]>("get_channel_agent_statuses"),
        invoke<AgentRuntimeStatus[]>("get_whatsapp_agent_statuses").catch(() => []),
      ]).then(([telegram, whatsapp]) => {
        if (!disposed) {
          setAgentRuntime(
            Object.fromEntries(
              [...telegram, ...whatsapp].map((status) => [status.agent_id, status]),
            ),
          );
        }
      }).catch(() => {});
    };

    refresh();
    const listeners = [
      listen("channel-agent-status", () => {
        scheduledRetryAfterRef.current.clear();
        refresh();
      }),
      listen("whatsapp-status", () => {
        scheduledRetryAfterRef.current.clear();
        refresh();
      }),
    ];
    const interval = window.setInterval(refresh, 10_000);
    return () => {
      disposed = true;
      window.clearInterval(interval);
      for (const listener of listeners) {
        void listener.then((unlisten) => unlisten());
      }
    };
  }, []);

  const navigate = useCallback((next: WorkbenchView) => {
    if (next === "code") setCodeLoaded(true);
    if (onNavigate) {
      onNavigate(next);
      return;
    }
    setOwnView(next);
    localStorage.setItem(VIEW_KEY, next);
  }, [onNavigate]);

  // A controlled view can jump straight to Code from outside; load the editor
  // the first time that happens, exactly as navigate() does internally.
  useEffect(() => {
    if (view === "code") setCodeLoaded(true);
  }, [view]);

  // Every automation reserves a turn in the backend FIFO first. The shared
  // status event starts it only after any earlier agent/coding job finishes.
  const runAutomation = useCallback((
    automation: WorkbenchAutomation,
    cause: WorkbenchRun["cause"] = "manual",
    scheduledFor: number | null = null,
    retryAttempt = 0,
  ) => {
    if (
      reservingAutomationIdsRef.current.has(automation.id) ||
      [...pendingAutomationsRef.current.values()]
        .some((pending) => pending.automation.id === automation.id)
    ) {
      return false;
    }
    if (cause === "manual") {
      retryJobsRef.current.delete(automation.id);
    }
    reservingAutomationIdsRef.current.add(automation.id);
    const agent = store.state.agents.find((item) => item.id === automation.agentId);
    const prompt = promptForAutomation(automation, agent);
    const run = store.createRun({
      kind: "automation",
      sourceId: automation.id,
      sourceName: automation.name,
      summary: "Checking automation setup.",
      cause,
      scheduledFor,
    });
    preparingAutomationRunsRef.current.set(automation.id, run.id);
    const summary = automation.description.trim() || `"${automation.name}" completed. Open Chats for the full result.`;
    void (async () => {
      try {
        const readiness = await invoke<AutomationReadiness>("check_automation_readiness", {
          request: {
            category: automation.category,
            prompt: automation.prompt,
            output: automation.output,
            deliveryAgentId: automation.deliveryAgentId,
          },
        });
        if (cancelledRunIdsRef.current.delete(run.id)) {
          preparingAutomationRunsRef.current.delete(automation.id);
          reservingAutomationIdsRef.current.delete(automation.id);
          return;
        }
        if (!readiness.ready) {
          preparingAutomationRunsRef.current.delete(automation.id);
          reservingAutomationIdsRef.current.delete(automation.id);
          if (cause !== "manual") {
            scheduledRetryAfterRef.current.set(automation.id, Date.now() + 15 * 60_000);
          }
          store.updateRun(run.id, {
            status: "needs_attention",
            summary: "Run paused before starting because setup is incomplete.",
            error: readiness.message,
            completedAt: Date.now(),
          });
          return;
        }

        const { ticketId, snapshot } = await invoke<EnqueuedWork>("enqueue_work_item", {
          kind: "automation",
          sourceId: automation.id,
          sourceName: automation.name,
          detail: automation.description.trim() || "Saved automation",
        });
        if (cancelledRunIdsRef.current.delete(run.id)) {
          preparingAutomationRunsRef.current.delete(automation.id);
          reservingAutomationIdsRef.current.delete(automation.id);
          const cancelledSnapshot = await invoke<WorkQueueSnapshot>("cancel_work_item", {
            ticketId,
          }).catch(() => snapshot);
          acceptWorkQueue(cancelledSnapshot);
          return;
        }
        preparingAutomationRunsRef.current.delete(automation.id);
        reservingAutomationIdsRef.current.delete(automation.id);
        scheduledRetryAfterRef.current.delete(automation.id);
        pendingAutomationsRef.current.set(ticketId, {
          automation,
          prompt,
          summary,
          runId: run.id,
          launched: false,
          phase: "queued",
          lastKeepAliveAt: Date.now(),
          enqueuedAt: Date.now(),
          cause,
          scheduledFor,
          retryAttempt,
          onlineAccess: readiness.requiresOnline,
        });
        store.updateRun(run.id, {
          summary:
            cause === "catch-up"
              ? "Queued after GreenCube was reopened."
              : "Queued for local execution.",
        });
        acceptWorkQueue(snapshot);
      } catch (error) {
        preparingAutomationRunsRef.current.delete(automation.id);
        reservingAutomationIdsRef.current.delete(automation.id);
        if (cancelledRunIdsRef.current.delete(run.id)) return;
        if (cause !== "manual") {
          scheduledRetryAfterRef.current.set(automation.id, Date.now() + 60_000);
        }
        store.updateRun(run.id, {
          status: "failed",
          summary: "Could not verify or enter the local work queue.",
          error: String(error).replace(/^Error:\s*/, ""),
          completedAt: Date.now(),
        });
      }
    })();
    return true;
  }, [acceptWorkQueue, store.createRun, store.state.agents, store.updateRun]);

  const cancelAutomation = useCallback(async (
    automation: WorkbenchAutomation,
  ): Promise<boolean> => {
    retryJobsRef.current.delete(automation.id);
    scheduledRetryAfterRef.current.delete(automation.id);

    const preparingRunId = preparingAutomationRunsRef.current.get(automation.id);
    if (preparingRunId) {
      cancelledRunIdsRef.current.add(preparingRunId);
      preparingAutomationRunsRef.current.delete(automation.id);
      reservingAutomationIdsRef.current.delete(automation.id);
      const run = store.state.runs.find((item) => item.id === preparingRunId);
      if (run?.cause !== "manual") {
        store.skipAutomationOccurrence(automation.id, run?.scheduledFor ?? null);
      }
      store.updateRun(preparingRunId, {
        status: "cancelled",
        summary: "Run cancelled before it entered the local queue.",
        error: null,
        completedAt: Date.now(),
      });
      return true;
    }

    const entry = [...pendingAutomationsRef.current.entries()].find(
      ([, pending]) => pending.automation.id === automation.id,
    );
    if (!entry) return false;
    const [ticketId, pending] = entry;
    if (pending.phase === "delivering") return false;

    if (pending.phase === "generating") {
      const stopping = onCancelRunningPrompt(ticketId);
      if (stopping && pendingAutomationsRef.current.has(ticketId)) {
        store.updateRun(pending.runId, {
          summary: "Stopping the local run.",
          error: null,
        });
      }
      return stopping;
    }

    try {
      const snapshot = await invoke<WorkQueueSnapshot>("cancel_work_item", {
        ticketId,
      });
      const current = pendingAutomationsRef.current.get(ticketId);
      if (!current || current.phase !== "queued") return false;
      pendingAutomationsRef.current.delete(ticketId);
      if (pending.cause !== "manual") {
        store.skipAutomationOccurrence(
          automation.id,
          pending.scheduledFor,
        );
      }
      store.updateRun(pending.runId, {
        status: "cancelled",
        summary: "Queued run cancelled before it started.",
        error: null,
        completedAt: Date.now(),
      });
      acceptWorkQueue(snapshot);
      return true;
    } catch {
      const current = pendingAutomationsRef.current.get(ticketId);
      if (current?.phase === "generating") {
        return onCancelRunningPrompt(ticketId);
      }
      return false;
    }
  }, [
    acceptWorkQueue,
    onCancelRunningPrompt,
    store.skipAutomationOccurrence,
    store.state.runs,
    store.updateRun,
  ]);

  useEffect(() => {
    const tryLaunch = () => {
      const queuedIds = new Set(workQueueRef.current.items.map((item) => item.id));
      for (const [ticketId, pending] of pendingAutomationsRef.current) {
        if (
          !pending.launched
          && !queuedIds.has(ticketId)
          && Date.now() - pending.enqueuedAt >= 2_000
        ) {
          pendingAutomationsRef.current.delete(ticketId);
          if (pending.automation.trigger !== "manual") {
            scheduledRetryAfterRef.current.set(
              pending.automation.id,
              Date.now() + 60_000,
            );
          }
          store.updateRun(pending.runId, {
            status: "failed",
            summary: "The local queue released this run before it started.",
            error: "The automation reservation expired or was cancelled before the worker claimed it.",
            completedAt: Date.now(),
          });
        }
      }
      const working = workQueueRef.current.items.find(
        (item) => item.runtimeState === "working",
      );
      if (!working) return;
      const pending = pendingAutomationsRef.current.get(working.id);
      if (!pending || pending.launched) return;

      const accepted = onLaunchPrompt(pending.prompt, {
        background: true,
        workTicketId: working.id,
        onlineAccess: pending.onlineAccess,
        onComplete: (outcome) => {
          // Native generation owns claimed tickets. This is only a fallback
          // for a synchronous claim/start failure, where the reservation is
          // still unclaimed and therefore safe for the webview to remove.
          void invoke("cancel_work_item", { ticketId: working.id }).catch(() => {});
          if (outcome.status !== "completed" || pending.automation.output === "chat") {
            pendingAutomationsRef.current.delete(working.id);
            if (outcome.status === "cancelled" && pending.cause !== "manual") {
              store.skipAutomationOccurrence(
                pending.automation.id,
                pending.scheduledFor,
              );
            }
            const retryScheduled =
              outcome.status === "failed"
              && pending.cause !== "manual"
              && pending.retryAttempt < 1;
            if (retryScheduled) {
              retryJobsRef.current.set(pending.automation.id, {
                runAfter: Date.now() + 60_000,
                cause: pending.cause,
                scheduledFor: pending.scheduledFor,
                attempt: pending.retryAttempt + 1,
              });
            } else if (outcome.status === "completed") {
              retryJobsRef.current.delete(pending.automation.id);
            }
            store.updateRun(pending.runId, {
              status: outcome.status,
              summary:
                outcome.status === "completed"
                  ? runResultSummary(outcome.result, pending.summary)
                  : outcome.status === "cancelled"
                    ? "Run cancelled before completion."
                    : outcome.status === "needs_attention"
                      ? "Run paused because it needs setup or approval."
                      : retryScheduled
                        ? "Run failed; GreenCube will retry it once in about a minute."
                        : "Run failed before it could complete.",
              error: outcome.error ?? null,
              completedAt: Date.now(),
              conversationId: outcome.conversationId,
            });
            return;
          }

          store.updateRun(pending.runId, {
            summary: `Delivering result to ${pending.automation.output}.`,
            conversationId: outcome.conversationId,
          });
          pending.phase = "delivering";
          void invoke<AutomationDeliveryResult>("deliver_automation_output", {
            request: {
              output: pending.automation.output,
              deliveryAgentId: pending.automation.deliveryAgentId,
              automationName: pending.automation.name,
              result: outcome.result ?? "",
            },
          }).then((delivery) => {
            pendingAutomationsRef.current.delete(working.id);
            retryJobsRef.current.delete(pending.automation.id);
            store.updateRun(pending.runId, {
              status: "completed",
              summary: `${delivery.detail} ${runResultSummary(outcome.result, pending.summary)}`,
              error: null,
              completedAt: Date.now(),
              conversationId: outcome.conversationId,
            });
          }).catch((error) => {
            pendingAutomationsRef.current.delete(working.id);
            store.updateRun(pending.runId, {
              status: "needs_attention",
              summary: `The result was generated, but ${pending.automation.output} delivery failed.`,
              error: `${String(error).replace(/^Error:\s*/, "")} The generated result is still available in Chats.`,
              completedAt: Date.now(),
              conversationId: outcome.conversationId,
            });
          });
        },
      });
      if (accepted) {
        pending.launched = true;
        pending.phase = "generating";
        store.startRun(pending.runId);
      } else if (Date.now() - pending.lastKeepAliveAt >= 15_000) {
        pending.lastKeepAliveAt = Date.now();
        void invoke("keep_work_item_alive", { ticketId: working.id }).catch((error) => {
          if (pending.launched) return;
          pendingAutomationsRef.current.delete(working.id);
          if (pending.automation.trigger !== "manual") {
            scheduledRetryAfterRef.current.set(
              pending.automation.id,
              Date.now() + 60_000,
            );
          }
          store.updateRun(pending.runId, {
            status: "failed",
            summary: "The queued run lost its local execution lease.",
            error: String(error),
            completedAt: Date.now(),
          });
        });
      }
    };
    tryLaunch();
    const timer = window.setInterval(tryLaunch, 500);
    return () => window.clearInterval(timer);
  }, [
    onLaunchPrompt,
    store.skipAutomationOccurrence,
    store.startRun,
    store.updateRun,
    workQueue,
  ]);

  useEffect(() => {
    const checkSchedules = () => {
      const activeIds = new Set(
        [
          ...reservingAutomationIdsRef.current,
          ...[...pendingAutomationsRef.current.values()].map(
            (pending) => pending.automation.id,
          ),
        ],
      );
      const timestamp = Date.now();
      for (const [automationId, retry] of retryJobsRef.current) {
        if (retry.runAfter > timestamp || activeIds.has(automationId)) continue;
        const automation = store.state.automations.find(
          (item) => item.id === automationId,
        );
        if (
          !automation
          || (!automation.enabled && automation.trigger !== "once")
        ) {
          retryJobsRef.current.delete(automationId);
          continue;
        }
        if (
          runAutomation(
            automation,
            retry.cause,
            retry.scheduledFor,
            retry.attempt,
          )
        ) {
          retryJobsRef.current.delete(automationId);
          activeIds.add(automationId);
        }
      }
      const pendingIds = new Set([
        ...activeIds,
        ...retryJobsRef.current.keys(),
      ]);
      const due = store.state.automations
        .map((automation) => ({
          automation,
          scheduledFor: automationDueAt(automation, timestamp),
        }))
        .filter(
          ({ automation, scheduledFor }) =>
            scheduledFor !== null
            && !pendingIds.has(automation.id)
            && (scheduledRetryAfterRef.current.get(automation.id) ?? 0) <= timestamp,
        );
      for (const item of due.slice(0, 10)) {
        if (item.scheduledFor === null) continue;
        runAutomation(
          item.automation,
          isCatchUpRun(item.scheduledFor, timestamp) ? "catch-up" : "scheduled",
          item.scheduledFor,
        );
      }
    };
    const initialTimer = window.setTimeout(checkSchedules, 1200);
    const interval = window.setInterval(checkSchedules, 30_000);
    return () => {
      window.clearTimeout(initialTimer);
      window.clearInterval(interval);
    };
  }, [store.state.automations, runAutomation]);

  return (
    <div className="flex h-full min-h-0 flex-col bg-[var(--cream)]">
      {/* Border spans the window, contents align to the same column as the
          page below (WbPage's max-w-[1600px] + matching padding). Code is the
          exception: it's an editor, so it stays edge-to-edge and its own
          header uses px-6, which this matches. */}
      {!chromeless && <header className="shrink-0 border-b border-[var(--divider)]">
        <div className={`mx-auto flex h-14 w-full items-center gap-3 ${view === "code" ? "max-w-none px-6" : "max-w-[1600px] px-6 min-[900px]:px-8"}`}>
          <div className="flex shrink-0 items-center gap-2.5">
            <div className="flex h-[32px] w-[32px] shrink-0 items-center justify-center rounded-xl bg-[var(--ink-rich)] text-white"><Boxes size={15} /></div>
            <span className="hidden text-[15px] text-ink min-[880px]:block" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{t("Workbench")}</span>
          </div>
          <div className="mx-1 hidden h-5 w-px shrink-0 bg-[var(--divider)] min-[880px]:block" />
          <WorkbenchTabs
            view={view}
            badges={{ agents: store.state.agents.length, automations: store.state.automations.length }}
            onNavigate={navigate}
          />
          <span className="ml-auto hidden text-[10.5px] text-ink-faint min-[760px]:block">
            {t("Access is chosen per task")}
          </span>
        </div>
      </header>}

      {store.storageError && (
        <div role="alert" className="flex items-center justify-between gap-3 border-b border-[var(--danger-border)] bg-[var(--danger-bg)] px-6 py-3 text-[12px] text-[var(--danger-strong)]">
          <span>{store.storageError}</span>
          <WbButton variant="secondary" onClick={store.retrySave}>{t("Retry save")}</WbButton>
        </div>
      )}
      <main className="no-scrollbar min-h-0 flex-1 overflow-y-auto">
        <Suspense fallback={<div role="status" className="p-8 text-[13px] text-ink-soft">{t("Opening…")}</div>}>
        {view === "overview" && (
          <Overview
            agents={store.state.agents}
            automations={store.state.automations}
            runs={store.state.runs}
            codeProjectFolder={store.state.codeProjectFolder}
            workQueue={workQueue}
            agentRuntime={agentRuntime}
            onNavigate={navigate}
            onRunAutomation={(automation) => runAutomation(automation)}
            onCancelAutomation={cancelAutomation}
          />
        )}
        {view === "agents" && (
          <AgentsView
            agents={store.state.agents}
            onCreate={store.createAgent}
            onUpdate={store.updateAgent}
            onDelete={store.deleteAgent}
            onOpenWorkspace={(folder) => {
              store.setCodeProjectFolder(folder);
              navigate("code");
            }}
          />
        )}
        {view === "automations" && (
          <AutomationsView
            automations={store.state.automations}
            agents={store.state.agents}
            runs={store.state.runs}
            onCreate={store.createAutomation}
            onUpdate={store.updateAutomation}
            onDelete={store.deleteAutomation}
            onToggle={store.toggleAutomation}
            onRun={(automation) => runAutomation(automation)}
            onCancel={cancelAutomation}
            onOpenChats={onOpenChats}
          />
        )}
        {codeLoaded ? (
          <div className={view === "code" ? "h-full min-h-0" : "hidden"}>
            <Suspense
              fallback={
                <div className="flex h-full flex-col items-center justify-center gap-3 bg-[var(--cream)]">
                  <div className="animate-wb-item flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--accent-tint)] text-[var(--accent-ink)]">
                    <Code2 size={21} strokeWidth={1.8} />
                  </div>
                  <div className="animate-wb-item text-[12px] text-ink-soft" style={stagger(1)}>{t("Opening the code workspace…")}</div>
                </div>
              }
            >
              <CodeWorkspace
                projectFolder={store.state.codeProjectFolder}
                recentFolders={store.state.codeRecentFolders}
                openFolderRequest={openFolderRequest}
                activeFileName={store.state.codeActiveFileName}
                onSetProjectFolder={store.setCodeProjectFolder}
                onSetActiveFileName={store.setCodeActiveFileName}
                initialDraft={codeDraft}
                onInitialDraftConsumed={onCodeDraftConsumed}
              />
            </Suspense>
          </div>
        ) : null}
        </Suspense>
      </main>
    </div>
  );
}
