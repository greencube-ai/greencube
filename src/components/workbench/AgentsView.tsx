import { useEffect, useMemo, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  AlertTriangle,
  ArrowLeft,
  ArrowRight,
  Bell,
  Bot,
  CalendarPlus,
  Check,
  CircleHelp,
  Clock3,
  Code2,
  ExternalLink,
  FileText,
  FolderCode,
  GitBranch,
  LockKeyhole,
  Mail,
  MessageCircle,
  MonitorCheck,
  PenLine,
  Pencil,
  Plus,
  Power,
  Send,
  ShieldCheck,
  Sparkles,
  Trash2,
  UploadCloud,
  Users,
} from "lucide-react";
import type { AgentAction, AgentDraft, AgentReplyStyle, AgentTool, WorkbenchAgent } from "../../workbench/types";
import ConfirmDialog from "../ConfirmDialog";
import { CategoryLogo } from "./AutomationCategories";
import { brandMark } from "../ConnectApps";
import CodingAgentConsole from "./CodingAgentConsole";
import {
  WbButton,
  WbEmptyState,
  WbField,
  WbModal,
  WbPage,
  WbStatusDot,
  WbToggle,
  stagger,
  wbInputClass,
} from "./WorkbenchUi";
import { t } from "../../i18n";

// Read-only app access, offered only for owner-only agents (see the lockout
// message where this is rendered) — never send/create/delete, so there's no
// confirmation step needed. Reuses the same brand logos as the Automations
// category picker for a consistent look across the Workbench. Slack isn't offered here:
// its only working connection today is an owner-provisioned bot token, not a
// per-user sign-in, so almost nobody could actually turn it on — showing it
// would be the same "toggle that does nothing for you" problem this system
// was built to avoid.
const AGENT_TOOL_OPTIONS: Array<{ id: AgentTool; label: string; hint: string }> = [
  { id: "gmail", label: "Gmail", hint: "Read recent inbox messages" },
  { id: "calendar", label: "Google Calendar", hint: "Read upcoming events" },
  { id: "outlook_calendar", label: "Outlook Calendar", hint: "Read upcoming events (Microsoft 365)" },
  { id: "apple_calendar", label: "Apple Calendar", hint: "Read upcoming events (iCloud)" },
  { id: "apple_mail", label: "Apple Mail", hint: "Read recent inbox messages (iCloud)" },
  { id: "apple_contacts", label: "Apple Contacts", hint: "Read your iCloud contacts" },
  { id: "apple_reminders", label: "Apple Reminders", hint: "Read your open iCloud reminders" },
  { id: "github", label: "GitHub", hint: "Read your repositories" },
  { id: "notion", label: "Notion", hint: "Read recently edited pages" },
  { id: "dropbox", label: "Dropbox", hint: "Read files in your Dropbox" },
  { id: "memory", label: "GreenCube Memory", hint: "Recall facts GreenCube already knows about you" },
];

// Write actions — a separate, smaller list rendered in its own section below
// the read-only tools (see step 3) since these can actually change something
// in the world, not just look it up.
const AGENT_ACTION_OPTIONS: Array<{ id: AgentAction; label: string; hint: string; icon: typeof Mail }> = [
  { id: "gmail_send", label: "Send Gmail", hint: "Draft and send an email when asked", icon: Mail },
  { id: "calendar_create", label: "Add calendar events", hint: "Create an event on Google, Outlook, or iCloud", icon: CalendarPlus },
  { id: "reminder_create", label: "Add reminders", hint: "Create an iCloud Reminder", icon: Bell },
  { id: "github_issue_create", label: "Create GitHub issues", hint: "Open an issue in a repo when asked", icon: GitBranch },
  { id: "notion_page_create", label: "Create Notion pages", hint: "Add a new page to your workspace", icon: FileText },
  { id: "dropbox_upload", label: "Upload to Dropbox", hint: "Save a text file to your Dropbox", icon: UploadCloud },
];

const AGENT_REPLY_STYLE_OPTIONS: Array<{ id: AgentReplyStyle; label: string; hint: string; icon: typeof MessageCircle }> = [
  { id: "standard", label: "Standard", hint: "One plain-text reply", icon: MessageCircle },
  { id: "expressive", label: "Expressive", hint: "Shows reading/thinking status, more emoji", icon: Sparkles },
];

// Outlook/Apple Calendar and Memory aren't members of AutomationCategory
// (they're agent-only for now), so they can't just be handed to CategoryLogo
// — this covers those cases and defers to CategoryLogo for everything else,
// keeping one shared icon set instead of a second parallel one.
function AgentToolLogo({ tool, size = 17 }: { tool: AgentTool; size?: number }) {
  if (tool === "outlook_calendar") {
    return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("microsoft-365")}</span>;
  }
  if (tool === "apple_calendar" || tool === "apple_mail" || tool === "apple_contacts" || tool === "apple_reminders") {
    return <span style={{ width: size, height: size }} className="inline-flex shrink-0 items-center justify-center">{brandMark("apple")}</span>;
  }
  if (tool === "memory") {
    return <Sparkles size={size} className="shrink-0 text-[var(--accent-ink)]" />;
  }
  return <CategoryLogo category={tool} size={size} />;
}

interface AppleICloudStatus {
  apple_id_configured: boolean;
  app_specific_password_configured: boolean;
  mail_ready: boolean;
  calendar_ready: boolean;
  contacts_ready: boolean;
  reminders_ready: boolean;
  account_email: string | null;
}

interface ChannelStatus {
  agent_id: string;
  channel: string;
  mode: string;
  running: boolean;
  connected: boolean;
  account_label: string;
  access_mode: string;
  owner_claimed: boolean;
  workspace_path: string | null;
  pairing_code: string | null;
  status_message: string;
}

interface WhatsAppStatus {
  linked: boolean;
  connected: boolean;
  jid: string | null;
}

interface WhatsAppBusinessStatus {
  phone_number_id_configured: boolean;
  access_token_configured: boolean;
  display_phone_number: string | null;
  relay_ws_url: string | null;
  signed_in: boolean;
  send_ready: boolean;
  receive_ready: boolean;
  connected_at: number | null;
}

interface ChannelStatusEvent {
  agent_id: string;
  running: boolean;
  message: string;
}

interface TelegramConnectionResult {
  ok: boolean;
  username: string;
  display_name: string;
  message: string;
}

interface CodingSandboxStatus {
  available: boolean;
  provider: string;
  message: string;
}

const EMPTY_AGENT: AgentDraft = {
  name: "",
  description: "",
  instructions: "",
  mode: "messaging",
  model: "automatic",
  tools: [],
  actions: [],
  replyStyle: "standard",
  channel: "telegram",
  whatsappMethod: "qr",
  accessMode: "owner",
  connectedAccount: "",
  workspacePath: undefined,
  allowProjectCommands: false,
  enabled: true,
};

// A dozen precise starting points instead of three vague chips — pick one and
// the name + instructions are ready to go, still fully editable below.
const JOB_TEMPLATES = [
  {
    name: "Customer support helper",
    instructions:
      "Answer common customer questions clearly and politely. If you're unsure, say so and let them know the owner will follow up.",
  },
  {
    name: "Appointment booking assistant",
    instructions:
      "Help people choose an appointment time. Collect their name, preferred day, time, and reason for the appointment. Never confirm a booking until the owner approves it.",
  },
  {
    name: "Lead qualifier",
    instructions:
      "Welcome new leads, ask what they need, their timeline, and their budget range. Keep the conversation natural and give the owner a concise summary.",
  },
  {
    name: "FAQ bot",
    instructions:
      "Answer frequently asked questions about [business or product]. If a question falls outside what you know, say so honestly instead of guessing.",
  },
  {
    name: "Order status assistant",
    instructions:
      "Help people check on their order status. Ask for an order number or relevant details, and let them know you'll confirm the details with the owner.",
  },
  {
    name: "Personal daily assistant",
    instructions:
      "Help me stay organized. Answer questions, note down anything I ask you to remember, and keep your responses short and direct.",
  },
  {
    name: "Study & homework helper",
    instructions:
      "Help with homework and study questions. Explain concepts clearly and guide toward understanding rather than just handing over answers.",
  },
  {
    name: "Language practice partner",
    instructions:
      "Have natural conversations in [language] to help me practice. Gently correct my mistakes and briefly explain why.",
  },
  {
    name: "Community assistant",
    instructions:
      "Answer common questions in a group chat about [community or topic]. Keep the tone friendly and point people to the right resources.",
  },
  {
    name: "Feedback collector",
    instructions:
      "Ask people for feedback about [product or service]. Keep it conversational, and summarize what you hear for the owner.",
  },
  {
    name: "Event RSVP assistant",
    instructions:
      "Help people RSVP to [event]. Confirm their name, whether they're attending, and any plus-one or dietary details.",
  },
  {
    name: "Personal reminder buddy",
    instructions:
      "Chat with me casually, and whenever I ask you to remind me of something, note it down clearly so I don't forget.",
  },
];

const CODING_JOB_TEMPLATES = [
  {
    name: "Full-stack coding agent",
    instructions:
      "Build and maintain complete applications from my Telegram requests. Inspect the existing project first, make coherent multi-file changes, run the available checks, and report exactly what changed.",
  },
  {
    name: "Website builder",
    instructions:
      "Create complete, polished websites from my requests. Work across HTML, CSS, JavaScript, and project configuration, verify the result, and keep every file in your dedicated workspace.",
  },
  {
    name: "Bug-fixing agent",
    instructions:
      "Investigate bugs in the project, find the root cause, implement focused fixes, and run the relevant tests or build before reporting the result.",
  },
  {
    name: "Project maintainer",
    instructions:
      "Maintain the project in your workspace. Implement requested features, refactor carefully, update tests and documentation, and leave the project in a working state.",
  },
];

