import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { MoreHorizontal, Plus, Search as SearchIcon, X } from "lucide-react";
import { t, timeAgo } from "../i18n";

// ──────────────────────────────────────────────────────────────────────────────
// Types — must match db.rs structs exactly. We render fewer fields but the
// data crossing the seam stays identical.
// ──────────────────────────────────────────────────────────────────────────────

interface Memory {
  id: number;
  memory_type: string;
  topic: string;
  content: string;
  canonical_key?: string | null;
  source: string;
  created_at: number;
  updated_at: number;
  support_count?: number;
  last_reinforced_at?: number;
  provenance?: string;
  review_status?: string;
  previous_content?: string | null;
  previous_updated_at?: number | null;
  folder_path?: string | null;
}

interface Props {
  // Accepted for backward-compat with App.tsx call site; unused in the list vault.
  onOpenConversation?: (conversationId: string) => void;
}

// ──────────────────────────────────────────────────────────────────────────────
// Helpers
// ──────────────────────────────────────────────────────────────────────────────

// The memory IS its content. This used to show the topic when there was one, so a
// list of real facts read as "project / detail / profile / academic" — four
// filing-cabinet labels that tell you nothing about yourself, and two of which
// ("detail", "profile") are just our internal type names leaking out. The topic is
// how retrieval indexes a memory; what the user came here to see is what GreenCube
// knows.
function memoryLabel(m: Memory): string {
  const content = m.content.trim().replace(/\s+/g, " ");
  if (content) return content;
  // Nothing to show but the topic — better than an empty row.
  return m.topic.trim() || t("Untitled memory");
}

function matchesSearch(memory: Memory, q: string): boolean {
  if (!q) return true;
  const haystack = `${memory.topic} ${memory.content}`.toLowerCase();
  return haystack.includes(q.toLowerCase());
}

function timeAgoShort(unix: number): string {
  return unix ? timeAgo(unix, true) : "";
}

// ──────────────────────────────────────────────────────────────────────────────
// Main component
// ──────────────────────────────────────────────────────────────────────────────

