import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  Check,
  ChevronDown,
  ChevronRight,
  ExternalLink,
  FolderOpen,
  LoaderCircle,
  Play,
  Plus,
  RotateCw,
  TriangleAlert,
  X,
} from "lucide-react";
import Composer from "../Composer";
import BuildModePicker from "./BuildModePicker";
import { modeBeforePlan, rememberModeBeforePlan, useBuildMode, type BuildMode } from "../../lib/buildMode";
import { asksForPlanOnly, asksToGoAhead, buildThePlan } from "../../lib/codeIntent";
import { Markdown } from "../Markdown";
import ModelPicker from "../ModelPicker";
import ChangeCount from "../ChangeCount";
import OnlineModeToggle from "../OnlineModeToggle";
import CodeEngineNote from "./CodeEngineNote";
import type { ModelStatus } from "../../types";
import { researchCodeReferences } from "../../workbench/codeOnline";
import type {
  CodingAgentOutputEvent,
  CodingAgentRuntimeState,
  CodingAgentSessionSnapshot,
} from "../workbench/CodingAgentConsole";
import {
  agentIdFor,
  nameFromPrompt,
  saysNothingToNameAfter,
  projectIdFromAgent,
  readLastVibeModel,
  saveLastVibeModel,
  trimCode,
  useVibeProjects,
  type VibeProject,
  type VibeTurn,
  type VibeTurnState,
} from "../../code/vibeProjects";
import { t, msg } from "../../i18n";

// Vibecoder Code: the Codex feel. One conversation per project. You watch
// GreenCube write the code live, and the moment it finishes the code folds into
// a single line so the conversation stays short. Every finished job ends with
// Open, because the people this is for should never need to know what a
// project folder or localhost is.
//
// Under the hood each project is a local-only coding agent (no Telegram), and
// its jobs run through the same coding pipeline as the Developer screen.

const TERMINAL = new Set<CodingAgentRuntimeState>(["completed", "unverified", "error", "stopped"]);

/** A dev server on a cold project can be slow; past this something is wrong. */
const APP_START_TIMEOUT_MS = 180_000;
/** Downloading an app's parts the first time is slower still. */
const INSTALL_TIMEOUT_MS = 600_000;

interface CodeTaskExitEvent {
  run_id: string;
  task: string;
  success: boolean;
  stopped: boolean;
  message: string;
}

interface CodeTaskPreviewEvent {
  run_id: string;
  url: string;
  state: "starting" | "ready" | "failed" | "stopped";
  message: string;
}

interface CodeTaskStart {
  run_id: string;
  task: string;
}

interface CodingProjectOpenPlan {
  kind: "page" | "app" | "folder";
  path: string;
  needsInstall: boolean;
}

/** Runs one project task and resolves when it ends. */
async function runProjectTask(folderPath: string, task: string, timeoutMs: number): Promise<string> {
  const started = await invoke<CodeTaskStart>("run_code_project_task", { folderPath, task });
  return new Promise<string>((resolve) => {
    let done = false;
    const finish = (message: string) => {
      if (done) return;
      done = true;
      window.clearTimeout(timer);
      void stopListening.then((stop) => stop());
      resolve(message);
    };
    const timer = window.setTimeout(() => finish(t("This took too long, so GreenCube stopped waiting.")), timeoutMs);
    const stopListening = listen<CodeTaskExitEvent>("code-task-exit", (event) => {
      if (event.payload.run_id !== started.run_id) return;
      finish(event.payload.success ? "" : event.payload.message || t("That step did not finish."));
    });
  });
}

/** Starts the app's dev server and resolves with its address once it answers. */
async function startProjectApp(folderPath: string): Promise<{ url: string; error: string }> {
  const started = await invoke<CodeTaskStart>("run_code_project_task", { folderPath, task: "dev" });
  return new Promise<{ url: string; error: string }>((resolve) => {
    let done = false;
    const finish = (result: { url: string; error: string }) => {
      if (done) return;
      done = true;
      window.clearTimeout(timer);
      void stopPreview.then((stop) => stop());
      void stopExit.then((stop) => stop());
      resolve(result);
    };
    const timer = window.setTimeout(
      () => finish({ url: "", error: t("The app is taking too long to start. It is still running in the background.") }),
      APP_START_TIMEOUT_MS,
    );
    const stopPreview = listen<CodeTaskPreviewEvent>("code-task-preview", (event) => {
      const preview = event.payload;
      if (preview.run_id !== started.run_id) return;
      if (preview.state === "ready") finish({ url: preview.url, error: "" });
      if (preview.state === "failed" || preview.state === "stopped") {
        finish({ url: "", error: preview.message || t("The app stopped before it opened.") });
      }
    });
    // A dev server that dies on startup never sends a preview.
    const stopExit = listen<CodeTaskExitEvent>("code-task-exit", (event) => {
      if (event.payload.run_id !== started.run_id) return;
      finish({ url: "", error: event.payload.message || t("The app stopped before it opened.") });
    });
  });
}
const MAX_LIVE_CODE = 8_000;

// Translated where they are shown.
const EXAMPLES = [
  msg("A website for my bakery with a menu and opening hours"),
  msg("A to-do list that remembers my tasks"),
  msg("A quiz game about European capitals"),
];

function turnStateFor(state: CodingAgentRuntimeState): VibeTurnState {
  if (state === "completed" || state === "unverified") return "done";
  if (state === "error") return "error";
  if (state === "stopped") return "stopped";
  return "working";
}

// Documents are saved as they are AND as plain text beside them: the engine
// reads text files in the project, never a PDF or Word file itself.
const DOCUMENT_READERS: [RegExp, string][] = [
  [/\.pdf$/i, "extract_pdf"],
  [/\.docx$/i, "extract_docx"],
  [/\.pptx$/i, "extract_pptx"],
];

/** Saves what the person attached into the project folder. Returns the names
 *  saved under and the files that could not be saved. */
