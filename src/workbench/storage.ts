import { useCallback, useEffect, useState } from "react";
import { editAutomation, retainRuns, withoutAgent } from "./stateTransitions";
import type {
  AgentDraft,
  AutomationDraft,
  AutomationOutput,
  WorkbenchAgent,
  WorkbenchAutomation,
  WorkbenchRun,
  WorkbenchState,
} from "./types";

// Still says "pro" after the Workbench rename, deliberately: this key holds
// every saved agent, automation, and run. Renaming it would orphan that data
// on upgrade, and a migration would be pure risk for an invisible string.
const STORAGE_KEY = "greencube.pro.workspace.v1";
const MAX_RUNS = 50;
const MAX_RECENT_FOLDERS = 6;

const LEGACY_OUTPUT_CLAUSES: Array<[AutomationOutput, string]> = [
  ["email", "Send the result to me by email."],
  ["telegram", "Message me the result on Telegram."],
  ["whatsapp", "Message me the result on WhatsApp."],
  ["notion", "Save the result as a new page in Notion."],
  ["file", "Save the result to a file."],
];

function migrateAutomationOutput(prompt: unknown): {
  prompt: string;
  output: AutomationOutput;
} {
  const value = typeof prompt === "string" ? prompt.trim() : "";
  for (const [output, clause] of LEGACY_OUTPUT_CLAUSES) {
    if (value.endsWith(clause)) {
      return { prompt: value.slice(0, -clause.length).trim(), output };
    }
  }
  return { prompt: value, output: "chat" };
}

function createId(prefix: string): string {
  const suffix = typeof crypto !== "undefined" && "randomUUID" in crypto
    ? crypto.randomUUID()
    : `${Date.now()}-${Math.random().toString(16).slice(2)}`;
  return `${prefix}-${suffix}`;
}

function now(): number {
  return Date.now();
}

function initialState(): WorkbenchState {
  return {
    version: 1,
    agents: [],
    automations: [],
    runs: [],
    codeProjectFolder: null,
    codeActiveFileName: null,
    codeRecentFolders: [],
  };
}

