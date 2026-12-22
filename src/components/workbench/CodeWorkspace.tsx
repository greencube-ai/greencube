import { useEffect, useMemo, useRef, useState } from "react";
import Editor, { DiffEditor } from "@monaco-editor/react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { localAssets, withLocalAssetsInline } from "../../lib/previewInline";
import {
  ArrowUp,
  Braces,
  Check,
  Circle,
  Clipboard,
  Clock3,
  Code2,
  ChevronDown,
  ChevronRight,
  Eye,
  FileCode2,
  FilePlus2,
  Folder,
  FolderOpen,
  ListChecks,
  Maximize2,
  Monitor,
  MoreHorizontal,
  PackagePlus,
  Pencil,
  Play,
  RefreshCw,
  RotateCcw,
  Smartphone,
  Sparkles,
  Square,
  StopCircle,
  Tablet,
  Terminal,
  Trash2,
  X,
} from "lucide-react";
import ConfirmDialog from "../ConfirmDialog";
import ChangeCount from "../ChangeCount";
import ProjectTerminal from "./ProjectTerminal";
import BuildModePicker from "../code/BuildModePicker";
import { modeBeforePlan, rememberModeBeforePlan, useBuildMode, type BuildMode } from "../../lib/buildMode";
import { asksForPlanOnly, asksToGoAhead, buildThePlan } from "../../lib/codeIntent";
import { Markdown } from "../Markdown";
import monaco from "../../monaco";
import { codePromptNeedsOnline, researchCodeReferences } from "../../workbench/codeOnline";
import { WbButton, WbField, WbModal, wbInputClass } from "./WorkbenchUi";
import { t } from "../../i18n";

type GenTarget = "create" | "edit" | null;
type CodePreviewViewport = "responsive" | "desktop" | "tablet" | "mobile";
type CodeTaskPreviewState = "starting" | "ready" | "failed" | "stopped";

// See the comment at the "code-gen-token" listener for why this exists —
// bounds render cost for the live preview, not the actual generation length.
const STREAM_PREVIEW_CHAR_LIMIT = 4_000;

interface CodeProjectFile {
  name: string;
  language: string;
  size: number;
}

interface ReviewSummary {
  id: string;
  files: { fileName: string; isNew: boolean }[];
}

interface PendingChange {
  fileName: string;
  original: string | null;
  proposed: string;
}

interface CodeGenDoneEvent {
  content: string;
  file_name: string;
  action: "created" | "edited" | "project" | "plan" | "review";
  language: string;
  detected_template: string | null;
  files_changed: string[];
  plan: PlannedFileInfo[];
  pending_review: ReviewSummary | null;
  /** What the engine said while writing, outside the code. */
  notes?: string | null;
}

interface PlannedFileInfo {
  file_name: string;
  language: string;
  brief: string;
}

interface CodeGenPlanEvent {
  files: PlannedFileInfo[];
  /** Set when the planner asked for more files than this machine allows; the
      build is the first `files.length` of that many, most important first. */
  trimmed_from?: number | null;
}

interface CodeGenStepEvent {
  index: number;
  total: number;
  file_name: string;
  brief: string;
  /** Lines added and removed once the file has been written. */
  added?: number;
  removed?: number;
}

interface CodeGenerationStatus {
  active: boolean;
  stopping: boolean;
  phase: string;
  planned_files: string[];
  current_file: string | null;
  completed_files: number;
  total_files: number;
}

type CodeTaskName = "install" | "dev" | "build" | "test";

interface CodeProjectScript {
  name: string;
  command: string;
  runnable: boolean;
}

interface CodeProjectTasks {
  folder_path: string;
  package_name: string | null;
  package_manager: string;
  has_node_modules: boolean;
  available_tasks: string[];
  scripts: CodeProjectScript[];
}

interface CodeTaskStatus {
  active: boolean;
  stopping: boolean;
  run_id: string | null;
  task: string | null;
  folder_path: string | null;
  started_at_ms: number | null;
  preview: CodeTaskPreviewEvent | null;
}

/** Monaco language for a path, for showing a change to a file that is not open. */
function languageForPath(path: string): string {
  const extension = path.split(".").pop()?.toLowerCase() ?? "";
  const map: Record<string, string> = {
    ts: "typescript", tsx: "typescript", js: "javascript", jsx: "javascript", mjs: "javascript", cjs: "javascript",
    json: "json", html: "html", htm: "html", css: "css", scss: "scss", md: "markdown", rs: "rust", py: "python",
    toml: "ini", yml: "yaml", yaml: "yaml", sh: "shell", ps1: "powershell",
  };
  return map[extension] ?? "plaintext";
}

/** One request in the Developer AI conversation and what came of it. */
interface AiTurn {
  id: string;
  prompt: string;
  /** The file it was about, or null for the whole project. */
  fileName: string | null;
  outcome: { kind: "done" | "review" | "error"; text: string } | null;
  /** Plan mode: the files the AI would touch. */
  plan?: PlannedFileInfo[];
  /** Manual mode: changes waiting to be accepted. */
  review?: ReviewSummary;
  reviewState?: "pending" | "applying" | "accepted" | "discarded";
}

interface CodeTaskStart {
  run_id: string;
  task: string;
  folder_path: string;
  preview: CodeTaskPreviewEvent | null;
}

interface CodeTaskPreviewEvent {
  run_id: string;
  folder_path: string;
  url: string;
  state: CodeTaskPreviewState;
  revision: number;
  http_status: number | null;
  document_title: string | null;
  message: string;
  updated_at_ms: number;
}

interface CodeTaskOutputEvent {
  run_id: string;
  task: string;
  stream: "stdout" | "stderr";
  chunk: string;
}

interface CodeTaskExitEvent {
  run_id: string;
  task: string;
  success: boolean;
  code: number | null;
  stopped: boolean;
  message: string;
}

interface PendingOnlineCodeRequest {
  mode: "create" | "edit";
  prompt: string;
}

interface ExplorerNode {
  name: string;
  path: string;
  file: CodeProjectFile | null;
  children: ExplorerNode[];
}

interface PendingFileSave {
  folder: string;
  name: string;
  content: string;
  timeout: number | null;
}

function normalizedPath(path: string | null | undefined): string {
  return (path ?? "")
    .replace(/\\/g, "/")
    .replace(/\/+$/, "")
    .toLowerCase();
}

function safeLoopbackPreviewUrl(value: string): string | null {
  try {
    const url = new URL(value);
    const port = Number(url.port);
    if (
      url.protocol !== "http:"
      || url.hostname !== "127.0.0.1"
      || !url.port
      || !Number.isInteger(port)
      || port < 1
      || port > 65_535
      || url.username
      || url.password
    ) {
      return null;
    }
    return url.toString();
  } catch {
    return null;
  }
}

function isCodeTaskPreviewState(value: string): value is CodeTaskPreviewState {
  return value === "starting"
    || value === "ready"
    || value === "failed"
    || value === "stopped";
}

function normalizeCodeTaskPreview(
  preview: CodeTaskPreviewEvent | null | undefined,
): CodeTaskPreviewEvent | null {
  if (
    !preview
    || !preview.run_id
    || !preview.folder_path
    || !isCodeTaskPreviewState(preview.state)
    || !Number.isSafeInteger(preview.revision)
    || preview.revision < 0
  ) {
    return null;
  }
  const url = safeLoopbackPreviewUrl(preview.url);
  if (!url) return null;
  return {
    ...preview,
    url,
    message: preview.message || t("Local project preview"),
  };
}

function acceptNewerCodeTaskPreview(
  current: CodeTaskPreviewEvent | null,
  incoming: CodeTaskPreviewEvent,
): CodeTaskPreviewEvent {
  if (!current || current.run_id !== incoming.run_id) return incoming;
  return incoming.revision > current.revision ? incoming : current;
}

const CODE_PREVIEW_VIEWPORTS: Record<
  Exclude<CodePreviewViewport, "responsive">,
  { width: number; height: number }
> = {
  desktop: { width: 1280, height: 800 },
  tablet: { width: 768, height: 900 },
  mobile: { width: 390, height: 760 },
};