function draftFromAgent(agent: WorkbenchAgent, overrides: Partial<AgentDraft> = {}): AgentDraft {
  return {
    name: agent.name,
    description: agent.description,
    instructions: agent.instructions,
    mode: agent.mode,
    model: agent.model,
    tools: agent.tools,
    actions: agent.actions,
    replyStyle: agent.replyStyle,
    channel: agent.channel,
    whatsappMethod: agent.whatsappMethod,
    accessMode: agent.accessMode,
    connectedAccount: agent.connectedAccount,
    workspacePath: agent.workspacePath,
    allowProjectCommands: agent.allowProjectCommands,
    enabled: agent.enabled,
    ...overrides,
  };
}

function agentDescription(instructions: string): string {
  const clean = instructions.trim().replace(/\s+/g, " ");
  return clean.length > 110 ? `${clean.slice(0, 107)}…` : clean;
}

function SetupStep({ number, active, complete, label }: { number: number; active: boolean; complete: boolean; label: string }) {
  return (
    <div className={`flex items-center gap-2 text-[11px] ${active ? "font-semibold text-ink" : "text-ink-faint"}`}>
      <span className={`flex h-[20px] w-[20px] items-center justify-center rounded-full text-[10px] ${complete ? "bg-[var(--accent)] text-white" : active ? "bg-[var(--ink-rich)] text-white" : "bg-[var(--surface-sunken)] text-ink-faint"}`}>
        {complete ? <Check size={10} strokeWidth={2.5} /> : number}
      </span>
      <span>{label}</span>
    </div>
  );
}

// Links this PC as a WhatsApp secondary device (QR, like WhatsApp Web) via
// the Rust `whatsapp` module's bundled Baileys bridge. Self-contained so it
// can mount only while step 4 of the wizard is showing this method — its
// own effects (event listeners, initial status fetch) start and stop with
// that visibility instead of running for the wizard's whole lifetime.
function WhatsAppQrPanel({ onStatusChange }: { onStatusChange: (status: WhatsAppStatus) => void }) {
  const [status, setStatus] = useState<WhatsAppStatus | null>(null);
  const [qrDataUrl, setQrDataUrl] = useState<string | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [error, setError] = useState("");

  useEffect(() => {
    let disposed = false;
    invoke<WhatsAppStatus>("get_whatsapp_status").then((next) => {
      if (disposed) return;
      setStatus(next);
      onStatusChange(next);
    }).catch(() => {});
    const unsubs: Array<() => void> = [];
    const remember = (unsubscribe: () => void) => {
      if (disposed) unsubscribe();
      else unsubs.push(unsubscribe);
    };
    listen<string>("whatsapp-qr", (event) => {
      setQrDataUrl(event.payload);
      setConnecting(false);
    }).then(remember).catch(() => {});
    listen<WhatsAppStatus>("whatsapp-status", (event) => {
      setStatus(event.payload);
      onStatusChange(event.payload);
      if (event.payload.connected) {
        setQrDataUrl(null);
        setConnecting(false);
      }
    }).then(remember).catch(() => {});
    return () => {
      disposed = true;
      unsubs.forEach((unsubscribe) => unsubscribe());
    };
  }, [onStatusChange]);

  async function connect() {
    setConnecting(true);
    setError("");
    setQrDataUrl(null);
    try {
      const next = await invoke<WhatsAppStatus>("connect_whatsapp");
      setStatus(next);
      onStatusChange(next);
      if (next.connected) setConnecting(false);
    } catch (cause) {
      setError(String(cause).replace(/^Error:\s*/, ""));
      setConnecting(false);
    }
  }

  async function disconnect() {
    setConnecting(false);
    setQrDataUrl(null);
    setError("");
    try {
      const next = await invoke<WhatsAppStatus>("disconnect_whatsapp");
      setStatus(next);
      onStatusChange(next);
    } catch (cause) {
      setError(String(cause).replace(/^Error:\s*/, ""));
    }
  }

  if (status?.connected) {
    return (
      <div className="flex min-h-[290px] flex-col items-center justify-center text-center">
        <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--success-bg)] text-[var(--success-ink)]"><Check size={22} /></div>
        <h3 className="mt-4 text-[16px] font-semibold text-ink">Connected{status.jid ? ` as ${status.jid.split("@")[0]}` : ""}</h3>
        <p className="mt-2 max-w-[380px] text-[12px] leading-5 text-ink-soft">{t("This PC is linked as a secondary device on that WhatsApp number — your agent replies to whoever messages it.")}</p>
        <WbButton variant="quiet" className="mt-4" onClick={() => void disconnect()}>{t("Disconnect")}</WbButton>
        {error && <p className="mt-3 text-[11px] text-[var(--danger)]">{error}</p>}
      </div>
    );
  }

  return (
    <div className="flex min-h-[290px] flex-col items-center justify-center text-center">
      {qrDataUrl ? (
        <>
          <img src={qrDataUrl} alt={t("WhatsApp QR code")} className="h-[220px] w-[220px] rounded-2xl border border-[var(--border)] bg-white p-2" />
          <p className="mt-3 max-w-[380px] text-[12px] leading-5 text-ink-soft">{t("On your phone: WhatsApp → Settings → Linked devices → Link a device, then scan this code.")}</p>
        </>
      ) : (
        <>
          <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-[#25D366]/12 text-[#188b49]"><MessageCircle size={22} /></div>
          <h3 className="mt-4 text-[16px] font-semibold text-ink">{t("Link your WhatsApp")}</h3>
          <p className="mt-2 max-w-[380px] text-[12px] leading-5 text-ink-soft">
            {status?.linked ? t("Reconnecting to your previously linked number…") : t("Scan a QR code to link this PC as a secondary device, like WhatsApp Web.")}
          </p>
          <WbButton className="mt-4" onClick={() => void connect()} disabled={connecting}>
            {connecting ? <><Clock3 size={13} className="animate-spin" /> {t("Connecting…")}</> : t("Connect WhatsApp")}
          </WbButton>
        </>
      )}
      {error && <p className="mt-3 text-[11px] text-[var(--danger)]">{error}</p>}
      <p className="mt-4 max-w-[380px] text-[10px] leading-4 text-ink-faint">{t("Requires Node.js 20 or newer on this PC. GreenCube checks the helper before reporting a successful connection.")}</p>
    </div>
  );
}

