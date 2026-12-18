import { useEffect, type ReactNode } from "react";
import { ArrowLeft, FileText, Mail, MessageCircle, MessageSquare, PenLine, Send } from "lucide-react";
import type { AutomationCategory, AutomationOutput } from "../../workbench/types";
import { brandMark } from "../ConnectApps";
import type { AutomationCategoryDef } from "./AutomationCategories";
import { t } from "../../i18n";

// Ten ready-made tasks per category instead of one starter line — so picking
// "Gmail" gets you a real menu to choose from, not a blank box with a hint.
// Ten, not thirty: enough to cover the real ways people use each integration
// without padding the list with filler that makes "just pick one" slower,
// not faster. Every category still ends with "Write your own" so nothing is
// locked to the menu.

export interface AutomationTaskTemplate {
  id: string;
  name: string;
  prompt: string;
}

export const TASKS_BY_CATEGORY: Partial<Record<AutomationCategory, AutomationTaskTemplate[]>> = {
  gmail: [
    { id: "gmail-summarize-new", name: "Summarize new email", prompt: "Check Gmail for unread email received since the previous run, then summarize it and tell me the key points." },
    { id: "gmail-daily-digest", name: "Daily inbox digest", prompt: "Each morning, summarize all unread emails from the last 24 hours into one digest." },
    { id: "gmail-draft-replies", name: "Draft replies to important emails", prompt: "Check Gmail for important unread messages and include a suggested reply for each in the result. Do not send anything." },
    { id: "gmail-flag-urgent", name: "Flag urgent emails", prompt: "Check my inbox for anything urgent or time-sensitive and clearly identify it in the result." },
    { id: "gmail-unsubscribe", name: "Unsubscribe cleanup", prompt: "Look through my inbox for newsletters and promotional emails I could unsubscribe from, and list them." },
    { id: "gmail-follow-up", name: "Follow-up reminders", prompt: "Check my sent emails for anything I haven't gotten a reply to in 3+ days and remind me to follow up." },
    { id: "gmail-meeting-requests", name: "Meeting request assistant", prompt: "Check for unread emails asking to schedule a meeting, compare them with my calendar, and suggest available times." },
    { id: "gmail-receipts", name: "Receipt & invoice tracker", prompt: "Find recent emails with receipts or invoices and summarize what I've spent." },
    { id: "gmail-vip", name: "VIP sender alert", prompt: "Check for unread email from [name or email address] received since the previous run and report any match." },
    { id: "gmail-weekly-cleanup", name: "Weekly inbox cleanup", prompt: "Once a week, review my inbox and suggest emails I can archive or delete." },
  ],
  calendar: [
    { id: "cal-daily-agenda", name: "Daily agenda", prompt: "Each morning, send me a summary of today's calendar events." },
    { id: "cal-tomorrow-prep", name: "Tomorrow's prep", prompt: "Each evening, tell me what's on my calendar for tomorrow so I can prepare." },
    { id: "cal-conflicts", name: "Meeting conflict check", prompt: "Check my calendar for overlapping or back-to-back meetings and warn me." },
    { id: "cal-free-time", name: "Free time finder", prompt: "Look at my calendar this week and tell me the best times I have free." },
    { id: "cal-weekly-overview", name: "Weekly overview", prompt: "Every Monday, summarize my week ahead from my calendar." },
    { id: "cal-meeting-reminder", name: "Reminder before meetings", prompt: "Check whether a meeting starts in the next 15 minutes and, if so, remind me what it's about and who's attending." },
    { id: "cal-birthdays", name: "Birthday & anniversary check", prompt: "Check my calendar for birthdays or anniversaries coming up this week." },
    { id: "cal-travel-time", name: "Travel time heads-up", prompt: "If I have an event in a different location today, remind me to leave in time." },
    { id: "cal-no-agenda", name: "No-agenda meeting flag", prompt: "Check upcoming meetings for ones with no agenda or description and flag them." },
    { id: "cal-monthly-review", name: "Monthly review", prompt: "At the start of each month, summarize how my time was spent last month based on my calendar." },
  ],
  github: [
    { id: "gh-activity-summary", name: "New activity summary", prompt: "Check my GitHub repos for new commits, issues, or pull requests and summarize what changed." },
    { id: "gh-pr-review", name: "Open PR review reminder", prompt: "List pull requests waiting on my review." },
    { id: "gh-stale-issues", name: "Stale issue cleanup", prompt: "Find issues that haven't been touched in 30+ days and list them." },
    { id: "gh-failed-builds", name: "Failed build alert", prompt: "Check if any recent CI builds failed and tell me which ones." },
    { id: "gh-weekly-digest", name: "Weekly repo digest", prompt: "Every week, summarize all activity across my repos." },
    { id: "gh-stars-forks", name: "New star/fork tracker", prompt: "Let me know if any of my repos got new stars or forks." },
    { id: "gh-release-notes", name: "Release notes drafter", prompt: "Look at recent merged pull requests and draft release notes." },
    { id: "gh-contributor-activity", name: "Contributor activity", prompt: "Summarize what contributors have been working on this week." },
    { id: "gh-security-alerts", name: "Security alert check", prompt: "Check for any open Dependabot or security alerts on my repos." },
    { id: "gh-issue-triage", name: "Issue triage helper", prompt: "Look at new issues and suggest labels or priority for each." },
  ],
  notion: [
    { id: "notion-weekly-review", name: "Weekly page review", prompt: "Look through Notion pages I edited this week and summarize what's changed." },
    { id: "notion-stale-pages", name: "Stale page finder", prompt: "Find Notion pages I haven't touched in over a month and list them." },
    { id: "notion-todo-roundup", name: "To-do roundup", prompt: "Search my Notion workspace for open to-do items and compile them into one list." },
    { id: "notion-meeting-notes", name: "Meeting notes cleanup", prompt: "Look at my latest meeting notes page and summarize action items." },
    { id: "notion-journal-prompt", name: "Daily journal prompt", prompt: "Each evening, write a short journal entry prompt in the result based on what I worked on today." },
    { id: "notion-project-status", name: "Project status digest", prompt: "Summarize the current status of my active projects from Notion." },
    { id: "notion-duplicates", name: "Duplicate content finder", prompt: "Look for Notion pages that seem to duplicate each other and flag them." },
    { id: "notion-new-page-organizer", name: "New page organizer", prompt: "Check pages I created recently that aren't filed under a parent page yet." },
    { id: "notion-reading-list", name: "Reading list tracker", prompt: "Summarize what's on my reading list page and suggest what to read next." },
    { id: "notion-weekly-planning", name: "Weekly planning", prompt: "Every Sunday, help me plan the week ahead based on my Notion tasks." },
  ],
  dropbox: [
    { id: "dbx-new-file-summary", name: "New file summary", prompt: "Check Dropbox for files added since the previous run and summarize what they are." },
    { id: "dbx-large-files", name: "Large file finder", prompt: "Find unusually large files taking up space in Dropbox." },
    { id: "dbx-duplicates", name: "Duplicate file check", prompt: "Look for files that appear to be duplicates in Dropbox." },
    { id: "dbx-shared-activity", name: "Shared folder activity", prompt: "Summarize recent activity in my shared Dropbox folders." },
    { id: "dbx-old-cleanup", name: "Old file cleanup suggestions", prompt: "Find files I haven't opened in 6+ months and suggest what to archive." },
    { id: "dbx-organizer", name: "Document organizer", prompt: "Look at recently added Dropbox files and suggest which folder they belong in." },
    { id: "dbx-backup-check", name: "Weekly backup check", prompt: "Confirm my important Dropbox folders have been recently updated." },
    { id: "dbx-photo-sorter", name: "Photo/video sorter", prompt: "Find photos or videos in Dropbox that could be organized into folders by date." },
    { id: "dbx-storage-report", name: "Storage usage report", prompt: "Summarize how much Dropbox storage I'm using and what's taking the most space." },
    { id: "dbx-share-alert", name: "New shared file alert", prompt: "Check for files or folders shared with me since the previous run and report any new ones." },
  ],
  web: [
    { id: "web-news-briefing", name: "Daily news briefing", prompt: "Check for the latest news on [topic] and send me a short summary." },
    { id: "web-price-tracker", name: "Price tracker", prompt: "Check the price of [product] and let me know if it drops." },
    { id: "web-competitor-watch", name: "Competitor watch", prompt: "Check [website or company] for any updates or announcements." },
    { id: "web-weather", name: "Weather check", prompt: "Each morning, check the weather for [location] and let me know what to expect." },
    { id: "web-deep-dive", name: "Topic deep-dive digest", prompt: "Research the latest on [topic] and summarize the key developments." },
    { id: "web-stock-crypto", name: "Stock/crypto check", prompt: "Check the price of [stock or crypto] and summarize recent movement." },
    { id: "web-event-finder", name: "Event finder", prompt: "Look for upcoming [type of event] happening near [location]." },
    { id: "web-release-tracker", name: "New release tracker", prompt: "Check if there's a new release or version of [software or product]." },
    { id: "web-job-watch", name: "Job posting watch", prompt: "Check for new job postings matching [role] at [company or site]." },
    { id: "web-trending", name: "Trending topics", prompt: "Check what's trending in [industry or topic] today and summarize it." },
  ],
  files: [
    { id: "files-downloads-cleanup", name: "Downloads cleanup", prompt: "Look through my Downloads folder and suggest what can be deleted or organized." },
    { id: "files-summarizer", name: "Document summarizer", prompt: "Summarize the documents in [folder]." },
    { id: "files-duplicates", name: "Duplicate finder", prompt: "Find duplicate files in [folder]." },
    { id: "files-large-report", name: "Large file report", prompt: "Find the largest files taking up space in [folder]." },
    { id: "files-recent-changes", name: "Recent changes digest", prompt: "Summarize what files changed recently in [folder]." },
    { id: "files-photo-organizer", name: "Photo organizer", prompt: "Look at photos in [folder] and suggest how to organize them." },
    { id: "files-archive-suggestions", name: "Old file archive suggestions", prompt: "Find files I haven't opened in a long time and suggest archiving them." },
    { id: "files-naming-cleanup", name: "Naming cleanup", prompt: "Look at file names in [folder] and suggest a consistent naming pattern." },
    { id: "files-project-audit", name: "Project folder audit", prompt: "Check [folder] for a project and summarize what's there and what might be missing." },
    { id: "files-backup-reminder", name: "Backup reminder", prompt: "Check if [folder] has been backed up recently." },
  ],
  messaging: [
    { id: "msg-daily-checkin", name: "Daily check-in", prompt: "Every day, send me a short check-in message." },
    { id: "msg-morning-motivation", name: "Morning motivation", prompt: "Each morning, send me a short motivational message to start the day." },
    { id: "msg-todo-reminder", name: "Daily to-do reminder", prompt: "Each morning, remind me of my top priorities for today." },
    { id: "msg-evening-wind-down", name: "Evening wind-down", prompt: "Each evening, send me a short reflection prompt on how the day went." },
    { id: "msg-weekly-summary", name: "Weekly summary", prompt: "Every week, send me a short summary of what I got done." },
    { id: "msg-habit-reminder", name: "Habit reminder", prompt: "Remind me to [habit] at a set time each day." },
    { id: "msg-break-reminder", name: "Water/break reminder", prompt: "Every few hours, remind me to take a break or drink water." },
    { id: "msg-fact-of-day", name: "Fact of the day", prompt: "Each day, send me an interesting fact or piece of trivia." },
    { id: "msg-quote-of-day", name: "Quote of the day", prompt: "Each morning, send me an inspiring quote." },
    { id: "msg-custom-reminder", name: "Custom reminder", prompt: "Send me a message reminding me about [thing] at [time]." },
  ],
};