async function addFilesToProject(folderPath: string, files: File[]): Promise<{ saved: string[]; failed: string[] }> {
  const saved: string[] = [];
  const failed: string[] = [];
  for (const file of files) {
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      saved.push(await invoke<string>("add_file_to_code_project", { folderPath, fileName: file.name, bytes }));
      const reader = DOCUMENT_READERS.find(([pattern]) => pattern.test(file.name))?.[1];
      if (reader) {
        const read = await invoke<{ text: string }>(reader, { bytes }).catch(() => null);
        if (read?.text.trim()) {
          const text = Array.from(new TextEncoder().encode(read.text));
          saved.push(await invoke<string>("add_file_to_code_project", { folderPath, fileName: `${file.name}.txt`, bytes: text }));
        }
      }
    } catch {
      failed.push(file.name);
    }
  }
  return { saved, failed };
}

function cleanError(cause: unknown): string {
  return String(cause).replace(/^Error:\s*/, "");
}

function elapsed(fromMs: number, toMs: number): string {
  const seconds = Math.max(0, Math.round((toMs - fromMs) / 1000));
  if (seconds < 60) return `${seconds}s`;
  const minutes = Math.floor(seconds / 60);
  const rest = seconds % 60;
  return rest ? `${minutes}m ${rest}s` : `${minutes}m`;
}

/** What the person reads while it works. Plain words, never phase names. */
function progressLine(session: CodingAgentSessionSnapshot | null, lookingUp = false): string {
  if (!session) return lookingUp ? t("Looking things up online") : t("Getting started");
  if (session.runtimeState === "waiting") {
    return session.queuePosition > 2
      ? t("Waiting for {count} other tasks to finish", { count: session.queuePosition - 1 })
      : session.queuePosition === 2
        ? t("Waiting for 1 other task to finish")
        : t("Waiting for GreenCube to be free");
  }
  switch (session.phase) {
    case "planning":
    case "planned":
      return t("Planning the files");
    case "writing": {
      const of = session.totalFiles
        ? ` · ${t("{done} of {total}", { done: Math.min(session.completedFiles + 1, session.totalFiles), total: session.totalFiles })}`
        : "";
      return session.currentFile ? `${t("Writing {file}", { file: session.currentFile })}${of}` : t("Writing the code");
    }
    case "verification":
      return t("Checking it works");
    case "repairing":
      return t("Fixing what broke");
    case "verification-skipped":
      return t("Finishing up");
    case "stopping":
      return t("Stopping");
    default:
      return t("Getting started");
  }
}

function useNow(active: boolean): number {
  const [now, setNow] = useState(Date.now());
  useEffect(() => {
    if (!active) return;
    const timer = window.setInterval(() => setNow(Date.now()), 1_000);
    return () => window.clearInterval(timer);
  }, [active]);
  return now;
}

// Follows the newest line only while the reader is at the bottom: scrolled up to read,
// it stays where they are (Hector could not scroll up while a file was written, 16 Nov).
function nearBottom(element: HTMLElement) {
  return element.scrollHeight - element.scrollTop - element.clientHeight < 80;
}

function CodeWindow({ code, fileName, live }: { code: string; fileName: string | null; live: boolean }) {
  const ref = useRef<HTMLPreElement>(null);
  const following = useRef(true);
  useEffect(() => {
    if (live && ref.current && following.current) ref.current.scrollTop = ref.current.scrollHeight;
  }, [code, live]);
  return (
    <div className="overflow-hidden rounded-[var(--radius-xl)] border border-[var(--border)] bg-[var(--code-bg)] shadow-[var(--shadow-xs)]">
      <div className="flex items-center gap-2 border-b border-[var(--divider)] px-3.5 py-2 text-[11.5px] text-ink-soft">
        <span className="h-2 w-2 rounded-full bg-[var(--border-strong)]" />
        <span className="truncate">{fileName ?? "code"}</span>
        {live && <span className="ml-auto h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" />}
      </div>
      <pre
        ref={ref}
        onScroll={(e) => { following.current = nearBottom(e.currentTarget); }}
        className="no-scrollbar m-0 max-h-[260px] overflow-auto whitespace-pre-wrap break-words px-3.5 py-3 text-[12px] leading-[1.55] text-[var(--code-text)]"
        style={{ fontFamily: 'ui-monospace, "JetBrains Mono", Consolas, monospace' }}
      >
        {code || " "}
        {live && <span className="ml-0.5 inline-block h-[13px] w-[6px] translate-y-[2px] animate-pulse bg-[var(--accent)]" />}
      </pre>
    </div>
  );
}

function UserBubble({ text }: { text: string }) {
  return (
    <div className="flex justify-end">
      <div
        className="max-w-[75%] whitespace-pre-wrap rounded-[18px] px-4 py-2.5 text-[15px] leading-relaxed text-ink"
        style={{ backgroundColor: "var(--surface-sunken)" }}
      >
        {text}
      </div>
    </div>
  );
}

