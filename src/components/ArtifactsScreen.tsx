import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Search,
  Trash2,
  X,
  ArrowLeft,
  Pencil,
  LayoutGrid,
  List,
  Undo2,
  Presentation,
  FileText,
  ListChecks,
  Layers,
  Table,
  LineChart,
  Workflow,
  Tags,
  Network,
  CalendarRange,
  BarChart3,
  CircuitBoard,
  Atom,
  MoveUpRight,
  Globe,
  Briefcase,
  Sparkles,
  type LucideIcon,
} from "lucide-react";
import {
  ChatArtifactView,
  parseArtifactJson,
  ARTIFACT_TYPE_LABEL,
  type ChatArtifact,
} from "./MainArea";
import ConfirmDialog from "./ConfirmDialog";
import { t, tr, msg, currentLanguage } from "../i18n";
import EmptyState from "./messages/EmptyState";

// The gallery: everything GreenCube has built for you, in one place. Artifacts
// live in their own table (db::Artifact), so this list survives a restart and
// costs the chat no context to show — reading it never touches a conversation.
// Shaped after ChatsScreen (title + filter + search + rows) so the two browsing
// screens feel like the same app.

interface StoredArtifact {
  id: number;
  conversation_id: string;
  message_id: number | null;
  kind: string;
  title: string;
  content: string;
  created_at: number;
  updated_at: number;
  /// What it was before its last change, when there was one.
  previous_content: string | null;
}

type KindFilter = "all" | "webpage" | "flashcards" | "quiz" | "document" | "table" | "graph" | "flow";
type Layout = "grid" | "list";

// Grid is the default — a gallery should show the work, not file it. Remembered
// so the choice sticks between sessions.
const LAYOUT_KEY = "gc_artifacts_layout";

// Labels are translated where they are shown.
const FILTERS: { id: KindFilter; label: string }[] = [
  { id: "all", label: msg("All") },
  { id: "webpage", label: msg("Web pages") },
  { id: "flashcards", label: msg("Flashcards") },
  { id: "quiz", label: msg("Quizzes") },
  { id: "document", label: msg("Documents") },
  { id: "table", label: msg("Tables") },
  { id: "graph", label: msg("Graphs") },
  { id: "flow", label: msg("Flowcharts") },
];

// A stored row renders through the SAME components the chat uses: a web page is
// raw HTML, every card type is its artifact JSON. Returning null (rather than
// throwing) means one unreadable row can never take the whole gallery down.
function toChatArtifact(row: StoredArtifact): ChatArtifact | null {
  if (row.kind === "webpage") {
    return { type: "webpage", title: row.title, html: row.content };
  }
  return parseArtifactJson(row.content);
}

// In the app's language, not the system's: "Yesterday" stayed English on a
// Spanish screen (robot, 2026-10-24).
function relativeDay(seconds: number): string {
  const d = new Date(seconds * 1000);
  const now = new Date();
  const lang = currentLanguage();
  if (d.toDateString() === now.toDateString())
    return d.toLocaleTimeString(lang, { hour: "numeric", minute: "2-digit" });
  const yesterday = new Date(now);
  yesterday.setDate(now.getDate() - 1);
  if (d.toDateString() === yesterday.toDateString()) {
    const word = new Intl.RelativeTimeFormat(lang, { numeric: "auto" }).format(-1, "day");
    return word.charAt(0).toLocaleUpperCase(lang) + word.slice(1);
  }
  return d.toLocaleDateString(lang, { month: "short", day: "numeric" });
}

// Each kind its own icon and colour (Hector, 11-10: every card showed the same
// box, so a deck, a quiz and a diagram looked alike in the list).
const KIND_ICON: Record<string, [LucideIcon, string, string]> = {
  slides: [Presentation, "#FCEBD6", "#A3561A"],
  document: [FileText, "#E3ECF8", "#2F5C93"],
  quiz: [ListChecks, "#E3F3E8", "#2E7D4F"],
  flashcards: [Layers, "#EFE6F8", "#6B45A0"],
  table: [Table, "#E8EEF0", "#3E5C66"],
  graph: [LineChart, "#E0F1F4", "#1F6E7D"],
  bars: [BarChart3, "#E0F1F4", "#1F6E7D"],
  flow: [Workflow, "#F6E9E1", "#9A4E25"],
  labelled: [Tags, "#F8E6EA", "#A23B54"],
  map: [Network, "#ECEAF8", "#4E4AA3"],
  timeline: [CalendarRange, "#F4EEDC", "#8A6A16"],
  circuit: [CircuitBoard, "#E4F0E2", "#3F6E35"],
  atom: [Atom, "#E2EEF6", "#2D6A93"],
  forces: [MoveUpRight, "#F7E7E2", "#9C4630"],
  webpage: [Globe, "#E3EEF7", "#2D628F"],
  workspace: [Briefcase, "#EEEAE3", "#6A5B43"],
};

