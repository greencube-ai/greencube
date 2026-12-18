import { useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  ChevronLeft,
  ChevronRight,
  Plus,
  Trash2,
  Settings,
  Search,
  MessageSquare,
  Code2,
  Workflow,
  Image as ImageIcon,
} from "lucide-react";
import { getConversationDisplayLabel } from "../lib/conversationLabel";
import { RELEASE_FEATURES } from "../releaseScope";
import type { Section } from "../lib/sections";
import ConfirmDialog from "./ConfirmDialog";
import CodingFolderList from "./code/CodingFolderList";
import { openCodingFolder } from "../lib/codingFolders";
import { t } from "../i18n";

// Memory: the Sparkles mark, but built from its three parts (the big star and the
// two little twinkles) so on hover it slowly DISMANTLES and reassembles — the
// star folds inward while the twinkles drift off, then it all comes back. See the
// .spk-* keyframes (1.4s, ease-in-out — deliberately slow and calm).
function SparkleIcon({ size = 18, strokeWidth = 2 }: { size?: number; strokeWidth?: number }) {
  return (
    <svg
      width={size}
      height={size}
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path
        className="spk spk-main"
        d="M9.937 15.5A2 2 0 0 0 8.5 14.063l-6.135-1.582a.5.5 0 0 1 0-.962L8.5 9.936A2 2 0 0 0 9.937 8.5l1.582-6.135a.5.5 0 0 1 .962 0L14.063 8.5A2 2 0 0 0 15.5 9.937l6.135 1.581a.5.5 0 0 1 0 .964L15.5 14.063a2 2 0 0 0-1.437 1.437l-1.582 6.135a.5.5 0 0 1-.962 0z"
      />
      <g className="spk spk-a">
        <path d="M20 3v4" />
        <path d="M22 5h-4" />
      </g>
      <g className="spk spk-b">
        <path d="M4 17v2" />
        <path d="M5 18H3" />
      </g>
    </svg>
  );
}

// Artifacts icon drawn as four separate OUTLINED squares (not the single lucide
// path) so each tile can scatter and snap back on hover — see the .gq-* keyframes.
function GridIcon({ size = 18 }: { size?: number }) {
  return (
    <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
      <rect className="gq gq-tl" x="3" y="3" width="7" height="7" rx="1.6" stroke="currentColor" strokeWidth="2" />
      <rect className="gq gq-tr" x="14" y="3" width="7" height="7" rx="1.6" stroke="currentColor" strokeWidth="2" />
      <rect className="gq gq-br" x="14" y="14" width="7" height="7" rx="1.6" stroke="currentColor" strokeWidth="2" />
      <rect className="gq gq-bl" x="3" y="14" width="7" height="7" rx="1.6" stroke="currentColor" strokeWidth="2" />
    </svg>
  );
}


interface ConversationSummary {
  id: string;
  title: string;
  updated_at: number;
  snippet: string;
}

interface Props {
  onNewChat?: () => void;
  activeConversationId: string | null;
  onSelectConversation: (id: string) => void;
  refreshKey: number;
  onOpenSetup?: () => void;
  onOpenChats?: () => void;
  /** The place currently on screen, and how to go somewhere else. */
  activeSection: Section;
  onNavigate: (section: Section) => void;
  /** Code and Automations only exist in builds that ship Pro. */
  proSections?: boolean;
  bgStreamingConvId?: string | null;
}

// claude.ai-style sidebar: flat, borderless, compact text rows on the warm
// panel tint. Icons breathe on hover (scale up) and settle on press (scale
// down). Search opens a centered palette overlay, not the inline list.

type Pastel = "sage" | "jasmine" | "tangerine" | "wisteria";

function pastelStyle(tint: Pastel): CSSProperties {
  return { "--tint": `var(--m-${tint})`, "--tint-deep": `var(--m-${tint}-deep)` } as CSSProperties;
}