function WorkingTurn({
  session,
  turn,
  now,
  lookingUp,
}: {
  session: CodingAgentSessionSnapshot | null;
  turn: VibeTurn;
  now: number;
  lookingUp: boolean;
}) {
  const planned = session?.plannedFiles ?? [];
  const completed = session?.completedFiles ?? 0;
  // What GreenCube says to the person while it works ("the page reported an
  // error, fixing it"): chat text above the code, as words, never inside the
  // code box where it read as code (Hector, 2026-11-05).
  const notes = (session?.activity ?? []).filter((entry) => entry.kind === "note").map((entry) => entry.message);
  return (
    <div className="animate-wb-item flex flex-col gap-3">
      <div className="flex items-center gap-2 text-[14px] text-ink">
        <LoaderCircle size={15} className="animate-spin text-[var(--accent-strong)]" />
        <span>{progressLine(session, lookingUp)}</span>
        <span className="text-[12.5px] text-ink-faint">· {elapsed(turn.startedAt, now)}</span>
      </div>
      {planned.length > 0 && (
        <div className="flex flex-wrap gap-1.5">
          {planned.map((file, index) => {
            const done = index < completed;
            const current = file.fileName === session?.currentFile && !done;
            return (
              <span
                key={file.fileName}
                title={file.brief}
                className={`inline-flex items-center gap-1 rounded-full border px-2.5 py-0.5 text-[11.5px] ${
                  done
                    ? "border-transparent bg-[var(--accent-tint)] text-[var(--accent-ink)]"
                    : current
                      ? "border-[var(--accent)] bg-[var(--surface-card)] text-ink"
                      : "border-[var(--border)] bg-transparent text-ink-faint"
                }`}
              >
                {done && <Check size={11} strokeWidth={2.4} />}
                {file.fileName}
                {done && ((file.added ?? 0) > 0 || (file.removed ?? 0) > 0) && (
                  <ChangeCount added={file.added ?? 0} removed={file.removed ?? 0} />
                )}
              </span>
            );
          })}
        </div>
      )}
      {notes.length > 0 && (
        <div className="flex flex-col gap-2 text-[15px] leading-relaxed text-ink">
          {notes.map((note, index) => (
            <Markdown key={index} content={note} />
          ))}
        </div>
      )}
      {(session?.outputPreview ?? "").length > 0 && (
        <CodeWindow code={session?.outputPreview ?? ""} fileName={session?.currentFile ?? null} live />
      )}
    </div>
  );
}