function basename(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

function FileGlyph({ name }: { name: string }) {
  const ext = name.split(".").pop()?.toLowerCase();
  const color = ext === "ts" || ext === "tsx"
    ? "#6f8da8"
    : ext === "js" || ext === "jsx"
      ? "#aa904b"
      : ext === "html"
        ? "#b26b4d"
        : ext === "css"
          ? "#8673a8"
          : ext === "md"
            ? "#737e63"
            : "var(--ink-faint)";
  return <FileCode2 size={14} style={{ color }} />;
}

function buildExplorerTree(files: CodeProjectFile[]): ExplorerNode[] {
  const root: ExplorerNode = { name: "", path: "", file: null, children: [] };
  for (const file of files) {
    const parts = file.name.split("/").filter(Boolean);
    let parent = root;
    parts.forEach((part, index) => {
      const isFile = index === parts.length - 1;
      const path = parts.slice(0, index + 1).join("/");
      let child = parent.children.find((entry) => entry.name === part && Boolean(entry.file) === isFile);
      if (!child) {
        child = { name: part, path, file: isFile ? file : null, children: [] };
        parent.children.push(child);
      }
      parent = child;
    });
  }
  const sort = (nodes: ExplorerNode[]) => {
    nodes.sort((left, right) => {
      if (Boolean(left.file) !== Boolean(right.file)) return left.file ? 1 : -1;
      return left.name.localeCompare(right.name, undefined, { sensitivity: "base" });
    });
    nodes.forEach((node) => sort(node.children));
  };
  sort(root.children);
  return root.children;
}

function ExplorerTree({
  nodes,
  depth,
  activeFile,
  collapsed,
  onToggleFolder,
  onOpenFile,
  fileMenuName,
  onToggleFileMenu,
  onRename,
  onDelete,
  dirtyFiles,
}: {
  nodes: ExplorerNode[];
  depth: number;
  activeFile: string | null;
  collapsed: Set<string>;
  onToggleFolder: (path: string) => void;
  onOpenFile: (path: string) => void;
  fileMenuName: string | null;
  onToggleFileMenu: (path: string) => void;
  onRename: (path: string) => void;
  onDelete: (path: string) => void;
  dirtyFiles: Set<string>;
}) {
  return (
    <>
      {nodes.map((node) => {
        if (!node.file) {
          const isCollapsed = collapsed.has(node.path);
          return (
            <div key={`folder:${node.path}`}>
              <button
                type="button"
                onClick={() => onToggleFolder(node.path)}
                className="flex w-full cursor-pointer items-center gap-1.5 rounded-lg border-0 bg-transparent py-1.5 pr-2 text-left text-[11.5px] text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                style={{ paddingLeft: 8 + depth * 13 }}
              >
                {isCollapsed ? <ChevronRight size={12} /> : <ChevronDown size={12} />}
                {isCollapsed ? <Folder size={13} /> : <FolderOpen size={13} />}
                <span className="truncate">{node.name}</span>
              </button>
              {!isCollapsed ? (
                <ExplorerTree
                  nodes={node.children}
                  depth={depth + 1}
                  activeFile={activeFile}
                  collapsed={collapsed}
                  onToggleFolder={onToggleFolder}
                  onOpenFile={onOpenFile}
                  fileMenuName={fileMenuName}
                  onToggleFileMenu={onToggleFileMenu}
                  onRename={onRename}
                  onDelete={onDelete}
                  dirtyFiles={dirtyFiles}
                />
              ) : null}
            </div>
          );
        }
        const isActive = activeFile === node.path;
        return (
          <div key={`file:${node.path}`} className="group relative">
            <button
              type="button"
              onClick={() => onOpenFile(node.path)}
              className={`mb-0.5 flex w-full cursor-pointer items-center gap-2 rounded-lg border-0 py-1.5 pr-8 text-left text-[11.5px] transition-colors ${isActive ? "bg-[var(--accent-tint)] font-medium text-[var(--accent-ink)]" : "bg-transparent text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"}`}
              style={{ paddingLeft: 20 + depth * 13 }}
            >
              <FileGlyph name={node.name} />
              <span className="truncate">{node.name}</span>
              {dirtyFiles.has(node.path) ? <span className="ml-auto h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent-ink)]" title={t("Unsaved changes")} /> : null}
            </button>
            <button
              type="button"
              onClick={() => onToggleFileMenu(node.path)}
              aria-label={t("Options for {file}", { file: node.path })}
              className="absolute right-1 top-1/2 flex h-[23px] w-[23px] -translate-y-1/2 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint opacity-0 hover:bg-[var(--surface-sunken)] group-hover:opacity-100"
            >
              <MoreHorizontal size={13} />
            </button>
            {fileMenuName === node.path ? (
              <div className="absolute right-1 top-7 z-30 w-32 overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-card)] py-1 shadow-lg">
                <button type="button" onClick={() => onRename(node.path)} className="flex w-full cursor-pointer items-center gap-2 border-0 bg-transparent px-3 py-2 text-left text-[11px] text-ink-soft hover:bg-[var(--surface-sunken)]"><Pencil size={12} /> {t("Rename")}</button>
                <button type="button" onClick={() => onDelete(node.path)} className="flex w-full cursor-pointer items-center gap-2 border-0 bg-transparent px-3 py-2 text-left text-[11px] text-[var(--danger)] hover:bg-[var(--danger-bg)]"><Trash2 size={12} /> {t("Delete")}</button>
              </div>
            ) : null}
          </div>
        );
      })}
    </>
  );
}

function CodePreview({
  content,
  language,
  projectPreview,
  reloadKey,
  viewport,
  onDismissProjectPreview,
}: {
  content: string;
  language: string;
  projectPreview: CodeTaskPreviewEvent | null;
  reloadKey: number;
  viewport: CodePreviewViewport;
  onDismissProjectPreview: () => void;
}) {
  if (projectPreview?.state === "ready") {
    const safeUrl = safeLoopbackPreviewUrl(projectPreview.url);
    if (!safeUrl) {
      return (
        <div className="flex h-full flex-col items-center justify-center bg-[var(--code-panel)] px-8 text-center text-[var(--code-text)]">
          <X size={22} className="text-[var(--danger)]" />
          <div className="mt-3 text-[13px] font-medium">{t("The preview URL was rejected")}</div>
          <div className="mt-1 max-w-[430px] text-[10.5px] leading-4 text-ink-faint">
            {t("GreenCube only embeds backend-verified loopback previews.")}
          </div>
          <button type="button" onClick={onDismissProjectPreview} className="mt-4 h-7 cursor-pointer rounded-lg border border-[var(--divider)] bg-[var(--surface-sunken)] px-3 text-[10px] text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink">
            {t("Return to file preview")}
          </button>
        </div>
      );
    }
    const fixedViewport = viewport === "responsive"
      ? null
      : CODE_PREVIEW_VIEWPORTS[viewport];
    return (
      <div className={`h-full overflow-auto bg-[var(--code-panel)] ${fixedViewport ? "p-4" : ""}`}>
        <div
          className={`overflow-hidden bg-white shadow-2xl ${fixedViewport ? "mx-auto shrink-0 rounded-lg ring-1 ring-[var(--border)]" : "h-full w-full"}`}
          style={fixedViewport ? {
            width: fixedViewport.width,
            height: fixedViewport.height,
          } : undefined}
        >
          <iframe
            key={`${projectPreview.run_id}:${reloadKey}`}
            title={t("Running project preview")}
            src={safeUrl}
            sandbox="allow-scripts allow-forms allow-same-origin"
            referrerPolicy="no-referrer"
            className="h-full w-full border-0 bg-white"
          />
        </div>
      </div>
    );
  }
  if (projectPreview) {
    const failed = projectPreview.state === "failed";
    const stopped = projectPreview.state === "stopped";
    return (
      <div className="flex h-full flex-col items-center justify-center bg-[var(--code-panel)] px-8 text-center text-[var(--code-text)]">
        {projectPreview.state === "starting" ? (
          <Clock3 size={23} className="animate-spin text-[var(--accent-strong)]" />
        ) : stopped ? (
          <StopCircle size={23} className="text-ink-faint" />
        ) : (
          <X size={23} className={failed ? "text-[var(--danger)]" : "text-ink-faint"} />
        )}
        <div className="mt-3 text-[13px] font-medium">
          {projectPreview.state === "starting"
            ? t("Starting the local preview…")
            : stopped
              ? t("Preview stopped")
              : t("Preview could not start")}
        </div>
        <div className="mt-1 max-w-[460px] text-[10.5px] leading-4 text-ink-faint">
          {projectPreview.message}
        </div>
        {(failed || stopped) && (
          <button type="button" onClick={onDismissProjectPreview} className="mt-4 h-7 cursor-pointer rounded-lg border border-[var(--divider)] bg-[var(--surface-sunken)] px-3 text-[10px] text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink">
            {t("Return to file preview")}
          </button>
        )}
      </div>
    );
  }
  if (language === "html") {
    const previewPolicy = `<meta http-equiv="Content-Security-Policy" content="default-src 'none'; style-src 'unsafe-inline'; script-src 'unsafe-inline'; img-src data: blob:; font-src data:;">`;
    const safeContent = /<head[\s>]/i.test(content)
      ? content.replace(/<head([^>]*)>/i, `<head$1>${previewPolicy}`)
      : `${previewPolicy}${content}`;
    return (
      <iframe
        title={t("Preview")}
        srcDoc={safeContent}
        sandbox="allow-scripts"
        className="h-full w-full border-0 bg-white"
      />
    );
  }
  if (language === "markdown") {
    return (
      <div className="h-full overflow-y-auto bg-[var(--surface-card)] p-8">
        <pre className="whitespace-pre-wrap font-sans text-[14px] leading-6 text-ink">{content}</pre>
      </div>
    );
  }
  if (language === "json") {
    let formatted = content;
    let error = "";
    try {
      formatted = JSON.stringify(JSON.parse(content), null, 2);
    } catch (cause) {
      error = cause instanceof Error ? cause.message : t("Invalid JSON");
    }
    return (
      <div className="h-full overflow-y-auto bg-[var(--code-panel)] p-6 font-mono text-[13px] leading-6 text-[var(--code-text)]">
        {error ? <div className="mb-4 rounded-lg bg-[var(--danger-bg)]/30 px-3 py-2 text-[var(--danger)]">{error}</div> : null}
        <pre>{formatted}</pre>
      </div>
    );
  }
  return (
    <div className="flex h-full flex-col items-center justify-center bg-[var(--surface-card)] px-8 text-center">
      <div className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[var(--surface-sunken)] text-ink-faint"><Braces size={19} /></div>
      <div className="mt-4 text-[14px] font-medium text-ink">{t("No visual preview for {language}", { language })}</div>
      <div className="mt-1 max-w-[340px] text-[12px] leading-5 text-ink-faint">{t("The editor saves this file to disk.")}</div>
    </div>
  );
}

function ProjectPreviewStatus({ preview }: { preview: CodeTaskPreviewEvent }) {
  const ready = preview.state === "ready";
  const failed = preview.state === "failed";
  const label = ready
    ? "Live"
    : preview.state === "starting"
      ? "Starting"
      : failed
        ? "Failed"
        : "Stopped";
  const tone = ready
    ? "bg-[var(--accent)]/20 text-[var(--accent-strong)]"
    : preview.state === "starting"
      ? "bg-[var(--accent-on-dark)]/15 text-[var(--accent-strong)]"
      : failed
        ? "bg-[var(--danger-bg)]/25 text-[var(--danger)]"
        : "bg-[var(--surface-sunken)] text-ink-faint";
  return (
    <span role="status" aria-live="polite" title={preview.message} className={`flex h-6 shrink-0 items-center gap-1.5 rounded-full px-2 text-[10px] font-medium ${tone}`}>
      {preview.state === "starting" ? (
        <Clock3 size={9} className="animate-spin" />
      ) : (
        <span className={`h-1.5 w-1.5 rounded-full ${ready ? "bg-[var(--accent)]" : failed ? "bg-[var(--danger-bg)]" : "bg-[var(--border-strong)]"}`} />
      )}
      {label}
      {preview.http_status ? ` · ${preview.http_status}` : ""}
    </span>
  );
}

function ProjectPreviewControls({
  preview,
  viewport,
  onViewportChange,
  onReload,
}: {
  preview: CodeTaskPreviewEvent;
  viewport: CodePreviewViewport;
  onViewportChange: (viewport: CodePreviewViewport) => void;
  onReload: () => void;
}) {
  const viewportOptions: Array<{
    id: CodePreviewViewport;
    label: string;
    icon: typeof Maximize2;
  }> = [
    { id: "responsive", label: "Responsive", icon: Maximize2 },
    { id: "desktop", label: "Desktop", icon: Monitor },
    { id: "tablet", label: "Tablet", icon: Tablet },
    { id: "mobile", label: "Mobile", icon: Smartphone },
  ];
  return (
    <div className="flex min-w-0 items-center gap-2">
      <ProjectPreviewStatus preview={preview} />
      {preview.document_title && (
        <span className="hidden max-w-[180px] truncate text-[10px] text-ink-faint xl:block" title={preview.document_title}>
          {preview.document_title}
        </span>
      )}
      <div role="group" aria-label={t("Preview size")} className="flex items-center rounded-lg bg-[var(--surface-sunken)] p-0.5">
        {viewportOptions.map((option) => {
          const Icon = option.icon;
          const selected = viewport === option.id;
          return (
            <button
              key={option.id}
              type="button"
              aria-pressed={selected}
              aria-label={`${option.label} preview`}
              title={option.label}
              onClick={() => onViewportChange(option.id)}
              disabled={preview.state !== "ready"}
              className={`flex h-6 w-7 cursor-pointer items-center justify-center rounded-md border-0 transition-colors disabled:cursor-not-allowed disabled:opacity-30 ${selected ? "bg-[var(--sidebar-hover)] text-ink" : "bg-transparent text-ink-faint hover:text-ink"}`}
            >
              <Icon size={11} />
            </button>
          );
        })}
      </div>
      <button
        type="button"
        onClick={onReload}
        disabled={preview.state !== "ready"}
        aria-label={t("Reload project preview")}
        title={t("Reload preview")}
        className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-30"
      >
        <RefreshCw size={11} />
      </button>
    </div>
  );
}

function PlanChecklist({
  files,
  activeIndex,
  completed,
  changes,
}: {
  files: PlannedFileInfo[];
  activeIndex: number | null;
  completed: Set<number>;
  /** Lines added and removed per file, once each one has been written. */
  changes: Record<number, { added: number; removed: number }>;
}) {
  return (
    <div className="mt-5 overflow-hidden rounded-2xl border border-[var(--border)] bg-[var(--surface-card)]">
      <div className="flex h-8 items-center gap-2 border-b border-[var(--divider)] bg-[var(--surface-sunken)] px-3 text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">
        <ListChecks size={12} /> {t("Plan · {done} of {total} files", { done: completed.size, total: files.length })}
      </div>
      <div className="divide-y divide-[var(--divider)]">
        {files.map((file, index) => {
          const isDone = completed.has(index);
          const isActive = !isDone && index === activeIndex;
          return (
            <div key={file.file_name} className="flex items-start gap-2.5 px-3 py-2.5">
              <span className={`mt-0.5 flex h-4 w-4 shrink-0 items-center justify-center ${isDone ? "text-[var(--success)]" : isActive ? "text-[var(--accent-ink)]" : "text-ink-faint"}`}>
                {isDone ? <Check size={13} /> : isActive ? <Clock3 size={12} className="animate-spin" /> : <Circle size={7} fill="currentColor" />}
              </span>
              <div className="min-w-0">
                <div className={`flex items-center gap-2 text-[12px] font-medium ${isDone || isActive ? "text-ink" : "text-ink-soft"}`}>
                  <span className="truncate">{file.file_name}</span>
                  {changes[index] && (
                    <ChangeCount added={changes[index].added} removed={changes[index].removed} />
                  )}
                </div>
                <div className="truncate text-[11px] text-ink-faint">{file.brief}</div>
              </div>
            </div>
          );
        })}
      </div>
    </div>
  );
}

export default function CodeWorkspace({
  projectFolder,
  recentFolders,
  activeFileName,
  openFolderRequest,
  onSetProjectFolder,
  onSetActiveFileName,
  initialDraft = "",
  onInitialDraftConsumed,
}: {
  projectFolder: string | null;
  recentFolders: string[];
  activeFileName: string | null;
  /** From the sidebar: open this folder, or the "Open a project" page for null. */
  openFolderRequest: { folder: string | null; nonce: number } | null;
  onSetProjectFolder: (folder: string | null) => void;
  onSetActiveFileName: (name: string | null) => void;
  /** A request carried over from the chat's "open it in Code?" offer: typed
   *  into the AI box, waiting for them to press go. */
  initialDraft?: string;
  onInitialDraftConsumed?: () => void;
}) {
  const [files, setFiles] = useState<CodeProjectFile[]>([]);
  const [fileContent, setFileContent] = useState("");
  const [contentLoading, setContentLoading] = useState(false);
  const [loadedFileName, setLoadedFileName] = useState<string | null>(null);
  const [mutatingFile, setMutatingFile] = useState<string | null>(null);

  // Files stay visible at all times — "create" is just which panel the main
  // area shows, not a separate page you leave your files behind to enter.
  // Still set by navigation; the one-screen layout no longer switches on it.
  const [, setShowCreatePanel] = useState(true);
  const [newFileOpen, setNewFileOpen] = useState(false);
  const [newFileName, setNewFileName] = useState("");
  const [newFileError, setNewFileError] = useState("");
  const [renamingFile, setRenamingFile] = useState<string | null>(null);
  const [renameValue, setRenameValue] = useState("");
  const [deletingFile, setDeletingFile] = useState<string | null>(null);
  const [fileMenuName, setFileMenuName] = useState<string | null>(null);
  const [preview, setPreview] = useState(false);
  const [copied, setCopied] = useState(false);
  const [savedPulse, setSavedPulse] = useState(false);
  const [openTabs, setOpenTabs] = useState<string[]>([]);
  const [fileFilter, setFileFilter] = useState("");
  const [collapsedFolders, setCollapsedFolders] = useState<Set<string>>(new Set());
  const [dirtyFiles, setDirtyFiles] = useState<Set<string>>(new Set());
  // Checkpoint restores came from the agent console, which Developer no
  // longer embeds. The guards stay so a restore path can come back cleanly.
  const workspaceRestoreRevision = 0;
  const workspaceRestorePending = false;
  const [taskPanelOpen, setTaskPanelOpen] = useState(false);
  // Cursor-style layout: files left, editor centre, AI on the right, terminal
  // below. The AI panel is open by default; it is the reason to be here.
  const [aiPanelOpen, setAiPanelOpen] = useState(true);
  // The bottom panel, like VS Code's: a real terminal, and Output for the runs
  // GreenCube starts (Run, install, build, test). The shell only starts the
  // first time the terminal is opened.
  const [panelTab, setPanelTab] = useState<"terminal" | "output">("terminal");
  const [terminalStarted, setTerminalStarted] = useState(false);
  const shortcutRef = useRef<(event: KeyboardEvent) => void>(() => {});
  const rootRef = useRef<HTMLDivElement>(null);
  // One AI, like Cursor: a running conversation for this project session. The
  // open file rides along as a chip; remove it and the request is for the
  // whole project.
  const [aiThread, setAiThread] = useState<AiTurn[]>([]);
  const [buildMode, setBuildMode] = useBuildMode();
  const buildModeRef = useRef<BuildMode>(buildMode);
  buildModeRef.current = buildMode;
  // The request a plan was made for, so "go ahead" can build exactly that.
  const lastPlanRequestRef = useRef<string | null>(null);
  // What a finished Plan or Manual run produced, picked up by the turn it belongs to.
  const aiPendingResultRef = useRef<{ plan?: PlannedFileInfo[]; review?: ReviewSummary } | null>(null);
  const [reviewDiff, setReviewDiff] = useState<PendingChange | null>(null);
  const [aiDraft, setAiDraft] = useState("");
  // Taken into the AI box at once, even with no project open: the box keeps it
  // until one is, and the "Open a project" page says it is waiting.
  useEffect(() => {
    if (!initialDraft) return;
    setAiDraft(initialDraft);
    setAiScope("project");
    onInitialDraftConsumed?.();
  }, [initialDraft, onInitialDraftConsumed]);
  const aiSawGeneratingRef = useRef(false);
  const aiThreadRef = useRef<HTMLDivElement>(null);
  const [aiScope, setAiScope] = useState<"file" | "project">("project");
  const [projectTasks, setProjectTasks] = useState<CodeProjectTasks | null>(null);
  const [taskRunning, setTaskRunning] = useState(false);
  const [taskStopping, setTaskStopping] = useState(false);
  const [activeTask, setActiveTask] = useState<string | null>(null);
  const [taskOutput, setTaskOutput] = useState("");
  const [taskMessage, setTaskMessage] = useState("");
  const [taskPreview, setTaskPreview] = useState<CodeTaskPreviewEvent | null>(null);
  const [previewViewport, setPreviewViewport] = useState<CodePreviewViewport>("responsive");
  const [previewReloadKey, setPreviewReloadKey] = useState(0);
  // The previewed page with its own script.js / style.css written into it
  // (see lib/previewInline); null when it loads none.
  const [previewHtml, setPreviewHtml] = useState<string | null>(null);
  useEffect(() => {
    const isHtml = files.find((f) => f.name === activeFileName)?.language === "html";
    if (!preview || !isHtml || !projectFolder || !activeFileName) {
      setPreviewHtml(null);
      return undefined;
    }
    const wanted = localAssets(fileContent, activeFileName);
    if (wanted.length === 0) {
      setPreviewHtml(null);
      return undefined;
    }
    let cancelled = false;
    Promise.all(
      wanted.map((name) =>
        invoke<string>("read_code_project_file", { folderPath: projectFolder, fileName: name })
          .then((content) => [name, content] as const)
          .catch(() => null),
      ),
    ).then((read) => {
      if (cancelled) return;
      const found = Object.fromEntries(read.filter((entry): entry is readonly [string, string] => entry !== null));
      setPreviewHtml(withLocalAssetsInline(fileContent, activeFileName, found));
    });
    return () => {
      cancelled = true;
    };
  }, [preview, files, projectFolder, activeFileName, fileContent, previewReloadKey]);
  const [pendingTaskApproval, setPendingTaskApproval] = useState<CodeTaskName | null>(null);
  const [pendingOnlineCodeRequest, setPendingOnlineCodeRequest] =
    useState<PendingOnlineCodeRequest | null>(null);
  const [onlineResearchBusy, setOnlineResearchBusy] = useState(false);
  const [lastFailedTask, setLastFailedTask] = useState<string | null>(null);

  // Create-panel state. No template picker, no filename field — the AI
  // decides whether the prompt matches a page already in this project
  // (edits it) or needs a new one (picks a professional layout and a name),
  // even when nothing about layout was specified.
  const [createPrompt, setCreatePrompt] = useState("");
  const [resultMessage, setResultMessage] = useState("");

  // Ask-AI (edit) state, for the currently open file.
  const [editPrompt, setEditPrompt] = useState("");
  const [preEditSnapshot, setPreEditSnapshot] = useState<{ fileName: string; content: string } | null>(null);

  // Shared generation state — only one generation runs at a time app-wide,
  // since there's a single resident local model, whichever panel (create or
  // edit) started it.
  const [generating, setGenerating] = useState(false);
  // Separate from `generating` — the stop flag can only be noticed between
  // tokens, and on a cold-started local model the first few tokens can each
  // take many seconds, so a click can take a long time to actually land.
  // Without this, clicking Stop shows literally no change for that whole
  // stretch, which reads as "did that even register?" This flips the
  // instant the click happens, so the person sees their input was heard
  // even while the underlying generation is still catching up to it.
  const [stopping, setStopping] = useState(false);
  const [streamContent, setStreamContent] = useState("");
  // What GreenCube tells the person while it works, shown as words above the
  // code, never inside it (Hector, 2026-11-05).
  const [genNotes, setGenNotes] = useState<string[]>([]);
  // Tracks the TRUE cumulative length independently of `streamContent`,
  // which is capped for render-cost reasons (see STREAM_PREVIEW_CHAR_LIMIT)
  // — without this, the "N characters so far" progress readout would freeze
  // at the cap instead of continuing to count up.
  const [streamCharCount, setStreamCharCount] = useState(0);
  const [genError, setGenError] = useState("");
  const [genTarget, setGenTarget] = useState<GenTarget>(null);

  // Multi-file planning, only ever populated for a brand-new empty project
  // whose prompt clearly needs more than one page — a single-page create
  // never touches any of this and behaves exactly as before. `plan` is the
  // full file list once the (invisible) planning pass decides there's more
  // than one page; `activeStepIndex`/`completedSteps` track progress through
  // it as each file is generated in turn.
  const [plan, setPlan] = useState<PlannedFileInfo[] | null>(null);
  const [activeStepIndex, setActiveStepIndex] = useState<number | null>(null);
  const [completedSteps, setCompletedSteps] = useState<Set<number>>(new Set());
  // How much each planned file changed, so the checklist can show +added/-removed.
  const [stepChanges, setStepChanges] = useState<Record<number, { added: number; removed: number }>>({});
  const [generationPhase, setGenerationPhase] = useState("idle");

  const genTargetRef = useRef<GenTarget>(null);
  const projectFolderRef = useRef<string | null>(null);
  const activeFileNameRef = useRef<string | null>(null);
  const preEditContentRef = useRef<string>("");
  const fileContentRef = useRef("");
  const pendingSavesRef = useRef<Map<string, PendingFileSave>>(new Map());
  const inFlightSavesRef = useRef<Map<string, Promise<void>>>(new Map());
  const workspaceRestorePendingRef = useRef(false);
  const fileMutationInFlightRef = useRef(false);
  const navigationRequestRef = useRef(0);
  const activeTaskRunIdRef = useRef<string | null>(null);
  const terminalTaskRunsRef = useRef<Set<string>>(new Set());
  const pendingTaskPreviewsRef = useRef<Map<string, CodeTaskPreviewEvent>>(new Map());
  const taskPreviewRef = useRef<CodeTaskPreviewEvent | null>(null);
  const planRef = useRef<PlannedFileInfo[] | null>(null);
  const generationTerminalSeenRef = useRef(false);
  useEffect(() => { genTargetRef.current = genTarget; }, [genTarget]);
  useEffect(() => { projectFolderRef.current = projectFolder; }, [projectFolder]);
  useEffect(() => { activeFileNameRef.current = activeFileName; }, [activeFileName]);
  useEffect(() => { planRef.current = plan; }, [plan]);
  useEffect(() => { fileContentRef.current = fileContent; }, [fileContent]);

  function rememberTaskPreview(previewEvent: CodeTaskPreviewEvent) {
    const current = pendingTaskPreviewsRef.current.get(previewEvent.run_id) ?? null;
    pendingTaskPreviewsRef.current.set(
      previewEvent.run_id,
      acceptNewerCodeTaskPreview(current, previewEvent),
    );
    while (pendingTaskPreviewsRef.current.size > 8) {
      const oldest = pendingTaskPreviewsRef.current.keys().next().value;
      if (typeof oldest !== "string") break;
      pendingTaskPreviewsRef.current.delete(oldest);
    }
  }

  function showTaskPreview(previewEvent: CodeTaskPreviewEvent) {
    if (
      normalizedPath(previewEvent.folder_path)
      !== normalizedPath(projectFolderRef.current)
    ) {
      return;
    }
    const activeRun = activeTaskRunIdRef.current;
    if (activeRun && activeRun !== previewEvent.run_id) return;
    if (
      terminalTaskRunsRef.current.has(previewEvent.run_id)
      && (previewEvent.state === "starting" || previewEvent.state === "ready")
    ) {
      return;
    }
    setTaskPreview((current) => {
      const accepted = acceptNewerCodeTaskPreview(current, previewEvent);
      taskPreviewRef.current = accepted;
      return accepted;
    });
    setPreview(true);
    setShowCreatePanel(false);
  }

  function reconcileTaskPreview(
    runId: string,
    directPreview: CodeTaskPreviewEvent | null | undefined,
  ) {
    const normalizedDirect = normalizeCodeTaskPreview(directPreview);
    if (normalizedDirect?.run_id === runId) {
      rememberTaskPreview(normalizedDirect);
    }
    const pending = pendingTaskPreviewsRef.current.get(runId);
    if (pending) showTaskPreview(pending);
  }

  function dismissTaskPreview() {
    const runId = taskPreviewRef.current?.run_id;
    if (runId) pendingTaskPreviewsRef.current.delete(runId);
    taskPreviewRef.current = null;
    setTaskPreview(null);
  }

  const explorerTree = useMemo(
    () => buildExplorerTree(files.filter((file) => file.name.toLowerCase().includes(fileFilter.trim().toLowerCase()))),
    [fileFilter, files],
  );
  const lineCount = useMemo(() => Math.max(1, fileContent.split("\n").length), [fileContent]);
  const activeModelPath = useMemo(() => {
    if (!projectFolder || !activeFileName) return undefined;
    return monaco.Uri.file(`${projectFolder.replace(/[\\/]+$/, "")}/${activeFileName}`).toString();
  }, [activeFileName, projectFolder]);

  async function refreshFiles(folder: string): Promise<CodeProjectFile[]> {
    try {
      const result = await invoke<CodeProjectFile[]>("list_code_project_files", { folderPath: folder });
      if (projectFolderRef.current === folder) setFiles(result);
      return result;
    } catch (cause) {
      if (projectFolderRef.current === folder) {
        setGenError(t("Could not read project files: {error}", { error: String(cause).replace(/^Error:\s*/, "") }));
      }
      return [];
    }
  }

  async function refreshProjectTasks(folder: string) {
    try {
      const result = await invoke<CodeProjectTasks>("inspect_code_project_tasks", { folderPath: folder });
      if (projectFolderRef.current === folder) setProjectTasks(result);
      return result;
    } catch {
      if (projectFolderRef.current === folder) setProjectTasks(null);
      return null;
    }
  }

  // Opening or switching a project folder — refresh the file list. Files
  // genuinely live on disk now, not in the app's own storage, so this is a
  // real read every time rather than a state restore.
  useEffect(() => {
    setTaskPreview((current) => {
      const next =
        current && normalizedPath(current.folder_path) === normalizedPath(projectFolder)
          ? current
          : null;
      taskPreviewRef.current = next;
      return next;
    });
    setPreviewReloadKey(0);
    setPreviewViewport("responsive");
    for (const [runId, pending] of pendingTaskPreviewsRef.current) {
      if (normalizedPath(pending.folder_path) !== normalizedPath(projectFolder)) {
        pendingTaskPreviewsRef.current.delete(runId);
      }
    }
    if (!projectFolder) {
      setFiles([]);
      setOpenTabs([]);
      setProjectTasks(null);
      return;
    }
    setOpenTabs([]);
    setFiles([]);
    setProjectTasks(null);
    setDirtyFiles(new Set());
    setFileFilter("");
    void refreshFiles(projectFolder);
    void refreshProjectTasks(projectFolder);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [projectFolder]);

  useEffect(() => {
    if (!activeFileName) return;
    setOpenTabs((current) => current.includes(activeFileName) ? current : [...current, activeFileName]);
  }, [activeFileName]);

  // Load the active file's content whenever it or the folder changes.
  useEffect(() => {
    setPreview(false);
    setPreEditSnapshot(null);
    setGenError("");
    setLoadedFileName(null);
    setFileContent("");
    fileContentRef.current = "";
    if (!projectFolder || !activeFileName) {
      setContentLoading(false);
      return;
    }
    let cancelled = false;
    setContentLoading(true);
    invoke<string>("read_code_project_file", { folderPath: projectFolder, fileName: activeFileName })
      .then((content) => {
        if (!cancelled) {
          fileContentRef.current = content;
          setFileContent(content);
          setLoadedFileName(activeFileName);
        }
      })
      .catch((cause) => { if (!cancelled) setGenError(String(cause).replace(/^Error:\s*/, "")); })
      .finally(() => { if (!cancelled) setContentLoading(false); });
    return () => { cancelled = true; };
  }, [projectFolder, activeFileName, workspaceRestoreRevision]);

  useEffect(() => {
    // `listen()` is async, so StrictMode's dev-only mount→cleanup→mount can
    // run this cleanup before any of the three promises below resolve —
    // without the `cancelled` guard, the unsubscribe from the FIRST mount
    // would never fire (it lands in an `unsubs` array nobody calls anymore)
    // and the SECOND mount adds a second live listener, silently doubling
    // every streamed token. The guard makes a late-resolving listener
    // unsubscribe itself immediately instead of leaking.
    let cancelled = false;
    const unsubs: Array<() => void> = [];
    const registrations: Array<Promise<void>> = [];
    const register = <T,>(event: string, handler: (payload: T) => void) => {
      registrations.push(
        listen<T>(event, (evt) => handler(evt.payload))
          .then((unsubscribe) => {
            if (cancelled) unsubscribe();
            else unsubs.push(unsubscribe);
          })
          .catch(() => {}),
      );
    };

    register<string>("code-gen-token", (payload) => {
      // The Rust generation thread outlives this component. A tab switch or
      // Vite hot reload can therefore remount us mid-generation with fresh
      // React state; the next token reconnects the UI immediately.
      generationTerminalSeenRef.current = false;
      setGenerating(true);
      // Cap what's kept for the LIVE preview, not what's generated — the
      // final content always comes from the authoritative "code-gen-done"
      // payload regardless of this. Without a cap, a long (now unbounded)
      // generation makes this string grow without limit, and re-rendering
      // an ever-larger block of text gets progressively more expensive —
      // eventually slow enough that even clicking Stop feels unresponsive,
      // since that click has to wait for the render thread to catch up.
      setStreamContent((current) => (current + payload).slice(-STREAM_PREVIEW_CHAR_LIMIT));
      setStreamCharCount((current) => current + payload.length);
    });
    register<string>("code-gen-note", (payload) => {
      if (payload.trim()) setGenNotes((current) => [...current, payload.trim()].slice(-6));
    });
    register<CodeGenPlanEvent>("code-gen-plan", (payload) => {
      setGenNotes([]);
      setPlan(payload.files);
      setCompletedSteps(new Set());
      setStepChanges({});
      setGenerationPhase("planning");
    });
    register<CodeGenStepEvent>("code-gen-step-start", (payload) => {
      setActiveStepIndex(payload.index);
      setGenerationPhase("writing");
      setStreamContent("");
      setStreamCharCount(0);
    });
    register<CodeGenStepEvent>("code-gen-step-done", (payload) => {
      setCompletedSteps((current) => new Set(current).add(payload.index));
      setStepChanges((current) => ({
        ...current,
        [payload.index]: { added: payload.added ?? 0, removed: payload.removed ?? 0 },
      }));
    });
    register<CodeGenDoneEvent>("code-gen-done", (payload) => {
      generationTerminalSeenRef.current = true;
      setGenerating(false);
      setStopping(false);
      setStreamContent("");
      setStreamCharCount(0);
      setGenerationPhase("done");
      // What the engine said while writing, under the result (never lost).
      const withNotes = (text: string) => (payload.notes ? `${text}

${payload.notes}` : text);
      if (payload.action === "plan" || payload.action === "review") {
        aiPendingResultRef.current = payload.action === "plan"
          ? { plan: payload.plan }
          : { review: payload.pending_review ?? undefined };
        const count = payload.pending_review?.files.length ?? 0;
        setResultMessage(withNotes(
          payload.action === "plan"
            ? payload.content?.trim() || t("Here's the plan. Nothing was changed.")
            : count === 1
              ? t("1 file is ready. Nothing is saved until you accept.")
              : t("{count} files are ready. Nothing is saved until you accept.", { count }),
        ));
        setCreatePrompt("");
        setEditPrompt("");
        setGenTarget(null);
        setPlan(null);
        setActiveStepIndex(null);
        return;
      }
      fileContentRef.current = payload.content;
      setFileContent(payload.content);
      setLoadedFileName(payload.file_name);

      const folder = projectFolderRef.current;
      if (folder) {
        void refreshFiles(folder);
        void refreshProjectTasks(folder);
      }
      onSetActiveFileName(payload.file_name);

      const finishedPlan = planRef.current;
      if (genTargetRef.current === "create" || genTargetRef.current === null) {
        setCreatePrompt("");
        setShowCreatePanel(false);
        if (payload.action === "project" || (finishedPlan && finishedPlan.length > 1)) {
          if (finishedPlan?.length) {
            setCompletedSteps((current) => new Set(current).add(finishedPlan.length - 1));
          }
          const changed = payload.files_changed.length || finishedPlan?.length || 1;
          setResultMessage(withNotes(changed === 1 ? t("Finished 1 project file.") : t("Finished {count} project files.", { count: changed })));
        } else {
          setResultMessage(withNotes(
            payload.action === "created"
              ? payload.detected_template
                ? t("Created {file} using the {template} blueprint", { file: payload.file_name, template: payload.detected_template })
                : t("Created {file}", { file: payload.file_name })
              : t("Updated {file} — this already existed in the project", { file: payload.file_name }),
          ));
        }
      } else if (genTargetRef.current === "edit") {
        setResultMessage(withNotes(t("Updated {file}.", { file: basename(payload.file_name) })));
        setEditPrompt("");
      }
      setGenTarget(null);
      setPlan(null);
      setActiveStepIndex(null);
    });
    register<string>("code-gen-error", (payload) => {
      generationTerminalSeenRef.current = true;
      setGenerating(false);
      setStopping(false);
      setGenerationPhase("error");
      setGenError(payload);
      setGenTarget(null);
      setPlan(null);
      setActiveStepIndex(null);
    });
    register<CodeTaskPreviewEvent>("code-task-preview", (payload) => {
      const next = normalizeCodeTaskPreview(payload);
      if (
        !next
        || normalizedPath(next.folder_path)
          !== normalizedPath(projectFolderRef.current)
      ) {
        return;
      }
      const activeRun = activeTaskRunIdRef.current;
      if (activeRun && activeRun !== next.run_id) return;
      const visibleRun = taskPreviewRef.current?.run_id ?? null;
      rememberTaskPreview(next);
      if (
        activeRun === next.run_id
        || (
          !activeRun
          && visibleRun === next.run_id
          && terminalTaskRunsRef.current.has(next.run_id)
        )
      ) {
        showTaskPreview(next);
      }
    });
    register<CodeTaskOutputEvent>("code-task-output", (payload) => {
      if (terminalTaskRunsRef.current.has(payload.run_id)) return;
      const activeRun = activeTaskRunIdRef.current;
      if (activeRun && activeRun !== payload.run_id) return;
      activeTaskRunIdRef.current = payload.run_id;
      setTaskRunning(true);
      setActiveTask(payload.task);
      setTaskPanelOpen(true);
      setPanelTab("output");
      setTaskOutput((current) => `${current}${payload.chunk}`.slice(-200_000));
      if (payload.task === "dev") {
        reconcileTaskPreview(payload.run_id, null);
      }
    });
    register<CodeTaskExitEvent>("code-task-exit", (payload) => {
      const activeRun = activeTaskRunIdRef.current;
      if (activeRun && activeRun !== payload.run_id) return;
      terminalTaskRunsRef.current.add(payload.run_id);
      activeTaskRunIdRef.current = null;
      setTaskRunning(false);
      setTaskStopping(false);
      setActiveTask(null);
      if (payload.task === "dev") {
        const pending = pendingTaskPreviewsRef.current.get(payload.run_id);
        const current = taskPreviewRef.current?.run_id === payload.run_id
          ? taskPreviewRef.current
          : pending ?? null;
        if (
          current
          && current.state !== "failed"
          && current.state !== "stopped"
        ) {
          const terminalPreview: CodeTaskPreviewEvent = {
            ...current,
            state: payload.stopped ? "stopped" : "failed",
            revision: current.revision + 1,
            http_status: null,
            document_title: null,
            message: payload.message,
            updated_at_ms: Date.now(),
          };
          rememberTaskPreview(terminalPreview);
          showTaskPreview(terminalPreview);
        } else if (current) {
          showTaskPreview(current);
        }
        pendingTaskPreviewsRef.current.delete(payload.run_id);
      }
      setTaskMessage(payload.message);
      setLastFailedTask(!payload.success && !payload.stopped ? payload.task : null);
      setTaskOutput((current) => `${current}${current.endsWith("\n") || !current ? "" : "\n"}${payload.message}\n`.slice(-200_000));
      const folder = projectFolderRef.current;
      if (folder && payload.success && payload.task === "install") {
        void refreshProjectTasks(folder);
      }
    });

    // Query only after every listener is live. Otherwise a very fast terminal
    // event could land between the status response and listener registration,
    // leaving a remounted workspace stuck in its recovered "generating" state.
    void Promise.all(registrations).then(() => {
      if (cancelled) return;
      invoke<CodeGenerationStatus>("get_code_generation_status")
        .then((status) => {
          if (cancelled || generationTerminalSeenRef.current || !status.active) return;
          setGenerating(true);
          setStopping(status.stopping);
          setGenerationPhase(status.phase);
          if (status.planned_files.length > 0) {
            const recoveredPlan = status.planned_files.map((fileName) => ({
              file_name: fileName,
              language: files.find((file) => file.name === fileName)?.language ?? "plaintext",
              brief: "",
            }));
            setPlan(recoveredPlan);
            setCompletedSteps(new Set(Array.from({ length: status.completed_files }, (_, index) => index)));
            const recoveredIndex = status.current_file ? status.planned_files.indexOf(status.current_file) : -1;
            setActiveStepIndex(recoveredIndex >= 0 ? recoveredIndex : null);
          }
          // The original create/edit target lived in the previous component.
          // A null target means "recovered"; the create panel provides the
          // generic progress and Stop controls until the terminal event arrives.
          setGenTarget(null);
        })
        .catch(() => {});
      invoke<CodeTaskStatus>("get_code_project_task_status")
        .then((status) => {
          if (
            cancelled
            || !status.active
            || normalizedPath(status.folder_path)
              !== normalizedPath(projectFolderRef.current)
          ) {
            return;
          }
          setTaskRunning(true);
          setTaskStopping(status.stopping);
          setActiveTask(status.task);
          activeTaskRunIdRef.current = status.run_id;
          setTaskPanelOpen(true);
          if (status.run_id && status.task === "dev") {
            reconcileTaskPreview(status.run_id, status.preview);
          }
        })
        .catch(() => {});
    });

    return () => {
      cancelled = true;
      unsubs.forEach((unsubscribe) => unsubscribe());
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  function saveKey(folder: string, name: string) {
    return `${folder}\u0000${name}`;
  }

  async function persistContent(folder: string, name: string, content: string) {
    try {
      await invoke("write_code_project_file", { folderPath: folder, fileName: name, content });
      setSavedPulse(true);
      window.setTimeout(() => setSavedPulse(false), 650);
    } catch (cause) {
      setGenError(String(cause).replace(/^Error:\s*/, ""));
      throw cause;
    }
  }

  async function flushPendingSave(folder: string, name: string) {
    const key = saveKey(folder, name);
    const inFlight = inFlightSavesRef.current.get(key);
    if (inFlight) {
      await inFlight;
      if (pendingSavesRef.current.has(key)) {
        await flushPendingSave(folder, name);
      }
      return;
    }

    const pending = pendingSavesRef.current.get(key);
    if (!pending) return;
    if (pending.timeout !== null) window.clearTimeout(pending.timeout);
    pending.timeout = null;

    const operation = (async () => {
      await persistContent(pending.folder, pending.name, pending.content);
      if (pendingSavesRef.current.get(key) === pending) {
        pendingSavesRef.current.delete(key);
        setDirtyFiles((current) => {
          const next = new Set(current);
          next.delete(name);
          return next;
        });
      }
    })();
    inFlightSavesRef.current.set(key, operation);
    try {
      await operation;
    } finally {
      if (inFlightSavesRef.current.get(key) === operation) {
        inFlightSavesRef.current.delete(key);
      }
    }
    if (pendingSavesRef.current.get(key) !== pending) {
      await flushPendingSave(folder, name);
    }
  }

  function queuePendingSave(folder: string, name: string, content: string, delay: number | null) {
    if (workspaceRestorePendingRef.current) return;
    const key = saveKey(folder, name);
    const existing = pendingSavesRef.current.get(key);
    if (existing?.timeout !== null && existing?.timeout !== undefined) {
      window.clearTimeout(existing.timeout);
    }
    const pending: PendingFileSave = { folder, name, content, timeout: null };
    if (delay !== null) {
      pending.timeout = window.setTimeout(() => {
        void flushPendingSave(folder, name).catch(() => {});
      }, delay);
    }
    pendingSavesRef.current.set(key, pending);
  }

  async function saveActiveFile() {
    if (workspaceRestorePendingRef.current) return;
    const folder = projectFolderRef.current;
    const name = activeFileNameRef.current;
    if (!folder || !name) return;
    // Only editor changes create pending saves. A keyboard shortcut during a
    // file load must never write the temporary empty editor buffer to disk.
    await flushPendingSave(folder, name);
  }

  async function flushAllPendingSaves() {
    while (pendingSavesRef.current.size > 0 || inFlightSavesRef.current.size > 0) {
      const saves = Array.from(pendingSavesRef.current.values());
      for (const pending of saves) {
        await flushPendingSave(pending.folder, pending.name);
      }
      const inFlight = Array.from(inFlightSavesRef.current.values());
      if (inFlight.length > 0) {
        await Promise.all(inFlight);
      }
    }
  }

  function updateContent(content: string) {
    if (
      workspaceRestorePendingRef.current
      || contentLoading
      || loadedFileName !== activeFileName
      || !projectFolder
      || !activeFileName
    ) return;
    fileContentRef.current = content;
    setFileContent(content);
    setDirtyFiles((current) => new Set(current).add(activeFileName));

    queuePendingSave(projectFolder, activeFileName, content, 600);
  }

  async function openFile(name: string) {
    if (workspaceRestorePendingRef.current) return;
    const request = ++navigationRequestRef.current;
    const folder = projectFolderRef.current;
    const current = activeFileNameRef.current;
    if (current === name) {
      setShowCreatePanel(false);
      return;
    }
    if (folder && current && current !== name) {
      try {
        await flushPendingSave(folder, current);
      } catch {
        return;
      }
    }
    if (workspaceRestorePendingRef.current) return;
    if (request !== navigationRequestRef.current) return;
    activeFileNameRef.current = name;
    setLoadedFileName(null);
    setContentLoading(true);
    fileContentRef.current = "";
    setFileContent("");
    onSetActiveFileName(name);
    setShowCreatePanel(false);
  }

  async function closeTab(name: string) {
    if (workspaceRestorePendingRef.current) return;
    const request = ++navigationRequestRef.current;
    const folder = projectFolderRef.current;
    if (folder) {
      try {
        await flushPendingSave(folder, name);
      } catch {
        return;
      }
    }
    if (workspaceRestorePendingRef.current) return;
    if (request !== navigationRequestRef.current) return;
    const index = openTabs.indexOf(name);
    const next = openTabs.filter((tab) => tab !== name);
    setOpenTabs(next);
    if (activeFileNameRef.current === name) {
      const replacement = next[Math.min(index, next.length - 1)] ?? null;
      activeFileNameRef.current = replacement;
      setLoadedFileName(null);
      setContentLoading(Boolean(replacement));
      fileContentRef.current = "";
      setFileContent("");
      onSetActiveFileName(replacement);
      if (!replacement) setShowCreatePanel(true);
    }
  }

  useEffect(() => () => {
    const suppressWrites = workspaceRestorePendingRef.current;
    for (const pending of pendingSavesRef.current.values()) {
      if (pending.timeout !== null) window.clearTimeout(pending.timeout);
      if (!suppressWrites) {
        // Preserve ordering with an autosave already in flight.
        void flushPendingSave(pending.folder, pending.name).catch(() => {});
      }
    }
    if (suppressWrites) pendingSavesRef.current.clear();
  }, []);

  async function copyFile() {
    try {
      await navigator.clipboard.writeText(fileContent);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1000);
    } catch (cause) {
      setGenError(t("Could not copy file: {error}", { error: String(cause).replace(/^Error:\s*/, "") }));
    }
  }

  async function pickProjectFolder() {
    if (workspaceRestorePendingRef.current || generating || taskRunning) return;
    try {
      await flushAllPendingSaves();
      if (workspaceRestorePendingRef.current) return;
      const picked = await open({ directory: true, multiple: false, title: t("Choose or create a project folder") });
      if (typeof picked === "string") onSetProjectFolder(picked);
    } catch (cause) {
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  async function runCreate(promptOverride?: string, onlineContext?: string) {
    const requestedPrompt = (promptOverride ?? createPrompt).trim();
    if (
      workspaceRestorePendingRef.current
      || !requestedPrompt
      || generating
      || (onlineResearchBusy && !onlineContext)
      || !projectFolder
    ) return;
    if (!onlineContext && codePromptNeedsOnline(requestedPrompt)) {
      setPendingOnlineCodeRequest({ mode: "create", prompt: requestedPrompt });
      return;
    }
    try {
      await flushAllPendingSaves();
    } catch {
      return;
    }
    if (workspaceRestorePendingRef.current) return;
    generationTerminalSeenRef.current = false;
    setGenError("");
    setStreamContent("");
    setStreamCharCount(0);
    setResultMessage("");
    if (promptOverride) setCreatePrompt(requestedPrompt);
    setStopping(false);
    setPlan(null);
    setActiveStepIndex(null);
    setCompletedSteps(new Set());
    setGenerationPhase("planning");
    setGenTarget("create");
    setGenerating(true);
    try {
      await invoke("generate_code", {
        mode: "create",
        prompt: onlineContext
          ? `${requestedPrompt}\n\n${onlineContext}`
          : requestedPrompt,
        projectFolder,
        fileName: null,
        templateId: null,
        buildMode: buildModeRef.current,
      });
    } catch (cause) {
      setGenerating(false);
      setStopping(false);
      setGenTarget(null);
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  async function runEdit(promptOverride?: string, onlineContext?: string) {
    const requestedPrompt = (promptOverride ?? editPrompt).trim();
    if (
      workspaceRestorePendingRef.current
      || !activeFileName
      || !requestedPrompt
      || generating
      || (onlineResearchBusy && !onlineContext)
      || !projectFolder
    ) return;
    if (!onlineContext && codePromptNeedsOnline(requestedPrompt)) {
      setPendingOnlineCodeRequest({ mode: "edit", prompt: requestedPrompt });
      return;
    }
    try {
      await flushPendingSave(projectFolder, activeFileName);
    } catch {
      return;
    }
    if (workspaceRestorePendingRef.current) return;
    generationTerminalSeenRef.current = false;
    setGenError("");
    setStreamContent("");
    setStreamCharCount(0);
    setStopping(false);
    setGenerationPhase("writing");
    preEditContentRef.current = fileContent;
    setGenTarget("edit");
    setGenerating(true);
    try {
      await invoke("generate_code", {
        mode: "edit",
        prompt: onlineContext
          ? `${requestedPrompt}\n\n${onlineContext}`
          : requestedPrompt,
        projectFolder,
        fileName: activeFileName,
        templateId: null,
        buildMode: buildModeRef.current,
      });
    } catch (cause) {
      setGenerating(false);
      setStopping(false);
      setGenTarget(null);
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  async function approveOnlineCodeResearch() {
    const request = pendingOnlineCodeRequest;
    if (!request || onlineResearchBusy) return;
    setPendingOnlineCodeRequest(null);
    setOnlineResearchBusy(true);
    setGenError("");
    setResultMessage(t("Searching approved technical references..."));
    try {
      const context = await researchCodeReferences(request.prompt);
      setResultMessage("");
      if (request.mode === "create") {
        await runCreate(request.prompt, context);
      } else {
        await runEdit(request.prompt, context);
      }
    } catch (cause) {
      setResultMessage("");
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setOnlineResearchBusy(false);
    }
  }

  async function stopGenerating() {
    // Flips immediately, before the round-trip below — the stop flag on the
    // Rust side is only checked between tokens, and a cold-started local
    // model can take many seconds per token, so this is the only thing that
    // proves the click landed until generation actually catches up and ends.
    setStopping(true);
    await invoke("stop_code_generation").catch(() => {});
  }

  function projectTaskDescription(task: CodeTaskName) {
    const manager = projectTasks?.package_manager ?? "npm";
    if (task === "install") {
      return manager === "npm"
        ? "npm install --ignore-scripts --no-audit --no-fund"
        : `${manager} install --ignore-scripts`;
    }
    const script = projectTasks?.scripts.find((entry) => entry.name === task)?.command;
    if (manager === "cargo" || manager === "python") {
      return script ?? `${manager} ${task}`;
    }
    return `${manager} run ${task}${script ? ` → ${script}` : ""}`;
  }

  async function runProjectTask(task: CodeTaskName) {
    if (
      workspaceRestorePendingRef.current
      || !projectFolder
      || taskRunning
      || !projectTasks?.available_tasks.includes(task)
    ) return;
    try {
      await flushAllPendingSaves();
    } catch {
      return;
    }
    if (workspaceRestorePendingRef.current) return;
    setTaskPanelOpen(true);
    setTaskMessage("");
    setLastFailedTask(null);
    setTaskOutput(`> ${projectTaskDescription(task)}\n`);
    setTaskRunning(true);
    setTaskStopping(false);
    setActiveTask(task);
    activeTaskRunIdRef.current = null;
    if (task === "dev") {
      taskPreviewRef.current = null;
      setTaskPreview(null);
      setPreviewReloadKey(0);
      setPreviewViewport("responsive");
    }
    try {
      const started = await invoke<CodeTaskStart>("run_code_project_task", { folderPath: projectFolder, task });
      if (!terminalTaskRunsRef.current.has(started.run_id)) {
        activeTaskRunIdRef.current = started.run_id;
      }
      if (task === "dev") {
        reconcileTaskPreview(started.run_id, started.preview);
      }
    } catch (cause) {
      const message = String(cause).replace(/^Error:\s*/, "");
      setTaskRunning(false);
      setActiveTask(null);
      setTaskMessage(message);
      setTaskOutput((current) => `${current}${message}\n`);
    }
  }

  async function stopProjectTask() {
    if (!taskRunning) return;
    setTaskStopping(true);
    try {
      await invoke("stop_code_project_task");
    } catch (cause) {
      setTaskStopping(false);
      setTaskMessage(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  async function handleCreateBlankFile() {
    const cleanName = newFileName.trim().replace(/\\/g, "/");
    if (
      workspaceRestorePendingRef.current
      || fileMutationInFlightRef.current
      || !cleanName
      || !projectFolder
    ) return;
    if (files.some((file) => file.name.toLowerCase() === cleanName.toLowerCase())) {
      setNewFileError(t("\"{name}\" already exists in this project.", { name: cleanName }));
      return;
    }
    fileMutationInFlightRef.current = true;
    setMutatingFile(cleanName);
    try {
      await invoke("create_code_project_file", { folderPath: projectFolder, fileName: cleanName });
      await refreshFiles(projectFolder);
      await openFile(cleanName);
      setNewFileName("");
      setNewFileError("");
      setNewFileOpen(false);
    } catch (cause) {
      setNewFileError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      fileMutationInFlightRef.current = false;
      setMutatingFile(null);
    }
  }

  async function handleRename() {
    const cleanName = renameValue.trim().replace(/\\/g, "/");
    if (
      workspaceRestorePendingRef.current
      || fileMutationInFlightRef.current
      || !renamingFile
      || !cleanName
      || !projectFolder
    ) return;
    const sourceName = renamingFile;
    fileMutationInFlightRef.current = true;
    setMutatingFile(sourceName);
    try {
      await new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()));
      await flushPendingSave(projectFolder, sourceName);
      if (workspaceRestorePendingRef.current) return;
      await invoke("rename_code_project_file", { folderPath: projectFolder, oldName: sourceName, newName: cleanName });
      await refreshFiles(projectFolder);
      if (activeFileName === sourceName) {
        activeFileNameRef.current = cleanName;
        setLoadedFileName(cleanName);
        onSetActiveFileName(cleanName);
      }
      setOpenTabs((current) => current.map((tab) => tab === sourceName ? cleanName : tab));
      setDirtyFiles((current) => {
        const next = new Set(current);
        next.delete(sourceName);
        return next;
      });
      setRenamingFile(null);
    } catch (cause) {
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      fileMutationInFlightRef.current = false;
      setMutatingFile(null);
    }
  }

  async function handleDelete() {
    if (
      workspaceRestorePendingRef.current
      || fileMutationInFlightRef.current
      || !deletingFile
      || !projectFolder
    ) return;
    const targetName = deletingFile;
    fileMutationInFlightRef.current = true;
    setMutatingFile(targetName);
    try {
      await new Promise<void>((resolve) => window.requestAnimationFrame(() => resolve()));
      await flushPendingSave(projectFolder, targetName);
      if (workspaceRestorePendingRef.current) return;
      await invoke("delete_code_project_file", { folderPath: projectFolder, fileName: targetName });
      const updated = await refreshFiles(projectFolder);
      setOpenTabs((current) => current.filter((tab) => tab !== targetName));
      setDirtyFiles((current) => {
        const next = new Set(current);
        next.delete(targetName);
        return next;
      });
      if (activeFileName === targetName) {
        const replacement = updated[0]?.name ?? null;
        activeFileNameRef.current = replacement;
        setLoadedFileName(null);
        fileContentRef.current = "";
        setFileContent("");
        onSetActiveFileName(replacement);
      }
    } catch (cause) {
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      fileMutationInFlightRef.current = false;
      setDeletingFile(null);
      setMutatingFile(null);
    }
  }

  const editingLiveContent = generating && genTarget === "edit";
  const showingCreateGeneration = generating && genTarget !== "edit";
  const activeLanguage = files.find((f) => f.name === activeFileName)?.language ?? "plaintext";
  const activeFileDirty = activeFileName ? dirtyFiles.has(activeFileName) : false;
  const monacoLanguage = activeLanguage === "typescriptreact"
    ? "typescript"
    : activeLanguage === "javascriptreact"
      ? "javascript"
      : activeLanguage;
  const activeGenerationFile = activeStepIndex !== null && plan
    ? plan[activeStepIndex]?.file_name
    : null;

  useEffect(() => {
    const onKey = (event: KeyboardEvent) => shortcutRef.current(event);
    // Capture, so the editor does not swallow them first.
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, []);

  function updateTurn(id: string, patch: Partial<AiTurn>) {
    setAiThread((current) => current.map((turn) => (turn.id === id ? { ...turn, ...patch } : turn)));
  }

  async function acceptReview(turn: AiTurn) {
    const review = turn.review;
    const folder = projectFolderRef.current;
    if (!review || !folder) return;
    updateTurn(turn.id, { reviewState: "applying" });
    try {
      // Unsaved typing goes to disk first, so the checked write can see it
      // and refuse rather than overwrite it.
      await flushAllPendingSaves();
      const written = await invoke<string[]>("apply_pending_review", {
        id: review.id,
        accepted: review.files.map((file) => file.fileName),
      });
      setReviewDiff(null);
      await refreshFiles(folder);
      void refreshProjectTasks(folder);
      const open = activeFileNameRef.current;
      if (open && written.includes(open)) {
        const content = await invoke<string>("read_code_project_file", { folderPath: folder, fileName: open });
        fileContentRef.current = content;
        setFileContent(content);
        setLoadedFileName(open);
      } else if (!open && written[0]) {
        onSetActiveFileName(written[0]);
      }
      updateTurn(turn.id, {
        reviewState: "accepted",
        outcome: { kind: "done", text: `Saved ${written.length} ${written.length === 1 ? "file" : "files"}.` },
      });
    } catch (cause) {
      updateTurn(turn.id, {
        reviewState: "pending",
        outcome: { kind: "error", text: String(cause).replace(/^Error:\s*/, "") },
      });
    }
  }

  async function discardReview(turn: AiTurn) {
    if (!turn.review) return;
    await invoke("discard_pending_review", { id: turn.review.id }).catch(() => {});
    setReviewDiff(null);
    updateTurn(turn.id, { reviewState: "discarded", outcome: { kind: "done", text: t("Discarded. Nothing was changed.") } });
  }

  async function viewReviewFile(review: ReviewSummary, fileName: string) {
    try {
      const changes = await invoke<PendingChange[]>("get_pending_review", { id: review.id });
      setReviewDiff(changes.find((change) => change.fileName === fileName) ?? null);
    } catch (cause) {
      setGenError(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  function buildPlan(turn: AiTurn) {
    if (!turn.plan?.length) return;
    const lines = turn.plan.map((file) => `${file.file_name} | ${file.brief}`).join("\n");
    sendToAi(`${turn.prompt}\n\nBuild exactly this plan:\n${lines}`, "project", t("Build this plan"));
  }

  const handledFolderRequest = useRef<number | null>(null);
  useEffect(() => {
    if (!openFolderRequest || handledFolderRequest.current === openFolderRequest.nonce) return;
    handledFolderRequest.current = openFolderRequest.nonce;
    const { folder } = openFolderRequest;
    if (normalizedPath(folder) === normalizedPath(projectFolder)) return;
    void flushAllPendingSaves()
      .then(() => onSetProjectFolder(folder))
      .catch(() => {});
    // Only a new request should act; the folder and callbacks are read as they are now.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [openFolderRequest]);

  useEffect(() => {
    if (generating || onlineResearchBusy) {
      aiSawGeneratingRef.current = true;
      return;
    }
    if (!aiSawGeneratingRef.current) return;
    aiSawGeneratingRef.current = false;
    setAiThread((current) => {
      const last = current[current.length - 1];
      if (!last || last.outcome) return current;
      const produced = aiPendingResultRef.current;
      aiPendingResultRef.current = null;
      const outcome: AiTurn["outcome"] = genError
        ? { kind: "error", text: genError }
        : { kind: produced?.review ? "review" : "done", text: resultMessage || "Done." };
      return [
        ...current.slice(0, -1),
        {
          ...last,
          outcome,
          plan: produced?.plan,
          review: produced?.review,
          reviewState: produced?.review ? "pending" : undefined,
        },
      ];
    });
  }, [generating, onlineResearchBusy, genError, resultMessage, preEditSnapshot]);

  useEffect(() => {
    const element = aiThreadRef.current;
    if (element) element.scrollTop = element.scrollHeight;
  }, [aiThread, streamCharCount]);

  if (!projectFolder) {
    return (
      <div className="no-scrollbar flex h-full min-h-0 flex-col items-center [justify-content:safe_center] overflow-y-auto bg-[var(--cream)] px-6 py-10">
        <div className="w-full max-w-[520px]">
          <h1 className="text-center text-[32px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>
            {t("Open a project")}
          </h1>
          <p className="mt-1.5 text-center text-[13.5px] text-ink-soft">
            {t("Pick a folder on your computer. Files on the left, your editor in the middle, AI on the right.")}
          </p>
          {aiDraft.trim() && (
            <p className="mt-3 rounded-lg bg-[var(--surface-sunken)] px-3 py-2 text-center text-[12.5px] text-ink-soft">
              {t("Your request from the chat is waiting — open a project and it will be in the AI box.")}
            </p>
          )}
          <div className="mt-6 flex justify-center">
            <WbButton onClick={() => void pickProjectFolder()}><FolderOpen size={14} /> {t("Choose a folder")}</WbButton>
          </div>

          {recentFolders.length > 0 && (
            <div className="mt-8">
              <div className="mb-2 px-1 text-[11px] font-medium text-ink-faint">{t("Recent")}</div>
              <div className="overflow-hidden rounded-[var(--radius-xl)] border border-[var(--border)] bg-[var(--surface-card)]">
                {recentFolders.map((folder, index) => (
                  <button
                    key={folder}
                    type="button"
                    onClick={() => { void flushAllPendingSaves().then(() => onSetProjectFolder(folder)).catch(() => {}); }}
                    className={`group flex w-full cursor-pointer items-center gap-2.5 border-0 bg-transparent px-3.5 py-2.5 text-left transition-colors hover:bg-[var(--surface-sunken)] ${index > 0 ? "border-t border-[var(--divider)]" : ""}`}
                  >
                    <Folder size={14} className="shrink-0 text-ink-faint group-hover:text-[var(--accent-ink)]" />
                    <span className="min-w-0 flex-1">
                      <span className="block truncate text-[13px] font-medium text-ink">{basename(folder)}</span>
                      <span className="block truncate text-[10.5px] text-ink-faint">{folder}</span>
                    </span>
                    <ChevronRight size={13} className="shrink-0 text-ink-faint" />
                  </button>
                ))}
              </div>
            </div>
          )}

        </div>
      </div>
    );
  }

  const aiOnFile = aiScope === "file" && Boolean(activeFileName);
  function sendToAi(prompt: string, scope: "file" | "project", label?: string) {
    let text = prompt.trim();
    if (!text || generating || onlineResearchBusy || workspaceRestorePending) return;
    // The request decides the mode when it says so (see lib/codeIntent).
    if (buildModeRef.current !== "plan" && asksForPlanOnly(text)) {
      rememberModeBeforePlan(buildModeRef.current);
      setBuildMode("plan");
      buildModeRef.current = "plan";
    } else if (buildModeRef.current === "plan" && asksToGoAhead(text) && lastPlanRequestRef.current) {
      const back = modeBeforePlan();
      setBuildMode(back);
      buildModeRef.current = back;
      label = label ?? text;
      text = buildThePlan(lastPlanRequestRef.current);
      scope = "project";
    }
    if (buildModeRef.current === "plan") lastPlanRequestRef.current = text;
    const onFile = scope === "file" && Boolean(activeFileName);
    aiSawGeneratingRef.current = false;
    setAiThread((current) => [
      ...current,
      { id: `${Date.now()}-${current.length}`, prompt: label ?? text, fileName: onFile ? activeFileName : null, outcome: null },
    ]);
    setAiDraft("");
    void (onFile ? runEdit(text) : runCreate(text));
  }
  // An AI edit to the open file lands as a review, Terax-style: the change is
  // already saved, and Reject puts the previous version back.
  const reviewingAiEdit = Boolean(
    preEditSnapshot && preEditSnapshot.fileName === activeFileName && !generating && !preview,
  );
  const canRunDev = projectTasks?.available_tasks.includes("dev") ?? false;

  function toggleTerminal() {
    if (taskPanelOpen && panelTab === "terminal") {
      setTaskPanelOpen(false);
      return;
    }
    setTerminalStarted(true);
    setPanelTab("terminal");
    setTaskPanelOpen(true);
  }

  function runApp() {
    setPanelTab("output");
    setTaskPanelOpen(true);
    if (!taskRunning && !workspaceRestorePendingRef.current) setPendingTaskApproval("dev");
  }

  shortcutRef.current = (event: KeyboardEvent) => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (!rootRef.current?.offsetParent) return;
    if (event.key === "`") {
      event.preventDefault();
      event.stopPropagation();
      toggleTerminal();
    } else if (event.key.toLowerCase() === "l") {
      event.preventDefault();
      event.stopPropagation();
      setAiPanelOpen((open) => !open);
    }
  };

  return (
    <div ref={rootRef} className="flex h-full min-h-0 flex-col bg-[var(--cream)]">
      <div className="relative flex min-h-0 flex-1">
        {/* ---------------- files ---------------- */}
        <aside className="flex w-[224px] shrink-0 flex-col border-r border-[var(--divider)] bg-[var(--sidebar-bg)]">
          <div className="flex items-center justify-between px-3 pb-2 pt-3">
            <div title={projectFolder} className="min-w-0 truncate text-[10.5px] font-semibold uppercase tracking-[0.1em] text-ink-soft">{basename(projectFolder)}</div>
            <button type="button" onClick={() => { if (!workspaceRestorePendingRef.current) setNewFileOpen(true); }} disabled={workspaceRestorePending} title={t("New blank file")} aria-label={t("New blank file")} className="flex h-[28px] w-[28px] cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-35"><FilePlus2 size={14} /></button>
          </div>
          <div className="px-2 pb-2">
            <input
              value={fileFilter}
              onChange={(event) => setFileFilter(event.target.value)}
              placeholder={t("Filter files…")}
              aria-label={t("Filter project files")}
              className="h-8 w-full rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-2.5 text-[11px] text-ink outline-none placeholder:text-ink-faint focus:border-[var(--accent-ink)]"
            />
          </div>
          <nav className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-2">
            <ExplorerTree
              nodes={explorerTree}
              depth={0}
              activeFile={activeFileName}
              collapsed={collapsedFolders}
              dirtyFiles={dirtyFiles}
              onToggleFolder={(path) => setCollapsedFolders((current) => {
                const next = new Set(current);
                if (next.has(path)) next.delete(path);
                else next.add(path);
                return next;
              })}
              onOpenFile={(path) => {
                if (workspaceRestorePendingRef.current) return;
                setAiScope("file");
                void openFile(path);
              }}
              fileMenuName={fileMenuName}
              onToggleFileMenu={(path) => {
                if (!workspaceRestorePendingRef.current) {
                  setFileMenuName((current) => current === path ? null : path);
                }
              }}
              onRename={(path) => {
                if (workspaceRestorePendingRef.current) return;
                setRenamingFile(path);
                setRenameValue(path);
                setFileMenuName(null);
              }}
              onDelete={(path) => {
                if (workspaceRestorePendingRef.current) return;
                setDeletingFile(path);
                setFileMenuName(null);
              }}
            />
            {explorerTree.length === 0 ? (
              <div className="px-2 py-4 text-center text-[10.5px] text-ink-faint">{files.length ? t("No matching files") : t("No files yet — ask the AI to build something")}</div>
            ) : null}
          </nav>
          <div className="border-t border-[var(--divider)] px-3 py-2.5 text-[10px] leading-4 text-ink-faint">{files.length} {files.length === 1 ? "file" : "files"}</div>
        </aside>

        {/* ---------------- editor ---------------- */}
        <main className="flex min-w-0 flex-1 flex-col bg-[var(--code-bg)]">
          {reviewDiff ? (
            <>
              <div className="flex h-10 shrink-0 items-center gap-2 border-b border-[var(--divider)] bg-[var(--code-chrome)] px-3 text-[12px]">
                <span className="font-medium text-ink">{t("Proposed change")}</span>
                <span className="truncate font-mono text-[11.5px] text-ink-soft">{reviewDiff.fileName}</span>
                <span className="text-ink-faint">{reviewDiff.original === null ? t("new file") : t("not saved yet")}</span>
                <button type="button" onClick={() => setReviewDiff(null)} aria-label={t("Close the change")} className="ml-auto flex h-7 w-7 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink"><X size={13} /></button>
              </div>
              <div className="relative min-h-0 flex-1">
                <div className="absolute inset-0">
                  <DiffEditor
                    language={languageForPath(reviewDiff.fileName)}
                    theme="greencube-light"
                    original={reviewDiff.original ?? ""}
                    modified={reviewDiff.proposed}
                    options={{ automaticLayout: true, readOnly: true, renderSideBySide: false, fontSize: 12.5, minimap: { enabled: false }, scrollBeyondLastLine: false }}
                  />
                </div>
              </div>
            </>
          ) : activeFileName ? (
            <>
              <div className="flex h-10 shrink-0 items-center justify-between gap-2 border-b border-[var(--divider)] bg-[var(--code-chrome)] pr-2">
                <div role="tablist" aria-label={t("Open files")} className="no-scrollbar flex h-full min-w-0 flex-1 overflow-x-auto">
                  {openTabs.map((tab) => {
                    const active = tab === activeFileName;
                    return (
                      <div
                        key={tab}
                        className={`group/tab flex h-full max-w-[220px] shrink-0 items-center border-r border-[var(--divider)] text-[10.5px] ${active ? "border-b-2 border-b-[var(--accent-on-dark)] bg-[var(--code-bg)] text-[var(--code-text)]" : "bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink"}`}
                      >
                        <button
                          type="button"
                          role="tab"
                          aria-selected={active}
                          title={tab}
                          onClick={() => { void openFile(tab); }}
                          disabled={workspaceRestorePending}
                          className="flex h-full min-w-0 cursor-pointer items-center gap-2 border-0 bg-transparent py-0 pl-3 pr-1 text-inherit disabled:cursor-not-allowed disabled:opacity-50"
                        >
                          <FileGlyph name={tab} />
                          <span className="truncate">{basename(tab)}</span>
                          {dirtyFiles.has(tab) ? <span className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent-on-dark)]" title={t("Unsaved changes")} /> : null}
                        </button>
                        <button
                          type="button"
                          aria-label={`Close ${tab}`}
                          onClick={() => { void closeTab(tab); }}
                          disabled={workspaceRestorePending}
                          className="mr-2 flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded border-0 bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-35"
                        >
                          <X size={10} />
                        </button>
                      </div>
                    );
                  })}
                </div>
                {taskPreview && (
                  <ProjectPreviewControls
                    preview={taskPreview}
                    viewport={previewViewport}
                    onViewportChange={setPreviewViewport}
                    onReload={() => setPreviewReloadKey((current) => current + 1)}
                  />
                )}
                {canRunDev && (
                  <button
                    type="button"
                    onClick={runApp}
                    disabled={workspaceRestorePending || (taskRunning && activeTask !== "dev")}
                    title={t("Start the app and show it in Preview")}
                    className="flex h-[28px] cursor-pointer items-center gap-1.5 rounded-md border-0 bg-transparent px-2.5 text-[11px] text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-40"
                  >
                    <Play size={11} fill="currentColor" /> {taskRunning && activeTask === "dev" ? t("Running") : t("Run")}
                  </button>
                )}
                <button type="button" onClick={() => void copyFile()} title={t("Copy file")} aria-label={t("Copy file")} className="flex h-[28px] w-[28px] cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink">
                  {copied ? <Check size={12} /> : <Clipboard size={12} />}
                </button>
                <div className="flex items-center rounded-lg bg-[var(--surface-sunken)] p-0.5">
                  <button type="button" aria-pressed={!preview} onClick={() => setPreview(false)} className={`flex h-[28px] cursor-pointer items-center gap-1.5 rounded-md border-0 px-2.5 text-[10px] transition-colors ${!preview ? "bg-[var(--sidebar-hover)] text-ink" : "bg-transparent text-ink-faint hover:text-ink"}`}><Code2 size={12} /> {t("Code")}</button>
                  <button type="button" aria-pressed={preview} onClick={() => setPreview(true)} className={`flex h-[28px] cursor-pointer items-center gap-1.5 rounded-md border-0 px-2.5 text-[10px] transition-colors ${preview ? "bg-[var(--sidebar-hover)] text-ink" : "bg-transparent text-ink-faint hover:text-ink"}`}><Eye size={12} /> {t("Preview")}</button>
                </div>
              </div>

              {reviewingAiEdit && preEditSnapshot ? (
                <div className="flex shrink-0 items-center gap-2 border-b border-[var(--divider)] bg-[var(--code-sunken)] px-3 py-2 text-[11.5px] text-[var(--code-text)]">
                  <Sparkles size={13} className="shrink-0 text-[var(--accent-on-dark)]" />
                  <span className="min-w-0 flex-1 truncate">{t("AI changed {file}. Keep it?", { file: basename(preEditSnapshot.fileName) })}</span>
                  <button type="button" onClick={() => { updateContent(preEditSnapshot.content); setPreEditSnapshot(null); }} className="flex shrink-0 cursor-pointer items-center gap-1 rounded-lg border border-[var(--border)] bg-transparent px-2.5 py-1 text-[11px] text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"><RotateCcw size={11} /> {t("Reject")}</button>
                  <button type="button" onClick={() => setPreEditSnapshot(null)} className="flex shrink-0 cursor-pointer items-center gap-1 rounded-lg border-0 bg-[var(--accent-on-dark)] px-2.5 py-1 text-[11px] font-medium text-[var(--accent-contrast)] hover:opacity-90"><Check size={11} /> {t("Accept")}</button>
                </div>
              ) : null}

              <div className="relative min-h-0 flex-1">
                {preview && !editingLiveContent ? (
                  <CodePreview
                    content={previewHtml ?? fileContent}
                    language={activeLanguage}
                    projectPreview={taskPreview}
                    reloadKey={previewReloadKey}
                    viewport={previewViewport}
                    onDismissProjectPreview={dismissTaskPreview}
                  />
                ) : reviewingAiEdit && preEditSnapshot ? (
                  <div className="absolute inset-0 overflow-hidden bg-[var(--code-bg)]">
                    <DiffEditor
                      language={monacoLanguage}
                      theme="greencube-light"
                      original={preEditSnapshot.content}
                      modified={fileContent}
                      options={{
                        automaticLayout: true,
                        readOnly: true,
                        renderSideBySide: false,
                        fontFamily: "'Cascadia Code', 'SFMono-Regular', Consolas, monospace",
                        fontSize: 12.5,
                        lineHeight: 22,
                        minimap: { enabled: false },
                        scrollBeyondLastLine: false,
                      }}
                    />
                  </div>
                ) : (
                  <div className="absolute inset-0 overflow-hidden bg-[var(--code-bg)]">
                    <Editor
                      path={activeModelPath}
                      language={monacoLanguage}
                      theme="greencube-light"
                      value={loadedFileName === activeFileName ? fileContent : ""}
                      onChange={(value) => updateContent(value ?? "")}
                      onMount={(editor, monaco) => {
                        editor.addCommand(monaco.KeyMod.CtrlCmd | monaco.KeyCode.KeyS, () => {
                          void saveActiveFile().catch(() => {});
                        });
                      }}
                      loading={<div className="flex h-full items-center justify-center bg-[var(--code-bg)] text-[11px] text-ink-faint">{t("Loading editor…")}</div>}
                      options={{
                        automaticLayout: true,
                        bracketPairColorization: { enabled: true },
                        cursorBlinking: "smooth",
                        cursorSmoothCaretAnimation: "on",
                        folding: true,
                        fontFamily: "'Cascadia Code', 'SFMono-Regular', Consolas, monospace",
                        fontLigatures: true,
                        fontSize: 12.5,
                        glyphMargin: true,
                        lineHeight: 22,
                        minimap: { enabled: true, renderCharacters: false, maxColumn: 80 },
                        padding: { top: 12, bottom: 12 },
                        readOnly: workspaceRestorePending
                          || generating
                          || contentLoading
                          || loadedFileName !== activeFileName
                          || mutatingFile === activeFileName,
                        renderWhitespace: "selection",
                        scrollBeyondLastLine: false,
                        smoothScrolling: true,
                        tabSize: 2,
                        wordWrap: "off",
                      }}
                    />
                  </div>
                )}
              </div>
            </>
          ) : taskPreview && preview ? (
            <>
              <div className="flex h-10 shrink-0 items-center justify-between gap-3 border-b border-[var(--divider)] bg-[var(--code-chrome)] px-3">
                <div className="flex min-w-0 items-center gap-2 text-[10px] text-ink-soft">
                  <Eye size={12} className="text-[var(--accent-on-dark)]" />
                  <span className="font-medium text-ink-soft">{t("Project preview")}</span>
                  {taskPreview.document_title && (
                    <span className="truncate text-ink-faint">{taskPreview.document_title}</span>
                  )}
                </div>
                <ProjectPreviewControls
                  preview={taskPreview}
                  viewport={previewViewport}
                  onViewportChange={setPreviewViewport}
                  onReload={() => setPreviewReloadKey((current) => current + 1)}
                />
              </div>
              <div className="min-h-0 flex-1">
                <CodePreview
                  content=""
                  language="plaintext"
                  projectPreview={taskPreview}
                  reloadKey={previewReloadKey}
                  viewport={previewViewport}
                  onDismissProjectPreview={dismissTaskPreview}
                />
              </div>
            </>
          ) : (
            <div className="flex h-full flex-col items-center justify-center px-6 text-center text-ink-soft">
              <Code2 size={26} strokeWidth={1.4} />
              <div className="mt-4 text-[14px] text-ink-soft">{t("Open a file on the left")}</div>
              <div className="mt-1 text-[12px] text-ink-faint">{t("or ask the AI on the right to build something")}</div>
              {canRunDev ? (
                <button
                  type="button"
                  onClick={runApp}
                  className="mt-4 flex cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--border)] bg-transparent px-3 py-1.5 text-[12px] text-ink-soft hover:border-[var(--border-strong)] hover:text-ink"
                >
                  <Play size={11} fill="currentColor" /> {t("Run the app")}
                </button>
              ) : null}
            </div>
          )}
        </main>

        {/* ---------------- AI ---------------- */}
        {aiPanelOpen ? (
          <aside className="flex w-[340px] shrink-0 flex-col border-l border-[var(--divider)] bg-[var(--cream)] max-[1050px]:absolute max-[1050px]:inset-y-0 max-[1050px]:right-0 max-[1050px]:z-30 max-[1050px]:shadow-xl">
            <div className="flex h-10 shrink-0 items-center gap-2 border-b border-[var(--divider)] px-3">
              <Sparkles size={13} className="text-[var(--accent-strong)]" />
              <span className="text-[12.5px] font-medium text-ink">AI</span>
              <button type="button" onClick={() => setAiPanelOpen(false)} aria-label={t("Hide AI panel")} className="ml-auto flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint hover:bg-[var(--surface-sunken)] hover:text-ink"><X size={13} /></button>
            </div>

            <div ref={aiThreadRef} className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-3 py-3">
              {aiThread.length === 0 ? (
                <div className="px-2 pt-8 text-center">
                  <div className="text-[13px] font-medium text-ink">{t("Ask for a change")}</div>
                  <div className="mt-1.5 text-[12px] leading-5 text-ink-soft">
                    {t("With a file open, it changes that file and you review it. Remove the file below to work on the whole project.")}
                  </div>
                </div>
              ) : (
                <div className="flex flex-col gap-4">
                  {aiThread.map((turn, index) => {
                    const live = index === aiThread.length - 1 && !turn.outcome && (generating || onlineResearchBusy);
                    return (
                      <div key={turn.id} className="flex flex-col gap-2">
                        <div className="max-w-[92%] self-end whitespace-pre-wrap break-words rounded-xl bg-[var(--surface-sunken)] px-3 py-2 text-[12.5px] leading-5 text-ink">
                          {turn.fileName ? (
                            <span className="mb-1 flex items-center gap-1 text-[10.5px] text-ink-faint"><FileCode2 size={10} /> {basename(turn.fileName)}</span>
                          ) : null}
                          {turn.prompt}
                        </div>
                        {live ? (
                          <div className="flex flex-col gap-2">
                            <div role="status" aria-live="polite" className="flex items-center gap-2 text-[12px] text-ink-soft">
                              <Sparkles size={12} className="shrink-0 animate-pulse text-[var(--accent-strong)]" />
                              <span className="min-w-0 flex-1 truncate">
                                {onlineResearchBusy
                                  ? t("Looking things up online…")
                                  : stopping
                                    ? t("Stopping after the current step…")
                                    : editingLiveContent
                                      ? activeFileName
                                        ? t("Writing into {file}…", { file: basename(activeFileName) })
                                        : t("Writing into the file…")
                                      : activeGenerationFile
                                        ? t("Writing {file}", { file: activeGenerationFile })
                                        : generationPhase === "planning"
                                          ? t("Planning the files…")
                                          : t("Writing files…")}
                              </span>
                            </div>
                            {plan ? <PlanChecklist files={plan} activeIndex={activeStepIndex} completed={completedSteps} changes={stepChanges} /> : null}
                            {genNotes.map((note, index) => (
                              <div key={index} className="whitespace-pre-wrap text-[13px] leading-5 text-ink">{note}</div>
                            ))}
                            {showingCreateGeneration || (streamContent && genTarget !== "edit") ? (
                              <div className="max-h-[220px] overflow-auto rounded-lg bg-[var(--code-bg)] p-2.5">
                                <pre className="m-0 whitespace-pre-wrap break-words font-mono text-[10.5px] leading-4 text-[var(--code-text)]">{streamContent || "…"}</pre>
                              </div>
                            ) : null}
                          </div>
                        ) : null}
                        {turn.outcome ? (
                          <div
                            className={`text-[12.5px] leading-5 ${
                              turn.outcome.kind === "error"
                                ? "rounded-lg bg-[var(--danger-bg)] px-2.5 py-2 text-[var(--danger-strong)]"
                                : "text-ink"
                            }`}
                          >
                            {turn.outcome.kind === "error" ? turn.outcome.text : <Markdown content={turn.outcome.text} />}
                          </div>
                        ) : null}
                        {turn.plan?.length ? (
                          <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-card)] p-2">
                            {turn.plan.map((file) => (
                              <div key={file.file_name} className="px-1 py-1">
                                <div className="truncate font-mono text-[11px] text-ink">{file.file_name}</div>
                                <div className="text-[11.5px] leading-4 text-ink-soft">{file.brief}</div>
                              </div>
                            ))}
                            <div className="mt-1.5 border-t border-[var(--divider)] px-1 pt-2">
                              {buildMode === "plan" ? (
                                <span className="text-[11.5px] text-ink-faint">{t("Switch to Manual or Auto to build it.")}</span>
                              ) : (
                                <button type="button" onClick={() => buildPlan(turn)} disabled={generating} className="cursor-pointer rounded-lg border-0 bg-ink-rich px-2.5 py-1.5 text-[11.5px] font-medium text-white disabled:opacity-40">
                                  {t("Build this plan")}
                                </button>
                              )}
                            </div>
                          </div>
                        ) : null}
                        {turn.review && turn.reviewState !== "discarded" ? (
                          <div className="rounded-lg border border-[var(--border)] bg-[var(--surface-card)] p-2">
                            {turn.review.files.map((file) => (
                              <button
                                key={file.fileName}
                                type="button"
                                onClick={() => void viewReviewFile(turn.review!, file.fileName)}
                                disabled={turn.reviewState !== "pending"}
                                title={t("See the change")}
                                className={`flex w-full cursor-pointer items-center gap-2 rounded-md border-0 px-1.5 py-1 text-left text-[11.5px] disabled:cursor-default ${reviewDiff?.fileName === file.fileName ? "bg-[var(--accent-tint)]" : "bg-transparent hover:bg-[var(--sidebar-hover)]"}`}
                              >
                                <span className={`w-3 shrink-0 text-center font-semibold ${file.isNew ? "text-[var(--accent-strong)]" : "text-[#8A6A1F]"}`}>{file.isNew ? "+" : "~"}</span>
                                <span className="min-w-0 flex-1 truncate font-mono text-ink">{file.fileName}</span>
                              </button>
                            ))}
                            {turn.reviewState === "pending" || turn.reviewState === "applying" ? (
                              <div className="mt-1.5 flex items-center gap-2 border-t border-[var(--divider)] px-1 pt-2">
                                <button type="button" onClick={() => void acceptReview(turn)} disabled={turn.reviewState === "applying"} className="cursor-pointer rounded-lg border-0 bg-ink-rich px-2.5 py-1.5 text-[11.5px] font-medium text-white disabled:opacity-50">
                                  {turn.reviewState === "applying" ? t("Saving…") : t("Accept all")}
                                </button>
                                <button type="button" onClick={() => void discardReview(turn)} disabled={turn.reviewState === "applying"} className="cursor-pointer rounded-lg border border-[var(--border)] bg-transparent px-2.5 py-1.5 text-[11.5px] text-ink-soft hover:text-ink disabled:opacity-50">
                                  {t("Discard")}
                                </button>
                              </div>
                            ) : null}
                          </div>
                        ) : null}
                      </div>
                    );
                  })}
                </div>
              )}
            </div>

            <div className="shrink-0 border-t border-[var(--divider)] p-2.5">
              <div className="rounded-xl border border-[var(--border)] bg-[var(--surface-card)] transition-colors focus-within:border-[var(--accent)]">
                <div className="flex min-h-[28px] flex-wrap items-center gap-1 px-2 pt-2">
                  {activeFileName && aiOnFile ? (
                    <span className="inline-flex max-w-full items-center gap-1 rounded-md bg-[var(--surface-sunken)] py-0.5 pl-1.5 pr-0.5 text-[11px] text-ink">
                      <FileCode2 size={11} className="shrink-0 text-ink-faint" />
                      <span className="truncate">{basename(activeFileName)}</span>
                      <button type="button" onClick={() => setAiScope("project")} aria-label={t("Work on the whole project instead")} title={t("Work on the whole project instead")} className="flex h-4 w-4 cursor-pointer items-center justify-center rounded border-0 bg-transparent text-ink-faint hover:text-ink"><X size={10} /></button>
                    </span>
                  ) : (
                    <>
                      <span className="px-0.5 text-[11px] text-ink-faint">{t("Whole project")}</span>
                      {activeFileName ? (
                        <button type="button" onClick={() => setAiScope("file")} className="inline-flex cursor-pointer items-center gap-1 rounded-md border border-dashed border-[var(--border)] bg-transparent px-1.5 py-0.5 text-[11px] text-ink-soft hover:border-[var(--accent)] hover:text-ink">
                          + {basename(activeFileName)}
                        </button>
                      ) : null}
                    </>
                  )}
                </div>
                <textarea
                  value={aiDraft}
                  onChange={(event) => setAiDraft(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter" && !event.shiftKey) {
                      event.preventDefault();
                      sendToAi(aiDraft, aiOnFile ? "file" : "project");
                    }
                  }}
                  placeholder={aiOnFile ? t("What should change in this file?") : t("Build a feature, fix a bug…")}
                  rows={3}
                  disabled={workspaceRestorePending}
                  className="block w-full resize-none border-0 bg-transparent px-2.5 py-2 text-[12.5px] leading-5 text-ink outline-none placeholder:text-ink-faint"
                />
                <div className="flex items-center justify-between gap-2 px-2 pb-2">
                  <BuildModePicker compact />
                  {generating ? (
                    <button type="button" onClick={() => void stopGenerating()} disabled={stopping} aria-label={t("Stop")} title={t("Stop")} className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border-0 bg-ink-rich text-white disabled:opacity-60">
                      {stopping ? <Clock3 size={13} className="animate-spin" /> : <Square size={11} fill="currentColor" />}
                    </button>
                  ) : (
                    <button type="button" onClick={() => sendToAi(aiDraft, aiOnFile ? "file" : "project")} disabled={workspaceRestorePending || onlineResearchBusy || !aiDraft.trim()} aria-label={t("Send")} title={t("Send (Enter)")} className="flex h-7 w-7 cursor-pointer items-center justify-center rounded-lg border-0 bg-ink-rich text-white disabled:cursor-default disabled:opacity-35">
                      <ArrowUp size={14} />
                    </button>
                  )}
                </div>
              </div>
            </div>
          </aside>
        ) : null}
      </div>

      {/* ---------------- bottom panel: terminal + output ---------------- */}
      <section className={`${taskPanelOpen ? "flex" : "hidden"} h-[240px] shrink-0 flex-col border-t border-[var(--divider)] bg-[var(--code-panel)] text-[var(--code-text)]`}>
        <div className="flex h-9 shrink-0 items-center gap-1 border-b border-[var(--divider)] bg-[var(--code-chrome)] px-2">
          {(["terminal", "output"] as const).map((tab) => (
            <button
              key={tab}
              type="button"
              role="tab"
              aria-selected={panelTab === tab}
              onClick={() => {
                if (tab === "terminal") setTerminalStarted(true);
                setPanelTab(tab);
              }}
              className={`flex h-7 cursor-pointer items-center gap-1.5 rounded-md border-0 px-2.5 text-[11px] transition-colors ${
                panelTab === tab ? "bg-[var(--surface-card)] font-medium text-ink shadow-[var(--shadow-xs)]" : "bg-transparent text-ink-soft hover:text-ink"
              }`}
            >
              {tab === "terminal" ? <Terminal size={12} /> : <ListChecks size={12} />}
              {tab === "terminal" ? t("Terminal") : t("Output")}
              {tab === "output" && taskRunning ? <span className="h-1.5 w-1.5 animate-pulse rounded-full bg-[var(--accent)]" /> : null}
            </button>
          ))}
          {panelTab === "output" ? (
            <div className="ml-2 flex min-w-0 flex-1 items-center gap-2">
            {(["install", "dev", "build", "test"] as CodeTaskName[]).map((task) => {
              const available = projectTasks?.available_tasks.includes(task) ?? false;
              return (
                <button
                  key={task}
                  type="button"
                  onClick={() => {
                    if (!workspaceRestorePendingRef.current) setPendingTaskApproval(task);
                  }}
                  disabled={workspaceRestorePending || !available || taskRunning}
                  title={available ? projectTaskDescription(task) : t("{task} is not available for this project", { task })}
                  className="flex h-6 cursor-pointer items-center gap-1.5 rounded-md border border-[var(--divider)] bg-[var(--surface-sunken)] px-2 text-[10px] capitalize text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink disabled:cursor-not-allowed disabled:opacity-30"
                >
                  {task === "install" ? <PackagePlus size={10} /> : <Play size={9} />}
                  {task}
                </button>
              );
            })}
            {taskRunning ? (
              <button
                type="button"
                onClick={() => void stopProjectTask()}
                disabled={taskStopping}
                className="flex h-6 cursor-pointer items-center gap-1.5 rounded-md border border-[var(--danger-border)]/50 bg-[var(--danger-bg)]/35 px-2 text-[10px] text-[var(--danger)] hover:bg-[var(--danger-bg)]/55 disabled:opacity-60"
              >
                {taskStopping ? <Clock3 size={10} className="animate-spin" /> : <StopCircle size={10} />}
                {taskStopping ? t("Stopping…") : `Stop ${activeTask ?? "task"}`}
              </button>
            ) : null}
            {lastFailedTask && !taskRunning ? (
              <button
                type="button"
                onClick={() => {
                  const diagnostics = taskOutput.slice(-6_000);
                  setAiPanelOpen(true);
                  sendToAi(
                    `Repair this project so its ${lastFailedTask} task succeeds. Use the diagnostics below, fix the root cause across every necessary file, and preserve unrelated behavior.\n\nDIAGNOSTICS:\n${diagnostics}`,
                    "project",
                    t("Fix the failing {task}", { task: lastFailedTask ?? "" }),
                  );
                }}
                disabled={workspaceRestorePending || generating}
                className="flex h-6 cursor-pointer items-center gap-1.5 rounded-md border border-[var(--accent-on-dark)]/35 bg-[var(--accent-on-dark)]/10 px-2 text-[10px] text-[var(--accent-strong)] hover:bg-[var(--accent-on-dark)]/20 disabled:opacity-40"
              >
                <Sparkles size={10} /> {t("Fix with AI")}
              </button>
            ) : null}
            <span className="min-w-0 flex-1 truncate text-right text-[10px] text-ink-faint">{taskMessage}</span>
            </div>
          ) : (
            <span className="flex-1" />
          )}
          <button type="button" onClick={() => setTaskPanelOpen(false)} aria-label={t("Hide panel")} title={t("Hide panel (Ctrl+`)")} className="flex h-6 w-6 cursor-pointer items-center justify-center rounded-md border-0 bg-transparent text-ink-faint hover:bg-[var(--sidebar-hover)] hover:text-ink"><X size={11} /></button>
        </div>
        <div className={`${panelTab === "terminal" ? "block" : "hidden"} min-h-0 flex-1`}>
          {terminalStarted ? (
            <ProjectTerminal key={projectFolder} folder={projectFolder} visible={taskPanelOpen && panelTab === "terminal"} />
          ) : null}
        </div>
        {panelTab === "output" ? (
          <pre className="m-0 min-h-0 flex-1 overflow-auto whitespace-pre-wrap break-words px-4 py-3 font-mono text-[10.5px] leading-[17px] text-[var(--ink-soft)]">
            {projectTasks
              ? taskOutput ||
                (projectTasks.available_tasks.includes("install")
                  ? projectTasks.has_node_modules
                    ? t("Ready. Dependencies are installed.")
                    : t("Ready. Install dependencies before running this project.")
                  : t("Ready to run {manager} project tasks.", { manager: projectTasks.package_manager }))
              : t("No supported project manifest found. Open or generate a JavaScript, Rust, or Python project to enable tasks.")}
          </pre>
        ) : null}
      </section>

      {/* ---------------- status bar ---------------- */}
      <footer className="flex h-8 shrink-0 items-center gap-3 border-t border-[var(--divider)] bg-[var(--sidebar-bg)] px-3 text-[12px] font-medium text-ink-soft">
        {activeFileName ? (
          <>
            <span className={activeFileDirty ? "text-[var(--accent-ink)]" : savedPulse ? "text-[var(--success)]" : "text-ink"}>{activeFileDirty ? t("Saving…") : t("Saved")}</span>
            <span>{activeLanguage}</span>
            <span>{t("{count} lines", { count: lineCount })}</span>
          </>
        ) : (
          <span className="truncate">{projectFolder}</span>
        )}
        <span className="flex-1" />
        <button
          type="button"
          onClick={toggleTerminal}
          title={t("Terminal (Ctrl+`)")}
          className={`flex h-6 cursor-pointer items-center gap-1.5 rounded border-0 px-1.5 text-[12px] font-medium transition-colors ${taskPanelOpen && panelTab === "terminal" ? "bg-[var(--sidebar-hover)] text-ink" : "bg-transparent text-ink-soft hover:text-ink"}`}
        >
          <Terminal size={12} /> {t("Terminal")}
        </button>
        <button
          type="button"
          onClick={() => setAiPanelOpen((open) => !open)}
          title={t("AI (Ctrl+L)")}
          className={`flex h-6 cursor-pointer items-center gap-1.5 rounded border-0 px-1.5 text-[12px] font-medium transition-colors ${aiPanelOpen ? "bg-[var(--sidebar-hover)] text-ink" : "bg-transparent text-ink-soft hover:text-ink"}`}
        >
          <Sparkles size={12} /> AI
        </button>
      </footer>
      <WbModal open={newFileOpen} title={t("Create blank file")} description={t("Saved directly into this project folder.")} onClose={() => { setNewFileOpen(false); setNewFileError(""); }} width="max-w-[440px]">
        <form className="space-y-4 px-6 py-5" onSubmit={(event) => { event.preventDefault(); void handleCreateBlankFile(); }}>
          <WbField label={t("File name")}>
            <input autoFocus value={newFileName} onChange={(event) => { setNewFileName(event.target.value); setNewFileError(""); }} placeholder={t("example.ts")} disabled={workspaceRestorePending} className={wbInputClass} />
          </WbField>
          {newFileError && <div className="text-[11px] text-[var(--danger-strong)]">{newFileError}</div>}
          <div className="flex justify-end gap-2"><WbButton variant="quiet" onClick={() => { setNewFileOpen(false); setNewFileError(""); }}>{t("Cancel")}</WbButton><WbButton type="submit" disabled={workspaceRestorePending || !newFileName.trim()}><FilePlus2 size={14} /> {t("Create file")}</WbButton></div>
        </form>
      </WbModal>

      <WbModal open={renamingFile !== null} title={t("Rename file")} onClose={() => setRenamingFile(null)} width="max-w-[440px]">
        <form className="space-y-4 px-6 py-5" onSubmit={(event) => { event.preventDefault(); void handleRename(); }}>
          <WbField label={t("File name")}><input autoFocus value={renameValue} onChange={(event) => setRenameValue(event.target.value)} disabled={workspaceRestorePending} className={wbInputClass} /></WbField>
          <div className="flex justify-end gap-2"><WbButton variant="quiet" onClick={() => setRenamingFile(null)}>{t("Cancel")}</WbButton><WbButton type="submit" disabled={workspaceRestorePending || !renameValue.trim()}>{t("Rename")}</WbButton></div>
        </form>
      </WbModal>

      <ConfirmDialog
        open={deletingFile !== null}
        title={t("Delete file")}
        message={deletingFile ? t("Delete \"{file}\" from this project folder? This cannot be undone.", { file: deletingFile }) : ""}
        confirmLabel={t("Delete")}
        danger
        onConfirm={() => void handleDelete()}
        onCancel={() => setDeletingFile(null)}
      />
      <ConfirmDialog
        open={pendingOnlineCodeRequest !== null}
        title={t("Allow online code research?")}
        message={pendingOnlineCodeRequest
          ? t("This coding request asks for current web information. Allow GreenCube to search for technical references once for: “{request}”? Search results are treated as untrusted reference material and are not permission to run commands or install packages.", {
              request: `${pendingOnlineCodeRequest.prompt.slice(0, 180)}${pendingOnlineCodeRequest.prompt.length > 180 ? "..." : ""}`,
            })
          : ""}
        confirmLabel={t("Search once")}
        onConfirm={() => void approveOnlineCodeResearch()}
        onCancel={() => setPendingOnlineCodeRequest(null)}
      />
      <ConfirmDialog
        open={pendingTaskApproval !== null}
        title={pendingTaskApproval === "install" ? t("Install project dependencies") : t("Run {task} task", { task: pendingTaskApproval ?? "project" })}
        message={pendingTaskApproval
          ? pendingTaskApproval === "install"
            ? t("Run \"{command}\" directly on this PC? This can download packages and change project files. It is not isolated; package lifecycle scripts are disabled.", { command: projectTaskDescription(pendingTaskApproval) })
            : t("Run \"{command}\" directly on this computer? This manual task is not isolated and uses your account's system permissions, so continue only if you trust the project.", { command: projectTaskDescription(pendingTaskApproval) })
          : ""}
        confirmLabel={pendingTaskApproval === "install" ? t("Install") : t("Run task")}
        onConfirm={() => {
          const task = pendingTaskApproval;
          setPendingTaskApproval(null);
          if (task) void runProjectTask(task);
        }}
        onCancel={() => setPendingTaskApproval(null)}
      />
    </div>
  );
}
