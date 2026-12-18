export type WorkbenchView = "overview" | "agents" | "automations" | "code";
export type AgentChannel = "telegram" | "whatsapp";
export type AgentAccessMode = "owner" | "everyone";
export type AgentMode = "messaging" | "coding" | "automation";

// Only meaningful when channel is "whatsapp" — WhatsApp has no bot-token
// equivalent to Telegram's, so there are two structurally different ways to
// connect: "qr" links this PC as a secondary device on a personal number
// (like WhatsApp Web — works fully today, no server needed) or "business"
// configures Meta's official Cloud API (send works today; receiving needs a
// public webhook relay the person hosts themselves, since GreenCube doesn't
// run one). See whatsapp.rs and commands.rs's WhatsApp Business section.
export type WhatsAppMethod = "qr" | "business";

// Read-only access to the owner's connected apps — never send/create/delete,
// so it's safe to run with no human confirmation step (there's no chat UI to
// show one from inside a background Telegram loop). Deliberately excludes
// computer-use and any write/send action for that reason. Owner-only agents
// only: see the accessMode gate in AgentsView and the backend enforcement in
// channel_agents.rs.
export type AgentTool =
  | "gmail"
  | "calendar"
  | "outlook_calendar"
  | "apple_calendar"
  | "apple_mail"
  | "apple_contacts"
  | "apple_reminders"
  | "github"
  | "notion"
  | "dropbox"
  | "memory";

// Write actions — qualitatively different from the read-only tools above:
// the agent can actually send an email or create a calendar event, not just
// look one up. Always owner-only, and always confirmed back through the
// chat itself before anything real happens (there's no UI to show a
// confirmation dialog from a background Telegram loop). "calendar_create"
// targets whichever calendar is connected (Google, Outlook, or iCloud).
export type AgentAction =
  | "gmail_send"
  | "calendar_create"
  | "reminder_create"
  | "github_issue_create"
  | "notion_page_create"
  | "dropbox_upload";

// Purely cosmetic, unlike tools/actions above — never gated by accessMode.
// "expressive" narrates progress ("Reading…", "Thinking…") into the chat
// message while the agent works, then edits in a final reply written with
// more emoji; "standard" is a single plain-text reply.
export type AgentReplyStyle = "standard" | "expressive";

export interface WorkbenchAgent {
  id: string;
  name: string;
  description: string;
  instructions: string;
  mode: AgentMode;
  model: "automatic" | "fast" | "capable" | "coding";
  tools: AgentTool[];
  actions: AgentAction[];
  replyStyle: AgentReplyStyle;
  channel: AgentChannel;
  whatsappMethod: WhatsAppMethod;
  accessMode: AgentAccessMode;
  connectedAccount: string;
  workspacePath?: string;
  // Enables fail-closed automatic verification in the isolated runner. This
  // never authorizes project commands to execute directly on the host.
  allowProjectCommands: boolean;
  enabled: boolean;
  createdAt: number;
  updatedAt: number;
  lastRunAt: number | null;
  runCount: number;
}

export type AutomationTrigger = "manual" | "once" | "daily" | "weekly" | "interval";
export type AutomationOutput =
  | "chat"
  | "email"
  | "telegram"
  | "whatsapp"
  | "notion"
  | "file";

// What kind of thing the automation touches — purely a UI classifier (which
// logo to show, which starter template to offer) so "new automation" starts
// from a picker instead of a blank box. Doesn't change how it runs.
export type AutomationCategory =
  | "gmail"
  | "calendar"
  | "github"
  | "notion"
  | "dropbox"
  | "web"
  | "files"
  | "messaging"
  | "custom";

export interface WorkbenchAutomation {
  id: string;
  name: string;
  description: string;
  category: AutomationCategory;
  agentId: string | null;
  output: AutomationOutput;
  deliveryAgentId: string | null;
  prompt: string;
  trigger: AutomationTrigger;
  schedule: string;
  enabled: boolean;
  createdAt: number;
  updatedAt: number;
  lastRunAt: number | null;
  /** Latest scheduled occurrence either started or explicitly skipped. */
  scheduleCursorAt: number | null;
  runCount: number;
}

export interface WorkbenchRun {
  id: string;
  kind: "agent" | "automation";
  sourceId: string;
  sourceName: string;
  status: "queued" | "running" | "completed" | "failed" | "cancelled" | "needs_attention";
  summary: string;
  error: string | null;
  cause: "manual" | "scheduled" | "catch-up";
  scheduledFor: number | null;
  createdAt: number;
  startedAt: number | null;
  completedAt: number | null;
  conversationId: string | null;
}

export interface WorkbenchRunOutcome {
  status: "completed" | "failed" | "cancelled" | "needs_attention";
  error?: string;
  result?: string;
  conversationId: string | null;
}

// The Code workspace no longer keeps files in the app's own storage — a
// project is a real folder on disk (see code_project.rs), and this is just
// the frontend's live view of one file in it, fetched on demand rather than
// persisted here. Only the FOLDER itself (and which file was open) needs to
// survive a reload.
export interface WorkbenchCodeFile {
  name: string;
  language: string;
}

export interface WorkbenchState {
  version: 1;
  agents: WorkbenchAgent[];
  automations: WorkbenchAutomation[];
  runs: WorkbenchRun[];
  codeProjectFolder: string | null;
  codeActiveFileName: string | null;
  codeRecentFolders: string[];
}

export interface AgentDraft {
  name: string;
  description: string;
  instructions: string;
  mode: AgentMode;
  model: WorkbenchAgent["model"];
  tools: AgentTool[];
  actions: AgentAction[];
  replyStyle: AgentReplyStyle;
  channel: AgentChannel;
  whatsappMethod: WhatsAppMethod;
  accessMode: AgentAccessMode;
  connectedAccount: string;
  workspacePath?: string;
  allowProjectCommands: boolean;
  enabled: boolean;
}

export interface AutomationDraft {
  name: string;
  description: string;
  category: AutomationCategory;
  agentId: string | null;
  output: AutomationOutput;
  deliveryAgentId: string | null;
  prompt: string;
  trigger: AutomationTrigger;
  schedule: string;
  enabled: boolean;
}