function Row({
  onClick,
  icon,
  label,
  accent,
  active,
  trailing,
  anim,
  tint,
}: {
  onClick?: () => void;
  icon: ReactNode;
  label: string;
  accent?: boolean;
  active?: boolean;
  trailing?: ReactNode;
  anim?: "spin" | "scan" | "gear";
  /** The section's pastel (tokens.css --m-*), shown on hover and while open. */
  tint?: Pastel;
}) {
  const tone = accent
    ? "bg-[var(--accent-tint)] font-semibold text-[var(--accent-strong)] hover:bg-[var(--accent-tint-strong)]"
    : tint
      ? "gc-tinted bg-transparent text-ink-soft"
      : active
        ? "bg-[var(--sidebar-active)] font-medium text-ink"
        : "bg-transparent text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink active:bg-[var(--sidebar-active)]";
  return (
    <button
      type="button"
      onClick={onClick}
      data-active={active ? "true" : undefined}
      style={tint ? pastelStyle(tint) : undefined}
      className={`gc-railbtn group flex w-full cursor-pointer items-center gap-2.5 rounded-2xl border-0 px-3 py-2 text-[13px] transition-colors duration-base ${tone}`}
    >
      <span className={`gc-ico w-[20px] shrink-0${anim ? ` gc-ico--${anim}` : ""}`}>{icon}</span>
      <span className="flex-1 truncate text-left">{label}</span>
      {trailing}
    </button>
  );
}

function RailButton({
  id,
  onClick,
  label,
  icon,
  accent,
  anim,
  onHoverChange,
  tint,
}: {
  id?: string;
  onClick?: () => void;
  label: string;
  icon: ReactNode;
  accent?: boolean;
  anim?: "spin" | "scan" | "gear";
  tint?: Pastel;
  // Hovering an action icon means "act on this", not "expand" — so it cancels the
  // rail's expand hint; leaving it (back onto the rail) restores it.
  onHoverChange?: (overRail: boolean) => void;
}) {
  return (
    <button
      id={id}
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onClick?.();
      }}
      onMouseEnter={() => onHoverChange?.(false)}
      onMouseLeave={() => onHoverChange?.(true)}
      title={label}
      aria-label={label}
      style={tint ? pastelStyle(tint) : undefined}
      className={`gc-railbtn flex h-10 w-10 cursor-pointer items-center justify-center rounded-2xl border-0 transition-colors duration-fast ${
        accent
          ? "bg-[var(--accent)] text-[var(--accent-contrast)] shadow-[0_2px_8px_var(--accent-tint-strong)] hover:brightness-105"
          : tint
            ? "gc-tinted bg-transparent text-ink-soft"
            : "bg-transparent text-ink-soft hover:bg-[var(--accent-tint)] hover:text-[var(--accent-strong)]"
      }`}
    >
      <span className={`gc-ico${anim ? ` gc-ico--${anim}` : ""}`}>{icon}</span>
    </button>
  );
}

// The collapsed-rail header: the GreenCube monogram at rest, morphing to an
// expand chevron. `showChevron` is driven by hovering ANYWHERE on the rail (not
// just this button), so the whole rail reads as "click to open" — the logo
// quietly steps aside the moment you reach for the sidebar.
function RailBrandButton({
  onClick,
  showChevron,
}: {
  onClick: () => void;
  showChevron: boolean;
}) {
  return (
    <button
      type="button"
      onClick={(e) => {
        e.stopPropagation();
        onClick();
      }}
      title={t("Expand sidebar")}
      aria-label={t("Expand sidebar")}
      className="relative flex h-10 w-10 cursor-pointer items-center justify-center rounded-2xl border-0 bg-transparent transition-colors duration-fast hover:bg-[var(--accent-tint)]"
    >
      <span
        className={`flex items-center justify-center text-[var(--accent)] transition-opacity duration-fast ${
          showChevron ? "opacity-0" : "opacity-100"
        }`}
      >
        {/* The GreenCube mark — the rounded-square cube. */}
        <svg width="24" height="24" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" strokeWidth="2.2" />
        </svg>
      </span>
      <span
        className={`absolute text-[var(--accent-strong)] transition-all duration-fast ${
          showChevron ? "opacity-100 translate-x-0" : "opacity-0 -translate-x-1"
        }`}
      >
        <ChevronRight size={19} strokeWidth={2.4} />
      </span>
    </button>
  );
}