// Configures Meta's official WhatsApp Business Cloud API. Sending works
// once credentials are saved. Incoming webhook/relay consumption is not
// implemented in this desktop build, so Business agents remain saved drafts.
function WhatsAppBusinessPanel() {
  const [status, setStatus] = useState<WhatsAppBusinessStatus | null>(null);
  const [phoneNumberId, setPhoneNumberId] = useState("");
  const [accessToken, setAccessToken] = useState("");
  const [relayUrl, setRelayUrl] = useState("");
  const [testNumber, setTestNumber] = useState("");
  const [saving, setSaving] = useState(false);
  const [testing, setTesting] = useState(false);
  const [error, setError] = useState("");
  const [testResult, setTestResult] = useState("");

  useEffect(() => {
    invoke<WhatsAppBusinessStatus>("get_whatsapp_business_status")
      .then((next) => {
        setStatus(next);
        setRelayUrl(next.relay_ws_url ?? "");
      })
      .catch(() => {});
  }, []);

  async function save() {
    setSaving(true);
    setError("");
    try {
      const next = await invoke<WhatsAppBusinessStatus>("save_whatsapp_business_config", {
        phoneNumberId,
        accessToken,
        displayPhoneNumber: null,
        relayWsUrl: relayUrl || null,
      });
      setStatus(next);
      setAccessToken("");
    } catch (cause) {
      setError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setSaving(false);
    }
  }

  async function sendTest() {
    setTesting(true);
    setError("");
    setTestResult("");
    try {
      await invoke("send_whatsapp_business_test_message", { to: testNumber });
      setTestResult("Sent — check that number's WhatsApp.");
    } catch (cause) {
      setError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setTesting(false);
    }
  }

  return (
    <div>
      <div className="flex items-start gap-4 rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] p-4">
        <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-[#25D366]/12 text-[#188b49]"><MessageCircle size={18} /></div>
        <div className="min-w-0 flex-1">
          <h3 className="text-[14px] font-semibold text-ink">{t("Connect WhatsApp Business")}</h3>
          <p className="mt-1 text-[11px] leading-5 text-ink-soft">
            {t("From Meta's developer dashboard: create an app with the WhatsApp product, then copy the phone number ID and a temporary or permanent access token below.")}
          </p>
        </div>
      </div>

      <div className="mt-4 space-y-2">
        <WbField label={t("Phone number ID")}>
          <input value={phoneNumberId} onChange={(event) => setPhoneNumberId(event.target.value)} placeholder="123456789012345" className={wbInputClass} autoComplete="off" />
        </WbField>
        <WbField label={t("Access token")} hint={status?.access_token_configured ? t("Leave empty to keep the current token") : t("Stored only on this PC")}>
          <input type="password" value={accessToken} onChange={(event) => setAccessToken(event.target.value)} placeholder={status?.access_token_configured ? t("Current token is stored locally") : "EAAG…"} className={wbInputClass} autoComplete="off" />
        </WbField>
        <WbField label={t("Relay URL (advanced)")} hint={t("Saved for future relay support; incoming messages are not connected yet")}>
          <input value={relayUrl} onChange={(event) => setRelayUrl(event.target.value)} placeholder={t("wss://your-relay.example.com")} className={wbInputClass} autoComplete="off" />
        </WbField>
        <div className="flex justify-end">
          <WbButton onClick={() => void save()} disabled={saving || !phoneNumberId.trim() || (!accessToken.trim() && !status?.access_token_configured)}>
            {saving ? <><Clock3 size={13} className="animate-spin" /> {t("Saving…")}</> : t("Save configuration")}
          </WbButton>
        </div>
      </div>

      {status?.send_ready && (
        <div className="mt-4 border-t border-[var(--divider)] pt-4">
          <div className="text-[12px] font-medium text-ink">{t("Send a test message")}</div>
          <div className="mt-2 flex gap-2">
            <input value={testNumber} onChange={(event) => setTestNumber(event.target.value)} placeholder="+1 555 0100" className={wbInputClass} autoComplete="off" />
            <WbButton variant="secondary" onClick={() => void sendTest()} disabled={testing || !testNumber.trim()}>
              {testing ? <><Clock3 size={13} className="animate-spin" /> {t("Sending…")}</> : t("Send test")}
            </WbButton>
          </div>
          {testResult && <p className="mt-2 text-[11px] text-[var(--success-ink)]">{testResult}</p>}
        </div>
      )}

      {error && <p className="mt-3 text-[11px] text-[var(--danger)]">{error}</p>}

      <div className="mt-4 flex items-start gap-2 rounded-xl bg-[var(--info-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--info)]">
        <MonitorCheck size={13} className="mt-0.5 shrink-0" />
        {t("Test sending works after you add Meta credentials. Incoming Business messages and agent replies are not connected in this build yet; a saved relay URL does not enable them.")}
      </div>
    </div>
  );
}

function AgentSetup({
  open,
  agent,
  onClose,
  onSave,
}: {
  open: boolean;
  agent: WorkbenchAgent | null;
  onClose: () => void;
  onSave: (draft: AgentDraft, botToken: string) => Promise<void>;
}) {
  const [step, setStep] = useState(1);
  const [draft, setDraft] = useState<AgentDraft>(EMPTY_AGENT);
  const [botToken, setBotToken] = useState("");
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [appleStatus, setAppleStatus] = useState<AppleICloudStatus | null>(null);
  const [appleId, setAppleId] = useState("");
  const [appleMailEmail, setAppleMailEmail] = useState("");
  const [applePassword, setApplePassword] = useState("");
  const [appleConnecting, setAppleConnecting] = useState(false);
  const [appleError, setAppleError] = useState("");
  const [whatsappStatus, setWhatsappStatus] = useState<WhatsAppStatus | null>(null);
  const [codingSandboxStatus, setCodingSandboxStatus] =
    useState<CodingSandboxStatus | null>(null);
  const [codingSandboxPreparing, setCodingSandboxPreparing] = useState(false);

  useEffect(() => {
    setDraft(agent ? draftFromAgent(agent) : EMPTY_AGENT);
    setStep(agent ? 2 : 1);
    setBotToken("");
    setError("");
    setAppleId("");
    setAppleMailEmail("");
    setApplePassword("");
    setAppleError("");
    setCodingSandboxPreparing(false);
  }, [agent, open]);

  useEffect(() => {
    if (!open) return;
    invoke<AppleICloudStatus>("get_apple_icloud_status").then(setAppleStatus).catch(() => {});
    invoke<WhatsAppStatus>("get_whatsapp_status").then(setWhatsappStatus).catch(() => {
      setWhatsappStatus(null);
    });
    invoke<CodingSandboxStatus>("get_coding_agent_sandbox_status")
      .then(setCodingSandboxStatus)
      .catch(() => setCodingSandboxStatus(null));
  }, [open]);

  async function connectAppleICloud() {
    if (appleConnecting) return;
    setAppleConnecting(true);
    setAppleError("");
    try {
      const status = await invoke<AppleICloudStatus>("connect_apple_icloud_account", {
        appleId,
        appSpecificPassword: applePassword,
        accountEmail: appleMailEmail.trim() || null,
      });
      setAppleStatus(status);
      setApplePassword("");
    } catch (cause) {
      setAppleError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setAppleConnecting(false);
    }
  }

  async function prepareCodingSandbox() {
    if (codingSandboxPreparing) return;
    setCodingSandboxPreparing(true);
    try {
      const status = await invoke<CodingSandboxStatus>(
        "prepare_coding_agent_sandbox",
      );
      setCodingSandboxStatus(status);
    } catch (cause) {
      setCodingSandboxStatus({
        available: false,
        provider: "docker",
        message: String(cause).replace(/^Error:\s*/, ""),
      });
    } finally {
      setCodingSandboxPreparing(false);
    }
  }

  const codingMode = draft.mode === "coding";
  const templates = codingMode ? CODING_JOB_TEMPLATES : JOB_TEMPLATES;
  const selectedAppleTools = draft.tools.filter((tool) =>
    ["apple_calendar", "apple_mail", "apple_contacts", "apple_reminders"].includes(tool),
  );
  const appleToolReady = (tool: AgentTool) => {
    if (!appleStatus) return false;
    switch (tool) {
      case "apple_calendar":
        return appleStatus.calendar_ready;
      case "apple_mail":
        return appleStatus.mail_ready;
      case "apple_contacts":
        return appleStatus.contacts_ready;
      case "apple_reminders":
        return appleStatus.reminders_ready;
      default:
        return true;
    }
  };
  const selectedAppleToolsReady =
    selectedAppleTools.length > 0 && selectedAppleTools.every(appleToolReady);
  const selectedAppleLabels = selectedAppleTools
    .map((tool) => AGENT_TOOL_OPTIONS.find((option) => option.id === tool)?.label)
    .filter((label): label is string => Boolean(label));
  const detailsValid = draft.name.trim().length > 0 && draft.instructions.trim().length > 0;
  const hasStoredTelegramConnection = agent?.channel === "telegram" && Boolean(agent.connectedAccount);
  const tokenRequired = draft.channel === "telegram" && !hasStoredTelegramConnection;
  const whatsappQrReady =
    draft.channel !== "whatsapp" || draft.whatsappMethod !== "qr" || whatsappStatus?.connected === true;
  const canFinish = detailsValid && (!tokenRequired || botToken.trim().length > 0) && whatsappQrReady;

  async function finish() {
    if (!canFinish || saving) return;
    setSaving(true);
    setError("");
    try {
      const normalizedDraft: AgentDraft = draft.mode === "coding"
        ? {
            ...draft,
            channel: "telegram",
            accessMode: "owner",
            model: "coding",
            tools: [],
            actions: [],
            replyStyle: "standard",
          }
        : draft;
      await onSave(
        {
          ...normalizedDraft,
          name: normalizedDraft.name.trim(),
          description: agentDescription(normalizedDraft.instructions),
          enabled: normalizedDraft.channel === "telegram",
        },
        botToken.trim(),
      );
      onClose();
    } catch (cause) {
      setError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setSaving(false);
    }
  }

  return (
    <WbModal
      open={open}
      title={agent ? `Edit ${codingMode ? "coding" : "messaging"} agent` : t("Create an agent")}
      description={t("Choose how it works, define its job, and connect it to Telegram or WhatsApp.")}
      onClose={onClose}
      width="max-w-[650px]"
      footer={
        <div className="flex items-center justify-between gap-2">
          <div>{step > 1 && <WbButton variant="quiet" onClick={() => { setError(""); setStep((current) => current - 1); }}><ArrowLeft size={13} /> {t("Back")}</WbButton>}</div>
          <div className="flex gap-2">
            <WbButton variant="quiet" onClick={onClose}>{t("Cancel")}</WbButton>
            {step < 4 ? (
              <WbButton onClick={() => setStep((current) => current + 1)} disabled={step === 2 && !detailsValid}>{t("Continue")} <ArrowRight size={13} /></WbButton>
            ) : (
              <WbButton onClick={() => void finish()} disabled={!canFinish || saving}>
                {saving ? (
                  <><Clock3 size={13} className="animate-spin" /> {t("Connecting…")}</>
                ) : draft.channel === "telegram" ? (
                  <><Power size={13} /> {t("Connect & turn on")}</>
                ) : draft.channel === "whatsapp" && draft.whatsappMethod === "qr" && !whatsappQrReady ? (
                  t("Connect WhatsApp first")
                ) : draft.channel === "whatsapp" && draft.whatsappMethod === "qr" ? (
                  <><Power size={13} /> {t("Save & turn on")}</>
                ) : (
                  t("Save for later")
                )}
              </WbButton>
            )}
          </div>
        </div>
      }
    >
      <div className="sticky top-0 z-[1] border-b border-[var(--divider)] bg-[var(--surface-card)] px-6 py-3">
        <div className="flex flex-wrap items-center justify-between gap-y-2">
          <SetupStep number={1} label={t("Choose mode")} active={step === 1} complete={step > 1} />
          <div className="h-px w-[32px] bg-[var(--divider)]" />
          <SetupStep number={2} label={t("Give it a job")} active={step === 2} complete={step > 2} />
          <div className="h-px w-[32px] bg-[var(--divider)]" />
          <SetupStep number={3} label={t("Give it access")} active={step === 3} complete={step > 3} />
          <div className="h-px w-[32px] bg-[var(--divider)]" />
          <SetupStep number={4} label={t("Connect")} active={step === 4} complete={false} />
        </div>
      </div>

      <div className="px-6 py-6">
        {step === 1 && (
          <div>
            <h3 className="text-[16px] font-semibold text-ink">{t("How should this agent work?")}</h3>
            <p className="mt-1 text-[12px] text-ink-soft">{t("Choose a conversational helper or a full coding agent with its own project workspace.")}</p>
            <div className="mt-5 grid grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() =>
                  setDraft((current) => ({
                    ...current,
                    mode: "messaging",
                    model: current.mode === "coding" ? "automatic" : current.model,
                    workspacePath: undefined,
                    allowProjectCommands: false,
                  }))
                }
                className={`relative cursor-pointer rounded-[20px] border p-4 text-left transition-all ${!codingMode ? "border-[var(--accent)] bg-[var(--accent-tint)] shadow-sm" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
              >
                {!codingMode && <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--accent)] text-white"><Check size={11} /></span>}
                <span className="flex h-10 w-10 items-center justify-center rounded-2xl bg-[var(--surface-sunken)] text-[var(--accent-ink)]"><MessageCircle size={19} /></span>
                <span className="mt-3 block text-[13px] font-semibold text-ink">{t("Messaging agent")}</span>
                <span className="mt-1 block text-[10.5px] leading-4 text-ink-soft">{t("Answers questions and can use selected connected apps.")}</span>
              </button>
              <button
                type="button"
                onClick={() =>
                  setDraft((current) => ({
                    ...current,
                    mode: "coding",
                    channel: "telegram",
                    accessMode: "owner",
                    model: "coding",
                    tools: [],
                    actions: [],
                    replyStyle: "standard",
                    allowProjectCommands:
                      current.mode === "coding" ? current.allowProjectCommands : false,
                  }))
                }
                className={`relative cursor-pointer rounded-[20px] border p-4 text-left transition-all ${codingMode ? "border-[var(--accent)] bg-[var(--accent-tint)] shadow-sm" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
              >
                {codingMode && <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--accent)] text-white"><Check size={11} /></span>}
                <span className="flex h-10 w-10 items-center justify-center rounded-2xl bg-[var(--accent-tint)] text-[var(--accent-ink)]"><Code2 size={19} /></span>
                <span className="mt-3 block text-[13px] font-semibold text-ink">{t("Coding agent")}</span>
                <span className="mt-1 block text-[10.5px] leading-4 text-ink-soft">{t("Builds and edits complete projects in its own dedicated workspace.")}</span>
              </button>
            </div>

            {codingMode ? (
              <div className="mt-4 flex items-start gap-3 rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] p-4">
                <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl bg-[#2AABEE]/12 text-[#2589bd]"><Send size={17} /></span>
                <div>
                  <div className="text-[12.5px] font-semibold text-ink">{t("Telegram only · private to you")}</div>
                  <p className="mt-1 text-[10.5px] leading-4 text-ink-soft">
                    {t("Coding agents are owner-only and use the coding model. Their project lives in a dedicated local workspace; optional verification runs only inside an isolated container.")}
                  </p>
                </div>
              </div>
            ) : (
              <>
            <h3 className="text-[16px] font-semibold text-ink">{t("Where should people message it?")}</h3>
            <p className="mt-1 text-[12px] text-ink-soft">{t("Start with one channel. You can create another agent later.")}</p>
            <div className="mt-5 grid grid-cols-2 gap-3">
              <button
                type="button"
                onClick={() => setDraft((current) => ({ ...current, channel: "telegram" }))}
                className={`relative cursor-pointer rounded-[20px] border p-5 text-left transition-all ${draft.channel === "telegram" ? "border-[var(--accent)] bg-[var(--accent-tint)] shadow-sm" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
              >
                {draft.channel === "telegram" && <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--accent)] text-white"><Check size={11} /></span>}
                <span className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[#2AABEE]/12 text-[#2589bd]"><Send size={20} /></span>
                <span className="mt-4 block text-[14px] font-semibold text-ink">Telegram</span>
                <span className="mt-1 block text-[11px] leading-4 text-ink-soft">{t("Runs directly from this PC. No server setup.")}</span>
                <span className="mt-3 inline-flex rounded-full bg-[var(--success-bg)] px-2 py-1 text-[10px] font-medium text-[var(--success-ink)]">{t("Ready now")}</span>
              </button>

              <button
                type="button"
                onClick={() => setDraft((current) => ({ ...current, channel: "whatsapp" }))}
                className={`relative cursor-pointer rounded-[20px] border p-5 text-left transition-all ${draft.channel === "whatsapp" ? "border-[var(--accent)] bg-[var(--accent-tint)] shadow-sm" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
              >
                {draft.channel === "whatsapp" && <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--accent)] text-white"><Check size={11} /></span>}
                <span className="flex h-11 w-11 items-center justify-center rounded-2xl bg-[#25D366]/12 text-[#188b49]"><MessageCircle size={21} /></span>
                <span className="mt-4 block text-[14px] font-semibold text-ink">WhatsApp</span>
                <span className="mt-1 block text-[11px] leading-4 text-ink-soft">{t("QR linking needs Node.js 20+; Business mode is send-only for now.")}</span>
                <span className="mt-3 inline-flex rounded-full bg-[var(--info-bg)] px-2 py-1 text-[10px] font-medium text-[var(--info)]">{t("Setup required")}</span>
              </button>
            </div>

            {draft.channel === "whatsapp" && (
              <div className="mt-4">
                <div className="mb-2 text-[12px] font-medium text-ink">{t("How should it connect?")}</div>
                <div className="grid grid-cols-2 gap-2.5">
                  <button
                    type="button"
                    onClick={() => setDraft((current) => ({ ...current, whatsappMethod: "qr" }))}
                    className={`cursor-pointer rounded-2xl border p-3.5 text-left transition-all ${draft.whatsappMethod === "qr" ? "border-[var(--accent)] bg-[var(--accent-tint)]" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
                  >
                    <div className="text-[12.5px] font-semibold text-ink">{t("Scan QR code")}</div>
                    <div className="mt-0.5 text-[10.5px] leading-snug text-ink-faint">{t("Links your personal number like WhatsApp Web. Requires Node.js 20+ and a QR scan.")}</div>
                  </button>
                  <button
                    type="button"
                    onClick={() => setDraft((current) => ({ ...current, whatsappMethod: "business" }))}
                    className={`cursor-pointer rounded-2xl border p-3.5 text-left transition-all ${draft.whatsappMethod === "business" ? "border-[var(--accent)] bg-[var(--accent-tint)]" : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"}`}
                  >
                    <div className="text-[12.5px] font-semibold text-ink">{t("Business API")}</div>
                    <div className="mt-0.5 text-[10.5px] leading-snug text-ink-faint">{t("Official Meta API. Test sending works; incoming-agent replies are not available yet.")}</div>
                  </button>
                </div>
              </div>
            )}
              </>
            )}
          </div>
        )}

        {step === 2 && (
          <div className="space-y-5">
            <div>
              <h3 className="text-[16px] font-semibold text-ink">{codingMode ? t("What should your coding agent build?") : t("What should your agent do?")}</h3>
              <p className="mt-1 text-[12px] text-ink-soft">{codingMode ? t("Give it a durable role. Individual projects and changes are requested later in Telegram.") : t("Pick a starting point below, then adjust the wording to fit.")}</p>
            </div>
            <div className="no-scrollbar grid max-h-[220px] grid-cols-2 gap-2 overflow-y-auto pr-0.5">
              {templates.map((template) => (
                <button
                  key={template.name}
                  type="button"
                  onClick={() => setDraft((current) => ({ ...current, name: template.name, instructions: template.instructions }))}
                  className={`cursor-pointer rounded-xl border p-3 text-left transition-all ${
                    draft.name === template.name && draft.instructions === template.instructions
                      ? "border-[var(--accent)] bg-[var(--accent-tint)]"
                      : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"
                  }`}
                >
                  <div className="text-[12px] font-semibold text-ink">{template.name}</div>
                  <div className="mt-0.5 line-clamp-2 text-[10.5px] leading-snug text-ink-faint">{template.instructions}</div>
                </button>
              ))}
              <button
                type="button"
                onClick={() => setDraft((current) => ({ ...current, name: "", instructions: "" }))}
                className="flex cursor-pointer flex-col items-start justify-center gap-1 rounded-xl border border-dashed border-[var(--border-strong)] bg-transparent p-3 text-left transition-all hover:border-[var(--accent)] hover:bg-[var(--accent-tint)]"
              >
                <PenLine size={13} className="text-ink-faint" />
                <div className="text-[12px] font-semibold text-ink">{t("Write your own")}</div>
                <div className="text-[10.5px] leading-snug text-ink-faint">{t("Start from a blank job description")}</div>
              </button>
            </div>
            <WbField label={t("Agent name")}>
              <input autoFocus value={draft.name} onChange={(event) => setDraft((current) => ({ ...current, name: event.target.value }))} placeholder={t("e.g. Booking helper")} className={wbInputClass} />
            </WbField>
            <WbField label={t("Its job")} hint={t("Required")}>
              <textarea value={draft.instructions} onChange={(event) => setDraft((current) => ({ ...current, instructions: event.target.value }))} placeholder={t("Answer customer questions. If you are not sure, tell them I will follow up…")} rows={7} className={`${wbInputClass} resize-none leading-5`} />
            </WbField>
            {codingMode ? (
              <div className="flex items-start gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] p-3.5">
                <LockKeyhole size={16} className="mt-0.5 shrink-0 text-[var(--accent-ink)]" />
                <span>
                  <span className="block text-[12px] font-medium text-ink">{t("Only you can use this coding agent")}</span>
                  <span className="mt-0.5 block text-[10px] leading-4 text-ink-faint">{t("Pair your Telegram account with the one-time code shown after setup. Other chats are rejected.")}</span>
                </span>
              </div>
            ) : draft.channel === "telegram" && (
              <div>
                <div className="mb-2 text-[12px] font-medium text-ink">{t("Who can use it?")}</div>
                <div className="grid grid-cols-2 gap-2">
                  <button type="button" onClick={() => setDraft((current) => ({ ...current, accessMode: "owner" }))} className={`flex cursor-pointer items-center gap-3 rounded-xl border p-3 text-left ${draft.accessMode === "owner" ? "border-[var(--accent)] bg-[var(--accent-tint)]" : "border-[var(--border)] bg-[var(--surface-warm)]"}`}><LockKeyhole size={16} className="text-[var(--accent-ink)]" /><span><span className="block text-[12px] font-medium text-ink">{t("Only me")}</span><span className="mt-0.5 block text-[10px] text-ink-faint">{t("First Telegram account to connect")}</span></span></button>
                  <button type="button" onClick={() => setDraft((current) => ({ ...current, accessMode: "everyone" }))} className={`flex cursor-pointer items-center gap-3 rounded-xl border p-3 text-left ${draft.accessMode === "everyone" ? "border-[var(--accent)] bg-[var(--accent-tint)]" : "border-[var(--border)] bg-[var(--surface-warm)]"}`}><Users size={16} className="text-[var(--accent-ink)]" /><span><span className="block text-[12px] font-medium text-ink">{t("Anyone with link")}</span><span className="mt-0.5 block text-[10px] text-ink-faint">{t("Useful for customers or a team")}</span></span></button>
                </div>
              </div>
            )}
            {!codingMode && !(draft.channel === "whatsapp" && draft.whatsappMethod === "business") && (
              <div>
                <div className="mb-2 text-[12px] font-medium text-ink">{t("Reply style")}</div>
                <div className="grid grid-cols-2 gap-2">
                {AGENT_REPLY_STYLE_OPTIONS.map((style) => {
                  const Icon = style.icon;
                  const checked = draft.replyStyle === style.id;
                  return (
                    <button
                      key={style.id}
                      type="button"
                      onClick={() => setDraft((current) => ({ ...current, replyStyle: style.id }))}
                      className={`flex cursor-pointer items-center gap-3 rounded-xl border p-3 text-left ${checked ? "border-[var(--accent)] bg-[var(--accent-tint)]" : "border-[var(--border)] bg-[var(--surface-warm)]"}`}
                    >
                      <Icon size={16} className="text-[var(--accent-ink)]" />
                      <span>
                        <span className="block text-[12px] font-medium text-ink">{style.label}</span>
                        <span className="mt-0.5 block text-[10px] text-ink-faint">{style.hint}</span>
                      </span>
                    </button>
                  );
                })}
                </div>
              </div>
            )}
          </div>
        )}

        {step === 3 && codingMode && (
          <div>
            <div className="flex min-h-[220px] flex-col items-center justify-center text-center">
              <div className="flex h-14 w-14 items-center justify-center rounded-2xl bg-[var(--accent-tint)] text-[var(--accent-ink)]"><FolderCode size={24} /></div>
              <h3 className="mt-4 text-[16px] font-semibold text-ink">{t("A focused coding workspace")}</h3>
              <p className="mt-2 max-w-[460px] text-[12px] leading-5 text-ink-soft">
                {t("GreenCube gives this agent a private project folder it can inspect, build, verify, and repair. Open that same folder in Code whenever you want to edit files yourself or work beside the agent.")}
              </p>
              {draft.workspacePath && (
                <div className="mt-4 max-w-full rounded-xl border border-[var(--border)] bg-[var(--surface-sunken)] px-3 py-2 text-left">
                  <div className="text-[10px] font-semibold uppercase tracking-[0.08em] text-ink-faint">{t("Project folder")}</div>
                  <div className="mt-1 truncate font-mono text-[10px] text-ink-soft" title={draft.workspacePath}>{draft.workspacePath}</div>
                </div>
              )}
            </div>
            <div className={`mt-5 rounded-xl border px-3 py-3 transition-colors duration-base ${
              draft.allowProjectCommands
                ? "border-[var(--accent)] bg-[var(--accent-tint)]"
                : "border-[var(--border)] bg-[var(--surface-warm)]"
            }`}>
              <div className="flex items-center gap-3">
                <div className="min-w-0 flex-1 text-left">
                  <div className="text-[12px] font-semibold text-ink">
                    {t("Verify in an isolated container")}
                  </div>
                  <div className="mt-0.5 text-[10px] leading-4 text-ink-faint">
                    {t("Optional and off by default. Dependency-free projects are checked offline in a temporary sandbox; projects that need unprovisioned packages stay Unverified.")}
                  </div>
                </div>
                <WbToggle
                  checked={draft.allowProjectCommands}
                  onChange={() =>
                    setDraft((current) => ({
                      ...current,
                      allowProjectCommands: !current.allowProjectCommands,
                    }))
                  }
                  label={t("Allow this coding agent to verify inside an isolated container")}
                />
              </div>
              {draft.allowProjectCommands && (
                <div className={`mt-3 flex items-start gap-2 border-t pt-3 text-left text-[10.5px] leading-4 ${
                  codingSandboxStatus?.available
                    ? "border-[var(--success-border)] text-[var(--success-ink)]"
                    : "border-[var(--border)] text-ink-soft"
                }`}>
                  {codingSandboxStatus?.available
                    ? <ShieldCheck size={13} className="mt-0.5 shrink-0" />
                    : <AlertTriangle size={13} className="mt-0.5 shrink-0" />}
                  <div className="min-w-0 flex-1">
                    <div>
                      {codingSandboxStatus?.message
                        || t("The isolated runner is not ready. Results stay Unverified and no project command runs on this PC.")}
                    </div>
                    {!codingSandboxStatus?.available && (
                      <div className="mt-2 flex flex-wrap items-center gap-2">
                        <WbButton
                          type="button"
                          variant="secondary"
                          disabled={codingSandboxPreparing}
                          onClick={() => void prepareCodingSandbox()}
                          className="h-[30px] text-[10px]"
                        >
                          {codingSandboxPreparing && <Clock3 size={11} className="animate-spin" />}
                          {codingSandboxPreparing ? t("Building secure runner…") : t("Set up secure runner")}
                        </WbButton>
                        <span className="text-[10px] text-ink-faint">
                          {t("Requires Docker Desktop; the first build downloads pinned toolchains.")}
                        </span>
                      </div>
                    )}
                  </div>
                </div>
              )}
            </div>
            <div className="mt-2 flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[10.5px] leading-4 text-ink-soft">
              <Send size={13} className="mt-0.5 shrink-0 text-[var(--accent-ink)]" />
              Telegram keeps one live progress message updated about every five seconds. Send <code className="font-mono text-ink">/status</code> for an immediate snapshot or <code className="font-mono text-ink">/stop</code> to stop safely.
            </div>
          </div>
        )}

        {step === 3 && !codingMode && draft.channel === "whatsapp" && (
          <div className="flex min-h-[220px] flex-col items-center justify-center text-center">
            <div className="flex h-12 w-12 items-center justify-center rounded-2xl bg-[var(--surface-sunken)] text-ink-faint"><LockKeyhole size={20} /></div>
            <h3 className="mt-4 text-[16px] font-semibold text-ink">{t("No app access for WhatsApp agents")}</h3>
            <p className="mt-2 max-w-[420px] text-[12px] leading-5 text-ink-soft">
              {t("This connection is your own personal (or business) number, not a separate bot identity — anyone who has it could message it. Unlike Telegram, GreenCube can't tell \"you, from another device\" apart from \"someone else who has your number,\" so WhatsApp agents never get read/write access to your Gmail, Calendar, or other connected apps. They reply using only their instructions.")}
            </p>
          </div>
        )}

        {step === 3 && !codingMode && draft.channel === "telegram" && (
          <div>
            <h3 className="text-[16px] font-semibold text-ink">{t("Should it be able to read anything?")}</h3>
            <p className="mt-1 text-[12px] text-ink-soft">{t("Optional and off by default. It can only read — never send, create, or delete.")}</p>

            {draft.accessMode === "everyone" ? (
              <div className="mt-5 flex items-start gap-2.5 rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] px-4 py-3.5 text-[12px] leading-relaxed text-ink-soft">
                <LockKeyhole size={15} className="mt-0.5 shrink-0 text-ink-faint" />
                <span>App access is only available for agents set to <strong className="font-medium text-ink">{t("Only me")}</strong>. Go back to step 2 and change "Who can use it?" if you want to enable this.</span>
              </div>
            ) : (
              <>
                <div className="mt-5 grid grid-cols-2 gap-2.5">
                  {AGENT_TOOL_OPTIONS.map((tool) => {
                    const checked = draft.tools.includes(tool.id);
                    return (
                      <button
                        key={tool.id}
                        type="button"
                        onClick={() =>
                          setDraft((current) => ({
                            ...current,
                            tools: checked
                              ? current.tools.filter((item) => item !== tool.id)
                              : [...current.tools, tool.id],
                          }))
                        }
                        className={`relative flex cursor-pointer items-center gap-3 rounded-2xl border p-3.5 text-left transition-all ${
                          checked
                            ? "border-[var(--accent)] bg-[var(--accent-tint)]"
                            : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"
                        }`}
                      >
                        {checked && (
                          <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--accent)] text-white">
                            <Check size={11} />
                          </span>
                        )}
                        <div className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)]">
                          <AgentToolLogo tool={tool.id} size={17} />
                        </div>
                        <div className="min-w-0">
                          <div className="text-[12.5px] font-semibold text-ink">{tool.label}</div>
                          <div className="mt-0.5 text-[10.5px] leading-snug text-ink-faint">{tool.hint}</div>
                        </div>
                      </button>
                    );
                  })}
                </div>
                <div className="mt-4 flex items-start gap-2 rounded-xl bg-[var(--info-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--info)]">
                  <ShieldCheck size={13} className="mt-0.5 shrink-0" />
                  {t("Read-only, always. It can look these up to answer better, but it can never send an email, create an event, or change anything — even with these on.")}
                </div>

                {selectedAppleTools.length > 0 && !selectedAppleToolsReady && (
                  <div className="mt-4 rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] p-4">
                    <div className="flex items-start gap-3">
                      <div className="flex h-9 w-9 shrink-0 items-center justify-center rounded-2xl bg-[var(--surface-sunken)]">{brandMark("apple")}</div>
                      <div className="min-w-0 flex-1">
                        <h4 className="text-[13px] font-semibold text-ink">{t("Connect Apple / iCloud")}</h4>
                        <p className="mt-1 text-[11px] leading-5 text-ink-soft">
                          Apple has no one-click sign-in for Calendar, Contacts, Reminders, or Mail. Generate an app-specific password at{" "}
                          <button type="button" onClick={() => void invoke("open_external_url", { url: "https://appleid.apple.com/account/manage" })} className="cursor-pointer border-0 bg-transparent p-0 font-medium text-[var(--accent-ink)] hover:underline">{t("appleid.apple.com")}</button>
                          {" "}(Sign-In and Security → App-Specific Passwords), then paste it below with your Apple ID. GreenCube checks each iCloud service before saving it.
                        </p>
                        <div className="mt-3 space-y-2">
                          <input
                            value={appleId}
                            onChange={(event) => setAppleId(event.target.value)}
                            placeholder={t("you@icloud.com")}
                            autoComplete="off"
                            className={wbInputClass}
                          />
                          <input
                            value={appleMailEmail}
                            onChange={(event) => setAppleMailEmail(event.target.value)}
                            placeholder={t("iCloud Mail email (only if different)")}
                            autoComplete="off"
                            className={wbInputClass}
                          />
                          <input
                            type="password"
                            value={applePassword}
                            onChange={(event) => setApplePassword(event.target.value)}
                            placeholder={t("App-specific password (xxxx-xxxx-xxxx-xxxx)")}
                            autoComplete="off"
                            className={wbInputClass}
                          />
                        </div>
                        {appleError && <p className="mt-2 text-[11px] text-[var(--danger)]">{appleError}</p>}
                        <div className="mt-3 flex justify-end">
                          <WbButton
                            type="button"
                            onClick={() => void connectAppleICloud()}
                            disabled={appleConnecting || !appleId.trim() || !applePassword.trim()}
                          >
                            {appleConnecting ? <><Clock3 size={13} className="animate-spin" /> {t("Connecting…")}</> : t("Connect")}
                          </WbButton>
                        </div>
                      </div>
                    </div>
                  </div>
                )}
                {selectedAppleToolsReady && (
                  <div className="mt-4 flex items-center gap-2 rounded-xl bg-[var(--success-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--success-ink)]">
                    <Check size={13} className="shrink-0" />
                    {selectedAppleLabels.join(", ")} connected{appleStatus?.account_email ? ` as ${appleStatus.account_email}` : ""}.
                  </div>
                )}

                <div className="mt-6 border-t border-[var(--divider)] pt-5">
                  <div className="mb-1 text-[13px] font-semibold text-ink">{t("Should it be able to do anything?")}</div>
                  <p className="text-[11px] text-ink-soft">{t("Optional and off by default. Unlike the read-only tools above, these change something real — it always describes what it's about to do and waits for you to reply and confirm first.")}</p>
                  <div className="mt-3 grid grid-cols-2 gap-2.5">
                    {AGENT_ACTION_OPTIONS.map((action) => {
                      const checked = draft.actions.includes(action.id);
                      const Icon = action.icon;
                      return (
                        <button
                          key={action.id}
                          type="button"
                          onClick={() =>
                            setDraft((current) => ({
                              ...current,
                              actions: checked
                                ? current.actions.filter((item) => item !== action.id)
                                : [...current.actions, action.id],
                            }))
                          }
                          className={`relative flex cursor-pointer items-center gap-3 rounded-2xl border p-3.5 text-left transition-all ${
                            checked
                              ? "border-[var(--danger-border)] bg-[var(--danger-bg)]"
                              : "border-[var(--border)] bg-[var(--surface-warm)] hover:border-[var(--border-selected)]"
                          }`}
                        >
                          {checked && (
                            <span className="absolute right-3 top-3 flex h-[20px] w-[20px] items-center justify-center rounded-full bg-[var(--danger)] text-white">
                              <Check size={11} />
                            </span>
                          )}
                          <div className="flex h-[36px] w-[36px] shrink-0 items-center justify-center rounded-xl bg-[var(--surface-sunken)] text-[var(--danger)]">
                            <Icon size={17} />
                          </div>
                          <div className="min-w-0">
                            <div className="text-[12.5px] font-semibold text-ink">{action.label}</div>
                            <div className="mt-0.5 text-[10.5px] leading-snug text-ink-faint">{action.hint}</div>
                          </div>
                        </button>
                      );
                    })}
                  </div>
                  {draft.actions.length > 0 && (
                    <div className="mt-3 flex items-start gap-2 rounded-xl bg-[var(--danger-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--danger-strong)]">
                      <AlertTriangle size={13} className="mt-0.5 shrink-0" />
                      {t("Before sending anything, it will message you a preview and wait for a reply like \"yes\" or \"send it\" — anything else cancels it. It never sends or creates something you didn't confirm in that same conversation.")}
                    </div>
                  )}
                </div>
              </>
            )}
          </div>
        )}

        {step === 4 && draft.channel === "telegram" && (
          <div>
            <div className="flex items-start gap-4 rounded-2xl border border-[var(--border)] bg-[var(--surface-warm)] p-4">
              <div className="flex h-10 w-10 shrink-0 items-center justify-center rounded-2xl bg-[#2AABEE]/12 text-[#2589bd]"><Send size={18} /></div>
              <div className="min-w-0 flex-1">
                <h3 className="text-[14px] font-semibold text-ink">{t("Get a Telegram bot token")}</h3>
                <ol className="mt-2 space-y-1 text-[11px] leading-5 text-ink-soft">
                  <li>1. Tap below — BotFather opens with <span className="rounded bg-[var(--surface-sunken)] px-1.5 py-0.5 font-mono text-ink">{t("/newbot")}</span> ready to send.</li>
                  <li>{t("2. Send it, then follow BotFather's prompts to name your bot.")}</li>
                  <li>{t("3. Copy the token it gives you and paste it below.")}</li>
                </ol>
                <button type="button" onClick={() => void invoke("open_external_url", { url: `https://t.me/BotFather?text=${encodeURIComponent("/newbot")}` })} className="mt-2 inline-flex cursor-pointer items-center gap-1.5 border-0 bg-transparent p-0 text-[11px] font-medium text-[var(--accent-ink)] hover:underline">{t("Open BotFather with /newbot ready")} <ExternalLink size={11} /></button>
                <p className="mt-1.5 text-[10px] leading-4 text-ink-faint">{t("Only pre-fills the message — you still tap send yourself. If your Telegram client doesn't support that, it just opens the chat.")}</p>
              </div>
            </div>
            <div className="mt-5">
              <WbField label={hasStoredTelegramConnection ? t("New token") : t("Bot token")} hint={hasStoredTelegramConnection ? t("Leave empty to keep the current connection") : t("Stored only on this PC")}>
                <input autoFocus type="password" value={botToken} onChange={(event) => setBotToken(event.target.value)} placeholder={hasStoredTelegramConnection ? t("Current token is stored locally") : "123456789:AA…"} className={wbInputClass} autoComplete="off" />
              </WbField>
            </div>
            {codingMode && (
              <div className="mt-4 flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[10.5px] leading-4 text-ink-soft">
                <LockKeyhole size={13} className="mt-0.5 shrink-0 text-[var(--accent-ink)]" />
                After connecting, open the bot and send <code className="rounded bg-[var(--surface-sunken)] px-1 font-mono text-ink">/pair CODE</code> using the one-time code shown on its card. This securely claims the coding agent for your Telegram account.
              </div>
            )}
            {!codingMode && draft.accessMode === "owner" && (
              <div className="mt-4 flex items-start gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-warm)] px-3 py-2.5 text-[10.5px] leading-4 text-ink-soft">
                <LockKeyhole size={13} className="mt-0.5 shrink-0 text-[var(--accent-ink)]" />
                After connecting, press <strong className="font-semibold text-ink">{t("Start")}</strong> in the bot chat once. That privately claims the bot for your Telegram account and enables automation delivery.
              </div>
            )}
            <div className="mt-4 flex items-start gap-2 rounded-xl bg-[var(--success-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--success-ink)]"><ShieldCheck size={13} className="mt-0.5 shrink-0" />Messages travel through Telegram, but the {codingMode ? t("coding work and AI replies are") : t("AI reply is")} generated locally on this computer.</div>
            <div className="mt-2 flex items-start gap-2 rounded-xl bg-[var(--info-bg)] px-3 py-2.5 text-[10.5px] leading-4 text-[var(--info)]"><MonitorCheck size={13} className="mt-0.5 shrink-0" />{t("This PC needs to stay on for your agent to answer — it stops replying if GreenCube quits or the computer sleeps.")}</div>
          </div>
        )}

        {step === 4 && draft.channel === "whatsapp" && draft.whatsappMethod === "qr" && (
          <WhatsAppQrPanel onStatusChange={setWhatsappStatus} />
        )}

        {step === 4 && draft.channel === "whatsapp" && draft.whatsappMethod === "business" && <WhatsAppBusinessPanel />}

        {error && <div className="animate-wb-item mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-3 py-2.5 text-[11px] leading-4 text-[var(--danger-strong)]">{error}</div>}
      </div>
    </WbModal>
  );
}

export default function AgentsView({
  agents,
  onCreate,
  onUpdate,
  onDelete,
  onOpenWorkspace,
}: {
  agents: WorkbenchAgent[];
  onCreate: (draft: AgentDraft) => WorkbenchAgent;
  onUpdate: (id: string, draft: AgentDraft) => void;
  onDelete: (id: string) => void;
  onOpenWorkspace?: (folder: string) => void;
}) {
  const [setupOpen, setSetupOpen] = useState(false);
  const [editingAgent, setEditingAgent] = useState<WorkbenchAgent | null>(null);
  const [deleteAgent, setDeleteAgent] = useState<WorkbenchAgent | null>(null);
  const [selectedCodingAgent, setSelectedCodingAgent] = useState<
    Pick<WorkbenchAgent, "id" | "name" | "workspacePath"> | null
  >(null);
  const [statuses, setStatuses] = useState<Record<string, ChannelStatus>>({});
  const [busyId, setBusyId] = useState<string | null>(null);
  const [pageError, setPageError] = useState("");

  async function refreshStatuses() {
    try {
      const [telegramStatuses, whatsappStatuses] = await Promise.all([
        invoke<ChannelStatus[]>("get_channel_agent_statuses"),
        invoke<ChannelStatus[]>("get_whatsapp_agent_statuses").catch(() => []),
      ]);
      setStatuses(
        Object.fromEntries([...telegramStatuses, ...whatsappStatuses].map((status) => [status.agent_id, status])),
      );
    } catch {
      // The browser-only preview has no Tauri backend. Cards still show their
      // saved connection state and become live in the desktop app.
    }
  }

  useEffect(() => {
    void refreshStatuses();
    let disposed = false;
    const unsubs: Array<() => void> = [];
    const remember = (unsubscribe: () => void) => {
      if (disposed) unsubscribe();
      else unsubs.push(unsubscribe);
    };
    listen<ChannelStatusEvent>("channel-agent-status", (event) => {
      setStatuses((current) => ({
        ...current,
        [event.payload.agent_id]: {
          ...(current[event.payload.agent_id] ?? {
            agent_id: event.payload.agent_id,
            channel: "telegram",
            mode: "messaging",
            connected: true,
            account_label: "",
            access_mode: "owner",
            owner_claimed: false,
            workspace_path: null,
            pairing_code: null,
            status_message: event.payload.message,
          }),
          running: event.payload.running,
          status_message: event.payload.message,
        },
      }));
      if (
        !event.payload.running
        && !["Agent stopped", "Agent deleted"].includes(event.payload.message)
      ) {
        setPageError(event.payload.message);
      }
      void refreshStatuses();
    }).then(remember).catch(() => {});
    listen<WhatsAppStatus>("whatsapp-status", () => {
      void refreshStatuses();
    }).then(remember).catch(() => {});
    listen<string>("whatsapp-error", (event) => {
      setPageError(event.payload);
      void refreshStatuses();
    }).then(remember).catch(() => {});
    return () => {
      disposed = true;
      unsubs.forEach((unsubscribe) => unsubscribe());
    };
  }, []);

  const runningCount = useMemo(
    () => agents.filter((agent) => statuses[agent.id]?.running).length,
    [agents, statuses],
  );

  function openCreate() {
    setEditingAgent(null);
    setSetupOpen(true);
    setPageError("");
  }

  async function saveAgent(draft: AgentDraft, botToken: string) {
    if (draft.mode === "coding") {
      draft = {
        ...draft,
        channel: "telegram",
        accessMode: "owner",
        model: "coding",
        tools: [],
        actions: [],
        replyStyle: "standard",
      };
    } else {
      draft = { ...draft, allowProjectCommands: false };
    }
    if (draft.channel === "whatsapp") {
      if (editingAgent?.channel === "telegram") {
        await invoke("delete_channel_agent", { agentId: editingAgent.id });
      }
      if (draft.whatsappMethod === "business") {
        // No live receive loop for Business API yet — save the instructions
        // for later, same as before. Credentials are saved separately by
        // WhatsAppBusinessPanel's own "Save configuration" button.
        const savedDraft = { ...draft, enabled: false, connectedAccount: "" };
        if (editingAgent) onUpdate(editingAgent.id, savedDraft);
        else onCreate(savedDraft);
        return;
      }

      // QR method has a real running agent, same shape as Telegram's — only
      // one WhatsApp agent can be enabled at a time (see whatsapp.rs), so
      // starting this one silently takes over from whichever was running.
      const createdNew = editingAgent === null;
      const agent = editingAgent
        ? (onUpdate(editingAgent.id, draft), { ...editingAgent, ...draft })
        : onCreate(draft);
      try {
        const status = await invoke<ChannelStatus>("start_whatsapp_agent", {
          agentId: agent.id,
          name: draft.name,
          instructions: draft.instructions,
          replyStyle: draft.replyStyle,
        });
        onUpdate(agent.id, { ...draft, enabled: true, connectedAccount: status.account_label });
        setStatuses((current) => ({ ...current, [agent.id]: status }));
      } catch (cause) {
        if (createdNew) {
          onDelete(agent.id);
        } else {
          onUpdate(agent.id, { ...draft, enabled: false });
        }
        throw cause;
      }
      return;
    }

    if (editingAgent?.channel === "whatsapp" && editingAgent.whatsappMethod === "qr") {
      await invoke("delete_whatsapp_agent", { agentId: editingAgent.id });
    }

    if (botToken) {
      const test = await invoke<TelegramConnectionResult>("test_telegram_agent", { botToken });
      if (!test.ok) throw new Error(test.message);
      draft = { ...draft, connectedAccount: `@${test.username}`, enabled: true };
    }

    const createdNew = editingAgent === null;
    const agent = editingAgent
      ? (onUpdate(editingAgent.id, draft), { ...editingAgent, ...draft })
      : onCreate(draft);
    try {
      const status = await invoke<ChannelStatus>("start_telegram_agent", {
        agentId: agent.id,
        name: draft.name,
        instructions: draft.instructions,
        botToken: botToken || null,
        botUsername: draft.connectedAccount.replace(/^@/, "") || null,
        mode: draft.mode,
        accessMode: draft.accessMode,
        tools: draft.tools,
        actions: draft.actions,
        replyStyle: draft.replyStyle,
        allowProjectCommands: draft.allowProjectCommands,
      });
      const finalDraft = {
        ...draft,
        enabled: true,
        connectedAccount: status.account_label,
        workspacePath: status.workspace_path ?? draft.workspacePath,
      };
      onUpdate(agent.id, finalDraft);
      setStatuses((current) => ({ ...current, [agent.id]: status }));
      if (createdNew || botToken) {
        void invoke("open_external_url", {
          url: `https://t.me/${status.account_label.replace(/^@/, "")}`,
        });
      }
    } catch (cause) {
      if (createdNew) {
        onDelete(agent.id);
        await invoke("delete_channel_agent", { agentId: agent.id }).catch(() => {});
      } else {
        onUpdate(agent.id, { ...draft, enabled: false });
      }
      throw cause;
    }
  }

  async function toggleAgent(agent: WorkbenchAgent) {
    // Business-method WhatsApp agents have no live receive loop to toggle —
    // they stay a saved draft until a relay makes receiving possible.
    if (agent.channel === "whatsapp" && agent.whatsappMethod === "business") return;
    setBusyId(agent.id);
    setPageError("");
    const running = statuses[agent.id]?.running;
    const startCommand = agent.channel === "whatsapp" ? "start_whatsapp_agent" : "start_telegram_agent";
    const stopCommand = agent.channel === "whatsapp" ? "stop_whatsapp_agent" : "stop_channel_agent";
    try {
      if (running) {
        await invoke(stopCommand, { agentId: agent.id });
        onUpdate(agent.id, draftFromAgent(agent, { enabled: false }));
        setStatuses((current) => ({
          ...current,
          [agent.id]: { ...current[agent.id], running: false },
        }));
      } else {
        const status = await invoke<ChannelStatus>(
          startCommand,
          agent.channel === "whatsapp"
            ? { agentId: agent.id, name: agent.name, instructions: agent.instructions, replyStyle: agent.replyStyle }
            : {
                agentId: agent.id,
                name: agent.name,
                instructions: agent.instructions,
                botToken: null,
                botUsername: agent.connectedAccount.replace(/^@/, "") || null,
                mode: agent.mode,
                accessMode: agent.accessMode,
                tools: agent.tools,
                actions: agent.actions,
                replyStyle: agent.replyStyle,
                allowProjectCommands: agent.allowProjectCommands,
              },
        );
        onUpdate(agent.id, draftFromAgent(agent, {
          enabled: true,
          connectedAccount: status.account_label,
          workspacePath: status.workspace_path ?? agent.workspacePath,
        }));
        setStatuses((current) => ({ ...current, [agent.id]: status }));
      }
    } catch (cause) {
      setPageError(String(cause).replace(/^Error:\s*/, ""));
    } finally {
      setBusyId(null);
    }
  }

  async function removeAgent(agent: WorkbenchAgent) {
    setPageError("");
    try {
      if (agent.channel === "telegram") {
        await invoke("delete_channel_agent", { agentId: agent.id });
      } else if (agent.whatsappMethod === "qr") {
        await invoke("delete_whatsapp_agent", { agentId: agent.id });
      }
    } catch (cause) {
      setDeleteAgent(null);
      setPageError(String(cause).replace(/^Error:\s*/, ""));
      return;
    }
    onDelete(agent.id);
    setDeleteAgent(null);
  }

  return (
    <WbPage
      title={t("Messaging & coding agents")}
      description={t("Local AI helpers for conversations or complete coding projects, reached from Telegram.")}
      actions={<WbButton onClick={openCreate}><Plus size={15} /> {t("Create agent")}</WbButton>}
    >
      {/* Wraps: three steps plus the running count overflowed the card on a
          default-width window, pushing the count off the right edge. */}
      <div className="mt-6 flex flex-wrap items-center gap-x-5 gap-y-2 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-5 py-4">
        {["Choose a mode", "Describe its job", "Connect its channel"].map((label, index) => (
          <div key={label} className="flex items-center gap-2 text-[11px] text-ink-soft">
            {index > 0 && <ArrowRight size={13} className="mr-3 shrink-0 text-ink-faint" />}
            <span className="flex h-[24px] w-[24px] shrink-0 items-center justify-center rounded-lg bg-[var(--accent-tint)] font-semibold text-[var(--accent-ink)]">{index + 1}</span>
            {label}
          </div>
        ))}
        <div className="ml-auto shrink-0 text-[10px] text-ink-faint">{runningCount} running on this PC</div>
      </div>

      <div className="mt-3 flex items-start gap-2.5 rounded-2xl border border-[var(--border)] bg-[var(--info-bg)] px-4 py-3 text-[11.5px] leading-relaxed text-ink-soft">
        <MonitorCheck size={15} className="mt-0.5 shrink-0 text-[var(--info)]" />
        <span><strong className="font-medium text-ink">{t("This PC needs to be on.")}</strong> Agents reply from right here — closing the GreenCube window is fine (they keep running in the tray), but quitting GreenCube or shutting down stops them from answering messages.</span>
      </div>

      {pageError && <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[11px] text-[var(--danger-strong)]">{pageError}</div>}

      <div className="mt-6">
        {agents.length === 0 ? (
          <WbEmptyState
            icon={MessageCircle}
            title={t("Create your first agent")}
            description={t("Choose a messaging helper or a Telegram coding agent with its own dedicated workspace.")}
            action={<WbButton onClick={openCreate}><Plus size={15} /> {t("Create agent")}</WbButton>}
          />
        ) : (
          <div className="space-y-3">
            {agents.map((agent, agentIndex) => {
              const status = statuses[agent.id];
              const running = status?.running ?? false;
              const coding = agent.mode === "coding";
              const telegram = agent.channel === "telegram";
              const whatsappQr = agent.channel === "whatsapp" && agent.whatsappMethod === "qr";
              const canToggle = telegram || whatsappQr;
              const account = status?.account_label || agent.connectedAccount;
              const workspacePath = status?.workspace_path || agent.workspacePath;
              const pairingCode = status?.pairing_code;
              const statusMessage = status?.status_message;
              return (
                <article
                  key={agent.id}
                  style={stagger(agentIndex)}
                  /* flex-wrap + a min-width on the text column: without them a
                     coding agent with tools, actions and three text buttons
                     pushed the toggle out past the card's right edge. */
                  className="animate-wb-item flex flex-wrap items-center gap-x-4 gap-y-3 rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] p-4 shadow-xs transition-all duration-base ease-spring hover:border-[var(--border-selected)] hover:shadow-sm"
                >
                  <div className={`flex h-11 w-11 shrink-0 items-center justify-center rounded-2xl ${coding ? "bg-[var(--accent-tint)] text-[var(--accent-ink)]" : telegram ? "bg-[#2AABEE]/12 text-[#2589bd]" : "bg-[#25D366]/12 text-[#188b49]"}`}>
                    {coding ? <Code2 size={20} /> : telegram ? <Send size={19} /> : <MessageCircle size={20} />}
                  </div>
                  <div className="min-w-[220px] flex-1 basis-[260px]">
                    <div className="flex items-center gap-2">
                      <h3 className="truncate text-[14px] font-semibold text-ink">{agent.name}</h3>
                      <WbStatusDot active={running} live={running} />
                      <span className="shrink-0 text-[10px] text-ink-faint">
                        {running ? t("Running on this PC") : canToggle ? t("Off") : t("Relay needed")}
                      </span>
                    </div>
                    <p className="mt-1 truncate text-[11px] text-ink-soft">{agent.description || agent.instructions}</p>
                    {statusMessage && statusMessage !== "Agent is off" && (
                      <p
                        className={`mt-1 truncate text-[10px] ${
                          statusMessage.includes("unreachable")
                          || statusMessage.includes("failed")
                          || statusMessage.includes("could not")
                            ? "text-[var(--danger-strong)]"
                            : "text-ink-faint"
                        }`}
                        title={statusMessage}
                      >
                        {statusMessage}
                      </p>
                    )}
                    <div className="mt-2 flex flex-wrap items-center gap-x-3 gap-y-1.5 text-[10px] text-ink-faint">
                      <span className="shrink-0 rounded-full bg-[var(--surface-sunken)] px-1.5 py-0.5 text-[10px] font-medium text-ink-soft">{coding ? t("Coding agent") : t("Messaging agent")}</span>
                      <span className="capitalize">{agent.channel}</span>
                      {account && <span>{account}</span>}
                      <span>{agent.accessMode === "owner" ? t("Private") : t("Anyone with link")}</span>
                      {coding && (
                        <span className={agent.allowProjectCommands ? "text-[var(--accent-ink)]" : ""}>
                          Isolated checks {agent.allowProjectCommands ? "requested" : "off"}
                        </span>
                      )}
                      {agent.tools.length > 0 && (
                        <span className="flex items-center gap-1">
                          {agent.tools.map((tool) => (
                            <span key={tool} className="flex h-4 w-4 items-center justify-center rounded bg-[var(--surface-sunken)]" title={tool}>
                              <AgentToolLogo tool={tool} size={10} />
                            </span>
                          ))}
                        </span>
                      )}
                      {agent.actions.length > 0 && (
                        <span className="flex items-center gap-1">
                          {agent.actions.map((action) => {
                            const option = AGENT_ACTION_OPTIONS.find((item) => item.id === action);
                            const Icon = option?.icon ?? Mail;
                            return (
                              <span key={action} className="flex h-4 w-4 items-center justify-center rounded bg-[var(--danger-bg)] text-[var(--danger)]" title={option?.label ?? action}>
                                <Icon size={9} />
                              </span>
                            );
                          })}
                        </span>
                      )}
                    </div>
                    {coding && workspacePath && (
                      <div className="mt-2 flex min-w-0 items-center gap-1.5 text-[10px] text-ink-faint">
                        <FolderCode size={11} className="shrink-0" />
                        <span className="truncate font-mono" title={workspacePath}>{workspacePath}</span>
                        <span className="shrink-0">{t("· /status · /stop")}</span>
                      </div>
                    )}
                    {coding && pairingCode && !status?.owner_claimed && (
                      <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border border-[var(--border)] bg-[var(--info-bg)] px-2.5 py-2 text-[10px] text-[var(--info)]">
                        <LockKeyhole size={11} className="shrink-0" />
                        <span>{t("Claim from your Telegram account:")}</span>
                        <code className="select-all rounded bg-[var(--surface-card)] px-1.5 py-0.5 font-mono font-semibold text-ink">/pair {pairingCode}</code>
                      </div>
                    )}
                    {telegram && !coding && agent.accessMode === "owner" && status && !status.owner_claimed && (
                      <div className="mt-2 flex flex-wrap items-center gap-x-2 gap-y-1 rounded-lg border border-[var(--border)] bg-[var(--info-bg)] px-2.5 py-2 text-[10px] text-[var(--info)]">
                        <LockKeyhole size={11} className="shrink-0" />
                        <span>{t("Open this bot and press Start once to connect your private chat and enable automation delivery.")}</span>
                      </div>
                    )}
                  </div>

                  <div className="ml-auto flex shrink-0 flex-wrap items-center justify-end gap-1.5">
                    {telegram && account && (
                      <button type="button" onClick={() => void invoke("open_external_url", { url: `https://t.me/${account.replace(/^@/, "")}` })} className="flex h-[36px] shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-xl border border-[var(--border)] bg-transparent px-3 text-[11px] text-ink-soft transition-colors duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink">{coding && pairingCode && !status?.owner_claimed ? t("Open & pair") : !coding && agent.accessMode === "owner" && status && !status.owner_claimed ? t("Open & connect") : t("Open bot")} <ExternalLink size={11} /></button>
                    )}
                    {coding && workspacePath && (
                      <button
                        type="button"
                        onClick={() => setSelectedCodingAgent({
                          id: agent.id,
                          name: agent.name,
                          workspacePath,
                        })}
                        title={t("Inspect this coding agent's work")}
                        className="flex h-[36px] shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-xl border border-[var(--border)] bg-transparent px-3 text-[11px] text-ink-soft transition-colors duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink"
                      >
                        {t("Inspect activity")} <MonitorCheck size={12} />
                      </button>
                    )}
                    {coding && workspacePath && onOpenWorkspace && (
                      <button type="button" onClick={() => onOpenWorkspace(workspacePath)} className="flex h-[36px] shrink-0 cursor-pointer items-center gap-1.5 whitespace-nowrap rounded-xl border border-[var(--border)] bg-transparent px-3 text-[11px] text-ink-soft transition-colors duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink">{t("Open in Code")} <FolderCode size={12} /></button>
                    )}
                    <button type="button" onClick={() => { setEditingAgent(agent); setSetupOpen(true); }} aria-label={`Edit ${agent.name}`} className="flex h-[36px] w-[36px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 bg-transparent text-ink-faint transition-colors duration-fast hover:bg-[var(--surface-sunken)] hover:text-ink"><Pencil size={14} /></button>
                    <button type="button" onClick={() => setDeleteAgent(agent)} aria-label={`Delete ${agent.name}`} className="flex h-[36px] w-[36px] shrink-0 cursor-pointer items-center justify-center rounded-xl border-0 bg-transparent text-ink-faint transition-colors duration-fast hover:bg-[var(--danger-bg)] hover:text-[var(--danger)]"><Trash2 size={14} /></button>
                    <div className="flex min-w-[86px] shrink-0 items-center justify-end gap-2">
                      {!canToggle ? (
                        <span className="rounded-full bg-[var(--info-bg)] px-2 py-1 text-[10px] text-[var(--info)]">{t("Relay required")}</span>
                      ) : busyId === agent.id ? (
                        <Clock3 size={15} className="animate-spin text-ink-faint" />
                      ) : (
                        <WbToggle checked={running} onChange={() => void toggleAgent(agent)} label={`${running ? "Turn off" : "Turn on"} ${agent.name}`} />
                      )}
                    </div>
                  </div>
                </article>
              );
            })}
          </div>
        )}
      </div>

      <div className="mt-5 flex flex-wrap items-start gap-x-2.5 gap-y-1.5 rounded-2xl border border-[var(--success-border)] bg-[var(--success-bg)] px-4 py-3 text-[10.5px] leading-4 text-[var(--success-ink)]">
        <Bot size={13} className="mt-0.5 shrink-0" />
        <span className="min-w-[200px] flex-1">{t("Closing the GreenCube window keeps agents alive in the system tray. Quitting GreenCube stops them.")}</span>
        <span className="flex shrink-0 items-center gap-1 text-[10px]"><CircleHelp size={11} /> {t("Local model required")}</span>
      </div>

      <AgentSetup
        open={setupOpen}
        agent={editingAgent}
        onClose={() => setSetupOpen(false)}
        onSave={saveAgent}
      />
      <WbModal
        open={selectedCodingAgent !== null}
        title={selectedCodingAgent ? `${selectedCodingAgent.name} activity` : t("Coding agent activity")}
        description={t("Review the agent's current task, project plan, verification, checkpoints, live output, and recent activity.")}
        onClose={() => setSelectedCodingAgent(null)}
        width="max-w-[1180px]"
      >
        {selectedCodingAgent && (
          <div className="p-4">
            <CodingAgentConsole
              agent={selectedCodingAgent}
              onOpenWorkspace={(folder) => {
                setSelectedCodingAgent(null);
                onOpenWorkspace?.(folder);
              }}
            />
          </div>
        )}
      </WbModal>
      <ConfirmDialog
        open={deleteAgent !== null}
        title={t("Delete agent")}
        message={deleteAgent ? `Delete “${deleteAgent.name}” and remove its saved connection from this PC?` : ""}
        confirmLabel={t("Delete")}
        danger
        onConfirm={() => { if (deleteAgent) void removeAgent(deleteAgent); }}
        onCancel={() => setDeleteAgent(null)}
      />
    </WbPage>
  );
}