function FinishedTurn({
  turn,
  onOpen,
  opening,
  onShowFiles,
  onRetry,
  planMode,
  onBuildPlan,
  onAccept,
  onDiscard,
}: {
  turn: VibeTurn;
  onOpen: () => void;
  /** An app is being started, which is slow enough to need saying. */
  opening: boolean;
  onShowFiles: () => void;
  onRetry: () => void;
  /** Plan mode is on, so a plan cannot be built from here yet. */
  planMode: boolean;
  onBuildPlan: () => void;
  onAccept: () => void;
  onDiscard: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [openChange, setOpenChange] = useState<string | null>(null);
  const [proposed, setProposed] = useState<Record<string, string>>({});

  async function toggleChange(fileName: string) {
    if (openChange === fileName) {
      setOpenChange(null);
      return;
    }
    setOpenChange(fileName);
    if (turn.review && proposed[fileName] === undefined) {
      try {
        const changes = await invoke<{ fileName: string; proposed: string }[]>("get_pending_review", { id: turn.review.id });
        setProposed(Object.fromEntries(changes.map((change) => [change.fileName, change.proposed])));
      } catch {
        setProposed((current) => ({ ...current, [fileName]: "" }));
      }
    }
  }

  if (turn.state === "done" && turn.plan?.length) {
    return (
      <div className="animate-wb-item flex flex-col gap-2.5">
        <div className="text-[15px] leading-relaxed text-ink">{t("Here's the plan. Nothing was changed.")}</div>
        <div className="flex flex-col gap-2 rounded-[var(--radius-xl)] border border-[var(--border)] bg-[var(--surface-card)] px-4 py-3">
          {turn.plan.map((file) => (
            <div key={file.fileName}>
              <div className="font-mono text-[12px] text-ink">{file.fileName}</div>
              <div className="text-[13px] leading-snug text-ink-soft">{file.brief}</div>
            </div>
          ))}
        </div>
        {planMode ? (
          <div className="text-[13px] text-ink-faint">{t("Switch to Manual or Auto below to build it.")}</div>
        ) : (
          <button
            type="button"
            onClick={onBuildPlan}
            className="inline-flex cursor-pointer items-center gap-1.5 self-start rounded-xl border-0 bg-ink-rich px-4 py-2 text-[13px] font-medium text-white transition-opacity hover:opacity-90"
          >
            <Play size={13} strokeWidth={2.2} fill="currentColor" /> {t("Build this plan")}
          </button>
        )}
      </div>
    );
  }

  if (turn.state === "done" && turn.review && (turn.reviewState === "pending" || turn.reviewState === "applying")) {
    const count = turn.review.files.length;
    return (
      <div className="animate-wb-item flex flex-col gap-2.5">
        <div className="text-[15px] leading-relaxed text-ink">
          {count === 1
            ? t("1 file is ready. Nothing is saved until you accept.")
            : t("{count} files are ready. Nothing is saved until you accept.", { count })}
        </div>
        <div className="overflow-hidden rounded-[var(--radius-xl)] border border-[var(--border)] bg-[var(--surface-card)]">
          {turn.review.files.map((file, index) => (
            <div key={file.fileName} className={index > 0 ? "border-t border-[var(--divider)]" : ""}>
              <button
                type="button"
                onClick={() => void toggleChange(file.fileName)}
                className="flex w-full cursor-pointer items-center gap-2 border-0 bg-transparent px-4 py-2.5 text-left hover:bg-[var(--sidebar-hover)]"
              >
                {openChange === file.fileName ? <ChevronDown size={14} className="text-ink-faint" /> : <ChevronRight size={14} className="text-ink-faint" />}
                <span className="min-w-0 flex-1 truncate font-mono text-[12.5px] text-ink">{file.fileName}</span>
                <span className="text-[12px] text-ink-faint">{file.isNew ? "new" : "changed"}</span>
              </button>
              {openChange === file.fileName ? (
                <div className="px-3 pb-3">
                  <CodeWindow code={proposed[file.fileName] ?? "…"} fileName={file.fileName} live={false} />
                </div>
              ) : null}
            </div>
          ))}
        </div>
        <div className="flex items-center gap-2 pt-0.5">
          <button
            type="button"
            onClick={onAccept}
            disabled={turn.reviewState === "applying"}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border-0 bg-ink-rich px-4 py-2 text-[13px] font-medium text-white transition-opacity hover:opacity-90 disabled:opacity-60"
          >
            {turn.reviewState === "applying" ? <LoaderCircle size={13} className="animate-spin" /> : <Check size={13} strokeWidth={2.4} />}
            {turn.reviewState === "applying" ? t("Saving…") : t("Accept all")}
          </button>
          <button
            type="button"
            onClick={onDiscard}
            disabled={turn.reviewState === "applying"}
            className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-[var(--border)] bg-transparent px-3.5 py-2 text-[13px] text-ink transition-colors hover:border-[var(--border-strong)] disabled:opacity-60"
          >
            {t("Discard")}
          </button>
        </div>
      </div>
    );
  }

  if (turn.state === "done" && turn.reviewState === "discarded") {
    return <div className="text-[13.5px] text-ink-soft">{t("Discarded. Nothing was changed.")}</div>;
  }
  const files = turn.filesChanged.length;
  const took = turn.endedAt ? elapsed(turn.startedAt, turn.endedAt) : null;

  if (turn.state === "error") {
    return (
      <div className="flex flex-col gap-2">
        <div className="flex items-start gap-2 rounded-xl border border-[var(--danger-border,#E8B6B6)] bg-[var(--danger-bg)] px-3.5 py-2.5 text-[13.5px] text-[var(--danger-strong)]">
          <TriangleAlert size={15} className="mt-0.5 shrink-0" />
          <span>{turn.message || t("Something went wrong while building this.")}</span>
        </div>
        <button
          type="button"
          onClick={onRetry}
          className="self-start cursor-pointer rounded-lg border border-[var(--border)] bg-transparent px-3 py-1.5 text-[12.5px] text-ink transition-colors hover:border-[var(--border-strong)]"
        >
          {t("Try again")}
        </button>
      </div>
    );
  }

  if (turn.state === "stopped") {
    return <div className="text-[13.5px] text-ink-soft">{turn.message || t("Stopped.")}</div>;
  }

  return (
    <div className="animate-wb-item flex flex-col gap-2.5">
      <button
        type="button"
        onClick={() => setExpanded((open) => !open)}
        className="group flex cursor-pointer items-center gap-1.5 self-start border-0 bg-transparent p-0 text-[13px] text-ink-soft hover:text-ink"
        aria-expanded={expanded}
      >
        {expanded ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        <span>
          {took ? t("Worked {time}", { time: took }) : t("Done")}
          {files > 0 && ` · ${files === 1 ? t("1 file") : t("{count} files", { count: files })}`}
        </span>
        {turn.changes && turn.changes.length > 0 && (
          <ChangeCount
            added={turn.changes.reduce((sum, file) => sum + file.added, 0)}
            removed={turn.changes.reduce((sum, file) => sum + file.removed, 0)}
          />
        )}
      </button>

      {expanded && (
        <div className="flex flex-col gap-2 pl-5">
          {files > 0 && (
            <div className="flex flex-wrap gap-1.5">
              {turn.filesChanged.map((file) => {
                const change = turn.changes?.find((entry) => entry.fileName === file);
                return (
                  <span
                    key={file}
                    className="inline-flex items-center gap-1.5 rounded-full bg-[var(--surface-sunken)] px-2.5 py-0.5 text-[11.5px] text-ink-soft"
                  >
                    {file}
                    {change && <ChangeCount added={change.added} removed={change.removed} />}
                  </span>
                );
              })}
            </div>
          )}
          {turn.codeTail && <CodeWindow code={turn.codeTail} fileName={turn.lastFile} live={false} />}
        </div>
      )}

      {turn.message && (
        <div className="text-[15px] leading-relaxed text-ink">
          <Markdown content={turn.message} />
        </div>
      )}

      <div className="flex items-center gap-2 pt-0.5">
        <button
          type="button"
          onClick={onOpen}
          disabled={opening}
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border-0 bg-ink-rich px-4 py-2 text-[13px] font-medium text-white shadow-[0_1px_2px_rgba(0,0,0,0.06)] transition-opacity hover:opacity-90 disabled:cursor-default disabled:opacity-70"
        >
          {opening ? (
            <LoaderCircle size={13} className="animate-spin" />
          ) : (
            <Play size={13} strokeWidth={2.2} fill="currentColor" />
          )}
          {opening ? t("Opening…") : t("Open")}
        </button>
        <button
          type="button"
          onClick={onShowFiles}
          className="inline-flex cursor-pointer items-center gap-1.5 rounded-xl border border-[var(--border)] bg-transparent px-3.5 py-2 text-[13px] text-ink transition-colors hover:border-[var(--border-strong)]"
        >
          <FolderOpen size={13} strokeWidth={1.9} />
          {t("Show files")}
        </button>
      </div>
    </div>
  );
}

function ProjectMenu({
  projects,
  active,
  onSelect,
  onNew,
}: {
  projects: VibeProject[];
  active: VibeProject | null;
  onSelect: (id: string) => void;
  onNew: () => void;
}) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const close = () => setOpen(false);
    window.addEventListener("click", close);
    return () => window.removeEventListener("click", close);
  }, [open]);

  return (
    <div className="relative">
      <button
        type="button"
        onClick={(event) => {
          event.stopPropagation();
          setOpen((current) => !current);
        }}
        className="flex cursor-pointer items-center gap-1.5 rounded-xl border-0 bg-transparent px-2 py-1 text-ink transition-colors hover:bg-[var(--surface-sunken)]"
      >
        <span className="text-[17px]" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>
          {active?.name ?? t("New project")}
        </span>
        {projects.length > 0 && <ChevronDown size={14} className="text-ink-faint" />}
      </button>
      {open && projects.length > 0 && (
        <div
          onClick={(event) => event.stopPropagation()}
          className="absolute left-0 top-full z-20 mt-1.5 w-[260px] overflow-hidden rounded-[var(--radius-xl)] border border-[var(--border)] bg-[var(--surface-card)] p-1.5 shadow-[var(--shadow-lg)]"
        >
          <button
            type="button"
            onClick={() => {
              setOpen(false);
              onNew();
            }}
            className="flex w-full cursor-pointer items-center gap-2 rounded-lg border-0 bg-transparent px-2.5 py-2 text-left text-[13px] font-medium text-[var(--accent-strong)] hover:bg-[var(--accent-tint)]"
          >
            <Plus size={14} strokeWidth={2.2} />
            {t("New project")}
          </button>
          <div className="my-1 h-px bg-[var(--divider)]" />
          <div className="no-scrollbar max-h-[280px] overflow-y-auto">
            {projects.map((project) => (
              <button
                key={project.id}
                type="button"
                onClick={() => {
                  setOpen(false);
                  onSelect(project.id);
                }}
                className={`flex w-full cursor-pointer items-center rounded-lg border-0 px-2.5 py-2 text-left text-[13px] ${
                  project.id === active?.id ? "bg-[var(--sidebar-active)] text-ink" : "bg-transparent text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                }`}
              >
                <span className="truncate">{project.name}</span>
              </button>
            ))}
          </div>
        </div>
      )}
    </div>
  );
}

