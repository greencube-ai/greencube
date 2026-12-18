import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Activity,
  CheckCircle2,
  Circle,
  Clock3,
  Code2,
  FolderCode,
  GitBranch,
  LoaderCircle,
  Play,
  RefreshCw,
  RotateCcw,
  Sparkles,
  StopCircle,
  Terminal,
  TriangleAlert,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import type { WorkbenchAgent } from "../../workbench/types";
import { codePromptNeedsOnline, researchCodeReferences } from "../../workbench/codeOnline";
import ConfirmDialog from "../ConfirmDialog";
import { WbButton, wbInputClass } from "./WorkbenchUi";
import { t } from "../../i18n";

const MAX_OUTPUT_PREVIEW_CHARS = 8_000;
const MAX_VALIDATION_LOG_PREVIEW_CHARS = 6_000;
const MAX_VISIBLE_ACTIVITY = 12;
const MAX_VISIBLE_PRIOR_CHECKS = 5;
const MAX_CHECKPOINT_PATCH_PREVIEW_CHARS = 20_000;

export type CodingAgentRuntimeState =
  | "waiting"
  | "working"
  | "stopping"
  | "completed"
  | "unverified"
  | "error"
  | "stopped";

export interface CodingAgentPlannedFile {
  fileName: string;
  language: string;
  brief: string;
  /** Lines added and removed once this file is written; 0 before that. */
  added?: number;
  removed?: number;
}

export interface CodingAgentActivity {
  kind: string;
  message: string;
  timestampMs: number;
}

export type CodingAgentVerificationState =
  | "running"
  | "passed"
  | "failed"
  | "skipped"
  | "stopped"
  | "timed_out";

export interface CodingAgentVerificationCheck {
  cycle: number;
  maxCycles: number;
  task: string;
  command: string;
  state: CodingAgentVerificationState;
  code: number | null;
  logTail: string;
  outputChars: number;
  durationMs: number | null;
}

export interface CodingAgentSessionSnapshot {
  agentId: string;
  jobId: string;
  source: string;
  runtimeState: CodingAgentRuntimeState;
  prompt: string;
  workspacePath: string;
  phase: string;
  plannedFiles: CodingAgentPlannedFile[];
  currentFile: string | null;
  completedFiles: number;
  totalFiles: number;
  outputPreview: string;
  outputChars: number;
  filesChanged: string[];
  /** Manual mode: prepared changes waiting to be accepted. */
  pendingReview?: { id: string; files: { fileName: string; isNew: boolean }[] } | null;
  message: string;
  queuePosition: number;
  queuedAtMs: number;
  startedAtMs: number | null;
  updatedAtMs: number;
  activity: CodingAgentActivity[];
  verificationChecks: CodingAgentVerificationCheck[];
  repairAttempt: number;
  maxRepairAttempts: number;
  repairDiagnostic: string | null;
}

interface CodingAgentCheckpoint {
  id: string;
  commitId: string;
  label: string;
  createdAt: string;
  fileCount: number;
}

interface CodingAgentCheckpointDiff {
  fromCheckpointId: string | null;
  toCheckpointId: string | null;
  files: string[];
  patch: string;
  truncated: boolean;
}

interface CodingAgentCheckpointRestore {
  restoredCheckpointId: string;
  safetyCheckpoint: CodingAgentCheckpoint;
  filesRestored: number;
  filesRemoved: number;
}

export interface CodingAgentOutputEvent {
  agentId: string;
  jobId: string;
  fileName: string | null;
  chunk: string;
  outputChars: number;
}

export interface CodingAgentValidationOutputEvent {
  agentId: string;
  jobId: string;
  cycle: number;
  task: string;
  stream: string;
  chunk: string;
  outputChars: number;
}

interface StartCodingAgentTaskResult {
  session: CodingAgentSessionSnapshot;
  queuePosition: number;
}

interface CodingWorkQueueSnapshot {
  revision: number;
  items: Array<{
    id: string;
    runtimeState: "waiting" | "working";
    queuePosition: number;
    startedAtMs: number | null;
  }>;
}

type DisplayState = CodingAgentRuntimeState | "ready";

function cleanError(cause: unknown): string {
  return String(cause).replace(/^Error:\s*/, "");
}

function isActiveState(state: CodingAgentRuntimeState | undefined): boolean {
  return state === "waiting" || state === "working" || state === "stopping";
}