// The second picker — where the result goes. Applies after the task is
// chosen, regardless of category, so "pick and go" covers both ends: what to
// do, and what happens with the answer.
export interface AutomationOutputOption {
  id: AutomationOutput;
  label: string;
  hint: string;
}

export const OUTPUT_OPTIONS: AutomationOutputOption[] = [
  { id: "chat", label: "Just show me here", hint: "Keep the result in GreenCube chat" },
  { id: "email", label: "Email me", hint: "Send to your connected Gmail or Outlook inbox" },
  { id: "telegram", label: "Telegram message", hint: "Send through a private Telegram agent" },
  { id: "whatsapp", label: "WhatsApp message", hint: "Send to your linked Message yourself chat" },
  { id: "notion", label: "Save to Notion", hint: "Create a page in your connected workspace" },
  { id: "file", label: "Save to a file", hint: "Write a new file in Documents/GreenCube Automations" },
];

export function OutputLogo({ id, size = 20 }: { id: string; size?: number }) {
  switch (id) {
    case "email":
      return <Mail size={size} className="shrink-0 text-[#C9A961]" />;
    case "telegram":
      return <Send size={size} className="shrink-0 text-[#2AABEE]" />;
    case "whatsapp":
      return <MessageCircle size={size} className="shrink-0 text-[#25D366]" />;
    case "notion":
      return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("notion")}</span>;
    case "file":
      return <FileText size={size} className="shrink-0 text-ink-faint" />;
    case "chat":
    default:
      return <MessageSquare size={size} className="shrink-0 text-ink-faint" />;
  }
}