// Additive migration, not a version bump: the Code tab moved from files
// stored in this blob to files living in a real folder on disk, but agents,
// automations, and run history are unrelated and must survive untouched —
// this only needs to tolerate the old `files`/`activeFileId` shape being
// absent (dropped, not migrated) rather than resetting everything.
function readState(): WorkbenchState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return initialState();
    const parsed = JSON.parse(raw) as Partial<WorkbenchState> & Record<string, unknown>;
    if (parsed.version !== 1) return initialState();
    // One damaged entry must not discard every other saved task.
    const validEntry = (entry: unknown): boolean => !!entry && typeof entry === "object"
      && typeof (entry as { id?: unknown }).id === "string";
    if (Array.isArray(parsed.agents)) parsed.agents = parsed.agents.filter(validEntry);
    if (Array.isArray(parsed.automations)) parsed.automations = parsed.automations.filter(validEntry);
    if (Array.isArray(parsed.runs)) parsed.runs = parsed.runs.filter(validEntry);
    return {
      version: 1,
      agents: Array.isArray(parsed.agents)
        ? parsed.agents.map((agent) => {
            const mode =
              agent.mode === "coding"
                ? "coding"
                : agent.mode === "automation"
                  ? "automation"
                  : "messaging";
            return {
              ...agent,
              mode,
              channel:
                mode === "coding" || mode === "automation"
                  ? "telegram"
                  : agent.channel === "whatsapp"
                    ? "whatsapp"
                    : "telegram",
              whatsappMethod: agent.whatsappMethod === "business" ? "business" : "qr",
              accessMode:
                mode === "coding" || mode === "automation"
                  ? "owner"
                  : agent.accessMode === "everyone"
                    ? "everyone"
                    : "owner",
              connectedAccount:
                mode === "automation"
                  ? ""
                  : typeof agent.connectedAccount === "string"
                    ? agent.connectedAccount
                    : "",
              workspacePath: typeof agent.workspacePath === "string" ? agent.workspacePath : undefined,
              allowProjectCommands: mode === "coding" && agent.allowProjectCommands === true,
              model: mode === "coding" ? "coding" : mode === "automation" ? "automatic" : agent.model,
              tools:
                mode === "coding" || mode === "automation"
                  ? []
                  : Array.isArray(agent.tools)
                    ? agent.tools
                    : [],
              actions:
                mode === "coding" || mode === "automation"
                  ? []
                  : Array.isArray(agent.actions)
                    ? agent.actions
                    : [],
              replyStyle: agent.replyStyle === "expressive" ? "expressive" : "standard",
            };
          })
        : [],
      automations: Array.isArray(parsed.automations)
        ? parsed.automations.map((automation) => {
            const migrated = migrateAutomationOutput(automation.prompt);
            const latestSavedRun = Array.isArray(parsed.runs)
              ? parsed.runs.find(
                  (run) =>
                    run.kind === "automation" && run.sourceId === automation.id,
                )
              : undefined;
            const legacyPreStartFailure =
              automation.trigger === "once"
              && typeof automation.lastRunAt === "number"
              && latestSavedRun?.startedAt == null
              && (
                latestSavedRun?.status === "failed"
                || latestSavedRun?.status === "queued"
                || String(latestSavedRun?.status) === "prepared"
              );
            const knownOutputs: AutomationOutput[] = [
              "chat",
              "email",
              "telegram",
              "whatsapp",
              "notion",
              "file",
            ];
            const output = knownOutputs.includes(automation.output as AutomationOutput)
              ? automation.output as AutomationOutput
              : migrated.output;
            return {
              ...automation,
              prompt:
                typeof automation.output === "string"
                  ? String(automation.prompt ?? "").trim()
                  : migrated.prompt,
              output,
              deliveryAgentId:
                typeof automation.deliveryAgentId === "string"
                  ? automation.deliveryAgentId
                  : output === "telegram" || output === "whatsapp"
                    ? typeof automation.agentId === "string"
                      ? automation.agentId
                      : null
                    : null,
              category: typeof automation.category === "string" ? automation.category : "custom",
              lastRunAt: legacyPreStartFailure ? null : automation.lastRunAt,
              scheduleCursorAt:
                legacyPreStartFailure
                  ? null
                  : typeof automation.scheduleCursorAt === "number"
                    ? automation.scheduleCursorAt
                    : typeof automation.lastRunAt === "number"
                      ? automation.lastRunAt
                      : null,
              runCount: legacyPreStartFailure
                ? Math.max(0, Number(automation.runCount ?? 1) - 1)
                : automation.runCount,
              enabled:
                legacyPreStartFailure
                  ? true
                  : automation.trigger === "once" && typeof automation.lastRunAt === "number"
                  ? false
                  : automation.enabled,
            };
          })
        : [],
      runs: Array.isArray(parsed.runs)
        ? parsed.runs.map((run) => {
            const saved = run as WorkbenchRun & Record<string, unknown>;
            const savedStatus = String((run as unknown as Record<string, unknown>).status ?? "");
            const interrupted =
              savedStatus === "queued"
              || savedStatus === "running"
              || savedStatus === "prepared";
            const deliveryInterrupted =
              savedStatus === "running"
              && typeof saved.summary === "string"
              && saved.summary.startsWith("Delivering result to ");
            const status =
              savedStatus === "completed"
              || savedStatus === "failed"
              || savedStatus === "cancelled"
              || savedStatus === "needs_attention"
                ? savedStatus
                : "failed";
            return {
              ...saved,
              status: interrupted ? "failed" : status,
              summary:
                deliveryInterrupted
                  ? "Delivery confirmation was interrupted. Check the destination before retrying."
                  : typeof saved.summary === "string"
                  ? saved.summary
                  : interrupted
                    ? "Run interrupted before it could finish."
                    : "Run finished.",
              error: interrupted
                ? deliveryInterrupted
                  ? "The result may already have been delivered; GreenCube closed before it received the provider confirmation."
                  : "GreenCube closed or reloaded before this run finished."
                : typeof saved.error === "string"
                  ? saved.error
                  : null,
              cause:
                saved.cause === "scheduled" || saved.cause === "catch-up"
                  ? saved.cause
                  : "manual",
              scheduledFor:
                typeof saved.scheduledFor === "number" ? saved.scheduledFor : null,
              startedAt: typeof saved.startedAt === "number" ? saved.startedAt : null,
              completedAt:
                typeof saved.completedAt === "number"
                  ? saved.completedAt
                  : interrupted
                    ? now()
                    : typeof saved.createdAt === "number"
                      ? saved.createdAt
                      : now(),
              conversationId:
                typeof saved.conversationId === "string" ? saved.conversationId : null,
            } satisfies WorkbenchRun;
          })
        : [],
      codeProjectFolder: typeof parsed.codeProjectFolder === "string" ? parsed.codeProjectFolder : null,
      codeActiveFileName: typeof parsed.codeActiveFileName === "string" ? parsed.codeActiveFileName : null,
      codeRecentFolders: Array.isArray(parsed.codeRecentFolders)
        ? parsed.codeRecentFolders.filter((entry): entry is string => typeof entry === "string")
        : [],
    };
  } catch {
    return initialState();
  }
}

