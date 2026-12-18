import { useEffect, useState } from "react";
import { Folder, Trash2 } from "lucide-react";
import ConfirmDialog from "../ConfirmDialog";
import { t } from "../../i18n";

// Developer projects in the sidebar: the folders you have opened, newest first.
// The Workbench owns that list; it announces changes with an event and opens a
// folder when asked, so unsaved edits are flushed by the screen that holds them.

export const DEV_PROJECTS_EVENT = "gc-dev-projects";
export const DEV_OPEN_FOLDER_EVENT = "gc-dev-open-folder";
/// Take a folder off the list. Vibecoder projects have always been removable;
/// Developer ones were not, so an opened folder stayed in the sidebar forever.
export const DEV_FORGET_FOLDER_EVENT = "gc-dev-forget-folder";

export interface DevProjectsDetail {
  folders: string[];
  active: string | null;
}

const WORKBENCH_STORAGE_KEY = "greencube.pro.workspace.v1";

function readInitial(): DevProjectsDetail {
  try {
    const parsed = JSON.parse(localStorage.getItem(WORKBENCH_STORAGE_KEY) ?? "{}");
    return {
      folders: Array.isArray(parsed.codeRecentFolders)
        ? parsed.codeRecentFolders.filter((entry: unknown): entry is string => typeof entry === "string")
        : [],
      active: typeof parsed.codeProjectFolder === "string" ? parsed.codeProjectFolder : null,
    };
  } catch {
    return { folders: [], active: null };
  }
}

/** Ask the Developer screen to open a folder, or its "Open a project" page for null. */
export function openDevFolder(folder: string | null) {
  window.dispatchEvent(new CustomEvent<string | null>(DEV_OPEN_FOLDER_EVENT, { detail: folder }));
}

function basename(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/** Ask the Developer screen to forget a folder (the files stay on disk). */
export function forgetDevFolder(folder: string) {
  window.dispatchEvent(new CustomEvent<string>(DEV_FORGET_FOLDER_EVENT, { detail: folder }));
}

export default function DevProjectList({ onOpenProject }: { onOpenProject: () => void }) {
  const [projects, setProjects] = useState<DevProjectsDetail>(readInitial);
  const [pendingRemove, setPendingRemove] = useState<string | null>(null);

  useEffect(() => {
    const onChange = (event: Event) => setProjects((event as CustomEvent<DevProjectsDetail>).detail);
    window.addEventListener(DEV_PROJECTS_EVENT, onChange);
    return () => window.removeEventListener(DEV_PROJECTS_EVENT, onChange);
  }, []);

  return (
    <>
      <div className="px-4 pb-1 pt-5 text-[11px] font-medium text-ink-faint">{t("Projects")}</div>
      <nav className="no-scrollbar flex-1 overflow-y-auto px-2.5">
        {projects.folders.length === 0 ? (
          <div className="px-3 py-2 text-[12px] text-ink-faint">{t("No apps yet. Describe an app, a site or a game.")}</div>
        ) : (
          projects.folders.map((folder) => {
            const isActive = projects.active === folder;
            return (
              <div
                key={folder}
                onClick={() => {
                  onOpenProject();
                  openDevFolder(folder);
                }}
                title={folder}
                className={`group mb-0.5 flex w-full cursor-pointer items-center gap-2 rounded-xl py-2 pl-3 pr-2 text-left text-[13px] transition-colors duration-base ${
                  isActive
                    ? "bg-[var(--accent-tint)] font-medium text-[var(--accent-strong)]"
                    : "bg-transparent text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                }`}
              >
                <Folder size={13} strokeWidth={1.8} className="shrink-0 opacity-70" />
                <span className="flex-1 truncate">{basename(folder)}</span>
                <button
                  type="button"
                  onClick={(event) => {
                    event.stopPropagation();
                    setPendingRemove(folder);
                  }}
                  aria-label={`Remove ${basename(folder)}`}
                  className="flex shrink-0 cursor-pointer items-center border-0 bg-transparent leading-none text-ink-faint opacity-0 transition-all duration-fast hover:text-[var(--danger)] group-hover:opacity-100"
                >
                  <Trash2 size={13} strokeWidth={1.8} />
                </button>
              </div>
            );
          })
        )}
      </nav>

      <ConfirmDialog
        open={pendingRemove !== null}
        title={t("Remove project")}
        message={
          pendingRemove
            ? t("\"{name}\" will be removed from this list. The folder and its files stay on this computer.", { name: basename(pendingRemove) })
            : ""
        }
        confirmLabel={t("Remove")}
        danger
        onConfirm={() => {
          if (pendingRemove) forgetDevFolder(pendingRemove);
          setPendingRemove(null);
        }}
        onCancel={() => setPendingRemove(null)}
      />
    </>
  );
}
