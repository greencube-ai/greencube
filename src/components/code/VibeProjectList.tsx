import { useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Pencil, Trash2 } from "lucide-react";
import ConfirmDialog from "../ConfirmDialog";
import { agentIdFor, useVibeProjects } from "../../code/vibeProjects";
import { t } from "../../i18n";

// Vibecoder projects in the sidebar, where Codex keeps its threads. Shown in
// place of the chat list while you are in Vibecoder.
export default function VibeProjectList({ onOpenProject }: { onOpenProject: () => void }) {
  const { projects, active, selectProject, renameProject, deleteProject } = useVibeProjects();
  const [renamingId, setRenamingId] = useState<string | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const [pendingDelete, setPendingDelete] = useState<{ id: string; name: string } | null>(null);

  function finishRename() {
    if (renamingId) renameProject(renamingId, renameDraft);
    setRenamingId(null);
  }

  return (
    <>
      <div className="px-4 pb-1 pt-5 text-[11px] font-medium text-ink-faint">{t("Projects")}</div>

      <nav className="no-scrollbar flex-1 overflow-y-auto px-2.5">
        {projects.length === 0 ? (
          <div className="px-3 py-2 text-[12px] text-ink-faint">{t("No apps yet. Describe an app, a site or a game.")}</div>
        ) : (
          projects.map((project) => {
            const isActive = active?.id === project.id;
            if (renamingId === project.id) {
              return (
                <input
                  key={project.id}
                  autoFocus
                  value={renameDraft}
                  maxLength={40}
                  onChange={(event) => setRenameDraft(event.target.value)}
                  onBlur={finishRename}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") finishRename();
                    if (event.key === "Escape") setRenamingId(null);
                  }}
                  aria-label={t("Project name")}
                  className="mb-0.5 w-full rounded-xl border border-[var(--accent)] bg-[var(--surface-card)] px-3 py-2 text-[13px] text-ink outline-none"
                />
              );
            }
            return (
              <div
                key={project.id}
                onClick={() => {
                  selectProject(project.id);
                  onOpenProject();
                }}
                title={project.name}
                className={`group mb-0.5 flex cursor-pointer items-center gap-2 rounded-xl py-2 pl-3 pr-2 text-[13px] transition-colors duration-base ${
                  isActive
                    ? "bg-[var(--accent-tint)] font-medium text-[var(--accent-strong)]"
                    : "text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                }`}
              >
                <span className="flex-1 truncate">{project.name}</span>
                <button
                  type="button"
                  onClick={(event) => {
                    event.stopPropagation();
                    setRenameDraft(project.name);
                    setRenamingId(project.id);
                  }}
                  aria-label={`Rename ${project.name}`}
                  className="flex shrink-0 cursor-pointer items-center border-0 bg-transparent leading-none text-ink-faint opacity-0 transition-all duration-fast hover:text-ink group-hover:opacity-100"
                >
                  <Pencil size={12} strokeWidth={1.8} />
                </button>
                <button
                  type="button"
                  onClick={(event) => {
                    event.stopPropagation();
                    setPendingDelete({ id: project.id, name: project.name });
                  }}
                  aria-label={`Delete ${project.name}`}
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
        open={pendingDelete !== null}
        title={t("Delete project")}
        message={
          pendingDelete
            ? t("\"{name}\" will be removed from GreenCube. Its files stay on this computer.", { name: pendingDelete.name })
            : ""
        }
        confirmLabel={t("Delete")}
        danger
        onConfirm={() => {
          if (pendingDelete) {
            // Stops anything still building for it, and forgets its agent.
            void invoke("delete_channel_agent", { agentId: agentIdFor(pendingDelete.id) }).catch(() => {});
            deleteProject(pendingDelete.id);
          }
          setPendingDelete(null);
        }}
        onCancel={() => setPendingDelete(null)}
      />
    </>
  );
}