export function assembleAutomationPrompt(taskPrompt: string): string {
  return taskPrompt.trim();
}

// ---------------------------------------------------------------------------
// Step 2 — pick a task within the chosen category (or write one from scratch).
// ---------------------------------------------------------------------------

function WizardModalShell({
  title,
  description,
  onBack,
  onClose,
  children,
}: {
  title: string;
  description: string;
  onBack: () => void;
  onClose: () => void;
  children: ReactNode;
}) {
  // Callers only ever mount this when open, so the effect's own lifecycle
  // (not an `open` prop) is the right lifetime for the listener.
  useEffect(() => {
    const handleKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") onClose();
    };
    window.addEventListener("keydown", handleKey);
    return () => window.removeEventListener("keydown", handleKey);
  }, [onClose]);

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
        aria-label={title}
        className="animate-wb-panel flex max-h-[88vh] w-full max-w-[640px] flex-col overflow-hidden rounded-[24px] border border-[var(--border)] bg-[var(--surface-card)] shadow-xl"
      >
        <div className="flex items-start gap-3 border-b border-[var(--divider)] px-6 py-5">
          <button
            type="button"
            onClick={onBack}
            aria-label={t("Back")}
            className="mt-0.5 flex h-[28px] w-[28px] shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 bg-transparent text-ink-faint hover:bg-[var(--surface-sunken)] hover:text-ink"
          >
            <ArrowLeft size={15} />
          </button>
          <div className="min-w-0 flex-1">
            <h2 className="text-[22px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}>{title}</h2>
            <p className="mt-1 text-[13px] leading-5 text-ink-soft">{description}</p>
          </div>
        </div>
        <div className="no-scrollbar overflow-y-auto px-6 py-5">{children}</div>
      </div>
    </div>
  );
}