function formatDuration(milliseconds: number): string {
  const seconds = Math.max(0, Math.floor(milliseconds / 1_000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes}m ${seconds % 60}s`;
  const hours = Math.floor(minutes / 60);
  return `${hours}h ${minutes % 60}m`;
}

function formatActivityTime(timestampMs: number): string {
  return new Date(timestampMs).toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

function phaseLabel(phase: string): string {
  if (!phase.trim()) return "Preparing";
  return phase
    .replace(/[-_]+/g, " ")
    .replace(/\b\w/g, (character) => character.toUpperCase());
}

function boundedCharacterTail(value: string, maximum: number): string {
  const characters = Array.from(value);
  return characters.length <= maximum
    ? value
    : characters.slice(-maximum).join("");
}

function boundedPatchPreview(value: string): { content: string; truncated: boolean } {
  if (value.length <= MAX_CHECKPOINT_PATCH_PREVIEW_CHARS) {
    return { content: value, truncated: false };
  }
  return {
    content: `${value.slice(0, MAX_CHECKPOINT_PATCH_PREVIEW_CHARS)}\n\n… Diff preview truncated in the app.`,
    truncated: true,
  };
}

function formatCheckpointTime(value: string): string {
  const date = new Date(value);
  if (Number.isNaN(date.getTime())) return value || "Unknown time";
  return date.toLocaleString([], {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

function verificationStateLabel(state: CodingAgentVerificationState): string {
  return state === "timed_out" ? "Timed out" : phaseLabel(state);
}

function verificationStateClass(state: CodingAgentVerificationState): string {
  if (state === "passed") {
    return "bg-[var(--success-bg)] text-[var(--success-ink)]";
  }
  if (state === "failed" || state === "timed_out") {
    return "bg-[var(--danger-bg)] text-[var(--danger-strong)]";
  }
  if (state === "running") {
    return "bg-[var(--accent-tint)] text-[var(--accent-ink)]";
  }
  return "bg-[var(--surface-sunken)] text-ink-soft";
}

function acceptNewerSession(
  current: CodingAgentSessionSnapshot | null,
  incoming: CodingAgentSessionSnapshot,
): CodingAgentSessionSnapshot {
  if (!current || current.agentId !== incoming.agentId) return incoming;
  if (current.jobId !== incoming.jobId) {
    return incoming.queuedAtMs >= current.queuedAtMs ? incoming : current;
  }
  if (incoming.updatedAtMs > current.updatedAtMs) return incoming;
  if (
    incoming.updatedAtMs === current.updatedAtMs
    && incoming.outputChars >= current.outputChars
  ) {
    return incoming;
  }
  return current;
}

function RuntimePill({
  state,
  queuePosition,
}: {
  state: DisplayState;
  queuePosition?: number;
}) {
  const styles: Record<DisplayState, string> = {
    ready: "bg-[var(--success-bg)] text-[var(--success-ink)]",
    waiting: "bg-[var(--info-bg)] text-[var(--info)]",
    working: "bg-[var(--accent-tint)] text-[var(--accent-ink)]",
    stopping: "bg-[var(--danger-bg)] text-[var(--danger-strong)]",
    completed: "bg-[var(--success-bg)] text-[var(--success-ink)]",
    unverified: "bg-[var(--info-bg)] text-[var(--info)]",
    error: "bg-[var(--danger-bg)] text-[var(--danger-strong)]",
    stopped: "bg-[var(--surface-sunken)] text-ink-soft",
  };
  const label = state === "waiting" && (queuePosition ?? 0) > 0
    ? `Waiting #${queuePosition}`
    : state === "ready"
      ? "Ready"
      : phaseLabel(state);

  return (
    <span
      role="status"
      className={`inline-flex min-w-[72px] items-center justify-center rounded-full px-2.5 py-1 text-[10px] font-semibold ${styles[state]}`}
    >
      {label}
    </span>
  );
}

function ActivityDot({ kind }: { kind: string }) {
  const normalized = kind.toLowerCase();
  const className = normalized.includes("error")
    ? "bg-[var(--danger)]"
    : normalized.includes("complete")
      ? "bg-[var(--success)]"
      : normalized.includes("unverified")
        ? "bg-[var(--info)]"
        : normalized.includes("stop")
          ? "bg-ink-faint"
          : normalized.includes("wait")
            ? "bg-[var(--info)]"
            : "bg-[var(--accent)]";
  return <span className={`mt-1.5 h-2 w-2 shrink-0 rounded-full ${className}`} />;
}

export default function CodingAgentConsole({
  agent,
  onOpenWorkspace,
  compact = false,
  embedded = false,
  allowCheckpointRestore = false,
  restoreHostBusy = false,
  onWorkspaceRestoreStateChange,
  onBeforeWorkspaceRestore,
  onWorkspaceRestored,
}: {
  agent: Pick<WorkbenchAgent, "id" | "name" | "workspacePath">;
  onOpenWorkspace: (folder: string) => void;
  compact?: boolean;
  embedded?: boolean;
  allowCheckpointRestore?: boolean;
  restoreHostBusy?: boolean;
  onWorkspaceRestoreStateChange?: (restoring: boolean) => void;
  onBeforeWorkspaceRestore?: (folder: string) => Promise<void>;
  onWorkspaceRestored?: (folder: string) => Promise<void> | void;
}) {
  const [session, setSession] = useState<CodingAgentSessionSnapshot | null>(null);
  const [prompt, setPrompt] = useState("");
  const [loading, setLoading] = useState(true);
  const [starting, setStarting] = useState(false);
  const [pendingOnlineTask, setPendingOnlineTask] = useState<string | null>(null);
  const [onlineResearchBusy, setOnlineResearchBusy] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [error, setError] = useState("");
  const [nowMs, setNowMs] = useState(Date.now());
  const lastQueueRevision = useRef(-1);
  const [checkpointHistoryOpen, setCheckpointHistoryOpen] = useState(false);
  const [checkpoints, setCheckpoints] = useState<CodingAgentCheckpoint[]>([]);
  const [checkpointsLoading, setCheckpointsLoading] = useState(false);
  const [checkpointDiffLoading, setCheckpointDiffLoading] = useState(false);
  const [checkpointDiff, setCheckpointDiff] = useState<CodingAgentCheckpointDiff | null>(null);
  const [selectedCheckpointId, setSelectedCheckpointId] = useState<string | null>(null);
  const [pendingRestore, setPendingRestore] = useState<CodingAgentCheckpoint | null>(null);
  const [restoringCheckpointId, setRestoringCheckpointId] = useState<string | null>(null);
  const [checkpointError, setCheckpointError] = useState("");
  const [checkpointMessage, setCheckpointMessage] = useState("");
  const checkpointListEpoch = useRef(0);
  const checkpointDiffEpoch = useRef(0);
  const restoreInFlight = useRef(false);
  const activeAgentIdRef = useRef(agent.id);
  activeAgentIdRef.current = agent.id;

  useEffect(() => {
    let cancelled = false;
    const unsubs: Array<() => void> = [];
    setSession(null);
    setLoading(true);
    setStarting(false);
    setPendingOnlineTask(null);
    setOnlineResearchBusy(false);
    setStopping(false);
    setError("");
    lastQueueRevision.current = -1;
    checkpointListEpoch.current += 1;
    checkpointDiffEpoch.current += 1;
    setCheckpointHistoryOpen(false);
    setCheckpoints([]);
    setCheckpointsLoading(false);
    setCheckpointDiffLoading(false);
    setCheckpointDiff(null);
    setSelectedCheckpointId(null);
    setPendingRestore(null);
    setRestoringCheckpointId(null);
    setCheckpointError("");
    setCheckpointMessage("");

    const registerSession = listen<CodingAgentSessionSnapshot>(
      "coding-agent-session",
      (event) => {
        if (cancelled || event.payload.agentId !== agent.id) return;
        setSession((current) => acceptNewerSession(current, event.payload));
        setStopping(event.payload.runtimeState === "stopping");
        setLoading(false);
      },
    )
      .then((unsubscribe) => {
        if (cancelled) unsubscribe();
        else unsubs.push(unsubscribe);
      })
      .catch(() => {});

    const registerOutput = listen<CodingAgentOutputEvent>(
      "coding-agent-output",
      (event) => {
        const payload = event.payload;
        if (cancelled || payload.agentId !== agent.id) return;
        setSession((current) => {
          if (!current || current.jobId !== payload.jobId) return current;
          if (!isActiveState(current.runtimeState)) return current;
          if (
            payload.fileName
            && current.currentFile
            && payload.fileName !== current.currentFile
          ) return current;
          if (payload.outputChars <= current.outputChars) return current;
          const unseenCharacters = payload.outputChars - current.outputChars;
          const chunkCharacters = Array.from(payload.chunk);
          const newChunk = unseenCharacters < chunkCharacters.length
            ? chunkCharacters.slice(-unseenCharacters).join("")
            : payload.chunk;
          return {
            ...current,
            currentFile: payload.fileName || current.currentFile,
            outputPreview: `${current.outputPreview}${newChunk}`.slice(
              -MAX_OUTPUT_PREVIEW_CHARS,
            ),
            outputChars: payload.outputChars,
          };
        });
      },
    )
      .then((unsubscribe) => {
        if (cancelled) unsubscribe();
        else unsubs.push(unsubscribe);
      })
      .catch(() => {});

    const registerValidationOutput = listen<CodingAgentValidationOutputEvent>(
      "coding-agent-validation-output",
      (event) => {
        const payload = event.payload;
        if (cancelled || payload.agentId !== agent.id) return;
        setSession((current) => {
          if (!current || current.jobId !== payload.jobId) return current;
          const checks = current.verificationChecks ?? [];
          let checkIndex = -1;
          for (let index = checks.length - 1; index >= 0; index -= 1) {
            if (
              checks[index].cycle === payload.cycle
              && checks[index].task === payload.task
            ) {
              checkIndex = index;
              break;
            }
          }
          if (checkIndex < 0) return current;

          const check = checks[checkIndex];
          if (payload.outputChars <= check.outputChars) return current;
          const unseenCharacters = payload.outputChars - check.outputChars;
          const chunkCharacters = Array.from(payload.chunk);
          const newChunk = unseenCharacters < chunkCharacters.length
            ? chunkCharacters.slice(-unseenCharacters).join("")
            : payload.chunk;
          const nextChecks = [...checks];
          nextChecks[checkIndex] = {
            ...check,
            logTail: boundedCharacterTail(
              `${check.logTail}${newChunk}`,
              MAX_VALIDATION_LOG_PREVIEW_CHARS,
            ),
            outputChars: payload.outputChars,
          };
          return {
            ...current,
            verificationChecks: nextChecks,
          };
        });
      },
    )
      .then((unsubscribe) => {
        if (cancelled) unsubscribe();
        else unsubs.push(unsubscribe);
      })
      .catch(() => {});

    const registerQueue = listen<CodingWorkQueueSnapshot>(
      "work-queue-status",
      (event) => {
        if (cancelled) return;
        if (event.payload.revision < lastQueueRevision.current) return;
        lastQueueRevision.current = event.payload.revision;
        setSession((current) => {
          if (!current || !isActiveState(current.runtimeState)) return current;
          const item = event.payload.items.find((candidate) => candidate.id === current.jobId);
          if (!item) return current;
          if (current.runtimeState === "stopping") return current;
          return {
            ...current,
            runtimeState: item.runtimeState,
            queuePosition: item.queuePosition,
            startedAtMs: item.startedAtMs ?? current.startedAtMs,
            phase:
              item.runtimeState === "working" && current.phase === "queued"
                ? "starting"
                : current.phase,
          };
        });
      },
    )
      .then((unsubscribe) => {
        if (cancelled) unsubscribe();
        else unsubs.push(unsubscribe);
      })
      .catch(() => {});

    void Promise.all([
      registerSession,
      registerOutput,
      registerValidationOutput,
      registerQueue,
    ]).then(() => {
      if (cancelled) return;
      void invoke<CodingAgentSessionSnapshot[]>("get_coding_agent_sessions")
        .then((sessions) => {
          if (cancelled) return;
          const matching = sessions.find((item) => item.agentId === agent.id) ?? null;
          if (matching) {
            setSession((current) => acceptNewerSession(current, matching));
            setStopping(matching.runtimeState === "stopping");
          }
        })
        .catch((cause) => {
          if (!cancelled) setError(cleanError(cause));
        })
        .finally(() => {
          if (!cancelled) setLoading(false);
        });
    });

    return () => {
      cancelled = true;
      for (const unsubscribe of unsubs) unsubscribe();
    };
  }, [agent.id]);

  const active = isActiveState(session?.runtimeState);
  useEffect(() => {
    if (!active) return;
    setNowMs(Date.now());
    const timer = window.setInterval(() => setNowMs(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [active, session?.jobId]);

  const workspacePath = session?.workspacePath || agent.workspacePath || "";
  const displayState: DisplayState = session?.runtimeState ?? "ready";
  const plannedFiles = session?.plannedFiles ?? [];
  const completedFiles = Math.min(
    session?.completedFiles ?? 0,
    session?.totalFiles || plannedFiles.length,
  );
  const totalFiles = session?.totalFiles || plannedFiles.length;
  const outputPreview = (session?.outputPreview ?? "").slice(-MAX_OUTPUT_PREVIEW_CHARS);
  const recentActivity = useMemo(
    () => (session?.activity ?? []).slice(-MAX_VISIBLE_ACTIVITY).reverse(),
    [session?.activity],
  );
  const verificationChecks = session?.verificationChecks ?? [];
  const currentVerificationCheck =
    verificationChecks[verificationChecks.length - 1] ?? null;
  const priorVerificationChecks = verificationChecks
    .slice(0, -1)
    .slice(-MAX_VISIBLE_PRIOR_CHECKS)
    .reverse();
  const verificationLog = boundedCharacterTail(
    currentVerificationCheck?.logTail ?? "",
    MAX_VALIDATION_LOG_PREVIEW_CHARS,
  );
  const repairDiagnostic = boundedCharacterTail(
    session?.repairDiagnostic ?? "",
    1_200,
  );
  const selectedCheckpoint = checkpoints.find(
    (checkpoint) => checkpoint.id === selectedCheckpointId,
  ) ?? null;
  const checkpointPatchPreview = boundedPatchPreview(checkpointDiff?.patch ?? "");
  const elapsedFrom = session?.startedAtMs ?? session?.queuedAtMs ?? null;
  const elapsed = elapsedFrom
    ? formatDuration((active ? nowMs : session?.updatedAtMs ?? nowMs) - elapsedFrom)
    : null;
  const runDisabled =
    !prompt.trim()
    || starting
    || onlineResearchBusy
    || active
    || restoreHostBusy
    || restoringCheckpointId !== null;

  async function runTask(event: FormEvent) {
    event.preventDefault();
    const task = prompt.trim();
    if (
      !task
      || active
      || starting
      || onlineResearchBusy
      || restoreHostBusy
      || restoringCheckpointId !== null
      || restoreInFlight.current
    ) return;
    if (codePromptNeedsOnline(task)) {
      setPendingOnlineTask(task);
      return;
    }
    await startTask(task);
  }

  async function startTask(task: string, referenceContext?: string) {
    setStarting(true);
    setError("");
    try {
      const result = await invoke<StartCodingAgentTaskResult>("start_coding_agent_task", {
        agentId: agent.id,
        prompt: task,
        referenceContext: referenceContext ?? null,
      });
      setSession((current) =>
        acceptNewerSession(current, {
          ...result.session,
          queuePosition: result.queuePosition || result.session.queuePosition,
        }),
      );
      setPrompt("");
    } catch (cause) {
      setError(cleanError(cause));
    } finally {
      setStarting(false);
    }
  }

  async function approveOnlineTask() {
    const task = pendingOnlineTask;
    if (!task || onlineResearchBusy) return;
    setPendingOnlineTask(null);
    setOnlineResearchBusy(true);
    setError("");
    try {
      const referenceContext = await researchCodeReferences(task);
      await startTask(task, referenceContext);
    } catch (cause) {
      setError(cleanError(cause));
    } finally {
      setOnlineResearchBusy(false);
    }
  }

  async function stopTask() {
    if (!active || stopping) return;
    setStopping(true);
    setError("");
    try {
      const next = await invoke<CodingAgentSessionSnapshot>("stop_coding_agent_task", {
        agentId: agent.id,
        jobId: session?.jobId ?? null,
      });
      setSession((current) => acceptNewerSession(current, next));
      setStopping(next.runtimeState === "stopping");
    } catch (cause) {
      setError(cleanError(cause));
      setStopping(false);
    }
  }

  async function loadCheckpointDiff(
    checkpointId: string,
    requestedAgentId = agent.id,
  ) {
    const requestEpoch = ++checkpointDiffEpoch.current;
    setSelectedCheckpointId(checkpointId);
    setCheckpointDiffLoading(true);
    setCheckpointError("");
    try {
      const next = await invoke<CodingAgentCheckpointDiff>(
        "get_coding_agent_checkpoint_diff",
        { agentId: requestedAgentId, checkpointId },
      );
      if (
        activeAgentIdRef.current !== requestedAgentId
        || checkpointDiffEpoch.current !== requestEpoch
      ) return;
      setCheckpointDiff(next);
    } catch (cause) {
      if (
        activeAgentIdRef.current === requestedAgentId
        && checkpointDiffEpoch.current === requestEpoch
      ) {
        setCheckpointDiff(null);
        setCheckpointError(cleanError(cause));
      }
    } finally {
      if (
        activeAgentIdRef.current === requestedAgentId
        && checkpointDiffEpoch.current === requestEpoch
      ) {
        setCheckpointDiffLoading(false);
      }
    }
  }

  async function refreshCheckpointHistory(preferredCheckpointId?: string | null) {
    const requestedAgentId = agent.id;
    const requestEpoch = ++checkpointListEpoch.current;
    setCheckpointsLoading(true);
    setCheckpointError("");
    try {
      const next = await invoke<CodingAgentCheckpoint[]>(
        "list_coding_agent_checkpoints",
        { agentId: requestedAgentId },
      );
      if (
        activeAgentIdRef.current !== requestedAgentId
        || checkpointListEpoch.current !== requestEpoch
      ) return;

      const sorted = [...next].sort((left, right) => {
        const leftTime = new Date(left.createdAt).getTime();
        const rightTime = new Date(right.createdAt).getTime();
        if (Number.isNaN(leftTime) || Number.isNaN(rightTime)) return 0;
        return rightTime - leftTime;
      });
      setCheckpoints(sorted);

      const preferred = preferredCheckpointId
        ? sorted.find((checkpoint) => checkpoint.id === preferredCheckpointId)
        : null;
      const current = selectedCheckpointId
        ? sorted.find((checkpoint) => checkpoint.id === selectedCheckpointId)
        : null;
      const selected = preferred ?? current ?? sorted[0] ?? null;
      setSelectedCheckpointId(selected?.id ?? null);

      if (selected) {
        await loadCheckpointDiff(selected.id, requestedAgentId);
      } else {
        checkpointDiffEpoch.current += 1;
        setCheckpointDiffLoading(false);
        setCheckpointDiff(null);
      }
    } catch (cause) {
      if (
        activeAgentIdRef.current === requestedAgentId
        && checkpointListEpoch.current === requestEpoch
      ) {
        setCheckpoints([]);
        setCheckpointDiff(null);
        setSelectedCheckpointId(null);
        setCheckpointError(cleanError(cause));
      }
    } finally {
      if (
        activeAgentIdRef.current === requestedAgentId
        && checkpointListEpoch.current === requestEpoch
      ) {
        setCheckpointsLoading(false);
      }
    }
  }

  function toggleCheckpointHistory() {
    const opening = !checkpointHistoryOpen;
    setCheckpointHistoryOpen(opening);
    setPendingRestore(null);
    if (opening) {
      void refreshCheckpointHistory();
    }
  }

  function requestCheckpointRestore(checkpoint: CodingAgentCheckpoint) {
    if (
      !allowCheckpointRestore
      || active
      || restoreHostBusy
      || restoringCheckpointId !== null
      || restoreInFlight.current
    ) return;
    setCheckpointError("");
    setCheckpointMessage("");
    setSelectedCheckpointId(checkpoint.id);
    setPendingRestore(checkpoint);
    void loadCheckpointDiff(checkpoint.id);
  }

  async function confirmCheckpointRestore() {
    const checkpoint = pendingRestore;
    const folder = workspacePath;
    if (
      !checkpoint
      || !folder
      || !allowCheckpointRestore
      || active
      || restoreHostBusy
      || restoringCheckpointId !== null
      || restoreInFlight.current
    ) return;

    const requestedAgentId = agent.id;
    restoreInFlight.current = true;
    setPendingRestore(null);
    setRestoringCheckpointId(checkpoint.id);
    setCheckpointError("");
    setCheckpointMessage("");
    checkpointListEpoch.current += 1;
    checkpointDiffEpoch.current += 1;

    try {
      onWorkspaceRestoreStateChange?.(true);
      await onBeforeWorkspaceRestore?.(folder);
      if (activeAgentIdRef.current !== requestedAgentId) return;

      const result = await invoke<CodingAgentCheckpointRestore>(
        "restore_coding_agent_checkpoint",
        {
          agentId: requestedAgentId,
          checkpointId: checkpoint.id,
        },
      );
      let workspaceRefreshError = "";
      try {
        await onWorkspaceRestored?.(folder);
      } catch (cause) {
        workspaceRefreshError = cleanError(cause);
      }

      if (activeAgentIdRef.current !== requestedAgentId) return;
      setCheckpointMessage(
        `Restored ${result.filesRestored} ${result.filesRestored === 1 ? "file" : "files"}`
          + `${result.filesRemoved ? ` and removed ${result.filesRemoved}` : ""}. `
          + `Safety checkpoint “${result.safetyCheckpoint.label || "Before restore"}” was created first.`,
      );
      await refreshCheckpointHistory(result.restoredCheckpointId);
      if (workspaceRefreshError && activeAgentIdRef.current === requestedAgentId) {
        setCheckpointError(
          `The checkpoint was restored, but the open editor could not refresh: ${workspaceRefreshError}`,
        );
      }
    } catch (cause) {
      if (activeAgentIdRef.current === requestedAgentId) {
        setCheckpointError(cleanError(cause));
      }
    } finally {
      try {
        onWorkspaceRestoreStateChange?.(false);
      } catch {
        // The backend restore and local busy guard must always unwind even if
        // a host callback fails while releasing its editor lock.
      }
      restoreInFlight.current = false;
      if (activeAgentIdRef.current === requestedAgentId) {
        setRestoringCheckpointId(null);
      }
    }
  }

  return (
    <section className={`flex min-h-0 flex-col overflow-hidden bg-[var(--surface-card)] ${
      embedded
        ? "h-full rounded-[14px] border border-[var(--border)]"
        : "rounded-[20px] border border-[var(--border)] shadow-xs"
    }`}>
      <header className={`flex shrink-0 items-center gap-3 border-b border-[var(--divider)] ${compact ? "px-4 py-3" : "px-5 py-4"}`}>
        {!embedded ? (
          <>
            <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[var(--accent-tint)] text-[var(--accent-ink)]">
              <Code2 size={17} />
            </div>
            <div className="min-w-0 flex-1">
              <div className="flex items-center gap-2">
                <h3 className="truncate text-[14px] font-semibold text-ink">{agent.name}</h3>
                <span className="text-[10px] text-ink-faint">{t("Project coding agent")}</span>
              </div>
              <div className="mt-0.5 truncate font-mono text-[10px] text-ink-faint" title={workspacePath || undefined}>
                {workspacePath || t("Workspace is being prepared")}
              </div>
            </div>
          </>
        ) : (
          <div className="min-w-0 flex-1">
            <div className="text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">{t("Agent run")}</div>
            <div className="mt-0.5 truncate font-mono text-[9.5px] text-ink-faint" title={workspacePath || undefined}>
              {workspacePath || t("Workspace is being prepared")}
            </div>
          </div>
        )}
        {loading ? (
          <span className="flex items-center gap-1.5 text-[10px] text-ink-faint">
            <LoaderCircle size={12} className="animate-spin" /> {t("Loading")}
          </span>
        ) : (
          <RuntimePill state={displayState} queuePosition={session?.queuePosition} />
        )}
        <WbButton
          variant="secondary"
          onClick={() => workspacePath && onOpenWorkspace(workspacePath)}
          disabled={!workspacePath || restoreHostBusy || restoringCheckpointId !== null}
          className="h-[32px] text-[11px]"
        >
          <FolderCode size={13} /> {t("Open files")}
        </WbButton>
        <WbButton
          variant={checkpointHistoryOpen ? "secondary" : "quiet"}
          onClick={toggleCheckpointHistory}
          disabled={!workspacePath}
          className="h-[32px] text-[11px]"
        >
          <GitBranch size={13} /> {checkpointHistoryOpen ? t("Hide history") : t("History")}
        </WbButton>
      </header>

      <div className={`grid min-h-0 flex-1 ${compact ? "grid-cols-1 overflow-y-auto" : "lg:grid-cols-[minmax(0,1.6fr)_minmax(260px,0.7fr)]"}`}>
        <div className={`min-w-0 ${compact ? "" : "border-r border-[var(--divider)]"}`}>
          <form onSubmit={runTask} className={`border-b border-[var(--divider)] ${compact ? "p-4" : "p-5"}`}>
            <div className="flex items-center justify-between gap-3">
              <label htmlFor={`coding-agent-prompt-${agent.id}`} className="text-[12px] font-semibold text-ink">
                {t("Give this agent a project task")}
              </label>
              {active && (
                <span className="text-[10px] text-ink-faint">
                  {t("Finish or stop the current task before starting another.")}
                </span>
              )}
            </div>
            <textarea
              id={`coding-agent-prompt-${agent.id}`}
              value={prompt}
              onChange={(event) => setPrompt(event.target.value)}
              placeholder={t("Build a complete feature, fix a bug across the project, or run a focused refactor…")}
              rows={compact ? 3 : 4}
              disabled={starting || onlineResearchBusy || active || restoreHostBusy || restoringCheckpointId !== null}
              className={`${wbInputClass} mt-2 resize-none leading-5`}
            />
            <div className="mt-3 flex items-center justify-between gap-3">
              <span className="min-w-0 truncate text-[10px] text-ink-faint">
                {t("Tasks use the shared local queue and change files only after a complete plan succeeds.")}
              </span>
              <div className="flex shrink-0 items-center gap-2">
                {active && (
                  <WbButton
                    variant="danger"
                    onClick={() => void stopTask()}
                    disabled={stopping || session?.runtimeState === "stopping"}
                    className="h-[32px] text-[11px]"
                  >
                    {stopping || session?.runtimeState === "stopping" ? (
                      <LoaderCircle size={13} className="animate-spin" />
                    ) : (
                      <StopCircle size={13} />
                    )}
                    {stopping || session?.runtimeState === "stopping" ? t("Stopping…") : t("Stop")}
                  </WbButton>
                )}
                <WbButton
                  type="submit"
                  disabled={runDisabled}
                  className="h-[32px] text-[11px]"
                >
                  {starting || onlineResearchBusy ? <LoaderCircle size={13} className="animate-spin" /> : <Play size={12} />}
                  {onlineResearchBusy ? t("Researching…") : starting ? t("Queueing…") : t("Run")}
                </WbButton>
              </div>
            </div>
          </form>

          {error && (
            <div className="mx-4 mt-4 flex items-start gap-2 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--danger-strong)]">
              <TriangleAlert size={13} className="mt-0.5 shrink-0" />
              {error}
            </div>
          )}

          <div className={`space-y-4 ${compact ? "p-4" : "p-5"}`}>
            <div className="grid grid-cols-2 gap-2 sm:grid-cols-4">
              <div className="rounded-xl bg-[var(--surface-sunken)] px-3 py-2.5">
                <div className="text-[10px] uppercase tracking-[0.08em] text-ink-faint">{t("State")}</div>
                <div className="mt-1 text-[11px] font-medium text-ink">{phaseLabel(displayState)}</div>
              </div>
              <div className="rounded-xl bg-[var(--surface-sunken)] px-3 py-2.5">
                <div className="text-[10px] uppercase tracking-[0.08em] text-ink-faint">{t("Phase")}</div>
                <div className="mt-1 truncate text-[11px] font-medium text-ink">{session ? phaseLabel(session.phase) : t("Ready")}</div>
              </div>
              <div className="rounded-xl bg-[var(--surface-sunken)] px-3 py-2.5">
                <div className="text-[10px] uppercase tracking-[0.08em] text-ink-faint">{t("Files")}</div>
                <div className="mt-1 text-[11px] font-medium text-ink">{completedFiles}/{totalFiles || "—"} prepared</div>
              </div>
              <div className="rounded-xl bg-[var(--surface-sunken)] px-3 py-2.5">
                <div className="text-[10px] uppercase tracking-[0.08em] text-ink-faint">{t("Elapsed")}</div>
                <div className="mt-1 text-[11px] font-medium text-ink">{elapsed ?? "—"}</div>
              </div>
            </div>

            {session?.prompt && (
              <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5">
                <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                  <Sparkles size={10} /> {t("Current task")}
                </div>
                <p className="mt-1.5 whitespace-pre-wrap text-[10.5px] leading-4 text-ink-soft">{session.prompt}</p>
              </div>
            )}

            {plannedFiles.length > 0 && (
              <div>
                <div className="mb-2 flex items-center justify-between">
                  <div className="flex items-center gap-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                    <CheckCircle2 size={11} /> {t("Project plan")}
                  </div>
                  <span className="text-[10px] text-ink-faint">{completedFiles}/{totalFiles} prepared</span>
                </div>
                <div className="overflow-hidden rounded-xl border border-[var(--border)]">
                  {plannedFiles.map((file, index) => {
                    const prepared = index < completedFiles;
                    const current = session?.currentFile === file.fileName && active;
                    return (
                      <div
                        key={`${file.fileName}-${index}`}
                        className={`flex items-start gap-2.5 border-b border-[var(--divider)] px-3 py-2.5 last:border-0 ${current ? "bg-[var(--accent-tint)]" : "bg-[var(--surface-card)]"}`}
                      >
                        {prepared ? (
                          <CheckCircle2 size={13} className="mt-0.5 shrink-0 text-[var(--success)]" />
                        ) : current ? (
                          <LoaderCircle size={13} className="mt-0.5 shrink-0 animate-spin text-[var(--accent-ink)]" />
                        ) : (
                          <Circle size={13} className="mt-0.5 shrink-0 text-ink-faint" />
                        )}
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-2">
                            <span className="truncate font-mono text-[10.5px] font-medium text-ink">{file.fileName}</span>
                            <span className="shrink-0 text-[10px] text-ink-faint">{file.language}</span>
                          </div>
                          {file.brief && <div className="mt-0.5 truncate text-[10px] text-ink-faint">{file.brief}</div>}
                        </div>
                        {current && <span className="shrink-0 text-[10px] font-medium text-[var(--accent-ink)]">{t("Writing")}</span>}
                      </div>
                    );
                  })}
                </div>
              </div>
            )}

            {(currentVerificationCheck || repairDiagnostic) && (
              <div className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-card)]">
                <div className="flex min-h-10 items-center gap-2 border-b border-[var(--divider)] bg-[var(--surface-warm)] px-3 py-2">
                  <Terminal size={12} className="shrink-0 text-[var(--accent-ink)]" />
                  <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                    {t("Verification & repair")}
                  </span>
                  {currentVerificationCheck && (
                    <span className="ml-auto shrink-0 rounded-full bg-[var(--surface-sunken)] px-2 py-0.5 text-[10px] font-medium text-ink-soft">
                      Cycle {currentVerificationCheck.cycle}/{currentVerificationCheck.maxCycles}
                    </span>
                  )}
                </div>

                {currentVerificationCheck && (
                  <div className="border-b border-[var(--divider)] px-3 py-3">
                    <div className="flex min-w-0 items-center gap-2">
                      {currentVerificationCheck.state === "running" ? (
                        <LoaderCircle size={13} className="shrink-0 animate-spin text-[var(--accent-ink)]" />
                      ) : currentVerificationCheck.state === "passed" ? (
                        <CheckCircle2 size={13} className="shrink-0 text-[var(--success)]" />
                      ) : currentVerificationCheck.state === "stopped" ? (
                        <StopCircle size={13} className="shrink-0 text-ink-faint" />
                      ) : (
                        <TriangleAlert size={13} className="shrink-0 text-[var(--danger)]" />
                      )}
                      <span className="min-w-0 flex-1 truncate text-[10.5px] font-semibold text-ink">
                        {currentVerificationCheck.task}
                      </span>
                      {currentVerificationCheck.durationMs !== null && (
                        <span className="shrink-0 text-[10px] text-ink-faint">
                          {formatDuration(currentVerificationCheck.durationMs)}
                        </span>
                      )}
                      <span
                        aria-live="polite"
                        className={`shrink-0 rounded-full px-2 py-0.5 text-[10px] font-semibold ${verificationStateClass(currentVerificationCheck.state)}`}
                      >
                        {verificationStateLabel(currentVerificationCheck.state)}
                        {currentVerificationCheck.code !== null
                          ? ` · exit ${currentVerificationCheck.code}`
                          : ""}
                      </span>
                    </div>
                    <div
                      className="mt-2 truncate rounded-lg bg-[var(--surface-sunken)] px-2.5 py-1.5 font-mono text-[10px] text-ink-soft"
                      title={currentVerificationCheck.command}
                    >
                      {currentVerificationCheck.command || t("Managed verification command")}
                    </div>
                    <pre className={`${compact ? "max-h-[120px]" : "max-h-[170px]"} mt-2 min-h-[64px] overflow-auto whitespace-pre-wrap break-words rounded-lg border border-[var(--border)] bg-[var(--code-bg)] px-3 py-2.5 font-mono text-[10px] leading-4 text-[var(--code-text)]`}>
                      {verificationLog
                        || (currentVerificationCheck.state === "running"
                          ? t("Waiting for command output...")
                          : t("This check returned no console output."))}
                    </pre>
                  </div>
                )}

                {repairDiagnostic && (
                  <div className="flex items-start gap-2 border-b border-[var(--divider)] bg-[var(--danger-bg)] px-3 py-2.5 text-[10px] leading-4 text-[var(--danger-strong)]">
                    <TriangleAlert size={12} className="mt-0.5 shrink-0" />
                    <div className="min-w-0">
                      <div className="font-semibold">
                        Repair {session?.repairAttempt || 1}/{session?.maxRepairAttempts || 1}
                      </div>
                      <div className="mt-0.5 whitespace-pre-wrap break-words">{repairDiagnostic}</div>
                    </div>
                  </div>
                )}

                {priorVerificationChecks.length > 0 && (
                  <div className="px-3 py-2.5">
                    <div className="mb-1.5 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                      {t("Previous checks")}
                    </div>
                    <div className="space-y-1.5">
                      {priorVerificationChecks.map((check, index) => (
                        <div
                          key={`${check.cycle}-${check.task}-${index}`}
                          className="flex min-w-0 items-center gap-2 text-[10px]"
                        >
                          {check.state === "passed" ? (
                            <CheckCircle2 size={11} className="shrink-0 text-[var(--success)]" />
                          ) : check.state === "running" ? (
                            <LoaderCircle size={11} className="shrink-0 animate-spin text-[var(--accent-ink)]" />
                          ) : check.state === "stopped" ? (
                            <StopCircle size={11} className="shrink-0 text-ink-faint" />
                          ) : (
                            <TriangleAlert size={11} className="shrink-0 text-[var(--danger)]" />
                          )}
                          <span className="shrink-0 text-ink-faint">Cycle {check.cycle}</span>
                          <span className="min-w-0 flex-1 truncate font-medium text-ink">{check.task}</span>
                          <span className="shrink-0 text-ink-soft">
                            {verificationStateLabel(check.state)}
                            {check.code !== null ? ` · exit ${check.code}` : ""}
                          </span>
                        </div>
                      ))}
                    </div>
                  </div>
                )}
              </div>
            )}

            {checkpointHistoryOpen && (
              <div className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-card)]">
                <div className="flex min-h-10 items-center gap-2 border-b border-[var(--divider)] bg-[var(--surface-warm)] px-3 py-2">
                  <GitBranch size={12} className="shrink-0 text-[var(--accent-ink)]" />
                  <span className="text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
                    {t("Checkpoint history & changes")}
                  </span>
                  {!allowCheckpointRestore && (
                    <span className="ml-auto rounded-full bg-[var(--surface-sunken)] px-2 py-0.5 text-[10px] font-medium text-ink-faint">
                      {t("Read-only here")}
                    </span>
                  )}
                  <button
                    type="button"
                    onClick={() => void refreshCheckpointHistory()}
                    disabled={checkpointsLoading || restoringCheckpointId !== null}
                    aria-label={t("Refresh checkpoint history")}
                    title={t("Refresh checkpoint history")}
                    className={`${allowCheckpointRestore ? "ml-auto" : ""} flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint hover:bg-[var(--surface-sunken)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-40`}
                  >
                    <RefreshCw size={11} className={checkpointsLoading ? "animate-spin" : ""} />
                  </button>
                </div>

                {checkpointError && (
                  <div role="alert" className="flex items-start gap-2 border-b border-[var(--danger-border)] bg-[var(--danger-bg)] px-3 py-2.5 text-[10px] leading-4 text-[var(--danger-strong)]">
                    <TriangleAlert size={12} className="mt-0.5 shrink-0" />
                    {checkpointError}
                  </div>
                )}
                {checkpointMessage && (
                  <div aria-live="polite" className="flex items-start gap-2 border-b border-[var(--success-border)] bg-[var(--success-bg)] px-3 py-2.5 text-[10px] leading-4 text-[var(--success-ink)]">
                    <CheckCircle2 size={12} className="mt-0.5 shrink-0" />
                    {checkpointMessage}
                  </div>
                )}

                {checkpointsLoading && checkpoints.length === 0 ? (
                  <div className="flex min-h-[110px] items-center justify-center gap-2 px-4 text-[10px] text-ink-faint">
                    <LoaderCircle size={13} className="animate-spin" /> {t("Loading checkpoint history…")}
                  </div>
                ) : checkpoints.length === 0 ? (
                  <div className="px-4 py-6 text-center">
                    <GitBranch size={17} className="mx-auto text-ink-faint" />
                    <div className="mt-2 text-[10.5px] font-medium text-ink-soft">{t("No checkpoints yet")}</div>
                    <div className="mt-1 text-[10px] leading-4 text-ink-faint">
                      {t("A checkpoint appears when this agent starts saving versioned project work.")}
                    </div>
                  </div>
                ) : (
                  <div className={`grid ${compact ? "grid-cols-1" : "md:grid-cols-[minmax(190px,0.65fr)_minmax(0,1.35fr)]"}`}>
                    <div className={`${compact ? "border-b" : "md:border-r"} max-h-[290px] overflow-y-auto border-[var(--divider)]`}>
                      {checkpoints.map((checkpoint) => {
                        const selected = checkpoint.id === selectedCheckpointId;
                        const pending = checkpoint.id === pendingRestore?.id;
                        const restoring = checkpoint.id === restoringCheckpointId;
                        const restoreDisabled =
                          active
                          || restoreHostBusy
                          || restoringCheckpointId !== null;
                        return (
                          <div key={checkpoint.id} className="border-b border-[var(--divider)] last:border-0">
                            <div className={`flex items-center gap-1.5 px-2 py-1.5 ${selected ? "bg-[var(--accent-tint)]" : ""}`}>
                              <button
                                type="button"
                                onClick={() => void loadCheckpointDiff(checkpoint.id)}
                                className="min-w-0 flex-1 cursor-pointer border-0 bg-transparent px-1 py-1.5 text-left"
                              >
                                <span className="block truncate text-[10px] font-semibold text-ink">
                                  {checkpoint.label || t("Project checkpoint")}
                                </span>
                                <span className="mt-0.5 block truncate text-[10px] text-ink-faint">
                                  {formatCheckpointTime(checkpoint.createdAt)}
                                </span>
                                <span className="mt-0.5 block truncate font-mono text-[10px] text-ink-faint">
                                  {checkpoint.commitId.slice(0, 10)} · {checkpoint.fileCount} {checkpoint.fileCount === 1 ? "file" : "files"}
                                </span>
                              </button>
                              {allowCheckpointRestore && (
                                <button
                                  type="button"
                                  onClick={() => requestCheckpointRestore(checkpoint)}
                                  disabled={restoreDisabled}
                                  aria-label={`Restore ${checkpoint.label || "checkpoint"}`}
                                  title={
                                    active
                                      ? t("Stop the active coding task before restoring")
                                      : restoreHostBusy
                                        ? t("Wait for the current checkpoint restore")
                                        : t("Restore this checkpoint")
                                  }
                                  className="flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint hover:bg-[var(--danger-bg)] hover:text-[var(--danger)] disabled:cursor-not-allowed disabled:opacity-35"
                                >
                                  {restoring
                                    ? <LoaderCircle size={11} className="animate-spin" />
                                    : <RotateCcw size={11} />}
                                </button>
                              )}
                            </div>
                            {pending && (
                              <div className="border-t border-[var(--danger-border)] bg-[var(--danger-bg)] px-3 py-2.5">
                                <div className="flex items-start gap-2 text-[10px] leading-4 text-[var(--danger-strong)]">
                                  <TriangleAlert size={11} className="mt-0.5 shrink-0" />
                                  <span>
                                    {t("Restore this version? Current workspace changes are saved as a safety checkpoint first.")}
                                  </span>
                                </div>
                                <div className="mt-2 flex justify-end gap-1.5">
                                  <button
                                    type="button"
                                    onClick={() => setPendingRestore(null)}
                                    className="h-7 cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-2.5 text-[10px] text-ink-soft hover:text-ink"
                                  >
                                    {t("Cancel")}
                                  </button>
                                  <button
                                    type="button"
                                    onClick={() => void confirmCheckpointRestore()}
                                    className="flex h-7 cursor-pointer items-center gap-1 rounded-lg border-0 bg-[var(--danger)] px-2.5 text-[10px] font-medium text-ink hover:opacity-90"
                                  >
                                    <RotateCcw size={10} /> {t("Restore")}
                                  </button>
                                </div>
                              </div>
                            )}
                          </div>
                        );
                      })}
                    </div>

                    <div className="min-w-0 bg-[var(--code-bg)]">
                      <div className="flex min-h-9 items-center gap-2 border-b border-[var(--divider)] bg-[var(--code-chrome)] px-3 text-[10px] text-ink-faint">
                        <Terminal size={10} className="text-[var(--accent-on-dark)]" />
                        <span className="min-w-0 flex-1 truncate font-medium text-ink-soft">
                          {selectedCheckpoint
                            ? `${selectedCheckpoint.label || "Checkpoint"} → live workspace`
                            : t("Select a checkpoint")}
                        </span>
                        {checkpointDiff && (
                          <span className="shrink-0">
                            {checkpointDiff.files.length} {checkpointDiff.files.length === 1 ? "file" : "files"} changed
                          </span>
                        )}
                      </div>
                      {checkpointDiffLoading ? (
                        <div className="flex min-h-[150px] items-center justify-center gap-2 text-[10px] text-ink-faint">
                          <LoaderCircle size={12} className="animate-spin" /> {t("Loading changes…")}
                        </div>
                      ) : checkpointDiff ? (
                        <>
                          {checkpointDiff.files.length > 0 && (
                            <div className="max-h-[54px] overflow-y-auto border-b border-[var(--divider)] px-3 py-2 font-mono text-[10px] leading-4 text-ink-faint">
                              {checkpointDiff.files.join(" · ")}
                            </div>
                          )}
                          <pre className={`${compact ? "max-h-[180px]" : "max-h-[250px]"} min-h-[130px] overflow-auto whitespace-pre p-3 font-mono text-[10px] leading-4 text-[var(--code-text)]`}>
                            {checkpointPatchPreview.content || t("No changes from this checkpoint to the live workspace.")}
                          </pre>
                          {(checkpointDiff.truncated || checkpointPatchPreview.truncated) && (
                            <div className="border-t border-[var(--divider)] px-3 py-2 text-[10px] text-[#8A6A1F]">
                              {t("This diff is larger than the preview limit. Open the project in Git for the complete patch.")}
                            </div>
                          )}
                        </>
                      ) : (
                        <div className="flex min-h-[150px] items-center justify-center px-4 text-center text-[10px] text-ink-faint">
                          {t("Select a checkpoint to compare it with the current workspace.")}
                        </div>
                      )}
                    </div>
                  </div>
                )}
              </div>
            )}

            <div className="overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--code-bg)]">
              <div className="flex h-9 items-center gap-2 border-b border-[var(--divider)] bg-[var(--code-chrome)] px-3 text-[10px] text-ink-faint">
                <Terminal size={11} className="text-[var(--accent-on-dark)]" />
                <span className="font-semibold uppercase tracking-[0.08em]">{t("Live source output")}</span>
                {session?.currentFile && <span className="min-w-0 flex-1 truncate font-mono text-ink-soft">{session.currentFile}</span>}
                <span className="ml-auto shrink-0">{(session?.outputChars ?? 0).toLocaleString()} chars</span>
              </div>
              <pre className={`${compact ? "max-h-[180px]" : "max-h-[280px]"} min-h-[110px] overflow-auto whitespace-pre-wrap break-words px-4 py-3 font-mono text-[10.5px] leading-[17px] text-[var(--code-text)]`}>
                {outputPreview || (active ? t("Waiting for generated output…") : t("No live output for this task."))}
              </pre>
              <div className="border-t border-[var(--divider)] px-3 py-2 text-[10px] text-ink-faint">
                {t("Draft source only. Each complete plan is written atomically before build/test verification; failed checks can then trigger bounded repairs.")}
              </div>
            </div>

            {session?.filesChanged.length ? (
              <div className="flex items-start gap-2 rounded-xl border border-[var(--success-border)] bg-[var(--success-bg)] px-3 py-2.5 text-[10px] leading-4 text-[var(--success-ink)]">
                <FolderCode size={12} className="mt-0.5 shrink-0" />
                <span>
                  Changed {session.filesChanged.length} {session.filesChanged.length === 1 ? "file" : "files"}:{" "}
                  {session.filesChanged.join(", ")}
                </span>
              </div>
            ) : null}

            {session?.runtimeState === "unverified" && (
              <div className="flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--info-bg)] px-3 py-2.5 text-[10px] leading-4 text-[var(--info)]">
                <TriangleAlert size={12} className="mt-0.5 shrink-0" />
                <span>
                  {t("Project files were saved, but automatic project-command verification did not run. Review the result and run trusted checks manually before relying on it.")}
                </span>
              </div>
            )}

            {session?.message && (
              <div aria-live="polite" className="text-[10px] leading-4 text-ink-soft">
                {session.message}
              </div>
            )}
          </div>
        </div>

        <aside className={`min-w-0 bg-[var(--surface-warm)] ${compact ? "border-t border-[var(--divider)]" : ""}`}>
          <div className={`flex items-center gap-2 border-b border-[var(--divider)] ${compact ? "px-4 py-3" : "px-4 py-3.5"}`}>
            <Activity size={13} className="text-[var(--accent-ink)]" />
            <h4 className="text-[11px] font-semibold text-ink">{t("Recent activity")}</h4>
            <span className="ml-auto text-[10px] text-ink-faint">{t("This agent only")}</span>
          </div>
          <div className={`${compact ? "max-h-[220px]" : "max-h-[560px]"} no-scrollbar overflow-y-auto px-4 py-3`}>
            {recentActivity.length > 0 ? (
              <div className="space-y-0">
                {recentActivity.map((item, index) => (
                  <div key={`${item.timestampMs}-${item.kind}-${index}`} className="relative flex gap-2.5 pb-4 last:pb-1">
                    {index < recentActivity.length - 1 && (
                      <span className="absolute left-[3.5px] top-3 h-[calc(100%-4px)] w-px bg-[var(--divider)]" />
                    )}
                    <ActivityDot kind={item.kind} />
                    <div className="min-w-0 flex-1">
                      <div className="flex items-center gap-2">
                        <span className="truncate text-[10px] font-semibold capitalize text-ink">{phaseLabel(item.kind)}</span>
                        <span className="ml-auto shrink-0 text-[10px] text-ink-faint">{formatActivityTime(item.timestampMs)}</span>
                      </div>
                      <p className="mt-0.5 whitespace-pre-wrap text-[10px] leading-4 text-ink-soft">{item.message}</p>
                    </div>
                  </div>
                ))}
              </div>
            ) : (
              <div className="flex min-h-[150px] flex-col items-center justify-center px-4 text-center text-ink-faint">
                <Clock3 size={17} strokeWidth={1.5} />
                <div className="mt-2 text-[10.5px] font-medium text-ink-soft">{t("No activity yet")}</div>
                <div className="mt-1 text-[10px] leading-4">{t("Run a task to see this agent’s queue, planning, and file work here.")}</div>
              </div>
            )}
          </div>
        </aside>
      </div>
      <ConfirmDialog
        open={pendingOnlineTask !== null}
        title={t("Allow online code research?")}
        message={pendingOnlineTask
          ? `This coding-agent task asks for current web information. Allow one technical-reference search for: “${pendingOnlineTask.slice(0, 180)}${pendingOnlineTask.length > 180 ? "…" : ""}”? This does not allow commands, package installation, or unrestricted network access.`
          : ""}
        confirmLabel={t("Search once")}
        onConfirm={() => void approveOnlineTask()}
        onCancel={() => setPendingOnlineTask(null)}
      />
    </section>
  );
}