// Centered search palette — summoned by the search icon. Searches titles and
// message text (search_conversations); empty query shows the recent chats.
function SearchOverlay({
  open,
  onClose,
  conversations,
  onSelect,
}: {
  open: boolean;
  onClose: () => void;
  conversations: ConversationSummary[];
  onSelect: (id: string) => void;
}) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<ConversationSummary[]>([]);

  useEffect(() => {
    if (!open) {
      setQuery("");
      setResults([]);
    }
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  // Debounced full-text search across conversation titles and messages.
  useEffect(() => {
    const trimmed = query.trim();
    if (!trimmed) {
      setResults([]);
      return;
    }
    const timer = setTimeout(() => {
      invoke<ConversationSummary[]>("search_conversations", { query: trimmed })
        .then(setResults)
        .catch((error) => console.error("search_conversations failed:", error));
    }, 200);
    return () => clearTimeout(timer);
  }, [query]);

  if (!open) return null;

  const searching = query.trim().length > 0;
  const visible = searching ? results : conversations.slice(0, 8);

  return (
    <div
      className="fixed inset-0 z-50 flex items-start justify-center bg-[rgba(19,18,16,0.28)] px-6 pt-[16vh]"
      onClick={onClose}
    >
      <div
        className="animate-fade-up w-full max-w-[540px] overflow-hidden rounded-2xl bg-[var(--surface-card)] shadow-[0_2px_8px_rgba(0,0,0,0.06),0_24px_60px_rgba(26,34,29,0.18)]"
        onClick={(e) => e.stopPropagation()}
      >
        <div className="flex items-center gap-2.5 border-b border-[var(--hairline)] px-4 py-3">
          <Search size={15} strokeWidth={1.9} className="shrink-0 text-ink-faint" />
          <input
            autoFocus
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t("Search chats…")}
            aria-label={t("Search conversations")}
            className="w-full flex-1 border-0 bg-transparent text-[15px] text-ink outline-none placeholder:text-ink-faint"
          />
          <button
            type="button"
            onClick={onClose}
            aria-label={t("Close search")}
            title={t("Close (esc)")}
            className="flex h-[24px] w-[24px] shrink-0 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-ink-faint transition-all duration-fast ease-spring hover:scale-110 hover:bg-[var(--chip-warm)] hover:text-ink active:scale-90"
          >
            <svg width="12" height="12" viewBox="0 0 24 24" fill="none">
              <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
            </svg>
          </button>
        </div>
        <div className="no-scrollbar max-h-[320px] overflow-y-auto py-1.5">
          {!searching && visible.length > 0 && (
            <div className="px-4 pb-1 pt-1.5 text-[10px] font-medium uppercase tracking-[0.1em] text-ink-faint">
              {t("Recent")}
            </div>
          )}
          {visible.length === 0 ? (
            <div className="px-4 py-6 text-center text-[13px] text-ink-faint">
              {searching ? t("No matches") : t("No conversations yet")}
            </div>
          ) : (
            visible.map((conversation) => (
              <button
                key={conversation.id}
                type="button"
                onClick={() => {
                  onSelect(conversation.id);
                  onClose();
                }}
                className="block w-full cursor-pointer border-0 bg-transparent px-4 py-2 text-left transition-colors duration-fast hover:bg-[var(--surface-sunken)]"
              >
                <div className="truncate text-[13px] text-ink">
                  {getConversationDisplayLabel(conversation.title, conversation.snippet)}
                </div>
                {conversation.snippet && (
                  <div className="mt-0.5 truncate text-[11px] text-ink-faint">
                    {conversation.snippet}
                  </div>
                )}
              </button>
            ))
          )}
        </div>
      </div>
    </div>
  );
}