export function useWorkbenchStore() {
  const [state, setState] = useState<WorkbenchState>(readState);
  const [storageError, setStorageError] = useState("");
  const [saveAttempt, setSaveAttempt] = useState(0);
  const retrySave = useCallback(() => setSaveAttempt((attempt) => attempt + 1), []);

  useEffect(() => {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
      setStorageError("");
    } catch {
      setStorageError("Workbench changes could not be saved. Keep GreenCube open and free up disk space, then retry.");
    }
  }, [state, saveAttempt]);

  const createAgent = useCallback((draft: AgentDraft): WorkbenchAgent => {
    const timestamp = now();
    const agent: WorkbenchAgent = {
      ...draft,
      id: createId("agent"),
      createdAt: timestamp,
      updatedAt: timestamp,
      lastRunAt: null,
      runCount: 0,
    };
    setState((current) => ({ ...current, agents: [agent, ...current.agents] }));
    return agent;
  }, []);

  const updateAgent = useCallback((id: string, draft: AgentDraft) => {
    setState((current) => ({
      ...current,
      agents: current.agents.map((agent) =>
        agent.id === id ? { ...agent, ...draft, updatedAt: now() } : agent,
      ),
    }));
  }, []);

  const deleteAgent = useCallback((id: string) => {
    setState((current) => withoutAgent(current, id));
  }, []);

  const toggleAgent = useCallback((id: string) => {
    setState((current) => ({
      ...current,
      agents: current.agents.map((agent) =>
        agent.id === id ? { ...agent, enabled: !agent.enabled, updatedAt: now() } : agent,
      ),
    }));
  }, []);

  const createAutomation = useCallback((draft: AutomationDraft): WorkbenchAutomation => {
    const timestamp = now();
    const automation: WorkbenchAutomation = {
      ...draft,
      id: createId("automation"),
      createdAt: timestamp,
      updatedAt: timestamp,
      lastRunAt: null,
      scheduleCursorAt: null,
      runCount: 0,
    };
    setState((current) => ({
      ...current,
      automations: [automation, ...current.automations],
    }));
    return automation;
  }, []);

  const updateAutomation = useCallback((id: string, draft: AutomationDraft) => {
    setState((current) => ({
      ...current,
      automations: current.automations.map((automation) =>
        automation.id === id ? editAutomation(automation, draft, now()) : automation,
      ),
    }));
  }, []);

  const deleteAutomation = useCallback((id: string) => {
    setState((current) => ({
      ...current,
      automations: current.automations.filter((automation) => automation.id !== id),
    }));
  }, []);

  const toggleAutomation = useCallback((id: string) => {
    setState((current) => ({
      ...current,
      automations: current.automations.map((automation) =>
        automation.id === id
          ? { ...automation, enabled: !automation.enabled, updatedAt: now() }
          : automation,
      ),
    }));
  }, []);

  const createRun = useCallback(
    ({
      kind,
      sourceId,
      sourceName,
      summary,
      cause = "manual",
      scheduledFor = null,
    }: {
      kind: WorkbenchRun["kind"];
      sourceId: string;
      sourceName: string;
      summary: string;
      cause?: WorkbenchRun["cause"];
      scheduledFor?: number | null;
    }) => {
      const timestamp = now();
      const run: WorkbenchRun = {
        id: createId("run"),
        kind,
        sourceId,
        sourceName,
        status: "queued",
        summary,
        error: null,
        cause,
        scheduledFor,
        createdAt: timestamp,
        startedAt: null,
        completedAt: null,
        conversationId: null,
      };
      setState((current) => ({
        ...current,
        runs: retainRuns([run, ...current.runs], MAX_RUNS),
      }));
      return run;
    },
    [],
  );

  const updateRun = useCallback(
    (
      id: string,
      patch: Partial<
        Pick<
          WorkbenchRun,
          "status" | "summary" | "error" | "startedAt" | "completedAt" | "conversationId"
        >
      >,
    ) => {
      setState((current) => ({
        ...current,
        runs: retainRuns(current.runs.map((run) => (run.id === id ? { ...run, ...patch } : run)), MAX_RUNS),
      }));
    },
    [],
  );

  const startRun = useCallback((id: string) => {
    const timestamp = now();
    setState((current) => {
      const run = current.runs.find((item) => item.id === id);
      if (!run || run.status !== "queued") return current;
      return {
        ...current,
        agents:
          run.kind === "agent"
            ? current.agents.map((agent) =>
                agent.id === run.sourceId
                  ? { ...agent, lastRunAt: timestamp, runCount: agent.runCount + 1 }
                  : agent,
              )
            : current.agents,
        automations:
          run.kind === "automation"
            ? current.automations.map((automation) =>
                automation.id === run.sourceId
                  ? {
                      ...automation,
                      lastRunAt: timestamp,
                      scheduleCursorAt: Math.max(
                        automation.scheduleCursorAt ?? 0,
                        run.scheduledFor ?? timestamp,
                      ),
                      runCount: automation.runCount + 1,
                      enabled: automation.trigger === "once" ? false : automation.enabled,
                      updatedAt: automation.trigger === "once" ? timestamp : automation.updatedAt,
                    }
                  : automation,
              )
            : current.automations,
        runs: current.runs.map((item) =>
          item.id === id
            ? {
                ...item,
                status: "running",
                summary: "Running locally in the background.",
                startedAt: timestamp,
              }
            : item,
        ),
      };
    });
  }, []);

  const skipAutomationOccurrence = useCallback(
    (id: string, scheduledFor: number | null) => {
      if (scheduledFor === null) return;
      setState((current) => ({
        ...current,
        automations: current.automations.map((automation) =>
          automation.id === id
            ? {
                ...automation,
                scheduleCursorAt: Math.max(
                  automation.scheduleCursorAt ?? 0,
                  scheduledFor,
                ),
                enabled:
                  automation.trigger === "once" ? false : automation.enabled,
              }
            : automation,
        ),
      }));
    },
    [],
  );

  const setCodeProjectFolder = useCallback((folder: string | null) => {
    setState((current) => {
      if (!folder) {
        return { ...current, codeProjectFolder: null, codeActiveFileName: null };
      }
      const recent = [folder, ...current.codeRecentFolders.filter((f) => f !== folder)].slice(
        0,
        MAX_RECENT_FOLDERS,
      );
      return { ...current, codeProjectFolder: folder, codeActiveFileName: null, codeRecentFolders: recent };
    });
  }, []);

  // Take a folder off the Developer project list. The folder and its files stay
  // exactly where they are on disk — this only stops GreenCube listing it.
  // Vibecoder projects have always had this; Developer ones never did.
  const forgetCodeProjectFolder = useCallback((folder: string) => {
    setState((current) => {
      const stillOpen = current.codeProjectFolder === folder ? null : current.codeProjectFolder;
      return {
        ...current,
        codeRecentFolders: current.codeRecentFolders.filter((entry) => entry !== folder),
        codeProjectFolder: stillOpen,
        codeActiveFileName: stillOpen === null ? null : current.codeActiveFileName,
      };
    });
  }, []);

  const setCodeActiveFileName = useCallback((name: string | null) => {
    setState((current) => ({ ...current, codeActiveFileName: name }));
  }, []);

  return {
    state,
    storageError,
    retrySave,
    createAgent,
    updateAgent,
    deleteAgent,
    toggleAgent,
    createAutomation,
    updateAutomation,
    deleteAutomation,
    toggleAutomation,
    createRun,
    startRun,
    skipAutomationOccurrence,
    updateRun,
    setCodeProjectFolder,
    forgetCodeProjectFolder,
    setCodeActiveFileName,
  };
}
