import { useEffect, useState } from "react";
import { Folder, Trash2 } from "lucide-react";
import ConfirmDialog from "../ConfirmDialog";
import { t } from "../../i18n";
import {
  CODING_FOLDERS_EVENT,
  folderName,
  forgetCodingFolder,
  openCodingFolder,
  readCoding,
  type CodingFolders,
} from "../../lib/codingFolders";

// The folders Code has opened with a coding agent, newest first. Clicking one
// opens it again with the agent last used.

export default function CodingFolderList({ onOpenProject }: { onOpenProject: () => void }) {
  const [projects, setProjects] = useState<CodingFolders>(() => {
    const stored = readCoding();
    return { folders: stored.recent, active: stored.folder };
  });
  const [pendingRemove, setPendingRemove] = useState<string | null>(null);

  useEffect(() => {
    const onChange = (event: Event) => setProjects((event as CustomEvent<CodingFolders>).detail);
    window.addEventListener(CODING_FOLDERS_EVENT, onChange);
    return () => window.removeEventListener(CODING_FOLDERS_EVENT, onChange);
  }, []);

  return (
    <>
      <div className="px-4 pb-1 pt-5 text-[11px] font-medium text-ink-faint">{t("Projects")}</div>
      <nav className="no-scrollbar flex-1 overflow-y-auto px-2.5">
        {projects.folders.length === 0 ? (
          <div className="px-3 py-2 text-[12px] text-ink-faint">{t("Pick a coding agent and a folder to start.")}</div>
        ) : (
          projects.folders.map((folder) => {
            const isActive = projects.active === folder;
            return (
              <div
                key={folder}
                onClick={() => {
                  onOpenProject();
                  openCodingFolder(folder);
                }}
                title={folder}
                className={`group mb-0.5 flex w-full cursor-pointer items-center gap-2 rounded-xl py-2 pl-3 pr-2 text-left text-[13px] transition-colors duration-base ${
                  isActive
                    ? "bg-[var(--accent-tint)] font-medium text-[var(--accent-strong)]"
                    : "bg-transparent text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                }`}
              >
                <Folder size={13} strokeWidth={1.8} className="shrink-0 opacity-70" />
                <span className="flex-1 truncate">{folderName(folder)}</span>
                <button
                  type="button"
                  onClick={(event) => {
                    event.stopPropagation();
                    setPendingRemove(folder);
                  }}
                  aria-label={t("Remove {name}", { name: folderName(folder) })}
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
            ? t("\"{name}\" will be removed from this list. The folder and its files stay on this computer.", { name: folderName(pendingRemove) })
            : ""
        }
        confirmLabel={t("Remove")}
        danger
        onConfirm={() => {
          if (pendingRemove) forgetCodingFolder(pendingRemove);
          setPendingRemove(null);
        }}
        onCancel={() => setPendingRemove(null)}
      />
    </>
  );
}