export default function MemoryVaultTab(_props: Props) {
  const [memories, setMemories] = useState<Memory[]>([]);
  const [search, setSearch] = useState("");
  const [selectedMemoryId, setSelectedMemoryId] = useState<number | null>(null);
  const [editingMemoryId, setEditingMemoryId] = useState<number | null>(null);
  const [editMemoryText, setEditMemoryText] = useState("");
  const [adding, setAdding] = useState(false);
  const [newMemoryText, setNewMemoryText] = useState("");
  const [moreMenuOpen, setMoreMenuOpen] = useState(false);
  const [clearConfirm, setClearConfirm] = useState(false);
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);

  const moreMenuRef = useRef<HTMLDivElement>(null);

  // ── Data ────────────────────────────────────────────────────────────────────

  useEffect(() => {
    fetchAll();
  }, []);

  useEffect(() => {
    let dispose: (() => void) | undefined;
    listen("memory-updated", () => {
      fetchAll();
    })
      .then((fn) => {
        dispose = fn;
      })
      .catch(() => {});
    return () => {
      if (dispose) dispose();
    };
  }, []);

  // Close more menu on outside click.
  useEffect(() => {
    if (!moreMenuOpen) return;
    function onDocClick(e: MouseEvent) {
      if (!moreMenuRef.current) return;
      if (!moreMenuRef.current.contains(e.target as Node)) {
        setMoreMenuOpen(false);
        setClearConfirm(false);
      }
    }
    document.addEventListener("mousedown", onDocClick);
    return () => document.removeEventListener("mousedown", onDocClick);
  }, [moreMenuOpen]);

  function fetchAll() {
    invoke<Memory[]>("list_memories")
      .then(setMemories)
      .catch(() => {});
    // Intentionally not fetching list_memory_folders / list_obsidian_notes /
    // list_conversations — chat side has its own fetches.
  }

  // ── CRUD ────────────────────────────────────────────────────────────────────

  async function handleAddMemory() {
    const text = newMemoryText.trim();
    if (!text) return;
    try {
      await invoke("add_memory", { content: text });
      setNewMemoryText("");
      setAdding(false);
      fetchAll();
    } catch (err) {
      console.error("add_memory failed:", err);
    }
  }

  async function handleSaveEdit() {
    if (editingMemoryId === null) return;
    const text = editMemoryText.trim();
    if (!text) return;
    try {
      await invoke<Memory>("update_memory", {
        id: editingMemoryId,
        content: text,
      });
      setEditingMemoryId(null);
      setEditMemoryText("");
      fetchAll();
    } catch (err) {
      console.error("update_memory failed:", err);
    }
  }

  async function handleDelete(id: number) {
    try {
      await invoke("delete_memory", { id });
      if (selectedMemoryId === id) setSelectedMemoryId(null);
      setEditingMemoryId(null);
      setConfirmDeleteId(null);
      fetchAll();
    } catch (err) {
      console.error("delete_memory failed:", err);
    }
  }

  async function handleClearAll() {
    try {
      await invoke("clear_memories");
      setMemories([]);
      setSelectedMemoryId(null);
      setEditingMemoryId(null);
      setClearConfirm(false);
      setMoreMenuOpen(false);
    } catch (err) {
      console.error("clear_memories failed:", err);
    }
  }

  // ── Derived ─────────────────────────────────────────────────────────────────

  const visibleMemories = useMemo(() => {
    const filtered = memories.filter((m) => matchesSearch(m, search));
    // Newest first.
    filtered.sort((a, b) => (b.updated_at ?? 0) - (a.updated_at ?? 0));
    return filtered;
  }, [memories, search]);

  const isEmpty = memories.length === 0;
  const noMatches = !isEmpty && visibleMemories.length === 0;

  // ── Render ──────────────────────────────────────────────────────────────────

  return (
    <div className="relative flex h-full min-h-0 flex-col bg-cream text-ink">
      {/* Top bar — search + ⋯ menu ─────────────────────────────────────────── */}
      <div className="shrink-0 px-6 pt-4 pb-3">
        <div className="mx-auto flex max-w-[680px] items-center gap-3">
          {/* Search */}
          <div
            className="flex flex-1 items-center gap-2 rounded-full bg-[var(--surface-card)] px-3 py-1.5"
            style={{
              border: "1px solid var(--hairline)",
              boxShadow: "0 1px 2px rgba(0,0,0,0.03)",
            }}
          >
            <SearchIcon size={12} className="text-ink-soft" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder={t("Search memories")}
              className="flex-1 bg-transparent text-[12px] text-ink outline-none placeholder:text-ink-soft"
            />
            {search && (
              <button
                type="button"
                onClick={() => setSearch("")}
                aria-label={t("Clear search")}
                className="flex h-4 w-4 items-center justify-center rounded-full text-ink-soft hover:text-ink"
              >
                <X size={10} />
              </button>
            )}
          </div>

          {/* More menu — a quiet mark, not a second control competing with the
              search field. It used to carry the same card fill, border and shadow
              as the field beside it, which made a menu you rarely touch look as
              important as the thing you always touch. */}
          <div ref={moreMenuRef} className="relative shrink-0">
            <button
              type="button"
              onClick={() => {
                setMoreMenuOpen((v) => !v);
                setClearConfirm(false);
              }}
              aria-label={t("Memory options")}
              title={t("Memory options")}
              className={`flex h-7 w-7 items-center justify-center rounded-full border-0 bg-transparent transition-colors ${
                moreMenuOpen
                  ? "bg-[var(--surface-sunken)] text-ink"
                  : "text-ink-faint hover:text-ink"
              }`}
            >
              <MoreHorizontal size={15} />
            </button>
            {moreMenuOpen && (
              <div
                className="absolute right-0 top-full mt-2 w-[220px] rounded-2xl bg-[var(--surface-card)] py-1 z-30"
                style={{
                  border: "1px solid var(--hairline)",
                  boxShadow: "0 8px 24px rgba(0,0,0,0.10)",
                }}
              >
                {!clearConfirm ? (
                  <button
                    type="button"
                    onClick={() => setClearConfirm(true)}
                    className="w-full px-3 py-2 text-left text-[12px] text-ink hover:bg-[var(--chip-warm)]"
                    disabled={isEmpty}
                  >
                    {t("Forget everything")}
                  </button>
                ) : (
                  <div className="px-3 py-2">
                    <div className="mb-2 text-[11px] leading-relaxed text-ink-soft">
                      {t("This permanently deletes everything GreenCube remembers about you. Cannot be undone.")}
                    </div>
                    <div className="flex gap-1.5">
                      <button
                        type="button"
                        onClick={handleClearAll}
                        className="flex-1 rounded-lg px-2 py-1.5 text-[11px] text-white"
                        style={{ backgroundColor: "#B33A3A" }}
                      >
                        {t("Forget all")}
                      </button>
                      <button
                        type="button"
                        onClick={() => setClearConfirm(false)}
                        className="flex-1 rounded-lg px-2 py-1.5 text-[11px] text-ink-soft hover:text-ink"
                        style={{ border: "1px solid var(--hairline)" }}
                      >
                        {t("Cancel")}
                      </button>
                    </div>
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>

      {/* List body ─────────────────────────────────────────────────────────── */}
      <div className="flex-1 min-h-0 overflow-y-auto no-scrollbar">
        <div className="mx-auto max-w-[680px] px-6 pb-24">
          {isEmpty && <EmptyState />}
          {noMatches && (
            <div className="flex items-center justify-center py-20 text-[13px] text-ink-soft">
              {t("No matches for “{search}”.", { search })}
            </div>
          )}
          {!isEmpty &&
            !noMatches &&
            visibleMemories.map((memory) => {
              const expanded = selectedMemoryId === memory.id;
              const editing = editingMemoryId === memory.id;
              const confirming = confirmDeleteId === memory.id;
              return (
                <MemoryRow
                  key={memory.id}
                  memory={memory}
                  expanded={expanded}
                  editing={editing}
                  editText={editMemoryText}
                  confirming={confirming}
                  onToggle={() => {
                    if (expanded) {
                      setSelectedMemoryId(null);
                      setEditingMemoryId(null);
                      setConfirmDeleteId(null);
                    } else {
                      setSelectedMemoryId(memory.id);
                      setEditingMemoryId(null);
                      setConfirmDeleteId(null);
                    }
                  }}
                  onStartEdit={() => {
                    setEditingMemoryId(memory.id);
                    setEditMemoryText(memory.content);
                    setConfirmDeleteId(null);
                  }}
                  onEditChange={setEditMemoryText}
                  onSaveEdit={handleSaveEdit}
                  onCancelEdit={() => setEditingMemoryId(null)}
                  onAskDelete={() => setConfirmDeleteId(memory.id)}
                  onConfirmDelete={() => handleDelete(memory.id)}
                  onCancelDelete={() => setConfirmDeleteId(null)}
                />
              );
            })}
        </div>
      </div>

      {/* Floating + button ─────────────────────────────────────────────────── */}
      <button
        type="button"
        onClick={() => {
          setAdding(true);
          setNewMemoryText("");
        }}
        aria-label={t("Add memory")}
        className="absolute bottom-6 right-6 z-10 flex h-12 w-12 items-center justify-center rounded-full text-white transition-all duration-base ease-spring hover:brightness-110"
        style={{
          backgroundColor: "#1F1B16",
          boxShadow:
            "inset 0 1px 0 rgba(255,255,255,0.12), 0 1px 2px rgba(0,0,0,0.10), 0 6px 18px rgba(0,0,0,0.12)",
        }}
      >
        <Plus size={20} strokeWidth={2.5} />
      </button>

      {/* Add-memory overlay ────────────────────────────────────────────────── */}
      {adding && (
        <AddComposer
          text={newMemoryText}
          onChange={setNewMemoryText}
          onSave={handleAddMemory}
          onCancel={() => {
            setAdding(false);
            setNewMemoryText("");
          }}
        />
      )}
    </div>
  );
}

// ──────────────────────────────────────────────────────────────────────────────
// Subcomponents
// ──────────────────────────────────────────────────────────────────────────────

function EmptyState() {
  return (
    <div className="flex h-full min-h-[420px] items-center justify-center p-8">
      <div className="max-w-[440px] text-center">
        <div
          className="mb-3 text-ink"
          style={{
            fontFamily: "var(--serif)",
            fontWeight: 500,
            fontSize: "28px",
            letterSpacing: "-0.01em",
            lineHeight: 1.15,
          }}
        >
          {t("Tell GreenCube what to remember about you.")}
        </div>
        <div className="text-[14px] leading-relaxed text-ink-soft">
          {t("Your name, what you are studying, how you like answers written — anything worth not repeating. It never works these out on its own, so nothing is here until you add it.")}
        </div>
      </div>
    </div>
  );
}

function MemoryRow({
  memory,
  expanded,
  editing,
  editText,
  confirming,
  onToggle,
  onStartEdit,
  onEditChange,
  onSaveEdit,
  onCancelEdit,
  onAskDelete,
  onConfirmDelete,
  onCancelDelete,
}: {
  memory: Memory;
  expanded: boolean;
  editing: boolean;
  editText: string;
  confirming: boolean;
  onToggle: () => void;
  onStartEdit: () => void;
  onEditChange: (v: string) => void;
  onSaveEdit: () => void;
  onCancelEdit: () => void;
  onAskDelete: () => void;
  onConfirmDelete: () => void;
  onCancelDelete: () => void;
}) {
  return (
    <div
      className="group"
      style={{ borderBottom: "1px solid var(--hairline)" }}
    >
      <button
        type="button"
        onClick={onToggle}
        className="flex w-full items-center gap-3 py-3 text-left transition-colors hover:bg-white/40"
      >
        <span
          aria-hidden
          className="block shrink-0"
          style={{
            width: "8px",
            height: "8px",
            border: "1.25px solid var(--ink-rich)",
            borderRadius: "2px",
            opacity: 0.85,
          }}
        />
        <span
          className={`flex-1 text-[14px] leading-snug text-ink ${
            expanded ? "whitespace-pre-wrap" : "truncate"
          }`}
        >
          {memoryLabel(memory)}
        </span>
        <span className="shrink-0 text-[11px] text-ink-soft">
          {timeAgoShort(memory.updated_at)}
        </span>
      </button>

      {expanded && (
        <div className="pl-[20px] pr-1 pb-4">
          {/* The full text is already shown in the row above (it stops truncating
              when open), so opening a memory just reveals the actions — Edit swaps
              in the textarea, nothing is duplicated. */}
          {editing && (
            <textarea
              value={editText}
              onChange={(e) => onEditChange(e.target.value)}
              autoFocus
              rows={4}
              className="w-full resize-none rounded-2xl bg-[var(--surface-card)] px-4 py-3 text-[14px] leading-relaxed text-ink outline-none placeholder:text-ink-soft"
              style={{
                border: "1px solid var(--hairline)",
                boxShadow: "0 1px 2px rgba(0,0,0,0.03)",
              }}
              placeholder={t("What should GreenCube remember?")}
            />
          )}
          <div className={`flex items-center justify-end gap-2 ${editing ? "mt-3" : "mt-1"}`}>
            {!editing && !confirming && (
              <>
                <button
                  type="button"
                  onClick={onAskDelete}
                  className="rounded-full px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:text-[#B33A3A]"
                >
                  {t("Delete")}
                </button>
                <button
                  type="button"
                  onClick={onStartEdit}
                  className="rounded-full px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:text-ink"
                  style={{ border: "1px solid var(--hairline)" }}
                >
                  {t("Edit")}
                </button>
              </>
            )}
            {!editing && confirming && (
              <>
                <span className="mr-auto text-[11px] leading-snug text-ink-soft">
                  {t("GreenCube forgets this for good. Cannot be undone.")}
                </span>
                <button
                  type="button"
                  onClick={onCancelDelete}
                  className="rounded-full px-3 py-1.5 text-[12px] text-ink-soft hover:text-ink"
                  style={{ border: "1px solid var(--hairline)" }}
                >
                  {t("Cancel")}
                </button>
                <button
                  type="button"
                  onClick={onConfirmDelete}
                  className="rounded-full px-3 py-1.5 text-[12px] text-white"
                  style={{ backgroundColor: "#B33A3A" }}
                >
                  {t("Confirm delete")}
                </button>
              </>
            )}
            {editing && (
              <>
                <button
                  type="button"
                  onClick={onCancelEdit}
                  className="rounded-full px-3 py-1.5 text-[12px] text-ink-soft hover:text-ink"
                  style={{ border: "1px solid var(--hairline)" }}
                >
                  {t("Cancel")}
                </button>
                <button
                  type="button"
                  onClick={onSaveEdit}
                  disabled={!editText.trim()}
                  className="rounded-full px-3 py-1.5 text-[12px] text-white transition-opacity disabled:opacity-50"
                  style={{ backgroundColor: "#1F1B16" }}
                >
                  {t("Save")}
                </button>
              </>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

function AddComposer({
  text,
  onChange,
  onSave,
  onCancel,
}: {
  text: string;
  onChange: (v: string) => void;
  onSave: () => void;
  onCancel: () => void;
}) {
  return (
    <div
      // FIXED, not absolute: absolute resolved against the vault's own relative
      // root, and the vault is nested under MemoryScreen's header — so the scrim
      // dimmed everything except the title strip above it, and the screen looked
      // half dark. A modal covers the window, not its corner of it.
      className="fixed inset-0 z-50 flex items-center justify-center px-6"
      style={{ backgroundColor: "rgba(31,27,22,0.18)" }}
      onClick={onCancel}
    >
      <div
        className="w-full max-w-[520px] rounded-3xl bg-[var(--surface-card)] p-5"
        style={{
          border: "1px solid var(--hairline)",
          boxShadow:
            "0 2px 4px rgba(0,0,0,0.06), 0 12px 36px rgba(0,0,0,0.14)",
        }}
        onClick={(e) => e.stopPropagation()}
      >
        <div className="mb-3 text-[11px] uppercase tracking-[0.14em] text-ink-soft">
          {t("New memory")}
        </div>
        <textarea
          value={text}
          onChange={(e) => onChange(e.target.value)}
          autoFocus
          rows={5}
          placeholder={t("What should GreenCube remember?")}
          className="w-full resize-none bg-transparent text-[15px] leading-relaxed text-ink outline-none placeholder:text-ink-soft"
        />
        <div className="mt-4 flex justify-end gap-2">
          <button
            type="button"
            onClick={onCancel}
            className="rounded-full px-3 py-1.5 text-[12px] text-ink-soft hover:text-ink"
            style={{ border: "1px solid var(--hairline)" }}
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            onClick={onSave}
            disabled={!text.trim()}
            className="rounded-full px-3 py-1.5 text-[12px] text-white transition-opacity disabled:opacity-50"
            style={{ backgroundColor: "#1F1B16" }}
          >
            {t("Save")}
          </button>
        </div>
      </div>
    </div>
  );
}