export function TaskPickerModal({
  open,
  category,
  onBack,
  onClose,
  onSelect,
  onWriteOwn,
}: {
  open: boolean;
  category: AutomationCategoryDef | null;
  onBack: () => void;
  onClose: () => void;
  onSelect: (task: AutomationTaskTemplate) => void;
  onWriteOwn: () => void;
}) {
  if (!open || !category) return null;
  const tasks = TASKS_BY_CATEGORY[category.id] ?? [];
  return (
    <WizardModalShell
      title={`Pick a ${category.label} task`}
      description={t("A starting point — the exact wording is yours to change on the next screen.")}
      onBack={onBack}
      onClose={onClose}
    >
      <div className="grid grid-cols-1 gap-2.5 min-[520px]:grid-cols-2">
        {tasks.map((task) => (
          <button
            key={task.id}
            type="button"
            onClick={() => onSelect(task)}
            className="cursor-pointer rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-3.5 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--border-selected)] hover:shadow-md"
          >
            <div className="text-[12.5px] font-semibold text-ink">{task.name}</div>
            <div className="mt-1 line-clamp-2 text-[11px] leading-snug text-ink-faint">{task.prompt}</div>
          </button>
        ))}
        <button
          type="button"
          onClick={onWriteOwn}
          className="flex cursor-pointer flex-col items-start justify-center gap-1.5 rounded-2xl border border-dashed border-[var(--border-strong)] bg-transparent p-3.5 text-left transition-all duration-base ease-spring hover:border-[var(--accent)] hover:bg-[var(--accent-tint)]"
        >
          <PenLine size={15} className="text-ink-faint" />
          <div className="text-[12.5px] font-semibold text-ink">{t("Write your own")}</div>
          <div className="text-[11px] leading-snug text-ink-faint">{t("Describe exactly what you want instead")}</div>
        </button>
      </div>
    </WizardModalShell>
  );
}

// ---------------------------------------------------------------------------
// Step 3 — pick where the result goes.
// ---------------------------------------------------------------------------

export function OutputPickerModal({
  open,
  onBack,
  onClose,
  onSelect,
}: {
  open: boolean;
  onBack: () => void;
  onClose: () => void;
  onSelect: (output: AutomationOutputOption) => void;
}) {
  if (!open) return null;
  return (
    <WizardModalShell
      title={t("Where should the result go?")}
      description={t("Pick how you want to hear back — you can change this any time by editing the automation.")}
      onBack={onBack}
      onClose={onClose}
    >
      <div className="grid grid-cols-1 gap-2.5 min-[520px]:grid-cols-2">
        {OUTPUT_OPTIONS.map((output) => (
          <button
            key={output.id}
            type="button"
            onClick={() => onSelect(output)}
            className="flex cursor-pointer items-center gap-3 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-3.5 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--border-selected)] hover:shadow-md"
          >
            <div className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)]">
              <OutputLogo id={output.id} size={17} />
            </div>
            <div className="min-w-0">
              <div className="text-[12.5px] font-semibold text-ink">{output.label}</div>
              <div className="mt-0.5 text-[10.5px] leading-snug text-ink-faint">{output.hint}</div>
            </div>
          </button>
        ))}
      </div>
    </WizardModalShell>
  );
}