function KindIcon({ kind }: { kind: string }) {
  const [Icon, bg, fg] = KIND_ICON[kind] ?? [Sparkles, "var(--surface-sunken)", "var(--ink-soft)"];
  return (
    <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg" style={{ background: bg, color: fg }}>
      <Icon size={17} strokeWidth={1.9} />
    </span>
  );
}

function kindLabel(kind: string): string {
  return t(ARTIFACT_TYPE_LABEL[kind as ChatArtifact["type"]] ?? "Artifact");
}

export default function ArtifactsScreen({ onClose }: { onClose: () => void }) {
  const [rows, setRows] = useState<StoredArtifact[]>([]);
  const [loading, setLoading] = useState(true);
  const [openId, setOpenId] = useState<number | null>(null);
  const [pendingDelete, setPendingDelete] = useState<StoredArtifact | null>(null);
  const [query, setQuery] = useState("");
  const [filter, setFilter] = useState<KindFilter>("all");
  const [filterOpen, setFilterOpen] = useState(false);
  const [renamingId, setRenamingId] = useState<number | null>(null);
  const [renameDraft, setRenameDraft] = useState("");
  const renameInputRef = useRef<HTMLInputElement>(null);
  const [layout, setLayout] = useState<Layout>(
    () => (localStorage.getItem(LAYOUT_KEY) as Layout) || "grid"
  );

  function chooseLayout(next: Layout) {
    setLayout(next);
    localStorage.setItem(LAYOUT_KEY, next);
  }

  useEffect(() => {
    invoke<StoredArtifact[]>("list_artifacts", { limit: 200 })
      .then(setRows)
      .catch((e) => console.error("list_artifacts failed:", e))
      .finally(() => setLoading(false));
  }, []);

  useEffect(() => {
    if (renamingId !== null) renameInputRef.current?.select();
  }, [renamingId]);

  // Escape unwinds one layer at a time — rename, then the open artifact, then the
  // gallery — so it never yanks you out of something you were reading.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== "Escape") return;
      if (renamingId !== null) setRenamingId(null);
      else if (openId !== null) setOpenId(null);
      else onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openId, renamingId, onClose]);

  const visible = useMemo(() => {
    const q = query.trim().toLowerCase();
    return rows.filter((r) => {
      if (filter !== "all" && r.kind !== filter) return false;
      return !q || r.title.toLowerCase().includes(q);
    });
  }, [rows, query, filter]);

  async function performDelete() {
    const target = pendingDelete;
    if (!target) return;
    setPendingDelete(null);
    try {
      await invoke("delete_artifact", { id: target.id });
      setRows((list) => list.filter((r) => r.id !== target.id));
      if (openId === target.id) setOpenId(null);
    } catch (e) {
      console.error("delete_artifact failed:", e);
    }
  }

  async function commitRename(id: number) {
    const title = renameDraft.trim();
    setRenamingId(null);
    const current = rows.find((r) => r.id === id);
    if (!title || !current || title === current.title) return;
    // Show the new name at once, then persist; on failure put the old one back
    // rather than leave the screen lying about what was saved.
    setRows((list) => list.map((r) => (r.id === id ? { ...r, title } : r)));
    try {
      await invoke("rename_artifact", { id, title });
    } catch (e) {
      console.error("rename_artifact failed:", e);
      setRows((list) => list.map((r) => (r.id === id ? { ...r, title: current.title } : r)));
    }
  }

  // One step back. The row swaps at once so the gallery never looks stuck, and
  // swaps back with the reason if the save fails.
  async function undoArtifact(id: number) {
    const row = rows.find((r) => r.id === id);
    if (!row?.previous_content) return;
    setRows((list) =>
      list.map((r) =>
        r.id === id
          ? { ...r, content: r.previous_content ?? r.content, previous_content: r.content }
          : r
      )
    );
    try {
      await invoke("undo_artifact", { id });
    } catch (e) {
      console.error("undo_artifact failed:", e);
      setRows((list) =>
        list.map((r) =>
          r.id === id
            ? { ...r, content: row.content, previous_content: row.previous_content }
            : r
        )
      );
    }
  }

  const open = rows.find((r) => r.id === openId) ?? null;
  const openArtifact = open ? toChatArtifact(open) : null;

  // Reading an artifact: full height so a web page fills the screen (its renderer
  // sizes with h-full — an auto-height parent collapses it to a 420px stub).
  if (open) {
    return (
      <div className="flex h-full flex-col bg-cream">
        <div className="flex items-center gap-3 px-8 pt-7 pb-4">
          <button
            type="button"
            onClick={() => setOpenId(null)}
            className="flex items-center gap-1.5 rounded-lg border-0 bg-transparent px-2 py-1 text-[13px] text-ink-soft cursor-pointer transition-colors hover:text-ink"
          >
            <ArrowLeft size={15} strokeWidth={2} />
            {t("All artifacts")}
          </button>
          <span className="min-w-0 truncate text-[13px] font-medium text-ink">{open.title}</span>
          <div className="flex-1" />
          <button
            type="button"
            onClick={() => setOpenId(null)}
            aria-label={t("Back to artifacts")}
            title={t("Back to artifacts (esc)")}
            className="flex h-7 w-7 items-center justify-center rounded-full border-0 bg-transparent text-ink-faint transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
          >
            <X size={15} strokeWidth={2} />
          </button>
        </div>
        <div className="min-h-0 flex-1 px-8 pb-8">
          <div className="mx-auto h-full max-w-[1100px] overflow-y-auto">
            {openArtifact ? (
              <ChatArtifactView artifact={openArtifact} />
            ) : (
              <div className="flex h-full items-center justify-center text-[13px] text-ink-soft">
                {t("This artifact can't be opened — its saved content isn't readable.")}
              </div>
            )}
          </div>
        </div>
      </div>
    );
  }

  return (
    // Opaque cream: the gallery covers the chat, so the hero underneath must not
    // show through it.
    <div className="flex h-full flex-col bg-cream">
      <div className="mx-auto flex h-full w-full max-w-[900px] flex-col px-8 py-8">
        <div className="flex items-center justify-between gap-4">
          <h1
            className="text-[32px] text-ink"
            style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
          >
            {t("Artifacts")}
          </h1>
          <div className="flex items-center gap-2">
            <div className="flex gap-0.5 rounded-lg border border-[var(--border)] bg-[var(--surface-sunken)] p-[3px]">
              {([
                { id: "grid" as const, icon: <LayoutGrid size={13} strokeWidth={2} />, label: t("Grid view") },
                { id: "list" as const, icon: <List size={13} strokeWidth={2} />, label: t("List view") },
              ]).map((opt) => (
                <button
                  key={opt.id}
                  type="button"
                  onClick={() => chooseLayout(opt.id)}
                  aria-label={opt.label}
                  aria-pressed={layout === opt.id}
                  title={opt.label}
                  className={`flex h-6 w-7 items-center justify-center rounded-md border-0 cursor-pointer transition-all duration-fast ${
                    layout === opt.id
                      ? "bg-[var(--surface-card)] text-ink shadow-[var(--shadow-xs)]"
                      : "bg-transparent text-ink-faint hover:text-ink"
                  }`}
                >
                  {opt.icon}
                </button>
              ))}
            </div>
            <div className="relative">
              <button
                type="button"
                onClick={() => setFilterOpen((v) => !v)}
                className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
              >
                {tr("Filter by {kind}", {
                  kind: <span className="font-medium text-ink">{t(FILTERS.find((f) => f.id === filter)!.label)}</span>,
                })}
                <svg width="11" height="11" viewBox="0 0 24 24" fill="none" className="mt-0.5">
                  <path d="M6 9l6 6 6-6" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
                </svg>
              </button>
              {filterOpen && (
                <>
                  <div className="fixed inset-0 z-10" onClick={() => setFilterOpen(false)} />
                  <div className="absolute right-0 z-20 mt-1.5 w-[160px] overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-card)] shadow-[0_12px_32px_rgba(26,34,29,0.14)]">
                    {FILTERS.map((f) => (
                      <button
                        key={f.id}
                        type="button"
                        onClick={() => {
                          setFilter(f.id);
                          setFilterOpen(false);
                        }}
                        className={`block w-full px-4 py-2 text-left text-[13px] transition-colors hover:bg-[var(--surface-sunken)] ${
                          filter === f.id ? "font-medium text-[var(--accent-strong)]" : "text-ink-soft"
                        }`}
                      >
                        {t(f.label)}
                      </button>
                    ))}
                  </div>
                </>
              )}
            </div>
          </div>
        </div>

        <div className="mt-5 flex items-center gap-2.5 rounded-2xl border border-[rgba(126,138,90,0.34)] bg-[var(--surface-card)] px-4 py-3 transition-colors focus-within:border-[var(--accent)]">
          <Search size={17} strokeWidth={2} className="shrink-0 text-ink-faint" />
          <input
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("Search artifacts…")}
            aria-label={t("Search artifacts")}
            className="w-full flex-1 border-0 bg-transparent text-[15px] text-ink outline-none placeholder:text-ink-faint"
          />
        </div>

        <div className="no-scrollbar mt-4 min-h-0 flex-1 overflow-y-auto">
          {loading ? null : rows.length === 0 ? (
            <EmptyState
              title={t("Nothing made yet")}
              body={t("Slides, flashcards, quizzes and pages GreenCube makes for you land here, and stay.")}
            />
          ) : visible.length === 0 ? (
            <EmptyState
              title={t("No results")}
              body={t("Try fewer words, or set the filter back to All.")}
            />
          ) : (
            <div
              className={
                layout === "grid"
                  ? "grid grid-cols-1 gap-2 pb-4 sm:grid-cols-2"
                  : "flex flex-col gap-1.5 pb-4"
              }
            >
              {visible.map((row) => (
                <div
                  key={row.id}
                  role="button"
                  tabIndex={0}
                  onClick={() => renamingId !== row.id && setOpenId(row.id)}
                  onKeyDown={(e) => {
                    if (renamingId === row.id) return;
                    if (e.key === "Enter" || e.key === " ") setOpenId(row.id);
                  }}
                  className="group flex cursor-pointer items-center gap-3 rounded-xl border border-[var(--border-strong)] bg-[var(--surface-card)] px-4 py-3 text-left transition-all duration-base ease-spring hover:shadow-[0_2px_10px_rgba(0,0,0,0.06)]"
                >
                  <KindIcon kind={row.kind} />
                  <span className="min-w-0 flex-1">
                    <span className="block text-[10px] uppercase tracking-[0.14em] text-ink-soft">
                      {kindLabel(row.kind)}
                    </span>
                    {renamingId === row.id ? (
                      <input
                        ref={renameInputRef}
                        value={renameDraft}
                        onChange={(e) => setRenameDraft(e.target.value)}
                        onClick={(e) => e.stopPropagation()}
                        onBlur={() => commitRename(row.id)}
                        onKeyDown={(e) => {
                          e.stopPropagation();
                          if (e.key === "Enter") commitRename(row.id);
                          if (e.key === "Escape") setRenamingId(null);
                        }}
                        className="w-full border-0 border-b border-[var(--accent)] bg-transparent text-[14px] font-semibold leading-5 text-ink outline-none"
                      />
                    ) : (
                      <span className="block truncate text-[14px] font-semibold leading-5 text-ink">
                        {row.title}
                      </span>
                    )}
                    <span className="block truncate text-[11px] leading-4 text-ink-faint">
                      {relativeDay(row.created_at)}
                    </span>
                  </span>
                  <span className="flex shrink-0 items-center gap-0.5 opacity-0 transition-opacity group-hover:opacity-100">
                    {row.previous_content && (
                      <button
                        type="button"
                        title={t("Undo the last change")}
                        onClick={(e) => {
                          e.stopPropagation();
                          void undoArtifact(row.id);
                        }}
                        className="rounded-lg border-0 bg-transparent p-1.5 text-ink-faint cursor-pointer transition-colors hover:text-ink"
                      >
                        <Undo2 size={14} strokeWidth={1.8} />
                      </button>
                    )}
                    <button
                      type="button"
                      title={t("Rename")}
                      onClick={(e) => {
                        e.stopPropagation();
                        setRenameDraft(row.title);
                        setRenamingId(row.id);
                      }}
                      className="rounded-lg border-0 bg-transparent p-1.5 text-ink-faint cursor-pointer transition-colors hover:text-ink"
                    >
                      <Pencil size={14} strokeWidth={1.8} />
                    </button>
                    <button
                      type="button"
                      title={t("Delete")}
                      onClick={(e) => {
                        e.stopPropagation();
                        setPendingDelete(row);
                      }}
                      className="rounded-lg border-0 bg-transparent p-1.5 text-ink-faint cursor-pointer transition-colors hover:text-[var(--red)]"
                    >
                      <Trash2 size={14} strokeWidth={1.8} />
                    </button>
                  </span>
                </div>
              ))}
            </div>
          )}
        </div>
      </div>

      <ConfirmDialog
        open={!!pendingDelete}
        title={t("Delete this artifact?")}
        message={t("\"{title}\" will be removed from your artifacts. The chat it came from is not affected.", { title: pendingDelete?.title ?? "" })}
        confirmLabel={t("Delete")}
        danger
        onConfirm={performDelete}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}

