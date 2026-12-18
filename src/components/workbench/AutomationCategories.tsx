import { useEffect } from "react";
import { Calendar, FolderOpen, Globe, MessageCircle, Wand2 } from "lucide-react";
import type { AutomationCategory } from "../../workbench/types";
import { brandMark } from "../ConnectApps";
import { stagger } from "./WorkbenchUi";
import { t } from "../../i18n";

// The "what do you want to automate" picker — a gallery of real logos instead
// of one blank textarea. Purely a starting point: picking a tile just tags
// the automation with a category (for the logo shown everywhere after) and
// drops a matching starter sentence into the prompt field, which stays fully
// editable. It doesn't wire up a different execution path per category —
// GreenCube's existing Gmail/Calendar/GitHub/Notion/Dropbox tool access
// already does the work; this just points the user at what's possible.

export interface AutomationCategoryDef {
  id: AutomationCategory;
  label: string;
  hint: string;
  starterName: string;
  starterPrompt: string;
}

export const AUTOMATION_CATEGORIES: AutomationCategoryDef[] = [
  {
    id: "gmail",
    label: "Gmail",
    hint: "Summarize or reply to new email",
    starterName: "Summarize new email",
    starterPrompt: "When a new email arrives in Gmail, summarize it and send me the key points.",
  },
  {
    id: "calendar",
    label: "Google Calendar",
    hint: "Daily agenda & reminders",
    starterName: "Daily calendar summary",
    starterPrompt: "Each morning, look at today's calendar events and send me a short summary of what's coming up.",
  },
  {
    id: "github",
    label: "GitHub",
    hint: "Track repo & issue activity",
    starterName: "Summarize GitHub activity",
    starterPrompt: "Check my GitHub repos for new activity and summarize what changed.",
  },
  {
    id: "notion",
    label: "Notion",
    hint: "Review pages & notes",
    starterName: "Review Notion pages",
    starterPrompt: "Look through my recently edited Notion pages and note anything that needs attention.",
  },
  {
    id: "dropbox",
    label: "Dropbox",
    hint: "Track file changes",
    starterName: "Summarize Dropbox changes",
    starterPrompt: "Check Dropbox for files that changed recently and summarize what was added or updated.",
  },
  {
    id: "web",
    label: "Web",
    hint: "Watch for news or updates",
    starterName: "Watch the web",
    starterPrompt: "Check for the latest news on [topic] and send me a short summary.",
  },
  {
    id: "files",
    label: "Local files",
    hint: "Organize or summarize documents",
    starterName: "Summarize local files",
    starterPrompt: "Look through the files in [folder] and summarize what's new or needs attention.",
  },
  {
    id: "messaging",
    label: "Message me",
    hint: "A recurring note by Telegram/WhatsApp",
    starterName: "Daily check-in message",
    starterPrompt: "Every day, send me a short message with a reminder or update.",
  },
  {
    id: "custom",
    label: "Custom",
    hint: "Describe exactly what you want",
    starterName: "",
    starterPrompt: "",
  },
];

export function categoryDef(id: AutomationCategory): AutomationCategoryDef {
  return AUTOMATION_CATEGORIES.find((category) => category.id === id) ?? AUTOMATION_CATEGORIES[AUTOMATION_CATEGORIES.length - 1];
}

// One real logo per category — the same brand marks ConnectApps uses for
// Gmail/GitHub/Notion/Dropbox (via the shared Google/GitHub/Notion/Dropbox
// SVGs), plus a matching lucide glyph for the categories with no single brand.
export function CategoryLogo({ category, size = 20 }: { category: AutomationCategory; size?: number }) {
  switch (category) {
    case "gmail":
      return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("google-workspace")}</span>;
    case "github":
      return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("github")}</span>;
    case "notion":
      return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("notion")}</span>;
    case "dropbox":
      return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("dropbox")}</span>;
    case "calendar":
      return <Calendar size={size} className="shrink-0 text-[#4285F4]" />;
    case "web":
      return <Globe size={size} className="shrink-0 text-[#3B82C4]" />;
    case "files":
      return <FolderOpen size={size} className="shrink-0 text-[#B8860B]" />;
    case "messaging":
      return <MessageCircle size={size} className="shrink-0 text-[#25D366]" />;
    case "custom":
    default:
      return <Wand2 size={size} className="shrink-0 text-ink-faint" />;
  }
}

export function CategoryTile({
  category,
  onClick,
  index = 0,
}: {
  category: AutomationCategoryDef;
  onClick: () => void;
  index?: number;
}) {
  return (
    <button
      type="button"
      onClick={onClick}
      style={stagger(index)}
      className="animate-wb-item group flex cursor-pointer flex-col items-start gap-2.5 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-4 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--border-selected)] hover:shadow-md active:translate-y-0"
    >
      <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-[var(--surface-sunken)] transition-transform duration-base ease-spring group-hover:scale-105">
        <CategoryLogo category={category.id} size={20} />
      </div>
      <div>
        <div className="text-[13px] font-semibold text-ink">{category.label}</div>
        <div className="mt-0.5 text-[11px] leading-snug text-ink-faint">{category.hint}</div>
      </div>
    </button>
  );
}

export function CategoryPickerModal({
  open,
  onClose,
  onSelect,
}: {
  open: boolean;
  onClose: () => void;
  onSelect: (category: AutomationCategoryDef) => void;
}) {
  useEffect(() => {
    if (!open) return;
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [open, onClose]);

  if (!open) return null;
  return (
    <div
      className="animate-wb-scrim fixed inset-0 z-[80] flex items-center justify-center bg-[rgba(24,23,21,0.38)] p-6 backdrop-blur-[2px]"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <div
        role="dialog"
        aria-modal="true"
        aria-label={t("What do you want to automate?")}
        className="animate-wb-panel flex max-h-[88vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[24px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xl"
      >
        <div className="border-b border-[var(--divider)] px-6 py-5">
          <h2 className="text-[22px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{t("What do you want to automate?")}</h2>
          <p className="mt-1 text-[13px] leading-5 text-ink-soft">{t("Pick a starting point — you can change everything after.")}</p>
        </div>
        <div className="no-scrollbar grid grid-cols-2 gap-3 overflow-y-auto px-6 py-5 min-[560px]:grid-cols-3">
          {AUTOMATION_CATEGORIES.map((category, index) => (
            <CategoryTile key={category.id} category={category} index={index} onClick={() => onSelect(category)} />
          ))}
        </div>
      </div>
    </div>
  );
}