export default function VibeCode({
  initialDraft = "",
  onInitialDraftConsumed,
}: {
  /** A request carried over from the chat's "open it in Code?" offer. Typed
   *  into the box, never sent: the person reads it and presses go. */
  initialDraft?: string;
  onInitialDraftConsumed?: () => void;
} = {}) {
  const { projects, active, createProject, renameProject, selectProject, setProjectModel, addTurn, updateTurn } = useVibeProjects();
  const [sessions, setSessions] = useState<Record<string, CodingAgentSessionSnapshot>>({});
  const [draft, setDraft] = useState("");
  useEffect(() => {
    if (!initialDraft) return;
    setDraft(initialDraft);
    onInitialDraftConsumed?.();
    // Only a new carried-over request should replace what is in the box.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [initialDraft]);
  const [notice, setNotice] = useState("");
  // A notice is about something that just happened, so it goes away on its own.
  // "Opened the project folder." used to sit there until the next build — the
  // folder had been opened and closed long before (2026-09-20).
  useEffect(() => {
    if (!notice) return;
    const timer = window.setTimeout(() => setNotice(""), 6_000);
    return () => window.clearTimeout(timer);
  }, [notice]);
  const [starting, setStarting] = useState(false);
  const [lookingUp, setLookingUp] = useState(false);
  // Files waiting to go into the project with the next request.
  const [attachments, setAttachments] = useState<File[]>([]);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const attach = useCallback((files: File[]) => {
    if (files.length) setAttachments((current) => [...current, ...files]);
  }, []);
  const [buildMode, setBuildMode] = useBuildMode();
  const [opening, setOpening] = useState(false);
  const [previewUrl, setPreviewUrl] = useState<string | null>(null);
  const [previewKey, setPreviewKey] = useState(0);

  // Clear preview when switching projects so another project's app never lingers.
  useEffect(() => {
    setPreviewUrl(null);
  }, [active?.id]);

  // ---- which AI builds, and whether it may look things up online
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [lastModelId, setLastModelId] = useState<string | null>(readLastVibeModel);
  const modelId = active ? active.modelId ?? null : lastModelId;
  const [onlineEnabled, setOnlineEnabled] = useState(false);
  const [onlineAvailable, setOnlineAvailable] = useState(false);
  const [onlineBusy, setOnlineBusy] = useState(false);
  const online = onlineAvailable && onlineEnabled;

  useEffect(() => {
    const refreshModels = () => {
      invoke<ModelStatus[]>("list_models").then(setModels).catch(() => {});
    };
    refreshModels();
    invoke<boolean>("get_online_mode").then(setOnlineEnabled).catch(() => setOnlineEnabled(false));
    invoke<boolean>("online_feature_ready").then(setOnlineAvailable).catch(() => setOnlineAvailable(false));
    window.addEventListener("gc-model-changed", refreshModels);
    const unlisten = listen<boolean>("online-mode-changed", (event) => setOnlineEnabled(event.payload));
    return () => {
      window.removeEventListener("gc-model-changed", refreshModels);
      void unlisten.then((stop) => stop());
    };
  }, []);

  const pickModel = useCallback(
    (id: string | null) => {
      setLastModelId(id);
      saveLastVibeModel(id);
      if (active) setProjectModel(active.id, id);
    },
    [active, setProjectModel],
  );

  const toggleOnline = useCallback(async () => {
    if (!onlineAvailable || onlineBusy) return;
    const next = !onlineEnabled;
    setOnlineBusy(true);
    try {
      await invoke("set_online_mode", { enabled: next });
      setOnlineEnabled(next);
    } catch (cause) {
      setNotice(cleanError(cause));
    } finally {
      setOnlineBusy(false);
    }
  }, [onlineAvailable, onlineBusy, onlineEnabled]);
  const threadRef = useRef<HTMLDivElement>(null);

  const activeAgentId = active ? agentIdFor(active.id) : null;
  const activeSession = activeAgentId ? sessions[activeAgentId] ?? null : null;
  const lastTurn = active?.turns[active.turns.length - 1] ?? null;
  const working = lastTurn?.state === "working";
  const now = useNow(working);

  // ---- follow every Vibecoder project's coding jobs, whichever is on screen
  useEffect(() => {
    let cancelled = false;
    const unsubs: Array<() => void> = [];

    const accept = (snapshot: CodingAgentSessionSnapshot) =>
      setSessions((current) => {
        const previous = current[snapshot.agentId];
        if (previous && previous.jobId === snapshot.jobId && previous.updatedAtMs > snapshot.updatedAtMs) return current;
        // Session updates don't carry the code already streamed; keep it.
        const outputPreview =
          previous && previous.jobId === snapshot.jobId && previous.outputPreview.length > snapshot.outputPreview.length
            ? previous.outputPreview
            : snapshot.outputPreview;
        return { ...current, [snapshot.agentId]: { ...snapshot, outputPreview } };
      });

    listen<CodingAgentSessionSnapshot>("coding-agent-session", (event) => {
      if (!cancelled && projectIdFromAgent(event.payload.agentId)) accept(event.payload);
    })
      .then((unsubscribe) => (cancelled ? unsubscribe() : unsubs.push(unsubscribe)))
      .catch(() => {});

    listen<CodingAgentOutputEvent>("coding-agent-output", (event) => {
      const payload = event.payload;
      if (cancelled || !projectIdFromAgent(payload.agentId)) return;
      setSessions((current) => {
        const session = current[payload.agentId];
        if (!session || session.jobId !== payload.jobId || TERMINAL.has(session.runtimeState)) return current;
        if (payload.outputChars <= session.outputChars) return current;
        const unseen = payload.outputChars - session.outputChars;
        const chunk = Array.from(payload.chunk);
        const fresh = unseen < chunk.length ? chunk.slice(-unseen).join("") : payload.chunk;
        // A new file starts a clean window, like watching someone open the next file.
        const switchedFile = payload.fileName && session.currentFile && payload.fileName !== session.currentFile;
        return {
          ...current,
          [payload.agentId]: {
            ...session,
            currentFile: payload.fileName || session.currentFile,
            outputPreview: `${switchedFile ? "" : session.outputPreview}${fresh}`.slice(-MAX_LIVE_CODE),
            outputChars: payload.outputChars,
          },
        };
      });
    })
      .then((unsubscribe) => (cancelled ? unsubscribe() : unsubs.push(unsubscribe)))
      .catch(() => {});

    void invoke<CodingAgentSessionSnapshot[]>("get_coding_agent_sessions")
      .then((list) => {
        if (cancelled || !Array.isArray(list)) return;
        list.filter((session) => projectIdFromAgent(session.agentId)).forEach(accept);
      })
      .catch(() => {});

    return () => {
      cancelled = true;
      unsubs.forEach((unsubscribe) => unsubscribe());
    };
  }, []);

  // ---- fold finished jobs into their turns (for every project, not only this one)
  useEffect(() => {
    for (const project of projects) {
      const turn = project.turns[project.turns.length - 1];
      if (!turn || turn.state !== "working" || !turn.jobId) continue;
      const session = sessions[agentIdFor(project.id)];
      if (!session || session.jobId !== turn.jobId || !TERMINAL.has(session.runtimeState)) continue;
      updateTurn(project.id, turn.id, {
        state: turnStateFor(session.runtimeState),
        endedAt: session.updatedAtMs || Date.now(),
        filesChanged: session.filesChanged,
        changes: session.plannedFiles
          .filter((file) => (file.added ?? 0) > 0 || (file.removed ?? 0) > 0)
          .map((file) => ({
            fileName: file.fileName,
            added: file.added ?? 0,
            removed: file.removed ?? 0,
          })),
        message: session.message,
        codeTail: trimCode(session.outputPreview),
        lastFile: session.currentFile,
        plan: turn.mode === "plan"
          ? session.plannedFiles.map((file) => ({ fileName: file.fileName, brief: file.brief }))
          : undefined,
        review: session.pendingReview ?? undefined,
        reviewState: session.pendingReview ? "pending" : undefined,
      });
    }
  }, [projects, sessions, updateTurn]);

  // ---- a turn left "working" by a previous app session has nothing to finish it
  const checkedOrphans = useRef(false);
  useEffect(() => {
    if (checkedOrphans.current) return;
    const timer = window.setTimeout(() => {
      checkedOrphans.current = true;
      for (const project of projects) {
        const turn = project.turns[project.turns.length - 1];
        if (!turn || turn.state !== "working") continue;
        const session = sessions[agentIdFor(project.id)];
        if (!session || session.jobId !== turn.jobId) {
          updateTurn(project.id, turn.id, {
            state: "stopped",
            endedAt: Date.now(),
            message: t("GreenCube closed before this finished. Ask again to pick it back up."),
          });
        }
      }
    }, 1_500);
    return () => window.clearTimeout(timer);
  }, [projects, sessions, updateTurn]);

  // ---- keep the newest turn in view, unless the person scrolled up to read; a new turn of
  // theirs brings the view back down.
  const threadFollowing = useRef(true);
  useEffect(() => {
    threadFollowing.current = true;
  }, [active?.turns.length]);
  useEffect(() => {
    const element = threadRef.current;
    if (element && threadFollowing.current) element.scrollTop = element.scrollHeight;
  }, [active?.turns.length, activeSession?.outputChars, lastTurn?.state]);

  const send = useCallback(
    async (text: string, label?: string) => {
      const prompt = text.trim();
      if (!prompt || starting || working) return;
      setNotice("");
      // The request decides the mode when it says so: "just a plan" in Auto,
      // "go ahead" after a plan.
      let mode: BuildMode = buildMode;
      let request = prompt;
      let modeNote = "";
      if (mode !== "plan" && asksForPlanOnly(prompt)) {
        rememberModeBeforePlan(mode);
        setBuildMode("plan");
        mode = "plan";
        modeNote = t("Switched to Plan: nothing changes until you say go ahead.");
      } else if (mode === "plan" && asksToGoAhead(prompt)) {
        const lastPlan = active ? [...active.turns].reverse().find((t) => t.mode === "plan") : undefined;
        if (lastPlan) {
          mode = modeBeforePlan();
          setBuildMode(mode);
          request = buildThePlan(lastPlan.prompt);
          modeNote = mode === "manual"
            ? t("Building the plan. You'll see each change before it's saved.")
            : t("Building the plan.");
        }
      }
      setStarting(true);
      const project = active ?? createProject(nameFromPrompt(prompt), modelId);
      // Started with "hello": name it after the first real request instead.
      if (active && (active.name === "New project" || active.name === t("New project")) && !saysNothingToNameAfter(prompt)) {
        renameProject(active.id, nameFromPrompt(prompt));
      }
      const turn = addTurn(project.id, label ?? prompt, mode);
      if (modeNote) setNotice(modeNote);
      setDraft("");
      const agentId = agentIdFor(project.id);
      const files = attachments;
      setAttachments([]);
      try {
        const folderPath = await invoke<string>("ensure_local_coding_agent", { agentId, name: project.name });
        if (files.length) {
          const { saved, failed } = await addFilesToProject(folderPath, files);
          if (saved.length) request = `${request}\n\nFiles I added to the project folder: ${saved.join(", ")}.`;
          if (failed.length) setNotice(t("Could not add {files} to the project.", { files: failed.join(", ") }));
        }
        // Online means GreenCube looks things up before it builds. Finding
        // nothing is not a reason to stop: it builds from what it already knows.
        let referenceContext: string | null = null;
        if (online) {
          setLookingUp(true);
          try {
            referenceContext = await researchCodeReferences(prompt);
          } catch {
            setNotice(t("Nothing useful turned up online, so GreenCube is building from what it already knows."));
          } finally {
            setLookingUp(false);
          }
        }
        const result = await invoke<{ session: CodingAgentSessionSnapshot; queuePosition: number }>(
          "start_coding_agent_task",
          { agentId, prompt: request, referenceContext, modelId, buildMode: mode },
        );
        setSessions((current) => ({
          ...current,
          [agentId]: { ...result.session, queuePosition: result.queuePosition || result.session.queuePosition },
        }));
        updateTurn(project.id, turn.id, { jobId: result.session.jobId, startedAt: Date.now() });
      } catch (cause) {
        updateTurn(project.id, turn.id, { state: "error", endedAt: Date.now(), message: cleanError(cause) });
      } finally {
        setStarting(false);
      }
    },
    [active, addTurn, attachments, buildMode, createProject, modelId, online, renameProject, setBuildMode, starting, updateTurn, working],
  );

  const acceptReview = useCallback(
    async (turn: VibeTurn) => {
      if (!active || !turn.review) return;
      updateTurn(active.id, turn.id, { reviewState: "applying" });
      try {
        const written = await invoke<string[]>("apply_pending_review", {
          id: turn.review.id,
          accepted: turn.review.files.map((file) => file.fileName),
        });
        updateTurn(active.id, turn.id, {
          reviewState: "accepted",
          filesChanged: written,
          message: `Saved ${written.length} ${written.length === 1 ? "file" : "files"}.`,
        });
      } catch (cause) {
        updateTurn(active.id, turn.id, { reviewState: "pending", message: cleanError(cause) });
        setNotice(cleanError(cause));
      }
    },
    [active, updateTurn],
  );

  const discardReview = useCallback(
    async (turn: VibeTurn) => {
      if (!active || !turn.review) return;
      await invoke("discard_pending_review", { id: turn.review.id }).catch(() => {});
      updateTurn(active.id, turn.id, { reviewState: "discarded" });
    },
    [active, updateTurn],
  );

  const stop = useCallback(async () => {
    if (!activeAgentId) return;
    try {
      await invoke("stop_coding_agent_task", { agentId: activeAgentId });
    } catch (cause) {
      setNotice(cleanError(cause));
    }
  }, [activeAgentId]);

  const open = useCallback(
    async (folder: boolean) => {
      if (!activeAgentId || opening) return;
      setNotice("");
      try {
        // An app has to be running before there is anything to open, and on a
        // cold project its parts have to be downloaded first. Both take real
        // time, so the button says what is happening instead of going quiet.
        const plan = folder
          ? null
          : await invoke<CodingProjectOpenPlan>("plan_coding_project_open", { agentId: activeAgentId });
        if (plan?.kind === "app") {
          setOpening(true);
          if (plan.needsInstall) {
            setNotice(t("Getting the parts this app needs. This happens once and can take a few minutes."));
            const failure = await runProjectTask(plan.path, "install", INSTALL_TIMEOUT_MS);
            if (failure) {
              setNotice(failure);
              return;
            }
          }
          setNotice(t("Starting your app…"));
          const { url, error } = await startProjectApp(plan.path);
          if (error) {
            setNotice(error);
            return;
          }
          setPreviewUrl(url);
          setPreviewKey((k) => k + 1);
          setNotice("");
          return;
        }
        const opened = await invoke<{ kind: string; path: string }>("open_coding_project", {
          agentId: activeAgentId,
          folder,
          inApp: !folder,
        });
        if (!folder && opened.kind === "page" && /^https?:\/\/(?:127\.0\.0\.1|localhost)(?::\d+)?\//i.test(opened.path)) {
          setPreviewUrl(opened.path);
          setPreviewKey((k) => k + 1);
          setNotice("");
          return;
        }
        setNotice(opened.kind === "page" ? t("Opened in your browser.") : t("Opened the project folder."));
      } catch (cause) {
        setNotice(cleanError(cause));
      } finally {
        setOpening(false);
      }
    },
    [activeAgentId, opening],
  );

  const turns = useMemo(() => active?.turns ?? [], [active]);

  const attachmentChips = (
    <>
      <input
        ref={fileInputRef}
        type="file"
        multiple
        className="hidden"
        onChange={(event) => {
          attach(Array.from(event.target.files ?? []));
          event.target.value = "";
        }}
      />
      {attachments.length > 0 && (
        <div className="mt-2 flex flex-wrap gap-1.5">
          {attachments.map((file, index) => (
            <span
              key={`${file.name}-${index}`}
              className="flex items-center gap-1 rounded-full border border-[var(--border)] bg-[var(--surface-card)] py-1 pl-3 pr-1.5 text-[12px] text-ink-soft"
            >
              {file.name}
              <button
                type="button"
                aria-label={`Remove ${file.name}`}
                onClick={() => setAttachments((current) => current.filter((_, i) => i !== index))}
                className="flex cursor-pointer items-center rounded-full border-0 bg-transparent p-0.5 text-ink-faint hover:text-ink"
              >
                <X size={12} />
              </button>
            </span>
          ))}
        </div>
      )}
    </>
  );

  const composerControls = (
    <div className="flex items-center gap-1">
      <BuildModePicker compact />
      <ModelPicker models={models} selectedId={modelId} onSelect={pickModel} disabled={working || starting} />
      <OnlineModeToggle
        enabled={onlineEnabled}
        available={onlineAvailable}
        busy={onlineBusy}
        onToggle={() => void toggleOnline()}
      />
    </div>
  );
  const empty = turns.length === 0;
  const wasWorkingRef = useRef(false);
  useEffect(() => {
    if (wasWorkingRef.current && !working && previewUrl) {
      setPreviewKey((k) => k + 1);
    }
    wasWorkingRef.current = working;
  }, [working, previewUrl]);

  return (
    <div className="flex h-full flex-col bg-cream">
      <header className="flex h-14 shrink-0 items-center gap-2 border-b border-[var(--divider)] px-5">
        <ProjectMenu
          projects={projects}
          active={active}
          onSelect={(id) => selectProject(id)}
          onNew={() => selectProject(null)}
        />
      </header>
      <CodeEngineNote
        models={models}
        onDownloaded={() => void invoke<ModelStatus[]>("list_models").then(setModels).catch(() => {})}
      />

      {empty ? (
        <div className="flex min-h-0 flex-1 flex-col items-center justify-center px-6">
          <div className="w-full max-w-[680px]">
            <h1
              className="gc-halo text-center text-[32px] text-ink"
              style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em", "--tint": "var(--m-wisteria)" } as CSSProperties}
            >
              {t("What do you want to build?")}
            </h1>
            <p className="mt-1.5 text-center text-[13.5px] text-ink-soft">
              {t("Describe it in your own words. GreenCube writes the code on your computer.")}
            </p>
            <div className="mt-7">
              <Composer
                value={draft}
                onChange={setDraft}
                onSubmit={() => void send(draft)}
                sendDisabled={!draft.trim() || starting}
                placeholder={t("A website, an app, a game…")}
                large
                leadingActions={composerControls}
                onAttachFiles={() => fileInputRef.current?.click()}
                onPasteFiles={attach}
              />
              {attachmentChips}
            </div>
            <div className="mt-4 flex flex-wrap justify-center gap-2">
              {EXAMPLES.map((example) => (
                <button
                  key={example}
                  type="button"
                  onClick={() => setDraft(t(example))}
                  className="cursor-pointer rounded-full border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12.5px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
                >
                  {t(example)}
                </button>
              ))}
            </div>
          </div>
        </div>
      ) : (
        <div className="flex min-h-0 flex-1">
          <div className="flex min-h-0 min-w-0 flex-1 flex-col">
            <div ref={threadRef} onScroll={(e) => { threadFollowing.current = nearBottom(e.currentTarget); }} className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-6 py-8">
              <div className="mx-auto flex max-w-[760px] flex-col gap-6">
                {turns.map((turn, index) => {
                  const isLast = index === turns.length - 1;
                  return (
                    <div key={turn.id} className="flex flex-col gap-4">
                      <UserBubble text={turn.prompt} />
                      {turn.state === "working" ? (
                        <WorkingTurn session={isLast ? activeSession : null} turn={turn} now={now} lookingUp={isLast && lookingUp} />
                      ) : (
                        <FinishedTurn
                          turn={turn}
                          onOpen={() => void open(false)}
                          opening={opening}
                          onShowFiles={() => void open(true)}
                          onRetry={() => void send(turn.prompt)}
                          planMode={buildMode === "plan"}
                          onBuildPlan={() => {
                            const lines = (turn.plan ?? []).map((file) => `${file.fileName} | ${file.brief}`).join("\n");
                            void send(`${turn.prompt}\n\nBuild exactly this plan:\n${lines}`, t("Build this plan"));
                          }}
                          onAccept={() => void acceptReview(turn)}
                          onDiscard={() => void discardReview(turn)}
                        />
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
            <div className="shrink-0 px-6 pb-5 pt-2">
              <div className="mx-auto max-w-[760px]">
                {notice && <div className="mb-2 text-center text-[12.5px] text-ink-soft">{notice}</div>}
                <Composer
                  value={draft}
                  onChange={setDraft}
                  onSubmit={() => void send(draft)}
                  onStop={() => void stop()}
                  streaming={working}
                  sendDisabled={!draft.trim() || starting || working}
                  placeholder={working ? t("GreenCube is working…") : t("Ask for a change…")}
                  leadingActions={composerControls}
                  onAttachFiles={() => fileInputRef.current?.click()}
                  onPasteFiles={attach}
                  attachDisabled={working || starting}
                />
                {attachmentChips}
              </div>
            </div>
          </div>
          {previewUrl && (
            <div className="flex min-h-0 min-w-0 flex-1 flex-col border-l border-[var(--divider)] bg-[var(--surface-card)]">
              <div className="flex h-11 shrink-0 items-center gap-2 border-b border-[var(--divider)] px-3.5">
                <span className="truncate text-[12.5px] font-medium text-ink">{active?.name || t("Preview")}</span>
                <div className="flex-1" />
                <button
                  type="button"
                  onClick={() => setPreviewKey((k) => k + 1)}
                  title={t("Reload preview")}
                  aria-label={t("Reload preview")}
                  className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-soft transition-colors hover:bg-[var(--chip-warm)] hover:text-ink"
                >
                  <RotateCw size={13} strokeWidth={2} />
                </button>
                <button
                  type="button"
                  onClick={() => void invoke("open_local_preview", { url: previewUrl }).catch((e) => setNotice(cleanError(e)))}
                  title={t("Open in browser")}
                  className="flex cursor-pointer items-center gap-1 rounded-md border border-[var(--border)] bg-transparent px-2.5 py-1 text-[11.5px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
                >
                  <ExternalLink size={12} strokeWidth={2} />
                  {t("Open in browser")}
                </button>
                <button
                  type="button"
                  onClick={() => setPreviewUrl(null)}
                  title={t("Close preview")}
                  aria-label={t("Close preview")}
                  className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-soft transition-colors hover:bg-[var(--chip-warm)] hover:text-ink"
                >
                  <X size={14} strokeWidth={2} />
                </button>
              </div>
              <iframe
                key={`${previewUrl}#${previewKey}`}
                src={previewUrl}
                title={active?.name || "Live preview"}
                sandbox="allow-scripts allow-same-origin allow-forms allow-modals allow-popups"
                className="min-h-0 w-full flex-1 border-0 bg-white"
              />
            </div>
          )}
        </div>
      )}
    </div>
  );
}