export default function Sidebar({
  onNewChat,
  activeConversationId,
  onSelectConversation,
  refreshKey,
  onOpenSetup,
  onOpenChats,
  activeSection,
  onNavigate,
  proSections = false,
  bgStreamingConvId,
}: Props) {
  const [collapsed, setCollapsed] = useState(true);
  // Chat and Code are two sides of one switch. Automations, Artifacts and
  // Memories keep whichever side you were on.
  const [listMode, setListMode] = useState<"chat" | "code">(activeSection === "code" ? "code" : "chat");
  useEffect(() => {
    if (activeSection === "chat" || activeSection === "code") setListMode(activeSection);
  }, [activeSection]);
  const inCode = proSections && listMode === "code";

  function newProject() {
    onNavigate("code");
    openCodingFolder(null);
  }
  const [conversations, setConversations] = useState<ConversationSummary[]>([]);
  // Counts only — each screen loads its own rows. Refreshed with the chat list so
  // newly-built artifacts and newly-saved memories show up without a restart.
  const [artifactCount, setArtifactCount] = useState(0);
  const [memoryCount, setMemoryCount] = useState(0);
  const [deletingConversationId, setDeletingConversationId] = useState<string | null>(null);
  const [pendingDelete, setPendingDelete] = useState<{ id: string; label: string } | null>(null);
  const [searchOpen, setSearchOpen] = useState(false);
  // Rows play their fold-shut exit animation while the delete runs.
  const [removingIds, setRemovingIds] = useState<Set<string>>(new Set());
  // True while the pointer is over the collapsed rail but NOT over an action
  // icon — drives the logo→chevron "click to expand" hint across the whole rail.
  const [railHint, setRailHint] = useState(false);

  useEffect(() => {
    invoke<ConversationSummary[]>("list_conversations")
      .then(setConversations)
      .catch((error) => console.error("list_conversations failed:", error));
    invoke<{ id: number }[]>("list_artifacts", { limit: 200 })
      .then((rows) => setArtifactCount(rows.length))
      .catch((error) => console.error("list_artifacts failed:", error));
    invoke<{ id: number }[]>("list_memories")
      .then((rows) => setMemoryCount(rows.length))
      .catch((error) => console.error("list_memories failed:", error));
  }, [refreshKey]);

  async function performDelete() {
    if (!pendingDelete) return;
    const conversationId = pendingDelete.id;
    setPendingDelete(null);
    setDeletingConversationId(conversationId);
    // Start the fold-shut exit immediately; the backend delete runs alongside it
    // and the row is only dropped from the list once BOTH are finished.
    setRemovingIds((ids) => new Set(ids).add(conversationId));
    const exitAnimation = new Promise((resolve) => setTimeout(resolve, 430));

    try {
      await Promise.all([invoke("delete_conversation", { id: conversationId }), exitAnimation]);
      setConversations((list) =>
        list.filter((conversation) => conversation.id !== conversationId)
      );

      if (activeConversationId === conversationId) {
        onNewChat?.();
      }
    } catch (error) {
      console.error("delete_conversation failed:", error);
    } finally {
      setDeletingConversationId((current) => (current === conversationId ? null : current));
      setRemovingIds((ids) => {
        const next = new Set(ids);
        next.delete(conversationId);
        return next;
      });
    }
  }

  return (
    <aside
      id="app-sidebar"
      className="flex h-full shrink-0 flex-col bg-[var(--sidebar-bg)] transition-all duration-slow ease-spring"
      style={{ width: collapsed ? "60px" : "264px" }}
    >
      {collapsed ? (
        // Clicking anywhere on the rail (not a button) opens the sidebar, and
        // hovering the empty rail shows the expand hint on the logo.
        <nav
          onClick={() => setCollapsed(false)}
          onMouseEnter={() => setRailHint(true)}
          onMouseLeave={() => setRailHint(false)}
          title={t("Expand sidebar")}
          className="flex flex-1 cursor-pointer flex-col items-center gap-1.5 pb-3 pt-3"
        >
          <RailBrandButton onClick={() => setCollapsed(false)} showChevron={railHint} />
          <div className="h-1.5" />
          <RailButton
            id="tour-new-chat"
            onClick={inCode ? newProject : onNewChat}
            label={inCode ? t("New project") : t("New chat")}
            accent
            icon={<Plus size={20} strokeWidth={2.4} />}
            anim="spin"
            onHoverChange={setRailHint}
          />
          <RailButton
            id="tour-search-chats"
            onClick={() => (onOpenChats ? onOpenChats() : setSearchOpen(true))}
            label={t("Search chats")}
            icon={<Search size={18} strokeWidth={2} />}
            anim="scan"
            onHoverChange={setRailHint}
          />
          <div className="h-1.5" />
          <RailButton
            id="rail-chat"
            onClick={() => onNavigate("chat")}
            label={t("Chat")}
            icon={<MessageSquare size={18} strokeWidth={2} />}
            tint="sage"
            onHoverChange={setRailHint}
          />
          {proSections && (
            <RailButton
              id="rail-code"
              onClick={() => onNavigate("code")}
              label={t("Code")}
              icon={<Code2 size={18} strokeWidth={2} />}
              tint="wisteria"
              onHoverChange={setRailHint}
            />
          )}
          {proSections && RELEASE_FEATURES.automations && (
            <RailButton
              id="section-automations"
              onClick={() => onNavigate("automations")}
              label={t("Automations")}
              icon={<Workflow size={18} strokeWidth={2} />}
              onHoverChange={setRailHint}
            />
          )}
          {RELEASE_FEATURES.images && (
            <RailButton
              id="rail-images"
              onClick={() => onNavigate("images")}
              label={t("Images")}
              icon={<ImageIcon size={18} strokeWidth={2} />}
              tint="tangerine"
              onHoverChange={setRailHint}
            />
          )}
          <RailButton
            id="tour-artifacts"
            onClick={() => onNavigate("artifacts")}
            label={t("Artifacts")}
            icon={<GridIcon size={18} />}
            tint="jasmine"
            onHoverChange={setRailHint}
          />
          {RELEASE_FEATURES.memorySection && (
            <RailButton
              id="tour-memory"
              onClick={() => onNavigate("memories")}
              label={t("Memories")}
              icon={<SparkleIcon size={18} />}
              onHoverChange={setRailHint}
            />
          )}

          <div className="flex-1" />

          <RailButton
            id="tour-settings"
            onClick={onOpenSetup}
            label={t("Settings")}
            icon={<Settings size={18} strokeWidth={2} />}
            anim="gear"
            onHoverChange={setRailHint}
          />
        </nav>
      ) : (
        <>
          <div className="flex items-center justify-between pl-4 pr-2.5 pb-3 pt-4">
            <span className="flex items-center gap-2">
              <svg width="20" height="20" viewBox="0 0 24 24" fill="none" className="text-[var(--accent)]" aria-hidden="true">
                <rect x="3.5" y="3.5" width="17" height="17" rx="5" stroke="currentColor" strokeWidth="2.2" />
              </svg>
              <span
                className="text-[var(--logo)]"
                style={{
                  fontFamily: "var(--serif)",
                  fontWeight: "bold",
                  fontSize: "20px",
                  letterSpacing: "-0.01em",
                }}
              >
                GreenCube
              </span>
            </span>
            <RailButton
              onClick={() => setCollapsed(true)}
              label={t("Collapse sidebar")}
              icon={<ChevronLeft size={16} strokeWidth={2} />}
            />
          </div>

          {proSections && (
            <div className="px-2.5 pb-2.5">
              <div role="tablist" aria-label={t("Chat or Code")} className="flex rounded-xl bg-[var(--sidebar-hover)] p-1">
                {(["chat", "code"] as const).map((mode) => {
                  const selected = listMode === mode;
                  return (
                    <button
                      key={mode}
                      id={mode === "chat" ? "section-chat" : "section-code"}
                      type="button"
                      role="tab"
                      aria-selected={selected}
                      onClick={() => onNavigate(mode)}
                      className={`flex flex-1 cursor-pointer items-center justify-center gap-1.5 rounded-lg border-0 py-1.5 text-[13px] transition-colors ${
                        selected
                          ? "bg-[var(--surface-card)] font-medium text-ink shadow-[var(--shadow-xs)]"
                          : "bg-transparent text-ink-soft hover:text-ink"
                      }`}
                    >
                      {mode === "chat" ? <MessageSquare size={14} strokeWidth={1.8} /> : <Code2 size={14} strokeWidth={1.8} />}
                      {mode === "chat" ? t("Chat") : t("Code")}
                    </button>
                  );
                })}
              </div>
            </div>
          )}

          <div className="flex flex-col gap-0.5 px-2.5">
            {inCode ? (
              <Row
                onClick={newProject}
                accent
                icon={<Plus size={16} strokeWidth={2.2} />}
                label={t("New project")}
                anim="spin"
              />
            ) : (
              <>
                <Row
                  onClick={onNewChat}
                  accent
                  icon={<Plus size={16} strokeWidth={2.2} />}
                  label={t("New chat")}
                  anim="spin"
                />
                <Row
                  onClick={() => (onOpenChats ? onOpenChats() : setSearchOpen(true))}
                  icon={<Search size={15} strokeWidth={1.8} />}
                  label={t("Search chats")}
                  anim="scan"
                />
              </>
            )}
          </div>

          <div className="flex flex-col gap-0.5 px-2.5 pt-3">
            {!proSections && (
              <Row
                onClick={() => onNavigate("chat")}
                active={activeSection === "chat"}
                icon={<MessageSquare size={15} strokeWidth={1.8} />}
                label={t("Chat")}
                tint="sage"
              />
            )}
            {proSections && RELEASE_FEATURES.automations && (
              <Row
                onClick={() => onNavigate("automations")}
                active={activeSection === "automations"}
                icon={<Workflow size={15} strokeWidth={1.8} />}
                label={t("Automations")}
              />
            )}
            {RELEASE_FEATURES.images && (
              <Row
                onClick={() => onNavigate("images")}
                active={activeSection === "images"}
                icon={<ImageIcon size={15} strokeWidth={1.8} />}
                label={t("Images")}
                tint="tangerine"
              />
            )}
            <Row
              onClick={() => onNavigate("artifacts")}
              active={activeSection === "artifacts"}
              icon={<GridIcon size={15} />}
              label={t("Artifacts")}
              tint="jasmine"
              trailing={
                artifactCount > 0 ? (
                  <span className="shrink-0 text-[11px] tabular-nums text-ink-faint">
                    {artifactCount}
                  </span>
                ) : undefined
              }
            />
            {RELEASE_FEATURES.memorySection && (
              <Row
                onClick={() => onNavigate("memories")}
                active={activeSection === "memories"}
                icon={<SparkleIcon size={15} strokeWidth={1.8} />}
                label={t("Memories")}
                trailing={
                  memoryCount > 0 ? (
                    <span className="shrink-0 text-[11px] tabular-nums text-ink-faint">
                      {memoryCount}
                    </span>
                  ) : undefined
                }
              />
            )}
          </div>

          {inCode ? (
            <CodingFolderList onOpenProject={() => onNavigate("code")} />
          ) : (
          <>
          {conversations.length > 0 && (
            <div className="px-4 pb-1 pt-5 text-[11px] font-medium text-ink-faint">
              {t("Recents")}
            </div>
          )}

          <nav className="no-scrollbar flex-1 overflow-y-auto px-2.5">
            {conversations.length === 0 ? (
              <div className="px-3 py-2 text-[12px] text-ink-faint">
                {t("No conversations yet")}
              </div>
            ) : (
              conversations.map((conversation) => {
                const active = activeConversationId === conversation.id;
                const displayLabel = getConversationDisplayLabel(
                  conversation.title,
                  conversation.snippet,
                );

                return (
                  <div
                    key={conversation.id}
                    onClick={() => onSelectConversation(conversation.id)}
                    className={`group mb-0.5 flex cursor-pointer items-center gap-2 rounded-xl py-2 pl-3 pr-2 text-[13px] transition-colors duration-base ${
                      removingIds.has(conversation.id) ? "animate-row-out" : ""
                    } ${
                      active
                        ? "bg-[var(--accent-tint)] font-medium text-[var(--accent-strong)]"
                        : "text-ink-soft hover:bg-[var(--sidebar-hover)] hover:text-ink"
                    }`}
                    title={conversation.title}
                  >
                    <span className="flex-1 truncate">{displayLabel}</span>
                    {bgStreamingConvId === conversation.id && (
                      <span
                        className="h-1.5 w-1.5 shrink-0 rounded-full bg-ink/40"
                        style={{ animation: "pulse 1.2s ease-in-out infinite" }}
                        title={t("Generating response...")}
                      />
                    )}
                    <button
                      type="button"
                      onClick={(event) => {
                        event.stopPropagation();
                        setPendingDelete({ id: conversation.id, label: displayLabel });
                      }}
                      aria-label={t("Delete conversation {name}", { name: displayLabel })}
                      disabled={deletingConversationId === conversation.id}
                      className="flex shrink-0 cursor-pointer items-center border-0 bg-transparent leading-none text-ink-faint opacity-0 transition-all duration-fast ease-spring hover:scale-110 hover:text-[var(--danger)] group-hover:opacity-100 active:scale-90 disabled:opacity-40"
                    >
                      {/* No spinning wheel: the row is already folding shut, which
                          IS the feedback, and the disabled dim carries the rest. */}
                      <Trash2 size={13} strokeWidth={1.8} />
                    </button>
                  </div>
                );
              })
            )}
          </nav>
          </>
          )}

          <div className="mt-auto px-2.5 pb-3 pt-2">
            <Row
              onClick={onOpenSetup}
              icon={<Settings size={15} strokeWidth={1.8} />}
              label={t("Settings")}
              anim="gear"
            />
          </div>
        </>
      )}

      <SearchOverlay
        open={searchOpen}
        onClose={() => setSearchOpen(false)}
        conversations={conversations}
        onSelect={(id) => onSelectConversation(id)}
      />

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
    </aside>
  );
}
