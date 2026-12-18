import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Search, Trash2, X } from "lucide-react";
import { getConversationDisplayLabel } from "../lib/conversationLabel";
import ConfirmDialog from "./ConfirmDialog";
import { t, tr, msg, timeAgo, currentLanguage } from "../i18n";
import EmptyState from "./messages/EmptyState";

interface ConversationSummary {
  id: string;
  title: string;
  updated_at: number;
  snippet: string;
}

type TimeFilter = "all" | "today" | "week" | "month";

const FILTERS: { id: TimeFilter; label: string }[] = [
  { id: "all", label: msg("All") },
  { id: "today", label: msg("Today") },
  { id: "week", label: msg("Last 7 days") },
  { id: "month", label: msg("Last 30 days") },
];

// Full-screen chat browser — the claude.ai "Chats" page: a serif title, a
// search field, a time filter, and clean dated rows. Opened from the sidebar.
export default function ChatsScreen({
  onClose,
  onNewChat,
  onSelectConversation,
}: {
  onClose: () => void;
  onNewChat: () => void;
  onSelectConversation: (id: string) => void;
}) {
  const [conversations, setConversations] = useState<ConversationSummary[]>([]);
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ConversationSummary[] | null>(null);
  const [filter, setFilter] = useState<TimeFilter>("all");
  const [filterOpen, setFilterOpen] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<{ id: string; label: string } | null>(null);

  useEffect(() => {
    invoke<ConversationSummary[]>("list_conversations")
      .then(setConversations)
      .catch(() => {});
  }, []);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);

  // Debounced full-text search across titles + messages.
  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setResults(null);
      return;
    }
    const t = setTimeout(() => {
      invoke<ConversationSummary[]>("search_conversations", { query: trimmed })
        .then(setResults)
        .catch(() => setResults([]));
    }, 180);
    return () => clearTimeout(t);
  }, [query]);

  const cutoff = useMemo(() => {
    const now = Date.now() / 1000;
    if (filter === "today") return now - 24 * 3600;
    if (filter === "week") return now - 7 * 24 * 3600;
    if (filter === "month") return now - 30 * 24 * 3600;
    return 0;
  }, [filter]);

  const visible = useMemo(() => {
    const base = results ?? conversations;
    return cutoff > 0 ? base.filter((c) => c.updated_at >= cutoff) : base;
  }, [results, conversations, cutoff]);

  async function performDelete() {
    if (!pendingDelete) return;
    const id = pendingDelete.id;
    setPendingDelete(null);
    try {
      await invoke("delete_conversation", { id });
      setConversations((list) => list.filter((c) => c.id !== id));
      setResults((list) => (list ? list.filter((c) => c.id !== id) : list));
    } catch {
      /* leave the row; a retry will work */
    }
  }

  return (
    <div className="fixed inset-0 z-50 flex flex-col bg-cream">
      <div className="mx-auto flex h-full w-full max-w-[860px] flex-col px-8 py-8">
        {/* Header */}
        <div className="flex items-center justify-between gap-4">
          <h1
            className="text-[32px] text-ink"
            style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
          >
            {t("Chats")}
          </h1>
          <div className="flex items-center gap-2">
            <div className="relative">
              <button
                type="button"
                onClick={() => setFilterOpen((v) => !v)}
                className="flex items-center gap-1.5 rounded-xl border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-2 text-[13px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
              >
                {tr("Filter by {kind}", {
                  kind: <span className="font-medium text-ink">{t(FILTERS.find((f) => f.id === filter)!.label)}</span>,
                })}
                <svg width="12" height="12" viewBox="0 0 24 24" fill="none" className="mt-0.5">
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
            <button
              type="button"
              onClick={() => {
                onNewChat();
                onClose();
              }}
              className="rounded-xl border-0 bg-[var(--accent)] px-4 py-2 text-[13px] font-medium text-[var(--accent-contrast)] transition-[filter] hover:brightness-105 active:brightness-95"
            >
              {t("New chat")}
            </button>
            <button
              type="button"
              onClick={onClose}
              aria-label={t("Close")}
              title={t("Close (esc)")}
              className="ml-1 flex h-7 w-7 items-center justify-center rounded-full border-0 bg-transparent text-ink-faint transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
            >
              <X size={15} strokeWidth={2} />
            </button>
          </div>
        </div>

        {/* Search */}
        <div className="mt-5 flex items-center gap-2.5 rounded-2xl border border-[rgba(126,138,90,0.34)] bg-[var(--surface-card)] px-4 py-3 transition-colors focus-within:border-[var(--accent)]">
          <Search size={17} strokeWidth={2} className="shrink-0 text-ink-faint" />
          <input
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("Search chats…")}
            aria-label={t("Search chats")}
            className="w-full flex-1 border-0 bg-transparent text-[15px] text-ink outline-none placeholder:text-ink-faint"
          />
        </div>

        {/* List */}
        <div className="no-scrollbar mt-3 flex-1 overflow-y-auto">
          {visible.length === 0 ? (
            query.trim() ? (
              <EmptyState title={t("No results")} body={t("Try fewer words, or another spelling.")} />
            ) : (
              <EmptyState title={t("No chats yet")} body={t("Ask anything, or try one of the cards on the home screen.")} />
            )
          ) : (
            visible.map((c) => {
              const label = getConversationDisplayLabel(c.title, c.snippet);
              return (
                <div
                  key={c.id}
                  onClick={() => {
                    onSelectConversation(c.id);
                    onClose();
                  }}
                  className="group flex cursor-pointer items-center gap-4 border-b border-[var(--divider)] py-4 transition-colors last:border-0 hover:bg-[var(--surface-sunken)]"
                >
                  <span className="min-w-0 flex-1 truncate text-[15px] text-ink">{label}</span>
                  <span className="shrink-0 text-[12.5px] tabular-nums text-ink-faint">
                    {formatRelativeTime(c.updated_at)}
                  </span>
                  <button
                    type="button"
                    onClick={(e) => {
                      e.stopPropagation();
                      setPendingDelete({ id: c.id, label });
                    }}
                    aria-label={`Delete ${label}`}
                    className="flex shrink-0 items-center border-0 bg-transparent text-ink-faint opacity-0 transition-all duration-fast hover:text-[var(--danger)] group-hover:opacity-100"
                  >
                    <Trash2 size={15} strokeWidth={1.8} />
                  </button>
                </div>
              );
            })
          )}
        </div>
      </div>

      <ConfirmDialog
        open={pendingDelete !== null}
        title={t("Delete chat")}
        message={
          pendingDelete
            ? t("\"{title}\" will be permanently deleted. This cannot be undone.", { title: pendingDelete.label })
            : ""
        }
        confirmLabel={t("Delete")}
        danger
        onConfirm={performDelete}
        onCancel={() => setPendingDelete(null)}
      />
    </div>
  );
}

// "4 hours ago", "3 days ago" (in the person's language), then a calendar
// date like "Jun 29".
function formatRelativeTime(unixSeconds: number): string {
  const diff = Date.now() / 1000 - unixSeconds;
  if (diff < 7 * 86400) return timeAgo(unixSeconds);
  const date = new Date(unixSeconds * 1000);
  const now = new Date();
  const opts: Intl.DateTimeFormatOptions =
    date.getFullYear() === now.getFullYear()
      ? { month: "short", day: "numeric" }
      : { month: "short", day: "numeric", year: "numeric" };
  return date.toLocaleDateString(currentLanguage(), opts);
}
