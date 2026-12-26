import { SCHOOL_DRAWINGS, uncrossed } from "./SchoolDrawings";
import { Fragment, useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { renderMathInHtml } from "../lib/mathInHtml";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  CalendarRange,
  CircleHelp,
  FileText,
  Globe,
  Layers,
  LayoutGrid,
  ListChecks,
  MessageSquareText,
  Pencil,
  Presentation,
  Table2,
  ChartSpline,
  Workflow,
  Zap,
  Microscope,
  Atom,
  FolderOpen,
  Undo2,
  Mail,
  MessageCircle,
} from "lucide-react";
import Composer from "./Composer";
import { ContextMeter, type ConversationContextStatus } from "./ContextMeter";
import ModelPicker from "./ModelPicker";
import OnlineModeToggle from "./OnlineModeToggle";
// Aliased twice over: this file already has a local `ModelStatus` COMPONENT
// (the little rotating cube), and `ModelInfo` is a different type in ../types.
import type { ModelStatus as CatalogModel } from "../types";
import { ConnectAppsBanner } from "./ConnectApps";
import { Markdown, InlineMarkdown, withoutLineBreakTags } from "./Markdown";
import { RELEASE_FEATURES } from "../releaseScope";
import TurtleWorking, { type TurtleScene } from "./TurtleWorking";
import AppPasswordSteps from "./AppPasswordSteps";
import FlashcardDeck from "./FlashcardDeck";
import QuizDeck from "./QuizDeck";
import { isGreeting, startsLikeALetter } from "../lib/documentShape";
import type { WorkbenchRunOutcome } from "../workbench/types";
import {
  cleanSlideTitle,
  deckTheme,
  savedDeckThemeId,
  saveDeckThemeId,
  savedDocThemeId,
  saveDocThemeId,
  type DeckTheme,
  type DeckThemeId,
} from "../lib/deckThemes";
import { savedDeckStyleId, saveDeckStyleId, slideScene, type DeckStyleId } from "../lib/slideScene";
import SlideView from "./SlideView";
import { docLookOptions, slideLookOptions } from "./DeckDesignPicker";
import StylePanel, { StyleButton } from "./StylePanel";
import { useCardLook } from "../lib/cardLook";
import { cssFont, docStyle, savedDocStyleId, saveDocStyleId, type DocStyle } from "../lib/docStyles";
import { t, msg, currentLanguage } from "../i18n";
import FirstTryCards from "./home/FirstTryCards";
import TurtleSleeping from "./brand/TurtleSleeping";
import { ChatProblem } from "./messages/Problem";
import WaterHome from "./home/WaterGame";
import BetterEngineCard from "./home/BetterEngineCard";
import MonthRecap from "./home/MonthRecap";
import { speak, stopSpeaking } from "../lib/voice";
import { FIRST_TRY_READY_EVENT, TRY_PROMPT_EVENT, firstMessageSent, madeOnPcShown, markFirstMessageSent, markMadeOnPcShown, pickedPrompt } from "../lib/firstTry";
import { sameTextAsTo } from "../lib/sameEmail";

const HOME_PLACEHOLDER = msg("How can I help you today?");

// The home greeting: time-aware, personal, a little butler. One line, serif,
// picked deterministically per day so it feels alive without being jumpy.
//
// The variant list is a FIXED length whether or not we know the name. It used to
// be two lists — four lines with a name, three without — so `day % len` picked a
// different line before and after the name loaded, and the hero visibly rewrote
// itself ("Ready when you are." → "Ready when you are, Hector.") on every visit
// home. The line is chosen once; the name is only interpolated into it.
function homeGreeting(name: string): string {
  const h = new Date().getHours();
  const timeOf =
    h < 5 ? t("Working late") : h < 12 ? t("Good morning") : h < 18 ? t("Good afternoon") : t("Good evening");
  const day = Math.floor(Date.now() / 86_400_000);
  const who = name.trim();
  const variants: ((n: string) => string)[] = [
    (n) => (n ? t("{greeting}, {name}.", { greeting: timeOf, name: n }) : `${timeOf}.`),
    (n) => (n ? t("At your service, {name}.", { name: n }) : t("At your service.")),
    (n) => (n ? t("Back at it, {name}.", { name: n }) : t("Back at it.")),
    (n) => (n ? t("Ready when you are, {name}.", { name: n }) : t("Ready when you are.")),
  ];
  return variants[day % variants.length](who);
}

// How much of an attached file is read. It was 40,000 (about 15 pages) since
// v0.1: a question about page 20 of a long file failed on every engine, its
// answer never read (robot c11, 2026-11-05). A question reads only the passages
// that match, so a whole book costs it no more time; a study guide still reads
// the first part (GUIDE_READ_CHARS in commands.rs) and says so.
const MAX_FILE_CHARS = 1_500_000;
// How much of an attachment survives into conversation history for follow-up
// questions. 240 chars kept only a document's opening lines — a certificate's
// legal preamble crowded out the grades on page 2, so "aren't there grades on
// there?" drew a blank. 4,000 chars (~1K tokens) covers most 1–3 page documents
// whole; the backend's newest-to-oldest token budgeting trims older turns when
// the window is tight, so a bigger note degrades gracefully.
const MAX_HISTORY_ATTACHMENT_CHARS = 4_000;
const CONTROL_CHARS_RE = /[\u0000-\u0008\u000B\u000C\u000E-\u001F\u007F]/g;
const BROWSER_ROUTE_ENABLED = RELEASE_FEATURES.experimentalAutomation;

function shouldForceChatRoute(text: string): boolean {
  const lower = text.trim().toLowerCase();
  if (!lower) return true;

  const isDocumentOrWorkspaceAction =
    /\b(pdf|document|doc|resume|cv|cover letter|invoice|report|proposal|email|gmail|mail|slack|github|notion|dropbox|calendar)\b/.test(
      lower
    ) &&
    /\b(create|make|generate|write|draft|send|email|attach|export|save|upload|schedule|add|crear|haz|hacer|genera|generar|escribe|mandar|manda|enviar|adjuntar|exportar|guardar|subir)\b/.test(
      lower
    );
  if (isDocumentOrWorkspaceAction) return true;

  const asksQuestion =
    /^(what|when|where|who|which|why|how)\b/.test(lower) || lower.includes("?");
  const wantsFreshInfo =
    /\b(today|tomorrow|now|next|latest|current|recent|schedule|show|concert|tour|price|weather|score|news|where)\b/.test(
      lower
    );
  const asksToOperate =
    /\b(open|launch|click|type|press|fill|submit|book|buy|order|navigate|go to|use chrome|use browser|on the website)\b/.test(
      lower
    );

  return asksQuestion && wantsFreshInfo && !asksToOperate;
}

// ---------------------------------------------------------------------------
// Types
// ---------------------------------------------------------------------------

interface AttachedFile {
  id: string;
  name: string;
  content: string;   // text content for files; description for images (set after analysis)
  isImage: boolean;
  isAudio?: boolean; // audio recording — transcribed by the engine's ears
  previewUrl?: string; // object URL for image thumbnails
  docUrl?: string;     // object URL for the raw file (PDFs) — rendered natively in preview
  isAnalyzing?: boolean; // true while the vision engine is captioning the image
  analysisStage?: string; // live stage label while analyzing (never a frozen spinner)
  analysisError?: string;
  unsupportedNotice?: string; // set when a file can't yield text (e.g. scanned PDF)
  // Set when the file was longer than MAX_FILE_CHARS and got cut at read time —
  // shown in the chat so the user never believes the model read the whole thing.
  readTruncatedNote?: string;
}

interface Message {
  role: "user" | "assistant";
  content: string;
  // Set for messages sent with attachments — live sends carry them directly;
  // reloaded conversations recover them by parsing the stored attachment notes
  // back out of the message (see parseStoredUserMessage).
  attachedFileNames?: string[];
  // What GreenCube read from each attachment (extracted text / image
  // description / transcript) — shown when its chip is clicked. Live sends
  // carry the full extracted text; reloaded chats carry the stored excerpt.
  // imageUrl/docUrl are session-only object URLs so a SENT image or PDF can
  // still be SEEN, not just read back as text; they're revoked when the
  // conversation changes (a reloaded chat has none and falls back to text).
  attachedFilePreviews?: {
    name: string;
    text: string;
    imageUrl?: string;
    docUrl?: string;
  }[];
  // Honesty lines shown under the chips when a file was cut at read time
  // ("Only part of X could be read…"). Session-only, not persisted.
  attachedFileNotes?: string[];
  // How long a live answer took and the steps the app took on the way ("Reading your
  // email", "Searching the web"): the line under the answer. Session-only.
  work?: { ms: number; steps: string[] };
  // The person's own files the answer was found in, each with "Show in folder". Session-only.
  found?: string[];
}

interface StoredMessage {
  id: number;
  role: string;
  content: string;
}

// Stored user messages carry machine-facing attachment notes; parse them back
// into chips instead of rendering them raw. Shared by the initial load and by
// the reload that runs when a background generation finishes.
function storedToMessage(m: StoredMessage): Message {
  if (m.role === "user") {
    const parsed = parseStoredUserMessage(m.content);
    if (parsed.files.length > 0) {
      return {
        role: "user",
        content: parsed.text,
        attachedFileNames: parsed.files.map((f) => f.name),
        attachedFilePreviews: parsed.files,
      };
    }
  }
  return { role: m.role as "user" | "assistant", content: m.content };
}

interface Flashcard {
  front: string;
  back: string;
}

interface ChecklistItem {
  text: string;
  done?: boolean;
}

interface EmailItem {
  from: string;
  subject: string;
  date: string;
  text: string;
}

interface QuizQuestion {
  question: string;
  choices: string[];
  answerIndex: number;
  explanation?: string;
}

interface Slide {
  title: string;
  // The opening slide uses `subtitle`; the rest use `bullets`.
  subtitle?: string;
  bullets?: string[];
}

interface TimelineItem {
  label: string;
  date?: string;
  detail: string;
  /** A colour asked for ("las batallas en rojo"), by its name in DRAWING_COLOURS. */
  color?: string;
}

export type ChatArtifact =
  | {
      type: "workspace";
      title: string;
      summary?: string;
      plan: ChecklistItem[];
      cards: Flashcard[];
      questions: QuizQuestion[];
    }
  | {
      type: "flashcards";
      title: string;
      cards: Flashcard[];
    }
  | {
      type: "quiz";
      title: string;
      questions: QuizQuestion[];
    }
  | {
      type: "checklist";
      title: string;
      items: ChecklistItem[];
    }
  | {
      type: "emails";
      title: string;
      emails: EmailItem[];
    }
  | {
      type: "table";
      title: string;
      columns: string[];
      rows: string[][];
    }
  | {
      type: "document";
      title: string;
      markdown: string;
      // Asked for as a file (a document, Word, PDF, to print or hand in): shown as a card. Otherwise the
      // writing is shown in the chat, with "Make it a document" under it (Hector, 6 Dec: essays and
      // written things inline by default).
      file?: boolean;
    }
  | {
      // A function graph. The engine only names the functions and the range;
      // the backend (graph.rs) reads the formulas and works out every point,
      // so the screen just draws lines.
      type: "graph";
      title: string;
      x: [number, number];
      y: [number, number];
      series: GraphSeries[];
      marks: GraphMark[];
      // Names for the axes instead of numbers (supply and demand: Quantity, Price).
      axes?: [string, string];
      // Dashed lines the curve approaches: "x = 2" (vertical) or "y = 1".
      asymptotes?: { x?: number; y?: number; label: string }[];
    }
  | {
      // A free-body diagram: the object, its surface and an arrow per force
      // (forces.rs). Directions come from a fixed list, so arrows point right.
      type: "forces";
      title: string;
      object: string;
      surface: "flat" | "ramp" | "hanging" | "none";
      forces: { label: string; direction: string }[];
    }
  | {
      // A bar chart of data: the person's numbers or the answer's table, read by
      // code (data_chart.rs), so every bar is the height it says.
      type: "bars";
      title: string;
      bars: { label: string; value: number }[];
    }
  | {
      // A concept map: the topic in the middle, its key ideas around it with a
      // few words each. Filled by the engine, checked and laid out by code: the
      // drawing that fits any topic (see concept_map.rs).
      type: "map";
      title: string;
      centre: string;
      branches: { label: string; points: string[]; color?: string }[];
    }
  | {
      // Steps in order, drawn by code as boxes and arrows; a cycle loops back
      // to its first step (the water cycle), a process runs top to bottom.
      type: "flow";
      title: string;
      cycle: boolean;
      steps: string[];
      /** A colour asked for, per step ("pon el paso 2 en rojo"); missing = the usual box. */
      colors?: (string | undefined)[];
    }
  | {
      // A school circuit: the engine picks series or parallel and the parts;
      // code draws the symbols, labelled in the person's language.
      type: "circuit";
      title: string;
      layout: "series" | "parallel";
      source: string;
      parts: { kind: CircuitPartKind; label: string }[];
    }
  | {
      // A school diagram from the app's own drawings (a cell): the labels come
      // from the app in the person's language; no engine draws anything.
      type: "labelled";
      template: string;
      title: string;
      labels: { part: string; label: string }[];
    }
  | {
      // A Bohr model from the app's own element facts (first 20 elements).
      type: "atom";
      title: string;
      element: string;
      symbol: string;
      protons: number;
      neutrons: number;
      shells: number[];
      words: { protons: string; neutrons: string; electrons: string; shell: string };
    }
  | {
      type: "timeline";
      title: string;
      items: TimelineItem[];
    }
  | {
      // A slide deck. The model writes plain JSON — a title and a few bullets per
      // slide — and the app builds the real .pptx from it when the user saves.
      // Deliberately NOT the model writing a file format: asking a 4B to emit
      // valid OpenXML produces a corrupt file nobody can open, while a list of
      // bullets is something it is genuinely good at.
      type: "slides";
      title: string;
      slides: Slide[];
    }
  | {
      // A self-contained web page the model wrote as RAW HTML (not JSON —
      // wrapping a full document in a JSON string is unescapable on a small
      // model). Rendered in a sandboxed iframe.
      type: "webpage";
      title: string;
      html: string;
    };

export type CircuitPartKind = "bulb" | "resistor" | "switch" | "motor" | "buzzer" | "led";
const CIRCUIT_PART_KINDS: CircuitPartKind[] = ["bulb", "resistor", "switch", "motor", "buzzer", "led"];

export interface GraphSeries {
  label: string;
  points: ([number, number] | null)[];
}

export interface GraphMark {
  x: number;
  y: number;
  label: string;
}

interface ExtractedArtifact {
  displayText: string;
  artifacts: ChatArtifact[];
  // A web page still being written (open tag, no close yet) — the partial HTML
  // so far, so the UI can show the model "typing" the code as it streams.
  streamingWebpage?: { title: string; html: string };
  // A finalized reply whose web page block never closed — cut off by the token
  // cap or stopped by the user. Rendered as an honest "couldn't finish" card.
  incompleteWebpage?: { title: string; html: string };
  // A card still being written. Its JSON is one blob that means nothing until
  // it closes, so unlike a web page there is no live preview to show — but the
  // region was simply BLANK while the model worked, which on a slow machine
  // reads as a freeze. A placeholder with whatever title has arrived is honest
  // about what is happening and keeps the reply from looking dead.
  streamingArtifact?: { title: string; kind: string; code: string; items: number };
}

interface ModelInfo {
  model_name: string;
  model_path: string;
  reasoning_model_name: string;
  coding_model_name: string;
  context_size: number;
  total_ram_gb: number;
}

interface OperatorPermissionPromptEvent {
  permission_id: string;
  message: string;
}

interface GoogleWorkspaceConnectPromptEvent {
  capability: string;
  message: string;
}

interface GitHubConnectPromptEvent {
  capability: string;
  message: string;
}

interface NotionConnectPromptEvent {
  capability: string;
  message: string;
}

interface DropboxConnectPromptEvent {
  capability: string;
  message: string;
}

interface AgentActionPreviewField {
  label: string;
  value: string;
  multiline: boolean;
}

interface AgentPendingActionEvent {
  action_id: string;
  kind: string;
  provider: string;
  title: string;
  summary: string;
  fields: AgentActionPreviewField[];
  external_side_effect: boolean;
  destructive: boolean;
}

interface AgentActionConfirmResult {
  action_id: string;
  message: string;
}

type AssistantActivityKind =
  | "memory"
  | "web"
  | "files"
  | "vision"
  | "planning"
  | "flashcards"
  | "email"
  | "validate"
  | "pdf"
  | "action"
  | "compose"
  | "signin";

interface AssistantActivityEvent {
  kind: AssistantActivityKind;
  label?: string;
}

interface GoogleWorkspaceOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

interface GoogleWorkspaceStatusSnapshot {
  client_id_configured: boolean;
  gmail_ready: boolean;
  calendar_ready: boolean;
  account_email: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
}

interface GitHubStatusSnapshot {
  client_id_configured: boolean;
  access_token_configured: boolean;
  account_login: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  repo_ready: boolean;
  issue_ready: boolean;
}

interface NotionStatusSnapshot {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  workspace_name: string | null;
  workspace_id: string | null;
  account_name: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  search_ready: boolean;
  page_create_ready: boolean;
}

interface DropboxStatusSnapshot {
  client_id_configured: boolean;
  client_secret_configured: boolean;
  access_token_configured: boolean;
  refresh_token_configured: boolean;
  account_email: string | null;
  account_name: string | null;
  signed_in: boolean;
  remembered_on_device: boolean;
  connected_at: number | null;
  last_token_refresh_at: number | null;
  file_list_ready: boolean;
  upload_ready: boolean;
}

interface GitHubDeviceFlowStartResult {
  verification_uri: string;
  user_code: string;
  auth_url: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

interface GitHubDeviceFlowStatusSnapshot {
  active: boolean;
  stage: string;
  verification_uri: string | null;
  user_code: string | null;
  auth_url: string | null;
  account_login: string | null;
  error: string | null;
  started_at: number | null;
}

interface NotionOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

interface NotionOAuthFlowStatusSnapshot {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_name: string | null;
  workspace_name: string | null;
  error: string | null;
  started_at: number | null;
}

interface DropboxOAuthStartResult {
  auth_url: string;
  redirect_uri: string;
  expires_in_seconds: number;
  browser_opened: boolean;
  browser_open_error: string | null;
}

interface DropboxOAuthFlowStatusSnapshot {
  active: boolean;
  stage: string;
  auth_url: string | null;
  redirect_uri: string | null;
  account_email: string | null;
  account_name: string | null;
  error: string | null;
  started_at: number | null;
}

interface DirectModeSettings {
  enabled: boolean;
  mature_content_enabled: boolean;
  age_confirmed: boolean;
  scope: "eligible-local-models";
}

// Computer-use event shapes. Loose typing on the action because vision-mode
// and UIA-mode both emit `agent-step` with different action variants (e.g.
// `click` means {x,y,button} in vision and {target} in UIA). Discriminated
// at format time, not at the type system.
interface AgentAction {
  type: string;
  // vision
  x?: number;
  y?: number;
  button?: string;
  // shared
  text?: string;
  key?: string;
  ms?: number;
  summary?: string;
  // uia
  target?: string;
  direction?: string;
  amount?: number;
  name?: string;
}

interface AgentStepPayload {
  step: number;
  /** UIA mode only — 0-indexed position within a batched-action turn. */
  action_index?: number;
  /** UIA mode only — total actions in this turn's batch. */
  action_count?: number;
  thinking: string;
  /** Vision mode only — path to the saved PNG. */
  screenshot_path?: string;
  /** UIA mode only — set on the FIRST action of a batch. */
  view_text?: string;
  action: AgentAction;
  ok: boolean;
  error?: string;
  /** UIA `read_text` result. */
  read_result?: string;
}

interface AgentDonePayload {
  summary: string;
  total_steps: number;
  action_kinds: string[];
}

function formatAgentAction(a: AgentAction): string {
  switch (a.type) {
    case "click":
      // Vision: click x/y/button. UIA: click target=id.
      if (a.target !== undefined) return `click ${a.target}`;
      return `click ${a.button ?? "left"} (${a.x}, ${a.y})`;
    case "click_by_name":
      return `click "${a.target}"`;
    case "set_value":
      return `set_value ${a.target} = ${JSON.stringify(a.text ?? "")}`;
    case "set_value_by_name":
      return `set_value "${a.target}" = ${JSON.stringify(a.text ?? "")}`;
    case "focus":
      return `focus ${a.target}`;
    case "focus_by_name":
      return `focus "${a.target}"`;
    case "type":
      return `type ${JSON.stringify(a.text ?? "")}`;
    case "key":
      return `key ${a.key}`;
    case "scroll":
      return `scroll ${a.target} ${a.direction} ${a.amount}`;
    case "read_text":
      return `read_text ${a.target}`;
    case "wait":
      return `wait ${a.ms}ms`;
    case "launch_app":
      return `launch ${a.name ?? a.target ?? ""}`;
    case "done":
      return `done: ${a.summary}`;
    default:
      return a.type;
  }
}

function formatIntegrationTimestamp(timestamp: number | null | undefined): string | null {
  if (!timestamp) return null;

  const value = new Date(timestamp * 1000);
  if (Number.isNaN(value.getTime())) return null;

  return value.toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}

interface Props {
  conversationId: string | null;
  onConversationCreated: (id: string) => void;
  onConversationUpdated: () => void;
  onStreamingChange?: (isStreaming: boolean) => void;
  onOpenSetup?: (preferredTab?: "models" | "admin") => void;
  /** Starts a fresh conversation — used by the long-chat warning's "New chat" action. */
  onNewChat?: () => void;
  /** True when another conversation is generating in the background - disables send to avoid token cross-contamination. */
  bgIsGenerating?: boolean;
  /** Optional task prepared by the Workbench for a fresh conversation. */
  initialDraft?: string;
  /** Scheduled Workbench runs can submit their prepared task while chat is hidden. */
  autoSubmitInitialDraft?: boolean;
  /** Backend FIFO reservation adopted by this automatic workspace submission. */
  initialWorkTicketId?: string | null;
  /** Request-scoped network access selected by a Workbench automation. */
  initialOnlineAccess?: boolean;
  onInitialDraftConsumed?: () => void;
  onDraftStateChange?: (hasDraft: boolean) => void;
  /** Terminal result for an app-owned Workbench run. Normal chats can omit it. */
  onRequestSettled?: (outcome: WorkbenchRunOutcome) => void;
  /** Gives App a safe way to stop the hidden Workbench runner. */
  onStopReady?: (stop: (() => void) | null) => void;
}

// ---------------------------------------------------------------------------
// File reading helpers
// ---------------------------------------------------------------------------

interface ReadResult {
  attached: AttachedFile;
  imageBase64?: string; // only set for image files, used to call describe_image
}

function createAttachedFileId(file: File): string {
  return `${file.name}-${file.size}-${file.lastModified}-${crypto.randomUUID()}`;
}

function dataUrlPayload(dataUrl: string): string {
  return dataUrl.split(",", 2)[1] ?? "";
}

function readFileAsDataUrl(file: File): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => resolve((e.target?.result as string) ?? "");
    reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
    reader.readAsDataURL(file);
  });
}

function blobToDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => resolve((e.target?.result as string) ?? "");
    reader.onerror = () => reject(new Error("Failed to convert image"));
    reader.readAsDataURL(blob);
  });
}

function formatOperatorPermissionName(permissionId: string): string {
  switch (permissionId) {
    case "outbound-actions":
      return t("Outbound actions");
    case "filesystem-access":
      return t("Filesystem access");
    case "browser-automation":
      return t("Browser automation");
    case "general-desktop":
      return t("General desktop control");
    case "terminal-control":
      return t("Terminal control");
    case "surface-control":
      return t("Surface control");
    case "destructive-actions":
      return t("Destructive actions");
    default:
      return permissionId;
  }
}

function describeOperatorPermissionNeed(permissionId: string): string {
  switch (permissionId) {
    case "outbound-actions":
      return t("Approve this before GreenCube sends emails, creates calendar events, or performs other external actions.");
    case "filesystem-access":
      return t("Approve this before GreenCube reads or writes local files for you.");
    case "browser-automation":
      return t("Approve this before GreenCube controls a browser or runs live page actions.");
    default:
      return t("Approve this before GreenCube performs this action.");
  }
}

function loadImageElement(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const image = new Image();
    image.onload = () => resolve(image);
    image.onerror = () => reject(new Error("Failed to load image"));
    image.src = src;
  });
}

async function normalizeImageForAnalysis(file: File): Promise<string> {
  const originalDataUrl = await readFileAsDataUrl(file);

  try {
    const image = await loadImageElement(originalDataUrl);
    if (!image.naturalWidth || !image.naturalHeight) {
      return originalDataUrl;
    }

    const canvas = document.createElement("canvas");
    canvas.width = image.naturalWidth;
    canvas.height = image.naturalHeight;

    const context = canvas.getContext("2d");
    if (!context) {
      return originalDataUrl;
    }

    context.drawImage(image, 0, 0);

    const normalizedBlob = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, "image/png")
    );

    if (!normalizedBlob) {
      return originalDataUrl;
    }

    return await blobToDataUrl(normalizedBlob);
  } catch {
    return originalDataUrl;
  }
}

function formatImageAnalysisError(error: unknown): string {
  const raw =
    typeof error === "string"
      ? error
      : error instanceof Error
        ? error.message
        : String(error ?? "");

  const cleaned = raw.replace(/^Error:\s*/i, "").trim();

  if (!cleaned) {
    return t("Image analysis failed. Please try again.");
  }
  if (cleaned.includes("not downloaded")) {
    return t("Image analysis model is not installed yet. Download Moondream 2 in Settings.");
  }
  if (cleaned.includes("Vision projector file not found")) {
    // Do not send them after Moondream: the usual cause is an engine that was
    // installed before it had eyes, and Settings now offers "Add image
    // support" on that engine's own row.
    return t("This engine cannot read images yet. Open Settings and choose “Add image support” on your engine.");
  }
  if (
    cleaned.includes("Failed to decode image")
    || cleaned.includes("Failed to decode base64 image")
  ) {
    return t("This image could not be prepared for analysis. Try another PNG or JPG.");
  }

  return cleaned;
}

function fallbackImageDescription(fileName: string): string {
  return `Attached image "${fileName}". Automatic image analysis returned no description, so only the filename is available.`;
}

function resolvedImageDescription(fileName: string, description: string): string {
  const cleaned = sanitizePromptText(description).trim();
  return cleaned || fallbackImageDescription(fileName);
}

function truncateForAttachment(raw: string): string {
  return raw.length > MAX_FILE_CHARS
    ? raw.slice(0, MAX_FILE_CHARS) +
        `\n\n[… truncated — showing ${MAX_FILE_CHARS.toLocaleString()} of ${raw.length.toLocaleString()} characters]`
    : raw;
}

// Render an HTML document down to the words a person would actually see —
// scripts, styles and tags dropped. Block elements become line breaks so the
// structure survives for the model.
function htmlToText(html: string): string {
  try {
    const doc = new DOMParser().parseFromString(html, "text/html");
    doc.querySelectorAll("script, style, noscript, svg, head").forEach((n) => n.remove());
    doc.querySelectorAll("br").forEach((n) => n.replaceWith("\n"));
    doc
      .querySelectorAll("p, div, li, tr, h1, h2, h3, h4, h5, h6, section, article")
      .forEach((n) => n.append("\n"));
    const text = doc.body?.textContent ?? "";
    return text
      .replace(/[ \t ]+/g, " ")
      .replace(/\n\s*\n\s*\n+/g, "\n\n")
      .trim();
  } catch {
    return "";
  }
}

// True when a "text" file is really markup or binary — an unsupported Office
// package, an XML export, a zip. Feeding this to the model produced replies
// like "this appears to be presentation code". Judged on the head of the file.
function looksLikeMarkupOrBinary(raw: string): boolean {
  const head = raw.slice(0, 4000);
  if (!head.trim()) return false;
  // ZIP/Office package magic — "PK" followed by \x03\x04 (or \x05\x06 empty /
  // \x07\x08 spanned). Checking the control bytes too, NOT just the letters:
  // a plain text file that happens to start with "PK…" must not be refused.
  if (
    head.startsWith("PK") &&
    head.length >= 4 &&
    head.charCodeAt(2) <= 8 &&
    head.charCodeAt(3) <= 8
  ) {
    return true;
  }
  let controlChars = 0;
  for (let i = 0; i < head.length; i++) {
    const c = head.charCodeAt(i);
    // Anything below space except tab/newline/CR is binary noise.
    if (c < 32 && c !== 9 && c !== 10 && c !== 13) controlChars++;
  }
  if (controlChars > head.length * 0.02) return true;
  if (/xmlns[:=]|<\?xml|<a:t>|<w:document|<pkg:/i.test(head)) return true;
  // Tag-soup: lots of angle brackets relative to words.
  const tags = (head.match(/<[^>]{1,80}>/g) ?? []).length;
  const words = (head.match(/[A-Za-z]{3,}/g) ?? []).length;
  return tags > 12 && words > 0 && tags > words * 0.5;
}

// Companion to truncateForAttachment: the user-facing honesty line. Silent
// cutting made people believe the model read pages it never saw.
function readTruncationNote(name: string, raw: string): string | undefined {
  return raw.length > MAX_FILE_CHARS
    ? t("Only part of \"{name}\" could be read — the first {shown} of {total} characters.", {
        name,
        shown: MAX_FILE_CHARS.toLocaleString(),
        total: raw.length.toLocaleString(),
      })
    : undefined;
}

// The type a file from inside a zip is read as: the zip does not say, and the
// readers below go by type for pictures.
function typeFromName(name: string): string {
  const ext = name.toLowerCase().split(".").pop() ?? "";
  const types: Record<string, string> = {
    jpg: "image/jpeg", jpeg: "image/jpeg", png: "image/png", gif: "image/gif", webp: "image/webp",
    bmp: "image/bmp", pdf: "application/pdf", txt: "text/plain", md: "text/markdown", csv: "text/csv",
  };
  return types[ext] ?? "";
}

// A zip is opened and its files attached one by one: Windows will not hand
// over several files from inside a zip ("Cannot open multiple items from this
// location"), and school or WhatsApp downloads often come zipped. A zip that
// cannot be opened stays as it is, and is reported like any unreadable file.
async function expandZips(files: File[]): Promise<File[]> {
  const out: File[] = [];
  for (const file of files) {
    const isZip =
      /\.zip$/i.test(file.name) || file.type === "application/zip" || file.type === "application/x-zip-compressed";
    if (!isZip) {
      out.push(file);
      continue;
    }
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const entries = await invoke<Array<{ name: string; bytes: number[] }>>("unpack_zip", { bytes });
      if (entries.length === 0) {
        out.push(file);
        continue;
      }
      for (const entry of entries) {
        out.push(new File([new Uint8Array(entry.bytes)], entry.name, { type: typeFromName(entry.name) }));
      }
    } catch {
      out.push(file);
    }
  }
  return out;
}

async function readAttachedFile(file: File): Promise<ReadResult> {
  const id = createAttachedFileId(file);

  // Audio recordings (voice notes, lecture recordings): shipped to the engine's
  // audio encoder for transcription — same pipeline as images.
  const audioExt = /\.(mp3|wav|m4a|ogg|opus|aac|flac|weba|webm)$/i;
  if (file.type.startsWith("audio/") || audioExt.test(file.name)) {
    const dataUrl = await readFileAsDataUrl(file);
    return {
      attached: { id, name: file.name, content: "", isImage: false, isAudio: true, isAnalyzing: true },
      imageBase64: dataUrlPayload(dataUrl),
    };
  }

  if (file.type.startsWith("image/")) {
    const previewUrl = URL.createObjectURL(file);
    const dataUrl = await normalizeImageForAnalysis(file);
    return {
      attached: { id, name: file.name, content: "", isImage: true, previewUrl, isAnalyzing: true },
      imageBase64: dataUrlPayload(dataUrl),
    };
  }

  // PDFs: extract the text layer in Rust (pdf_extract). A scanned / image-only
  // PDF yields no text — we surface a notice routing the user to image upload
  // instead of feeding binary garbage to the model.
  const isPdf =
    file.type === "application/pdf" || file.name.toLowerCase().endsWith(".pdf");
  if (isPdf) {
    const scannedNotice = `"${file.name}" looks scanned (image-only), so there's no text to read. Photograph the pages and upload them as images instead — GreenCube reads text from photos.`;
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const res = await invoke<{ text: string; scanned: boolean }>("extract_pdf", {
        bytes,
      });
      if (res.scanned || !res.text.trim()) {
        return {
          attached: { id, name: file.name, content: "", isImage: false, unsupportedNotice: scannedNotice },
        };
      }
      return {
        attached: {
          id,
          name: file.name,
          content: truncateForAttachment(res.text),
          isImage: false,
          docUrl: URL.createObjectURL(file),
          readTruncatedNote: readTruncationNote(file.name, res.text),
        },
      };
    } catch (err) {
      return {
        attached: {
          id,
          name: file.name,
          content: "",
          isImage: false,
          unsupportedNotice: t("Could not read \"{name}\" as a PDF ({error}). If it's a scanned document, upload photos of the pages instead.", { name: file.name, error: String(err) }),
        },
      };
    }
  }

  // Word documents: .docx is parsed in Rust (unzip + document.xml). Old binary
  // .doc (or corrupt files) can't be read — surface a notice routing the user to
  // save as .docx / PDF, never feed garbage to the model.
  const lowerName = file.name.toLowerCase();
  const isWord =
    lowerName.endsWith(".docx") ||
    lowerName.endsWith(".doc") ||
    file.type ===
      "application/vnd.openxmlformats-officedocument.wordprocessingml.document" ||
    file.type === "application/msword";
  if (isWord) {
    const oldDocNotice = t("\"{name}\" couldn't be read as a Word document. If it's an old .doc file, save it as .docx (or export to PDF) and upload again.", { name: file.name });
    const imageOnlyNotice = t("\"{name}\" is mostly pasted images with little text, which can't be read here. Upload the photos directly (or export the pages as images) so GreenCube can read them.", { name: file.name });
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const res = await invoke<{ text: string; unsupported: boolean; reason: string }>(
        "extract_docx",
        { bytes },
      );
      if (res.unsupported || !res.text.trim()) {
        return {
          attached: {
            id,
            name: file.name,
            content: "",
            isImage: false,
            unsupportedNotice: res.reason === "image_only" ? imageOnlyNotice : oldDocNotice,
          },
        };
      }
      return {
        attached: {
          id,
          name: file.name,
          content: truncateForAttachment(res.text),
          isImage: false,
          readTruncatedNote: readTruncationNote(file.name, res.text),
        },
      };
    } catch (err) {
      return {
        attached: {
          id,
          name: file.name,
          content: "",
          isImage: false,
          unsupportedNotice: `${oldDocNotice} (${String(err)})`,
        },
      };
    }
  }

  // PowerPoint: a .pptx is a ZIP of slide XML. Read through Rust so the model
  // gets slide text + speaker notes — never the raw presentation markup.
  const isPowerPoint =
    lowerName.endsWith(".pptx") ||
    lowerName.endsWith(".ppt") ||
    file.type ===
      "application/vnd.openxmlformats-officedocument.presentationml.presentation";
  if (isPowerPoint) {
    const oldPptNotice = t("\"{name}\" couldn't be read as a presentation. If it's an old .ppt file, save it as .pptx and upload again.", { name: file.name });
    const imageOnlyNotice = t("\"{name}\" is mostly images with very little text, which can't be read here. Upload the slides as images so GreenCube can look at them.", { name: file.name });
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const res = await invoke<{ text: string; unsupported: boolean; reason: string }>(
        "extract_pptx",
        { bytes },
      );
      if (res.unsupported || !res.text.trim()) {
        return {
          attached: {
            id,
            name: file.name,
            content: "",
            isImage: false,
            unsupportedNotice: res.reason === "image_only" ? imageOnlyNotice : oldPptNotice,
          },
        };
      }
      return {
        attached: {
          id,
          name: file.name,
          content: truncateForAttachment(res.text),
          isImage: false,
          readTruncatedNote: readTruncationNote(file.name, res.text),
        },
      };
    } catch (err) {
      return {
        attached: {
          id,
          name: file.name,
          content: "",
          isImage: false,
          unsupportedNotice: `${oldPptNotice} (${String(err)})`,
        },
      };
    }
  }

  // Excel: an .xlsx is a ZIP of sheet XML. Read through Rust as comma-separated rows,
  // one block per sheet; it reached the engine as its name alone (robot, 14 Nov).
  const isExcel =
    lowerName.endsWith(".xlsx") ||
    lowerName.endsWith(".xlsm") ||
    file.type === "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
  if (isExcel) {
    const oldXlsNotice = t("\"{name}\" couldn't be read as a spreadsheet. If it's an old .xls file, save it as .xlsx or .csv and upload again.", { name: file.name });
    try {
      const bytes = Array.from(new Uint8Array(await file.arrayBuffer()));
      const res = await invoke<{ text: string; unsupported: boolean; reason: string }>("extract_xlsx", { bytes });
      if (res.unsupported || !res.text.trim()) {
        return { attached: { id, name: file.name, content: "", isImage: false, unsupportedNotice: oldXlsNotice } };
      }
      return {
        attached: {
          id,
          name: file.name,
          content: truncateForAttachment(res.text),
          isImage: false,
          readTruncatedNote: readTruncationNote(file.name, res.text),
        },
      };
    } catch (err) {
      return { attached: { id, name: file.name, content: "", isImage: false, unsupportedNotice: `${oldXlsNotice} (${String(err)})` } };
    }
  }

  // HTML: strip to readable text via the DOM (scripts/styles/tags removed), so
  // a saved web page or exported note reads as prose, not markup.
  const isHtml =
    lowerName.endsWith(".html") || lowerName.endsWith(".htm") || file.type === "text/html";
  if (isHtml) {
    const raw = await file.text();
    const text = htmlToText(raw);
    if (!text.trim()) {
      return {
        attached: {
          id,
          name: file.name,
          content: "",
          isImage: false,
          unsupportedNotice: `"${file.name}" has no readable text — it may be an app page rather than a document.`,
        },
      };
    }
    return {
      attached: {
        id,
        name: file.name,
        content: truncateForAttachment(text),
        isImage: false,
        readTruncatedNote: readTruncationNote(file.name, text),
      },
    };
  }

  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = (e) => {
      const raw = (e.target?.result as string) ?? "";
      // Last guard: anything that still reads as markup or binary (an
      // unsupported Office/zip format, an XML export) must NOT reach the model
      // — it produces "this appears to be formatting code" replies.
      if (looksLikeMarkupOrBinary(raw)) {
        resolve({
          attached: {
            id,
            name: file.name,
            content: "",
            isImage: false,
            unsupportedNotice: `"${file.name}" isn't a readable text document — GreenCube would only see formatting code. Try exporting it as PDF, Word, or plain text.`,
          },
        });
        return;
      }
      resolve({
        attached: {
          id,
          name: file.name,
          content: truncateForAttachment(raw),
          isImage: false,
          readTruncatedNote: readTruncationNote(file.name, raw),
        },
      });
    };
    reader.onerror = () => reject(new Error(`Failed to read ${file.name}`));
    reader.readAsText(file);
  });
}

function sanitizePromptText(text: string): string {
  return text.replace(/\r\n/g, "\n").replace(/\r/g, "\n").replace(CONTROL_CHARS_RE, "");
}

function truncateText(text: string, maxChars: number): string {
  const trimmed = text.trim();
  if (trimmed.length <= maxChars) return trimmed;
  return `${trimmed.slice(0, maxChars).trimEnd()}... [truncated]`;
}

// Models wrap artifacts in <greencube_artifact>…</greencube_artifact>, but smaller
// engines are sloppy: they misspell it ("greecube"), drop the slash, or "close"
// with the opening tag again. We match the tag tolerantly and take the JSON by
// brace-matching (jsonObjectSpan), so the exact closing form never matters — the
// car renders a clean card or falls back to text for ANY engine's wrapper.
const ARTIFACT_TAG_RE = /<\/?\s*gree?n?cube_artifact\s*>?/gi;
// After an artifact's JSON, swallow any leftover close-tag variants and stray
// control tokens (e.g. <|im_end|>, fullwidth pipes) so they never leak into view.
const ARTIFACT_TRAILING_NOISE_RE =
  /^\s*(?:<\/?\s*gree?n?cube_artifact\s*>?|<\/?[|｜][^<>]*>?)+/i;
const ARTIFACT_MAX_TEXT = 1200;
const ARTIFACT_MAX_ITEMS = 12;
// A set asked for by number is shown whole: the backend lets a set run to 40
// (asked_item_count), and "15 flashcards for my exam" showed 12, a 10-question
// quiz 8, and Spain's 18 regions 12 rows, while the saved card held them all
// (robot, 2026-10-29).
const ARTIFACT_MAX_SET = 40;
const ARTIFACT_MAX_ROWS = 60;
// A document's body is the whole point of the document, not a field in a card.
// It used to share ARTIFACT_MAX_TEXT, so every document was silently cut to its
// first 1,200 characters: a 1,000-word essay on the history of bread was saved
// complete (6,520 characters, conclusion and all) and shown stopping a fifth of
// the way in. This bound exists only to keep a runaway reply from freezing the
// viewer, far past anything a local model writes in one go.
const ARTIFACT_MAX_DOCUMENT_TEXT = 200_000;

// Rigid base (docs/RIGID_BASE.md, P0): only types that render reliably ship.
// The car's contract — "a valid card OR clean text, never raw JSON, never a
// broken card" — is enforced at the one production seam below (parseArtifactJson
// rejects anything malformed/empty/off-list → it renders as text), so the
// guarantee holds for any engine. Re-enabling a type = adding its name here.
//
// "workspace" is ON (2026-07-23): asked for a full study guide the model
// produces a plan + cards + questions, but with workspace dormant that shape
// fell through to inference, matched `cards`, and was served as bare flashcards
// — the summary and study plan silently thrown away. WorkspaceArtifact already
// renders all three behind tabs, so the honest thing is to show what was made.
//
// "slides" is ON (2026-09-12): the deck is only OFFERED to machines that can
// write one well (the backend decides that by tier), but the parser must accept
// it on every machine — a deck built on a fast laptop is still a deck when the
// same chat is opened on a slow one, and refusing to parse it there would turn
// a saved artifact into a wall of raw JSON.
const BASE_ARTIFACT_TYPES = new Set([
  "workspace",
  "flashcards",
  "quiz",
  "table",
  "document",
  "slides",
  "graph",
  "flow",
  "circuit",
  "labelled",
  "atom",
  // Drawn by code from a checked form or the person's own numbers (concept_map.rs,
  // timeline.rs, data_chart.rs), so they are as reliable as the rest.
  "map",
  "bars",
  "timeline",
  "forces",
  // The emails a turn read, put in the reply by the app itself (mail_agent::emails_card).
  "emails",
]);
// More than one is allowed: if a reply genuinely produced several deliverables,
// show them all rather than silently dropping the rest. Still capped, because
// the philosophy is restraint — an artifact is for something substantial and
// keepable, not for every paragraph.
const BASE_MAX_ARTIFACTS = 3;

// ── Unsent drafts ───────────────────────────────────────────────────────────
// Keyed by conversation ("new" for a chat that has no id yet). Storage failures
// are swallowed on purpose: a lost draft is a small annoyance, and throwing here
// would take the whole composer down with it.
const DRAFT_KEY_PREFIX = "greencube.draft.";
// Long pastes become attachments well below this, so a draft is never large.
// The cap only stops a pathological one from filling the origin's quota.
const DRAFT_MAX_CHARS = 20_000;

function draftKey(conversationId: string | null): string {
  return `${DRAFT_KEY_PREFIX}${conversationId ?? "new"}`;
}

function readDraft(conversationId: string | null): string {
  try {
    return localStorage.getItem(draftKey(conversationId)) ?? "";
  } catch {
    return "";
  }
}

function writeDraft(conversationId: string | null, text: string): void {
  try {
    // Whitespace is not a draft — storing it would resurrect an empty box.
    if (text.trim()) {
      localStorage.setItem(draftKey(conversationId), text.slice(0, DRAFT_MAX_CHARS));
    } else {
      localStorage.removeItem(draftKey(conversationId));
    }
  } catch {
    /* private mode, quota, disabled storage — never break typing over this */
  }
}

function asRecord(value: unknown): Record<string, unknown> | null {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : null;
}

function cleanArtifactString(value: unknown, fallback = "", maxChars = ARTIFACT_MAX_TEXT): string {
  if (typeof value !== "string") return fallback;
  return value.replace(CONTROL_CHARS_RE, "").trim().slice(0, maxChars);
}

function cleanArtifactList(value: unknown, maxItems = ARTIFACT_MAX_ITEMS): string[] {
  if (!Array.isArray(value)) return [];
  return value
    .map((item) => cleanArtifactString(item))
    .filter(Boolean)
    .slice(0, maxItems);
}

// Infer a base artifact type from the JSON shape when the model omits or mistypes
// "type" (LFM2.5 drops it ~half the time). Most distinctive field wins.
function inferArtifactType(record: Record<string, unknown>): string {
  // Checked FIRST: a workspace also has `cards`, so the flashcards rule below
  // would claim it and quietly discard the plan and questions.
  if (
    Array.isArray(record.plan) &&
    Array.isArray(record.cards) &&
    Array.isArray(record.questions)
  ) {
    return "workspace";
  }
  if (Array.isArray(record.slides)) return "slides";
  if (Array.isArray(record.cards)) return "flashcards";
  if (Array.isArray(record.questions)) return "quiz";
  if (Array.isArray(record.columns) && Array.isArray(record.rows)) return "table";
  if (Array.isArray(record.series) && Array.isArray(record.x)) return "graph";
  if (Array.isArray(record.steps) && typeof record.cycle === "boolean") return "flow";
  if (Array.isArray(record.parts) && typeof record.layout === "string") return "circuit";
  if (Array.isArray(record.labels) && typeof record.template === "string") return "labelled";
  if (Array.isArray(record.shells) && typeof record.protons === "number") return "atom";
  if (typeof record.markdown === "string" || typeof record.content === "string") {
    return "document";
  }
  return "";
}

// Some engines (notably LFM2.5) omit "type" AND nest the payload under a generic
// key ("content"/"data") instead of the canonical "cards"/"questions" — e.g.
// {"title":..,"content":[{front,back},...]}. Map that array onto the canonical
// field by inspecting its item SHAPE (front/back ⇒ cards, question+choices ⇒
// questions), so the type-inference + per-type parsers below render it unchanged.
// Engine-agnostic: keys on the value shape, not on any one model's wording.
function coerceArtifactShape(record: Record<string, unknown>): void {
  const looksLikeCard = (it: unknown): boolean => {
    const r = asRecord(it);
    return !!r && typeof r.front === "string" && typeof r.back === "string";
  };
  const looksLikeQuestion = (it: unknown): boolean => {
    const r = asRecord(it);
    return !!r && typeof r.question === "string" && Array.isArray(r.choices);
  };
  for (const key of ["content", "data"]) {
    const arr = record[key];
    if (!Array.isArray(arr) || arr.length === 0) continue;
    if (!Array.isArray(record.questions) && arr.some(looksLikeQuestion)) {
      record.questions = arr;
    } else if (!Array.isArray(record.cards) && arr.some(looksLikeCard)) {
      record.cards = arr;
    }
  }
}

// Models write LaTeX (\text, \frac, \alpha, \rho …) inside JSON string values with
// SINGLE backslashes, which JSON.parse either eats as a control escape (\t→tab,
// \f→formfeed, \n→newline) or rejects (\c, \d …) — so chemistry/maths artifacts
// render as " ext{CO}_2" with a stray tab. Escape any backslash that forms a LaTeX
// command so the parsed string keeps it. Already-escaped "\\…", genuine "\n"/"\t"
// (followed by a non-letter), "\uXXXX", and \" \/ are left untouched.
function repairJsonLatexEscapes(json: string): string {
  // Match a backslash + the following char. JSON's only valid escapes are
  // \" \\ \/ \b \f \n \r \t \uXXXX; anything else (\text, \{, \,, \(, \alpha …)
  // is LaTeX the model wrote with a single backslash, which JSON.parse rejects or
  // mis-reads. Escape those so the backslash survives, while leaving genuine
  // escapes alone. Handles \ + ANY char (letters AND symbols), so no backslash
  // sequence can break an artifact.
  return json.replace(/\\([\s\S])/g, (match, next, offset, str) => {
    if (next === "\\" || next === '"' || next === "/") return match; // valid: \\ \" \/
    if (next === "n") return match; // newline — ubiquitous in markdown, always keep
    if (next === "u" && /^[0-9a-fA-F]{4}$/.test(str.substr(offset + 2, 4))) {
      return match; // \uXXXX unicode escape
    }
    if ("bfrt".includes(next)) {
      // Valid JSON escape char (besides \n); a LETTER right after means it's really
      // a LaTeX command (\text, \frac, \beta, \rho) — escape it. Otherwise it's a
      // genuine \t / \r / \f / \b.
      const after = str[offset + 2];
      if (!after || !/[a-zA-Z]/.test(after)) return match;
    }
    return "\\\\" + next; // double the backslash so JSON keeps the LaTeX
  });
}

// Small local models routinely write multi-line markdown values with RAW
// newlines/tabs inside the JSON string instead of escaped \n/\t. That's invalid
// JSON, so JSON.parse throws, the artifact fails to render, and the block gets
// stripped — the reply "blanks off" leaving only the lead-in. This walks the
// text and escapes any control character that appears INSIDE a string literal,
// turning the model's near-JSON into valid JSON without touching structure.
function escapeRawControlChars(json: string): string {
  let out = "";
  let inString = false;
  let escaped = false;
  for (let i = 0; i < json.length; i++) {
    const ch = json[i];
    if (inString) {
      if (escaped) {
        out += ch;
        escaped = false;
        continue;
      }
      if (ch === "\\") {
        out += ch;
        escaped = true;
        continue;
      }
      if (ch === '"') {
        out += ch;
        inString = false;
        continue;
      }
      const code = ch.charCodeAt(0);
      if (code < 0x20) {
        out += ch === "\n" ? "\\n" : ch === "\r" ? "\\r" : ch === "\t" ? "\\t" : `\\u${code.toString(16).padStart(4, "0")}`;
        continue;
      }
      out += ch;
    } else {
      if (ch === '"') inString = true;
      out += ch;
    }
  }
  return out;
}

// Loose unescape for salvaged string fields: turn escaped control/quote
// sequences back into real characters. Used only on the lenient fallback.
function looseUnescape(s: string): string {
  return s
    .replace(/\\n/g, "\n")
    .replace(/\\r/g, "\r")
    .replace(/\\t/g, "\t")
    .replace(/\\"/g, '"')
    .replace(/\\\\/g, "\\");
}

// Last-resort rescue when the JSON won't parse even after escaping — small
// models also leave UNescaped quotes inside big text fields (e.g. a "cheat
// sheet" inside markdown), which is genuinely ambiguous for a strict parser.
// For the document/note case (one large free-text blob) we can still recover
// the artifact by slicing the fields out by hand instead of losing the whole
// reply to a blank. Returns a plain record for the normal pipeline to finish.
function lenientArtifactRecord(jsonText: string): Record<string, unknown> | null {
  const typeMatch = jsonText.match(/"type"\s*:\s*"([a-zA-Z_]+)"/);
  const titleMatch = jsonText.match(/"title"\s*:\s*"((?:[^"\\]|\\.)*)"/);
  const mdKey = jsonText.search(/"(?:markdown|text|content|body)"\s*:\s*"/);
  if (mdKey === -1) return null;
  // Everything from the opening quote of the big field to the final closing
  // quote before the last brace is the body — inner quotes and all.
  const afterKey = jsonText.slice(jsonText.indexOf('"', jsonText.indexOf(":", mdKey)) + 1);
  const body = afterKey.replace(/"\s*\}?\s*$/, "");
  return {
    type: (typeMatch?.[1] ?? "document").toLowerCase(),
    title: titleMatch ? looseUnescape(titleMatch[1]) : "Document",
    markdown: looseUnescape(body),
  };
}

/// `typeHint` is a type the model wrote OUTSIDE the JSON (see the extractor).
/// Used only when the object itself declares no usable type.
/**
 * Slips engines make in card JSON that no valid JSON contains, so undoing them
 * can only rescue a card that failed to parse, never change one that parsed.
 * Only ever tried after the normal parses fail.
 * - `{"front":"..","back":"..",""}` — a stray empty member (Gemma E4B).
 * - `{{"type":"table",…}}` — the object wrapped twice (MiniCPM5, Gemma E4B).
 * - `],"["Venus",…]` — a stray quote before a row of a table (Gemma E4B).
 */
function repairEngineJsonSlips(text: string): string {
  let out = text.trim();
  if (out.startsWith("{{") && out.endsWith("}}")) {
    out = out.slice(1, -1);
  }
  return out.replace(/,\s*""\s*}/g, "}").replace(/\],\s*"\[/g, "],[");
}

export function parseArtifactJson(
  jsonText: string,
  typeHint = "",
): ChatArtifact | null {
  let raw: unknown;
  try {
    // Fix raw control chars first, then LaTeX backslashes — the two ways a
    // small model's artifact JSON is "almost valid".
    raw = JSON.parse(repairJsonLatexEscapes(escapeRawControlChars(jsonText)));
  } catch {
    try {
      raw = JSON.parse(escapeRawControlChars(jsonText));
    } catch {
      try {
        raw = JSON.parse(jsonText);
      } catch {
        try {
          // A stray empty string as the last member of an object —
          // {"front":"..","back":"..",""} — which no valid JSON contains, so
          // removing it cannot change a card that parsed. Gemma E4B wrote
          // five Spanish flashcards this way and none were shown (2026-09-28).
          raw = JSON.parse(repairEngineJsonSlips(repairJsonLatexEscapes(escapeRawControlChars(jsonText))));
        } catch {
          // Strict parsing lost — salvage a document/note rather than blank out.
          raw = lenientArtifactRecord(jsonText);
          if (!raw) return null;
        }
      }
    }
  }

  const record = asRecord(raw);
  if (!record) return null;

  // Normalize a generic payload array (content/data) onto cards/questions before
  // we infer the type — rescues engines that drop "type" and nest under "content".
  coerceArtifactShape(record);

  // The base accepts only the reliable types. Models often omit or mistype
  // "type", so when it isn't a base type we infer it from the JSON shape;
  // anything still unresolved (or an off-list type like workspace/checklist/
  // timeline) is treated as "no artifact" → the reply renders as plain text.
  // The per-type parsers below still validate the content for the resolved type.
  const declared =
    typeof record.type === "string" ? record.type.toLowerCase().trim() : "";
  const type = BASE_ARTIFACT_TYPES.has(declared)
    ? declared
    : BASE_ARTIFACT_TYPES.has(typeHint)
    ? typeHint
    : inferArtifactType(record);
  if (!BASE_ARTIFACT_TYPES.has(type)) {
    return null;
  }

  const title = cleanArtifactString(record.title, "Workspace");
  switch (type) {
    case "workspace": {
      if (!Array.isArray(record.plan) || !Array.isArray(record.cards) || !Array.isArray(record.questions)) {
        return null;
      }
      const plan = record.plan
        .map((item) => {
          if (typeof item === "string") return { text: cleanArtifactString(item) };
          const objectItem = asRecord(item);
          if (!objectItem) return null;
          const text = cleanArtifactString(objectItem.text);
          return text ? { text, done: objectItem.done === true } : null;
        })
        .filter((item): item is ChecklistItem => !!item && !!item.text)
        .slice(0, ARTIFACT_MAX_ITEMS);
      const cards = record.cards
        .map((card) => {
          const item = asRecord(card);
          if (!item) return null;
          const front = cleanArtifactString(item.front);
          const back = cleanArtifactString(item.back);
          return front && back ? { front, back } : null;
        })
        .filter((card): card is Flashcard => !!card)
        .slice(0, ARTIFACT_MAX_ITEMS);
      const questions = record.questions
        .map((question): QuizQuestion | null => {
          const item = asRecord(question);
          if (!item) return null;
          const choices = cleanArtifactList(item.choices, 6);
          const answerIndex =
            typeof item.answerIndex === "number" && Number.isInteger(item.answerIndex)
              ? item.answerIndex
              : -1;
          const prompt = cleanArtifactString(item.question);
          if (!prompt || choices.length < 2 || answerIndex < 0 || answerIndex >= choices.length) {
            return null;
          }
          const explanation = cleanArtifactString(item.explanation);
          return {
            question: prompt,
            choices,
            answerIndex,
            ...(explanation ? { explanation } : {}),
          };
        })
        .filter((question): question is QuizQuestion => !!question)
        .slice(0, 8);
      return plan.length && cards.length && questions.length
        ? {
            type: "workspace",
            title,
            summary: cleanArtifactString(record.summary),
            plan,
            cards,
            questions,
          }
        : null;
    }
    case "flashcards": {
      if (!Array.isArray(record.cards)) return null;
      const cards = record.cards
        .map((card) => {
          const item = asRecord(card);
          if (!item) return null;
          const front = cleanArtifactString(item.front);
          const back = cleanArtifactString(item.back);
          return front && back ? { front, back } : null;
        })
        .filter((card): card is Flashcard => !!card)
        .slice(0, ARTIFACT_MAX_SET);
      return cards.length ? { type: "flashcards", title, cards } : null;
    }
    case "quiz": {
      if (!Array.isArray(record.questions)) return null;
      const questions = record.questions
        .map((question): QuizQuestion | null => {
          const item = asRecord(question);
          if (!item) return null;
          const choices = cleanArtifactList(item.choices, 6);
          const answerIndex =
            typeof item.answerIndex === "number" && Number.isInteger(item.answerIndex)
              ? item.answerIndex
              : -1;
          const prompt = cleanArtifactString(item.question);
          if (!prompt || choices.length < 2 || answerIndex < 0 || answerIndex >= choices.length) {
            return null;
          }
          const explanation = cleanArtifactString(item.explanation);
          return {
            question: prompt,
            choices,
            answerIndex,
            ...(explanation ? { explanation } : {}),
          };
        })
        .filter((question): question is QuizQuestion => !!question)
        .slice(0, ARTIFACT_MAX_SET);
      return questions.length ? { type: "quiz", title, questions } : null;
    }
    case "emails": {
      if (!Array.isArray(record.emails)) return null;
      const emails = record.emails
        .map((item) => {
          const email = asRecord(item);
          if (!email) return null;
          const from = cleanArtifactString(email.from, "", 200);
          const subject = cleanArtifactString(email.subject, "", 300);
          if (!from && !subject) return null;
          return { from, subject, date: cleanArtifactString(email.date, "", 80), text: cleanArtifactString(email.text, "", 2000) };
        })
        .filter((email): email is EmailItem => !!email)
        .slice(0, ARTIFACT_MAX_ITEMS);
      return emails.length ? { type: "emails", title, emails } : null;
    }
    case "checklist": {
      if (!Array.isArray(record.items)) return null;
      const items = record.items
        .map((item) => {
          if (typeof item === "string") return { text: cleanArtifactString(item) };
          const objectItem = asRecord(item);
          if (!objectItem) return null;
          const text = cleanArtifactString(objectItem.text);
          return text ? { text, done: objectItem.done === true } : null;
        })
        .filter((item): item is ChecklistItem => !!item && !!item.text)
        .slice(0, ARTIFACT_MAX_ITEMS);
      return items.length ? { type: "checklist", title, items } : null;
    }
    case "table": {
      let columns = cleanArtifactList(record.columns, 6);
      let rowsSource: unknown = record.rows;
      // Tolerate a common malformed shape — columns given as [{field,value},...]
      // with no rows — by rendering it as a simple two-column Field/Value table.
      if (
        columns.length === 0 &&
        Array.isArray(record.columns) &&
        record.columns.some((c) => asRecord(c))
      ) {
        const pairs = record.columns
          .map((c) => asRecord(c))
          .filter((c): c is Record<string, unknown> => !!c);
        if (pairs.length) {
          columns = ["Field", "Value"];
          rowsSource = pairs.map((p) => [
            cleanArtifactString(p.field ?? p.key ?? p.name ?? p.label ?? ""),
            cleanArtifactString(p.value ?? p.detail ?? p.description ?? ""),
          ]);
        }
      }
      if (columns.length === 0) return null;
      // Columns but no rows is a TEMPLATE — "a tracker I can fill in" is a real
      // request, and one people actually make. It used to be rejected, which
      // dropped the card and left the raw JSON on screen; a header-only table is
      // both what was asked for and far better than that.
      const rows = Array.isArray(rowsSource)
        ? rowsSource
            .filter(Array.isArray)
            .map((row) => cleanArtifactList(row, columns.length))
            .filter((row) => row.length > 0)
            .slice(0, ARTIFACT_MAX_ROWS)
        : [];
      return { type: "table", title, columns, rows };
    }
    case "graph": {
      const pair = (value: unknown): [number, number] | null =>
        Array.isArray(value) &&
        value.length === 2 &&
        value.every((n) => typeof n === "number" && Number.isFinite(n)) &&
        (value[0] as number) < (value[1] as number)
          ? [value[0] as number, value[1] as number]
          : null;
      const x = pair(record.x);
      const y = pair(record.y);
      if (!x || !y || !Array.isArray(record.series)) return null;
      const series = record.series
        .map((entry): GraphSeries | null => {
          const item = asRecord(entry);
          if (!item || !Array.isArray(item.points)) return null;
          const points = item.points.slice(0, 1000).map((point) =>
            Array.isArray(point) && point.length === 2 && point.every((n) => typeof n === "number" && Number.isFinite(n))
              ? ([point[0], point[1]] as [number, number])
              : null,
          );
          return points.some(Boolean) ? { label: cleanArtifactString(item.label, "", 80), points } : null;
        })
        .filter((entry): entry is GraphSeries => !!entry)
        .slice(0, 4);
      if (!series.length) return null;
      const marks = (Array.isArray(record.marks) ? record.marks : [])
        .map((entry): GraphMark | null => {
          const item = asRecord(entry);
          return item && typeof item.x === "number" && typeof item.y === "number"
            ? { x: item.x, y: item.y, label: cleanArtifactString(item.label, "", 24) }
            : null;
        })
        .filter((entry): entry is GraphMark => !!entry)
        .slice(0, 24);
      const axisNames = cleanArtifactList(record.axes, 2);
      const axes = axisNames.length === 2 ? ([axisNames[0], axisNames[1]] as [string, string]) : undefined;
      const asymptotes = (Array.isArray(record.asymptotes) ? record.asymptotes : [])
        .map((entry) => {
          const item = asRecord(entry);
          if (!item) return null;
          const ax = typeof item.x === "number" && Number.isFinite(item.x) ? item.x : undefined;
          const ay = typeof item.y === "number" && Number.isFinite(item.y) ? item.y : undefined;
          return ax !== undefined || ay !== undefined ? { x: ax, y: ay, label: cleanArtifactString(item.label, "", 24) } : null;
        })
        .filter((entry): entry is { x: number | undefined; y: number | undefined; label: string } => !!entry)
        .slice(0, 6);
      return { type: "graph", title: cleanArtifactString(record.title, series.map((s) => s.label).join(", ")), x, y, series, marks, axes, asymptotes };
    }
    case "atom": {
      const count = (v: unknown) => (typeof v === "number" && Number.isInteger(v) && v >= 0 && v <= 200 ? v : null);
      const protons = count(record.protons);
      const neutrons = count(record.neutrons);
      const shells = Array.isArray(record.shells) ? record.shells.map(count).filter((n): n is number => n !== null && n > 0).slice(0, 7) : [];
      const words = asRecord(record.words) ?? {};
      if (protons === null || neutrons === null || !shells.length) return null;
      return {
        type: "atom",
        title: cleanArtifactString(record.title, "Atom"),
        element: cleanArtifactString(record.element, "", 30),
        symbol: cleanArtifactString(record.symbol, "", 3),
        protons,
        neutrons,
        shells,
        words: {
          protons: cleanArtifactString(words.protons, "protons", 20),
          neutrons: cleanArtifactString(words.neutrons, "neutrons", 20),
          electrons: cleanArtifactString(words.electrons, "electrons", 20),
          shell: cleanArtifactString(words.shell, "shell", 20),
        },
      };
    }
    case "labelled": {
      const template = typeof record.template === "string" && record.template in SCHOOL_DRAWINGS ? record.template : null;
      if (!template || !Array.isArray(record.labels)) return null;
      const labels = record.labels
        .map((entry) => {
          const item = asRecord(entry);
          return item && typeof item.part === "string" ? { part: item.part, label: cleanArtifactString(item.label, item.part, 60) } : null;
        })
        .filter((entry): entry is { part: string; label: string } => !!entry)
        .slice(0, 20);
      return labels.length ? { type: "labelled", template, title: cleanArtifactString(record.title, template), labels } : null;
    }
    case "circuit": {
      if (!Array.isArray(record.parts)) return null;
      const parts = record.parts
        .map((entry) => {
          const item = asRecord(entry);
          const kind = item && typeof item.kind === "string" ? (item.kind as CircuitPartKind) : null;
          return kind && CIRCUIT_PART_KINDS.includes(kind) ? { kind, label: cleanArtifactString(item?.label, kind, 30) } : null;
        })
        .filter((part): part is { kind: CircuitPartKind; label: string } => !!part)
        .slice(0, 6);
      if (!parts.length) return null;
      return {
        type: "circuit",
        title: cleanArtifactString(record.title, "Circuit"),
        layout: record.layout === "parallel" ? "parallel" : "series",
        source: cleanArtifactString(record.source, "Battery", 30),
        parts,
      };
    }
    case "forces": {
      const DIRS = ["up", "down", "left", "right", "up-left", "up-right", "down-left", "down-right", "normal", "up the slope", "down the slope"];
      const forces = (Array.isArray(record.forces) ? record.forces : [])
        .map((entry) => {
          const item = asRecord(entry);
          const label = item ? cleanArtifactString(item.label, "", 30) : "";
          const direction = item && typeof item.direction === "string" && DIRS.includes(item.direction) ? item.direction : "";
          return label && direction ? { label, direction } : null;
        })
        .filter((entry): entry is { label: string; direction: string } => !!entry)
        .slice(0, 6);
      if (!forces.length) return null;
      const surface = (["flat", "ramp", "hanging", "none"] as const).find((s) => s === record.surface) ?? "none";
      return { type: "forces", title: cleanArtifactString(record.title, t("Forces")), object: cleanArtifactString(record.object, "", 24), surface, forces };
    }
    case "bars": {
      const bars = (Array.isArray(record.bars) ? record.bars : [])
        .map((entry) => {
          const item = asRecord(entry);
          const label = item ? cleanArtifactString(item.label, "", 30) : "";
          return item && label && typeof item.value === "number" && Number.isFinite(item.value) ? { label, value: item.value } : null;
        })
        .filter((entry): entry is { label: string; value: number } => !!entry)
        .slice(0, 16);
      if (bars.length < 2) return null;
      return { type: "bars", title: cleanArtifactString(record.title, t("Chart")), bars };
    }
    case "map": {
      const centre = cleanArtifactString(record.centre, "", 60);
      const branches = (Array.isArray(record.branches) ? record.branches : [])
        .map((entry, i) => {
          const item = asRecord(entry);
          const label = item ? cleanArtifactString(item.label, "", 48) : "";
          const color = colourAt(record, i);
          return label ? { label, points: cleanArtifactList(item?.points, 2), ...(color ? { color } : {}) } : null;
        })
        .filter((entry): entry is { label: string; points: string[]; color?: string } => !!entry)
        .slice(0, 6);
      if (!centre || branches.length < 3) return null;
      return { type: "map", title: cleanArtifactString(record.title, centre), centre, branches };
    }
    case "flow": {
      const steps = cleanArtifactList(record.steps, 10);
      if (steps.length < 3) return null;
      const colors = steps.map((_, i) => colourAt(record, i));
      return { type: "flow", title: cleanArtifactString(record.title, steps[0]), cycle: record.cycle === true, steps, ...(colors.some(Boolean) ? { colors } : {}) };
    }
    case "document": {
      const markdown = cleanArtifactString(
        record.markdown,
        cleanArtifactString(record.content, "", ARTIFACT_MAX_DOCUMENT_TEXT),
        ARTIFACT_MAX_DOCUMENT_TEXT
      );
      return markdown ? { type: "document", title, markdown, ...(record.file === true ? { file: true } : {}) } : null;
    }
    case "slides": {
      const raw = Array.isArray(record.slides) ? record.slides : [];
      const slides = raw
        .map((item, index): Slide | null => {
          const slide = asRecord(item);
          if (!slide) return null;
          const slideTitle = cleanSlideTitle(
            cleanArtifactString(slide.title, cleanArtifactString(slide.heading))
          );
          let subtitle = cleanArtifactString(slide.subtitle);
          let bullets = cleanArtifactList(
            Array.isArray(slide.bullets)
              ? slide.bullets
              : Array.isArray(slide.points)
              ? slide.points
              : slide.content,
            8
          );
          // Only the opening slide is a title slide. A later slide that came back
          // as {title, subtitle} with no bullets — the whole of a bread deck on
          // 2026-09-17, copied from the prompt's own example — would otherwise
          // show as an empty slide, so its subtitle becomes its one bullet.
          if (index > 0 && bullets.length === 0 && subtitle) {
            bullets = [subtitle];
            subtitle = "";
          }
          if (!slideTitle && !subtitle && bullets.length === 0) return null;
          return {
            title: slideTitle || "Slide",
            ...(subtitle ? { subtitle } : {}),
            ...(bullets.length ? { bullets } : {}),
          };
        })
        .filter((slide): slide is Slide => !!slide)
        .slice(0, 30);
      return slides.length ? { type: "slides", title, slides } : null;
    }
    case "timeline": {
      if (!Array.isArray(record.items)) return null;
      const items = record.items
        .map((item, index): TimelineItem | null => {
          const objectItem = asRecord(item);
          if (!objectItem) return null;
          const label = cleanArtifactString(objectItem.label);
          const detail = cleanArtifactString(objectItem.detail);
          if (!label || !detail) return null;
          const date = cleanArtifactString(objectItem.date);
          const color = colourAt(record, index);
          return {
            label,
            detail,
            ...(date ? { date } : {}),
            ...(color ? { color } : {}),
          };
        })
        .filter((item): item is TimelineItem => !!item)
        .slice(0, ARTIFACT_MAX_ITEMS);
      return items.length ? { type: "timeline", title, items } : null;
    }
    default:
      return null;
  }
}

// Find the end index (exclusive) of the JSON object that starts at `open` (a '{'),
// by brace-matching with string/escape awareness. Returns -1 if unbalanced
// (truncated / still streaming) so the caller can hide the partial block.
function jsonObjectSpan(text: string, open: number): number {
  let depth = 0;
  let inStr = false;
  let esc = false;
  for (let i = open; i < text.length; i++) {
    const ch = text[i];
    if (inStr) {
      if (esc) esc = false;
      else if (ch === "\\") esc = true;
      else if (ch === '"') inStr = false;
    } else if (ch === '"') inStr = true;
    else if (ch === "{") depth++;
    else if (ch === "}") {
      depth--;
      if (depth === 0) return i + 1;
    }
  }
  return -1;
}

// Pull artifact blocks out of the reply, robustly. Smaller engines wrap the JSON
// in a sloppy tag (misspelled, missing slash, or "closed" with the opening tag),
// so we anchor on a tolerant tag match and take the JSON by brace-matching rather
// than requiring an exact closing tag. The base keeps only the first valid
// artifact (BASE_MAX_ARTIFACTS); every block — extras, unparseable ones, and any
// trailing control tokens — is stripped from displayText so raw JSON never leaks,
// regardless of the cap. A still-streaming (unbalanced) block is hidden until it
// completes.
// True when a string is a real, self-contained HTML document worth rendering —
// the gate that keeps a broken/partial generation from showing as a blank or
// garbage frame.
function looksLikeWebpage(html: string): boolean {
  const l = html.toLowerCase();
  const hasRoot = l.includes("<!doctype") || l.includes("<html");
  const hasBody = l.includes("</html>") || l.includes("</body>");
  const substantial = html.trim().length > 200;
  return hasRoot && hasBody && substantial;
}

// Pull raw <greencube_webpage title="…">…HTML…</greencube_webpage> blocks out of
// the reply BEFORE the JSON artifact scan (their HTML is full of braces/quotes
// that would wreck brace-matching). Returns the text with blocks removed and any
// valid page artifacts. An unclosed block = still streaming → hidden.
function extractWebpageBlocks(
  text: string,
  finalized: boolean,
): {
  text: string;
  artifacts: ChatArtifact[];
  streaming?: { title: string; html: string };
  incomplete?: { title: string; html: string };
} {
  const artifacts: ChatArtifact[] = [];
  const openTag = /<greencube_webpage([^>]*)>/i;
  let out = "";
  let rest = text;
  let streaming: { title: string; html: string } | undefined;
  let incomplete: { title: string; html: string } | undefined;
  for (;;) {
    const open = rest.match(openTag);
    if (!open || open.index === undefined) {
      out += rest;
      break;
    }
    out += rest.slice(0, open.index);
    const afterOpen = open.index + open[0].length;
    const closeIdx = rest.toLowerCase().indexOf("</greencube_webpage>", afterOpen);
    if (closeIdx === -1) {
      const titleMatch = open[1].match(/title\s*=\s*"([^"]*)"/i);
      const partial = {
        title: cleanArtifactString(titleMatch?.[1] ?? "", t("Web page")),
        html: rest.slice(afterOpen),
      };
      if (finalized) {
        // The reply is DONE but the block never closed — the model was cut off
        // (token cap) or the user hit Stop. Show an honest "couldn't finish"
        // state, not a blank and not a fake-complete card.
        incomplete = partial;
      } else {
        // Still streaming — show the model typing the code live.
        streaming = partial;
      }
      rest = "";
      break;
    }
    const inner = rest.slice(afterOpen, closeIdx).trim();
    const titleMatch = open[1].match(/title\s*=\s*"([^"]*)"/i);
    if (looksLikeWebpage(inner) && artifacts.length < BASE_MAX_ARTIFACTS) {
      artifacts.push({
        type: "webpage",
        title: cleanArtifactString(titleMatch?.[1] ?? "", t("Web page")),
        html: inner,
      });
    }
    rest = rest.slice(closeIdx + "</greencube_webpage>".length);
  }
  return { text: out, artifacts, streaming, incomplete };
}

function extractChatArtifact(text: string, finalized = true): ExtractedArtifact {
  // Raw webpage blocks first, so their HTML never reaches the JSON scanner.
  const web = extractWebpageBlocks(text, finalized);
  const artifacts: ChatArtifact[] = [...web.artifacts];
  const streamingWebpage = web.streaming;
  const incompleteWebpage = web.incomplete;
  text = web.text;
  // The model writes a change as "only what changed"; the backend applies it and
  // sends the finished artifact straight after. The raw change is machinery, and
  // never belongs on screen, finished or half-written.
  // While it is still being written, show the same live box a new card gets —
  // an edit used to look like nothing was happening at all, then the card
  // simply changed (or, when the model produced no edit, never changed).
  let updateInProgress: { title: string; kind: string; code: string; items: number } | undefined;
  if (!finalized) {
    const open = text.search(/<greencube_artifact_update>/i);
    if (open !== -1 && !/<\/greencube_artifact_update>/i.test(text.slice(open))) {
      const partial = text.slice(open);
      updateInProgress = {
        title: "Updating",
        kind: "update",
        code: partial,
        items: (partial.match(/"(?:front|question|title|markdown)"\s*:/gi) ?? []).length,
      };
    }
  }
  text = text.replace(/<greencube_artifact_update>[\s\S]*?<\/greencube_artifact_update>/gi, "");
  // A change the engine opened and never closed. While it streams, hide the
  // rest. Once the reply is finished, hide only the change itself: hidden "to
  // the end", it took the card and the words after it with it (robot,
  // 2026-10-18).
  for (let open = text.search(/<greencube_artifact_update>/i); open !== -1; open = text.search(/<greencube_artifact_update>/i)) {
    const brace = finalized ? text.indexOf("{", open) : -1;
    const end = brace === -1 ? -1 : jsonObjectSpan(text, brace);
    if (end === -1) {
      text = text.slice(0, open);
      break;
    }
    text = text.slice(0, open) + text.slice(end).replace(/^\s*<\/?\s*gree?n?cube_artifact(?:_update)?\s*>+/i, "");
  }
  let display = "";
  let cursor = 0;
  let streamingArtifact:
    | { title: string; kind: string; code: string; items: number }
    | undefined;

  while (cursor <= text.length) {
    ARTIFACT_TAG_RE.lastIndex = cursor;
    const tag = ARTIFACT_TAG_RE.exec(text);
    if (!tag) {
      display += text.slice(cursor);
      break;
    }

    const afterTag = tag.index + tag[0].length;
    const braceStart = text.indexOf("{", afterTag);
    // Between the tag and the JSON there is normally nothing. Some engines put
    // the TYPE there as a bare word instead of inside the object —
    // `<greencube_artifact>table{"title":…}` — which used to be read as stray
    // markup, so the tag was dropped and the JSON was left on screen as raw
    // text. Keep it as a type hint instead. Anything longer than a single short
    // word is prose, not a type, and still means "not an artifact".
    const between = braceStart === -1 ? "" : text.slice(afterTag, braceStart).trim();
    const typeHint = /^[a-z_]{3,12}$/i.test(between) ? between.toLowerCase() : "";
    if (braceStart === -1 || (between !== "" && !typeHint)) {
      display += text.slice(cursor, tag.index);
      cursor = afterTag;
      continue;
    }

    let braceEnd = jsonObjectSpan(text, braceStart);
    let recoveredTail = false;
    if (braceEnd === -1) {
      // Unbalanced. Usually that means still streaming — but once the reply is
      // FINISHED it means the model never closed a string or a brace (a long
      // "markdown" value is where this happens), and brace-matching can never
      // find the end. That threw away artifacts that were otherwise complete.
      // Fall back to the closing tag as the boundary and let the lenient parser
      // salvage what is there.
      let closeIdx = finalized
        ? text.toLowerCase().indexOf("</greencube_artifact>", braceStart)
        : -1;
      // Finished, and the card never closed at all: the reply ran out of room
      // mid-card (a long pasted list and a long study guide fill a 4,096-token
      // window). Everything written so far is kept rather than the whole card
      // dropped, which left only the line before it (2026-10-05).
      if (closeIdx === -1 && finalized) closeIdx = text.length;
      if (closeIdx === -1) {
        display += text.slice(cursor, tag.index);
        // Still being written: tell the caller so it can show a placeholder
        // instead of nothing. Title and type are read from the partial JSON if
        // they have arrived — they are written first, so usually they have.
        if (!finalized) {
          const partial = text.slice(braceStart);
          const titleMatch = partial
            .slice(0, 400)
            .match(/"title"\s*:\s*"((?:[^"\\]|\\.)*)"/);
          const kindMatch = partial.slice(0, 400).match(/"type"\s*:\s*"([a-z_]+)"/i);
          streamingArtifact = {
            title: cleanArtifactString(titleMatch?.[1] ?? "", ""),
            kind: (kindMatch?.[1] ?? typeHint ?? "").toLowerCase(),
            // The JSON so far, so the placeholder can show the model writing it.
            code: partial,
            // How many items have landed — each closing "}" inside the payload
            // array is one more card or question, which is what turns a dead
            // placeholder into something that fills up as it goes.
            // A slide opens with {"title" (the deck's own title follows a comma).
            items: (partial.match(/"(?:front|question|markdown)"\s*:|\{"title"\s*:/gi) ?? []).length,
          };
        }
        break;
      }
      braceEnd = closeIdx;
      recoveredTail = true;
    }

    // Visible text before the artifact stays; the artifact region does not.
    display += text.slice(cursor, tag.index);
    const parsed = parseArtifactJson(text.slice(braceStart, braceEnd), typeHint);
    if (parsed && artifacts.length < BASE_MAX_ARTIFACTS) artifacts.push(parsed);

    cursor = braceEnd;
    // A recovered block stops at the closing tag, which then has to be consumed
    // as well or it would show up as stray markup.
    if (recoveredTail) {
      const close = text.slice(cursor).match(/^\s*<\/?\s*gree?n?cube_artifact\s*>?/i);
      if (close) cursor += close[0].length;
    }
    const noise = text.slice(cursor).match(ARTIFACT_TRAILING_NOISE_RE);
    if (noise) cursor += noise[0].length;
  }

  // Fallback: some engines (LFM2.5) emit the artifact JSON with NO wrapper tag at
  // all — a bare {"type":"quiz",...} that would otherwise show as raw JSON on
  // screen. If nothing wrapped was found, scan the visible text for the first
  // top-level JSON object that VALIDATES as an artifact and lift it out. Random
  // prose braces won't validate to a base type/shape, so false positives are
  // negligible.
  //
  // Not only when nothing wrapped was found: Gemma E2B wrote a study guide in a
  // made-up <document>…</document> wrapper and then a properly wrapped quiz
  // (round 3, 2026-09-27). The quiz was found, the scan never ran, and the
  // guide — a type we DO make — was replaced with "I can't make that kind yet".
  {
    let scan = 0;
    while (scan < display.length && artifacts.length < BASE_MAX_ARTIFACTS) {
      const open = display.indexOf("{", scan);
      if (open === -1) break;
      const end = jsonObjectSpan(display, open);
      if (end === -1) break;
      const parsed = parseArtifactJson(display.slice(open, end));
      if (parsed) {
        artifacts.push(parsed);
        // A made-up wrapper around it (<document>…</document>) goes with it.
        const before = display.slice(0, open);
        const after = display.slice(end);
        const opener = before.match(/<([a-z_]{3,24})>\s*$/i);
        const closer = opener ? after.match(new RegExp(`^\\s*</${opener[1]}>`, "i")) : null;
        display =
          (opener && closer ? before.slice(0, opener.index) : before) +
          (closer ? after.slice(closer[0].length) : after);
        scan = opener && closer ? opener.index ?? open : open;
        continue;
      }
      scan = open + 1;
    }
  }

  // Safety net: strip any "[<something> created: X]" note the model parroted
  // from its collapsed history (collapse_artifact_blocks inserts these into the
  // PROMPT to save context, and a 4B sometimes echoes them into its actual
  // reply). They must never reach the chat as literal text.
  display = stripCollapsedArtifactNotes(display);
  display = replaceUnrenderableArtifactJson(display);
  display = stripArtifactJsonFragments(display);

  return {
    displayText: display.trim(),
    artifacts,
    streamingWebpage,
    incompleteWebpage,
    // Once the card has actually parsed there is nothing left to wait for, so
    // the placeholder must never outlive it.
    streamingArtifact: artifacts.length ? undefined : (streamingArtifact ?? updateInProgress),
  };
}

// Last line of defence for the contract "a valid card OR clean text, NEVER raw
// JSON". Everything above tries to rescue a near-miss into a real card; this
// catches what is left — a payload for a type we do not have.
//
// Real case: asked for a cell diagram, the model invented {"type":"diagram",...}
// with nodes, edges and layout fields. There is no diagram type, so nothing
// could render it and 6,500 characters of JSON went to the screen. Replaced
// with one honest line, because silently deleting it would leave a reply that
// answers nothing with no explanation.
function replaceUnrenderableArtifactJson(text: string): string {
  let out = "";
  let rest = text;
  for (;;) {
    const match = rest.match(/\{\s*"type"\s*:\s*"([a-z_]+)"/i);
    if (!match || match.index === undefined) {
      out += rest;
      break;
    }
    const end = jsonObjectSpan(rest, match.index);
    if (end === -1) {
      // Unbalanced: the model never closed it. Everything from here on is that
      // wreckage, so drop the remainder rather than print half an object.
      out += rest.slice(0, match.index);
      out += `\n\n*${t("I ran out of room building that — ask again and I'll keep it shorter.")}*`;
      break;
    }
    out +=
      rest.slice(0, match.index) +
      `\n\n*${t("I tried to build a {kind} here, but I can't make that kind yet.", { kind: cleanArtifactString(match[1], t("card")) })}*`;
    rest = rest.slice(end);
  }
  return out.replace(/\n{3,}/g, "\n\n");
}

// Drop leftover artifact JSON that no card was built from.
//
// A 24-hour Milan deck (2026-09-20) came back as a line starting
// `,{"title":"Morning (9:00 - 12:00)","bullets":[…` and ending `}]}` — the
// model's JSON was malformed, so nothing could be parsed out of it, and the
// wreckage was printed to the chat. It carries no "type" key, so the cleaner
// above never saw it. The promise is a card or clean text, never raw JSON.
//
// Deliberately line-based and narrow: a line that STARTS like one of these
// objects and carries artifact field names. A person asking about JSON writes
// prose around it, so their line does not start this way.
function stripArtifactJsonFragments(text: string): string {
  const FIELDS = /"(?:bullets|cards|front|back|questions|choices|answerIndex|slides|rows|columns)"\s*:/;
  return text
    .split("\n")
    .filter((line) => {
      const trimmed = line.trim();
      if (!/^[,[\]}]*\s*\{\s*"(?:title|front|question|type)"\s*:/.test(trimmed)) return true;
      return !FIELDS.test(trimmed);
    })
    .join("\n")
    .replace(/\n{3,}/g, "\n\n");
}

// Remove parroted collapse markers like "[web page created: BMI Calculator]"
// (whole-line if it's the only thing on the line, otherwise just the token).
//
// The noun is deliberately not a fixed list. We only ever write "web page" and
// "card", but a model copying the pattern writes whatever it thinks it made:
// asked for a cell diagram, Llama echoed "[diagram created: Cell Structure]",
// which matched neither wording and went to the screen as literal text. Anything
// shaped like our marker is our marker being parroted back.
const COLLAPSE_NOTE = String.raw`\[[a-z][a-z ]{0,24}created(?::[^\]\n]*)?\]`;

function stripCollapsedArtifactNotes(text: string): string {
  return text
    .replace(new RegExp(`^[ \\t]*${COLLAPSE_NOTE}[ \\t]*$`, "gim"), "")
    .replace(new RegExp(COLLAPSE_NOTE, "gi"), "")
    .replace(/\n{3,}/g, "\n\n");
}

// The engine appends an italic "AI-generated — double-check…" verify footer to
// study replies, and old conversations carry earlier variants (one with a
// mojibake glyph). Strip every variant from the markdown at render time and
// show ONE quiet caption instead — car-level: works for any stored wording.
const VERIFY_FOOTER_RE =
  /\n*(?:-{3,}\s*\n+)?\s*\*[^*\n]*(?:AI-generated|Generado por IA|Generat per IA|Généré par IA|Gerado por IA|Generato da IA|KI-generiert|Door AI gemaakt)[^*\n]*\*\s*(?=\n|$)/gi;

function stripVerifyFooter(markdown: string): { body: string; hadFooter: boolean; footerText: string | null } {
  let hadFooter = false;
  let footerText: string | null = null;
  const body = markdown
    .replace(VERIFY_FOOTER_RE, (match) => {
      hadFooter = true;
      const cleaned = match
        .replace(/^\s*-{3,}\s*/m, "")
        .replace(/\*/g, "")
        .replace(/⚠️\s*/g, "")
        .trim();
      if (cleaned && !/^AI-generated\b/i.test(cleaned)) {
        footerText = cleaned;
      }
      return "";
    })
    .replace(/\n{3,}/g, "\n\n")
    .replace(/\n+-{3,}\s*$/g, "")
    .trimEnd();
  return { body, hadFooter, footerText };
}

function VerifyFooter({ text }: { text?: string | null }) {
  return (
    <div className="mt-3 text-[11px] tracking-wide text-ink-faint">
      {text || t("AI-generated — double-check important details")}
    </div>
  );
}

// A sent picture is kept at this size. Big enough to read a page of homework
// on screen, small enough that a chat full of photos stays a few MB rather than
// a few hundred.
const SENT_IMAGE_MAX_EDGE = 1024;
const SENT_IMAGE_QUALITY = 0.8;

// Shrink a picture to that, as JPEG, returning base64 without the data: prefix.
//
// Done here rather than in the backend on purpose: the browser has already
// decoded the image to show it in the composer, so resizing costs almost
// nothing, and the alternative would be shipping a whole image-decoding library
// in the binary to redo work that is already done.
async function shrinkImageForStorage(url: string): Promise<string | null> {
  try {
    const img = new Image();
    await new Promise<void>((resolve, reject) => {
      img.onload = () => resolve();
      img.onerror = () => reject(new Error("could not decode the image"));
      img.src = url;
    });
    const longestEdge = Math.max(img.width, img.height);
    if (!longestEdge) return null;
    const scale = Math.min(1, SENT_IMAGE_MAX_EDGE / longestEdge);
    const canvas = document.createElement("canvas");
    canvas.width = Math.max(1, Math.round(img.width * scale));
    canvas.height = Math.max(1, Math.round(img.height * scale));
    const ctx = canvas.getContext("2d");
    if (!ctx) return null;
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    const dataUrl = canvas.toDataURL("image/jpeg", SENT_IMAGE_QUALITY);
    const comma = dataUrl.indexOf(",");
    return comma === -1 ? null : dataUrl.slice(comma + 1);
  } catch {
    // A picture that cannot be shrunk simply is not kept. It is still sent, still
    // read, and still visible until the chat is closed.
    return null;
  }
}

function buildPromptWithFiles(text: string, files: AttachedFile[]): string {
  const cleanedText = sanitizePromptText(text).trim();
  const blocks: string[] = [];
  for (const f of files) {
    const cleanedContent = sanitizePromptText(f.content).trim();
    if (f.isAudio && cleanedContent) {
      blocks.push(`[Audio recording "${f.name}", transcript: ${cleanedContent}]`);
    } else if (!f.isImage && cleanedContent) {
      // Cut here rather than when the file was attached. This is the path
      // that puts text straight into one prompt, so this is the path with a
      // ceiling; the chunked pipeline reads the attachment itself and has
      // none. Files read from disk are already within the limit, so this
      // only bites on a long paste.
      blocks.push(
        `<file name="${f.name}">\n${truncateForAttachment(cleanedContent)}\n</file>`
      );
    } else if (f.isImage && cleanedContent) {
      blocks.push(`[Image "${f.name}": ${cleanedContent}]`);
    }
  }
  if (blocks.length === 0) return cleanedText;
  return cleanedText ? `${blocks.join("\n\n")}\n\n${cleanedText}` : blocks.join("\n\n");
}

function buildHistoryMessage(text: string, files: AttachedFile[]): string {
  const cleanedText = sanitizePromptText(text).trim();
  const attachmentNotes = files
    .map((f) => {
      const cleanedContent = truncateText(
        sanitizePromptText(f.content),
        MAX_HISTORY_ATTACHMENT_CHARS
      );

      if (f.isImage) {
        return cleanedContent
          ? `[Attached image: ${f.name}. Description: ${cleanedContent}]`
          : `[Attached image: ${f.name}]`;
      }

      return cleanedContent
        ? `[Attached file: ${f.name}. Excerpt: ${cleanedContent}]`
        : `[Attached file: ${f.name}]`;
    })
    .join("\n");

  if (!attachmentNotes) return cleanedText;
  return cleanedText ? `${attachmentNotes}\n\n${cleanedText}` : attachmentNotes;
}

// A user message is persisted as buildHistoryMessage() output: attachment notes
// ("[Attached file: name. Excerpt: …]") prepended to the text the user typed.
// The notes exist so the MODEL remembers the file in later turns — rendering
// them raw leaked walls of excerpt into the bubble whenever a chat was
// reopened. This parses them back into chips + typed text for display; the
// stored content is untouched, so the model's history is unchanged.
const ATTACHMENT_NOTE_STARTS = ["[Attached file: ", "[Attached image: "];
const ATTACHMENT_PREVIEW_MARKERS = [". Excerpt: ", ". Description: "];

function parseStoredUserMessage(content: string): {
  text: string;
  files: { name: string; text: string }[];
} {
  const files: { name: string; text: string }[] = [];
  let rest = content;

  // A study run appends "[Study guide from: a.pdf, b.docx]" at the END of the
  // stored message. Without this it rendered as raw text on reload, with no
  // clickable chips.
  const study = rest.match(/\n*\[Study guide from:\s*([^\]]+)\]\s*$/);
  if (study) {
    for (const name of study[1].split(",").map((s) => s.trim()).filter(Boolean)) {
      files.push({ name, text: "" });
    }
    rest = rest.slice(0, study.index).trim();
  }

  for (;;) {
    const trimmed = rest.replace(/^\s+/, "");
    const start = ATTACHMENT_NOTE_STARTS.find((s) => trimmed.startsWith(s));
    if (!start) {
      rest = trimmed;
      break;
    }
    // Find this note's closing bracket, counting nested "[…]" — the
    // "... [truncated]" marker inside an excerpt is itself bracketed.
    let depth = 1;
    let end = -1;
    for (let k = start.length; k < trimmed.length; k++) {
      const ch = trimmed[k];
      if (ch === "[") depth += 1;
      else if (ch === "]") {
        depth -= 1;
        if (depth === 0) {
          end = k;
          break;
        }
      }
    }
    // An unbalanced "[" inside the excerpt means the note's end is ambiguous:
    // treat the whole remainder as the note rather than guess.
    const body =
      end === -1 ? trimmed.slice(start.length) : trimmed.slice(start.length, end);
    let name = body;
    let text = "";
    for (const marker of ATTACHMENT_PREVIEW_MARKERS) {
      const at = body.indexOf(marker);
      if (at !== -1) {
        name = body.slice(0, at);
        text = body.slice(at + marker.length);
        break;
      }
    }
    files.push({ name: name.trim(), text: text.trim() });
    if (end === -1) {
      rest = "";
      break;
    }
    rest = trimmed.slice(end + 1);
  }
  return { text: rest.trim(), files };
}

// ---------------------------------------------------------------------------
// Think-block parsing
// ---------------------------------------------------------------------------

interface Parsed {
  thinking: string;
  response: string;
}

// Strips the assorted control/reasoning markers models leak into visible text
// (LFM2.5's begin/end blocks, ChatML/Phi <|im_end|>, Gemma channel tokens).
// Handles ASCII pipe (|) and fullwidth pipe (｜, U+FF5C) variants, the begin/end
// reasoning block, stray sentence tokens (<｜beginofsentence｜>), and tokens that
// arrive truncated without their closing '>' (Phi leaks a bare <|im_end|).
function stripLeakedChannelMarkers(text: string): string {
  return text
    // Leaked reasoning block: <|begin|> … </|end|> (ASCII or fullwidth pipes).
    .replace(/<[|｜]begin[|｜]>[\s\S]*?<\/[|｜]?end[|｜]?>/gi, "")
    .replace(/<[|｜]begin[|｜]>[\s\S]*$/i, "")
    .replace(/<[|｜]channel[|｜]>(thought|thinking|response)\s*/gi, "")
    .replace(/<\/?(thought|thinking)>/gi, "")
    .replace(/<\/?channel[|｜]?>\s*/gi, "")
    // Qwen/LFM soft reasoning switches (/no_think, /think) that a model sometimes
    // echoes back from the system prompt — never part of a real answer.
    .replace(/\/no_?think\b/gi, "")
    .replace(/(^|\s)\/think\b/gi, "$1")
    // Any remaining special token that opens with <| <｜ </| or </｜ — including
    // ones truncated without their closing '>' (Phi leaks a bare <|im_end|).
    .replace(/<\/?[|｜][^<>]*>?/g, "")
    .trim();
}

function parseThink(raw: string): Parsed {
  // --- Qwen3 / LFM2.5 format: <think>...</think> ---
  const qStart = raw.indexOf("<think>");
  if (qStart !== -1) {
    const qEnd = raw.indexOf("</think>", qStart);
    if (qEnd === -1) {
      return { thinking: raw.slice(qStart + 7), response: "" };
    }
    return {
      thinking: raw.slice(qStart + 7, qEnd),
      response: stripLeakedChannelMarkers(raw.slice(0, qStart) + raw.slice(qEnd + 8)),
    };
  }

  // --- Orphan </think>: LFM2.5 leaks reasoning as plain text with no opening
  // tag on first-pass replies, then closes with </think> before the answer.
  // Gemma 4's closing tag, <channel|>, is only in chats saved up to 0.1.54. ---
  for (const close of ["</think>", "<channel|>"]) {
    const orphan = raw.lastIndexOf(close);
    if (orphan !== -1) {
      return {
        thinking: raw.slice(0, orphan).replace(/^\s*thought\n/, "").trim(),
        response: stripLeakedChannelMarkers(raw.slice(orphan + close.length)),
      };
    }
  }

  // --- Otherwise: strip any stray leaked markers from the whole thing. ---
  return { thinking: "", response: stripLeakedChannelMarkers(raw) };
}

// ---------------------------------------------------------------------------
// ThinkSection — collapsible think block shown above assistant messages
// ---------------------------------------------------------------------------

function ThinkSection({
  thinking,
  defaultOpen = false,
}: {
  thinking: string;
  defaultOpen?: boolean;
}) {
  const [open, setOpen] = useState(defaultOpen);

  return (
    <div className="mb-2">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className="flex items-center gap-1.5 border-0 bg-transparent p-0 text-[12px] text-ink-faint transition-colors hover:text-ink-soft cursor-pointer"
      >
        <svg
          width="8"
          height="8"
          viewBox="0 0 8 8"
          className="transition-transform duration-base ease-spring"
          style={{ transform: open ? "rotate(90deg)" : "none" }}
        >
          <path d="M2.5 1.5L5.5 4L2.5 6.5" stroke="currentColor" strokeWidth="1.3" fill="none" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
        <span>{t("Thought for a moment")}</span>
      </button>
      {open && (
        <div className="mt-1.5 border-l border-[var(--hairline)] pl-3 text-[13px] leading-relaxed text-ink-soft whitespace-pre-wrap">
          {thinking}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// AssistantBubble — completed assistant message with optional think section
// ---------------------------------------------------------------------------

function ArtifactShell({
  title,
  label,
  children,
  action,
  panel,
  zoomable,
}: {
  title: string;
  label: string;
  children: ReactNode;
  // A drawing: opens over the whole window, zoomable (todo P0.2, Hector 11-09:
  // "maximize/zoom"; a labelled heart was too small to read in the chat).
  zoomable?: boolean;
  // Something to DO with the whole artifact, shown beside its name: saving a
  // deck, and anything later that acts on the artifact rather than its content.
  action?: ReactNode;
  // The style panel, beside the card while it is open.
  panel?: ReactNode;
}) {
  const [big, setBig] = useState(false);
  const [scale, setScale] = useState(1);
  useEffect(() => {
    if (!big) return;
    // Caught first (capture) and kept here: Escape closes the full view only, not the
    // side panel under it, which listens for Escape too.
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        e.stopPropagation();
        setBig(false);
      } else if (e.key === "+" || e.key === "=") setScale((s) => Math.min(4, s * 1.25));
      else if (e.key === "-") setScale((s) => Math.max(0.5, s / 1.25));
    };
    window.addEventListener("keydown", onKey, true);
    return () => window.removeEventListener("keydown", onKey, true);
  }, [big]);
  const zoomButton = "flex h-8 min-w-8 items-center justify-center rounded-md border border-[var(--divider)] px-2 text-[14px] text-ink hover:bg-[var(--surface-hover,rgba(0,0,0,0.04))]";
  return (
    <div className="mt-3 overflow-hidden rounded-xl border border-[var(--border-strong)] bg-[var(--surface-card)]">
      <div className="flex items-start justify-between gap-3 border-b border-[var(--divider)] px-4 py-3">
        <div className="min-w-0">
          <div className="text-[11px] uppercase tracking-[0.14em] text-ink-soft">{label}</div>
          <div className="mt-1 text-[17px] font-semibold text-ink">{title}</div>
        </div>
        {action}
      </div>
      {big &&
        createPortal(
          <div className="fixed inset-0 z-[200] flex flex-col bg-[var(--surface-card)] text-ink" role="dialog" aria-modal="true" aria-label={title}>
            <div className="flex items-center justify-between gap-3 border-b border-[var(--divider)] px-4 py-2">
              <div className="min-w-0 truncate text-[16px] font-semibold">{title}</div>
              <div className="flex items-center gap-2">
                <button type="button" className={zoomButton} aria-label={t("Zoom out")} title={t("Zoom out")} onClick={() => setScale((s) => Math.max(0.5, s / 1.25))}>−</button>
                <button type="button" className={zoomButton} aria-label={t("Actual size")} title={t("Actual size")} onClick={() => setScale(1)}>{Math.round(scale * 100)}%</button>
                <button type="button" className={zoomButton} aria-label={t("Zoom in")} title={t("Zoom in")} onClick={() => setScale((s) => Math.min(4, s * 1.25))}>+</button>
                <button type="button" className={zoomButton} aria-label={t("Close")} title={t("Close")} onClick={() => setBig(false)}>✕</button>
              </div>
            </div>
            <div className="flex-1 overflow-auto p-6">
              <div className="mx-auto [&_svg]:!max-w-none" style={{ width: `${scale * 100}%` }}>
                {children}
              </div>
            </div>
          </div>,
          document.body,
        )}
      {panel ? (
        <div className="flex">
          <div className="min-w-0 flex-1 p-4">{children}</div>
          {panel}
        </div>
      ) : zoomable ? (
        // Clicking the drawing opens it over the whole window (Hector, 13 Nov: no button).
        <div
          className="cursor-zoom-in p-4"
          role="button"
          tabIndex={0}
          aria-label={t("Enlarge")}
          title={t("Enlarge")}
          onClick={() => { setScale(1); setBig(true); }}
          onKeyDown={(e) => { if (e.key === "Enter" || e.key === " ") { e.preventDefault(); setScale(1); setBig(true); } }}
        >
          {children}
        </div>
      ) : (
        <div className="p-4">{children}</div>
      )}
    </div>
  );
}

// Real cards in the slides' looks, with the same picker: one look across a
// student's decks and cards (Hector, 2026-10-16).
function FlashcardsArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "flashcards" }> }) {
  const look = useCardLook({ kind: "flashcards", title: artifact.title, startTheme: savedDeckThemeId, rememberTheme: (id) => saveDeckThemeId(id as DeckThemeId) });
  const [choosing, setChoosing] = useState(false);
  return (
    <ArtifactShell
      title={artifact.title}
      label={t("Flashcards")}
      action={<StyleButton open={choosing} onClick={() => setChoosing((open) => !open)} />}
      panel={
        choosing && (
          <StylePanel
            themeId={look.themeId}
            onTheme={look.pickTheme}
            onTryTheme={look.tryTheme}
            onStopTrying={look.stopTrying}
            onClose={() => setChoosing(false)}
          />
        )
      }
    >
      <FlashcardDeck cards={artifact.cards} theme={deckTheme(look.shownThemeId)} />
    </ArtifactShell>
  );
}

function WorkspaceArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "workspace" }> }) {
  const [tab, setTab] = useState<"plan" | "cards" | "quiz">("plan");

  return (
    <ArtifactShell title={artifact.title} label={t("Workspace")}>
      {artifact.summary && (
        <div className="mb-3 text-[12px] leading-5 text-ink/70">
          <InlineMarkdown content={artifact.summary} />
        </div>
      )}
      <div className="mb-4 grid grid-cols-3 overflow-hidden rounded-lg border border-[var(--border)] bg-[var(--surface-card)] text-[12px]">
        {[
          ["plan", "Plan"],
          ["cards", "Cards"],
          ["quiz", "Quiz"],
        ].map(([value, label]) => (
          <button
            key={value}
            type="button"
            onClick={() => setTab(value as "plan" | "cards" | "quiz")}
            className={`px-3 py-2 transition-colors ${
              tab === value ? "bg-ink-rich text-white" : "text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink"
            }`}
          >
            {label}
          </button>
        ))}
      </div>
      {tab === "plan" && <ChecklistItems items={artifact.plan} />}
      {tab === "cards" && <FlashcardDeck cards={artifact.cards} theme={deckTheme(savedDeckThemeId())} />}
      {tab === "quiz" && <QuizDeck questions={artifact.questions} />}
    </ArtifactShell>
  );
}

// A quiz, simple and inline (Hector, 2026-11-10): see QuizDeck.
function QuizArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "quiz" }> }) {
  return (
    <ArtifactShell title={artifact.title} label={t("Quiz")}>
      <QuizDeck questions={artifact.questions} />
    </ArtifactShell>
  );
}

// Identity for a checklist's saved progress. Derived from the item TEXT rather
// than a row id, because the same list is re-parsed from the message on every
// render and never carries one. Editing the list produces a different key, which
// is right: the ticks belonged to the old list.
function checklistStorageKey(items: ChecklistItem[]): string {
  const source = items.map((item) => item.text).join("\u0000");
  let hash = 5381;
  for (let i = 0; i < source.length; i++) {
    hash = ((hash << 5) + hash + source.charCodeAt(i)) | 0;
  }
  return `greencube.checklist.${(hash >>> 0).toString(36)}.${items.length}`;
}

function ChecklistItems({ items }: { items: ChecklistItem[] }) {
  // Ticking things off only means something if the ticks survive. This state
  // used to live in the component, and MainArea is remounted on every
  // navigation — so a plan reset itself the moment you left the chat, which
  // makes a task list worse than useless.
  const storageKey = checklistStorageKey(items);
  const [checked, setChecked] = useState<Record<number, boolean>>(() => {
    const fromModel = Object.fromEntries(
      items.map((item, index) => [index, item.done === true]),
    );
    try {
      const saved = localStorage.getItem(storageKey);
      if (!saved) return fromModel;
      const parsed: unknown = JSON.parse(saved);
      // Saved ticks win over the model's `done`, which is only ever its opening
      // guess; the user's own progress is the truth.
      return Array.isArray(parsed)
        ? Object.fromEntries(items.map((_, i) => [i, parsed.includes(i)]))
        : fromModel;
    } catch {
      return fromModel;
    }
  });

  const toggle = (index: number, next: boolean) => {
    setChecked((current) => {
      const updated = { ...current, [index]: next };
      try {
        const done = Object.entries(updated)
          .filter(([, isDone]) => isDone)
          .map(([i]) => Number(i));
        if (done.length) localStorage.setItem(storageKey, JSON.stringify(done));
        else localStorage.removeItem(storageKey);
      } catch {
        /* storage unavailable — ticking still works for this session */
      }
      return updated;
    });
  };

  return (
    <div className="grid gap-2">
      {items.map((item, index) => (
        <label
          key={`${item.text}-${index}`}
          className="flex items-start gap-3 rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] px-3 py-3 text-[13px] leading-5 text-ink"
        >
          <input
            type="checkbox"
            checked={checked[index] === true}
            onChange={(event) => toggle(index, event.target.checked)}
            className="mt-1 h-4 w-4 accent-ink-rich"
          />
          <span className={checked[index] ? "text-ink-soft line-through" : ""}>
            <InlineMarkdown content={item.text} />
          </span>
        </label>
      ))}
    </div>
  );
}

// "Marcos Ruiz <marcos@x.com>" is Marcos Ruiz; a bare address stays.
function mailSenderName(from: string): string {
  const name = from.replace(/<[^>]*>/g, "").replace(/"/g, "").trim();
  return name || from;
}

// "Fri, 4 Dec 2026 10:12:00 +0100" as "4 Dec"; anything unreadable as it came.
function shortMailDate(date: string): string {
  const parsed = new Date(date);
  if (Number.isNaN(parsed.getTime())) return date.slice(0, 16);
  return parsed.toLocaleDateString(undefined, { day: "numeric", month: "short" });
}

// The emails a turn read, one square each that opens to its text (Hector, 6 Dec: "these are the two
// emails and like two squares u can open and see whats in them"), instead of a sentence naming them.
function EmailsArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "emails" }> }) {
  const [open, setOpen] = useState<number | null>(null);
  return (
    <ArtifactShell title={artifact.title} label={t("Emails")}>
      <div className="grid gap-2 sm:grid-cols-2">
        {artifact.emails.map((email, index) => {
          const isOpen = open === index;
          return (
            <div
              key={index}
              className={`rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] ${isOpen ? "sm:col-span-2" : ""}`}
            >
              <button
                type="button"
                onClick={() => setOpen(isOpen ? null : index)}
                aria-expanded={isOpen}
                className="block w-full rounded-lg px-3 py-2 text-left transition-colors hover:bg-[var(--surface-sunken)]"
              >
                <span className="flex items-baseline justify-between gap-2">
                  <span className="truncate text-[12px] font-semibold text-ink">{mailSenderName(email.from)}</span>
                  {email.date ? <span className="shrink-0 text-[11px] text-ink/50">{shortMailDate(email.date)}</span> : null}
                </span>
                <span className="mt-0.5 block truncate text-[12px] text-ink/75">{email.subject || t("(no subject)")}</span>
              </button>
              {isOpen ? (
                <div className="select-text whitespace-pre-wrap border-t border-[var(--divider)] px-3 py-2 text-[12px] leading-relaxed text-ink/80">
                  {email.text || t("(no text)")}
                </div>
              ) : null}
            </div>
          );
        })}
      </div>
    </ArtifactShell>
  );
}

function ChecklistArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "checklist" }> }) {
  return (
    <ArtifactShell title={artifact.title} label={t("Checklist")}>
      <ChecklistItems items={artifact.items} />
    </ArtifactShell>
  );
}

function TableArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "table" }> }) {
  return (
    <ArtifactShell title={artifact.title} label={t("Table")}>
      <div className="overflow-x-auto rounded-lg border border-[var(--divider)] bg-[var(--surface-card)]">
        <table className="min-w-full border-collapse text-left text-[12px]">
          <thead className="bg-[var(--surface-sunken)] text-ink">
            <tr>
              {artifact.columns.map((column) => (
                <th key={column} className="border-b border-[var(--divider)] px-3 py-2 font-semibold">
                  <InlineMarkdown content={column} />
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {artifact.rows.map((row, rowIndex) => (
              <tr key={rowIndex} className="border-b border-[var(--surface-sunken)] last:border-b-0">
                {artifact.columns.map((column, columnIndex) => (
                  <td key={`${column}-${columnIndex}`} className="px-3 py-2 align-top text-ink/75">
                    <InlineMarkdown content={row[columnIndex] ?? ""} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
    </ArtifactShell>
  );
}

function DocumentArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "document" }> }) {
  const [editing, setEditing] = useState(false);
  // The panel opens while the document is still being written, with its text
  // still empty: copying it into state once kept that empty copy, and the page
  // stayed blank after the whole document arrived (Hector, robot, 2026-10-16).
  // Follow the arriving text until the person edits it.
  const [edited, setEdited] = useState<string | null>(null);
  const text = edited ?? artifact.markdown;
  const setText = (value: string) => setEdited(value);
  // The slides' looks and picker, for documents too (Hector, 2026-10-16: they
  // looked bare in the app and in Word), but a look of their own that starts
  // Plain: a document is often handed in, and a deck's colours do not belong
  // on an essay or a letter.
  const look = useCardLook({
    kind: "document",
    title: artifact.title,
    startTheme: savedDocThemeId,
    startStyle: savedDocStyleId,
    rememberTheme: (id) => saveDocThemeId(id as DeckThemeId),
    rememberStyle: saveDocStyleId,
  });
  const [choosing, setChoosing] = useState(false);
  // The saved Word file takes the look picked, the page shows the one pointed at.
  const theme = deckTheme(look.themeId);
  const style = docStyle(look.styleId);
  const shownTheme = deckTheme(look.shownThemeId);
  const shownStyle = docStyle(look.shownStyleId);

  return (
    <ArtifactShell
      title={artifact.title}
      label={t("Document")}
      // A document saves as what it is first: a Word file. Turning it into
      // slides stays, second — it is the deck a slower machine gets, since
      // writing prose is something every engine does well and the app can turn
      // the headings into slides, so nobody is denied a PowerPoint because of
      // the computer they own. It just is no longer the only way out of an essay.
      panel={
        choosing && (
          <StylePanel
            looks={docLookOptions(look.shownThemeId as DeckThemeId)}
            lookId={look.styleId}
            themeId={look.themeId}
            onLook={look.pickStyle}
            onTheme={look.pickTheme}
            onTryLook={look.tryStyle}
            onTryTheme={look.tryTheme}
            onStopTrying={look.stopTrying}
            onClose={() => setChoosing(false)}
          />
        )
      }
      action={
        <div className="flex items-center gap-1">
          <StyleButton open={choosing} onClick={() => setChoosing((open) => !open)} />
          <SaveExportButton
            label={t("Save as Word")}
            filename={`${artifact.title || "Document"}.docx`}
            // Loaded on the click, like the PowerPoint builder: nobody pays for
            // a ZIP writer at startup for a button they may never press.
            build={async () => (await import("../lib/docx")).buildDocxBytes(artifact.title, text, theme, style)}
            disabled={!text.trim()}
          />
          <SaveToGoogleButton
            label={t("Save to Google Docs")}
            filename={`${artifact.title || "Document"}.docx`}
            kind="doc"
            build={async () => (await import("../lib/docx")).buildDocxBytes(artifact.title, text, theme, style)}
            disabled={!text.trim()}
          />
          <SavePowerPointButton
            title={artifact.title}
            slides={slidesFromMarkdown(text, artifact.title)}
            label={t("Turn into slides")}
          />
        </div>
      }
    >
      <div className="mb-2 flex justify-end">
        <button
          type="button"
          onClick={() => setEditing((value) => !value)}
          className="rounded-md px-2 py-1 text-[11px] font-medium text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink"
        >
          {editing ? t("Preview") : t("Edit")}
        </button>
      </div>
      {editing ? (
        <textarea
          value={text}
          onChange={(event) => setText(event.target.value)}
          className="min-h-[220px] w-full resize-y rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] px-3 py-3 text-[13px] leading-5 text-ink outline-none focus:border-ink"
        />
      ) : (
        // Render the document the same way the chat does — GFM + KaTeX math —
        // so headings, bold, lists, and $…$ formulas display properly instead of
        // showing raw markdown/LaTeX source. On a page in the chosen look.
        <DocumentPage title={artifact.title} markdown={text} theme={shownTheme} style={shownStyle} />
      )}
    </ArtifactShell>
  );
}

/** What a document's page shows: a stray rule or the title repeated as the
 *  first heading are left out (the page has its own title). The saved text is
 *  not touched. */
export function documentBodyForPage(title: string, markdown: string): string {
  const lines = markdown.replace(/\r\n?/g, "\n").split("\n");
  let start = 0;
  while (start < lines.length) {
    const line = lines[start].trim();
    const heading = /^#{1,6}\s+(.*)$/.exec(line) ?? /^\*\*(.+)\*\*$/.exec(line);
    if (!line || /^(-{3,}|\*{3,}|_{3,})$/.test(line)) start += 1;
    else if (heading && heading[1].trim().toLowerCase() === title.trim().toLowerCase()) start += 1;
    else break;
  }
  const body = lines.slice(start);
  // In a letter, a heading above "Dear…" is a label, not the letter (as in Word).
  if (!startsLikeALetter(title, markdown)) return body.join("\n");
  const greeting = body.findIndex((line) => isGreeting(line));
  return body.filter((line, at) => greeting < 0 || at >= greeting || !/^#{1,6}\s/.test(line.trim())).join("\n");
}

function DocumentPage({ title, markdown, theme, style = docStyle(null) }: { title: string; markdown: string; theme: DeckTheme; style?: DocStyle }) {
  const c = (hex: string) => `#${hex}`;
  // Classic keeps the app's own fonts; the other styles show the Word file's.
  const classic = style.bodyFont === null;
  return (
    <div
      className="gc-doc relative overflow-hidden rounded-xl border px-[7%] pb-[6%] pt-[5%] shadow-[0_10px_30px_-18px_rgba(0,0,0,0.35)]"
      style={
        {
          background: c(theme.background),
          borderColor: `${c(theme.soft)}2e`,
          "--doc-ink": c(theme.ink),
          "--doc-soft": c(theme.soft),
          "--doc-accent": c(theme.accent),
          "--doc-accent-deep": c(theme.accentDeep),
          ...(classic
            ? {}
            : {
                "--doc-body": cssFont(style.bodyFont ?? style.titleFont),
                "--doc-heading": cssFont(style.headingFont),
                "--doc-subheading": cssFont(style.headingFont),
              }),
        } as CSSProperties
      }
    >
      <span aria-hidden="true" className="absolute inset-y-0 left-0 w-[5px]" style={{ background: c(theme.accent) }} />
      {/* A letter has no big title, here as in the Word file. */}
      {title && !startsLikeALetter(title, markdown) && (
        <>
          <div
            className={`text-[26px] leading-[1.25] ${style.titleCenter ? "text-center" : ""}`}
            style={{
              fontFamily: classic ? "var(--serif)" : cssFont(style.titleFont),
              fontWeight: style.titleBold ? 700 : 400,
              textTransform: style.titleUpper ? "uppercase" : undefined,
              color: c(theme.ink),
            }}
          >
            {title}
          </div>
          {style.rule === "bar" && <div className="mb-[20px] mt-[10px] h-[3px] w-[56px] rounded-full" style={{ background: c(theme.accent) }} />}
          {style.rule === "thin" && <div className="mb-[20px] mt-[12px] h-px w-full" style={{ background: c(theme.accent) }} />}
          {style.rule === "double" && <div className="mb-[20px] mt-[12px] h-[5px] w-full border-y" style={{ borderColor: c(theme.ink) }} />}
          {style.rule === "none" && <div className="mb-[16px]" />}
        </>
      )}
      <Markdown content={documentBodyForPage(title, markdown)} />
    </div>
  );
}

// Turn a written document into slides. This is what lets a slow machine still
// produce a deck: writing prose is cheap and every engine does it well, while
// designing a deck costs a capable engine and is only offered to one. A heading
// starts a slide, the lines under it become its bullets.
function slidesFromMarkdown(markdown: string, fallbackTitle: string): Slide[] {
  const slides: Slide[] = [];
  let current: Slide | null = null;
  for (const rawLine of markdown.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (!line) continue;
    const heading = line.match(/^#{1,6}\s+(.*)$/);
    if (heading) {
      if (current) slides.push(current);
      current = { title: stripMarkdownInline(heading[1]), bullets: [] };
      continue;
    }
    if (!current) current = { title: fallbackTitle, bullets: [] };
    // Only a handful of points per slide. A wall of text on a slide is not a
    // slide, and the rest of the document is still there to read.
    if ((current.bullets?.length ?? 0) >= 6) continue;
    const bullet = line.replace(/^([-*+]|\d+[.)])\s+/, "");
    current.bullets?.push(stripMarkdownInline(bullet));
  }
  if (current) slides.push(current);
  return slides.filter((s) => s.title || (s.bullets?.length ?? 0) > 0).slice(0, 30);
}

// PowerPoint has no markdown renderer, so "**bold**" would appear literally.
function stripMarkdownInline(text: string): string {
  return text
    .replace(/`([^`]*)`/g, "$1")
    .replace(/\*\*([^*]*)\*\*/g, "$1")
    .replace(/(^|[^*])\*([^*]+)\*/g, "$1$2")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .trim();
}

// Save a deck to Downloads and offer to show it. Everything happens on the
// machine: the file is built in the window and written by the backend, with
// nothing uploaded anywhere.
// One save button for every file GreenCube writes out of an artifact. The
// PowerPoint button came first; Word followed, and two copies of the same
// saving/saved/failed dance would drift apart the first time one changed.
function SaveExportButton({
  label,
  filename,
  build,
  disabled = false,
}: {
  label: string;
  filename: string;
  build: () => Promise<Uint8Array>;
  disabled?: boolean;
}) {
  const [state, setState] = useState<"idle" | "saving" | "saved" | "failed">("idle");
  const [savedPath, setSavedPath] = useState<string | null>(null);

  async function save() {
    if (state === "saving" || disabled) return;
    setState("saving");
    try {
      const bytes = await build();
      const path = await invoke<string>("save_export_file", {
        filename,
        bytes: Array.from(bytes),
      });
      setSavedPath(path);
      setState("saved");
    } catch (e) {
      console.error(`Saving ${filename} failed:`, e);
      setState("failed");
    }
  }

  if (state === "saved" && savedPath) {
    return (
      <button
        type="button"
        onClick={() => void invoke("reveal_export_file", { path: savedPath }).catch(() => {})}
        title={savedPath}
        className="rounded-md px-2 py-1 text-[11px] font-medium text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink"
      >
        {t("Saved to Downloads - show me")}
      </button>
    );
  }

  return (
    <button
      type="button"
      onClick={() => void save()}
      disabled={state === "saving" || disabled}
      className="rounded-md px-2 py-1 text-[11px] font-medium text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink disabled:opacity-60"
    >
      {state === "saving"
        ? t("Building the file...")
        : state === "failed"
        ? t("Could not save - try again")
        : label}
    </button>
  );
}

/// "Save to Google Docs / Slides": the same file the Word or PowerPoint button builds, put in the
/// person's Google Drive and opened there. Shown only when Google is connected with drive.file.
function SaveToGoogleButton({
  label,
  filename,
  kind,
  build,
  disabled = false,
}: {
  label: string;
  filename: string;
  kind: "doc" | "slides";
  build: () => Promise<Uint8Array>;
  disabled?: boolean;
}) {
  const [ready, setReady] = useState(false);
  const [state, setState] = useState<"idle" | "saving" | "saved" | "failed">("idle");
  useEffect(() => {
    invoke<boolean>("google_drive_ready").then(setReady).catch(() => setReady(false));
  }, []);
  if (!ready) return null;
  async function save() {
    if (state === "saving" || disabled) return;
    setState("saving");
    try {
      const bytes = await build();
      const link = await invoke<string>("google_drive_save", { filename, kind, bytes: Array.from(bytes) });
      await invoke("open_external_url", { url: link }).catch(() => {});
      setState("saved");
    } catch (e) {
      console.error(`Saving ${filename} to Google Drive failed:`, e);
      setState("failed");
    }
  }
  return (
    <button
      type="button"
      onClick={() => void save()}
      disabled={state === "saving" || disabled}
      className="rounded-md px-2 py-1 text-[11px] font-medium text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink disabled:opacity-60"
    >
      {state === "saving" ? t("Saving to Google...") : state === "failed" ? t("Could not save - try again") : state === "saved" ? t("Saved - opened in Google") : label}
    </button>
  );
}

function SavePowerPointButton({
  title,
  slides,
  label,
  themeId,
  styleId,
}: {
  title: string;
  slides: Slide[];
  label?: string;
  themeId?: DeckThemeId;
  styleId?: DeckStyleId;
}) {
  return (
    <SaveExportButton
      label={label ?? t("Save as PowerPoint")}
      filename={`${title || "Slides"}.pptx`}
      // pptxgenjs is about a megabyte: loaded on the click, not at startup.
      build={async () => (await import("../lib/pptx")).buildPptxBytes(title, slides, themeId ?? savedDeckThemeId(), styleId ?? savedDeckStyleId())}
      disabled={slides.length === 0}
    />
  );
}

function SlidesArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "slides" }> }) {
  const look = useCardLook({
    kind: "slides",
    title: artifact.title,
    startTheme: savedDeckThemeId,
    startStyle: savedDeckStyleId,
    rememberTheme: (id) => saveDeckThemeId(id as DeckThemeId),
    rememberStyle: (id) => saveDeckStyleId(id as DeckStyleId),
  });
  const themeId = look.themeId as DeckThemeId;
  const styleId = (look.styleId ?? savedDeckStyleId()) as DeckStyleId;
  const shownStyleId = (look.shownStyleId ?? styleId) as DeckStyleId;
  const [choosing, setChoosing] = useState(false);
  useEffect(() => {
    if (look.openAsked) setChoosing(true);
  }, [look.openAsked]);
  const [editing, setEditing] = useState(false);
  // Follow the arriving slides until the person changes one (as documents do).
  const [edited, setEdited] = useState<Slide[] | null>(null);
  const slides = edited ?? artifact.slides;
  const theme = deckTheme(look.shownThemeId);
  const change = (index: number, slide: Slide | null) => {
    const next = [...slides];
    if (slide) next[index] = slide;
    else next.splice(index, 1);
    setEdited(next);
  };
  const button = (active: boolean) =>
    `rounded-md px-2 py-1 text-[11px] font-medium hover:bg-[var(--surface-sunken)] hover:text-ink ${active ? "bg-[var(--surface-sunken)] text-ink" : "text-ink-soft"}`;
  return (
    <ArtifactShell
      title={artifact.title}
      label={t("Slides")}
      panel={
        choosing && (
          <StylePanel
            looks={slideLookOptions(slides, look.shownThemeId as DeckThemeId)}
            lookId={styleId}
            themeId={themeId}
            onLook={look.pickStyle}
            onTheme={look.pickTheme}
            onTryLook={look.tryStyle}
            onTryTheme={look.tryTheme}
            onStopTrying={look.stopTrying}
            onClose={() => setChoosing(false)}
          />
        )
      }
      action={
        <div className="flex items-center gap-1">
          <StyleButton open={choosing} onClick={() => setChoosing((open) => !open)} />
          <button type="button" onClick={() => setEditing((open) => !open)} className={button(editing)}>
            {editing ? t("Done") : t("Edit")}
          </button>
          <SavePowerPointButton title={artifact.title} slides={slides} themeId={themeId} styleId={styleId} />
          <SaveToGoogleButton
            label={t("Save to Google Slides")}
            filename={`${artifact.title || "Slides"}.pptx`}
            kind="slides"
            build={async () => (await import("../lib/pptx")).buildPptxBytes(artifact.title, slides, themeId ?? savedDeckThemeId(), styleId ?? savedDeckStyleId())}
            disabled={slides.length === 0}
          />
        </div>
      }
    >
      {/* Shown as slides, in the look and layouts the saved PowerPoint gets:
          what someone sees here is what the file gives them. */}
      <div className="grid gap-4">
        {slides.map((slide, index) => (
          <div key={editing ? index : `${slide.title}-${index}`} className="grid gap-2">
            <SlideView
              scene={slideScene(slide, index, slides.length, theme, shownStyleId)}
              className="rounded-xl border border-[var(--divider)] shadow-[var(--shadow-xs)]"
            />
            {editing && <SlideEditor slide={slide} onChange={(next) => change(index, next)} />}
          </div>
        ))}
      </div>
      {editing && (
        <div className="mt-3 flex items-center gap-2">
          <button type="button" onClick={() => setEdited([...slides, { title: "", bullets: [""] }])} className={button(false)}>
            {t("+ Add a slide")}
          </button>
          {edited && (
            <button type="button" onClick={() => setEdited(null)} className={button(false)}>
              {t("Undo all changes")}
            </button>
          )}
        </div>
      )}
    </ArtifactShell>
  );
}

/** One slide's words: its title, then one point per line. The slide above
 *  redraws as they are typed, and the saved file takes them. */
function SlideEditor({ slide, onChange }: { slide: Slide; onChange: (slide: Slide | null) => void }) {
  const points = slide.bullets ?? [];
  const field = "w-full rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] px-3 py-2 text-[13px] text-ink outline-none focus:border-ink";
  return (
    <div className="grid gap-1.5 rounded-xl border border-dashed border-[var(--divider)] p-2.5">
      <input
        value={slide.title}
        onChange={(event) => onChange({ ...slide, title: event.target.value })}
        placeholder={t("Title")}
        aria-label={t("Slide title")}
        className={`${field} font-semibold`}
      />
      {points.length === 0 ? (
        <input
          value={slide.subtitle ?? ""}
          onChange={(event) => onChange({ ...slide, subtitle: event.target.value })}
          placeholder={t("Subtitle")}
          aria-label={t("Slide subtitle")}
          className={field}
        />
      ) : (
        <textarea
          value={points.join("\n")}
          onChange={(event) => onChange({ ...slide, bullets: event.target.value.split("\n") })}
          rows={Math.max(2, points.length)}
          placeholder={t("One point per line")}
          aria-label={t("Slide points, one per line")}
          className={`${field} resize-y leading-5`}
        />
      )}
      <div className="flex justify-between">
        <button
          type="button"
          onClick={() => onChange(points.length ? { ...slide, bullets: [] } : { ...slide, subtitle: undefined, bullets: [""] })}
          className="rounded-md px-1.5 py-0.5 text-[11px] text-ink-soft hover:text-ink"
        >
          {points.length ? t("Use a subtitle instead") : t("Use points instead")}
        </button>
        <button type="button" onClick={() => onChange(null)} className="rounded-md px-1.5 py-0.5 text-[11px] text-ink-soft hover:text-ink">
          {t("Remove slide")}
        </button>
      </div>
    </div>
  );
}

function TimelineArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "timeline" }> }) {
  return (
    <ArtifactShell title={artifact.title} label={t("Timeline")} zoomable>
      <div className="grid gap-3">
        {artifact.items.map((item, index) => (
          <div key={`${item.label}-${index}`} className="flex gap-3">
            <div className="flex flex-col items-center">
              <div className="mt-1 h-2.5 w-2.5 rounded-full bg-ink-rich" style={item.color ? { backgroundColor: DRAWING_COLOURS[item.color], boxShadow: `0 0 0 3px color-mix(in srgb, ${DRAWING_COLOURS[item.color]} 30%, transparent)` } : undefined} />
              {index < artifact.items.length - 1 && <div className="mt-1 h-full w-px bg-[var(--border-strong)]" />}
            </div>
            <div className="pb-3">
              <div className="text-[13px] font-semibold leading-5 text-ink" style={item.color ? { color: DRAWING_COLOURS[item.color] } : undefined}>
                <InlineMarkdown content={item.label} />
              </div>
              {item.date && <div className="text-[11px] leading-5 text-ink-soft">{item.date}</div>}
              <div className="text-[12px] leading-5 text-ink/75">
                <InlineMarkdown content={item.detail} />
              </div>
            </div>
          </div>
        ))}
      </div>
    </ArtifactShell>
  );
}

/** Tick marks at round steps (1, 2 or 5 times a power of ten). */
function graphTicks(from: number, to: number, aim = 8): number[] {
  const raw = (to - from) / aim;
  const power = Math.pow(10, Math.floor(Math.log10(raw)));
  const step = [1, 2, 5, 10].map((m) => m * power).find((s) => s >= raw) ?? power * 10;
  const ticks: number[] = [];
  // At most 60: near 1e18 a step smaller than the number's own precision
  // never moved v, and the loop froze the window (code review, 2026-10-29).
  for (let v = Math.ceil(from / step) * step; v <= to + step * 1e-9 && ticks.length < 60; v += step) {
    ticks.push(Math.abs(v) < step * 1e-9 ? 0 : Number(v.toPrecision(12)));
  }
  return ticks;
}

const GRAPH_COLOURS = ["#2f6fdf", "#d9480f", "#2b8a3e", "#ae3ec9"];

function GraphArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "graph" }> }) {
  const W = 560;
  const H = 360;
  const pad = { left: 44, right: 16, top: 14, bottom: 30 };
  const [x0, x1] = artifact.x;
  const [y0, y1] = artifact.y;
  const sx = (x: number) => pad.left + ((x - x0) / (x1 - x0)) * (W - pad.left - pad.right);
  const sy = (y: number) => H - pad.bottom - ((y - y0) / (y1 - y0)) * (H - pad.top - pad.bottom);
  const inside = (y: number) => y >= y0 - (y1 - y0) && y <= y1 + (y1 - y0);
  // A line breaks where the function has no value or leaves the frame far
  // (tan, 1/x), so no vertical stroke joins two branches.
  const paths = artifact.series.map((series) => {
    let d = "";
    let pen = false;
    for (const point of series.points) {
      if (!point || !inside(point[1])) {
        pen = false;
        continue;
      }
      d += `${pen ? "L" : "M"}${sx(point[0]).toFixed(1)},${sy(point[1]).toFixed(1)}`;
      pen = true;
    }
    return d;
  });
  // Named axes are a picture without numbers: no ticks, the names at the ends.
  const xTicks = artifact.axes ? [] : graphTicks(x0, x1);
  const yTicks = artifact.axes ? [] : graphTicks(y0, y1, 6);
  const axisY = y0 <= 0 && y1 >= 0 ? sy(0) : null;
  const axisX = x0 <= 0 && x1 >= 0 ? sx(0) : null;
  const tickLabel = (v: number) => (Math.abs(v) >= 1000 || (Math.abs(v) < 0.01 && v !== 0) ? v.toExponential(0) : String(v));
  const clipId = `graph-frame-${artifact.title.length}-${artifact.series.length}`;
  // Point labels that would overlap try below, then left; with no room the
  // dot stays and its label goes. Three marks near x = 2 printed on top of
  // each other (2026-10-29).
  const placed: { x: number; y: number; w: number }[] = [];
  const markLabels = artifact.marks
    .filter((m) => m.x >= x0 && m.x <= x1 && m.y >= y0 && m.y <= y1)
    .map((m) => {
      const w = m.label.length * 6.4;
      const cx = sx(m.x);
      const cy = sy(m.y);
      const spots = [
        { x: cx + 6, y: cy - 7 },
        { x: cx + 6, y: cy + 16 },
        { x: cx - 6 - w, y: cy - 7 },
        { x: cx - 6 - w, y: cy + 16 },
      ];
      const free = spots.find(
        (s) =>
          s.x >= 0 &&
          s.x + w <= W &&
          !placed.some((p) => s.x < p.x + p.w + 4 && p.x < s.x + w + 4 && Math.abs(s.y - p.y) < 13),
      );
      if (free) placed.push({ ...free, w });
      return { cx, cy, text: m.label, at: free };
    });
  return (
    <ArtifactShell title={artifact.title} label={t("Graph")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
          <defs>
            <clipPath id={clipId}>
              <rect x={pad.left} y={pad.top} width={W - pad.left - pad.right} height={H - pad.top - pad.bottom} />
            </clipPath>
          </defs>
          {xTicks.map((v) => (
            <g key={`x${v}`}>
              <line x1={sx(v)} x2={sx(v)} y1={pad.top} y2={H - pad.bottom} stroke="currentColor" strokeOpacity={0.08} />
              <text x={sx(v)} y={H - pad.bottom + 16} textAnchor="middle" fontSize={11} fill="currentColor" fillOpacity={0.6}>
                {tickLabel(v)}
              </text>
            </g>
          ))}
          {yTicks.map((v) => (
            <g key={`y${v}`}>
              <line x1={pad.left} x2={W - pad.right} y1={sy(v)} y2={sy(v)} stroke="currentColor" strokeOpacity={0.08} />
              <text x={pad.left - 6} y={sy(v) + 4} textAnchor="end" fontSize={11} fill="currentColor" fillOpacity={0.6}>
                {tickLabel(v)}
              </text>
            </g>
          ))}
          {axisY !== null && <line x1={pad.left} x2={W - pad.right} y1={axisY} y2={axisY} stroke="currentColor" strokeOpacity={0.55} />}
          {axisX !== null && <line x1={axisX} x2={axisX} y1={pad.top} y2={H - pad.bottom} stroke="currentColor" strokeOpacity={0.55} />}
          {artifact.axes && (
            <g fontSize={12} fill="currentColor" fillOpacity={0.75}>
              <text x={W - pad.right} y={H - pad.bottom + 18} textAnchor="end">
                {artifact.axes[0]}
              </text>
              <text transform={`translate(${pad.left - 12},${pad.top + (H - pad.top - pad.bottom) / 2}) rotate(-90)`} textAnchor="middle">
                {artifact.axes[1]}
              </text>
            </g>
          )}
          {(artifact.asymptotes ?? []).map((a, i) => {
            const vertical = a.x !== undefined;
            if (vertical ? a.x! < x0 || a.x! > x1 : a.y! < y0 || a.y! > y1) return null;
            const line = vertical
              ? { x1: sx(a.x!), x2: sx(a.x!), y1: pad.top, y2: H - pad.bottom }
              : { x1: pad.left, x2: W - pad.right, y1: sy(a.y!), y2: sy(a.y!) };
            return (
              <g key={`a${i}`}>
                <line {...line} stroke="currentColor" strokeOpacity={0.5} strokeWidth={1.3} strokeDasharray="5 4" />
                <text
                  x={vertical ? line.x1 + 5 : W - pad.right - 4}
                  y={vertical ? pad.top + 12 : line.y1 - 5}
                  textAnchor={vertical ? "start" : "end"}
                  fontSize={11}
                  fill="currentColor"
                  fillOpacity={0.7}
                  paintOrder="stroke"
                  stroke="var(--surface-card)"
                  strokeWidth={3}
                >
                  {a.label}
                </text>
              </g>
            );
          })}
          <g clipPath={`url(#${clipId})`}>
            {paths.map((d, i) => (
              <path key={i} d={d} fill="none" stroke={GRAPH_COLOURS[i % GRAPH_COLOURS.length]} strokeWidth={2.2} strokeLinejoin="round" />
            ))}
          </g>
          {markLabels.map((m, i) => (
            <g key={`m${i}`}>
              <circle cx={m.cx} cy={m.cy} r={4} fill="var(--surface-card)" stroke="currentColor" strokeWidth={1.6} />
              {m.at && (
                <text x={m.at.x} y={m.at.y} fontSize={11.5} fill="currentColor" paintOrder="stroke" stroke="var(--surface-card)" strokeWidth={3}>
                  {m.text}
                </text>
              )}
            </g>
          ))}
        </svg>
        <div className="flex flex-wrap gap-x-4 gap-y-1 px-2 pb-1 pt-1 text-[12px] text-ink/80">
          {artifact.series.map((series, i) => (
            <span key={i} className="inline-flex items-center gap-1.5">
              <span className="inline-block h-[3px] w-4 rounded" style={{ background: GRAPH_COLOURS[i % GRAPH_COLOURS.length] }} />
              <InlineMarkdown content={series.label} />
            </span>
          ))}
        </div>
      </div>
    </ArtifactShell>
  );
}

// "Sí (Devolver el dinero)", "No: rechazar", "Yes" — a branch after a question.
// "Si el producto está bien: …" is "if", not "yes": an answer stands alone or before a
// mark (robot, 2026-11-03).
// "Ruta Sí: quedarse en casa", "If no: …" name the answer too (robot, 2026-11-04).
const FLOW_ANSWER = /^(?:(?:ruta|camino|rama|opci[oó]n|path|branch|option|if|si)\s+)?(s[ií]|yes|no)(?=\s*(?:[:,.)(–-]|$))[\s:,.)(–-]*/iu;
// Two steps that say what happens if one thing, and if the other: "Si el producto está
// bien: devolver el dinero", "Si está dañado: rechazar" ran on in one line, the second
// after the first (robot, 2026-11-03).
const FLOW_IF = /^(si|if|when|cuando|en caso de)\s/iu;
const FLOW_ELSE = /^(si|if|when|cuando|en caso de|otherwise|else|de lo contrario|en caso contrario|en otro caso|sino|si no)[\s,:]/iu;

/** The steps of a flow, with each question that is followed by its yes and its no
 *  split into a branch: the question on its own row, the two answers side by side,
 *  both leading on. E2B's "¿Producto en condiciones? → Sí → No → Fin" drew Yes
 *  leading into No (robot, 2026-11-02). */
export function flowRows(steps: string[]): { rows: number[][]; answers: Map<number, string> } {
  const rows: number[][] = [];
  const answers = new Map<number, string>();
  for (let i = 0; i < steps.length; i++) {
    const yes = steps[i + 1]?.match(FLOW_ANSWER);
    const no = steps[i + 2]?.match(FLOW_ANSWER);
    const pair = yes && no && /\?\s*\)?$/.test(steps[i].trim()) && (yes[1].toLowerCase() === "no") !== (no[1].toLowerCase() === "no");
    const conditions = !pair && FLOW_IF.test(steps[i + 1] ?? "") && FLOW_ELSE.test(steps[i + 2] ?? "");
    rows.push([i]);
    if (pair || conditions) {
      // A condition says itself in its box; the arrow into it needs no word.
      answers.set(i + 1, pair ? yes[1] : "");
      answers.set(i + 2, pair ? no[1] : "");
      rows.push([i + 1, i + 2]);
      i += 2;
    }
  }
  return { rows, answers };
}

/** A free-body diagram: the object in the middle (on a ramp, a floor or a
 *  string), an arrow for each force pointing its way, its name at the tip. */
function ForcesArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "forces" }> }) {
  const W = 640;
  const H = 360;
  const ramp = artifact.surface === "ramp";
  const tilt = ramp ? (-28 * Math.PI) / 180 : 0;
  const box = 64;
  // Where the box touches its surface; the box turns about it on a ramp.
  const px = W / 2;
  const py = H / 2 + box / 2 + (ramp ? 10 : 0);
  // Unit vectors on screen (y grows downwards).
  const along = { x: Math.cos(tilt), y: Math.sin(tilt) };
  const normal = { x: Math.sin(tilt), y: -Math.cos(tilt) };
  // The box's centre, half a box out from the surface.
  const cx = px + (box / 2) * normal.x;
  const cy = py + (box / 2) * normal.y;
  const d = Math.SQRT1_2;
  const DIR: Record<string, { x: number; y: number }> = {
    up: { x: 0, y: -1 },
    down: { x: 0, y: 1 },
    left: { x: -1, y: 0 },
    right: { x: 1, y: 0 },
    "up-left": { x: -d, y: -d },
    "up-right": { x: d, y: -d },
    "down-left": { x: -d, y: d },
    "down-right": { x: d, y: d },
    normal,
    // The ramp rises to the right: up the slope is along it, down the slope back.
    "up the slope": along,
    "down the slope": { x: -along.x, y: -along.y },
  };
  const len = 110;
  const markerId = `force-arrow-${artifact.title.length}-${artifact.forces.length}`;
  const colours = ["#d9480f", "#2f6fdf", "#2b8a3e", "#ae3ec9", "#e8590c", "#1c7ed6"];
  const deg = (tilt * 180) / Math.PI;
  return (
    <ArtifactShell title={artifact.title} label={t("Forces")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="mx-auto h-auto w-full" style={{ maxWidth: W }} role="img" aria-label={artifact.title}>
          <defs>
            <marker id={markerId} viewBox="0 0 10 10" refX="8" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M0,0 L10,5 L0,10 z" fill="context-stroke" />
            </marker>
          </defs>
          {artifact.surface === "flat" && <line x1={40} x2={W - 40} y1={py} y2={py} stroke="currentColor" strokeOpacity={0.5} strokeWidth={2} />}
          {ramp && (
            // A right triangle under the box: its long side is the slope.
            <path
              d={`M${px - 200 * along.x} ${py - 200 * along.y} L${px + 200 * along.x} ${py + 200 * along.y} L${px + 200 * along.x} ${py - 200 * along.y} Z`}
              fill="var(--surface-sunken)"
              stroke="currentColor"
              strokeOpacity={0.45}
            />
          )}
          {artifact.surface === "hanging" && <line x1={px} x2={px} y1={20} y2={py - box} stroke="currentColor" strokeOpacity={0.6} strokeWidth={1.5} />}
          <g transform={`rotate(${deg} ${px} ${py})`}>
            <rect x={px - box / 2} y={py - box} width={box} height={box} rx={6} fill="color-mix(in srgb, var(--m-wisteria) 30%, var(--surface-card))" stroke="currentColor" strokeOpacity={0.55} />
            <text x={px} y={py - box / 2 + 4} textAnchor="middle" fontSize={11.5} fill="currentColor">
              {artifact.object.slice(0, 12)}
            </text>
          </g>
          {artifact.forces.map((force, i) => {
            const v = DIR[force.direction] ?? DIR.up;
            const x2 = cx + v.x * len;
            const y2 = cy + v.y * len;
            // Sideways forces name themselves above their arrow, so a long name never
            // runs off the edge ("Applied Force (F_applied" was cut, robot 2026-11-06).
            // Sideways forces name themselves past their arrow's tip, a little above
            // it: in the middle the two names met over the box (robot, 2026-11-06).
            const sideways = Math.abs(v.y) < 0.3;
            const tx = cx + v.x * (len + (sideways ? 10 : 14));
            const ty = sideways ? cy - 10 : cy + v.y * (len + 14);
            const anchor = Math.abs(v.x) < 0.3 ? "middle" : v.x > 0 ? "start" : "end";
            const colour = colours[i % colours.length];
            return (
              <g key={i}>
                <line x1={cx} y1={cy} x2={x2} y2={y2} stroke={colour} strokeWidth={3} markerEnd={`url(#${markerId})`} />
                <text x={tx} y={sideways ? ty : ty + (v.y > 0.3 ? 10 : v.y < -0.3 ? -2 : 4)} textAnchor={anchor} fontSize={12.5} fontWeight={600} fill={colour} paintOrder="stroke" stroke="var(--surface-card)" strokeWidth={3}>
                  {force.label}
                </text>
              </g>
            );
          })}
          <circle cx={cx} cy={cy} r={3.5} fill="currentColor" />
        </svg>
      </div>
    </ArtifactShell>
  );
}

/** Bars from zero, each with its value on top and its name under it; a
 *  negative value hangs below the zero line. */
function BarsArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "bars" }> }) {
  const n = artifact.bars.length;
  const W = 560;
  const H = 300;
  const pad = { left: 44, right: 12, top: 22, bottom: 48 };
  const values = artifact.bars.map((b) => b.value);
  const top = Math.max(0, ...values);
  const bottom = Math.min(0, ...values);
  const ticks = graphTicks(bottom, top === bottom ? bottom + 1 : top, 5);
  const y0 = Math.min(bottom, ticks[0] ?? bottom);
  const y1 = Math.max(top, ticks[ticks.length - 1] ?? top) || 1;
  const sy = (v: number) => H - pad.bottom - ((v - y0) / (y1 - y0)) * (H - pad.top - pad.bottom);
  const slot = (W - pad.left - pad.right) / n;
  const barW = Math.min(64, slot * 0.62);
  const shown = (v: number) => (Math.abs(v) >= 1000 ? v.toLocaleString() : String(Math.round(v * 100) / 100));
  // The axis in short form, so millions fit its margin ("00,000" was cut, robot
  // 2026-11-07); each bar still says its exact value.
  const tick = (v: number) => {
    const a = Math.abs(v);
    const short = (n: number, unit: string) => `${Number((v / n).toFixed(1))}${unit}`;
    return a >= 1e9 ? short(1e9, "B") : a >= 1e6 ? short(1e6, "M") : a >= 1e4 ? short(1e3, "k") : shown(v);
  };
  return (
    <ArtifactShell title={artifact.title} label={t("Bar chart")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
          {ticks.map((v) => (
            <g key={`t${v}`}>
              <line x1={pad.left} x2={W - pad.right} y1={sy(v)} y2={sy(v)} stroke="currentColor" strokeOpacity={v === 0 ? 0.5 : 0.08} />
              <text x={pad.left - 6} y={sy(v) + 4} textAnchor="end" fontSize={11} fill="currentColor" fillOpacity={0.6}>
                {tick(v)}
              </text>
            </g>
          ))}
          {artifact.bars.map((bar, i) => {
            const cx = pad.left + slot * (i + 0.5);
            const yTop = sy(Math.max(0, bar.value));
            const yBottom = sy(Math.min(0, bar.value));
            const tint = MAP_TINTS[i % MAP_TINTS.length];
            return (
              <g key={i}>
                <rect x={cx - barW / 2} y={yTop} width={barW} height={Math.max(1, yBottom - yTop)} rx={4} fill={`var(--m-${tint})`} stroke={`var(--m-${tint}-deep)`} strokeOpacity={0.6} />
                <text x={cx} y={bar.value >= 0 ? yTop - 5 : yBottom + 13} textAnchor="middle" fontSize={11.5} fontWeight={600} fill="currentColor">
                  {shown(bar.value)}
                </text>
                <foreignObject x={cx - slot / 2 + 2} y={H - pad.bottom + 6} width={slot - 4} height={pad.bottom - 8}>
                  <div className="text-center text-[11px] leading-[13px] text-ink/80" style={{ overflowWrap: "anywhere" }}>
                    {bar.label}
                  </div>
                </foreignObject>
              </g>
            );
          })}
        </svg>
      </div>
    </ArtifactShell>
  );
}

const MAP_TINTS = ["sage", "wisteria", "tangerine", "jasmine"];

/** Colours a person can ask for on a drawing ("pon las batallas en rojo"), by the name
 *  the app stores. Mixed into the card's own colour for fills, so they read in light and dark. */
const DRAWING_COLOURS: Record<string, string> = {
  red: "#d64545",
  orange: "#e8833a",
  yellow: "#d9a92b",
  green: "#3f9c5a",
  blue: "#3d7bd9",
  purple: "#9b59c9",
  pink: "#d6609a",
  gray: "#8a8a8a",
};

/** The colour asked for item `i` of a drawing card, if it is one the app knows. */
function colourAt(record: Record<string, unknown>, i: number): string | undefined {
  const c = Array.isArray(record.colors) ? record.colors[i] : undefined;
  return typeof c === "string" && DRAWING_COLOURS[c] ? c : undefined;
}

/** Lines a text takes in a box `chars` letters wide, word by word. */
function wrappedLines(text: string, chars: number): number {
  let lines = 1;
  let used = 0;
  for (const word of text.split(/\s+/)) {
    if (used > 0 && used + 1 + word.length > chars) {
      lines += 1;
      used = word.length;
    } else {
      used += (used > 0 ? 1 : 0) + word.length;
    }
    while (used > chars) {
      lines += 1;
      used -= chars;
    }
  }
  return lines;
}

/** A concept map: the topic in the middle, its ideas on a ring around it, a
 *  line from the middle to each. Every box is as tall as its words need. */
function MapArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "map" }> }) {
  const n = artifact.branches.length;
  const W = 640;
  const boxW = 200;
  const centreW = 170;
  const textH = (b: { label: string; points: string[] }) =>
    wrappedLines(b.label, 21) * 19 + b.points.reduce((h, p) => h + wrappedLines(`• ${p}`, 24) * 17, 0) + (b.points.length ? 6 : 0);
  const heights = artifact.branches.map((b) => textH(b) + 20);
  const tallest = Math.max(...heights);
  const centreH = wrappedLines(artifact.centre, 16) * 21 + 26;
  const rx = W / 2 - boxW / 2 - 8;
  const cx = W / 2;
  const at = (ry: number, cy: number) =>
    artifact.branches.map((_, i) => {
      const a = -Math.PI / 2 + (2 * Math.PI * i) / n;
      return { x: cx + rx * Math.cos(a), y: cy + ry * Math.sin(a) };
    });
  // Far enough down that the top and bottom ideas clear the middle, then further until no two boxes
  // touch: a tall idea box sat over the boxes beside it (Site tab's esquema of the Constitution, 1 Dec).
  const clears = (ry: number) => {
    const pts = at(ry, 0);
    const boxes = [{ x: 0 + cx, y: 0, w: centreW, h: centreH }, ...pts.map((p, i) => ({ x: p.x, y: p.y, w: boxW, h: heights[i] }))];
    for (let i = 0; i < boxes.length; i++)
      for (let j = i + 1; j < boxes.length; j++) {
        const a = boxes[i], b = boxes[j];
        if (Math.abs(a.x - b.x) < (a.w + b.w) / 2 + 8 && Math.abs(a.y - b.y) < (a.h + b.h) / 2 + 12) return false;
      }
    return true;
  };
  let ry = centreH / 2 + tallest / 2 + 40;
  for (let k = 0; k < 40 && !clears(ry); k++) ry += 16;
  const H = 2 * ry + tallest + 16;
  const cy = H / 2;
  const nodes = at(ry, cy);
  // From the middle box's edge to the idea box's edge.
  const edgeOf = (x: number, y: number, w: number, h: number, dx: number, dy: number) => {
    const sx = Math.abs(dx) > 1e-6 ? w / 2 / Math.abs(dx) : Infinity;
    const sy = Math.abs(dy) > 1e-6 ? h / 2 / Math.abs(dy) : Infinity;
    const k = Math.min(sx, sy);
    return { x: x + dx * k, y: y + dy * k };
  };
  return (
    <ArtifactShell title={artifact.title} label={t("Concept map")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="mx-auto h-auto w-full" style={{ maxWidth: W }} role="img" aria-label={artifact.title}>
          {nodes.map((node, i) => {
            const dx = node.x - cx;
            const dy = node.y - cy;
            const from = edgeOf(cx, cy, centreW, centreH, dx, dy);
            const to = edgeOf(node.x, node.y, boxW, heights[i], -dx, -dy);
            const tint = MAP_TINTS[i % MAP_TINTS.length];
            return <line key={`l${i}`} x1={from.x} y1={from.y} x2={to.x} y2={to.y} stroke={`var(--m-${tint}-deep)`} strokeOpacity={0.55} strokeWidth={2} />;
          })}
          <rect x={cx - centreW / 2} y={cy - centreH / 2} width={centreW} height={centreH} rx={centreH / 2 > 30 ? 18 : centreH / 2} fill="var(--surface-sunken)" stroke="currentColor" strokeOpacity={0.45} strokeWidth={1.6} />
          <foreignObject x={cx - centreW / 2 + 8} y={cy - centreH / 2 + 4} width={centreW - 16} height={centreH - 8}>
            <div className="flex h-full items-center justify-center text-center text-[16px] font-semibold leading-[1.3] text-ink" style={{ overflowWrap: "anywhere" }}>
              <InlineMarkdown content={artifact.centre} />
            </div>
          </foreignObject>
          {artifact.branches.map((branch, i) => {
            const node = nodes[i];
            const h = heights[i];
            const tint = MAP_TINTS[i % MAP_TINTS.length];
            return (
              <g key={`b${i}`}>
                <rect
                  x={node.x - boxW / 2}
                  y={node.y - h / 2}
                  width={boxW}
                  height={h}
                  rx={10}
                  fill={branch.color ? `color-mix(in srgb, ${DRAWING_COLOURS[branch.color]} 26%, var(--surface-card))` : `color-mix(in srgb, var(--m-${tint}) 22%, var(--surface-card))`}
                  stroke={branch.color ? DRAWING_COLOURS[branch.color] : `var(--m-${tint}-deep)`}
                  strokeOpacity={branch.color ? 0.9 : 0.5}
                  strokeWidth={branch.color ? 1.8 : 1.2}
                />
                <foreignObject x={node.x - boxW / 2 + 8} y={node.y - h / 2 + 6} width={boxW - 16} height={h - 10}>
                  <div className="flex h-full flex-col justify-center text-left text-ink" style={{ overflowWrap: "anywhere" }}>
                    <div className="text-[14.5px] font-semibold leading-[19px]" style={{ color: `var(--m-${tint}-deep)` }}>
                      <InlineMarkdown content={branch.label} />
                    </div>
                    {branch.points.map((point, k) => (
                      <div key={k} className="mt-[3px] text-[13px] leading-[17px] text-ink/80">
                        • <InlineMarkdown content={point} />
                      </div>
                    ))}
                  </div>
                </foreignObject>
              </g>
            );
          })}
        </svg>
      </div>
    </ArtifactShell>
  );
}

function FlowArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "flow" }> }) {
  const n = artifact.steps.length;
  const boxW = 150;
  // Every box tall enough for the longest step: a fourth line was cut off ("Rechazar la")
  // when boxes held three (robot, 2026-11-03).
  const perLine = Math.floor((boxW - 12) / 6.6);
  const linesFor = (text: string) => {
    let lines = 1;
    let used = 0;
    for (const word of text.split(/\s+/)) {
      if (used > 0 && used + 1 + word.length > perLine) {
        lines += 1;
        used = word.length;
      } else {
        used += (used > 0 ? 1 : 0) + word.length;
      }
      // A word longer than the box breaks onto lines of its own: "(Formalización)','Aceptación"
      // ran past the box's edge (robot, 2026-11-04).
      while (used > perLine) {
        lines += 1;
        used -= perLine;
      }
    }
    return lines;
  };
  const boxH = Math.max(54, Math.max(...artifact.steps.map((s, i) => linesFor(`${i + 1}. ${s}`))) * 14.5 + 14);
  const branched = artifact.cycle ? null : flowRows(artifact.steps);
  const hasBranch = Boolean(branched && branched.answers.size > 0);
  // A cycle sits on a ring with arrows going round; a process runs down the
  // page, two columns when it is long.
  const layout = artifact.cycle
    ? (() => {
        // Seven or eight boxes need a wider ring: the Krebs cycle's top three touched (robot, 2026-11-04).
        const W = n >= 7 ? 660 : 540;
        // Tall enough that neighbours at the top and bottom of the ring do not touch.
        const H = (n <= 4 ? 380 : n <= 6 ? 440 : n === 7 ? 480 : 590) + 2 * (boxH - 54);
        const rx = W / 2 - boxW / 2 - 12;
        const ry = H / 2 - boxH / 2 - 12;
        const nodes = artifact.steps.map((_, i) => {
          const a = -Math.PI / 2 + (2 * Math.PI * i) / n;
          return { cx: W / 2 + rx * Math.cos(a), cy: H / 2 + ry * Math.sin(a) };
        });
        return { W, H, nodes, links: nodes.map((_, i) => [i, (i + 1) % n] as const) };
      })()
    : hasBranch && branched
    ? (() => {
        // A row per step, the two answers of a question side by side.
        const W = 400;
        const gapY = 34;
        const H = branched.rows.length * boxH + (branched.rows.length - 1) * gapY + 20;
        const nodes: { cx: number; cy: number }[] = [];
        branched.rows.forEach((row, r) => {
          const cy = 10 + boxH / 2 + r * (boxH + gapY);
          row.forEach((i, k) => (nodes[i] = { cx: row.length === 2 ? (k === 0 ? 108 : 292) : W / 2, cy }));
        });
        const links: (readonly [number, number])[] = [];
        branched.rows.forEach((row, r) => {
          const next = branched.rows[r + 1];
          if (!next) return;
          // Every box of this row leads to every box of the next: a question to its two
          // answers, and both answers on to the step after them.
          for (const i of row) for (const j of next) links.push([i, j] as const);
        });
        return { W, H, nodes, links };
      })()
    : (() => {
        const columns = n > 5 ? 2 : 1;
        const perColumn = Math.ceil(n / columns);
        const W = columns === 2 ? 540 : 300;
        const gapY = 30;
        const H = perColumn * boxH + (perColumn - 1) * gapY + 20;
        const nodes = artifact.steps.map((_, i) => {
          const column = Math.floor(i / perColumn);
          const row = i % perColumn;
          return { cx: columns === 2 ? (column === 0 ? 135 : 405) : W / 2, cy: 10 + boxH / 2 + row * (boxH + gapY) };
        });
        return { W, H, nodes, links: nodes.slice(1).map((_, i) => [i, i + 1] as const) };
      })();
  // An arrow from one box's edge to the next box's edge.
  const edge = (from: { cx: number; cy: number }, to: { cx: number; cy: number }) => {
    const dx = to.cx - from.cx;
    const dy = to.cy - from.cy;
    const cut = (p: { cx: number; cy: number }, sign: number) => {
      const sx = Math.abs(dx) > 1e-6 ? boxW / 2 / Math.abs(dx) : Infinity;
      const sy = Math.abs(dy) > 1e-6 ? boxH / 2 / Math.abs(dy) : Infinity;
      const s = Math.min(sx, sy) + 0.04;
      return { x: p.cx + sign * dx * s, y: p.cy + sign * dy * s };
    };
    return { a: cut(from, 1), b: cut(to, -1) };
  };
  const markerId = `flow-arrow-${artifact.title.length}-${n}`;
  // From the foot of one column to the head of the next the arrow goes round, down the
  // gap between them: straight across, it ran over the boxes (robot, 2026-11-02).
  const elbow = (from: { cx: number; cy: number }, to: { cx: number; cy: number }) => {
    const gapX = (from.cx + boxW / 2 + to.cx - boxW / 2) / 2;
    return `M${from.cx + boxW / 2},${from.cy} H${gapX} V${to.cy} H${to.cx - boxW / 2 - 2}`;
  };
  return (
    <ArtifactShell title={artifact.title} label={artifact.cycle ? t("Cycle") : t("Flowchart")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${layout.W} ${layout.H}`} className="mx-auto h-auto w-full" style={{ maxWidth: layout.W }} role="img" aria-label={artifact.title}>
          <defs>
            <marker id={markerId} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse">
              <path d="M0,0 L10,5 L0,10 z" fill="currentColor" fillOpacity={0.7} />
            </marker>
          </defs>
          {layout.links.map(([i, j]) => {
            const from = layout.nodes[i];
            const to = layout.nodes[j];
            const line = { stroke: "currentColor", strokeOpacity: 0.55, strokeWidth: 1.6, fill: "none", markerEnd: `url(#${markerId})` };
            if (!artifact.cycle && !hasBranch && to.cx - from.cx > boxW && to.cy < from.cy) {
              return <path key={`${i}-${j}`} d={elbow(from, to)} {...line} />;
            }
            const { a, b } = edge(from, to);
            const answer = branched?.answers.get(j);
            const askedHere = answer !== undefined && branched?.answers.get(i) === undefined;
            return (
              <g key={`${i}-${j}`}>
                <line x1={a.x} y1={a.y} x2={b.x} y2={b.y} {...line} />
                {askedHere && (
                  <text x={(a.x + b.x) / 2 + (b.x < a.x ? -8 : 8)} y={(a.y + b.y) / 2 + 4} textAnchor={b.x < a.x ? "end" : "start"} fontSize={11.5} fontWeight={600} fill="currentColor" fillOpacity={0.7}>
                    {answer}
                  </text>
                )}
              </g>
            );
          })}
          {artifact.steps.map((step, i) => {
            const node = layout.nodes[i];
            // An answer's box says what happens; the arrow into it says yes or no.
            const answer = branched?.answers.get(i);
            const shown = answer ? step.replace(FLOW_ANSWER, "").replace(/\)\s*$/, "").trim() || step : step;
            const question = hasBranch && branched?.answers.get(i + 1) !== undefined && answer === undefined;
            return (
              <g key={i}>
                {(() => {
                  const colour = artifact.colors?.[i] ? DRAWING_COLOURS[artifact.colors[i] as string] : undefined;
                  return (
                    <rect
                      x={node.cx - boxW / 2}
                      y={node.cy - boxH / 2}
                      width={boxW}
                      height={boxH}
                      rx={question ? 26 : 10}
                      fill={colour ? `color-mix(in srgb, ${colour} 26%, var(--surface-card))` : question ? "var(--surface-card)" : "var(--surface-sunken)"}
                      stroke={colour ?? "currentColor"}
                      strokeOpacity={colour ? 0.9 : question ? 0.5 : 0.25}
                      strokeWidth={colour ? 1.8 : question ? 1.6 : 1}
                    />
                  );
                })()}
                <foreignObject x={node.cx - boxW / 2 + 6} y={node.cy - boxH / 2 + 4} width={boxW - 12} height={boxH - 8}>
                  <div className="flex h-full items-center justify-center text-center text-[12px] leading-[1.2] text-ink" style={{ overflowWrap: "anywhere" }}>
                    <span>
                      <span className="font-semibold text-ink/50">{i + 1}. </span>
                      {shown}
                    </span>
                  </div>
                </foreignObject>
              </g>
            );
          })}
        </svg>
      </div>
    </ArtifactShell>
  );
}

/** One circuit symbol, centred on (0, 0) and lying along the x axis, on a
 *  patch of card colour that hides the wire beneath it. */
function CircuitSymbol({ kind }: { kind: CircuitPartKind | "battery" }) {
  const stroke = { stroke: "currentColor", strokeWidth: 2, fill: "none" } as const;
  const patch = <rect x={-22} y={-16} width={44} height={32} fill="var(--surface-card)" />;
  switch (kind) {
    case "battery":
      return (
        <g>
          {patch}
          <line x1={-22} y1={0} x2={-5} y2={0} {...stroke} />
          <line x1={-5} y1={-14} x2={-5} y2={14} {...stroke} />
          <line x1={5} y1={-7} x2={5} y2={7} stroke="currentColor" strokeWidth={4} />
          <line x1={5} y1={0} x2={22} y2={0} {...stroke} />
          <text x={-12} y={-10} fontSize={10} fill="currentColor" textAnchor="middle">+</text>
        </g>
      );
    case "bulb":
      return (
        <g>
          {patch}
          <circle r={12} {...stroke} />
          <line x1={-8.5} y1={-8.5} x2={8.5} y2={8.5} {...stroke} />
          <line x1={-8.5} y1={8.5} x2={8.5} y2={-8.5} {...stroke} />
          <line x1={-22} y1={0} x2={-12} y2={0} {...stroke} />
          <line x1={12} y1={0} x2={22} y2={0} {...stroke} />
        </g>
      );
    case "resistor":
      return (
        <g>
          {patch}
          <rect x={-14} y={-6} width={28} height={12} {...stroke} />
          <line x1={-22} y1={0} x2={-14} y2={0} {...stroke} />
          <line x1={14} y1={0} x2={22} y2={0} {...stroke} />
        </g>
      );
    case "switch":
      return (
        <g>
          {patch}
          <line x1={-22} y1={0} x2={-12} y2={0} {...stroke} />
          <circle cx={-12} cy={0} r={2.5} fill="currentColor" />
          <line x1={-12} y1={0} x2={11} y2={-11} {...stroke} />
          <circle cx={12} cy={0} r={2.5} fill="currentColor" />
          <line x1={12} y1={0} x2={22} y2={0} {...stroke} />
        </g>
      );
    case "motor":
      return (
        <g>
          {patch}
          <circle r={12} {...stroke} />
          <text y={4.5} fontSize={13} fontWeight={600} fill="currentColor" textAnchor="middle">M</text>
          <line x1={-22} y1={0} x2={-12} y2={0} {...stroke} />
          <line x1={12} y1={0} x2={22} y2={0} {...stroke} />
        </g>
      );
    case "buzzer":
      return (
        <g>
          {patch}
          <path d="M-12,6 L-12,-6 A12,12 0 0 1 12,-6 L12,6 Z" {...stroke} />
          <line x1={-22} y1={0} x2={-12} y2={0} {...stroke} />
          <line x1={12} y1={0} x2={22} y2={0} {...stroke} />
        </g>
      );
    case "led":
      return (
        <g>
          {patch}
          <path d="M-8,-9 L-8,9 L8,0 Z" {...stroke} />
          <line x1={8} y1={-9} x2={8} y2={9} {...stroke} />
          <line x1={-22} y1={0} x2={-8} y2={0} {...stroke} />
          <line x1={8} y1={0} x2={22} y2={0} {...stroke} />
          <path d="M2,-12 L7,-17 M4,-17 L7,-17 L7,-14" {...stroke} strokeWidth={1.4} />
        </g>
      );
  }
}

function CircuitArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "circuit" }> }) {
  const n = artifact.parts.length;
  const label = (text: string, x: number, y: number, anchor: "middle" | "start" | "end" = "middle") => (
    <text x={x} y={y} fontSize={12} fill="currentColor" fillOpacity={0.85} textAnchor={anchor}>
      {text}
    </text>
  );
  let body: React.ReactNode;
  let W = 540;
  let H = 300;
  if (artifact.layout === "series") {
    // One loop: the battery on the left, the parts round the top and bottom.
    const [L, R, T, B] = [70, 470, 70, 230];
    const top = artifact.parts.slice(0, Math.ceil(n / 2));
    const bottom = artifact.parts.slice(Math.ceil(n / 2));
    const along = (count: number, i: number) => L + ((R - L) * (i + 1)) / (count + 1);
    body = (
      <>
        <rect x={L} y={T} width={R - L} height={B - T} fill="none" stroke="currentColor" strokeWidth={2} />
        <g transform={`translate(${L},${(T + B) / 2}) rotate(-90)`}>
          <CircuitSymbol kind="battery" />
        </g>
        {label(artifact.source, L - 28, (T + B) / 2 + 4, "end")}
        {top.map((part, i) => (
          <g key={`t${i}`}>
            <g transform={`translate(${along(top.length, i)},${T})`}>
              <CircuitSymbol kind={part.kind} />
            </g>
            {label(part.label, along(top.length, i), T - 22)}
          </g>
        ))}
        {bottom.map((part, i) => (
          <g key={`b${i}`}>
            <g transform={`translate(${along(bottom.length, bottom.length - 1 - i)},${B})`}>
              <CircuitSymbol kind={part.kind} />
            </g>
            {label(part.label, along(bottom.length, bottom.length - 1 - i), B + 32)}
          </g>
        ))}
      </>
    );
  } else {
    // Branches: the battery on the left, each part that uses power on its own
    // branch between the two rails; a switch stays on the main line, since a
    // switch on a branch of its own would short the battery when closed (E2B's
    // form put it there, 2026-10-29).
    const [L, T, B] = [70, 60, 240];
    const mainLine = artifact.parts.filter((part) => part.kind === "switch");
    const branches = artifact.parts.filter((part) => part.kind !== "switch");
    const gap = 110;
    const first = L + (mainLine.length ? 150 : 0);
    const R = first + gap * Math.max(branches.length, 1);
    W = Math.max(380, R + 110);
    body = (
      <>
        <line x1={L} y1={T} x2={R} y2={T} stroke="currentColor" strokeWidth={2} />
        <line x1={L} y1={B} x2={R} y2={B} stroke="currentColor" strokeWidth={2} />
        <line x1={L} y1={T} x2={L} y2={B} stroke="currentColor" strokeWidth={2} />
        <g transform={`translate(${L},${(T + B) / 2}) rotate(-90)`}>
          <CircuitSymbol kind="battery" />
        </g>
        {label(artifact.source, L - 28, (T + B) / 2 + 4, "end")}
        {mainLine.map((part, i) => {
          const x = L + (150 * (i + 1)) / (mainLine.length + 1);
          return (
            <g key={`s${i}`}>
              <g transform={`translate(${x},${T})`}>
                <CircuitSymbol kind={part.kind} />
              </g>
              {label(part.label, x, T - 22)}
            </g>
          );
        })}
        {branches.map((part, i) => {
          const x = first + gap * (i + 1);
          return (
            <g key={i}>
              <line x1={x} y1={T} x2={x} y2={B} stroke="currentColor" strokeWidth={2} />
              <circle cx={x} cy={T} r={3} fill="currentColor" />
              <circle cx={x} cy={B} r={3} fill="currentColor" />
              <g transform={`translate(${x},${(T + B) / 2}) rotate(90)`}>
                <CircuitSymbol kind={part.kind} />
              </g>
              {label(part.label, x + 22, (T + B) / 2 + 4, "start")}
            </g>
          );
        })}
      </>
    );
    H = 290;
  }
  return (
    <ArtifactShell title={artifact.title} label={t("Circuit")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="mx-auto h-auto w-full" style={{ maxWidth: W }} role="img" aria-label={artifact.title}>
          {body}
        </svg>
      </div>
    </ArtifactShell>
  );
}

/** Where each part sits in a template drawing, for its leader line. */
function LabelledArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "labelled" }> }) {
  const school = SCHOOL_DRAWINGS[artifact.template];
  const anchors = school.anchors;
  const W = 720;
  const H = 430;
  const top = 30;
  const known = artifact.labels.filter((l) => anchors[l.part]);
  // A drawing that numbers its parts itself lists them as a key, in its order: the solar
  // system's leader lines ran through Saturn, though "in what order" was the question
  // (robot, 2026-11-04). The rest keep a flat line from where they are.
  const key = school.key ?? [];
  const keyed = known.filter((l) => key.includes(l.part)).sort((a, b) => key.indexOf(a.part) - key.indexOf(b.part));
  if (keyed.length > 0) {
    const lined = known.filter((l) => !key.includes(l.part));
    const lineYs = lined.map((l) => anchors[l.part][1]);
    const slots = Array.from({ length: 13 }, (_, i) => 30 + i * 30).filter((y) => lineYs.every((ly) => Math.abs(y - ly) >= 22));
    return (
      <ArtifactShell title={artifact.title} label={t("Diagram")} zoomable>
        <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
          <svg viewBox={`0 0 ${W} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
            <school.draw />
            {lined.map((l) => {
              const [ax, ay] = anchors[l.part];
              return (
                <g key={l.part}>
                  <polyline points={`${ax},${ay} 500,${ay}`} fill="none" stroke="currentColor" strokeOpacity={0.55} strokeWidth={1} />
                  <circle cx={ax} cy={ay} r={2.4} fill="currentColor" />
                  <text x={506} y={ay + 4} fontSize={13} fill="currentColor">
                    {l.label}
                  </text>
                </g>
              );
            })}
            {keyed.map((l, i) => (
              <text key={l.part} x={506} y={(slots[i] ?? 30 + i * 30) + 4} fontSize={13} fill="currentColor">
                <tspan fontWeight={600}>{key.indexOf(l.part) + 1}.</tspan> {l.label}
              </text>
            ))}
          </svg>
        </div>
      </ArtifactShell>
    );
  }
  // Parts on the drawing's left are named on the left, as a textbook does: the heart's
  // venae cavae, right atrium and tricuspid valve drew their lines across the whole heart
  // to a column on the right (review of the robot's answers, 2026-11-04). Each side's
  // labels sit near the height of their parts.
  const leftSide = known.filter((l) => anchors[l.part][0] < 170);
  const rightSide = known.filter((l) => anchors[l.part][0] >= 170);
  if (leftSide.length >= 2 && rightSide.length >= 2) {
    const LEFT = Math.min(230, Math.max(120, Math.max(...leftSide.map((l) => l.label.length)) * 7 + 30));
    const column = (items: typeof known, endX: number) => {
      const ys = items.map((l) => anchors[l.part][1]);
      const span = Math.min(H - 2 * top, Math.max((items.length - 1) * 28, Math.max(...ys) - Math.min(...ys)));
      const start = Math.min(Math.max((Math.min(...ys) + Math.max(...ys)) / 2 - span / 2, top), H - top - span);
      const gap = items.length > 1 ? span / (items.length - 1) : 0;
      return uncrossed(items, (l) => [anchors[l.part][0] + LEFT, anchors[l.part][1]], endX, (i) => start + gap * i).map((l, i) => ({ l, ly: start + gap * i }));
    };
    const left = column(leftSide, LEFT - 4);
    const right = column(rightSide, LEFT + 490);
    return (
      <ArtifactShell title={artifact.title} label={t("Diagram")} zoomable>
        <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
          <svg viewBox={`0 0 ${W + LEFT} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
            <g transform={`translate(${LEFT},0)`}>
              <school.draw />
            </g>
            {left.map(({ l, ly }) => {
              const [ax, ay] = anchors[l.part];
              return (
                <g key={l.part}>
                  <polyline points={`${ax + LEFT},${ay} ${LEFT - 4},${ly} ${LEFT - 14},${ly}`} fill="none" stroke="currentColor" strokeOpacity={0.55} strokeWidth={1} />
                  <circle cx={ax + LEFT} cy={ay} r={2.4} fill="currentColor" />
                  <text x={LEFT - 20} y={ly + 4} fontSize={13} fill="currentColor" textAnchor="end">
                    {l.label}
                  </text>
                </g>
              );
            })}
            {right.map(({ l, ly }) => {
              const [ax, ay] = anchors[l.part];
              return (
                <g key={l.part}>
                  <polyline points={`${ax + LEFT},${ay} ${LEFT + 490},${ly} ${LEFT + 500},${ly}`} fill="none" stroke="currentColor" strokeOpacity={0.55} strokeWidth={1} />
                  <circle cx={ax + LEFT} cy={ay} r={2.4} fill="currentColor" />
                  <text x={LEFT + 506} y={ly + 4} fontSize={13} fill="currentColor">
                    {l.label}
                  </text>
                </g>
              );
            })}
          </svg>
        </div>
      </ArtifactShell>
    );
  }
  const step = (H - 2 * top) / Math.max(known.length - 1, 1);
  // Labels in a column on the right, each on the line that crosses no other.
  const shown = uncrossed(known, (l) => anchors[l.part], 490, (i) => top + step * i);
  return (
    <ArtifactShell title={artifact.title} label={t("Diagram")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
          <school.draw />
          {shown.map((l, i) => {
            const [ax, ay] = anchors[l.part];
            const ly = top + step * i;
            return (
              <g key={l.part}>
                <polyline points={`${ax},${ay} 490,${ly} 500,${ly}`} fill="none" stroke="currentColor" strokeOpacity={0.55} strokeWidth={1} />
                <circle cx={ax} cy={ay} r={2.4} fill="currentColor" />
                <text x={506} y={ly + 4} fontSize={13} fill="currentColor">
                  {l.label}
                </text>
              </g>
            );
          })}
        </svg>
      </div>
    </ArtifactShell>
  );
}

function AtomArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "atom" }> }) {
  const W = 560;
  const H = 400;
  const cx = 220;
  const cy = 200;
  const ring = (i: number) => 58 + i * 40;
  const electrons = artifact.shells.reduce((a, b) => a + b, 0);
  return (
    <ArtifactShell title={artifact.title} label={t("Atom")} zoomable>
      <div className="rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2 text-ink">
        <svg viewBox={`0 0 ${W} ${H}`} className="h-auto w-full" role="img" aria-label={artifact.title}>
          {artifact.shells.map((count, i) => (
            <g key={i}>
              <circle cx={cx} cy={cy} r={ring(i)} fill="none" stroke="currentColor" strokeOpacity={0.35} strokeWidth={1.4} />
              {Array.from({ length: count }, (_, k) => {
                const a = -Math.PI / 2 + (2 * Math.PI * k) / count + i * 0.35;
                return <circle key={k} cx={cx + ring(i) * Math.cos(a)} cy={cy + ring(i) * Math.sin(a)} r={6} fill="#2f6fdf" stroke="var(--surface-card)" strokeWidth={1.5} />;
              })}
              <text x={cx + ring(i) * Math.cos(Math.PI / 4) + 8} y={cy - ring(i) * Math.sin(Math.PI / 4) - 6} fontSize={12} fill="currentColor" fillOpacity={0.7}>
                {count}
              </text>
            </g>
          ))}
          <circle cx={cx} cy={cy} r={34} fill="#f4d3c4" stroke="#c4683a" strokeWidth={2} />
          <text x={cx} y={cy - 3} fontSize={13} fontWeight={600} fill="#7a2f12" textAnchor="middle">
            {artifact.protons} p⁺
          </text>
          <text x={cx} y={cy + 14} fontSize={13} fontWeight={600} fill="#7a2f12" textAnchor="middle">
            {artifact.neutrons} n⁰
          </text>
          <g transform={`translate(${W - 170},70)`}>
            <text fontSize={30} fontWeight={700} fill="currentColor">
              {artifact.symbol}
            </text>
            <text y={24} fontSize={14} fill="currentColor" fillOpacity={0.8}>
              {artifact.element}
            </text>
            <text y={60} fontSize={13} fill="currentColor">
              {artifact.protons} {artifact.words.protons}
            </text>
            <text y={80} fontSize={13} fill="currentColor">
              {artifact.neutrons} {artifact.words.neutrons}
            </text>
            <text y={100} fontSize={13} fill="#2f6fdf">
              {electrons} {artifact.words.electrons}
            </text>
            <text y={128} fontSize={12} fill="currentColor" fillOpacity={0.7}>
              {artifact.shells.join(" · ")}
            </text>
          </g>
        </svg>
      </div>
    </ArtifactShell>
  );
}

export function ChatArtifactView({ artifact }: { artifact: ChatArtifact }) {
  switch (artifact.type) {
    case "workspace":
      return <WorkspaceArtifact artifact={artifact} />;
    case "flashcards":
      return <FlashcardsArtifact artifact={artifact} />;
    case "quiz":
      return <QuizArtifact artifact={artifact} />;
    case "checklist":
      return <ChecklistArtifact artifact={artifact} />;
    case "emails":
      return <EmailsArtifact artifact={artifact} />;
    case "table":
      return <TableArtifact artifact={artifact} />;
    case "graph":
      return <GraphArtifact artifact={artifact} />;
    case "flow":
      return <FlowArtifact artifact={artifact} />;
    case "map":
      return <MapArtifact artifact={artifact} />;
    case "bars":
      return <BarsArtifact artifact={artifact} />;
    case "forces":
      return <ForcesArtifact artifact={artifact} />;
    case "circuit":
      return <CircuitArtifact artifact={artifact} />;
    case "labelled":
      return <LabelledArtifact artifact={artifact} />;
    case "atom":
      return <AtomArtifact artifact={artifact} />;
    case "document":
      return <DocumentArtifact artifact={artifact} />;
    case "slides":
      return <SlidesArtifact artifact={artifact} />;
    case "timeline":
      return <TimelineArtifact artifact={artifact} />;
    case "webpage":
      return <WebpageArtifact artifact={artifact} />;
  }
}

// A model-written web page, rendered in a SANDBOXED iframe: allow-scripts (so
// its own JS runs — flip cards, etc.) but NOT allow-same-origin, so it gets an
// opaque origin and can't touch the app, its storage, or the network. Combined
// with the offline/no-external-URL generation, this is safe to render.
// The system prompt ASKS the model to keep a page fully offline ("NEVER link or
// import any external file, font, image URL, script, or stylesheet"). A prompt is
// a request; this is the enforcement. Without it the sandbox stops the page
// touching the app — no allow-same-origin means an opaque origin, so no reach into
// the parent DOM or window.__TAURI__ — but it does NOT stop the NETWORK: a plain
// <img src="https://…"> or fetch() from a generated page went out fine (verified).
//
// That matters here more than in most apps, because pages get built FROM the
// user's own documents: text they paste can steer what the model writes, so a
// poisoned document could have a page beacon their work out of a local-first
// product without the user choosing a network route.
//
// default-src 'none' kills fetch/XHR/websocket/media and any remote subresource;
// inline script+style and data: images/fonts are what a self-contained page
// legitimately needs, and nothing more.
const ARTIFACT_CSP =
  "default-src 'none'; " +
  "script-src 'unsafe-inline'; " +
  "style-src 'unsafe-inline'; " +
  "img-src data:; " +
  "font-src data:; " +
  "form-action 'none'; " +
  "base-uri 'none'";

// Inline LaTeX a rendered page has no way to display. Only the handful that
// actually turn up in study material — this is a repair, not a TeX engine.
const LATEX_SYMBOLS: Record<string, string> = {
  rightarrow: "→",
  to: "→",
  leftarrow: "←",
  leftrightarrow: "↔",
  Rightarrow: "⇒",
  times: "×",
  cdot: "·",
  approx: "≈",
  neq: "≠",
  leq: "≤",
  geq: "≥",
  pm: "±",
  degree: "°",
  alpha: "α",
  beta: "β",
  delta: "δ",
  Delta: "Δ",
};

// Repair one run of markup that is NOT inside <style>/<script>.
function repairTextRun(chunk: string): string {
  return (
    chunk
      // $\rightarrow$ -> →. Guarded on an actual backslash command so prose
      // about money ("$5 to $10") is never touched. The model doubles the
      // backslash when it writes LaTeX into HTML, so accept one or two.
      .replace(/\$([^$<>\n]{1,160}?)\$/g, (full: string, inner: string) => {
        if (!/\\[A-Za-z]/.test(inner)) return full;
        return inner
          .replace(
            /\\\\?([A-Za-z]+)/g,
            (whole: string, name: string) => LATEX_SYMBOLS[name] ?? whole
          )
          .trim();
      })
      // **bold** -> <strong>. Bounded and tag-free so it can't span markup.
      .replace(/\*\*([^*<>\n]{1,200}?)\*\*/g, "<strong>$1</strong>")
  );
}

/// Repair the two malformed shapes small models reliably emit inside a page:
/// leaked Markdown/LaTeX (`**Evaporation:**`, `$\rightarrow$`) and CSS with a
/// dropped paren (`var(--primary-blue;`). Both were observed verbatim in a
/// stored artifact. Prompting doesn't stop this at 4B, so we fix the output the
/// same way we already close an unterminated page block — repair it rather than
/// ship a broken page. Keyed on the malformed shapes, so it holds for any engine.
function repairModelHtml(html: string): string {
  // Unambiguous CSS typo — invalid either way, so this can't break a good page.
  const out = html.replace(/var\(\s*(--[\w-]+)\s*;/g, "var($1);");

  // Leave <style>/<script> bodies alone: `**` and `$…$` can be legitimate there.
  const protectedBlocks = /<(style|script)\b[^>]*>[\s\S]*?<\/\1>/gi;
  let result = "";
  let cursor = 0;
  let match: RegExpExecArray | null;
  while ((match = protectedBlocks.exec(out)) !== null) {
    result += repairTextRun(out.slice(cursor, match.index)) + match[0];
    cursor = match.index + match[0].length;
  }
  return result + repairTextRun(out.slice(cursor));
}

/// Put the policy at the very top of <head> so it governs everything after it.
/// Falls back to prefixing the document when the model skipped <head>/<html>,
/// because a page with no CSP is exactly the case this exists to stop.
/// Also repairs the model's malformed output — every rendered page funnels
/// through here, so neither concern can be forgotten at a call site.
// A page's Copy button: the clipboard API is refused inside the frame, so a refusal
// falls back to the copy command, which works there. Dead "Copy Password" and "Copy to
// Clipboard" on E4B and Qwen pages (robot, 2026-11-02).
const COPY_HELPER =
  "<script>(function(){function viaCommand(t){var a=document.createElement('textarea');a.value=String(t);a.setAttribute('readonly','');a.style.cssText='position:fixed;top:0;left:0;opacity:0';(document.body||document.documentElement).appendChild(a);a.select();var ok=false;try{ok=document.execCommand('copy')}catch(e){}a.remove();return ok?Promise.resolve():Promise.reject(new DOMException('Copy failed','NotAllowedError'))}var c=navigator.clipboard;try{if(c&&c.writeText){var own=c.writeText.bind(c);c.writeText=function(t){return own(t).catch(function(){return viaCommand(t)})}}else{Object.defineProperty(navigator,'clipboard',{configurable:true,value:{writeText:viaCommand}})}}catch(e){}})();</script>";

function withArtifactCsp(rawHtml: string): string {
  // Formulas the engine wrote as LaTeX are drawn as maths (raw "\oplus" on a
  // parity page, 2026-10-23).
  const html = renderMathInHtml(repairModelHtml(rawHtml));
  const meta = `<meta http-equiv="Content-Security-Policy" content="${ARTIFACT_CSP}">${COPY_HELPER}`;
  const head = html.match(/<head[^>]*>/i);
  if (head?.index !== undefined) {
    const at = head.index + head[0].length;
    return html.slice(0, at) + meta + html.slice(at);
  }
  const htmlTag = html.match(/<html[^>]*>/i);
  if (htmlTag?.index !== undefined) {
    const at = htmlTag.index + htmlTag[0].length;
    return html.slice(0, at) + `<head>${meta}</head>` + html.slice(at);
  }
  return meta + html;
}

function WebpageArtifact({ artifact }: { artifact: Extract<ChatArtifact, { type: "webpage" }> }) {
  const [showCode, setShowCode] = useState(false);
  const seg = (active: boolean) =>
    `rounded-md px-2.5 py-[3px] text-[11px] font-medium transition-all duration-fast ${
      active
        ? "bg-[var(--surface-card)] text-ink shadow-[var(--shadow-xs)]"
        : "text-ink-soft hover:text-ink"
    }`;
  return (
    <div className="flex h-full min-h-[420px] flex-col">
      <div className="mb-2 flex items-center justify-end">
        <div className="flex gap-0.5 rounded-lg border border-[var(--hairline)] bg-[var(--surface-sunken)] p-0.5">
          <button type="button" onClick={() => setShowCode(false)} className={seg(!showCode)}>
            {t("Preview")}
          </button>
          <button type="button" onClick={() => setShowCode(true)} className={seg(showCode)}>
            {t("Code")}
          </button>
        </div>
      </div>
      {showCode ? (
        <pre className="no-scrollbar flex-1 overflow-auto rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] p-3 text-[11.5px] leading-relaxed text-ink-soft">
          <code>{artifact.html}</code>
        </pre>
      ) : (
        <iframe
          title={artifact.title}
          // Forms too: a blocked submit fired no event, so every Send in a page was a dead
          // button (robot, 2026-11-02). The page's CSP still has form-action 'none'.
          sandbox="allow-scripts allow-forms"
          allow="clipboard-write"
          srcDoc={withArtifactCsp(artifact.html)}
          className="flex-1 w-full rounded-xl border border-[var(--hairline)] bg-white"
        />
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Artifact panel — Claude-style "click the card → opens in a side canvas".
// The chat stays calm: messages show a compact ArtifactCard; the full artifact
// renders in ArtifactPanel on the right. ChatArtifactView is reused verbatim,
// so every existing artifact type works in the panel for free.
// ---------------------------------------------------------------------------

/** English names; shown through t(). */
export const ARTIFACT_TYPE_LABEL: Record<ChatArtifact["type"], string> = {
  workspace: msg("Workspace"),
  flashcards: msg("Flashcards"),
  quiz: msg("Quiz"),
  checklist: msg("Checklist"),
  table: msg("Table"),
  graph: msg("Graph"),
  flow: msg("Flowchart"),
  map: msg("Concept map"),
  bars: msg("Bar chart"),
  forces: msg("Forces"),
  circuit: msg("Circuit"),
  labelled: msg("Diagram"),
  atom: msg("Atom"),
  document: msg("Document"),
  slides: msg("Slides"),
  timeline: msg("Timeline"),
  webpage: msg("Web page"),
  emails: msg("Emails"),
};

/** Each kind of card wears its own pastel from the site and its own icon, so
 *  a study guide, a quiz and a deck look like what they are at a glance. */
const ARTIFACT_LOOK: Record<ChatArtifact["type"], { pastel: string; Icon: typeof FileText }> = {
  document: { pastel: "sage", Icon: FileText },
  flashcards: { pastel: "tangerine", Icon: Layers },
  quiz: { pastel: "wisteria", Icon: CircleHelp },
  slides: { pastel: "jasmine", Icon: Presentation },
  table: { pastel: "wisteria", Icon: Table2 },
  graph: { pastel: "sage", Icon: ChartSpline },
  flow: { pastel: "tangerine", Icon: Workflow },
  map: { pastel: "wisteria", Icon: Workflow },
  bars: { pastel: "sage", Icon: ChartSpline },
  forces: { pastel: "tangerine", Icon: Zap },
  circuit: { pastel: "jasmine", Icon: Zap },
  labelled: { pastel: "sage", Icon: Microscope },
  atom: { pastel: "wisteria", Icon: Atom },
  timeline: { pastel: "tangerine", Icon: CalendarRange },
  checklist: { pastel: "sage", Icon: ListChecks },
  webpage: { pastel: "wisteria", Icon: Globe },
  workspace: { pastel: "jasmine", Icon: LayoutGrid },
  emails: { pastel: "sage", Icon: Mail },
};

function artifactSubtitle(artifact: ChatArtifact): string {
  const cards = (n: number) => (n === 1 ? t("1 card") : t("{count} cards", { count: n }));
  const questions = (n: number) => (n === 1 ? t("1 question") : t("{count} questions", { count: n }));
  switch (artifact.type) {
    case "workspace":
      return `${cards(artifact.cards.length)} · ${questions(artifact.questions.length)}`;
    case "flashcards":
      return cards(artifact.cards.length);
    case "quiz":
      return questions(artifact.questions.length);
    case "checklist":
      return artifact.items.length === 1 ? t("1 item") : t("{count} items", { count: artifact.items.length });
    case "emails":
      return artifact.emails.length === 1 ? t("1 email") : t("{count} emails", { count: artifact.emails.length });
    case "table":
      return artifact.rows.length === 1 ? t("1 row") : t("{count} rows", { count: artifact.rows.length });
    case "graph":
      return artifact.series.map((s) => s.label).join(" · ");
    case "flow":
      return artifact.steps.length === 1 ? t("1 step") : t("{count} steps", { count: artifact.steps.length });
    case "map":
      return artifact.branches.map((b) => b.label).join(" · ");
    case "bars":
      return artifact.bars.map((b) => b.label).join(" · ");
    case "forces":
      return artifact.forces.map((f) => f.label).join(" · ");
    case "circuit":
      return artifact.parts.map((part) => part.label).join(" · ");
    case "labelled":
      return artifact.labels.length === 1 ? t("1 part labelled") : t("{count} parts labelled", { count: artifact.labels.length });
    case "atom":
      return `${artifact.symbol} · ${artifact.shells.join("-")}`;
    case "document":
      return t("Document");
    case "slides":
      return artifact.slides.length === 1
        ? t("1 slide - saves as PowerPoint")
        : t("{count} slides - saves as PowerPoint", { count: artifact.slides.length });
    case "timeline":
      return artifact.items.length === 1 ? t("1 event") : t("{count} events", { count: artifact.items.length });
    case "webpage":
      return t("Interactive · opens in the canvas");
  }
}

/** A drawing sits in the reply itself, where the student is reading; cards to
 *  work with (decks, quizzes, documents, tables, pages) open in the side canvas
 *  (Hector, 2026-11-05: "diagrams ... inline with the chat, not as an artifact"). */
// Emails too: one square per email in the chat, not one "8 emails" card to open (Hector, 6 Dec: "two squares u can open").
const DRAWN_IN_REPLY = new Set<ChatArtifact["type"]>(["graph", "flow", "circuit", "labelled", "atom", "timeline", "map", "bars", "forces", "emails"]);
/** Writing shown in the chat itself: a document nobody asked to be a file. */
export const isInlineDocument = (artifact: ChatArtifact) => artifact.type === "document" && artifact.file !== true;
export const isDrawnInReply = (artifact: ChatArtifact) => DRAWN_IN_REPLY.has(artifact.type) || isInlineDocument(artifact);

/** A document shown as text in the reply: the essay, letter or list itself, then "Make it a document"
 *  (opens it as a document, to save as Word or print) and Copy. */
function InlineDocument({ artifact, onMakeDocument }: { artifact: Extract<ChatArtifact, { type: "document" }>; onMakeDocument?: () => void }) {
  return (
    <div className="mt-1">
      <Markdown content={artifact.markdown} svgPictures />
      <div className="mt-2 flex items-center gap-2">
        {onMakeDocument && (
          <button
            type="button"
            onClick={onMakeDocument}
            className="inline-flex items-center gap-1.5 rounded-lg border-0 px-2.5 py-1 text-[12px] font-medium cursor-pointer transition-all duration-base bg-[var(--surface-sunken)] text-ink-soft hover:bg-[var(--accent-tint)] hover:text-[var(--accent-strong)]"
          >
            {t("Make it a document")}
          </button>
        )}
        <CopyReplyButton text={artifact.markdown} />
      </div>
    </div>
  );
}

function ArtifactCard({
  artifact,
  isOpen,
  onOpen,
}: {
  artifact: ChatArtifact;
  isOpen: boolean;
  onOpen: () => void;
}) {
  const look = ARTIFACT_LOOK[artifact.type] ?? ARTIFACT_LOOK.document;
  const Icon = look.Icon;
  return (
    <button
      type="button"
      onClick={onOpen}
      style={{ "--tint": `var(--m-${look.pastel})`, "--tint-deep": `var(--m-${look.pastel}-deep)` } as CSSProperties}
      className={`gc-artifact-card group mt-3 flex w-full items-center gap-3 rounded-xl border px-4 py-3 text-left transition-all duration-base ease-spring hover:-translate-y-px hover:shadow-[0_6px_18px_-8px_rgba(0,0,0,0.18)] animate-fade-up ${
        isOpen ? "border-[var(--tint-deep)] shadow-[0_0_0_3px_color-mix(in_srgb,var(--tint)_25%,transparent)]" : "border-[var(--border-strong)]"
      }`}
    >
      <span className="gc-artifact-icon flex h-10 w-10 shrink-0 items-center justify-center rounded-xl">
        <Icon size={19} strokeWidth={1.9} />
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-[10px] uppercase tracking-[0.14em] text-ink-soft">
          {t(ARTIFACT_TYPE_LABEL[artifact.type])}
        </span>
        <span className="block truncate text-[14px] font-semibold leading-5 text-ink">
          {artifact.title}
        </span>
        <span className="block truncate text-[11px] leading-4 text-ink-soft">
          {artifactSubtitle(artifact)}
        </span>
      </span>
      <span
        className={`flex shrink-0 items-center gap-1 text-[12px] font-medium transition-colors ${
          isOpen ? "text-[var(--accent-strong)]" : "text-ink-soft group-hover:text-ink"
        }`}
      >
        {isOpen ? t("Viewing") : t("Open")}
        <svg width="14" height="14" viewBox="0 0 24 24" fill="none">
          <path d="M9 6l6 6-6 6" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </span>
    </button>
  );
}

// A web page whose block never closed — the reply was cut off (token cap) or
// the user hit Stop. Honest about it rather than blanking or faking a finished
// card: no "Open" affordance, because there's nothing complete to open.
function IncompleteWebpageCard({ title }: { title: string }) {
  return (
    <div className="mt-3 flex w-full items-center gap-3 rounded-xl border border-dashed border-[var(--border-strong)] bg-[var(--surface-sunken)] px-4 py-3 text-left">
      <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-lg bg-[var(--surface-card)] text-ink-soft">
        <svg width="17" height="17" viewBox="0 0 24 24" fill="none">
          <path d="M12 8v5" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" />
          <circle cx="12" cy="16.5" r="1" fill="currentColor" />
          <rect x="3" y="4" width="18" height="16" rx="2" stroke="currentColor" strokeWidth="1.7" />
        </svg>
      </span>
      <span className="min-w-0 flex-1">
        <span className="block text-[10px] uppercase tracking-[0.14em] text-ink-soft">
          {t("Web page")}
        </span>
        <span className="block truncate text-[14px] font-semibold leading-5 text-ink">
          {title}
        </span>
        <span className="block text-[11px] leading-4 text-ink-soft">
          {t("Couldn't finish this one — ask me to try again.")}
        </span>
      </span>
    </div>
  );
}

const ARTIFACT_MIN_WIDTH = 360;
const ARTIFACT_WIDTH_KEY = "gc_artifact_width";
/** The chat column never gets narrower than this beside an open card. */
const CHAT_MIN_WIDTH = 520;

function ArtifactPanel({
  artifact,
  onClose,
  width,
  onWidthChange,
  onShownWidth,
}: {
  artifact: ChatArtifact;
  onClose: () => void;
  width: number;
  onWidthChange: (w: number) => void;
  // The width it really takes on screen: a width saved in a bigger window is capped
  // by CSS, and the Online switch placed by the saved one sat over the chat's text
  // ("Offline" on a card title, robot screenshot, 12 Nov).
  onShownWidth?: (w: number) => void;
}) {
  const asideRef = useRef<HTMLElement>(null);
  useEffect(() => {
    const el = asideRef.current;
    if (!el || !onShownWidth) return;
    const observer = new ResizeObserver((entries) => {
      const w = entries[0]?.contentRect.width;
      if (w) onShownWidth(Math.round(w));
    });
    observer.observe(el);
    onShownWidth(Math.round(el.getBoundingClientRect().width));
    return () => observer.disconnect();
  }, [onShownWidth]);
  const liveWidth = useRef(width);
  const [dragging, setDragging] = useState(false);

  // Clicking away closes it: the panel is something you look at, not a mode you
  // have to dismiss. On mousedown rather than click, so opening a DIFFERENT
  // artifact closes this one first and then opens that one, instead of the two
  // fighting. A click inside the panel, including the resize handle, is not away.
  // The chat stays usable beside an open card (Hector, 11-11: scroll, read and
  // select text on the left while the card is open). It closes with its X or
  // Escape, not with every click in the chat.
  useEffect(() => {
    function closeOnEscape(event: KeyboardEvent) {
      if (event.key === "Escape") onClose();
    }
    document.addEventListener("keydown", closeOnEscape);
    return () => document.removeEventListener("keydown", closeOnEscape);
  }, [onClose]);

  // Buttery resize, no glitches. Two past causes of jitter, both fixed here:
  // (1) the iframe swallowed pointermove the moment the cursor crossed it —
  //     setPointerCapture routes every event to the handle for the whole drag,
  //     and the body gets pointer-events-none as a second seatbelt;
  // (2) pushing width through React state re-rendered the entire chat tree on
  //     every pixel — during the drag the width is set imperatively on the
  //     <aside> and only COMMITTED to state + localStorage on release.
  // The chat keeps CHAT_MIN_WIDTH beside the panel, measured inside the main
  // area (the sidebar is not the chat's): dragged wide, the chat shrank to one
  // word per line and everything glitched (Hector, 11-10).
  function clampWidth(clientX: number): number {
    const room = asideRef.current?.parentElement?.clientWidth ?? window.innerWidth;
    const maxWidth = Math.max(ARTIFACT_MIN_WIDTH, room - CHAT_MIN_WIDTH);
    return Math.min(Math.max(window.innerWidth - clientX, ARTIFACT_MIN_WIDTH), maxWidth);
  }
  function beginDrag(e: React.PointerEvent<HTMLDivElement>) {
    e.currentTarget.setPointerCapture(e.pointerId);
    setDragging(true);
    document.body.style.cursor = "col-resize";
    document.body.style.userSelect = "none";
    e.preventDefault();
  }
  function moveDrag(e: React.PointerEvent<HTMLDivElement>) {
    if (!dragging) return;
    const next = clampWidth(e.clientX);
    liveWidth.current = next;
    if (asideRef.current) asideRef.current.style.width = `${next}px`;
  }
  function endDrag(e: React.PointerEvent<HTMLDivElement>) {
    if (!dragging) return;
    e.currentTarget.releasePointerCapture(e.pointerId);
    setDragging(false);
    document.body.style.cursor = "";
    document.body.style.userSelect = "";
    onWidthChange(liveWidth.current);
  }

  const isWebpage = artifact.type === "webpage";

  return (
    <aside
      ref={asideRef}
      className="animate-canvas-in relative flex shrink-0 flex-col border-l border-[var(--hairline)] bg-[var(--surface-card)]"
      // The drag keeps 420px for the chat, but a width saved in a bigger window
      // (or an earlier session) came back as it was and pushed the panel's own
      // buttons past the right edge (robot, 2026-10-23). Same limit, always.
      style={{ width, maxWidth: `max(${ARTIFACT_MIN_WIDTH}px, calc(100% - ${CHAT_MIN_WIDTH}px))` }}
    >
      <div
        role="separator"
        aria-orientation="vertical"
        aria-label={t("Resize artifact panel")}
        title={t("Drag to resize · double-click to reset")}
        onPointerDown={beginDrag}
        onPointerMove={moveDrag}
        onPointerUp={endDrag}
        onPointerCancel={endDrag}
        onDoubleClick={() => onWidthChange(520)}
        className="group/handle absolute left-0 top-0 z-20 h-full w-3 -translate-x-1/2 cursor-col-resize touch-none"
      >
        <span
          className={`absolute left-1/2 top-0 h-full -translate-x-1/2 transition-all duration-fast ${
            dragging
              ? "w-[3px] bg-[var(--accent)]"
              : "w-px bg-transparent group-hover/handle:w-[3px] group-hover/handle:bg-[var(--accent)]"
          }`}
        />
        {/* Grip: three quiet dots so the divider reads as draggable. */}
        <span
          className={`absolute left-1/2 top-1/2 flex -translate-x-1/2 -translate-y-1/2 flex-col gap-1 transition-opacity duration-fast ${
            dragging ? "opacity-0" : "opacity-0 group-hover/handle:opacity-100"
          }`}
        >
          {[0, 1, 2].map((i) => (
            <span key={i} className="h-1 w-1 rounded-full bg-[var(--accent)]" />
          ))}
        </span>
      </div>

      <div className="flex items-center gap-3 border-b border-[var(--hairline)] py-2 pl-5 pr-2.5">
        <div className="min-w-0 flex-1">
          <div className="truncate text-[13px] font-semibold leading-tight text-ink">
            {artifact.title}
          </div>
          <div className="text-[9.5px] uppercase tracking-[0.14em] text-ink-faint">
            {t(ARTIFACT_TYPE_LABEL[artifact.type])}
          </div>
        </div>
        <button
          type="button"
          onClick={onClose}
          aria-label={t("Close panel")}
          title={t("Close")}
          className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg text-ink-faint transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
        >
          <svg width="13" height="13" viewBox="0 0 24 24" fill="none">
            <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
          </svg>
        </button>
      </div>
      {/* While dragging, the body (and any iframe in it) must not eat pointer
          events; web pages get a flex body so the frame fills the canvas. */}
      <div
        className={`flex-1 ${dragging ? "pointer-events-none select-none" : ""} ${
          isWebpage
            ? "flex flex-col overflow-hidden px-3 pb-3 pt-2"
            : "overflow-y-auto no-scrollbar px-5 pb-6 pt-1"
        }`}
      >
        <ChatArtifactView artifact={artifact} />
      </div>
    </aside>
  );
}

// claude.ai-style quiet action under a finished reply: a ghost copy button that
// appears on hover and flashes "Copied" for a moment.
function CopyReplyButton({ text }: { text: string }) {
  const [copied, setCopied] = useState(false);

  return (
    <button
      type="button"
      onClick={() => {
        navigator.clipboard?.writeText(text).then(() => {
          setCopied(true);
          setTimeout(() => setCopied(false), 1500);
        });
      }}
      title={t("Copy reply")}
      aria-label={t("Copy reply")}
      className={`mt-2 inline-flex items-center gap-1.5 rounded-lg border-0 px-2 py-1 text-[12px] font-medium cursor-pointer transition-all duration-base opacity-60 group-hover:opacity-100 ${
        copied
          ? "bg-[var(--accent-tint)] text-[var(--accent-strong)]"
          : "bg-[var(--surface-sunken)] text-ink-soft hover:bg-[var(--accent-tint)] hover:text-[var(--accent-strong)]"
      }`}
    >
      {copied ? (
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none">
          <path d="M5 13l4 4L19 7" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      ) : (
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none">
          <rect x="9" y="9" width="11" height="11" rx="2" stroke="currentColor" strokeWidth="1.8" />
          <path d="M5 15V6a2 2 0 012-2h9" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
        </svg>
      )}
      {copied ? t("Copied") : t("Copy")}
    </button>
  );
}

// Next to Copy: reads the answer aloud with a voice installed on this PC (never an online one).
// Again stops it. Hidden on a PC with no local voice.
function ReadAloudButton({ text }: { text: string }) {
  const [reading, setReading] = useState(false);
  const [noVoice, setNoVoice] = useState(false);
  useEffect(() => () => { if (reading) stopSpeaking(); }, [reading]);
  if (noVoice) return null;
  const label = reading ? t("Stop reading") : t("Read aloud");
  return (
    <button
      type="button"
      onClick={() => {
        if (reading) {
          stopSpeaking();
          setReading(false);
          return;
        }
        setReading(true);
        void speak(text, () => setReading(false)).then((started) => {
          if (!started) {
            setReading(false);
            setNoVoice(true);
          }
        });
      }}
      title={label}
      aria-label={label}
      aria-pressed={reading}
      className={`mt-2 inline-flex items-center gap-1.5 rounded-lg border-0 px-2 py-1 text-[12px] font-medium cursor-pointer transition-all duration-base opacity-60 group-hover:opacity-100 ${
        reading
          ? "bg-[var(--accent-tint)] text-[var(--accent-strong)] opacity-100"
          : "bg-[var(--surface-sunken)] text-ink-soft hover:bg-[var(--accent-tint)] hover:text-[var(--accent-strong)]"
      }`}
    >
      {reading ? (
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect x="6" y="6" width="12" height="12" rx="2" fill="currentColor" />
        </svg>
      ) : (
        <svg width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M11 5 6 9H3v6h3l5 4V5z" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" />
          <path d="M15.5 8.5a5 5 0 0 1 0 7M18.5 5.5a9 9 0 0 1 0 13" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
        </svg>
      )}
      {label}
    </button>
  );
}

/** The person's own message. With `onEdit`, a pencil appears on hover and the
 *  bubble turns into an editor: saving sends the new text in its place. */
function UserBubble({ content, onEdit }: { content: string; onEdit?: (text: string) => void }) {
  const [editing, setEditing] = useState(false);
  const [draft, setDraft] = useState(content);
  if (editing && onEdit) {
    const save = () => {
      const text = draft.trim();
      if (!text) return;
      setEditing(false);
      onEdit(text);
    };
    return (
      <div className="flex w-full min-w-[280px] flex-col gap-2 rounded-[18px] border border-[var(--accent)] bg-[var(--surface-card)] p-3">
        <textarea
          autoFocus
          value={draft}
          onChange={(e) => setDraft(e.target.value)}
          onKeyDown={(e) => {
            if (e.key === "Enter" && !e.shiftKey) {
              e.preventDefault();
              save();
            } else if (e.key === "Escape") {
              setEditing(false);
              setDraft(content);
            }
          }}
          rows={Math.min(8, Math.max(2, draft.split("\n").length))}
          className="w-full resize-none border-0 bg-transparent text-[16px] leading-[1.6] text-ink outline-none"
        />
        <div className="flex justify-end gap-2">
          <button
            type="button"
            onClick={() => {
              setEditing(false);
              setDraft(content);
            }}
            className="cursor-pointer rounded-full border border-[var(--border)] bg-transparent px-3.5 py-1 text-[12.5px] text-ink-soft hover:text-ink"
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            onClick={save}
            disabled={!draft.trim()}
            className="cursor-pointer rounded-full border-0 bg-ink-rich px-3.5 py-1 text-[12.5px] font-medium text-white hover:brightness-110 disabled:cursor-default disabled:opacity-40"
          >
            {t("Send")}
          </button>
        </div>
      </div>
    );
  }
  return (
    <div className="group flex flex-col items-end gap-1">
      <div
        className="px-4 py-2.5 rounded-[18px] text-[16px] whitespace-pre-wrap leading-[1.6] text-ink"
        style={{ backgroundColor: "var(--surface-sunken)" }}
      >
        {content}
      </div>
      {onEdit && (
        <button
          type="button"
          onClick={() => {
            setDraft(content);
            setEditing(true);
          }}
          title={t("Edit message")}
          aria-label={t("Edit message")}
          className="flex cursor-pointer items-center gap-1 rounded-md border-0 bg-transparent px-1.5 py-0.5 text-[11.5px] text-ink-faint transition-colors hover:bg-[var(--surface-sunken)] hover:text-ink"
        >
          <Pencil size={12} strokeWidth={2} />
          {t("Edit")}
        </button>
      )}
    </div>
  );
}

function AssistantBubble({
  content,
  onOpenArtifact,
  openArtifactKey,
  artifactKey,
}: {
  content: string;
  onOpenArtifact?: (key: string, artifact: ChatArtifact) => void;
  openArtifactKey?: string | null;
  artifactKey?: string;
}) {
  const { thinking, response } = parseThink(content);
  const extracted = extractChatArtifact(response || content);
  const stripped = stripVerifyFooter(extracted.displayText);
  const visibleContent = response ? stripped.body : "";

  // A reply can be nothing BUT an artifact block, so once that block is pulled
  // out for the canvas there is no text left. If the block also fails to parse
  // into a card, every branch below is false and the user is left staring at an
  // empty space with no idea whether anything happened. Never render a blank
  // bubble — say where the answer went instead.
  const renderedSomething =
    !!thinking ||
    !!(response && visibleContent) ||
    !!(!thinking && !response && stripped.body) ||
    extracted.artifacts.length > 0 ||
    !!extracted.incompleteWebpage;
  // A real card or page block only. An unapplied change ("_update") was never
  // saved anywhere, and saying "Saved to Artifacts" for it hid the only copy
  // of a letter (2026-10-15).
  // A page the reader turned away (not a whole page) was never saved either:
  // "Saved to Artifacts" for it pointed at nothing (robot, 2026-10-18).
  const wasArtifact = /<\s*gree?n?cube_artifact(?!_)[^>]*>/i.test(content);
  const wasRejectedPage = !wasArtifact && /<\s*greencube_webpage[^>]*>/i.test(content);
  const wasUnappliedChange = !wasArtifact && /<greencube_artifact_update>/i.test(content);
  // A finished card that does not read, next to text that does: "Here is the
  // table…" and then nothing at all (E4B, a table with a stray quote,
  // 2026-10-24). Say so, as when the card is the whole reply.
  const brokenCardBesideText =
    renderedSomething &&
    extracted.artifacts.length === 0 &&
    /<\/\s*greencube_artifact\s*>/i.test(content);

  // A drawing goes right after the first paragraph, not under a wall of text
  // (Hector, r068: the supply-and-demand graph came after 2,090 characters).
  const drawnHere = response && visibleContent ? extracted.artifacts.filter((art) => isDrawnInReply(art) && !isInlineDocument(art)) : [];
  const [lead, rest] = drawnHere.length > 0 ? splitAfterFirstParagraph(visibleContent) : [visibleContent, ""];
  const drawnInline = drawnHere.length > 0 && rest !== "";

  return (
    <div className="group w-full text-[15px] text-ink">
      {thinking && <ThinkSection thinking={thinking} defaultOpen={false} />}
      {response && visibleContent && <Markdown content={drawnInline ? lead : visibleContent} svgPictures />}
      {drawnInline && drawnHere.map((art, i) => <ChatArtifactView key={`drawn-${i}`} artifact={art} />)}
      {drawnInline && <Markdown content={rest} svgPictures />}
      {!thinking && !response && stripped.body && (
        <Markdown content={stripped.body} svgPictures />
      )}
      {!renderedSomething && (
        <div className="text-[13.5px] leading-relaxed text-ink-soft">
          {wasArtifact
            ? t("That card came out broken, so it can't be shown. Ask for it again.")
            : wasRejectedPage
              ? t("That web page came out incomplete, so it can't be shown. Ask for it again.")
              : wasUnappliedChange
              ? t("That change couldn't be applied, so nothing was changed. Ask for it again.")
              : t("This reply couldn't be displayed.")}
        </div>
      )}
      {brokenCardBesideText && (
        <div className="text-[13.5px] leading-relaxed text-ink-soft">
          {t("That card came out broken, so it can't be shown. Ask for it again.")}
        </div>
      )}
      {extracted.artifacts.map((art, i) =>
        art.type === "document" && isInlineDocument(art) ? (
          <InlineDocument
            key={i}
            artifact={art}
            onMakeDocument={onOpenArtifact && artifactKey ? () => onOpenArtifact(`${artifactKey}:${i}`, { ...art, file: true }) : undefined}
          />
        ) : onOpenArtifact && artifactKey && !isDrawnInReply(art) ? (
          <ArtifactCard
            key={i}
            artifact={art}
            isOpen={openArtifactKey === `${artifactKey}:${i}`}
            onOpen={() => onOpenArtifact(`${artifactKey}:${i}`, art)}
          />
        ) : drawnInline && isDrawnInReply(art) ? null : (
          <ChatArtifactView key={i} artifact={art} />
        )
      )}
      {extracted.incompleteWebpage && (
        <IncompleteWebpageCard title={extracted.incompleteWebpage.title} />
      )}
      {stripped.hadFooter && <VerifyFooter text={stripped.footerText} />}
      {stripped.body && (
        <span className="inline-flex items-center gap-1.5">
          <CopyReplyButton text={withoutLineBreakTags(stripped.body)} />
          <ReadAloudButton text={withoutLineBreakTags(stripped.body)} />
        </span>
      )}
    </div>
  );
}

/** The text up to its first paragraph break (after at least a sentence), and the
 *  rest. Never inside a code block or a table, and only when there is real text
 *  after it; otherwise the whole text and "". */
function splitAfterFirstParagraph(text: string): [string, string] {
  if (text.length < 500) return [text, ""];
  let from = 120;
  while (from < text.length) {
    const at = text.indexOf("\n\n", from);
    if (at === -1) return [text, ""];
    const head = text.slice(0, at);
    const fences = (head.match(/```/g) || []).length;
    const lastLine = head.slice(head.lastIndexOf("\n") + 1).trim();
    const nextLine = text.slice(at + 2).trimStart().split("\n")[0] ?? "";
    const inTable = lastLine.startsWith("|") || nextLine.startsWith("|");
    if (fences % 2 === 0 && !inTable) {
      const rest = text.slice(at + 2);
      return rest.trim().length > 40 ? [head, rest] : [text, ""];
    }
    from = at + 2;
  }
  return [text, ""];
}

function inferAssistantActivityPlan(
  prompt: string,
  attachedFileNames?: string[]
): AssistantActivityKind[] {
  const lower = prompt.toLowerCase();
  const plan: AssistantActivityKind[] = [];
  const push = (kind: AssistantActivityKind) => {
    if (!plan.includes(kind)) plan.push(kind);
  };

  if (/\b(remember|memory|memories|previous|earlier|last time|my name|my favorite|what do you know about me)\b/.test(lower)) {
    push("memory");
  }
  if (/\b(today|now|latest|current|recent|news|price|weather|stock|score|schedule|search|web|online|browse|lookup|look up|who is|last \d+|find restaurants?|near me)\b/.test(lower)) {
    push("web");
  }
  if (attachedFileNames?.length) push("files");
  if (/\b(image|photo|screenshot|picture|diagram|chart|see this)\b/.test(lower)) {
    push("vision");
  }
  if (/\b(plan|steps|workflow|launch|strategy|roadmap|compare|analyze|review)\b/.test(lower)) {
    push("planning");
  }
  if (/\b(flashcards?|study cards?|quiz me|practice|exam|test me|memorize)\b/.test(lower)) {
    push("flashcards");
  }
  if (/\b(send|email|calendar|schedule|slack|github issue|notion page|dropbox|upload|create)\b/.test(lower)) {
    if (/\b(email|gmail|mail|correo)\b/.test(lower)) push("email");
    if (/\b(pdf|attachment|attached|attach|adjunto|adjuntar)\b/.test(lower)) push("pdf");
    push("action");
  }

  push("compose");
  return plan.slice(0, 4);
}

const ASSISTANT_ACTIVITY_COPY: Record<AssistantActivityKind, { label: string; detail: string }> = {
  memory: { label: msg("Reading memory"), detail: msg("checking useful context") },
  web: { label: msg("Browsing web"), detail: msg("looking for fresh sources") },
  files: { label: msg("Reading files"), detail: msg("scanning attachments") },
  vision: { label: msg("Looking at image"), detail: msg("pulling out visual details") },
  planning: { label: msg("Drafting plan"), detail: msg("organizing next steps") },
  flashcards: { label: msg("Building flashcards"), detail: msg("turning notes into cards") },
  email: { label: msg("Drafting email"), detail: msg("writing the message") },
  validate: { label: msg("Checking draft"), detail: msg("making sure it matches") },
  pdf: { label: msg("Building PDF"), detail: msg("creating the attachment") },
  action: { label: msg("Preparing action"), detail: msg("drafting before confirmation") },
  compose: { label: msg("Writing answer"), detail: msg("assembling the response") },
  signin: { label: msg("Waiting for sign-in"), detail: msg("account connection needed") },
};

// Survives a remount mid-answer (sending from home opens the new chat).
const coldStart: {
  waking: boolean;
  firstAnswer: { current: { startedAt: number; offline: boolean } | null };
} = { waking: false, firstAnswer: { current: null } };

// Under the very first answer, once: the part nobody can see, made visible.
/// The reply's text from the engine's answer: a document card's words, else the answer itself.
function replyTextFrom(content: string): string {
  const card = content.match(/<greencube_artifact>([\s\S]*?)<\/greencube_artifact>/i);
  if (card) {
    try {
      const parsed = JSON.parse(card[1]);
      if (typeof parsed.markdown === "string") return parsed.markdown.replace(/^#+\s.*\n+/, "").trim();
    } catch {
      /* not a card: use the text */
    }
  }
  const text = content
    .replace(/<greencube_artifact>[\s\S]*?<\/greencube_artifact>/gi, "")
    .split("\n")
    .filter((line) => !/^\s*\*?(?:⚠️\s*)?(?:AI-generated|Generado por IA|Generat per IA|Généré par IA|Gerado por IA|Generato da IA|KI-generiert|Door AI gemaakt)/i.test(line))
    .join("\n")
    .trim();
  return withoutReplyFraming(text);
}

/// "Subject: Running late", in the languages of the app.
const SUBJECT_LINE = /^\s*\**(subject|asunto|assumpte|objet|sujet|oggetto|betreff|assunto|onderwerp|temat|konu|тема|件名|제목|主题|主旨|主題|الموضوع|विषय|subjek|perihal|เรื่อง|หัวข้อ|tiêu đề|chủ đề)\**\s*[:：]\s*\**([^\n]*?)\**\s*$/im;

/// The same by its shape, for an answer asked for with a subject: a word or two, a colon and a short text, alone above
/// the email. A list of words never has every language (`new_email::opens_with_a_subject` reads it the same way).
const SUBJECT_SHAPE = /^\s*\**[\p{L}\p{M}]{1,16}(?: [\p{L}\p{M}]{1,16})?\**\s*[:：]\s*\**([^\n]{1,150}?)\**\s*\n\s*\n([\s\S]*\S)/u;

/// The engine's words to the person around the email, not the email: "Here is a reply to
/// Marcos:" went out as the first line of the real reply (test mailbox, 16 Nov). An opening
/// line that speaks about the reply and ends with a colon, and a closing line offering changes,
/// are left out; a greeting ("Dear Mr Smith:") stays.
function withoutReplyFraming(text: string): string {
  let parts = text.split(/\n\s*\n/);
  // A "Subject:" line in the first paragraphs: everything up to it is the engine talking to
  // the person, and the line itself is shown by the card (Cube 2B, Qwen, test mailbox, 17 Nov).
  const at = parts.slice(0, 3).findIndex((p) => SUBJECT_LINE.test(p));
  if (at >= 0) {
    const rest = parts[at].replace(SUBJECT_LINE, "").replace(/^\s*\n/, "");
    parts = (rest.trim() ? [rest] : []).concat(parts.slice(at + 1));
  }
  // "Hola Héctor, aquí tienes una versión más corta y amable, sin mencionar el gato:" went into the
  // email itself (Hector, 25 Nov): a version or text of it is the draft too.
  const talksDraft = /\b(reply|response|draft(ed)?|email|e-mail|mail|respuesta|borrador|correo|resposta|r[ée]ponse|risposta|antwort|rascunho|message|mensaje|versi[oó]n|version|versi[oó]|texto|text|missatge)\b/i;
  // The opening: one line, spoken to the person about the reply ("Here is a reply to Marcos:",
  // "I can certainly draft that reply for you.").
  const opening = /^((hi|hello|hey|hola|bon dia|buenas|ol[aá]) \S+,\s*)?(here('s| is| are)|this is|below|sure|of course|certainly|absolutely|i can|i'?ll|i will|i'?ve|aqu[ií]( tienes| est[aá])?|claro|vale|por supuesto|voici|voil[aà]|ecco|hier ist|aqui (tens|est[aá])|aqu[ií] t'?ho)\b/i;
  // "This is an automatic test: ..." opens the email itself: only "here is", a colon or "for you"
  // speak to the person. After a "Subject:" line everything is the email: its first paragraph
  // was dropped and a real email went out as its signature alone (robot send test, 22 Nov).
  const toThePerson = /(:\s*$|\b(for you|para ti|per tu|pour toi|per te|f[üu]r dich)\b|^((hi|hello|hey|hola|bon dia|buenas|ol[aá]) \S+,\s*)?(here|below|aqu[ií]|voici|voil[aà]|ecco|hier ist|aqui)|^(sure|of course|certainly|claro|vale)\b[^.]*\b(here|aqu[ií])\b)/i;
  if (at < 0 && parts.length > 1 && parts[0].trim().split("\n").length === 1 && opening.test(parts[0].trim()) && talksDraft.test(parts[0]) && toThePerson.test(parts[0].trim())) parts.shift();
  // The closing: a last paragraph about the draft itself; "Let me know if Saturday works!" is
  // part of the email and stays.
  const offer = /\b(let me know|would you like|do you want|want me to|shall i|i can (also )?(change|adjust|make)|i have (drafted|written|prepared)|i'?ve (drafted|written|prepared)|feel free|av[ií]same|d[ií]me si|quieres que|te gustar[ií]a|si quieres|fammi sapere|dis-moi|n'h[ée]site)\b/i;
  const aboutDraft = /\b(draft(ed)?|reply|response|adjust(ments?)?|changes?|tweak|tone|modif\w*|edit\w*|respuesta|borrador|cambios?|ajust\w*|r[ée]ponse|risposta|based on your request)\b/i;
  const last = parts.length > 1 ? parts[parts.length - 1].trim() : "";
  if (last && offer.test(last) && aboutDraft.test(last)) parts.pop();
  return withEmailShape(parts.join("\n\n").trim());
}

/// A reply written as one line ("Hi, I'll bring the signed permission slip on Monday.
/// Thanks!") laid out as an email: the greeting, the message and the sign-off on their own
/// lines (Hector, 21 Nov). A reply already in paragraphs is left as it is.
function withEmailShape(text: string): string {
  if (!text || text.includes("\n")) return text;
  const greeting = /^((hi|hello|hey|dear|hola|buenas|buenos d[ií]as|bon dia|bonjour|ciao|hallo|ol[aá])\b[^,!.\n]{0,40}[,!])\s+/i;
  const signOff = /\s+((thanks|thank you|many thanks|best|best regards|kind regards|regards|cheers|gracias|muchas gracias|un saludo|saludos|gr[aà]cies|merci|grazie|danke|obrigad[oa])\b[^.\n]{0,40}[.!]?)$/i;
  let rest = text;
  let head = "";
  let tail = "";
  const g = rest.match(greeting);
  if (g) {
    head = g[1];
    rest = rest.slice(g[0].length);
  }
  const s = rest.match(signOff);
  if (s && s.index !== undefined && s.index > 0) {
    tail = s[1];
    rest = rest.slice(0, s.index);
  }
  if (!head && !tail) return text;
  return [head, rest.trim(), tail].filter(Boolean).join("\n\n");
}

/// The app's own notes are never part of an email: "*GreenCube está sin conexión ahora mismo…*"
/// went out at the end of a real one (robot send test, 21 Nov).
function withoutAppNotes(text: string): string {
  return text
    .split(/\n{2,}/)
    .filter((part) => !/^\s*[*_>]+\s*(?:⚠️\s*)?(GreenCube\b|AI-generated|Generado por IA|Generat per IA|Généré par IA|Gerado por IA|Generato da IA|KI-generiert|Door AI gemaakt|Aviso:|Heads up)/i.test(part))
    .join("\n\n")
    .trim();
}

/// A sign-off name taken from the To address is the recipient's, not the sender's: "Saludos,
/// Hector" on an email to alex@example.com (robot send test, 21 Nov). That line is dropped; the
/// person adds their own name on the card.
function withoutRecipientSignature(text: string, to: string): string {
  const names = to
    .split(/[,;\s]+/)
    .map((address) => address.split("@")[0]?.split(/[._+-]/)[0]?.toLowerCase())
    .filter((name): name is string => !!name && name.length >= 3);
  if (names.length === 0) return text;
  const lines = text.trimEnd().split("\n");
  const last = lines[lines.length - 1]?.trim().replace(/[.,!]+$/, "").toLowerCase() ?? "";
  if (lines.length > 1 && last && last.split(/\s+/).length <= 3 && names.some((name) => last.split(/\s+/)[0] === name)) {
    return lines.slice(0, -1).join("\n").trimEnd();
  }
  return text;
}

/// A "To: ana@example.com" line the engine began the email with: the card shows who it goes to.
function withoutToLine(text: string, to: string): string {
  const [first, ...rest] = text.trimStart().split("\n");
  const label = first.toLowerCase().replace(to.toLowerCase(), "").replace(/[<>*]/g, "").trim();
  return first.toLowerCase().includes(to.toLowerCase()) && /^\p{L}{1,10}\s*:$/u.test(label) ? rest.join("\n").trimStart() : text;
}

/// The subject the engine wrote for a new email ("Subject: Running late"), which
/// `withoutReplyFraming` keeps out of the text; "" when it wrote none.
function draftSubjectFrom(content: string): string {
  const text = content.replace(/<greencube_artifact>[\s\S]*?<\/greencube_artifact>/gi, "");
  const found = text.split(/\n\s*\n/).slice(0, 3).map((p) => p.match(SUBJECT_LINE)).find(Boolean);
  return found ? found[2].trim() : "";
}

/// The reply, ready to go: who it goes to and its subject come from the email being
/// answered; the text can be changed; it is sent only on Send.
/// The inboxes the app asked about ("Which inbox should I check: School, Personal, Work? I can
/// also check all of them."), as buttons, with one for all; null for any other message.
function whichInboxLabels(text: string): string[] | null {
  const asked = text.trim().match(/^(Which inbox should I check:|¿Qué correo miro:)\s*([^?]+)\?/);
  if (!asked) return null;
  const labels = asked[2].split(",").map((l) => l.trim()).filter(Boolean);
  if (labels.length === 0) return null;
  return [...labels, asked[1].startsWith("¿") ? "Todos" : "All of them"];
}

function MailSendCard({
  draft,
  cards,
  onSend,
  onDismiss,
}: {
  draft: { to: string; subject: string; inReplyTo: string; body: string; stage: string; error?: string };
  cards: SavedCard[];
  onSend: (body: string, subject: string) => void;
  onDismiss: () => void;
}) {
  const [body, setBody] = useState(draft.body);
  // A reply's subject comes from the email answered; a new email's from the engine, or typed.
  const [subject, setSubject] = useState(draft.subject);
  const sameAs = sameTextAsTo(body, draft.to, cards);
  const button =
    "gc-artifact-card flex items-center gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-2 text-[13.5px] font-semibold text-ink transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--m-sage-deep)] disabled:opacity-50";
  if (draft.stage === "sent") {
    return <div className="text-[14.5px] text-ink">{t("Sent to {to}.", { to: draft.to })}</div>;
  }
  return (
    <div className="w-full max-w-[560px] text-[14.5px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        <Mail size={16} strokeWidth={1.9} /> {draft.inReplyTo ? t("Reply ready to send") : t("Email ready to send")}
      </div>
      <div className="mt-2 text-[13px]"><span className="text-ink-soft">{t("To")}:</span> {draft.to}</div>
      <label className="mt-1 flex items-center gap-1 text-[13px]">
        <span className="shrink-0 text-ink-soft">{t("Subject")}:</span>
        <input
          className="min-w-0 flex-1 rounded-md border border-transparent bg-transparent px-1 py-0.5 text-[13px] text-ink outline-none hover:border-[var(--border-strong)] focus:border-[var(--m-sage-deep)]"
          value={subject}
          onChange={(e) => setSubject(e.target.value)}
          disabled={draft.stage === "sending"}
        />
      </label>
      <textarea
        className="mt-2 h-40 w-full resize-y rounded-lg border border-[var(--border-strong)] bg-transparent px-3 py-2 text-[14px] text-ink outline-none focus:border-[var(--m-sage-deep)]"
        value={body}
        onChange={(e) => setBody(e.target.value)}
      />
      {/\[[^[\]\n]{2,40}\]/.test(`${subject}\n${body}`) && <div className="mt-1 text-[13px] font-semibold">{t("Fill in the words in [brackets] before you send it.")}</div>}
      {sameAs && <div className="mt-1 text-[13px] font-semibold">{t("This is the same text as your email to {to}.", { to: sameAs })}</div>}
      {draft.error && <div className="mt-1 text-[13px]">{draft.error}</div>}
      <div className="mt-3 flex gap-3">
        <button type="button" className={button} disabled={draft.stage === "sending" || !body.trim() || !subject.trim()} onClick={() => onSend(body, subject.trim())}>
          <Mail size={15} strokeWidth={1.9} /> {draft.stage === "sending" ? t("Sending…") : t("Send")}
        </button>
        <button type="button" className={button} disabled={draft.stage === "sending"} onClick={onDismiss}>
          {t("Don't send")}
        </button>
      </div>
    </div>
  );
}

/// A WhatsApp message to check before it goes: who it is for, the text (editable), and Send. With a
/// number, Send opens that chat and sends it; without one, it opens WhatsApp with the text to pick
/// the chat there.
/** An answer without its copy of the email on a card, however the lines are broken, and without that copy's subject line. */
function withoutCopyOf(email: string, answer: string): string {
  const words = email.trim().split(/\s+/).map((word) => word.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"));
  return answer
    .replace(new RegExp(words.join("\\s+"), "iu"), "")
    .split("\n")
    .filter((line) => !SUBJECT_LINE.test(line))
    .join("\n")
    .replace(/\n{3,}/g, "\n\n")
    .trim();
}

/** The answer above a Send card, or a later answer repeating its whole text: one line pointing at the card. An answer that
 *  only starts like it is shown: "on the card above" stood over a card that still had the old date.
 *  The email showed twice, in the answer and on the card; a rewrite printed it again (Hector, 24 Nov).
 *  The line is in the language the person writes in, read from their last messages: "ana@example.com" alone has none. */
function withoutCardText(content: string, cards: SavedCard[], index: number, asked: string): string {
  const flat = (s: string) => s.replace(/\s+/g, " ").trim().toLowerCase();
  const below = cards.find((c) => c.kind === "mail" && c.position === index + 1);
  const above = below ? undefined : [...cards].reverse().find((c) => c.kind === "mail" && c.position <= index && c.body.trim().length >= 12 && flat(content).includes(flat(c.body)));
  if (!below && !above) return content;
  const catalan = /(?<!\p{L})((els|amb|perquè|teu|teva|aquí tens|respon|digues|escriu|dissabte|diumenge|dimecres|dijous|divendres|fes-ho|més)(?!\p{L})|[ldmt]'\p{L})/iu.test(asked);
  const spanish = !catalan && /[áéíóúñ¿¡]|\b(el|la|que|para|tu|hola|dile|contesta|responde|escribe|hazlo|más)\b/i.test(asked);
  // The card just before this one: after one change, every new email of the chat was called the updated version.
  const again = below && cards.filter((c) => c.kind === "mail" && c.position <= index).sort((a, b) => a.position - b.position).at(-1)?.status === "replaced";
  if (again) {
    return catalan
      ? "Aquí tens la versió actualitzada, a la targeta de sota: revisa-la i prem **Envia**."
      : spanish
        ? "Aquí tienes la versión actualizada, en la tarjeta de abajo: revísala y pulsa **Enviar**."
        : "Here's the updated version, on the card below: check it and press **Send**.";
  }
  if (below) {
    return catalan
      ? "El correu és a la targeta de sota: revisa'l i prem **Envia**."
      : spanish
        ? "El correo está en la tarjeta de abajo: revísalo y pulsa **Enviar**."
        : "The email is on the card below: check it and press **Send**.";
  }
  // "Yes, I can send emails" with the card's text printed under it: the answer stays, the copy goes.
  const besides = above && content.trim().search(SUBJECT_LINE) !== 0 ? withoutCopyOf(above.body, content) : "";
  if ((besides.match(/\p{L}+/gu) ?? []).length >= 4) return besides;
  // The card said again and nothing else: a change the engine did not make. "Check it and press Send" stood over the old text.
  return catalan
    ? "El correu de la targeta de dalt continua igual. Per canviar-lo, digues-m'ho amb altres paraules o escriu a la targeta."
    : spanish
      ? "El correo de la tarjeta de arriba sigue igual. Para cambiarlo, dímelo con otras palabras o escribe en la tarjeta."
      : "The email on the card above is still the same. To change it, tell me in other words or write on the card.";
}

/** A Send card kept in its chat (see `save_chat_card`): an email or a WhatsApp, as it was last. */
type SavedCard = {
  id: number;
  position: number;
  kind: "mail" | "whatsapp";
  to: string;
  subject?: string;
  body: string;
  status: "draft" | "sent" | "not_sent" | "replaced";
  note?: string;
};

/** A kept card once it is no longer waiting: what it said, and whether it went. Hector, 24 Nov: the
 *  Send box disappeared from the chat; nothing shown may disappear, and a sent one stays as sent. */
function SavedCardView({ card }: { card: SavedCard }) {
  const head =
    card.status === "sent"
      ? card.kind === "mail" ? t("Email sent") : t("WhatsApp sent")
      : card.status === "not_sent"
        ? t("Not sent")
        : card.status === "replaced"
        ? t("Earlier version, not sent")
        : card.kind === "mail" ? t("Email draft, not sent") : t("WhatsApp draft, not sent");
  return (
    <div className="w-full max-w-[560px] rounded-xl border border-[var(--border)] px-4 py-3 text-[14px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        {card.kind === "mail" ? <Mail size={15} strokeWidth={1.9} /> : <MessageCircle size={15} strokeWidth={1.9} />} {head}
      </div>
      <div className="mt-1 text-[13px]"><span className="text-ink-soft">{t("To")}:</span> {card.to}</div>
      {card.subject && <div className="text-[13px]"><span className="text-ink-soft">{t("Subject")}:</span> {card.subject}</div>}
      <div className="mt-2 whitespace-pre-wrap text-[14px]">{card.body}</div>
      {card.note && <div className="mt-2 text-[13px] text-ink-soft">{card.note}</div>}
    </div>
  );
}

function WhatsAppSendCard({
  draft,
  onSend,
  onDismiss,
}: {
  draft: { phone: string | null; to: string; text: string; stage: string };
  onSend: (text: string) => void;
  onDismiss: () => void;
}) {
  const [text, setText] = useState(draft.text);
  const button =
    "gc-artifact-card flex items-center gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-2 text-[13.5px] font-semibold text-ink transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--m-sage-deep)] disabled:opacity-50";
  const sending = draft.stage === "sending";
  return (
    <div className="w-full max-w-[560px] text-[14.5px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        <MessageCircle size={16} strokeWidth={1.9} /> {t("WhatsApp ready to send")}
      </div>
      <div className="mt-2 text-[13px]">
        <span className="text-ink-soft">{t("To")}:</span> {draft.phone ? `+${draft.phone}` : draft.to || t("the chat you pick")}
      </div>
      <textarea
        className="mt-2 h-24 w-full resize-y rounded-lg border border-[var(--border-strong)] bg-transparent px-3 py-2 text-[14px] text-ink outline-none focus:border-[var(--m-sage-deep)]"
        value={text}
        onChange={(e) => setText(e.target.value)}
        disabled={sending}
      />
      {draft.phone && <div className="mt-1 text-[12.5px] text-ink-soft">{t("Send opens this chat in WhatsApp and sends the message. Leave the computer alone for a few seconds while it does.")}</div>}
      <div className="mt-3 flex gap-3">
        <button type="button" className={button} disabled={sending || !text.trim()} onClick={() => onSend(text.trim())}>
          <MessageCircle size={15} strokeWidth={1.9} /> {sending ? t("Sending…") : draft.phone ? t("Send") : t("Open in WhatsApp")}
        </button>
        <button type="button" className={button} disabled={sending} onClick={onDismiss}>
          {t("Don't send")}
        </button>
      </div>
    </div>
  );
}

/// Connect the person's own email with an app password: checked with their mail server,
/// kept encrypted on this PC, used only when they ask about their mail. The steps live in
/// AppPasswordSteps (shared with Settings > Connections).

/** What Google's sign-in can do for an ask: send (all Google has approved so far), read, or nothing. */
type GoogleMailOffer = "none" | "send" | "read";

function MailConnectCard({
  spanish,
  busy,
  error,
  googleAvailable,
  googleSendsOnly,
  googleWaiting,
  onGoogle,
  onConnect,
  onNotNow,
}: {
  spanish: boolean;
  busy: boolean;
  error?: string;
  googleAvailable: boolean;
  googleSendsOnly: boolean;
  googleWaiting: boolean;
  onGoogle: () => void;
  onConnect: (email: string, password: string, label: string) => void;
  onNotNow: () => void;
}) {
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  // Which inbox this is, for "check my school email"; empty = named from the address.
  const [label, setLabel] = useState("");
  // One click with Google; the app password stays for iCloud, Yahoo, or a Gmail without it.
  const [withPassword, setWithPassword] = useState(false);
  const domain = email.split("@")[1]?.toLowerCase() ?? "";
  const es = spanish;
  const input = "w-full rounded-lg border border-[var(--border-strong)] bg-transparent px-3 py-2 text-[14px] text-ink outline-none focus:border-[var(--m-sage-deep)]";
  const button =
    "gc-artifact-card flex items-center gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-2 text-[13.5px] font-semibold text-ink transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--m-sage-deep)] disabled:opacity-50";
  if (googleAvailable && !withPassword) {
    // Google's policy wants this notice in the app, right before its consent screen.
    return (
      <div className="w-full max-w-[520px] text-[14.5px] leading-6 text-ink">
        <div className="flex items-center gap-2 font-semibold">
          <Mail size={16} strokeWidth={1.9} /> {es ? "Conecta tu correo" : t("Connect your email")}
        </div>
        <ul className="mt-1 list-disc pl-5 text-[13px] text-ink-soft">
          {googleSendsOnly ? (
            // What the sign-in asks for in Google's first review round: sending, not reading.
            <>
              <li>{es ? "GreenCube pedirá permiso a Google para enviar los correos que apruebes." : t("GreenCube will ask Google for permission to send the emails you approve.")}</li>
              <li>{es ? "GreenCube no lee tu correo de Gmail: solo envía lo que tú apruebas." : t("GreenCube does not read your Gmail: it only sends what you approve.")}</li>
            </>
          ) : (
            <>
              <li>{es ? "GreenCube pedirá permiso a Google para leer tu correo, enviar los correos que apruebes y añadir eventos al calendario." : t("GreenCube will ask Google for permission to read your email, send emails you approve, and add calendar events.")}</li>
              <li>{es ? "Tu correo se lee y se resume solo en este PC. Nunca se envía a GreenCube ni a nadie." : t("Your email is read and summarised on this PC only. It is never sent to GreenCube or anyone else.")}</li>
            </>
          )}
          <li>{es ? "Nada se envía sin que pulses Enviar, y tus datos nunca se usan para entrenar IA." : t("Nothing is sent unless you press Send, and your data is never used to train AI.")}</li>
          <li>{es ? "Puedes desconectarlo y borrarlo todo cuando quieras: escribe «desconecta mi correo»." : t("You can disconnect and delete it all any time: type \"disconnect my email\".")}</li>
        </ul>
        {googleWaiting && <div className="mt-2 text-[13px] text-ink-soft">{es ? "Termina en la ventana de Google que se ha abierto en tu navegador…" : t("Finish in the Google window that opened in your browser…")}</div>}
        {error && <div className="mt-2 text-[13px]">{error}</div>}
        <div className="mt-3 flex flex-wrap gap-3">
          <button type="button" className={button} disabled={googleWaiting} onClick={onGoogle}>
            <Mail size={15} strokeWidth={1.9} /> {es ? "Continuar con Google" : t("Continue with Google")}
          </button>
          <button type="button" className={button} onClick={onNotNow}>
            {es ? "Ahora no" : t("Not now")}
          </button>
        </div>
        <button type="button" className="mt-2 text-[12.5px] text-ink-soft underline" onClick={() => setWithPassword(true)}>
          {es ? "iCloud, Yahoo o una contraseña de aplicación" : t("iCloud, Yahoo or an app password")}
        </button>
      </div>
    );
  }
  return (
    <div className="w-full max-w-[520px] text-[14.5px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        <Mail size={16} strokeWidth={1.9} /> {es ? "Conecta tu correo" : t("Connect your email")}
      </div>
      <div className="mt-1 text-[13px] text-ink-soft">
        {es
          ? "GreenCube lee tu correo en este PC solo cuando le preguntas por él. Nada se envía sin que pulses Enviar. Gmail, iCloud, Yahoo y la mayoría de correos de clase o trabajo, con una contraseña de aplicación."
          : t("GreenCube reads your email on this PC only when you ask about it. Nothing is sent unless you press Send. Gmail, iCloud, Yahoo and most school or work email, with an app password.")}
      </div>
      <div className="mt-3 grid gap-2">
        <input className={input} type="email" placeholder={es ? "tu@gmail.com" : "you@gmail.com"} value={email} onChange={(e) => setEmail(e.target.value)} autoComplete="email" />
        <input className={input} type="password" placeholder={es ? "Contraseña de aplicación" : t("App password")} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="off" />
        <select className={input} value={label} onChange={(e) => setLabel(e.target.value)} aria-label={es ? "Qué correo es" : t("Which inbox this is")}>
          <option value="">{es ? "Nombre: automático" : t("Name: automatic")}</option>
          <option value={es ? "Escuela" : "School"}>{es ? "Escuela" : t("School")}</option>
          <option value="Personal">{es ? "Personal" : t("Personal")}</option>
          <option value={es ? "Trabajo" : "Work"}>{es ? "Trabajo" : t("Work")}</option>
        </select>
      </div>
      <AppPasswordSteps domain={domain} spanish={es} />
      {error && <div className="mt-2 text-[13px]">{error}</div>}
      <div className="mt-3 flex gap-3">
        <button type="button" className={button} disabled={busy || !email.includes("@") || password.trim().length < 8} onClick={() => onConnect(email, password, label)}>
          <Mail size={15} strokeWidth={1.9} /> {busy ? (es ? "Comprobando…" : t("Checking…")) : es ? "Conectar" : t("Connect")}
        </button>
        <button type="button" className={button} disabled={busy} onClick={onNotNow}>
          {es ? "Ahora no" : t("Not now")}
        </button>
      </div>
    </div>
  );
}

type MailPlan = {
  action: { kind: "archive" | "unsubscribe" } | { kind: "move"; folder: string };
  about: string;
  items: { id: string; from: string; subject: string; message_id: string; unsubscribe: null | { way: "oneclick" | "page"; target: string } | { way: "mailto"; target: { to: string; subject: string } } }[];
  /** The inbox it was planned in, when several are connected. */
  account?: string | null;
};

/// "Archive the linkedin emails", "unsubscribe me from the zara newsletters": exactly which
/// emails change, then Confirm. Nothing happens before it; archive and move can be undone.
// "Always allow" for a change Undo can reverse: archiving or moving one named sender's mail
// in one inbox (Hector, 21 Nov: the approval policy of the best agents). Unsubscribing, sending
// and paying always ask. Kept on this PC only; "Ask me first again" takes it back.
const MAIL_ALWAYS_KEY = "gc-mail-always-allow";
function mailAlwaysRule(plan: MailPlan): string | null {
  if (plan.action.kind === "unsubscribe" || !plan.about?.trim()) return null;
  const folder = plan.action.kind === "move" ? plan.action.folder : "";
  return [plan.account ?? "", plan.action.kind, folder.toLowerCase(), plan.about.trim().toLowerCase()].join("|");
}
function mailAlwaysRules(): string[] {
  try {
    const rules = JSON.parse(localStorage.getItem(MAIL_ALWAYS_KEY) || "[]");
    return Array.isArray(rules) ? rules.filter((r): r is string => typeof r === "string") : [];
  } catch {
    return [];
  }
}
function mailAlwaysAllowed(plan: MailPlan): boolean {
  const rule = mailAlwaysRule(plan);
  return !!rule && mailAlwaysRules().includes(rule);
}
function setMailAlwaysAllowed(plan: MailPlan, allowed: boolean) {
  const rule = mailAlwaysRule(plan);
  if (!rule) return;
  const rules = mailAlwaysRules().filter((r) => r !== rule);
  try {
    localStorage.setItem(MAIL_ALWAYS_KEY, JSON.stringify(allowed ? [...rules, rule] : rules));
  } catch {
    /* storage off: it asks next time, as before */
  }
}

function MailActionCard({
  state,
  onConfirm,
  onAlways,
  onAskAgain,
  onNotNow,
  onUndo,
}: {
  state: { spanish: boolean; stage: "ready" | "working" | "done" | "undone" | "error"; plan?: MailPlan; done?: number; error?: string; auto?: boolean };
  onConfirm: () => void;
  onAlways: () => void;
  onAskAgain: () => void;
  onNotNow: () => void;
  onUndo: () => void;
}) {
  const es = state.spanish;
  const plan = state.plan;
  const button =
    "gc-artifact-card flex items-center gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-2 text-[13.5px] font-semibold text-ink transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--m-sage-deep)] disabled:opacity-50";
  const n = plan?.items.length ?? 0;
  const who = plan?.about ? ` (${plan.about})` : "";
  const kind = plan?.action.kind;
  const folder = plan && plan.action.kind === "move" ? plan.action.folder : "";
  const title = !plan
    ? ""
    : kind === "archive"
      ? (es ? `Archivar correos${who}: ${n}` : t("Emails to archive{who}: {count}", { who, count: n }))
      : kind === "move"
        ? (es ? `Mover a «${folder}»${who}: ${n}` : t("Emails to move to \"{folder}\"{who}: {count}", { folder, who, count: n }))
        : (es ? `Darte de baja de remitentes${who}: ${n}` : t("Senders to unsubscribe from{who}: {count}", { who, count: n }));
  const way = (item: MailPlan["items"][number]) =>
    !item.unsubscribe ? "" : item.unsubscribe.way === "oneclick" ? (es ? "con un clic" : t("one click")) : item.unsubscribe.way === "mailto" ? (es ? "por correo" : t("by email")) : (es ? "solo con su página" : t("its page only"));
  return (
    <div className="w-full max-w-[560px] text-[14.5px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        <Mail size={16} strokeWidth={1.9} /> {title}
      </div>
      {state.stage === "error" && <div className="mt-2 text-[13px]">{state.error}</div>}
      {plan && n === 0 && <div className="mt-2 text-[13px] text-ink-soft">{es ? "No he encontrado correos así en tu bandeja de entrada." : t("I found no such emails in your inbox.")}</div>}
      {plan && n > 0 && state.stage !== "undone" && (
        <ul className="mt-2 space-y-1 text-[13px] text-ink-soft">
          {plan.items.slice(0, 8).map((item) => (
            <li key={item.id} className="truncate">
              <span className="text-ink">{item.from || "?"}</span> · {item.subject || (es ? "(sin asunto)" : t("(no subject)"))}
              {kind === "unsubscribe" && item.unsubscribe?.way === "page" ? (
                <> · <a href={item.unsubscribe.target as string} target="_blank" rel="noreferrer" className="underline">{way(item)}</a></>
              ) : kind === "unsubscribe" ? ` · ${way(item)}` : ""}
            </li>
          ))}
          {n > 8 && <li>{es ? `y ${n - 8} más` : t("and {count} more", { count: n - 8 })}</li>}
        </ul>
      )}
      {plan && n > 0 && state.stage === "ready" && (
        <>
          <div className="mt-2 text-[12.5px] text-ink-soft">
            {kind === "unsubscribe"
              ? (es ? "Uso la forma de darse de baja que da cada remitente; nunca abro enlaces del texto del correo." : t("I use each sender's own way to leave its list; I never open links in an email's text."))
              : (es ? "No se borra nada y puedes deshacerlo." : t("Nothing is deleted, and you can undo it."))}
          </div>
          <div className="mt-3 flex gap-3">
            <button type="button" className={button} onClick={onConfirm}>
              <Mail size={15} strokeWidth={1.9} /> {es ? "Confirmar" : t("Confirm")}
            </button>
            {plan && mailAlwaysRule(plan) && (
              <button type="button" className={button} onClick={onAlways} title={es ? `La próxima vez lo hago sin preguntar${who}. Siempre puedes deshacerlo.` : t("Next time I do this without asking{who}. You can always undo it.", { who })}>
                {es ? "Permitir siempre" : t("Always allow")}
              </button>
            )}
            <button type="button" className={button} onClick={onNotNow}>
              {es ? "Ahora no" : t("Not now")}
            </button>
          </div>
        </>
      )}
      {state.stage === "working" && <div className="mt-2 text-[13px] text-ink-soft">{es ? "Haciéndolo…" : t("Doing it…")}</div>}
      {state.stage === "done" && (
        <div className="mt-2 text-[13px]">
          {es ? `Hecho: ${state.done ?? 0}.` : t("Done: {count}.", { count: state.done ?? 0 })}
          {kind !== "unsubscribe" && (
            <button type="button" className="ml-3 underline" onClick={onUndo}>
              {es ? "Deshacer" : t("Undo")}
            </button>
          )}
          {state.auto && (
            <div className="mt-1 text-[12.5px] text-ink-soft">
              {es ? "Hecho sin preguntar, como permitiste." : t("Done without asking, as you allowed.")}
              <button type="button" className="ml-2 underline" onClick={onAskAgain}>
                {es ? "Pregúntame antes otra vez" : t("Ask me first again")}
              </button>
            </div>
          )}
        </div>
      )}
      {state.stage === "undone" && <div className="mt-2 text-[13px]">{es ? `Deshecho: ${state.done ?? 0} de vuelta en la bandeja de entrada.` : t("Undone: {count} back in the inbox.", { count: state.done ?? 0 })}</div>}
    </div>
  );
}

/// "Clean up my Downloads": the app's plan in plain words, then what it did, with Undo.
/// Nothing moves before "Tidy it", nothing is deleted, and copies and old installers go
/// to folders of their own to look at.
function TidyCard({
  tidy,
  onTidy,
  onNotNow,
  onUndo,
}: {
  tidy: {
    folder: string;
    spanish: boolean;
    stage: "planning" | "ready" | "working" | "done" | "undone" | "dismissed" | "error";
    plan?: { moves: { from: string; to: string; why: string }[]; by_kind: [string, number][]; copies: number; old_installers: number; copies_folder?: string; old_installers_folder?: string };
    moved?: number;
    left?: [string, string][];
    error?: string;
  };
  onTidy: () => void;
  onNotNow: () => void;
  onUndo: () => void;
}) {
  const es = tidy.spanish;
  const name = tidy.folder.split(/[\\/]/).filter(Boolean).pop() ?? tidy.folder;
  // The folders as named on disk, in the person's language.
  const named = (text: string) =>
    text.replace("Copies to check", tidy.plan?.copies_folder ?? "Copies to check").replace("Installers/Older than a month", tidy.plan?.old_installers_folder ?? "Installers/Older than a month");
  const kinds = (tidy.plan?.by_kind ?? []).map(([kind, n]) => `${kind} ${n}`).join(" · ");
  const total = tidy.plan?.moves.length ?? 0;
  const left = tidy.left ?? [];
  const button =
    "gc-artifact-card flex items-center gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-2 text-[13.5px] font-semibold text-ink transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--m-sage-deep)]";
  return (
    <div className="w-full max-w-[560px] text-[14.5px] leading-6 text-ink">
      <div className="flex items-center gap-2 font-semibold">
        <FolderOpen size={16} strokeWidth={1.9} /> {name}
      </div>
      {tidy.stage === "planning" && <div className="mt-2 text-ink-soft">{es ? "Mirando qué hay en la carpeta…" : t("Looking at what is in the folder…")}</div>}
      {tidy.stage === "error" && <div className="mt-2">{tidy.error}</div>}
      {tidy.stage === "ready" && total === 0 && <div className="mt-2">{es ? "Ya está ordenada: no hay nada que mover." : t("It's already tidy: there's nothing to move.")}</div>}
      {(tidy.stage === "ready" || tidy.stage === "working") && total > 0 && (
        <>
          <div className="mt-2">
            {es ? `Este es el plan. Archivos a ordenar por tipo: ${total}.` : t("Here's the plan. Files to sort into folders by kind: {count}.", { count: total })}
          </div>
          {kinds && <div className="mt-1 text-[13px] text-ink-soft">{kinds}</div>}
          {(tidy.plan?.copies ?? 0) > 0 && (
            <div className="mt-1 text-[13px]">
              {named(es ? `Copias exactas: ${tidy.plan!.copies}. Van a "Copies to check" para que las mires.` : t('Exact copies: {count}. They go to "Copies to check" for you to look at.', { count: tidy.plan!.copies }))}
            </div>
          )}
          {(tidy.plan?.old_installers ?? 0) > 0 && (
            <div className="mt-1 text-[13px]">
              {named(es ? `Instaladores de hace más de un mes: ${tidy.plan!.old_installers}. Van a "Installers/Older than a month".` : t('Installers older than a month: {count}. They go to "Installers/Older than a month".', { count: tidy.plan!.old_installers }))}
            </div>
          )}
          <div className="mt-2 text-[13px] text-ink-soft">
            {es ? "No se borra nada, solo se mueve, y lo puedes deshacer con un clic." : t("Nothing is deleted, only moved, and you can undo it with one click.")}
          </div>
          <div className="mt-3 flex gap-3">
            <button type="button" className={button} disabled={tidy.stage === "working"} onClick={onTidy}>
              <FolderOpen size={15} strokeWidth={1.9} /> {es ? "Ordénala" : t("Tidy it")}
            </button>
            <button type="button" className={button} disabled={tidy.stage === "working"} onClick={onNotNow}>
              {es ? "Ahora no" : t("Not now")}
            </button>
          </div>
        </>
      )}
      {tidy.stage === "done" && (
        <>
          <div className="mt-2">{es ? `Hecho. Archivos movidos: ${tidy.moved}.` : t("Done. Files moved: {count}.", { count: tidy.moved ?? 0 })}</div>
          {left.length > 0 && (
            <div className="mt-1 text-[13px] text-ink-soft">
              {es ? `Se quedan donde estaban: ${left.length} (por ejemplo, ${left[0][0]}: ${left[0][1]}).` : t("Left where they were: {count} (for example {name}: {why}).", { count: left.length, name: left[0][0], why: left[0][1] })}
            </div>
          )}
          <div className="mt-3">
            <button type="button" className={button} onClick={onUndo}>
              <Undo2 size={15} strokeWidth={1.9} /> {es ? "Deshacer" : t("Undo")}
            </button>
          </div>
        </>
      )}
      {tidy.stage === "undone" && <div className="mt-2">{es ? `Deshecho. Archivos de vuelta en su sitio: ${tidy.moved}.` : t("Undone. Files back where they were: {count}.", { count: tidy.moved ?? 0 })}</div>}
    </div>
  );
}

function MadeOnThisPc({ seconds }: { seconds: number }) {
  return (
    <div
      className="mt-1 flex w-fit items-center gap-3 rounded-[14px] px-3.5 py-2.5 text-[13px] text-ink-soft animate-fade-up"
      style={{ background: "color-mix(in srgb, var(--m-sage) 14%, var(--surface-card))" }}
    >
      <svg width="26" height="20" viewBox="0 0 26 20" fill="none" stroke="var(--m-sage-deep)" strokeWidth="1.6" strokeLinejoin="round" aria-hidden="true">
        <rect x="3" y="2" width="20" height="13" rx="2" />
        <path d="M1 18h24" />
        <path d="M9 8.5l3 3 5-5.5" strokeLinecap="round" />
      </svg>
      <span>
        <b className="font-semibold text-ink">{t("Made on this PC in {count} seconds.", { count: seconds })}</b>{" "}
        {t("Nothing was sent anywhere, and there's no limit on how many you make.")}
      </span>
    </div>
  );
}

/** The person's own files an answer was found in, each opened where it is (Hector, 22 Nov:
 * "find my invoices and open them where they are"). */
function FoundFiles({ paths }: { paths: string[] }) {
  return (
    <div className="-mt-1 flex flex-col gap-1">
      {paths.map((path) => {
        const name = path.split(/[\\/]/).pop() || path;
        return (
          <div key={path} className="flex items-center gap-2 text-[12.5px] text-ink-soft">
            <FolderOpen size={13} strokeWidth={1.9} className="shrink-0" />
            <span className="truncate" title={path}>{name}</span>
            <button
              type="button"
              className="shrink-0 underline hover:text-ink"
              onClick={() => void invoke("reveal_export_file", { path }).catch(() => {})}
            >
              {t("Show in folder")}
            </button>
          </div>
        );
      })}
    </div>
  );
}

/** "Worked 42 s · 3 steps" under an answer; the steps on hover. Quick answers get none. */
function WorkLine({ work }: { work: { ms: number; steps: string[] } }) {
  const seconds = Math.round(work.ms / 1000);
  // The Code tab's way of saying it: "42s", "2m 10s".
  const time = seconds < 60 ? `${seconds}s` : seconds % 60 ? `${Math.floor(seconds / 60)}m ${seconds % 60}s` : `${Math.floor(seconds / 60)}m`;
  const steps = work.steps.length === 0 ? "" : work.steps.length === 1 ? t("1 step") : t("{count} steps", { count: work.steps.length });
  return (
    <div className="-mt-1 text-[11.5px] text-ink-faint" title={work.steps.map((step) => t(step)).join(" → ") || undefined}>
      {t("Worked {time}", { time })}
      {steps && ` · ${steps}`}
    </div>
  );
}

function AssistantActivityStrip({
  activity,
  waking = false,
}: {
  activity: AssistantActivityEvent | null;
  /** The engine wasn't in memory when this was sent: it is waking up first. */
  waking?: boolean;
}) {
  const active = activity?.kind ?? "compose";
  // A kind this list does not know falls back to "Writing answer": the app sent "search" (not
  // in the list) when an answer admitted it did not know, and the whole screen crashed reading
  // its label (robot, round-1 set O11, 21 Nov).
  const known = ASSISTANT_ACTIVITY_COPY[active] ?? ASSISTANT_ACTIVITY_COPY.compose;
  const copy = { label: t(known.label), detail: t(known.detail) };
  // With no activity yet it is simply working, so vary the word instead of
  // claiming "Writing answer" when nothing is being written. The real activities
  // (Reading memory, Browsing web) stay exactly as they are — they're informative,
  // and randomising them would trade truth for novelty. Picked once per mount so
  // it can't reshuffle under re-render.
  const [genericLabel] = useState(() => pickLabel(THINKING_LABELS));
  const label = activity?.label ? t(activity.label) : activity ? copy.label : genericLabel;

  // The turtle, doing what GreenCube is doing (Hector, 2026-10-16): it replaces
  // the word and the seconds counter. It moves on EVERY phase — loading a model
  // and reading memory are the slowest, most silent moments, the ones where a
  // student wonders whether it has died.
  // The first answer after GreenCube opens wakes the engine first: the slowest
  // wait there is. Until anything else happens, the turtle is asleep and says
  // why, so it reads as waking up rather than stuck (design 05). Same box every
  // time an engine has to load, not only the first (Hector, 2026-11-11): after
  // switching engines, after pictures freed the memory, after it was unloaded.
  // The backend says "Loading model" whenever it really loads one.
  const loadingEngine = activity?.label === "Loading model" || activity?.label === "Loading a smaller model";
  if ((waking && !activity) || loadingEngine) {
    return (
      <div className="mb-2 flex max-w-[700px] items-center gap-3" role="status" aria-live="polite">
        <TurtleSleeping />
        <div>
          <div className="text-[13.5px] font-medium text-ink">{t("Waking the AI up on your PC")}</div>
          <div className="mt-0.5 max-w-[380px] text-[12px] leading-snug text-ink-faint">
            {waking
              ? t("The first answer after opening GreenCube is the slowest. The next ones come quicker.")
              : t("Loading takes a moment. The next answers come quicker.")}
          </div>
        </div>
      </div>
    );
  }
  return (
    <div className="mb-2 flex max-w-[700px]">
      <TurtleWorking scene={turtleSceneFor(activity)} label={label} />
    </div>
  );
}

// What the turtle does for each activity: reading, surfing the web, writing,
// or a sport while it simply thinks.
function turtleSceneFor(activity: AssistantActivityEvent | null): TurtleScene {
  switch (activity?.kind) {
    case "memory":
    case "files":
    case "vision":
    case "pdf":
      return "read";
    case "web":
      return "web";
    // "compose" ("Reading your conversation", "Writing answer") comes before a
    // single word is on screen, so the pencil waits for the words (WorkingPulse)
    // and the turtle plays a sport meanwhile.
    default:
      return "sport";
  }
}

function PermissionRequiredModal({
  prompt,
  onClose,
  onOpenSettings,
}: {
  prompt: OperatorPermissionPromptEvent;
  onClose: () => void;
  onOpenSettings: () => void;
}) {
  const permissionLabel = formatOperatorPermissionName(prompt.permission_id);
  const permissionHelp = describeOperatorPermissionNeed(prompt.permission_id);

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[520px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--danger)]">
          {t("Approval needed")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">{permissionLabel}</div>
        <div className="mt-3 text-[14px] leading-6 text-ink/80">{permissionHelp}</div>
        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3 text-[12px] leading-6 text-ink/75">
          {prompt.message}
        </div>
        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--hairline)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Not now")}
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded-xl bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
          >
            {t("Open Settings")}
          </button>
        </div>
      </div>
    </div>
  );
}

function AgentActionConfirmModal({
  action,
  busy,
  error,
  onConfirm,
  onCancel,
}: {
  action: AgentPendingActionEvent;
  busy: boolean;
  error: string | null;
  onConfirm: () => void;
  onCancel: () => void;
}) {
  const shownFields = action.fields.filter((field) => field.value.trim().length > 0);

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[600px] rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--eyebrow)]">
          {t("Confirmation required")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">{action.title}</div>
        <div className="mt-2 text-[13px] leading-6 text-ink-soft">
          {action.summary}
        </div>
        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] p-4">
          <div className="mb-3 flex items-center justify-between gap-3">
            <div className="text-[12px] font-medium text-ink">{action.provider}</div>
            <div className="rounded-full bg-[var(--surface-sunken)] px-2 py-0.5 text-[10px] uppercase tracking-[0.14em] text-ink-soft">
              {action.kind}
            </div>
          </div>
          <div className="grid gap-3">
            {shownFields.map((field) => (
              <div key={field.label}>
                <div className="text-[11px] uppercase tracking-[0.12em] text-ink-soft">
                  {field.label}
                </div>
                <div
                  className={`mt-1 rounded-xl border border-[var(--surface-sunken)] bg-[var(--surface-card)] px-3 py-2 text-[12px] leading-5 text-ink ${
                    field.multiline ? "max-h-[180px] overflow-auto whitespace-pre-wrap" : "truncate"
                  }`}
                >
                  {field.value}
                </div>
              </div>
            ))}
          </div>
        </div>
        {error && (
          <div className="mt-3 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[12px] text-[var(--danger)]">
            {error}
          </div>
        )}
        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onCancel}
            disabled={busy}
            className="rounded-lg border border-[var(--border)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink hover:text-ink-rich disabled:opacity-50"
          >
            {t("Cancel")}
          </button>
          <button
            type="button"
            onClick={onConfirm}
            disabled={busy}
            className="rounded-lg bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 disabled:opacity-50"
          >
            {busy ? t("Working...") : t("Confirm")}
          </button>
        </div>
      </div>
    </div>
  );
}

function GoogleConnectRequiredModal({
  prompt,
  status,
  busy,
  statusText,
  error,
  authUrl,
  onClose,
  onOpenSettings,
  onBeginConnect,
  onOpenAuthUrl,
}: {
  prompt: GoogleWorkspaceConnectPromptEvent;
  status: GoogleWorkspaceStatusSnapshot | null;
  busy: boolean;
  statusText: string | null;
  error: string | null;
  authUrl: string | null;
  onClose: () => void;
  onOpenSettings: () => void;
  onBeginConnect: () => void;
  onOpenAuthUrl: () => void;
}) {
  const capabilityLabel = prompt.capability === "calendar" ? "Google Calendar" : "Gmail";
  const buildNeedsDeveloperSetup = status?.client_id_configured === false;
  const accountLabel = status?.account_email ?? "No Google account connected yet";
  const rememberedLabel = status?.remembered_on_device
    ? "Remembered on this device"
    : status?.signed_in
      ? "Signed in, but not durable yet"
      : "Will be remembered after sign-in";
  const connectedAtLabel = formatIntegrationTimestamp(status?.connected_at);
  const primaryLabel = buildNeedsDeveloperSetup
    ? "Open Settings"
    : busy
      ? "Opening sign-in..."
      : `Connect ${capabilityLabel}`;

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[560px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--eyebrow)]">
          {t("Google sign-in")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">
          {buildNeedsDeveloperSetup ? t("One last setup step for this build") : `Connect ${capabilityLabel}`}
        </div>
        <div className="mt-3 text-[14px] leading-6 text-ink/80">
          {buildNeedsDeveloperSetup
            ? t("Normal users should only need a Google sign-in. This app build still needs its Google app configuration in Settings before that simpler flow can work.")
            : t("GreenCube only needs a normal Google sign-in here. Once you finish it, Gmail and Calendar can work in the background and this device will remember that Google account until you disconnect it.")}
        </div>

        <div className="mt-4 grid gap-3 md:grid-cols-2">
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Needed for")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{capabilityLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Account")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{accountLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Sign-in memory")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{rememberedLabel}</div>
            {connectedAtLabel && (
              <div className="mt-1 text-[11px] leading-5 text-ink-soft">
                Connected {connectedAtLabel}
              </div>
            )}
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("App setup")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">
              {status?.client_id_configured === false ? t("Missing") : t("Ready")}
            </div>
          </div>
        </div>

        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3 text-[12px] leading-6 text-ink/75">
          {prompt.message}
        </div>

        {statusText && (
          <div className="mt-4 rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[12px] leading-6 text-ink">
            {statusText}
          </div>
        )}

        {error && (
          <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[12px] leading-6 text-[var(--danger)]">
            {error}
          </div>
        )}

        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--hairline)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Not now")}
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Advanced settings")}
          </button>
          {authUrl && !buildNeedsDeveloperSetup && (
            <button
              type="button"
              onClick={onOpenAuthUrl}
              className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
            >
              {t("Open sign-in page again")}
            </button>
          )}
          <button
            type="button"
            onClick={buildNeedsDeveloperSetup ? onOpenSettings : onBeginConnect}
            disabled={busy}
            className="rounded-xl bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 disabled:opacity-50 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
          >
            {primaryLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
// StreamingBubble — live bubble shown while the model is generating
// ---------------------------------------------------------------------------

function GitHubConnectRequiredModal({
  prompt,
  status,
  flowStatus,
  busy,
  statusText,
  error,
  onClose,
  onOpenSettings,
  onBeginConnect,
  onOpenAuthUrl,
}: {
  prompt: GitHubConnectPromptEvent;
  status: GitHubStatusSnapshot | null;
  flowStatus: GitHubDeviceFlowStatusSnapshot | null;
  busy: boolean;
  statusText: string | null;
  error: string | null;
  onClose: () => void;
  onOpenSettings: () => void;
  onBeginConnect: () => void;
  onOpenAuthUrl: () => void;
}) {
  const capabilityLabel =
    prompt.capability === "issues"
      ? "GitHub issues"
      : prompt.capability === "repositories"
        ? "GitHub repositories"
        : "GitHub";
  const buildNeedsDeveloperSetup = status?.client_id_configured === false;
  const accountLabel = status?.account_login ?? "No GitHub account connected yet";
  const rememberedLabel = status?.remembered_on_device
    ? "Remembered on this device"
    : status?.signed_in
      ? "Signed in, but not durable yet"
      : "Will be remembered after sign-in";
  const connectedAtLabel = formatIntegrationTimestamp(status?.connected_at);
  const primaryLabel = buildNeedsDeveloperSetup
    ? "Open Settings"
    : busy
      ? "Opening sign-in..."
      : "Connect GitHub";
  const userCode = flowStatus?.user_code;
  const verificationUri = flowStatus?.verification_uri;
  const authUrl = flowStatus?.auth_url;

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[560px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--eyebrow)]">
          {t("GitHub sign-in")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">
          {buildNeedsDeveloperSetup ? t("One last setup step for this build") : `Connect ${capabilityLabel}`}
        </div>
        <div className="mt-3 text-[14px] leading-6 text-ink/80">
          {buildNeedsDeveloperSetup
            ? t("Normal users should only need a GitHub sign-in. This app build still needs its GitHub OAuth app configuration in Settings before that simpler flow can work.")
            : t("GreenCube uses a GitHub device sign-in here. Once you approve it, repository and issue actions can work in the background and this device will remember that GitHub account until you disconnect it.")}
        </div>

        <div className="mt-4 grid gap-3 md:grid-cols-2">
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Needed for")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{capabilityLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Account")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{accountLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Sign-in memory")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{rememberedLabel}</div>
            {connectedAtLabel && (
              <div className="mt-1 text-[11px] leading-5 text-ink-soft">
                Connected {connectedAtLabel}
              </div>
            )}
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("App setup")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">
              {status?.client_id_configured === false ? t("Missing") : t("Ready")}
            </div>
          </div>
        </div>

        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3 text-[12px] leading-6 text-ink/75">
          {prompt.message}
        </div>

        {userCode && (
          <div className="mt-4 rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[12px] leading-6 text-ink">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Verification code")}</div>
            <div className="mt-1 text-[22px] font-semibold tracking-[0.2em] text-ink">{userCode}</div>
            {verificationUri && (
              <div className="mt-1 text-[11px] leading-5 text-ink-soft">
                Enter it at {verificationUri}
              </div>
            )}
          </div>
        )}

        {statusText && (
          <div className="mt-4 rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[12px] leading-6 text-ink">
            {statusText}
          </div>
        )}

        {error && (
          <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[12px] leading-6 text-[var(--danger)]">
            {error}
          </div>
        )}

        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--hairline)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Not now")}
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Advanced settings")}
          </button>
          {authUrl && !buildNeedsDeveloperSetup && (
            <button
              type="button"
              onClick={onOpenAuthUrl}
              className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
            >
              {t("Open sign-in page again")}
            </button>
          )}
          <button
            type="button"
            onClick={buildNeedsDeveloperSetup ? onOpenSettings : onBeginConnect}
            disabled={busy}
            className="rounded-xl bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 disabled:opacity-50 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
          >
            {primaryLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

function NotionConnectRequiredModal({
  prompt,
  status,
  flowStatus,
  busy,
  statusText,
  error,
  onClose,
  onOpenSettings,
  onBeginConnect,
  onOpenAuthUrl,
}: {
  prompt: NotionConnectPromptEvent;
  status: NotionStatusSnapshot | null;
  flowStatus: NotionOAuthFlowStatusSnapshot | null;
  busy: boolean;
  statusText: string | null;
  error: string | null;
  onClose: () => void;
  onOpenSettings: () => void;
  onBeginConnect: () => void;
  onOpenAuthUrl: () => void;
}) {
  const capabilityLabel =
    prompt.capability === "search"
      ? "Notion search"
      : prompt.capability === "pages"
        ? "Notion pages"
        : "Notion";
  const buildNeedsDeveloperSetup =
    status?.client_id_configured === false || status?.client_secret_configured === false;
  const accountLabel = status?.workspace_name ?? status?.account_name ?? "No Notion workspace connected yet";
  const rememberedLabel = status?.remembered_on_device
    ? "Remembered on this device"
    : status?.signed_in
      ? "Signed in, but not durable yet"
      : "Will be remembered after sign-in";
  const connectedAtLabel = formatIntegrationTimestamp(status?.connected_at);
  const primaryLabel = buildNeedsDeveloperSetup
    ? "Open Settings"
    : busy
      ? "Opening sign-in..."
      : "Connect Notion";

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[560px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--eyebrow)]">
          {t("Notion sign-in")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">
          {buildNeedsDeveloperSetup ? t("One last setup step for this build") : `Connect ${capabilityLabel}`}
        </div>
        <div className="mt-3 text-[14px] leading-6 text-ink/80">
          {buildNeedsDeveloperSetup
            ? t("Normal users should only need a Notion sign-in. This app build still needs its Notion OAuth app configuration in Settings before that simpler flow can work.")
            : t("GreenCube only needs a normal Notion sign-in here. Once you finish it, Notion search and page creation can work in the background and this device will remember that workspace until you disconnect it.")}
        </div>

        <div className="mt-4 grid gap-3 md:grid-cols-2">
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Needed for")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{capabilityLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Workspace")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{accountLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Sign-in memory")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{rememberedLabel}</div>
            {connectedAtLabel && (
              <div className="mt-1 text-[11px] leading-5 text-ink-soft">Connected {connectedAtLabel}</div>
            )}
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("App setup")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">
              {buildNeedsDeveloperSetup ? t("Missing") : t("Ready")}
            </div>
          </div>
        </div>

        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3 text-[12px] leading-6 text-ink/75">
          {prompt.message}
        </div>

        {statusText && (
          <div className="mt-4 rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[12px] leading-6 text-ink">
            {statusText}
          </div>
        )}

        {error && (
          <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[12px] leading-6 text-[var(--danger)]">
            {error}
          </div>
        )}

        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--hairline)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Not now")}
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Advanced settings")}
          </button>
          {flowStatus?.auth_url && !buildNeedsDeveloperSetup && (
            <button
              type="button"
              onClick={onOpenAuthUrl}
              className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
            >
              {t("Open sign-in page again")}
            </button>
          )}
          <button
            type="button"
            onClick={buildNeedsDeveloperSetup ? onOpenSettings : onBeginConnect}
            disabled={busy}
            className="rounded-xl bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 disabled:opacity-50 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
          >
            {primaryLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

function DropboxConnectRequiredModal({
  prompt,
  status,
  flowStatus,
  busy,
  statusText,
  error,
  onClose,
  onOpenSettings,
  onBeginConnect,
  onOpenAuthUrl,
}: {
  prompt: DropboxConnectPromptEvent;
  status: DropboxStatusSnapshot | null;
  flowStatus: DropboxOAuthFlowStatusSnapshot | null;
  busy: boolean;
  statusText: string | null;
  error: string | null;
  onClose: () => void;
  onOpenSettings: () => void;
  onBeginConnect: () => void;
  onOpenAuthUrl: () => void;
}) {
  const capabilityLabel = prompt.capability === "uploads" ? "Dropbox uploads" : "Dropbox files";
  const buildNeedsDeveloperSetup =
    status?.client_id_configured === false || status?.client_secret_configured === false;
  const accountLabel =
    status?.account_name ?? status?.account_email ?? "No Dropbox account connected yet";
  const rememberedLabel = status?.remembered_on_device
    ? "Remembered on this device"
    : status?.signed_in
      ? "Signed in, but not durable yet"
      : "Will be remembered after sign-in";
  const connectedAtLabel = formatIntegrationTimestamp(status?.connected_at);
  const primaryLabel = buildNeedsDeveloperSetup
    ? "Open Settings"
    : busy
      ? "Opening sign-in..."
      : "Connect Dropbox";

  return (
    <div className="absolute inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6">
      <div className="w-full max-w-[560px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)]">
        <div className="text-[11px] uppercase tracking-[0.28em] text-[var(--eyebrow)]">
          {t("Dropbox sign-in")}
        </div>
        <div className="mt-2 text-[24px] font-semibold text-ink">
          {buildNeedsDeveloperSetup ? t("One last setup step for this build") : `Connect ${capabilityLabel}`}
        </div>
        <div className="mt-3 text-[14px] leading-6 text-ink/80">
          {buildNeedsDeveloperSetup
            ? t("Normal users should only need a Dropbox sign-in. This app build still needs its Dropbox OAuth app configuration in Settings before that simpler flow can work.")
            : t("GreenCube only needs a normal Dropbox sign-in here. Once you finish it, Dropbox file listing and text uploads can work in the background and this device will remember that account until you disconnect it.")}
        </div>

        <div className="mt-4 grid gap-3 md:grid-cols-2">
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Needed for")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{capabilityLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Account")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{accountLabel}</div>
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("Sign-in memory")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">{rememberedLabel}</div>
            {connectedAtLabel && (
              <div className="mt-1 text-[11px] leading-5 text-ink-soft">Connected {connectedAtLabel}</div>
            )}
          </div>
          <div className="rounded-xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3">
            <div className="text-[11px] uppercase tracking-wide text-ink-soft">{t("App setup")}</div>
            <div className="mt-1 text-[13px] font-medium text-ink">
              {buildNeedsDeveloperSetup ? t("Missing") : t("Ready")}
            </div>
          </div>
        </div>

        <div className="mt-4 rounded-2xl border border-[var(--divider)] bg-[var(--surface-card)] px-4 py-3 text-[12px] leading-6 text-ink/75">
          {prompt.message}
        </div>

        {statusText && (
          <div className="mt-4 rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[12px] leading-6 text-ink">
            {statusText}
          </div>
        )}

        {error && (
          <div className="mt-4 rounded-xl border border-[var(--danger-border)] bg-[var(--danger-bg)] px-4 py-3 text-[12px] leading-6 text-[var(--danger)]">
            {error}
          </div>
        )}

        <div className="mt-5 flex justify-end gap-3">
          <button
            type="button"
            onClick={onClose}
            className="rounded-lg border border-[var(--hairline)] bg-transparent px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Not now")}
          </button>
          <button
            type="button"
            onClick={onOpenSettings}
            className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
          >
            {t("Advanced settings")}
          </button>
          {flowStatus?.auth_url && !buildNeedsDeveloperSetup && (
            <button
              type="button"
              onClick={onOpenAuthUrl}
              className="rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-2 text-[13px] text-ink-soft transition-colors hover:border-ink-rich hover:text-ink"
            >
              {t("Open sign-in page again")}
            </button>
          )}
          <button
            type="button"
            onClick={buildNeedsDeveloperSetup ? onOpenSettings : onBeginConnect}
            disabled={busy}
            className="rounded-xl bg-ink-rich px-4 py-2 text-[13px] text-white transition-opacity hover:opacity-90 disabled:opacity-50 shadow-[0_1px_2px_rgba(0,0,0,0.06)]"
          >
            {primaryLabel}
          </button>
        </div>
      </div>
    </div>
  );
}

// A small "still working" pulse shown while the model is generating. Because the
// StreamingBubble only exists during an active generation, this stays visible the
// whole time — so a pause between tokens (a long prefill on a continuation round,
// or a CPU stall on a RAM-tight machine) never reads as a frozen UI.
// No spinner, no box — just the word with a light wave sweeping through it.
// That motion IS the "still working" signal (and it's what makes it feel alive
// rather than paused).
// The card, before it exists.
//
// A web page streams in as readable HTML, so it gets the live code panel. Every
// other artifact is one JSON object that means nothing until its final brace
// arrives, so there is genuinely nothing to preview — and the region simply sat
// BLANK while the model worked. On a 6 tok/s laptop building a full set of
// flashcards, that is a long time looking at nothing, which reads as a freeze.
//
// Deliberately the same silhouette as the finished ArtifactCard, so it settles
// into place rather than being replaced by something a different shape.
function BuildingArtifactCard({
  title,
  kind,
  code,
  items,
}: {
  title: string;
  kind: string;
  code: string;
  items: number;
}) {
  const KIND_LABELS: Record<string, string> = {
    flashcards: t("Building flashcards"),
    quiz: t("Building a quiz"),
    table: t("Building a table"),
    document: t("Writing a document"),
    workspace: t("Building a study set"),
    slides: t("Building your slides"),
  };
  const label = KIND_LABELS[kind] ?? t("Building");
  // Hover reveals the JSON being written, the same idea as the web-page code
  // panel — for anyone who wants proof it is really working rather than a
  // spinner that might mean anything.
  const [showCode, setShowCode] = useState(false);
  // Ghosts of the things about to exist. Capped so a long set does not turn into
  // a wall of grey; one per item that has landed, plus one still forming.
  const ghosts = Math.min(Math.max(items, 1), 6);

  return (
    <div
      className="group mt-3 w-full"
      role="status"
      aria-live="polite"
      onMouseEnter={() => setShowCode(true)}
      onMouseLeave={() => setShowCode(false)}
    >
      <div className="mb-1.5 flex items-center gap-2">
        {/* The turtle stacking blocks while the card is built (Hector, 2026-10-16). */}
        <TurtleWorking scene="build" label={label} quiet />
        <span className="gc-shimmer text-[13.5px] font-medium text-ink">
          {title ? `${label}: ${title}` : `${label}…`}
        </span>
        <span className="ml-auto text-[11px] text-ink-faint opacity-60 transition-opacity group-hover:opacity-100">
          {t("hover to watch")}
        </span>
      </div>

      {showCode ? (
        // The model actually writing it. Same dark editor as a web page, so the
        // "watch it build" idea reads the same way everywhere. A card's JSON
        // arrives as one long line, which sat still at its start; one line per
        // item, wrapped, shows it growing.
        <LiveCodePanel
          title={title || label}
          code={code.replace(/:\[\{/g, ":[\n  {").replace(/\},\{/g, "},\n  {")}
          wrap
          turtle={false}
        />
      ) : kind === "slides" ? (
        // Slides fill in as slides: a 16:9 frame per slide written, the one
        // still being written fainter.
        <div className="grid grid-cols-3 gap-2">
          {Array.from({ length: Math.min(Math.max(items, 1), 12) }).map((_, index, all) => (
            <div
              key={index}
              className="animate-fade-up flex aspect-video flex-col gap-1.5 rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] p-2.5"
              style={{ animationDelay: `${index * 0.05}s`, opacity: index === all.length - 1 ? 0.45 : 0.9 }}
            >
              <span className="block h-2 w-3/5 rounded bg-[var(--accent)]/40" />
              <span className="mt-1 block h-1.5 w-4/5 rounded bg-[var(--surface-sunken)]" />
              <span className="block h-1.5 w-2/3 rounded bg-[var(--surface-sunken)]" />
              <span className="block h-1.5 w-3/4 rounded bg-[var(--surface-sunken)]" />
            </div>
          ))}
        </div>
      ) : (
        <div className="grid gap-1.5">
          {Array.from({ length: ghosts }).map((_, index) => (
            <div
              key={index}
              className="animate-fade-up flex items-center gap-3 rounded-lg border border-[var(--divider)] bg-[var(--surface-card)] px-3 py-2.5"
              // Each ghost arrives a beat after the one above, so the stack
              // reads as filling up rather than flashing into place.
              style={{
                animationDelay: `${index * 0.05}s`,
                // The one still being written is fainter than those that landed.
                opacity: index === ghosts - 1 ? 0.45 : 0.9,
              }}
            >
              <span className="h-5 w-5 shrink-0 rounded bg-[var(--surface-sunken)]" />
              <span className="flex-1">
                <span className="block h-2 w-2/3 rounded bg-[var(--surface-sunken)]" />
                <span className="mt-1.5 block h-2 w-1/3 rounded bg-[var(--surface-sunken)]" />
              </span>
            </div>
          ))}
        </div>
      )}
    </div>
  );
}

// Under an answer still being written: the turtle with a pencil, or a sport
// while a thinking engine reasons before the answer starts.
function WorkingPulse({ label, writing }: { label: string; writing: boolean }) {
  return (
    <div className="mt-2 flex">
      <TurtleWorking scene={writing ? "write" : "sport"} label={label} />
    </div>
  );
}

// A little variety while it works — the same word every single time makes a slow
// machine feel slower. Kept honest (it really is thinking) and calm; nothing here
// claims progress it can't know about.
const THINKING_LABELS = [
  msg("Thinking…"),
  msg("Pondering…"),
  msg("Mulling it over…"),
  msg("Working it out…"),
  msg("Turning it over…"),
  msg("Chewing on it…"),
  msg("Puzzling it out…"),
  msg("Having a think…"),
  msg("Lining it up…"),
  msg("Cooking…"),
];

const WRITING_LABELS = [
  msg("Writing…"),
  msg("Putting it together…"),
  msg("Getting it down…"),
  msg("Typing it up…"),
];

function pickLabel(pool: string[]): string {
  return t(pool[Math.floor(Math.random() * pool.length)]);
}

// The "watch it build" view: while the model writes a web page, show the HTML
// streaming into a little code editor (dark, monospace), auto-scrolled to the
// live edge with a blinking caret — the internal look, like Claude/Codex. When
// the block closes it's replaced by the rendered artifact card.
function LiveCodePanel({ title, code, wrap = false, turtle = true }: { title: string; code: string; wrap?: boolean; turtle?: boolean }) {
  const preRef = useRef<HTMLPreElement>(null);
  useEffect(() => {
    const el = preRef.current;
    if (el) el.scrollTop = el.scrollHeight;
  }, [code]);
  // A card streams as JSON, its line breaks written "\n": shown as lines, and counted as
  // lines ("1 lines" over a whole page of text, Hector, 21 Nov).
  const escapedBreaks = code.match(/\\n/g)?.length ?? 0;
  const shown = escapedBreaks > code.split("\n").length ? code.replace(/\\n/g, "\n").replace(/\\t/g, "  ").replace(/\\"/g, '"') : code;
  const lineCount = shown ? shown.split("\n").length : 0;
  return (
    <>
    {/* Above the dark editor: the turtle's ink would vanish on it. */}
    {turtle && (
      <div className="mt-3">
        <TurtleWorking scene="build" label={`Building ${title}`} quiet />
      </div>
    )}
    <div className={`${turtle ? "mt-1" : "mt-3"} overflow-hidden rounded-xl border border-[var(--hairline)] bg-[#1e1f1a] shadow-[var(--shadow-sm)]`}>
      <div className="flex items-center gap-2 border-b border-white/10 px-3.5 py-2">
        <span className="flex gap-1.5">
          <span className="h-2.5 w-2.5 rounded-full bg-[#e0663f]" />
          <span className="h-2.5 w-2.5 rounded-full bg-[#c9a961]" />
          <span className="h-2.5 w-2.5 rounded-full bg-[var(--accent)]" />
        </span>
        <span className="gc-shimmer-dark text-[12px] font-medium">{t("Building “{title}”…", { title })}</span>
        <span className="ml-auto font-mono text-[11px] tabular-nums text-white/40">{t("{count} lines", { count: lineCount })}</span>
      </div>
      <pre
        ref={preRef}
        className={`no-scrollbar max-h-[260px] overflow-auto px-3.5 py-3 font-mono text-[11.5px] leading-relaxed text-[#d7d3c4] ${
          wrap ? "whitespace-pre-wrap break-words" : ""
        }`}
      >
        <code>
          {shown}
          <span className="inline-block h-3.5 w-[7px] translate-y-[2px] animate-pulse bg-[var(--accent)]" />
        </code>
      </pre>
    </div>
    </>
  );
}

function StreamingBubble({
  raw,
  onOpenArtifact,
  openArtifactKey,
  artifactKey,
}: {
  raw: string;
  onOpenArtifact?: (key: string, artifact: ChatArtifact) => void;
  openArtifactKey?: string | null;
  // The index this message will hold once it's saved, so the open panel and the
  // finalized message's card share one key (no flicker when streaming ends).
  artifactKey?: string;
}) {
  const { thinking, response } = parseThink(raw);
  const extracted = extractChatArtifact(response, false);
  const stripped = stripVerifyFooter(extracted.displayText);
  // Chosen once per reply, via lazy state: this bubble re-renders on every token,
  // so picking inline would reshuffle the word many times a second.
  const [thinkingLabel] = useState(() => pickLabel(THINKING_LABELS));
  const [writingLabel] = useState(() => pickLabel(WRITING_LABELS));

  if (!raw) {
    return (
      <div className="w-full text-[15px] text-ink-soft">
        <WorkingPulse label={thinkingLabel} writing={false} />
      </div>
    );
  }

  // Once the visible answer has started, the reasoning trace is finished — show
  // "Writing…" rather than "Thinking…" so the indicator matches what's happening.
  const hasVisibleAnswer = !!extracted.displayText.trim();

  return (
    <div className="w-full text-[15px] text-ink">
      {thinking && (
        <div className="mb-2">
          {/* Same wave, same weight as every other "still working" label — a
              pulsing glyph here spoke a different visual language right next to
              one. */}
          <div className="mb-1 flex items-center">
            {/* One turtle at a time: once the answer has started, the writing
                turtle under it is the signal, and this heading just names the
                reasoning above. */}
            {hasVisibleAnswer ? (
              <span className="text-[13.5px] font-medium text-ink-soft">{thinkingLabel}</span>
            ) : (
              <TurtleWorking scene="sport" label={thinkingLabel} />
            )}
          </div>
          <div className="pl-3 border-l-2 border-[var(--hairline-strong)] text-[13px] text-ink-soft whitespace-pre-wrap leading-relaxed">
            {thinking}
          </div>
        </div>
      )}
      {stripped.body && <Markdown content={stripped.body} svgPictures />}
      {extracted.streamingWebpage && (
        <LiveCodePanel
          title={extracted.streamingWebpage.title}
          code={extracted.streamingWebpage.html}
        />
      )}
      {extracted.streamingArtifact && (
        <BuildingArtifactCard
          title={extracted.streamingArtifact.title}
          kind={extracted.streamingArtifact.kind}
          code={extracted.streamingArtifact.code}
          items={extracted.streamingArtifact.items}
        />
      )}
      {extracted.artifacts.map((art, i) =>
        art.type === "document" && isInlineDocument(art) ? (
          <InlineDocument key={i} artifact={art} />
        ) : onOpenArtifact && artifactKey && !isDrawnInReply(art) ? (
          <ArtifactCard
            key={i}
            artifact={art}
            isOpen={openArtifactKey === `${artifactKey}:${i}`}
            onOpen={() => onOpenArtifact(`${artifactKey}:${i}`, art)}
          />
        ) : (
          <ChatArtifactView key={i} artifact={art} />
        )
      )}
      {/* One indicator at a time: while the reasoning trace is on screen its own
          heading is the "still working" signal, so repeating the same word
          underneath it would just be the label twice. */}
      {/* The building card is its own "still working" signal, with its own
          clock: a "Thinking… 49s" under it said the same thing twice. A web
          page being written has its own turtle above the code too (two
          turtles on screen, Hector 2026-10-23). */}
      {(!thinking || hasVisibleAnswer) && !extracted.streamingArtifact && !extracted.streamingWebpage && (
        <WorkingPulse label={hasVisibleAnswer ? writingLabel : thinkingLabel} writing={hasVisibleAnswer} />
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// ModelModeBar — Auto / Fast / Reasoning toggle
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// FileChips — row of attached file pills with remove buttons
// ---------------------------------------------------------------------------

// One human-readable line under an attachment's name.
function attachmentCaption(f: AttachedFile): { text: string; danger?: boolean } {
  if (f.isAudio) {
    if (f.isAnalyzing) return { text: f.analysisStage ?? t("Waiting to be heard…") };
    if (f.analysisError) return { text: t("Couldn't listen to this recording"), danger: true };
    return { text: t("Audio · transcribed") };
  }
  if (f.isImage) {
    if (f.isAnalyzing) return { text: f.analysisStage ?? t("Waiting to be read…") };
    if (f.analysisError) return { text: t("Couldn't read this image"), danger: true };
    return { text: t("Image") };
  }
  if (f.unsupportedNotice) return { text: t("Can't read this file. Click to see why"), danger: true };
  const kiloChars = Math.max(1, Math.round(f.content.length / 1000));
  return { text: t("Text · ~{count}k characters", { count: kiloChars }) };
}

// Claude-style attachment cards above the composer: a small preview or file
// glyph, the name, a quiet caption, and a remove button that appears on hover.
// Clicking a card opens the preview dialog showing what GreenCube read.
function FileChips({
  files,
  onRemove,
  onPreview,
}: {
  files: AttachedFile[];
  onRemove: (index: number) => void;
  onPreview: (file: AttachedFile) => void;
}) {
  if (files.length === 0) return null;

  return (
    <div className="flex w-full flex-wrap gap-2 px-1 pb-1">
      {files.map((f, i) => {
        const caption = attachmentCaption(f);
        return (
          <div
            key={f.id}
            title={f.unsupportedNotice ?? f.analysisError ?? f.name}
            role="button"
            tabIndex={0}
            onClick={() => onPreview(f)}
            onKeyDown={(e) => {
              if (e.key === "Enter" || e.key === " ") onPreview(f);
            }}
            className="animate-fade-up group relative flex max-w-[168px] cursor-pointer items-center gap-1.5 rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] py-1 pl-1.5 pr-6 shadow-[var(--shadow-xs)] transition-colors hover:bg-[var(--surface-sunken)]"
          >
            {f.isImage && f.previewUrl ? (
              <img
                src={f.previewUrl}
                alt={f.name}
                className={`h-6 w-6 shrink-0 rounded-md object-cover ${
                  f.isAnalyzing || f.analysisError ? "opacity-60" : ""
                }`}
              />
            ) : f.isAudio ? (
              <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-[var(--surface-sunken)] text-ink-soft">
                <svg width="11" height="11" viewBox="0 0 16 16" fill="none">
                  <path d="M6 12.5V4l7-1.5V11" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
                  <circle cx="4.5" cy="12.5" r="1.8" stroke="currentColor" strokeWidth="1.4" />
                  <circle cx="11.5" cy="11" r="1.8" stroke="currentColor" strokeWidth="1.4" />
                </svg>
              </span>
            ) : (
              <span className="flex h-6 w-6 shrink-0 items-center justify-center rounded-md bg-[var(--surface-sunken)] text-ink-soft">
                <svg width="11" height="11" viewBox="0 0 16 16" fill="none">
                  <path
                    d="M4 2h6l4 4v8a2 2 0 01-2 2H4a2 2 0 01-2-2V4a2 2 0 012-2z"
                    stroke="currentColor"
                    strokeWidth="1.4"
                    fill="none"
                  />
                  <path d="M10 2v4h4" stroke="currentColor" strokeWidth="1.4" />
                </svg>
              </span>
            )}
            <span className="min-w-0">
              <span className="block truncate text-[11px] font-medium leading-4 text-ink">
                {f.name}
              </span>
              {/* A file still being read is "working", so it waves like every
                  other working state instead of sitting there as dead text. */}
              <span
                className={`block truncate text-[9.5px] leading-3 ${
                  caption.danger
                    ? "text-[var(--danger)]"
                    : f.isAnalyzing
                      ? "gc-shimmer"
                      : "text-ink-faint"
                }`}
              >
                {caption.text}
              </span>
            </span>
            <button
              type="button"
              onClick={(e) => {
                e.stopPropagation();
                onRemove(i);
              }}
              aria-label={`Remove ${f.name}`}
              className="absolute right-1 top-1/2 flex h-4 w-4 -translate-y-1/2 cursor-pointer items-center justify-center rounded-full border-0 bg-transparent text-ink-faint opacity-0 transition-all duration-fast ease-spring hover:scale-110 hover:bg-[var(--chip-warm)] hover:text-ink group-hover:opacity-100 active:scale-90"
            >
              <svg width="9" height="9" viewBox="0 0 24 24" fill="none">
                <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" />
              </svg>
            </button>
          </div>
        );
      })}
    </div>
  );
}

// ---------------------------------------------------------------------------
// PaperclipButton
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Large file warning
// ---------------------------------------------------------------------------

// Files totalling more than this character count will trigger the slow warning.
const LARGE_FILE_CHARS_THRESHOLD = 8_000;
const LARGE_FILE_WARN_KEY = "gc_skip_large_file_warn";

function LargeFileWarning({
  files,
  onDismiss,
  onDismissPermanently,
}: {
  files: AttachedFile[];
  onDismiss: () => void;
  onDismissPermanently: () => void;
}) {
  const totalChars = files.reduce((s, f) => s + f.content.length, 0);
  if (totalChars < LARGE_FILE_CHARS_THRESHOLD) return null;

  return (
    <div className="flex items-center gap-2 bg-[var(--success-bg)] border border-[var(--success-border)] text-[var(--success-ink)] text-[12px] px-3 py-1.5 rounded-lg">
      <span aria-hidden className="inline-block h-1.5 w-1.5 rounded-full bg-[var(--success)]" />
      <span className="flex-1">{t("Large file attached — first response will take longer while the model reads it.")}</span>
      <button
        type="button"
        onClick={onDismiss}
        className="shrink-0 underline cursor-pointer bg-transparent border-0 text-[var(--success-ink)] hover:text-ink text-[12px] p-0"
      >
        {t("Got it")}
      </button>
      <span className="text-[var(--success-border)]">·</span>
      <button
        type="button"
        onClick={onDismissPermanently}
        className="shrink-0 cursor-pointer bg-transparent border-0 text-[var(--success)] hover:text-ink text-[12px] p-0 whitespace-nowrap"
      >
        {t("Don't show again")}
      </button>
    </div>
  );
}

// ---------------------------------------------------------------------------
// Context token estimation
// ---------------------------------------------------------------------------

// Conservative estimate: ~3 chars per token for code, which is the typical
// content users attach. Using a lower number avoids false negatives.
const CHARS_PER_TOKEN = 3;
// Overhead for system prompt + conversation history/summary already in context.
const CONTEXT_OVERHEAD_TOKENS = 600;

function estimatePromptTokens(files: AttachedFile[], message: string): number {
  const fileChars = files.reduce((sum, f) => sum + f.content.length, 0);
  const msgChars = message.length;
  return CONTEXT_OVERHEAD_TOKENS + Math.ceil((fileChars + msgChars) / CHARS_PER_TOKEN);
}

function ContextWarning({
  files,
  message,
  contextSize,
}: {
  files: AttachedFile[];
  message: string;
  contextSize: number;
}) {
  if (contextSize === 0 || (files.length === 0 && message.length < 200)) return null;

  // Documents are chunked by the study pipeline (and truncated on the plain
  // chat path), so they never blow the context window — uploading many/large
  // PDFs is a core use case, not a crash risk. Don't scare the user off it.
  const hasDocuments = files.some((f) => !f.isImage && f.content.trim().length > 0);
  if (hasDocuments) return null;

  const estimated = estimatePromptTokens(files, message);
  const ratio = estimated / contextSize;

  if (ratio < 0.65) return null;

  const isOver = ratio >= 0.9;
  const color = isOver ? "text-[var(--danger)]" : "text-[var(--success)]";
  const tip = isOver
    ? t("Very likely to crash — remove some files or start a new conversation.")
    : t("Response may be cut short. Consider a smaller file or a model with a larger context.");

  return (
    <div className={`text-[11px] px-1 flex items-center gap-1 ${color}`}>
      <span>⚠</span>
      <span>
        {t("~{estimated} tokens estimated · limit {limit} —", { estimated: estimated.toLocaleString(), limit: contextSize.toLocaleString() })}{" "}
        {tip}
      </span>
    </div>
  );
}

// Warns when the conversation itself (not the current message) has grown large
// enough that the backend will start dropping the oldest turns to fit the
// window — the point where the model "forgets" earlier context and gets sloppy.
// On a small RAM-clamped window this happens sooner, so we nudge a fresh chat.
function LongChatWarning({
  messages,
  contextSize,
  contextStatus,
  onNewChat,
}: {
  messages: Message[];
  contextSize: number;
  contextStatus?: ConversationContextStatus | null;
  onNewChat?: () => void;
}) {
  if (contextSize === 0 || messages.length < 4) return null;

  // Prefer the backend's live post-compaction status so a freshly compacted chat
  // doesn't falsely show a "long chat" nudge from old folded-away turns.
  if (contextStatus && contextStatus.context_window > 0) {
    if (contextStatus.fill_percent < 92) return null;
  } else {
    // Counted as the engine reads it: a past card or page is a one-line note there, so a
    // chat of two 17,000-character pages said "Long chat" after two messages (robot, 2026-11-03).
    const asTheEngineReadsIt = (content: string) =>
      content.replace(/<greencube_(webpage|artifact)\b[\s\S]*?<\/greencube_\1>/g, "[card]");
    const chars = messages.reduce((sum, m) => sum + asTheEngineReadsIt(m.content).length, 0);
    const estimated = Math.ceil(chars / CHARS_PER_TOKEN);
    if (estimated < contextSize * 0.9) return null;
  }

  // Quiet, borderless, centred — a whisper, not an alert.
  return (
    <div className="mx-auto flex items-center justify-center gap-1.5 text-[11px] text-ink-faint">
      <span>{t("Long chat — older messages are being summarized to keep going.")}</span>
      {onNewChat && (
        <button
          type="button"
          onClick={onNewChat}
          className="shrink-0 cursor-pointer border-0 bg-transparent p-0 font-medium text-[var(--accent-strong)] transition-opacity hover:opacity-75"
        >
          {t("Start fresh")}
        </button>
      )}
    </div>
  );
}

function DropOverlay({ visible }: { visible: boolean }) {
  if (!visible) return null;

  return (
    <div className="pointer-events-none absolute inset-0 z-20 flex items-center justify-center bg-ink/[0.04] backdrop-blur-[1px]">
      <div className="rounded-2xl border-2 border-dashed border-ink-faint bg-white/90 px-6 py-5 text-center shadow-[0_16px_40px_rgba(0,0,0,0.08)]">
        <div className="text-[14px] font-medium text-ink">{t("Drop files to attach them")}</div>
        <div className="mt-1 text-[12px] text-ink-soft">
          {t("Images, Word (.docx), text PDFs, text files, and code files work here. Scanned (image-only) PDFs and old .doc files aren't readable — upload photos for scans, or save Word files as .docx / PDF.")}
        </div>
      </div>
    </div>
  );
}

// Model status pill — sits below the composer on the home view. Brand
// moment: a small warm-ink 2D "cube" (rounded square) that rotates
// slowly to signal the model is alive. Static text for now; will wire to
// real hot-start / loading / ready state in the optimization branch.
function ModelStatus({
  modelLabel,
  directMode,
  networked,
  compact = false,
}: {
  modelLabel: string;
  directMode: boolean;
  networked: boolean;
  compact?: boolean;
}) {
  const cloud = /\bAPI\s*\(/i.test(modelLabel);
  const providerGoverned = /^Llama\b/i.test(modelLabel);
  // The answer policy (Standard / Direct / the provider's own) is real, but the
  // words mean nothing to someone who did not build this, so the pill says only
  // where the words go and which model answers. The policy stays in the tooltip.
  const governance = providerGoverned ? t("Meta policy") : directMode ? t("Direct") : t("Standard");
  const route = cloud ? t("Cloud") : networked ? t("On your computer + web") : t("On your computer");
  const display = compact
    ? cloud
      ? `${route} · ${modelLabel}`
      : `${modelLabel || t("local model")}`
    : `${route} · ${modelLabel || t("local model")}`;
  const title = cloud
    ? t("{model}. The external provider's usage and privacy terms apply.", { model: modelLabel })
    : networked
      ? t("{model} generates locally, but live web requests leave this device. {policy} answer policy.", { model: modelLabel || t("The selected model"), policy: governance })
      : t("{model} generates on this device. {policy} answer policy.", { model: modelLabel || t("The selected model"), policy: governance });

  return (
    <div
      title={title}
      className={`${compact ? "max-w-[260px] text-[10.5px] text-ink-faint" : "mb-4 mt-3.5 max-w-[430px] text-[12px] text-ink-soft"} flex items-center gap-1.5 tracking-wide`}
    >
      <svg width="11" height="11" viewBox="0 0 24 24" fill="none" className="shrink-0">
        {cloud ? (
          <path d="M7 18h10a4 4 0 00.7-7.94A6 6 0 006.3 8.7 4.7 4.7 0 007 18z" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" strokeLinejoin="round" />
        ) : (
          <>
            <rect x="5" y="11" width="14" height="9" rx="2" stroke="currentColor" strokeWidth="1.8" />
            <path d="M8 11V8a4 4 0 018 0v3" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" />
          </>
        )}
      </svg>
      <span className="truncate">{display}</span>
    </div>
  );
}

// Pending-response indicator — shown the instant a message is sent, before
// the classifier or stream produces anything. The window must never look
// frozen: there is always either this, a stream, or the agent row.
// ---------------------------------------------------------------------------
// Agent activity row — a single status row shown while a computer-use task
// runs, in place of a step-by-step transcript. Shows what the agent is
// actually doing right now ("Opening Notepad…", "Writing…"); click to expand
// the full action log. Inline Stop button.
// ---------------------------------------------------------------------------

// Shown while the agent's model engine is still loading, before the first
// action lands.
const ENGINE_PHRASES = [
  msg("Warming up the engine"),
  msg("Loading the model"),
  msg("Getting things ready"),
];

// Plain-language status for the most recent action — Codex-style, literal.
function phraseForStep(step: AgentStepPayload): string {
  const a = step.action;
  switch (a.type) {
    case "launch_app":
      return t("Opening {app}", { app: a.name ?? a.target ?? t("the app") });
    case "type":
    case "set_value":
    case "set_value_by_name":
      return t("Writing");
    case "click":
    case "click_by_name":
      return a.target ? t("Clicking {target}", { target: a.target }) : t("Clicking");
    case "focus":
    case "focus_by_name":
      return t("Selecting a field");
    case "key":
      return t("Pressing {key}", { key: a.key ?? t("a key") });
    case "scroll":
      return t("Scrolling");
    case "read_text":
      return t("Reading the screen");
    case "wait":
      return t("Waiting a moment");
    case "done":
      return t("Finishing up");
    default:
      return t("Working");
  }
}

function Spinner() {
  return (
    <span className="inline-block w-3.5 h-3.5 border-2 border-ink-rich border-t-transparent rounded-full animate-spin shrink-0" />
  );
}

// One line in the expanded action log.
function AgentStepDetail({ step }: { step: AgentStepPayload }) {
  const idx = step.action_index ?? 0;
  const showThinking = idx === 0 && !!step.thinking;
  return (
    <div className="py-0.5">
      {showThinking && (
        <div className="text-[12px] text-ink-soft mb-0.5">{step.thinking}</div>
      )}
      <div className="flex items-start gap-1.5 text-[12px]">
        <span className={step.ok ? "text-ink" : "text-[var(--danger)]"}>
          {step.ok ? "✓" : "⚠"}
        </span>
        <code className="text-ink break-all">{formatAgentAction(step.action)}</code>
      </div>
      {!step.ok && step.error && (
        <div className="text-[11px] text-[var(--danger)] pl-4">{step.error}</div>
      )}
      {step.read_result && (
        <div className="text-[11px] text-ink-soft pl-4">{t("read: {text}", { text: step.read_result })}</div>
      )}
    </div>
  );
}

function AgentActivityRow({
  steps,
  onStop,
}: {
  steps: AgentStepPayload[];
  onStop: () => void;
}) {
  const [expanded, setExpanded] = useState(false);
  const [bootIndex, setBootIndex] = useState(0);

  // Before the first action lands the engine is still loading.
  const booting = steps.length === 0;

  // Rotate the engine phrase while still booting.
  useEffect(() => {
    if (!booting) return;
    const t = setInterval(
      () => setBootIndex((i) => (i + 1) % ENGINE_PHRASES.length),
      2600
    );
    return () => clearInterval(t);
  }, [booting]);

  // While working, the label is the real plain-language status of the most
  // recent action — not a timer-driven word.
  const label = booting
    ? t(ENGINE_PHRASES[bootIndex])
    : phraseForStep(steps[steps.length - 1]);

  return (
    <div className="max-w-[80%] w-full flex flex-col gap-1">
      <div
        className="flex items-center gap-2.5 px-5 py-3.5 rounded-[22px] bg-[var(--surface-card)]"
        style={{ boxShadow: "0 1px 2px rgba(0,0,0,0.05), 0 8px 28px rgba(0,0,0,0.09)" }}
      >
        <Spinner />
        <button
          type="button"
          onClick={() => !booting && setExpanded((e) => !e)}
          disabled={booting}
          className="flex items-center gap-2 flex-1 text-left bg-transparent border-0 p-0 cursor-pointer disabled:cursor-default min-w-0"
        >
          <span className="text-[14px] text-ink truncate">
            {label}
            <span className="animate-pulse">…</span>
          </span>
          {!booting && (
            <span className="text-[11px] text-ink-soft shrink-0">
              {expanded ? t("▾ hide") : t("▸ details")}
            </span>
          )}
        </button>
        <button
          type="button"
          onClick={onStop}
          className="shrink-0 text-[12px] px-3 py-1 rounded-md bg-[var(--red)] hover:bg-[var(--danger-strong)] text-white border-0 cursor-pointer"
        >
          {t("Stop")}
        </button>
      </div>
      {booting && (
        <div className="px-4 text-[11px] text-ink-soft">
          {t("The first run can take a moment while the model loads.")}
        </div>
      )}
      {expanded && !booting && (
        <div className="px-4 py-2 rounded-xl bg-[var(--surface-card)] border border-[var(--hairline)] max-h-64 overflow-y-auto no-scrollbar shadow-[0_1px_2px_rgba(0,0,0,0.03)]">
          {steps.map((s, i) => (
            <AgentStepDetail key={i} step={s} />
          ))}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// FolderPicker — compact popover for selecting / creating memory folders
// ---------------------------------------------------------------------------

function FolderPicker({
  folders,
  selected,
  onSelect,
  onCreate,
}: {
  folders: Array<{ path: string; title: string }>;
  selected: string | null;
  onSelect: (path: string | null) => void;
  onCreate: (name: string) => Promise<void>;
}) {
  const [open, setOpen] = useState(false);
  const [creating, setCreating] = useState(false);
  const [newName, setNewName] = useState("");
  const [saving, setSaving] = useState(false);
  const [filterQuery, setFilterQuery] = useState("");
  const [expandedPaths, setExpandedPaths] = useState<Set<string>>(new Set());
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);
  const filterRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!open) return;
    setFilterQuery("");
    // Auto-expand ancestors of the currently selected folder
    if (selected) {
      const parts = selected.split("/");
      const ancestors = new Set<string>();
      for (let i = 1; i < parts.length; i++) {
        ancestors.add(parts.slice(0, i).join("/"));
      }
      setExpandedPaths(ancestors);
    } else {
      setExpandedPaths(new Set());
    }
    function handleClickOutside(e: MouseEvent) {
      if (containerRef.current && !containerRef.current.contains(e.target as Node)) {
        setOpen(false);
        setCreating(false);
        setNewName("");
      }
    }
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, [open]);

  useEffect(() => {
    if (open && folders.length >= 5) {
      setTimeout(() => filterRef.current?.focus(), 0);
    }
  }, [open, folders.length]);

  useEffect(() => {
    if (creating) inputRef.current?.focus();
  }, [creating]);

  const showSearch = folders.length >= 5;
  const filteredFolders = filterQuery.trim()
    ? folders.filter((f) =>
        f.title.toLowerCase().includes(filterQuery.trim().toLowerCase()) ||
        f.path.toLowerCase().includes(filterQuery.trim().toLowerCase())
      )
    : folders;
  const selectedTitle = folders.find((f) => f.path === selected)?.title ?? null;

  function toggleExpand(path: string) {
    setExpandedPaths((prev) => {
      const next = new Set(prev);
      if (next.has(path)) next.delete(path);
      else next.add(path);
      return next;
    });
  }

  function folderHasChildren(path: string): boolean {
    return folders.some((f) => f.path.startsWith(path + "/"));
  }

  function getDirectChildren(parentPath: string): Array<{ path: string; title: string }> {
    const depth = parentPath.split("/").length;
    return folders.filter(
      (f) => f.path.startsWith(parentPath + "/") && f.path.split("/").length === depth + 1
    );
  }

  function renderFolderTree(parentPath: string | null, depth: number) {
    const items =
      parentPath === null
        ? folders.filter((f) => !f.path.includes("/"))
        : getDirectChildren(parentPath);

    return items.map((f) => {
      const hasKids = folderHasChildren(f.path);
      const isExpanded = expandedPaths.has(f.path);
      const isSelected = selected === f.path;

      return (
        <div key={f.path}>
          <div
            className={`flex items-center transition-colors hover:bg-[var(--surface-sunken)] ${isSelected ? "bg-[var(--success-bg)]" : ""}`}
            style={{ paddingLeft: `${6 + depth * 14}px` }}
          >
            {hasKids ? (
              <button
                type="button"
                onClick={() => toggleExpand(f.path)}
                className="shrink-0 w-5 h-7 flex items-center justify-center text-[9px] text-ink-soft hover:text-ink border-0 bg-transparent cursor-pointer"
              >
                {isExpanded ? "▾" : "▸"}
              </button>
            ) : (
              <span className="shrink-0 w-5" />
            )}
            <button
              type="button"
              onClick={() => { onSelect(f.path); setOpen(false); }}
              className={`flex-1 text-left pr-3 py-1.5 text-[12px] truncate border-0 bg-transparent cursor-pointer ${
                isSelected ? "text-ink font-semibold" : "text-ink"
              }`}
            >
              {f.title}
            </button>
          </div>
          {hasKids && isExpanded && renderFolderTree(f.path, depth + 1)}
        </div>
      );
    });
  }

  async function handleCreate() {
    const name = newName.trim();
    if (!name || saving) return;
    setSaving(true);
    try {
      await onCreate(name);
      setCreating(false);
      setNewName("");
    } catch {
      // leave input open so user can retry
    } finally {
      setSaving(false);
    }
  }

  return (
    <div ref={containerRef} className="relative shrink-0">
      <button
        type="button"
        onClick={() => setOpen((o) => !o)}
        className={`flex items-center gap-1 text-[11px] transition-colors bg-transparent border-0 p-0 cursor-pointer ${
          selectedTitle ? "font-semibold text-ink hover:text-ink-rich" : "text-ink-soft hover:text-ink"
        }`}
      >
        <svg width="11" height="11" viewBox="0 0 16 16" className="shrink-0">
          <path
            d="M1 3.5A1.5 1.5 0 012.5 2h3.379a1.5 1.5 0 011.06.44l.622.621A1.5 1.5 0 008.62 3.5H13.5A1.5 1.5 0 0115 5v6a1.5 1.5 0 01-1.5 1.5h-11A1.5 1.5 0 011 11V3.5z"
            stroke="currentColor"
            strokeWidth="1.4"
            fill={selectedTitle ? "currentColor" : "none"}
          />
        </svg>
        <span className="whitespace-nowrap">{selectedTitle ?? t("Organize into folder")}</span>
        <svg width="8" height="8" viewBox="0 0 10 10" fill="none" className="opacity-50">
          <path d="M2 3.5L5 6.5L8 3.5" stroke="currentColor" strokeWidth="1.5" strokeLinecap="round"/>
        </svg>
      </button>

      {open && (
        <div className="absolute bottom-full mb-2 right-0 bg-[var(--surface-card)] border border-[var(--hairline)] rounded-xl shadow-lg py-1 min-w-[210px] max-h-[300px] overflow-y-auto no-scrollbar z-20">
          <div className="px-3 pb-2 pt-1.5 text-[10.5px] leading-snug text-ink-faint">
            {t("Keep related chats together")}
          </div>
          {showSearch && (
            <div className="px-2 pt-1 pb-1.5 sticky top-0 bg-[var(--surface-card)] border-b border-[var(--surface-sunken)]">
              <input
                ref={filterRef}
                type="text"
                value={filterQuery}
                onChange={(e) => setFilterQuery(e.target.value)}
                placeholder={t("Search folders...")}
                className="w-full text-[11px] border border-[var(--hairline)] rounded px-2 py-1 outline-none text-ink placeholder:text-ink-soft"
              />
            </div>
          )}
          {!filterQuery.trim() && (
            <button
              type="button"
              onClick={() => { onSelect(null); setOpen(false); }}
              className={`w-full text-left px-3 py-1.5 text-[12px] hover:bg-[var(--surface-sunken)] transition-colors ${
                !selected ? "text-ink font-semibold" : "text-ink"
              }`}
            >
              {t("No folder — just recent chats")}
            </button>
          )}
          {filterQuery.trim() ? (
            filteredFolders.length === 0 ? (
              <div className="px-3 py-1.5 text-[12px] text-ink-soft">{t("No matches")}</div>
            ) : (
              filteredFolders.map((f) => (
                <button
                  key={f.path}
                  type="button"
                  onClick={() => { onSelect(f.path); setOpen(false); }}
                  className={`w-full text-left px-3 py-1.5 text-[12px] hover:bg-[var(--surface-sunken)] transition-colors truncate ${
                    selected === f.path ? "text-ink font-semibold" : "text-ink"
                  }`}
                >
                  {f.title}
                </button>
              ))
            )
          ) : (
            renderFolderTree(null, 0)
          )}
          <div className="border-t border-[var(--surface-sunken)] mt-1 pt-1 sticky bottom-0 bg-[var(--surface-card)]">
            {creating ? (
              <div className="px-2 py-1 flex items-center gap-1">
                <input
                  ref={inputRef}
                  type="text"
                  value={newName}
                  onChange={(e) => setNewName(e.target.value)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter") handleCreate();
                    if (e.key === "Escape") { setCreating(false); setNewName(""); }
                  }}
                  placeholder={t("Folder name")}
                  disabled={saving}
                  className="flex-1 text-[11px] border border-[var(--hairline)] rounded px-1.5 py-0.5 outline-none text-ink min-w-0"
                />
                <button
                  type="button"
                  onClick={handleCreate}
                  disabled={saving || !newName.trim()}
                  className="text-[11px] text-ink cursor-pointer bg-transparent border-0 p-0 disabled:opacity-40 shrink-0 hover:underline"
                >
                  {saving ? "…" : "✓"}
                </button>
              </div>
            ) : (
              <button
                type="button"
                onClick={() => setCreating(true)}
                className="w-full text-left px-3 py-1.5 text-[12px] text-ink-soft hover:bg-[var(--surface-sunken)] hover:text-ink transition-colors flex items-center gap-1.5"
              >
                <span className="text-[14px] leading-none">+</span>
                <span>{t("New folder")}</span>
              </button>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// MainArea
// ---------------------------------------------------------------------------


// Did this message ask GreenCube to remember something about the person?
//
// Mirrors asks_to_be_remembered in commands.rs deliberately. The prompt block it
// gates was not enough on its own: asked to remember a peanut allergy, the model
// replied "I'll store your allergy information in my memory" and stored nothing.
// An instruction is a request; at this model size it is not a mechanism, and a
// confident false promise about an allergy is the worst thing this app could
// say. So the truth is now stated by the interface, which cannot be talked out
// of it.
//
// Same rule as the backend: the first person must come AFTER the cue, so "what
// year should I remember for the treaty" and "remember the French Revolution"
// do not fire.
function asksToBeRemembered(message: string): boolean {
  const lower = message.toLowerCase();
  if (lower.includes("do you remember") || lower.includes("did you remember")) return false;

  const CUES = [
    "remember", "don't forget", "dont forget", "keep in mind",
    "make a note", "note this", "save this", "memorize", "memorise",
  ];
  const ABOUT_ME = ["i ", "i'm", "im ", "my ", "me ", "mine"];
  const SKIPPABLE = ["that", "the", "fact", "please", "this", "about"];

  return CUES.some((cue) =>
    lower
      .split(cue)
      .slice(1)
      .some((tail) => {
        let rest = tail.replace(/^[\s:,-]+/, "");
        for (;;) {
          const word = SKIPPABLE.find(
            (w) => rest.startsWith(w) && !/^[a-z0-9]/.test(rest.slice(w.length)),
          );
          if (!word) break;
          rest = rest.slice(word.length).replace(/^[\s:,-]+/, "");
        }
        return ABOUT_ME.some((marker) => rest.startsWith(marker));
      }),
  );
}

export default function MainArea({
  conversationId,
  onConversationCreated,
  onConversationUpdated,
  onStreamingChange,
  onOpenSetup,
  onNewChat,
  bgIsGenerating = false,
  initialDraft = "",
  autoSubmitInitialDraft = false,
  initialWorkTicketId = null,
  initialOnlineAccess,
  onInitialDraftConsumed,
  onDraftStateChange,
  onRequestSettled,
  onStopReady,
}: Props) {
  // A half-written message survives leaving the chat. MainArea is REMOUNTED on
  // every navigation (App passes key={navigationKey}), so component state is
  // destroyed on the way out — the draft has to live outside the component or
  // it cannot survive at all. Per conversation, because a draft belongs to the
  // chat it was written in; localStorage rather than memory so it also survives
  // closing the app, which is when losing one stings most.
  const [inputValue, setInputValue] = useState(() => initialDraft || readDraft(conversationId));
  const initialDraftSubmittedRef = useRef(false);
  const initialWorkTicketRef = useRef(initialWorkTicketId);
  const setInputValueAndDraft = useCallback(
    (next: string) => {
      setInputValue(next);
      writeDraft(conversationId, next);
    },
    [conversationId],
  );
  // The first thing to try: picked during setup, it waits in the box; the three
  // cards show under the box until the first message ever (design 05).
  const [showFirstTry, setShowFirstTry] = useState(() => !firstMessageSent());
  // Set at send time when the engine isn't in memory yet (a cold start). Kept
  // outside the component too: sending from home can remount this view.
  const [engineWaking, setEngineWakingState] = useState(() => coldStart.waking);
  const setEngineWaking = (value: boolean) => {
    coldStart.waking = value;
    setEngineWakingState(value);
  };
  // Under the very first answer made offline, once: "Made on this PC in N s"
  // (design 04). The seconds are theirs, timed from send to the last word.
  const [madeOnPcSeconds, setMadeOnPcSeconds] = useState<number | null>(null);
  const firstAnswerTimer = coldStart.firstAnswer;
  useEffect(() => {
    if (conversationId) return;
    const fill = () => {
      const prompt = pickedPrompt();
      if (prompt) setInputValue((current) => current || prompt);
    };
    fill();
    window.addEventListener(FIRST_TRY_READY_EVENT, fill);
    return () => window.removeEventListener(FIRST_TRY_READY_EVENT, fill);
  }, [conversationId]);
  // "Try it" on the What's new card puts its prompt in the box.
  useEffect(() => {
    const put = (event: Event) => {
      const prompt = (event as CustomEvent<string>).detail;
      if (typeof prompt === "string" && prompt) setInputValueAndDraft(prompt);
    };
    window.addEventListener(TRY_PROMPT_EVENT, put);
    return () => window.removeEventListener(TRY_PROMPT_EVENT, put);
  }, [setInputValueAndDraft]);
  const [messages, setMessages] = useState<Message[]>([]);
  // Which model answers, surfaced in the composer. Loaded once: the catalog
  // only changes when the user downloads or removes one in Settings, and both
  // paths come back through here on close.
  const [models, setModels] = useState<CatalogModel[]>([]);
  const [selectedModelId, setSelectedModelId] = useState<string | null>(null);
  // Whether this machine can hold a second model for reading images. Defaults
  // to true so a failed check never removes a working feature — the backend
  // refuses anyway, so the worst case is the old behaviour, not a wrong block.
  const [imageReadingAvailable, setImageReadingAvailable] = useState(true);
  // Shown once when images are dropped and cannot be read.
  const [skippedImagesNotice, setSkippedImagesNotice] = useState<string | null>(null);
  // Set when the block is only the CURRENT model's lack of eyes, and a model
  // that can see is installed — then the notice carries a one-click switch.
  // "This looks like a project — open it in Code?" Holds the message to carry
  // over. Arrives BEFORE the answer (the router decides in a millisecond), so
  // taking it can stop the chat before it writes code that Code would then
  // write again with a different engine.
  const [codeOffer, setCodeOffer] = useState<string | null>(null);
  // The same for pictures: "open it in Images?".
  const [imageOffer, setImageOffer] = useState<string | null>(null);
  // A page the user has not agreed to wait for yet: the message is on screen,
  // not sent, until they answer.
  const [deckChoice, setDeckChoice] = useState<{ text: string; spanish: boolean } | null>(null);
  // "Reply to Ana saying...": the address and subject from Ana's own email (sent by the app),
  // the engine's words as the editable text, and nothing sent until Send is pressed.
  const [mailDraft, setMailDraft] = useState<{
    to: string;
    subject: string;
    inReplyTo: string;
    body: string;
    /** A forwarded email, put under the note the engine writes. */
    forward?: string;
    /** Messages on screen when a rewrite was asked: the card waits for the reply after them. */
    since?: number;
    /** What the card said before that rewrite. */
    was?: string;
    stage: "waiting" | "ready" | "sending" | "sent" | "dismissed" | "error";
    error?: string;
    /** Its kept copy in the chat (see `save_chat_card`). */
    cardId?: number;
  } | null>(null);
  // "mándale un wasap al 624... que llego tarde": the message on a card, sent only when Send is
  // pressed (Hector, 23 Nov: the messages never went out, and piled up in WhatsApp's draft box).
  const [waDraft, setWaDraft] = useState<{
    phone: string | null;
    to: string;
    text: string;
    stage: "waiting" | "ready" | "sending" | "done" | "dismissed";
    /** What happened, said on the card once Send was pressed. */
    note?: string;
    /** Messages on screen when a rewrite was asked: the card waits for the reply after them. */
    since?: number;
    /** Its kept copy in the chat (see `save_chat_card`). */
    cardId?: number;
  } | null>(null);
  // The Send cards kept in this chat, drawn where they were shown, also after a restart.
  const [savedCards, setSavedCards] = useState<SavedCard[]>([]);
  const savingCard = useRef(false);
  useEffect(() => {
    if (!conversationId) {
      setSavedCards([]);
      return;
    }
    invoke<{ id: number; position: number; content: string }[]>("list_chat_cards", { conversationId })
      .then((rows) =>
        setSavedCards(
          rows.flatMap((row) => {
            try {
              return [{ ...(JSON.parse(row.content) as Omit<SavedCard, "id" | "position">), id: row.id, position: row.position }];
            } catch {
              return [];
            }
          }),
        ),
      )
      .catch(() => setSavedCards([]));
  }, [conversationId]);
  function keepCard(card: Omit<SavedCard, "id" | "position">, position: number, onId: (id: number) => void) {
    if (!conversationId || savingCard.current) return;
    savingCard.current = true;
    void invoke<number>("save_chat_card", { conversationId, position, content: JSON.stringify(card) })
      .then((id) => {
        setSavedCards((prev) => [...prev, { ...card, id, position }]);
        onId(id);
      })
      .catch(() => null)
      .finally(() => {
        savingCard.current = false;
      });
  }
  function updateCard(id: number, change: Partial<Omit<SavedCard, "id" | "position">>) {
    const card = savedCards.find((c) => c.id === id);
    if (!card) return;
    const next = { ...card, ...change };
    const { id: _id, position: _position, ...content } = next;
    setSavedCards((prev) => prev.map((c) => (c.id === id ? next : c)));
    void invoke("update_chat_card", { id, content: JSON.stringify(content) }).catch(() => null);
  }
  // "Summarise my inbox" with no email connected: the connect card, then the question again.
  // `google`: what Google's sign-in can do for this ask (see `mail_request`); unset offers it as before.
  const [mailConnect, setMailConnect] = useState<{ text: string; spanish: boolean; busy?: boolean; error?: string; googleWaiting?: boolean; adding?: boolean; google?: GoogleMailOffer } | null>(null);
  // "Continue with Google" is offered when a Google client is built into this app.
  const [mailGoogleAvailable, setMailGoogleAvailable] = useState(false);
  useEffect(() => {
    invoke<boolean>("mail_google_available").then(setMailGoogleAvailable).catch(() => setMailGoogleAvailable(false));
  }, []);
  // "Clean up my Downloads": the app's own plan, shown before anything moves; the files
  // move only on "Tidy it", and one click puts them back.
  const [mailAction, setMailAction] = useState<{ spanish: boolean; stage: "ready" | "working" | "done" | "undone" | "error" | "dismissed"; plan?: MailPlan; done?: number; error?: string; auto?: boolean } | null>(null);
  const [tidy, setTidy] = useState<{
    folder: string;
    spanish: boolean;
    stage: "planning" | "ready" | "working" | "done" | "undone" | "dismissed" | "error";
    plan?: { moves: { from: string; to: string; why: string }[]; by_kind: [string, number][]; copies: number; old_installers: number; copies_folder?: string; old_installers_folder?: string };
    moved?: number;
    left?: [string, string][];
    error?: string;
  } | null>(null);
  const tidyPromptRef = useRef("");
  // A "leave that one out" on a mail card that matched no sender: a typed "ok" must not run the old list (set i, m53, 30 Nov:
  // "not the uni one, keep that" matched nothing, then "ok go" unsubscribed from all six).
  const mailKeepUnresolvedRef = useRef(false);
  const [webpageConfirm, setWebpageConfirm] = useState<{
    text: string;
    minutes: number | null;
  } | null>(null);
  useEffect(() => {
    invoke<CatalogModel[]>("list_models").then(setModels).catch(() => {});
    invoke<boolean>("image_reading_available")
      .then(setImageReadingAvailable)
      .catch(() => {});
  }, []);
  // The engine is remembered per chat: reopening a conversation shows the one it
  // was answering with, not whatever the last chat happened to use.
  useEffect(() => {
    invoke<string | null>("get_active_model", { conversationId })
      .then(setSelectedModelId)
      .catch(() => {});
  }, [conversationId]);
  // Settings changes the same engine setting: follow it, so the picker never
  // names an engine that isn't the one answering.
  useEffect(() => {
    const reread = () => {
      invoke<string | null>("get_active_model", { conversationId })
        .then(setSelectedModelId)
        .catch(() => {});
    };
    window.addEventListener("gc-model-changed", reread);
    return () => window.removeEventListener("gc-model-changed", reread);
  }, [conversationId]);
  const handleSelectModel = useCallback((id: string | null) => {
    // Optimistic: the picker closes on click, so waiting on the round-trip
    // would leave the old name showing for a beat and feel broken.
    setSelectedModelId(id);
    // Settings shows the same fact in its own card and has no other way to know
    // it moved, so it would keep naming the previous engine while this one
    // answered. Told only once the switch is saved: told before, the re-read
    // below fetched the OLD engine and put its name back, so changing engine
    // looked like it did nothing (Hector, 11-10).
    invoke("set_active_model", { modelId: id, conversationId }).then(() => {
      window.dispatchEvent(new Event("gc-model-changed"));
    }).catch(() => {
      invoke<string | null>("get_active_model", { conversationId })
        .then(setSelectedModelId)
        .catch(() => {});
      window.dispatchEvent(new Event("gc-model-changed"));
    });
  }, [conversationId]);


  useEffect(() => {
    onDraftStateChange?.(inputValue.trim().length > 0);
  }, [inputValue, onDraftStateChange]);
  // Object URLs owned by sent attachments, tagged with the conversation that owns
  // them. They must outlive the send (so a sent PDF/image can still be opened) but
  // not the conversation — released on switch/unmount so files aren't pinned for
  // the whole session. Tagged because a new chat is created with a null id and
  // adopts a real one on first send: that is the SAME chat, not a switch.
  const sentObjectUrlsRef = useRef<{ convId: string | null; url: string }[]>([]);
  // Pictures that have been sent but not yet stored. A brand new chat has no
  // id until the backend creates one, so they wait here until it does.
  const pendingSentImagesRef = useRef<{ name: string; url: string }[]>([]);
  const prevConvIdRef = useRef<string | null>(conversationId);
  // True when the conversation's messages have been loaded (or there's no
  // conversation to load). Gates the home/chat view choice so we don't
  // flash the "How can I help?" hero between mounting and load_conversation
  // resolving when switching to an existing chat.
  const [messagesLoaded, setMessagesLoaded] = useState(conversationId === null);
  const [streaming, setStreaming] = useState(false);
  // True when the BACKEND is generating for this conversation but this view
  // isn't the one streaming it (you left the chat and came back). Lets the chat
  // show that an answer is still coming instead of looking dead.
  const [remoteGenerating, setRemoteGenerating] = useState(false);
  // The reply being written for this chat, read from the backend while the
  // chat is open again mid-reply: shown growing, as when it was asked.
  const [remoteText, setRemoteText] = useState("");
  // Read inside a listener registered once, so it must not close over a stale
  // `streaming` value.
  const streamingRef = useRef(false);
  useEffect(() => {
    streamingRef.current = streaming;
  }, [streaming]);
  const [streamingContent, setStreamingContent] = useState("");
  const [assistantActivity, setAssistantActivity] = useState<AssistantActivityEvent | null>(null);
  const [isPreparingSend, setIsPreparingSend] = useState(false);
  const [attachedFiles, setAttachedFiles] = useState<AttachedFile[]>([]);
  // Attachment chip clicked → show the file itself (image) and/or what
  // GreenCube read from it (text).
  const [attachmentPreview, setAttachmentPreview] = useState<{
    name: string;
    text: string;
    imageUrl?: string;
    docUrl?: string;
  } | null>(null);
  // Claude-style artifact canvas: which artifact (if any) is open in the side
  // panel. `key` ties the open state to its source message ("streaming" for the
  // in-flight one) so the matching ArtifactCard can show as selected.
  // Width of the artifact canvas, dragged by the divider and remembered.
  const [artifactWidth, setArtifactWidth] = useState<number>(() => {
    const saved = Number(localStorage.getItem(ARTIFACT_WIDTH_KEY));
    return Number.isFinite(saved) && saved >= ARTIFACT_MIN_WIDTH ? saved : 520;
  });
  const handleArtifactWidth = useCallback((w: number) => {
    setArtifactWidth(w);
    localStorage.setItem(ARTIFACT_WIDTH_KEY, String(Math.round(w)));
  }, []);
  const [openArtifact, setOpenArtifact] = useState<{ key: string; artifact: ChatArtifact } | null>(
    null
  );
  // Tracks the message key we've already auto-opened, so re-opening only happens
  // once per artifact — if the user closes the panel, it stays closed.
  const autoOpenedKeyRef = useRef<string | null>(null);
  // Close the artifact canvas when switching conversations — an open panel from
  // one chat shouldn't bleed into another.
  useEffect(() => {
    setOpenArtifact(null);
  }, [conversationId]);
  // Release object URLs held by the conversation we just left.
  useEffect(() => {
    const prev = prevConvIdRef.current;
    prevConvIdRef.current = conversationId;
    if (prev === conversationId) return;
    // A new chat adopting its freshly-created id is the same chat — re-tag the
    // attachments just sent instead of revoking them out from under the message.
    if (prev === null && conversationId !== null) {
      for (const e of sentObjectUrlsRef.current) {
        if (e.convId === null) e.convId = conversationId;
      }
      return;
    }
    const keep: { convId: string | null; url: string }[] = [];
    for (const e of sentObjectUrlsRef.current) {
      if (e.convId === conversationId) keep.push(e);
      else URL.revokeObjectURL(e.url);
    }
    sentObjectUrlsRef.current = keep;
  }, [conversationId]);
  // Unmount: release everything still held.
  useEffect(() => {
    return () => {
      for (const e of sentObjectUrlsRef.current) URL.revokeObjectURL(e.url);
      sentObjectUrlsRef.current = [];
    };
  }, []);
  // Auto-open the canvas the moment the first complete artifact lands in the
  // streaming reply — the "it opens for you to see" feel. extractChatArtifact
  // only yields a parsed artifact once its block is closed, so this fires once
  // per message (tracked by the message key, even when several artifacts arrive).
  useEffect(() => {
    if (!streaming) return;
    const msgKey = String(messages.length);
    const { response } = parseThink(streamingContent);
    // Read as STILL WRITING: in the default "finished" reading a half-written
    // block was repaired into a card with its title and no text yet, the panel
    // opened on that and kept it, and documents showed blank (Hector, robot,
    // 2026-10-16).
    const { artifacts } = extractChatArtifact(response, false);
    // A drawing is already in the reply: the canvas opens for a card only.
    const slot = artifacts.findIndex((artifact) => !isDrawnInReply(artifact));
    if (slot === -1) return;
    const card = artifacts[slot];
    const key = `${msgKey}:${slot}`;
    if (autoOpenedKeyRef.current === msgKey) {
      // Already open on this reply: keep it on the newest version of the card.
      setOpenArtifact((open) =>
        open && open.key === key && open.artifact !== card && JSON.stringify(open.artifact) !== JSON.stringify(card)
          ? { key: open.key, artifact: card }
          : open,
      );
      return;
    }
    autoOpenedKeyRef.current = msgKey;
    setOpenArtifact({ key, artifact: card });
  }, [streaming, streamingContent, messages.length]);
  // Once the reply is saved (and the app may have corrected it: a capped deck,
  // a change re-shown), the open panel shows the saved card, not the streamed one.
  useEffect(() => {
    setOpenArtifact((open) => {
      if (!open) return open;
      const [index, slot] = open.key.split(":").map(Number);
      const message = messages[index];
      if (!message || message.role !== "assistant") return open;
      const saved = extractChatArtifact(parseThink(message.content).response || message.content).artifacts[slot];
      return saved && JSON.stringify(saved) !== JSON.stringify(open.artifact) ? { key: open.key, artifact: saved } : open;
    });
  }, [messages]);
  const [studyProgress, setStudyProgress] = useState<{
    stage: string;
    current: number;
    total: number;
    detail: string;
  } | null>(null);
  const [contextSize, setContextSize] = useState(0);
  const [contextStatus, setContextStatus] = useState<ConversationContextStatus | null>(null);
  const [compactingChat, setCompactingChat] = useState(false);
  const [compactError, setCompactError] = useState<string | null>(null);
  const [compactNotice, setCompactNotice] = useState<string | null>(null);
  const compactNoticeTimerRef = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);
  const [isDragActive, setIsDragActive] = useState(false);
  const [largeFileWarnDismissed, setLargeFileWarnDismissed] = useState(
    () => localStorage.getItem(LARGE_FILE_WARN_KEY) === "1"
  );
  const [memoryFolders, setMemoryFolders] = useState<Array<{ path: string; title: string }>>([]);
  const [selectedFolderPath, setSelectedFolderPath] = useState<string | null>(null);
  const [permissionPrompt, setPermissionPrompt] = useState<OperatorPermissionPromptEvent | null>(
    null
  );
  const [googleConnectPrompt, setGoogleConnectPrompt] =
    useState<GoogleWorkspaceConnectPromptEvent | null>(null);
  const [githubConnectPrompt, setGitHubConnectPrompt] =
    useState<GitHubConnectPromptEvent | null>(null);
  const [notionConnectPrompt, setNotionConnectPrompt] =
    useState<NotionConnectPromptEvent | null>(null);
  const [dropboxConnectPrompt, setDropboxConnectPrompt] =
    useState<DropboxConnectPromptEvent | null>(null);
  const [pendingAgentAction, setPendingAgentAction] =
    useState<AgentPendingActionEvent | null>(null);
  const [pendingAgentActionBusy, setPendingAgentActionBusy] = useState(false);
  const [pendingAgentActionError, setPendingAgentActionError] = useState<string | null>(null);
  const [googleWorkspaceStatus, setGoogleWorkspaceStatus] =
    useState<GoogleWorkspaceStatusSnapshot | null>(null);
  const [githubStatus, setGitHubStatus] = useState<GitHubStatusSnapshot | null>(null);
  const [notionStatus, setNotionStatus] = useState<NotionStatusSnapshot | null>(null);
  const [dropboxStatus, setDropboxStatus] = useState<DropboxStatusSnapshot | null>(null);
  const [googleConnectBusy, setGoogleConnectBusy] = useState(false);
  const [githubConnectBusy, setGitHubConnectBusy] = useState(false);
  const [notionConnectBusy, setNotionConnectBusy] = useState(false);
  const [dropboxConnectBusy, setDropboxConnectBusy] = useState(false);
  const [googleConnectStatusText, setGoogleConnectStatusText] = useState<string | null>(null);
  const [githubConnectStatusText, setGitHubConnectStatusText] = useState<string | null>(null);
  const [notionConnectStatusText, setNotionConnectStatusText] = useState<string | null>(null);
  const [dropboxConnectStatusText, setDropboxConnectStatusText] = useState<string | null>(null);
  const [googleConnectError, setGoogleConnectError] = useState<string | null>(null);
  const [githubConnectError, setGitHubConnectError] = useState<string | null>(null);
  const [notionConnectError, setNotionConnectError] = useState<string | null>(null);
  const [dropboxConnectError, setDropboxConnectError] = useState<string | null>(null);
  const [googleOauthPolling, setGoogleOauthPolling] = useState(false);
  const [githubDeviceFlowPolling, setGitHubDeviceFlowPolling] = useState(false);
  const [notionOauthPolling, setNotionOauthPolling] = useState(false);
  const [dropboxOauthPolling, setDropboxOauthPolling] = useState(false);
  const [googleOauthAuthUrl, setGoogleOauthAuthUrl] = useState<string | null>(null);
  const [githubDeviceFlowStatus, setGitHubDeviceFlowStatus] =
    useState<GitHubDeviceFlowStatusSnapshot | null>(null);
  const [notionOauthStatus, setNotionOauthStatus] =
    useState<NotionOAuthFlowStatusSnapshot | null>(null);
  const [dropboxOauthStatus, setDropboxOauthStatus] =
    useState<DropboxOAuthFlowStatusSnapshot | null>(null);
  const [onlineModeEnabled, setOnlineModeEnabled] = useState(false);
  const [onlineFeatureAvailable, setOnlineFeatureAvailable] = useState(false);
  // The first answer has finished: show how long it took, once, if it never
  // left the PC. An online answer waits for the next offline one.
  const wasStreaming = useRef(false);
  useEffect(() => {
    if (wasStreaming.current && !streaming && firstAnswerTimer.current) {
      const { startedAt, offline } = firstAnswerTimer.current;
      firstAnswerTimer.current = null;
      if (offline && !madeOnPcShown()) {
        markMadeOnPcShown();
        setMadeOnPcSeconds(Math.max(1, Math.round((performance.now() - startedAt) / 1000)));
      }
    }
    wasStreaming.current = streaming;
  }, [streaming]);
  const [onlineModeBusy, setOnlineModeBusy] = useState(false);
  const [activeModelLabel, setActiveModelLabel] = useState("");
  const [directModeEnabled, setDirectModeEnabled] = useState(true);

  // Computer-use: availability + live agent state. There is no mode toggle —
  // sendMessage auto-routes via the classify_intent backend command.
  const [computerUseAvailable, setComputerUseAvailable] = useState(false);
  const [agentRunning, setAgentRunning] = useState(false);
  // Accumulated agent action log for the current task — feeds the
  // expandable detail of the activity row. Reset when a new task starts.
  const [agentSteps, setAgentSteps] = useState<AgentStepPayload[]>([]);

  const activeConvId = useRef<string | null>(conversationId);
  const messagesEndRef = useRef<HTMLDivElement>(null);
  const scrollContainerRef = useRef<HTMLDivElement>(null);
  // Only auto-follow the stream while the user is at the bottom; if they've
  // scrolled up to read, don't yank them back down — show a jump button instead.
  const nearBottomRef = useRef(true);
  const [showScrollToBottom, setShowScrollToBottom] = useState(false);
  // A question just sent stays at the top of the view while its answer is written
  // below it (Hector, 11-11), instead of the view following every new word.
  const pinQuestionRef = useRef(false);
  const [questionRoom, setQuestionRoom] = useState(0);
  const roomForChat = useRef<string | null>(conversationId);
  useEffect(() => {
    // Another chat opened: no room kept below its last answer. A new chat
    // getting its id on the first send is the same chat.
    if (roomForChat.current !== null && roomForChat.current !== conversationId) setQuestionRoom(0);
    roomForChat.current = conversationId;
  }, [conversationId]);
  function handleMessagesScroll() {
    const el = scrollContainerRef.current;
    if (!el) return;
    const near = el.scrollHeight - el.scrollTop - el.clientHeight < 140;
    nearBottomRef.current = near;
    setShowScrollToBottom(!near);
  }
  // Scroll the message list only. scrollIntoView also scrolls every box around
  // it, overflow-hidden ones included, and pushed the whole chat column (sent
  // message, composer) up off the window (Hector, 2026-10-16).
  function scrollListToEnd(behavior: ScrollBehavior) {
    const list = scrollContainerRef.current;
    if (list) list.scrollTo({ top: list.scrollHeight, behavior });
  }
  function scrollToBottom(behavior: ScrollBehavior = "smooth") {
    scrollListToEnd(behavior);
    nearBottomRef.current = true;
    setShowScrollToBottom(false);
  }
  const currentRequestId = useRef(0);
  const stopCurrentRequestRef = useRef<null | (() => void)>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const attachedFilesRef = useRef<AttachedFile[]>([]);
  const dragDepthRef = useRef(0);
  const imageAnalysisRef = useRef<Map<string, Promise<void>>>(new Map());
  const googlePendingRetryRef = useRef<{ prompt: string; historyPrompt: string | null } | null>(
    null
  );
  const githubPendingRetryRef = useRef<{ prompt: string; historyPrompt: string | null } | null>(
    null
  );
  const notionPendingRetryRef = useRef<{ prompt: string; historyPrompt: string | null } | null>(
    null
  );
  const dropboxPendingRetryRef = useRef<{ prompt: string; historyPrompt: string | null } | null>(
    null
  );

  const hasPendingImageAnalysis = attachedFiles.some((f) => f.isImage && f.isAnalyzing);
  const hasFailedImageAnalysis = attachedFiles.some(
    (f) => f.isImage && !f.isAnalyzing && !!f.analysisError
  );
  const sendDisabled =
    streaming ||
    isPreparingSend ||
    bgIsGenerating ||
    hasFailedImageAnalysis ||
    (!inputValue.trim() && attachedFiles.length === 0);

  const attachmentStatus = hasPendingImageAnalysis
    ? isPreparingSend
      ? t("Analyzing attached image before sending...")
      : t("Analyzing attached image...")
    : hasFailedImageAnalysis
      ? t("GreenCube couldn't read {name}. Remove it to send, or try a PNG or JPG.", {
          name: attachedFiles.find((f) => f.isImage && !f.isAnalyzing && f.analysisError)?.name ?? t("a picture"),
        })
      : skippedImagesNotice;
  const attachDisabled = streaming || isPreparingSend || bgIsGenerating;

  const refreshContextStatus = useCallback(() => {
    invoke<ConversationContextStatus>("get_conversation_context_status", {
      conversationId: conversationId ?? null,
    })
      .then((status) => {
        setContextStatus(status);
        if (status.context_window > 0) {
          setContextSize(status.context_window);
        }
      })
      .catch(() => {});
  }, [conversationId]);

  useEffect(() => {
    setCompactError(null);
    refreshContextStatus();
  }, [refreshContextStatus, messages.length, selectedModelId, streaming]);

  useEffect(() => {
    const onFocus = () => refreshContextStatus();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [refreshContextStatus]);

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    void listen<{
      conversation_id: string;
      automatic: boolean;
      compacted_messages: number;
      status: ConversationContextStatus;
    }>("chat-compacted", (event) => {
      if (conversationId && event.payload.conversation_id !== conversationId) return;
      setContextStatus(event.payload.status);
      if (event.payload.status.context_window > 0) {
        setContextSize(event.payload.status.context_window);
      }
      const notice = event.payload.automatic
        ? t("Compacted {count} earlier messages so I keep remembering this chat.", {
            count: event.payload.compacted_messages,
          })
        : t("Chat compacted — {count} earlier messages folded into memory.", {
            count: event.payload.compacted_messages,
          });
      setCompactNotice(notice);
      clearTimeout(compactNoticeTimerRef.current);
      compactNoticeTimerRef.current = setTimeout(() => setCompactNotice(null), 6000);
    }).then((fn) => {
      unlisten = fn;
    });
    return () => {
      unlisten?.();
      clearTimeout(compactNoticeTimerRef.current);
    };
  }, [conversationId]);

  const handleCompactConversation = useCallback(async () => {
    if (!conversationId || compactingChat || streaming || remoteGenerating || agentRunning) return;
    setCompactingChat(true);
    setCompactError(null);
    try {
      const updated = await invoke<ConversationContextStatus>("compact_conversation", {
        conversationId,
      });
      setContextStatus(updated);
      if (updated.context_window > 0) {
        setContextSize(updated.context_window);
      }
    } catch (err) {
      setCompactError(String(err).replace(/^Error:\s*/, ""));
    } finally {
      setCompactingChat(false);
    }
  }, [conversationId, compactingChat, streaming, remoteGenerating, agentRunning]);

  const draftTokens =
    inputValue.length > 0 || attachedFiles.length > 0
      ? Math.ceil(
          (inputValue.length +
            attachedFiles.reduce((sum, f) => sum + (f.isImage ? 0 : f.content.length), 0)) /
            CHARS_PER_TOKEN
        )
      : 0;

  // Fetch the initial model name and keep it updated as models swap.
  useEffect(() => {
    invoke<ModelInfo>("get_model_info")
      .then((info) => {
        setContextSize(info.context_size ?? 0);
        setActiveModelLabel(info.model_name ?? "");
      })
      .catch(() => {});
    invoke<Array<{ path: string; title: string }>>("list_memory_folders")
      .then(setMemoryFolders)
      .catch(() => {});

    // Whether computer-use is available at all (a suitable text model is
    // installed). If not, every message is treated as chat.
    if (RELEASE_FEATURES.experimentalAutomation) {
      invoke<boolean>("computer_use_uia_available")
        .then(setComputerUseAvailable)
        .catch(() => setComputerUseAvailable(false));
    } else {
      setComputerUseAvailable(false);
    }

    invoke<boolean>("get_online_mode")
      .then(setOnlineModeEnabled)
      .catch(() => setOnlineModeEnabled(false));
    invoke<boolean>("online_feature_ready")
      .then(setOnlineFeatureAvailable)
      .catch(() => setOnlineFeatureAvailable(false));
    invoke<DirectModeSettings>("get_direct_mode_settings")
      .then((settings) => setDirectModeEnabled(settings.enabled))
      .catch(() => setDirectModeEnabled(true));
  }, []);

  async function toggleOnlineMode() {
    if (!onlineFeatureAvailable || onlineModeBusy) return;
    const next = !onlineModeEnabled;
    setOnlineModeBusy(true);
    try {
      await invoke("set_online_mode", { enabled: next });
      setOnlineModeEnabled(next);
    } finally {
      setOnlineModeBusy(false);
    }
  }

  useEffect(() => {
    const onlineUnlisten = listen<boolean>("online-mode-changed", (event) => {
      setOnlineModeEnabled(event.payload);
    });
    const modelUnlisten = listen<string>("chat-model", (event) => {
      setActiveModelLabel(event.payload);
    });
    const directUnlisten = listen<DirectModeSettings>("direct-mode-changed", (event) => {
      setDirectModeEnabled(event.payload.enabled);
    });
    const mailDraftUnlisten = listen<{ to: string; subject: string; inReplyTo: string; forward?: string }>("mail-draft", (event) => {
      setMailDraft({ ...event.payload, body: "", stage: "waiting" });
    });
    const waDraftUnlisten = listen<{ phone: string | null; to: string; text: string }>("whatsapp-draft", (event) => {
      setWaDraft({ ...event.payload, stage: "ready" });
    });
    return () => {
      void mailDraftUnlisten.then((unlisten) => unlisten());
      void waDraftUnlisten.then((unlisten) => unlisten());
      void onlineUnlisten.then((unlisten) => unlisten());
      void modelUnlisten.then((unlisten) => unlisten());
      void directUnlisten.then((unlisten) => unlisten());
    };
  }, []);

  // Computer-use event listeners. Step events accumulate into agentSteps
  // (shown in the activity row's expandable detail); the terminal events
  // flip the running flag and append a final summary message.
  useEffect(() => {
    const cleanupFns: Array<Promise<() => void>> = [];

    cleanupFns.push(
      listen<AgentStepPayload>("agent-step", (e) => {
        setAgentSteps((prev) => [...prev, e.payload]);
      })
    );
    cleanupFns.push(
      listen<AgentDonePayload>("agent-done", (e) => {
        setAgentRunning(false);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: e.payload.summary },
        ]);
        onConversationUpdated();
      })
    );
    cleanupFns.push(
      listen<string>("agent-error", (e) => {
        setAgentRunning(false);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: `Agent error: ${e.payload}` },
        ]);
        onConversationUpdated();
      })
    );
    cleanupFns.push(
      listen<string>("agent-stopped", (e) => {
        setAgentRunning(false);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: `Stopped: ${e.payload}` },
        ]);
        onConversationUpdated();
      })
    );

    cleanupFns.push(
      listen<{ stage: string; current: number; total: number; detail: string }>(
        "study-digest-progress",
        (e) => setStudyProgress(e.payload)
      )
    );
    cleanupFns.push(
      listen<{
        conversation_id: string;
        guide_markdown: string;
        source_names: string[];
        chunk_count: number;
      }>("study-digest-done", (e) => {
        setStudyProgress(null);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: e.payload.guide_markdown },
        ]);
        onConversationUpdated();
      })
    );
    cleanupFns.push(
      listen<string>("study-digest-error", (e) => {
        setStudyProgress(null);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: t("Could not build study guide: {error}", { error: String(e.payload) }) },
        ]);
        onConversationUpdated();
      })
    );

    return () => {
      cleanupFns.forEach((p) => p.then((fn) => fn()));
    };
  }, [onConversationUpdated]);

  // Keep the pictures that have been sent. Runs again after each message so a
  // chat that has just been created stores the picture that created it.
  useEffect(() => {
    if (!conversationId || pendingSentImagesRef.current.length === 0) return;
    const queued = pendingSentImagesRef.current;
    pendingSentImagesRef.current = [];
    void (async () => {
      for (const image of queued) {
        const shrunk = await shrinkImageForStorage(image.url);
        if (!shrunk) continue;
        try {
          await invoke("save_sent_image", {
            conversationId,
            name: image.name,
            imageBase64: shrunk,
          });
        } catch (e) {
          // Not worth interrupting anyone over: the message itself is safe, only
          // the picture will be missing when they come back.
          console.error("save_sent_image failed:", e);
        }
      }
    })();
  }, [conversationId, messages]);

  // Put the kept pictures back on the messages they were sent with. Without
  // this a reopened chat shows the filename and the description, and the
  // picture itself is gone — the object URLs it used are long revoked.
  useEffect(() => {
    if (!conversationId || !messagesLoaded) return;
    let cancelled = false;
    // The whole text of each kept file, in place of the excerpt the history holds.
    invoke<{ name: string; text: string }[]>("kept_attachments", { conversationId })
      .then((kept) => {
        if (cancelled || kept.length === 0) return;
        const whole = new Map(kept.map((file) => [file.name, file.text]));
        setMessages((prev) => {
          let anyChanged = false;
          const next = prev.map((message) => {
            if (!message.attachedFileNames?.length) return message;
            const named = message.attachedFileNames.filter((name) => whole.has(name));
            if (named.length === 0) return message;
            const previews = [...(message.attachedFilePreviews ?? [])];
            let touched = false;
            for (const name of named) {
              const text = whole.get(name) ?? "";
              const at = previews.findIndex((p) => p.name === name);
              if (at === -1) {
                previews.push({ name, text });
                touched = true;
              } else if (!previews[at].imageUrl && previews[at].text.length < text.length) {
                previews[at] = { ...previews[at], text };
                touched = true;
              }
            }
            if (!touched) return message;
            anyChanged = true;
            return { ...message, attachedFilePreviews: previews };
          });
          return anyChanged ? next : prev;
        });
      })
      .catch(() => {});
    invoke<{ name: string; data_url: string }[]>("sent_images", { conversationId })
      .then((saved) => {
        if (cancelled || saved.length === 0) return;
        setMessages((prev) => {
          // Oldest first, the order the chips appear in, so two pictures sharing
          // a filename land on the message each was actually sent with.
          const unclaimed = [...saved];
          let anyChanged = false;
          const next = prev.map((message) => {
            if (!message.attachedFilePreviews?.length) return message;
            let touched = false;
            const previews = message.attachedFilePreviews.map((preview) => {
              if (preview.imageUrl) return preview;
              const at = unclaimed.findIndex((s) => s.name === preview.name);
              if (at === -1) return preview;
              const [found] = unclaimed.splice(at, 1);
              touched = true;
              return { ...preview, imageUrl: found.data_url };
            });
            if (!touched) return message;
            anyChanged = true;
            return { ...message, attachedFilePreviews: previews };
          });
          return anyChanged ? next : prev;
        });
      })
      .catch(() => {});
    return () => {
      cancelled = true;
    };
  }, [conversationId, messagesLoaded]);

  // Load messages and saved folder when mounted on an existing conversation.
  useEffect(() => {
    if (!conversationId) return;
    invoke<StoredMessage[]>("load_conversation", { id: conversationId })
      .then((msgs) => {
        setMessages(msgs.map(storedToMessage));
        setMessagesLoaded(true);
      })
      .catch((e) => {
        console.error("load_conversation failed:", e);
        setMessagesLoaded(true);
      });
    invoke<string | null>("get_conversation_folder", { id: conversationId })
      .then((folder) => setSelectedFolderPath(folder ?? null))
      .catch(() => {});
  }, []);

  // Generation runs in the backend and KEEPS RUNNING when you navigate away —
  // the reply is written straight to the DB by the generation thread. So a chat
  // re-opened mid-flight renders a snapshot with no answer and nothing moving,
  // which is indistinguishable from it having silently died. Ask whether this
  // conversation is still being generated for, say so, and reload the moment it
  // finishes rather than leaving a stale view.
  useEffect(() => {
    if (!conversationId) return;
    let cancelled = false;
    let polling: ReturnType<typeof setInterval> | null = null;
    const stopPolling = () => {
      if (polling) clearInterval(polling);
      polling = null;
    };
    setRemoteText("");

    invoke<string | null>("generating_conversation_id")
      .then((id) => {
        // Only a passive view needs this; the instance that started the
        // generation is already streaming it live.
        if (!cancelled && id === conversationId && !streamingRef.current) {
          setRemoteGenerating(true);
          // The words so far, and then as they come: the chat looked frozen
          // and then pasted the whole answer at once (Hector, 2026-11-06).
          const read = () => {
            invoke<string | null>("live_reply", { conversationId })
              .then((text) => {
                if (cancelled || !polling) return;
                if (text != null) {
                  setRemoteText(text);
                  return;
                }
                // Nothing being written here: the reply may have ended before the
                // "finished" listener was ready. Then stop waiting and load it, or
                // the view stayed "generating" with Stop in place of Send (review,
                // 2026-11-07).
                invoke<string | null>("generating_conversation_id")
                  .then((id) => {
                    if (cancelled || !polling || id === conversationId) return;
                    stopPolling();
                    setRemoteGenerating(false);
                    invoke<StoredMessage[]>("load_conversation", { id: conversationId })
                      .then((msgs) => {
                        if (!cancelled && !streamingRef.current) setMessages(msgs.map(storedToMessage));
                        setRemoteText("");
                      })
                      .catch(() => setRemoteText(""));
                  })
                  .catch(() => {});
              })
              .catch(() => {});
          };
          polling = setInterval(read, 250);
          read();
        }
      })
      .catch(() => {});

    const unlisten = listen<string>("chat-finished", (e) => {
      if (cancelled || e.payload !== conversationId) return;
      stopPolling();
      setRemoteGenerating(false);
      // Not over a reply this view is streaming: a stopped answer that ended
      // late reloaded the chat from before the new message was saved, and the
      // message vanished while its answer came in (Hector, 2026-10-17).
      if (streamingRef.current) return;
      invoke<StoredMessage[]>("load_conversation", { id: conversationId })
        .then((msgs) => {
          if (cancelled) return;
          const loaded = msgs.map(storedToMessage);
          // A message just sent is on screen before it is saved: the send
          // first waits for the engine, which a stopped answer was still
          // letting go of. Reloaded then, it vanished (robot, 2026-10-17).
          setMessages((shown) => {
            const last = shown[shown.length - 1];
            const unsaved = last?.role === "user" && shown.length > loaded.length;
            return unsaved ? [...loaded, last] : loaded;
          });
          setRemoteText("");
        })
        .catch(() => setRemoteText(""));
    });

    return () => {
      cancelled = true;
      stopPolling();
      void unlisten.then((fn) => fn());
    };
  }, [conversationId]);

  // Auto-scroll — but only when the user is already at the bottom, so they can
  // freely scroll up and read while the model keeps writing. Instant while it
  // streams: a smooth scroll restarted on every token fights the wheel, which
  // is what made the page feel like it was shaking.
  useEffect(() => {
    if (pinQuestionRef.current) {
      const list = scrollContainerRef.current;
      const asked = list?.querySelectorAll("[data-question]");
      const last = asked && asked.length ? (asked[asked.length - 1] as HTMLElement) : null;
      if (list && last) {
        pinQuestionRef.current = false;
        // Below the band under the Online switch (80 px tall, solid for its first 52).
        list.scrollTo({ top: Math.max(0, last.offsetTop - 96), behavior: "smooth" });
      }
      return;
    }
    if (nearBottomRef.current) {
      scrollListToEnd(streaming ? "auto" : "smooth");
    }
  }, [messages, streamingContent, streaming]);

  // The room below the last answer: just enough for its question to sit at the top,
  // none once the answer fills the view. A fixed screen-high gap let the chat scroll
  // on into blank space (Hector, 11-11).
  useEffect(() => {
    if (questionRoom === 0) return;
    const list = scrollContainerRef.current;
    const end = messagesEndRef.current;
    const asked = list?.querySelectorAll("[data-question]");
    const last = asked && asked.length ? (asked[asked.length - 1] as HTMLElement) : null;
    if (!list || !end || !last) return;
    const below = end.offsetTop - last.offsetTop;
    const needed = Math.max(0, Math.round(list.clientHeight - below - 96 - 32));
    if (Math.abs(needed - questionRoom) > 4) setQuestionRoom(needed);
  }, [messages, streamingContent, streaming, questionRoom]);

  // Escape closes the attachment preview dialog.
  useEffect(() => {
    if (!attachmentPreview) return;
    function onKey(e: KeyboardEvent) {
      if (e.key === "Escape") setAttachmentPreview(null);
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [attachmentPreview]);

  // First name for the home greeting (OS account name, cleaned by the backend).
  // nameSettled gates the greeting: the name arrives a tick after mount, so
  // rendering immediately showed the nameless line and then rewrote it with the
  // name. The hero is the first thing you see on every new chat — it should
  // arrive once, already right, not correct itself in front of you.
  const [userName, setUserName] = useState("");
  const [nameSettled, setNameSettled] = useState(false);
  useEffect(() => {
    const load = () =>
      invoke<string>("get_user_display_name")
        .then(setUserName)
        .catch(() => {})
        .finally(() => setNameSettled(true));
    load();
    // Re-read when the name is saved elsewhere (the setup wizard's last step, or
    // Settings). Without this, MainArea kept the name it fetched at mount, so a
    // name set in the wizard didn't reach the greeting until the next new chat
    // remounted this component — you'd finish setup and the very first home
    // screen still showed the old name. One event, fired by every save path.
    window.addEventListener("gc-name-changed", load);
    return () => window.removeEventListener("gc-name-changed", load);
  }, []);

  // Composer attachment card clicked → open the file: the actual image when
  // it's a picture, plus whatever GreenCube read from it.
  function previewAttachedFile(f: AttachedFile) {
    const text =
      f.unsupportedNotice ??
      f.analysisError ??
      (f.isAnalyzing
        ? t("Still being read — one moment.")
        : sanitizePromptText(f.content).trim() ||
          (f.isImage ? "" : "No text was extracted from this file."));
    setAttachmentPreview({
      name: f.name,
      text,
      imageUrl: f.isImage ? f.previewUrl : undefined,
      docUrl: f.docUrl,
    });
  }

  // One preview dialog rendered in BOTH the chat and home views — it used to
  // live only in the home return, so clicking an attachment inside an open
  // conversation did nothing.
  const attachmentPreviewNode = attachmentPreview && (
    <div
      className="fixed inset-0 z-[60] flex items-center justify-center bg-[rgba(19,18,16,0.36)] px-6"
      onClick={() => setAttachmentPreview(null)}
    >
      <div
        role="dialog"
        aria-modal="true"
        onClick={(e) => e.stopPropagation()}
        className={`w-full rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] p-6 shadow-[0_24px_60px_rgba(26,34,29,0.18)] ${
          attachmentPreview.docUrl ? "max-w-[860px]" : "max-w-[560px]"
        }`}
      >
        <div className="flex items-start justify-between gap-4">
          <div className="min-w-0 text-[15px] font-semibold text-ink break-words">
            {attachmentPreview.name}
          </div>
          <button
            type="button"
            onClick={() => setAttachmentPreview(null)}
            className="shrink-0 px-3 py-1.5 bg-transparent border border-[var(--hairline)] text-ink-soft text-[12px] rounded-lg cursor-pointer hover:text-ink transition-colors"
          >
            {t("Close")}
          </button>
        </div>
        {attachmentPreview.imageUrl && (
          <div className="mt-4 flex justify-center overflow-hidden rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)]">
            <img
              src={attachmentPreview.imageUrl}
              alt={attachmentPreview.name}
              className="max-h-[60vh] w-auto max-w-full object-contain"
            />
          </div>
        )}
        {attachmentPreview.docUrl && (
          <div className="mt-4 overflow-hidden rounded-xl border border-[var(--hairline)] bg-[var(--surface-sunken)]">
            <iframe
              src={attachmentPreview.docUrl}
              title={attachmentPreview.name}
              className="h-[70vh] w-full border-0"
            />
          </div>
        )}
        {attachmentPreview.text && !attachmentPreview.docUrl && (
          <>
            <div className="mt-4 text-[11px] tracking-wide text-ink-faint">
              {attachmentPreview.imageUrl
                ? t("What GreenCube read from this image")
                : t("What GreenCube read from this file")}
            </div>
            <div className="mt-2 max-h-[45vh] overflow-y-auto whitespace-pre-wrap text-[13px] leading-relaxed text-ink-soft">
              {attachmentPreview.text}
            </div>
          </>
        )}
      </div>
    </div>
  );

  useEffect(() => {
    attachedFilesRef.current = attachedFiles;
  }, [attachedFiles]);

  async function waitForImageAnalysis(files: AttachedFile[]) {
    const pending = files
      .map((file) => imageAnalysisRef.current.get(file.name))
      .filter((promise): promise is Promise<void> => !!promise);

    if (pending.length > 0) {
      await Promise.allSettled(pending);
    }
  }

  async function refreshGoogleWorkspaceStatus() {
    const nextStatus = await invoke<GoogleWorkspaceStatusSnapshot>("get_google_workspace_status");
    setGoogleWorkspaceStatus(nextStatus);
    return nextStatus;
  }

  async function refreshGitHubStatus() {
    const nextStatus = await invoke<GitHubStatusSnapshot>("get_github_status");
    setGitHubStatus(nextStatus);
    return nextStatus;
  }

  async function refreshGitHubDeviceFlowStatus() {
    const nextStatus = await invoke<GitHubDeviceFlowStatusSnapshot>(
      "get_github_device_flow_status"
    );
    setGitHubDeviceFlowStatus(nextStatus);
    return nextStatus;
  }

  async function refreshNotionStatus() {
    const nextStatus = await invoke<NotionStatusSnapshot>("get_notion_status");
    setNotionStatus(nextStatus);
    return nextStatus;
  }

  async function refreshNotionOauthStatus() {
    const nextStatus = await invoke<NotionOAuthFlowStatusSnapshot>("get_notion_oauth_status");
    setNotionOauthStatus(nextStatus);
    return nextStatus;
  }

  async function refreshDropboxStatus() {
    const nextStatus = await invoke<DropboxStatusSnapshot>("get_dropbox_status");
    setDropboxStatus(nextStatus);
    return nextStatus;
  }

  async function refreshDropboxOauthStatus() {
    const nextStatus = await invoke<DropboxOAuthFlowStatusSnapshot>("get_dropbox_oauth_status");
    setDropboxOauthStatus(nextStatus);
    return nextStatus;
  }

  async function beginGoogleWorkspaceConnect() {
    if (googleConnectBusy) return;

    setGoogleConnectBusy(true);
    setGoogleConnectError(null);
    setGoogleConnectStatusText(null);

    try {
      const status = googleWorkspaceStatus ?? (await refreshGoogleWorkspaceStatus());
      if (status.client_id_configured === false) {
        setGoogleConnectError(
          "This build still needs a Google app configuration in Settings before users can sign in with one click."
        );
        return;
      }

      const start = await invoke<GoogleWorkspaceOAuthStartResult>(
        "begin_google_workspace_oauth_connect"
      );
      setGoogleOauthAuthUrl(start.auth_url);
      setGoogleConnectStatusText(
        start.browser_opened
          ? "Google sign-in opened in your default browser. It should come to the front, and GreenCube will retry this request automatically after you finish."
          : start.browser_open_error
            ? `GreenCube prepared the sign-in link, but could not open your browser automatically: ${start.browser_open_error}`
            : "GreenCube prepared the sign-in link. Use 'Open sign-in page again' if your browser did not appear."
      );
      setGoogleOauthPolling(true);
    } catch (error) {
      setGoogleConnectError(String(error));
      void refreshGoogleWorkspaceStatus().catch(() => {});
    } finally {
      setGoogleConnectBusy(false);
    }
  }

  async function beginGitHubConnect() {
    if (githubConnectBusy) return;

    setGitHubConnectBusy(true);
    setGitHubConnectError(null);
    setGitHubConnectStatusText(null);

    try {
      const status = githubStatus ?? (await refreshGitHubStatus());
      if (status.client_id_configured === false) {
        setGitHubConnectError(
          "This build still needs a GitHub OAuth app client ID in Settings before users can sign in with one click."
        );
        return;
      }

      const start = await invoke<GitHubDeviceFlowStartResult>("begin_github_device_connect");
      setGitHubDeviceFlowStatus({
        active: true,
        stage: "waiting-for-browser",
        verification_uri: start.verification_uri,
        user_code: start.user_code,
        auth_url: start.auth_url,
        account_login: null,
        error: null,
        started_at: Math.floor(Date.now() / 1000),
      });
      setGitHubConnectStatusText(
        start.browser_opened
          ? "GitHub sign-in opened in your default browser. If GitHub asks for a code, enter the one shown below. GreenCube will retry this request automatically after access is approved."
          : start.browser_open_error
            ? `GreenCube prepared the GitHub sign-in page, but could not open your browser automatically: ${start.browser_open_error}`
            : "GreenCube prepared the GitHub sign-in page. Use 'Open sign-in page again' if your browser did not appear."
      );
      setGitHubDeviceFlowPolling(true);
    } catch (error) {
      setGitHubConnectError(String(error));
      void refreshGitHubStatus().catch(() => {});
    } finally {
      setGitHubConnectBusy(false);
    }
  }

  async function beginNotionConnect() {
    if (notionConnectBusy) return;

    setNotionConnectBusy(true);
    setNotionConnectError(null);
    setNotionConnectStatusText(null);

    try {
      const status = notionStatus ?? (await refreshNotionStatus());
      if (status.client_id_configured === false || status.client_secret_configured === false) {
        setNotionConnectError(
          "This build still needs a Notion OAuth app client ID and client secret in Settings before users can sign in with one click."
        );
        return;
      }

      const start = await invoke<NotionOAuthStartResult>("begin_notion_oauth_connect");
      setNotionOauthStatus({
        active: true,
        stage: "waiting-for-browser",
        auth_url: start.auth_url,
        redirect_uri: start.redirect_uri,
        account_name: null,
        workspace_name: null,
        error: null,
        started_at: Math.floor(Date.now() / 1000),
      });
      setNotionConnectStatusText(
        start.browser_opened
          ? "Notion sign-in opened in your default browser. It should come to the front, and GreenCube will retry this request automatically after you finish."
          : start.browser_open_error
            ? `GreenCube prepared the Notion sign-in link, but could not open your browser automatically: ${start.browser_open_error}`
            : "GreenCube prepared the Notion sign-in link. Use 'Open sign-in page again' if your browser did not appear."
      );
      setNotionOauthPolling(true);
    } catch (error) {
      setNotionConnectError(String(error));
      void refreshNotionStatus().catch(() => {});
    } finally {
      setNotionConnectBusy(false);
    }
  }

  async function beginDropboxConnect() {
    if (dropboxConnectBusy) return;

    setDropboxConnectBusy(true);
    setDropboxConnectError(null);
    setDropboxConnectStatusText(null);

    try {
      const status = dropboxStatus ?? (await refreshDropboxStatus());
      if (status.client_id_configured === false || status.client_secret_configured === false) {
        setDropboxConnectError(
          "This build still needs a Dropbox OAuth app client ID and client secret in Settings before users can sign in with one click."
        );
        return;
      }

      const start = await invoke<DropboxOAuthStartResult>("begin_dropbox_oauth_connect");
      setDropboxOauthStatus({
        active: true,
        stage: "waiting-for-browser",
        auth_url: start.auth_url,
        redirect_uri: start.redirect_uri,
        account_email: null,
        account_name: null,
        error: null,
        started_at: Math.floor(Date.now() / 1000),
      });
      setDropboxConnectStatusText(
        start.browser_opened
          ? "Dropbox sign-in opened in your default browser. It should come to the front, and GreenCube will retry this request automatically after you finish."
          : start.browser_open_error
            ? `GreenCube prepared the Dropbox sign-in link, but could not open your browser automatically: ${start.browser_open_error}`
            : "GreenCube prepared the Dropbox sign-in link. Use 'Open sign-in page again' if your browser did not appear."
      );
      setDropboxOauthPolling(true);
    } catch (error) {
      setDropboxConnectError(String(error));
      void refreshDropboxStatus().catch(() => {});
    } finally {
      setDropboxConnectBusy(false);
    }
  }

  async function startStreamingRequest({
    prompt,
    historyPrompt,
    userText,
    attachedFileNames,
    attachedFilePreviews,
    attachedFileNotes,
    storeUserMessage = true,
    allowSlowWebpage,
    deckMode,
  }: {
    prompt: string;
    historyPrompt: string | null;
    userText?: string;
    attachedFileNames?: string[];
    attachedFilePreviews?: { name: string; text: string }[];
    attachedFileNotes?: string[];
    storeUserMessage?: boolean;
    allowSlowWebpage?: boolean;
    deckMode?: "build" | "chat";
  }) {
    const requestId = currentRequestId.current + 1;
    currentRequestId.current = requestId;
    // At once, not after the next render: a stopped answer ending in that gap
    // reloaded the chat from before this message was saved, and the message
    // vanished from the screen while its answer came in (robot, 2026-10-17).
    streamingRef.current = true;

    if (userText) {
      setMessages((prev) => [
        ...prev,
        {
          role: "user",
          content: userText,
          attachedFileNames,
          attachedFilePreviews,
          attachedFileNotes,
        },
      ]);
    }

    // The line under the answer: "Worked 42 s · 3 steps", from what the app really did
    // (Hector, 21 Nov: the step chip of the best agents, at no cost to the engine).
    const turnStartedAt = Date.now();
    const stepsDone: string[] = [];
    let filesFound: string[] = [];
    const inferredActivity =
      inferAssistantActivityPlan(prompt, attachedFileNames)[0] ?? "compose";
    const canBrowse =
      onlineFeatureAvailable
      && (onlineModeEnabled || initialOnlineAccess === true);
    setAssistantActivity({
      kind: inferredActivity === "web" && !canBrowse ? "compose" : inferredActivity,
    });
    setStreaming(true);
    setStreamingContent("");
    onStreamingChange?.(true);

    let response = "";
    let finished = false;
    let attentionReason: string | null = null;
    const cleanupFns: Array<() => void> = [];

    const cleanup = () => {
      while (cleanupFns.length > 0) {
        const fn = cleanupFns.pop();
        try {
          fn?.();
        } catch {
          // Ignore listener cleanup failures during teardown.
        }
      }
    };

    const finish = ({
      assistantContent,
      markUpdated,
      outcome = "completed",
      error,
    }: {
      assistantContent?: string;
      markUpdated?: boolean;
      outcome?: WorkbenchRunOutcome["status"];
      error?: string;
    } = {}) => {
      if (finished) return;
      finished = true;

      if (assistantContent) {
        const work = outcome === "completed" ? { ms: Date.now() - turnStartedAt, steps: stepsDone } : undefined;
        const found = filesFound.length > 0 ? filesFound : undefined;
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: assistantContent, work, found },
        ]);
      }

      setStreamingContent("");
      setAssistantActivity(null);
      setStreaming(false);
      onStreamingChange?.(false);
      stopCurrentRequestRef.current = null;
      onStopReady?.(null);
      cleanup();
      onRequestSettled?.({
        status: outcome,
        error,
        result: outcome === "completed" ? assistantContent?.trim() : undefined,
        conversationId: activeConvId.current,
      });

      if (markUpdated) {
        onConversationUpdated();
      }
    };

    // A new question gets a clean slate: an offer belongs to the reply it came with.
    setCodeOffer(null);
    setImageOffer(null);
    const stopRequest = () => {
      if (currentRequestId.current !== requestId) return;
      void invoke("stop_generation").catch(() => {});
      const assistantContent = response || undefined;
      finish({
        assistantContent,
        markUpdated: !!response,
        outcome: "cancelled",
        error: t("Run cancelled before completion."),
      });
    };
    stopCurrentRequestRef.current = stopRequest;
    onStopReady?.(stopRequest);

    const unlistenToken = await listen<string>("chat-token", (e) => {
      if (finished || currentRequestId.current !== requestId) return;
      response += e.payload;
      setStreamingContent(response);
      setAssistantActivity(null);
    });
    cleanupFns.push(unlistenToken);

    // The reply so far is being taken back and rewritten. GreenCube sends this
    // when the model said it did not know something and the answer was then
    // looked up on the web: what follows replaces "I don't have information on
    // that", instead of appearing underneath it.
    const unlistenRestart = await listen("chat-restart", () => {
      if (finished || currentRequestId.current !== requestId) return;
      response = "";
      setStreamingContent("");
    });
    cleanupFns.push(unlistenRestart);

    const unlistenFound = await listen<string[]>("files-found", (e) => {
      if (finished || currentRequestId.current !== requestId) return;
      filesFound = e.payload;
    });
    cleanupFns.push(unlistenFound);

    const unlistenActivity = await listen<AssistantActivityEvent>("chat-activity", (e) => {
      if (finished || currentRequestId.current !== requestId) return;
      const step = e.payload.label || (e.payload.kind !== "compose" ? ASSISTANT_ACTIVITY_COPY[e.payload.kind]?.label : undefined);
      if (step && step !== "Loading model" && stepsDone[stepsDone.length - 1] !== step) stepsDone.push(step);
      setAssistantActivity(e.payload);
    });
    cleanupFns.push(unlistenActivity);

    const unlistenPermissionPrompt = await listen<OperatorPermissionPromptEvent>(
      "operator-permission-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = "This run needs an operator permission. Enable it in Settings, then retry the automation.";
        response = "";
        setStreamingContent("");
        setGoogleConnectPrompt(null);
        setGitHubConnectPrompt(null);
        setNotionConnectPrompt(null);
        setDropboxConnectPrompt(null);
        setAssistantActivity({ kind: "signin" });
        googlePendingRetryRef.current = null;
        githubPendingRetryRef.current = null;
        notionPendingRetryRef.current = null;
        dropboxPendingRetryRef.current = null;
        setPermissionPrompt(e.payload);
      }
    );
    cleanupFns.push(unlistenPermissionPrompt);

    const unlistenGoogleConnectPrompt = await listen<GoogleWorkspaceConnectPromptEvent>(
      "google-workspace-connect-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = "Google Workspace is not connected. Connect it in Settings, then retry the automation.";
        response = "";
        setStreamingContent("");
        setPermissionPrompt(null);
        setGitHubConnectPrompt(null);
        setNotionConnectPrompt(null);
        setDropboxConnectPrompt(null);
        setGoogleConnectPrompt(e.payload);
        setGoogleConnectError(null);
        setGoogleConnectStatusText(null);
        setGoogleConnectBusy(false);
        setGoogleOauthPolling(false);
        setGoogleOauthAuthUrl(null);
        githubPendingRetryRef.current = null;
        notionPendingRetryRef.current = null;
        dropboxPendingRetryRef.current = null;
        googlePendingRetryRef.current = { prompt, historyPrompt };
        void refreshGoogleWorkspaceStatus().catch(() => {});
      }
    );
    cleanupFns.push(unlistenGoogleConnectPrompt);

    const unlistenGitHubConnectPrompt = await listen<GitHubConnectPromptEvent>(
      "github-connect-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = "GitHub is not connected. Connect it in Settings, then retry the automation.";
        response = "";
        setStreamingContent("");
        setPermissionPrompt(null);
        setGoogleConnectPrompt(null);
        setNotionConnectPrompt(null);
        setDropboxConnectPrompt(null);
        setAssistantActivity({ kind: "signin" });
        setGitHubConnectPrompt(e.payload);
        setGitHubConnectError(null);
        setGitHubConnectStatusText(null);
        setGitHubConnectBusy(false);
        setGitHubDeviceFlowPolling(false);
        setGitHubDeviceFlowStatus(null);
        googlePendingRetryRef.current = null;
        githubPendingRetryRef.current = { prompt, historyPrompt };
        notionPendingRetryRef.current = null;
        dropboxPendingRetryRef.current = null;
        void refreshGitHubStatus().catch(() => {});
        void refreshGitHubDeviceFlowStatus()
          .then((nextStatus) => {
            if (nextStatus.active) {
              setGitHubDeviceFlowPolling(true);
            }
          })
          .catch(() => {});
      }
    );
    cleanupFns.push(unlistenGitHubConnectPrompt);

    const unlistenNotionConnectPrompt = await listen<NotionConnectPromptEvent>(
      "notion-connect-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = "Notion is not connected. Connect it in Settings, then retry the automation.";
        response = "";
        setStreamingContent("");
        setPermissionPrompt(null);
        setGoogleConnectPrompt(null);
        setGitHubConnectPrompt(null);
        setDropboxConnectPrompt(null);
        setAssistantActivity({ kind: "signin" });
        setNotionConnectPrompt(e.payload);
        setNotionConnectError(null);
        setNotionConnectStatusText(null);
        setNotionConnectBusy(false);
        setNotionOauthPolling(false);
        setNotionOauthStatus(null);
        googlePendingRetryRef.current = null;
        githubPendingRetryRef.current = null;
        notionPendingRetryRef.current = { prompt, historyPrompt };
        dropboxPendingRetryRef.current = null;
        void refreshNotionStatus().catch(() => {});
        void refreshNotionOauthStatus()
          .then((nextStatus) => {
            if (nextStatus.active) {
              setNotionOauthPolling(true);
            }
          })
          .catch(() => {});
      }
    );
    cleanupFns.push(unlistenNotionConnectPrompt);

    const unlistenDropboxConnectPrompt = await listen<DropboxConnectPromptEvent>(
      "dropbox-connect-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = "Dropbox is not connected. Connect it in Settings, then retry the automation.";
        response = "";
        setStreamingContent("");
        setPermissionPrompt(null);
        setGoogleConnectPrompt(null);
        setGitHubConnectPrompt(null);
        setNotionConnectPrompt(null);
        setDropboxConnectPrompt(e.payload);
        setAssistantActivity({ kind: "signin" });
        setDropboxConnectError(null);
        setDropboxConnectStatusText(null);
        setDropboxConnectBusy(false);
        setDropboxOauthPolling(false);
        setDropboxOauthStatus(null);
        googlePendingRetryRef.current = null;
        githubPendingRetryRef.current = null;
        notionPendingRetryRef.current = null;
        dropboxPendingRetryRef.current = { prompt, historyPrompt };
        void refreshDropboxStatus().catch(() => {});
        void refreshDropboxOauthStatus()
          .then((nextStatus) => {
            if (nextStatus.active) {
              setDropboxOauthPolling(true);
            }
          })
          .catch(() => {});
      }
    );
    cleanupFns.push(unlistenDropboxConnectPrompt);

    const unlistenAgentActionPrompt = await listen<AgentPendingActionEvent>(
      "agent-action-confirmation-required",
      (e) => {
        if (finished || currentRequestId.current !== requestId) return;
        attentionReason = t("This run reached an action that needs confirmation. Run it manually in Chat to review and approve the action.");
        setPermissionPrompt(null);
        setGoogleConnectPrompt(null);
        setGitHubConnectPrompt(null);
        setNotionConnectPrompt(null);
        setDropboxConnectPrompt(null);
        setAssistantActivity({ kind: "action" });
        setPendingAgentAction(e.payload);
        setPendingAgentActionBusy(false);
        setPendingAgentActionError(null);
      }
    );
    cleanupFns.push(unlistenAgentActionPrompt);

    const unlistenDone = await listen("chat-done", () => {
      if (currentRequestId.current !== requestId) return;
      if (attentionReason && onRequestSettled) {
        finish({
          assistantContent: `Needs attention: ${attentionReason}`,
          markUpdated: true,
          outcome: "needs_attention",
          error: attentionReason,
        });
      } else {
        finish({
          assistantContent: response,
          markUpdated: true,
        });
      }
    });
    cleanupFns.push(unlistenDone);

    const unlistenError = await listen<string>("chat-error", (e) => {
      if (currentRequestId.current !== requestId) return;
      finish({
        assistantContent: `Error: ${e.payload}`,
        outcome: "failed",
        error: e.payload,
      });
    });
    cleanupFns.push(unlistenError);

    const unlistenCodeOffer = await listen("code-offer", () => {
      if (currentRequestId.current !== requestId) return;
      setCodeOffer((userText || prompt).trim());
    });
    cleanupFns.push(unlistenCodeOffer);

    const unlistenImageOffer = await listen("image-offer", () => {
      if (currentRequestId.current !== requestId) return;
      setImageOffer((userText || prompt).trim());
    });
    cleanupFns.push(unlistenImageOffer);

    if (finished || currentRequestId.current !== requestId) {
      cleanup();
      return;
    }
    try {
      const workTicketId = initialWorkTicketRef.current;
      initialWorkTicketRef.current = null;
      const returnedConvId = await invoke<string>("send_message_streaming", {
        prompt,
        historyPrompt,
        conversationId: activeConvId.current,
        modelOverride: null,
        storeUserMessage,
        folderPath: selectedFolderPath,
        allowSlowWebpage,
        onlineAccess: workTicketId ? initialOnlineAccess === true : null,
        workTicketId,
        deckMode: deckMode ?? null,
        uiLanguage: currentLanguage(),
      });

      if (!activeConvId.current) {
        activeConvId.current = returnedConvId;
        onConversationCreated(returnedConvId);
      }
    } catch (error) {
      if (currentRequestId.current !== requestId) return;
      finish({
        assistantContent: `Error: ${error}`,
        outcome: "failed",
        error: String(error),
      });
    }
  }

  // One batch call reads ALL attached images with a single model load; per-
  // image results stream back as vision-batch-progress events so each chip
  // updates the moment its photo is read. Slow machines just go slower —
  // nothing is refused, nothing crashes.
  const visionBatchesRef = useRef<Map<string, string[]>>(new Map());

  useEffect(() => {
    let unlisten: (() => void) | undefined;
    listen<{
      batch_id: string;
      index: number;
      total: number;
      ok: boolean;
      text?: string | null;
      error?: string | null;
    }>("vision-batch-progress", (event) => {
      const names = visionBatchesRef.current.get(event.payload.batch_id);
      const fileName = names?.[event.payload.index];
      if (!fileName) return;
      const applied = event.payload.ok
        ? {
            content: resolvedImageDescription(fileName, event.payload.text ?? ""),
            isAnalyzing: false,
            analysisError: undefined as string | undefined,
          }
        : {
            content: "",
            isAnalyzing: false,
            analysisError: formatImageAnalysisError(
              event.payload.error ?? "Image analysis failed"
            ),
          };
      applyReadResult(fileName, applied);
    }).then((un) => {
      unlisten = un;
    });
    let unlistenStage: (() => void) | undefined;
    listen<{ batch_id: string; stage: string; index?: number | null }>(
      "vision-batch-stage",
      (event) => {
        const names = visionBatchesRef.current.get(event.payload.batch_id);
        if (!names) return;
        const label =
          event.payload.stage === "reading"
            ? t("Reading now…")
            : t("Loading the reader…");
        const target =
          event.payload.index != null ? names[event.payload.index] : null;
        setAttachedFiles((prev) => {
          const next = prev.map((f) => {
            if (!(f.isImage || f.isAudio) || !f.isAnalyzing) return f;
            if (target ? f.name === target : names.includes(f.name)) {
              return { ...f, analysisStage: label };
            }
            return f;
          });
          attachedFilesRef.current = next;
          return next;
        });
      }
    ).then((un) => {
      unlistenStage = un;
    });
    return () => {
      unlisten?.();
      unlistenStage?.();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  // The ref at once, not when React gets to it: the send waiting on this reads the
  // ref the moment the reading ends.
  function applyReadResult(fileName: string, applied: Partial<AttachedFile>) {
    const apply = (f: AttachedFile) => (f.name === fileName && (f.isImage || f.isAudio) ? { ...f, ...applied } : f);
    attachedFilesRef.current = attachedFilesRef.current.map(apply);
    setAttachedFiles((prev) => prev.map(apply));
  }

  function analyzeImagesBatch(
    items: Array<{ name: string; imageBase64: string; kind?: "image" | "audio" }>
  ) {
    if (items.length === 0) return;
    const batchId = crypto.randomUUID();
    visionBatchesRef.current.set(
      batchId,
      items.map((item) => item.name)
    );
    const done = invoke<Array<string | null>>("describe_images", {
      batchId,
      imagesBase64: items.map((item) => item.imageBase64),
      kinds: items.map((item) => item.kind ?? "image"),
    })
      // The words themselves, in case the event for them is still on its way: a
      // message sent while the picture was being read was sent without them, and
      // the engine said it could not see any picture (robot, 2026-10-31).
      .then((read) => {
        items.forEach((item, at) => {
          const text = read[at];
          const waiting = attachedFilesRef.current.some((f) => f.name === item.name && f.isAnalyzing);
          if (text && waiting) {
            applyReadResult(item.name, { content: resolvedImageDescription(item.name, text), isAnalyzing: false, analysisError: undefined });
          }
        });
      })
      .catch((error) => {
        // Whole-batch failure (model missing, not enough memory): mark every
        // still-analyzing image with the friendly reason.
        const message = formatImageAnalysisError(error);
        setAttachedFiles((prev) => {
          const names = new Set(items.map((item) => item.name));
          const next = prev.map((f) =>
            (f.isImage || f.isAudio) && f.isAnalyzing && names.has(f.name)
              ? { ...f, content: "", isAnalyzing: false, analysisError: message }
              : f
          );
          attachedFilesRef.current = next;
          return next;
        });
      })
      .finally(() => {
        visionBatchesRef.current.delete(batchId);
        for (const item of items) imageAnalysisRef.current.delete(item.name);
      });
    for (const item of items) imageAnalysisRef.current.set(item.name, done);
  }

  async function processSelectedFiles(dropped: File[]) {
    if (attachDisabled || dropped.length === 0) return;
    const files = await expandZips(dropped);

    const results = await Promise.allSettled(files.map(readAttachedFile));
    const successful = results
      .filter((r): r is PromiseFulfilledResult<ReadResult> => r.status === "fulfilled")
      .map((r) => r.value);

    if (successful.length === 0) return;

    setAttachedFiles((prev) => [...prev, ...successful.map((r) => r.attached)]);
    attachedFilesRef.current = [...attachedFilesRef.current, ...successful.map((r) => r.attached)];

    analyzeImagesBatch(
      successful
        .filter((r) => (r.attached.isImage || r.attached.isAudio) && !!r.imageBase64)
        .map((r) => ({
          name: r.attached.name,
          imageBase64: r.imageBase64 as string,
          kind: r.attached.isAudio ? ("audio" as const) : ("image" as const),
        }))
    );
  }

  async function handleFilesSelectedLegacy(e: React.ChangeEvent<HTMLInputElement>) {
    let files = await expandZips(Array.from(e.target.files ?? []));
    if (files.length === 0) return;

    // On a machine too small to hold a second model, reading an image would
    // mean minutes of paging or an allocation failure that kills the app. Drop
    // images here, once, with an explanation — rather than accepting them and
    // failing per-file later, which reads as the app being broken.
    // Whether the CHAT engine has eyes is not the question: any reader on the
    // machine captions the image and hands the text to whichever engine is
    // answering. So the only dead ends left are a machine with no room and a
    // machine with no reader installed — and neither is fixed by switching
    // model, which is why there is no longer an offer to.
    const anyModelCanSee = models.some(
      (m) => (m.native_vision || m.vision_captioner) && m.downloaded,
    );
    const blocked = !imageReadingAvailable || !anyModelCanSee;

    if (blocked) {
      const images = files.filter((f) => f.type.startsWith("image/"));
      if (images.length) {
        files = files.filter((f) => !f.type.startsWith("image/"));
        const many = images.length === 1 ? "" : ` (${t("{count} skipped", { count: images.length })})`;
        setSkippedImagesNotice(
          !imageReadingAvailable
            ? t("PCs with 8 GB of memory or less can't read images{skipped}. Text and documents work normally.", { skipped: many })
            : t("No image reader is installed yet{skipped}. Add one in Settings and images will work in every chat.", { skipped: many }),
        );
      }
      if (files.length === 0) return;
    }

    const results = await Promise.allSettled(files.map(readAttachedFile));
    const successful = results
      .filter((r): r is PromiseFulfilledResult<ReadResult> => r.status === "fulfilled")
      .map((r) => r.value);

    setAttachedFiles((prev) => [...prev, ...successful.map((r) => r.attached)]);
    attachedFilesRef.current = [...attachedFilesRef.current, ...successful.map((r) => r.attached)];

    // Kick off image analysis in the background for each image.
    analyzeImagesBatch(
      successful
        .filter((r) => (r.attached.isImage || r.attached.isAudio) && !!r.imageBase64)
        .map((r) => ({
          name: r.attached.name,
          imageBase64: r.imageBase64 as string,
          kind: r.attached.isAudio ? ("audio" as const) : ("image" as const),
        }))
    );

    // Reset so the same file can be re-selected later.
    e.target.value = "";
  }

  async function handleFilesSelected(e: React.ChangeEvent<HTMLInputElement>) {
    await handleFilesSelectedLegacy(e);
  }

  function resetDragState() {
    dragDepthRef.current = 0;
    setIsDragActive(false);
  }

  function isFileDrag(e: React.DragEvent<HTMLElement>) {
    return Array.from(e.dataTransfer.types).includes("Files");
  }

  function handleDragEnter(e: React.DragEvent<HTMLElement>) {
    if (attachDisabled || !isFileDrag(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dragDepthRef.current += 1;
    setIsDragActive(true);
  }

  function handleDragOver(e: React.DragEvent<HTMLElement>) {
    if (attachDisabled || !isFileDrag(e)) return;
    e.preventDefault();
    e.stopPropagation();
    e.dataTransfer.dropEffect = "copy";
    if (!isDragActive) setIsDragActive(true);
  }

  function handleDragLeave(e: React.DragEvent<HTMLElement>) {
    if (attachDisabled || !isFileDrag(e)) return;
    e.preventDefault();
    e.stopPropagation();
    dragDepthRef.current = Math.max(0, dragDepthRef.current - 1);
    if (dragDepthRef.current === 0) {
      setIsDragActive(false);
    }
  }

  async function handleDrop(e: React.DragEvent<HTMLElement>) {
    if (attachDisabled || !isFileDrag(e)) return;
    e.preventDefault();
    e.stopPropagation();
    resetDragState();
    const files = Array.from(e.dataTransfer.files ?? []);
    await processSelectedFiles(files);
  }

  // Clear the pending attachments after a send. Their blob URLs are NOT revoked
  // here: the sent message now owns them so the user can still SEE the PDF/image
  // they attached (revoking on send made every sent attachment text-only). They
  // are released when the conversation changes or the view unmounts, which keeps
  // the original leak fixed — files stay pinned for one conversation, not forever.
  function clearAttachedFiles() {
    for (const f of attachedFilesRef.current) {
      imageAnalysisRef.current.delete(f.name);
    }
    setAttachedFiles([]);
    attachedFilesRef.current = [];
  }

  function removeAttachedFile(index: number) {
    setAttachedFiles((prev) => {
      const file = prev[index];
      if (file?.previewUrl) URL.revokeObjectURL(file.previewUrl);
      if (file?.docUrl) URL.revokeObjectURL(file.docUrl);
      if (file) imageAnalysisRef.current.delete(file.name);
      const next = prev.filter((_, i) => i !== index);
      attachedFilesRef.current = next;
      return next;
    });
  }

  // Claude-style long paste: a wall of pasted text becomes an attachment chip
  // above the composer instead of flooding the field. Same pipeline as files —
  // it's sent as a <file> block, so nothing downstream changes.
  function handlePasteLongText(text: string) {
    const pasted: AttachedFile = {
      id: `pasted-${crypto.randomUUID()}`,
      name: "Pasted text",
      // The WHOLE paste, not the first 40,000 characters of it. Anything over
      // 12,000 characters goes through the chunked pipeline, which has no
      // ceiling and digests it piece by piece -- but it can only digest what it
      // was handed, and cutting here meant the tail was gone before it ever got
      // there. The plain-chat path does its own cutting at prompt-build time,
      // so that path is still protected.
      content: text,
      isImage: false,
    };
    setAttachedFiles((prev) => {
      const next = [...prev, pasted];
      attachedFilesRef.current = next;
      return next;
    });
  }

  function dismissLargeFileWarn() {
    setLargeFileWarnDismissed(true);
  }

  function dismissLargeFileWarnPermanently() {
    localStorage.setItem(LARGE_FILE_WARN_KEY, "1");
    setLargeFileWarnDismissed(true);
  }

  function handleFolderSelect(path: string | null) {
    setSelectedFolderPath(path);
    const id = activeConvId.current;
    if (id) {
      invoke("update_conversation_folder", { id, folderPath: path }).catch(() => {});
    }
  }

  async function handleCreateFolder(name: string): Promise<void> {
    const folder = await invoke<{ path: string; title: string }>("create_memory_folder", { relativePath: name });
    setMemoryFolders((prev) => {
      const without = prev.filter((f) => f.path !== folder.path);
      return [...without, folder].sort((a, b) => a.path.localeCompare(b.path));
    });
    handleFolderSelect(folder.path);
  }

  // Editing a sent message: what followed it is dropped, here and in the
  // saved chat, and the new text is sent in its place.
  async function editMessage(index: number, text: string) {
    if (streaming || isPreparingSend || agentRunning || !conversationId) return;
    const userTurn = messages.slice(0, index).filter((m) => m.role === "user").length;
    try {
      await invoke("remove_messages_from_user_turn", { conversationId, userTurn });
    } catch (cause) {
      console.error("Could not edit the message:", cause);
      return;
    }
    setMessages((prev) => prev.slice(0, index));
    await sendMessage(text);
  }

  async function sendMessage(
    text: string,
    options?: { allowSlowWebpage?: boolean; webpageAnswered?: boolean; deckMode?: "build" | "chat" }
  ) {
    if (streaming || isPreparingSend || agentRunning) return;

    setWebpageConfirm(null);
    setDeckChoice(null);
    const draftText = text.trim();
    const initialFiles = [...attachedFilesRef.current];
    if (!draftText && initialFiles.length === 0) return;
    if (showFirstTry) {
      markFirstMessageSent();
      setShowFirstTry(false);
    }
    setMadeOnPcSeconds(null);
    if (!madeOnPcShown()) {
      firstAnswerTimer.current = { startedAt: performance.now(), offline: !(onlineFeatureAvailable && onlineModeEnabled) };
    }
    setEngineWaking(false);
    invoke<string>("engine_warm_state")
      .then((state) => setEngineWaking(state !== "ready"))
      .catch(() => {});
    // Sending means you want to see the answer: the question goes to the top of
    // the view (once it is on screen) and the answer is written below it.
    pinQuestionRef.current = true;
    nearBottomRef.current = false;
    setShowScrollToBottom(false);
    setQuestionRoom(scrollContainerRef.current?.clientHeight ?? 0);

    // Instant feedback: lock out repeat sends and clear the input the
    // moment Enter is hit — before any slow work (classification, image
    // analysis). The window must never look frozen.
    setIsPreparingSend(true);
    setInputValue("");
    // Sent is not a draft. Clear the stored copy too, or coming back to this
    // chat would repopulate the box with the message you just sent.
    writeDraft(conversationId, "");

    // A plain-text message is the only thing the router classifies. Show
    // its bubble immediately so there is something on screen while the
    // classifier runs; messages with attachments skip classification.
    const isTextOnly = !!draftText && initialFiles.length === 0;
    if (isTextOnly) {
      setMessages((prev) => [...prev, { role: "user", content: draftText }]);
    }

    // Let the pending bubble actually paint before the classifier saturates
    // the CPU — otherwise the webview renderer is starved and the feedback
    // shows up seconds late. Never longer than a moment: with the engine at work on the graphics chip the screen shares,
    // no frame comes until it is done, and it only makes way for a message it has been given.
    await new Promise<void>((resolve) => {
      requestAnimationFrame(() => requestAnimationFrame(() => resolve()));
      setTimeout(resolve, 100);
    });

    // Auto-route: the model classifies the message into chat / desktop.
    // Browser automation is disabled until it is reliable enough for launch.
    let route = "chat";
    if (computerUseAvailable && isTextOnly) {
      try {
        route = shouldForceChatRoute(draftText)
          ? "chat"
          : await invoke<string>("classify_intent", { text: draftText });
        if (!BROWSER_ROUTE_ENABLED && route === "browser") {
          route = "chat";
        }
      } catch {
        route = "chat";
      }
    }

    if (route === "desktop" || (BROWSER_ROUTE_ENABLED && route === "browser")) {
      // Computer-use always starts a fresh conversation.
      setMessages([{ role: "user", content: draftText }]);
      setAgentSteps([]);
      setAgentRunning(true);
      setIsPreparingSend(false);
      try {
        const newConvId = await invoke<string>("start_computer_use_uia", {
          task: draftText,
          background: true,
        });
        activeConvId.current = newConvId;
        onConversationCreated(newConvId);
      } catch (err) {
        setAgentRunning(false);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: t("Could not start agent: {error}", { error: String(err) }) },
        ]);
      }
      return;
    }

    // Study mode: when documents OR images of notes are attached, let the model
    // decide whether the user wants a consolidated study guide built from all of
    // them rather than a direct answer. No keyword triggers — the model reasons;
    // "answer" (the default) falls through to the normal chat path below. Images
    // count too: they're OCR'd to text (describe_image transcribes), so a photo
    // of handwritten notes is a valid study source.
    if (initialFiles.length > 0 && draftText.trim()) {
      // Files that fit the window go to ordinary chat, which already writes a
      // study guide, flashcards or a quiz when asked, in the person's language.
      // Asking the engine "is this studying?" first cost a whole engine pass on
      // every message with a file (2026-10-05). Only a file too long to read at
      // once goes to the piece-by-piece reader, and only then is it worth
      // asking what the person wants out of it.
      let studyRoute = "answer";
      // Never-say-no override: the classifier decides FLAVOR, but SIZE decides
      // SURVIVAL. When the combined attachments can't fit one context window,
      // the plain-chat path would silently truncate ("longer than I can take") —
      // so any oversized payload goes through the chunked map-reduce pipeline
      // instead, which digests it piece by piece with progress and no ceiling.
      const totalAttachedChars = initialFiles.reduce((sum, f) => sum + f.content.length, 0);
      // The line is drawn from the model's real window, not a fixed number. It
      // was 12,000 characters, but a 4,096-token window — every Sprout machine —
      // is full at roughly 6,000 once the instructions and room for the reply are
      // taken out. Anything in between was neither read in pieces nor read whole:
      // it was cut, and the reply opened with "I could only read part of it"
      // (2026-09-17, on both Gemma and Phi). Instructions ~1,000 tokens, the reply
      // a third of the window, ~3 characters per token to stay on the safe side
      // for languages other than English.
      // Asked now: the window follows free memory, and one remembered from the start
      // (16,384) sent a long file to chat at 8,192, which read only its two ends
      // (E2B, robot, 2026-10-31).
      const windowNow = await invoke<ModelInfo>("get_model_info")
        .then((info) => info.context_size ?? contextSize)
        .catch(() => contextSize);
      const CHUNK_ROUTE_CHARS =
        windowNow > 0
          ? Math.max(3_000, Math.floor((windowNow - 1_000 - windowNow / 3) * 3))
          : 5_000;
      // Remember what was ASKED before size overrules the route. The long-document
      // pipeline is how a big file gets read; it must not also decide that the
      // answer is a study guide. "Summarise this in 5 bullets" should come back
      // as five bullets however long the paste was.
      let studyRequested = false;
      if (totalAttachedChars > CHUNK_ROUTE_CHARS) {
        setAssistantActivity({ kind: "files", label: t("Looking at your documents") });
        try {
          studyRequested =
            (await invoke<string>("classify_study_intent", {
              text: draftText,
              fileCount: initialFiles.length,
            })) === "study";
        } catch {
          studyRequested = false;
        }
        studyRoute = "study";
      }
      if (studyRoute === "study") {
        // Wait for any image transcription (OCR) to finish so we have its text.
        if (initialFiles.some((file) => file.isImage && file.isAnalyzing)) {
          await waitForImageAnalysis(initialFiles);
        }
        // Every attachment that yielded usable text becomes a study source —
        // OCR'd note photos included.
        const studyDocs = attachedFilesRef.current.filter((f) => f.content.trim());
        // Scanned/image-only PDFs (and other unreadable files) carry a notice
        // instead of text — never fed to the model.
        const skippedNotices = attachedFilesRef.current
          .filter((f) => f.unsupportedNotice)
          .map((f) => f.unsupportedNotice as string);
        // If nothing was readable but files WERE scanned, tell the user — don't
        // silently fall through to a generic chat reply.
        if (studyDocs.length === 0 && skippedNotices.length > 0) {
          setMessages([
            {
              role: "user",
              content: draftText,
              attachedFileNames: attachedFilesRef.current.map((f) => f.name),
            },
            {
              role: "assistant",
              content: `I couldn't read any text from those files.\n\n${skippedNotices.join("\n\n")}`,
            },
          ]);
          clearAttachedFiles();
          setIsPreparingSend(false);
          return;
        }
        if (studyDocs.length > 0) {
          // Same-chat: APPEND the study request to the current conversation
          // instead of wiping it and spawning a new chat.
          setMessages((prev) => [
            ...prev,
            {
              role: "user",
              content: draftText,
              attachedFileNames: studyDocs.map((f) => f.name),
              // The whole text behind each chip, as a chat message with a file has
              // (it said "No preview is available", Hector 2026-11-05).
              attachedFilePreviews: studyDocs.map((f) => ({
                name: f.name,
                text: sanitizePromptText(f.content).trim(),
              })),
            },
          ]);
          clearAttachedFiles();
          setStudyProgress({
            stage: "mapping",
            current: 0,
            total: 0,
            detail: t("Reading your documents"),
          });
          setIsPreparingSend(false);
          try {
            const sources = studyDocs.map((f) => ({ name: f.name, text: f.content }));
            const hadConversation = !!activeConvId.current;
            const convId = await invoke<string>("build_study_digest", {
              task: draftText,
              sources,
              conversationId: activeConvId.current,
              studyRequested,
            });
            // Only adopt a new conversation when we started from a blank home
            // screen; an existing chat stays exactly where it was.
            if (!hadConversation) {
              activeConvId.current = convId;
              onConversationCreated(convId);
            }
          } catch (err) {
            setStudyProgress(null);
            setMessages((prev) => [
              ...prev,
              {
                role: "assistant",
                content: studyRequested
                  ? t("Could not build study guide: {error}", { error: String(err) })
                  : t("Could not read that document: {error}", { error: String(err) }),
              },
            ]);
          }
          return;
        }
      }
    }

    // Chat path.
    setPermissionPrompt(null);
    setGoogleConnectPrompt(null);
    setGoogleConnectError(null);
    setGoogleConnectStatusText(null);
    setGoogleOauthPolling(false);
    setPendingAgentAction(null);
    setPendingAgentActionBusy(false);
    setPendingAgentActionError(null);
    googlePendingRetryRef.current = null;
    setIsPreparingSend(true);
    const initialActivity =
      attachedFilesRef.current.length > 0
        ? { kind: "files" as const, label: t("Reading attachments") }
        : (() => {
            // Offline, nothing is browsed: "Why now" in a deck brief showed "Browsing web"
            // with Online off (robot, 15 Nov). Same check as where the reply starts.
            const guessed = inferAssistantActivityPlan(text)[0] ?? "compose";
            const canBrowse = onlineFeatureAvailable && (onlineModeEnabled || initialOnlineAccess === true);
            return { kind: guessed === "web" && !canBrowse ? ("compose" as const) : guessed };
          })();
    setAssistantActivity(initialActivity);
    let handedOffToStreaming = false;
    try {
      if (initialFiles.some((file) => file.isImage && file.isAnalyzing)) {
        await waitForImageAnalysis(initialFiles);
      }

      const filesToSend = attachedFilesRef.current.map((file) =>
        file.isImage && !file.content && !file.analysisError
          ? { ...file, content: fallbackImageDescription(file.name) }
          : file
      );
      if (filesToSend.some((file) => file.isImage && !!file.analysisError)) return;

      const userText =
        draftText ||
        (filesToSend.some((file) => file.isImage)
          ? t("Describe this image.")
          : t("Analyze the attached file."));

      // The full prompt sent to the model includes file content.
      // The displayed bubble shows only the user's text to keep history readable.
      const fullPrompt = buildPromptWithFiles(userText, filesToSend);
      const historyPrompt = buildHistoryMessage(userText, filesToSend);
      // The sent message takes over these object URLs (see clearAttachedFiles);
      // track them against this conversation so the switch cleanup can release them.
      for (const f of filesToSend) {
        if (f.previewUrl)
          sentObjectUrlsRef.current.push({ convId: conversationId, url: f.previewUrl });
        if (f.docUrl)
          sentObjectUrlsRef.current.push({ convId: conversationId, url: f.docUrl });
      }
      // Before a slow machine spends minutes writing a page, ask. Returning here
      // leaves the message on screen unsent, and the finally below puts the
      // composer back. Attachments take the document path and never land here.
      if (isTextOnly && !options?.webpageAnswered) {
        const confirm = await invoke<{ minutes: number | null } | null>(
          "webpage_needs_confirmation",
          { prompt: draftText, conversationId }
        ).catch(() => null);
        if (confirm) {
          setWebpageConfirm({ text: draftText, minutes: confirm.minutes });
          return;
        }
      }
      // A deck asked for: build the slides, or answer in chat? Asked before the
      // engine starts, so a deck is built in one go instead of an outline that
      // is rebuilt afterwards.
      // "Disconnect my email": done by the app, no engine.
      // The phrase the connect card tells each language to type is heard too.
      const DISCONNECT_PHRASES = [
        "افصل بريدي", "trenne meine e-mail", "déconnecter ma messagerie", "deconnecter ma messagerie", "मेरा ईमेल डिस्कनेक्ट करें", "putuskan emailku",
        "scollega la mia email", "メールの接続を解除", "이메일 연결 해제", "koppel mijn e-mail los", "odłącz moją pocztę", "desconectar meu e-mail",
        "отключи мою почту", "ยกเลิกการเชื่อมต่ออีเมลของฉัน", "e-postamın bağlantısını kes", "відключи мою пошту", "ngắt kết nối email của tôi",
        "断开我的邮箱", "中斷我的電子郵件連結",
      ];
      const typedPlain = draftText.trim().toLowerCase().replace(/[.!。！«»„“”"'‘’「」\s]+$/u, "").replace(/^[«»„“”"'‘’「」\s]+/u, "");
      if (isTextOnly && (DISCONNECT_PHRASES.includes(typedPlain) || /^(please\s+)?(disconnect|forget)\s+(my\s+)?(e-?mail|mail|inbox)(\s+account)?\s*[.!]?$|^(por favor\s+)?(desconecta|olvida)\s+(mi\s+)?(correo|email)(\s+electr[oó]nico)?\s*[.!]?$/i.test(draftText.trim()))) {
        const es = /^(por favor\s+)?(desconecta|quita|olvida)/i.test(draftText.trim());
        await invoke("mail_disconnect").catch(() => null);
        setMessages((prev) => [
          ...prev,
          { role: "assistant", content: es ? "Hecho: tu correo está desconectado y su contraseña se ha borrado de este PC." : t("Done: your email is disconnected and its password is deleted from this PC.") },
        ] as typeof prev);
        return;
      }
      // A card waiting for a click, answered in words: "vale hazlo", "ok go" press its button;
      // "deshazlo" undoes a tidy just done. The engine said "vale hazlo is not clear to me" and
      // "deshazlo todo" did nothing (devil set, m32, 22 Nov). Short, plain, and no "but"/"wait".
      if (isTextOnly && !options?.deckMode) {
        const said = draftText.trim().toLowerCase();
        const short = said.split(/\s+/).length <= 6;
        // What it does to the email or WhatsApp card waiting on screen, heard by meaning (see card_reply.rs).
        // Only from right under it, or one exchange later: with a deck made since, "add a slide" is about the deck.
        const cardWaits = [mailDraft, waDraft].some((draft) => {
          const kept = draft?.stage === "ready" && savedCards.find((c) => c.id === draft.cardId);
          return !!kept && messages.length - kept.position <= 2;
        });
        // An email newer than the card has no address yet: one typed now is its own, and moves no card. Ana's email would
        // have gone to the boss, whose email was just written.
        const mailCard = mailDraft?.stage === "ready" || mailDraft?.stage === "sent" ? savedCards.find((c) => c.id === mailDraft.cardId) : undefined;
        // Sent already, it can still go to somebody else as well: "the same to Ana".
        const justSent = !cardWaits && mailDraft?.stage === "sent" && !!mailCard && messages.length - mailCard.position <= 2;
        const newerEmail = !!mailCard && messages.slice(mailCard.position).some((m) => m.role === "assistant" && (!!draftSubjectFrom(m.content) || SUBJECT_SHAPE.test(m.content)));
        const [heard, cardGoesTo] = cardWaits || justSent
          ? await invoke<[string, string | null]>("card_reply", { prompt: draftText, goesTo: mailCard && !newerEmail ? mailCard.to : null }).catch(() => ["other", null] as [string, null])
          : ["other", null];
        const toCard = justSent && heard !== "copy_to" ? "other" : heard;
        const hedged = /\b(no|not|don'?t|but|pero|però|wait|espera|menos|except|excepto|keep|deja|primero|first)\b/.test(said);
        const goAhead = short && !hedged && /^(ok(ay)?|vale|va|venga|dale|s[ií]|yes|yep|yeah|sure|go|adelante|endavant|d'acord|perfect[oe]?|confirm[oa]?|hazlo|do it|fes-?ho)\b/.test(said);
        const undo = /\b(undo|deshaz(lo)?|desfes|desfés|desfes-ho|put (them|it|everything) back|como estaba|com estava|as it was|revert)\b/.test(said);
        // Also with nothing left to move ("ya está ordenada"): the last tidy of that folder is what
        // they mean ("uy no, deshazlo" did nothing, fresh set c, m35, 23 Nov).
        const tidyUndoable = tidy && (tidy.stage === "done" || (tidy.stage === "ready" && (tidy.plan?.moves.length ?? 0) === 0));
        if (undo && mailAction?.stage === "ready" && mailAction.plan) {
          const es = mailAction.spanish;
          keepAsked(draftText);
          keepInChat(es ? "No se había hecho nada todavía: quito el plan y todo sigue como estaba." : t("Nothing had been done yet: I've dropped the plan, and everything is as it was."));
          setMailAction({ ...mailAction, stage: "dismissed" });
          return;
        }
        // "uf no, deshazlo" on a tidy plan never confirmed: nothing moved, the plan goes (fresh set f,
        // m38, 24 Nov: the engine asked "what do you want me to undo?").
        if (undo && tidy?.stage === "ready") {
          const es = tidy.spanish;
          keepAsked(draftText);
          keepInChat(es ? "No se había movido nada todavía: quito el plan y la carpeta sigue como estaba." : t("Nothing had been moved yet: I've dropped the plan, and the folder is as it was."));
          setTidy({ ...tidy, stage: "dismissed" });
          return;
        }
        if (undo && tidyUndoable) {
          keepAsked(draftText);
          void undoTidy();
          return;
        }
        const leavesOut = /\b(no muevas|no lo muevas|no la muevas|no toques|no lo toques|no la toques|d[eé]ja(lo|la|los|las)?|don'?t (move|touch)|leave (the|my|it|that|them)|except|menos|excepto|no moguis|no toquis|deixa(-?l|-?la)?)\b/.test(said);
        if (leavesOut && tidy?.stage === "ready" && tidy.plan) {
          const { folder, spanish } = tidy;
          tidyPromptRef.current = `${tidyPromptRef.current} ${draftText}`.trim();
          keepAsked(draftText);
          const before = tidy.plan.moves.length;
          invoke<NonNullable<typeof tidy>["plan"]>("tidy_plan", { folder, prompt: tidyPromptRef.current })
            .then((plan) => {
              const after = plan?.moves.length ?? 0;
              keepInChat(
                after < before
                  ? spanish ? `Vale: eso se queda donde está. El plan mueve ahora ${after} archivos.` : t(`OK: that stays where it is. The plan now moves ${after} files.`)
                  : spanish ? "No he encontrado ese archivo en el plan, así que no cambia nada." : t("I couldn't find that file in the plan, so nothing changes."),
              );
              setTidy({ folder, spanish, stage: "ready", plan });
            })
            .catch(() => null);
          return;
        }
        if (goAhead && tidy?.stage === "ready") {
          keepAsked(draftText);
          void applyTidy();
          return;
        }
        // "ok send", "envíalo" under a Send card: the click sends, never typing. The engine said "I
        // cannot send messages, copy and paste it" with the Send button right there (fresh set d,
        // m36, 24 Nov). Said in code, in their language.
        // "his number is 624664115" under a WhatsApp card with no number: the card gets it. The engine
        // answered "I cannot send WhatsApp messages, open WhatsApp and search the number" (fresh set e,
        // Qwen, 24 Nov; Hector saw it in the robot window).
        if (waDraft?.stage === "ready" && !waDraft.phone && said.split(/\s+/).length <= 12) {
          const digits = draftText.replace(/\D/g, "");
          const phone = digits.length === 9 && /^[6-9]/.test(digits) ? `34${digits}` : digits.length >= 10 && digits.length <= 15 ? digits.replace(/^00/, "") : null;
          const spanishSaid = /[áéíóúñ]|\b(su|el|es|numero|movil|telefono)\b/.test(said);
          const catalanSaid = /\b(el seu|és|mòbil|telèfon)\b/.test(said);
          if (phone || (digits.length >= 5 && digits.length <= 8)) {
            const reply = phone
              ? catalanSaid
                ? `Fet: la targeta ara va a +${phone}. Revisa-la i prem **Envia**.`
                : spanishSaid
                  ? `Hecho: la tarjeta va ahora a +${phone}. Revísala y pulsa **Enviar**.`
                  : t("Done: the card now goes to +{phone}. Check it and press **Send**.", { phone })
              : spanishSaid || catalanSaid
                ? `Ese número tiene ${digits.length} cifras y parece incompleto. ¿Me lo pasas entero?`
                : t("That number has {n} digits and looks incomplete. Can you send me the whole number?", { n: String(digits.length) });
            answerHere(draftText, reply);
            if (phone) setWaDraft({ ...waDraft, phone, stage: "ready" });
            return;
          }
        }
        const typedSend = toCard === "send";
        if (typedSend && (mailDraft?.stage === "ready" || waDraft?.stage === "ready")) {
          const spanishAsk = /[áéíóúñ]|\b(env[ií]a|m[aá]nda|vale|venga|dale|ya)\b/.test(said);
          const catalanAsk = /\b(envia-?l|envia'l|ja pots|va,?)\b/.test(said);
          const reply = catalanAsk
            ? "Prem **Envia** a la targeta de sobre: només envio quan hi fas clic, mai quan m'ho escrius."
            : spanishAsk
              ? "Pulsa **Enviar** en la tarjeta de arriba: solo envío cuando haces clic, nunca cuando me lo escribes."
              : t("Press **Send** on the card above: I only send when you click it, never from a typed message.");
          answerHere(draftText, reply);
          return;
        }
        // A change to the email on the Send card ("make it more formal and in spanish pls"): the
        // rewrite becomes the card's text, still to the same person, still not sent (devil set, m32,
        // 22 Nov: the card kept the old text and the chat wrote about PowerPoint).
        const editsTheDraft = toCard === "change";
        // The same for the WhatsApp card ("ponlo más simpático"): the rewrite becomes its message.
        if (waDraft?.stage === "ready" && editsTheDraft) {
          setWaDraft({ ...waDraft, stage: "waiting", since: messages.length });
        }
        // "Actually no, send it to me instead", "not him, ana@example.com": the waiting email, as it is, goes there.
        if (mailDraft?.stage === "ready" && (toCard === "to_themselves" || toCard === "to_another")) {
          const spanishSaid = /[áéíóúñ]|\b(a mi|mismo|misma|correo|mejor)\b/.test(said);
          keepAsked(draftText);
          if (cardGoesTo) {
            const body = toCard === "to_another" ? await invoke<string>("email_for_another", { body: mailDraft.body, to: mailDraft.to }).catch(() => mailDraft.body) : mailDraft.body;
            setMailDraft({ ...mailDraft, to: cardGoesTo, body });
            keepInChat(spanishSaid ? `Cambiado: ahora va a ${cardGoesTo}. Revísalo y pulsa **Enviar**.` : t("Changed: it now goes to {own}. Check it and press **Send**.", { own: cardGoesTo }));
          } else {
            keepInChat(spanishSaid ? "No sé cuál es tu dirección de correo: conecta tu correo y vuelve a pedírmelo." : t("I don't know your own email address: connect your email and ask me again."));
          }
          return;
        }
        // "The same to ana@example.com": the app copies it, on a card of its own, and it stands in the chat as one the
        // engine wrote. An answer or a forwarded email is not for somebody else as it is.
        if (mailDraft && toCard === "copy_to" && cardGoesTo && !mailDraft.inReplyTo && !mailDraft.forward) {
          const { subject, body: text, to } = mailDraft;
          const body = await invoke<string>("email_for_another", { body: text, to }).catch(() => text);
          answerHere(draftText, subject ? `Subject: ${subject}\n\n${body}` : body);
          setMailDraft({ to: cardGoesTo, subject, inReplyTo: "", body, stage: "ready" });
          return;
        }
        if (mailDraft?.stage === "ready" && editsTheDraft) {
          setMailDraft({ ...mailDraft, body: "", was: mailDraft.body, stage: "waiting", since: messages.length });
        }
        // A change to the project just offered to Code ("add dark mode", "it doesnt save, fix"): it
        // goes with the project, not to the chat, which said "I am a text-based assistant" (devil set,
        // m32, 22 Nov).
        const changesTheProject = /^(add|make it|fix|change|now add|and add|also|it doesn'?t|it does not|a[ñn]ade|ponle|haz que|arregla|cambia|tambi[eé]n|afegeix|fes que)\b/.test(said);
        // An edit of a waiting WhatsApp or email card goes to the card, never to a project offer left
        // from the same turn: "Añade pan." under a shopping-list WhatsApp got "Open it in Code" (set e, m43, 26 Nov).
        const editsAWaitingCard = editsTheDraft && (waDraft?.stage === "ready" || mailDraft?.stage === "ready");
        if (codeOffer && RELEASE_FEATURES.workbenchAgents && changesTheProject && !editsAWaitingCard && said.split(/\s+/).length <= 15) {
          const spanishAsk = /[áéíóúñ¿¡]|\b(a[ñn]ade|ponle|haz|arregla|cambia|tambi[eé]n)\b/.test(said);
          setCodeOffer(`${codeOffer}\n\n${draftText.trim()}`);
          answerHere(draftText, spanishAsk ? "Eso va con el proyecto de arriba: pulsa «Ábrelo en Código» y lo hace con este cambio incluido." : t("That goes with the project above: press Open it in Code and Code builds it with this change included."));
          return;
        }
        // A change to the waiting mail card, in words: "wait keep the music one", "actually keep tech
        // brief" take those senders off; "no, millor a una carpeta que es digui Ofertes" changes the
        // folder; "y también lo de Ana" adds hers. All four went to the engine, which said "I don't
        // know what the music one is" and then ran the old plan (fresh and devil sets, m33, 23 Nov).
        if (mailAction?.stage === "ready" && mailAction.plan && said.split(/\s+/).length <= 14) {
          const plan = mailAction.plan;
          const es = mailAction.spanish;
          const plainOf = (s: string) => s.toLowerCase().normalize("NFD").replace(/[̀-ͯ]/g, "").replace(/[^a-z0-9@.]+/g, " ");
          // The sender's own English words, said in Spanish or Catalan ("la de tecnología" is Tech Brief).
          const TWINS: Record<string, string> = { tecnologia: "tech", musica: "music", tienda: "shop", tiendas: "shop", botiga: "shop", botigues: "shop", banco: "bank", banc: "bank", clinica: "clinic", entrenador: "coach", gimnasio: "gym", gimnas: "gym", noticias: "news", ofertas: "deals", uni: "ua", universidad: "ua", universitat: "ua", university: "ua", facultad: "ua", insti: "school", cole: "school", colegio: "school", escuela: "school", trabajo: "job", empleo: "job", feina: "job", vuelos: "fly", flights: "fly", libros: "llibreria", books: "libreria" };
          const words = (s: string) =>
            plainOf(s)
              .split(/\s+/)
              .filter((w) => w.length >= 3 && !/^(the|one|ones|email|emails|mail|mails|correo|correos|correu|correus|that|this|those|these|uno|una|els|les|los|las|del|wait|actually|espera|mejor|millor|also|too|tambien|tambe|and|keep|leave|except|deja|dejame|menos|excepto|sin|salvo|manten|guarda|treu|but|not|pero|thing|stuff|cosa|cosas|todo|all|please|pls|porfa|nope|donde|esta|where|alone|aqui|read|like|want|love|solo|only|just|nomes|don|dont|never|unsubscribe|archive|move|baja|archiva|mueve|ese|esa|eso|esos|esas|aquest|aquell|aquella|tmb|tbn)$/.test(w))
              .flatMap((w) => (TWINS[w] ? [w, TWINS[w]] : [w]));
          // "espera, la de tecnología no", "wait, not the music one": what to leave out, then "no" (fresh set
          // c, m35, 23 Nov: it went to the engine, then the old plan ran).
          const keepAsk =
            /\b(keep|leave|except|but not|not the|deja|d[eé]jame|menos|excepto|sin tocar|no toques|mant[eé]n|salvo|treu|no toquis|deixa|excepte|menys|don'?t|do not|never)\b/.test(said) ||
            /^(espera|wait|ui|uy|ah|oh|hmm)?[ ,]*(la|el|lo|les|los|las|els|the)?\s*(de|del)?\s*[\p{L} ]{3,30}\s(no|not|nope)[.!]?$/u.test(said);
          // "y el d netflix ese de novedades tb": "tb", or a follow-up opening with "y el / and the",
          // adds to the plan (fresh set f, m38, 24 Nov: it got "no tengo acceso").
          const addAsk = /\b(tambi[eé]n|tamb[eé]|tb|tmb|tbn|also|too|as well|y lo de|i lo de|and the|a[ñn]ade|afegeix|add)\b/.test(said) || /^(y|i|and|e) (el|la|lo|los|las|els|les|the|that|ese|esa|aquest|aquell)\b/.test(said);
          const folderAsk = plan.action.kind === "move" ? said.match(/(?:carpeta|folder|label|etiqueta)\s+(?:que\s+(?:se\s+llame|es\s+digui|s'anomeni)\s+|called\s+|named\s+|llamada\s+|anomenada\s+)?([\p{L}\d][\p{L}\d ]{0,30})$/u) : null;
          if (folderAsk && folderAsk[1]) {
            const raw = draftText.trim().slice(-folderAsk[1].length).trim();
            const folder = raw.charAt(0).toUpperCase() + raw.slice(1);
            answerHere(draftText, es ? `Cambiado: ahora van a «${folder}». No pasa nada hasta que confirmes.` : t(`Changed: they now go to "${folder}". Nothing happens until you confirm.`));
            setMailAction({ ...mailAction, plan: { ...plan, action: { kind: "move", folder } } });
            return;
          }
          if (keepAsk && !addAsk) {
            // "actually keep tech brief, only shopmax": what follows "only" stays in the plan. Both were
            // taken off and 0 were left (fresh set d, m36, 24 Nov).
            const [leaveOut, ...rest] = said.split(/\b(?:only|just|solo|s[oó]lo|nom[eé]s|[uú]nicamente)\b/);
            const stays = words(rest.join(" "));
            const targets = words(leaveOut).filter((w) => !stays.includes(w));
            const kept = plan.items.filter((item) => {
              const text = ` ${plainOf(`${item.from} ${item.subject}`)} `;
              const has = (w: string) => text.includes(` ${w} `) || text.includes(` ${w}@`) || text.includes(`@${w}`);
              return targets.some(has) && !stays.some(has);
            });
            if (targets.length > 0 && kept.length === 0) {
              // Nothing matched: said so, the list stays, and a typed "ok" won't run it (see mailKeepUnresolvedRef).
              mailKeepUnresolvedRef.current = true;
              const senders = Array.from(new Set(plan.items.map((item) => item.from.replace(/<.*$/, "").trim() || item.from))).join(", ");
              answerHere(draftText, es ? `No sé cuál quieres dejar fuera: ninguno coincide. En la lista están: ${senders}. Dime cuál, como sale ahí. No pasa nada hasta que confirmes en la tarjeta.` : t(`I can't tell which one to leave out: none matches. The list has: ${senders}. Tell me which, as it's written there. Nothing happens until you confirm on the card.`));
              return;
            }
            if (targets.length > 0 && kept.length > 0) {
              mailKeepUnresolvedRef.current = false;
              const left = plan.items.filter((item) => !kept.includes(item));
              const who = Array.from(new Set(kept.map((item) => item.from.replace(/<.*$/, "").trim() || item.from))).join(", ");
              answerHere(draftText, es ? `Quitado del plan: ${who}. Quedan ${left.length}. No pasa nada hasta que confirmes.` : t(`Taken off the plan: ${who}. ${left.length} left. Nothing happens until you confirm.`));
              setMailAction({ ...mailAction, plan: { ...plan, items: left } });
              return;
            }
          }
          // "solo ShopMax", "only the bank one", with nothing to take off named: only that one stays.
          const onlyAsk = said.match(/\b(?:only|just|solo|s[oó]lo|nom[eé]s|[uú]nicamente)\b(.+)$/);
          if (onlyAsk && !addAsk) {
            const stays = words(onlyAsk[1]);
            const has = (item: MailPlan["items"][number]) => {
              const text = ` ${plainOf(`${item.from} ${item.subject}`)} `;
              return stays.some((w) => text.includes(` ${w} `) || text.includes(`@${w}`));
            };
            const keptHere = plan.items.filter(has);
            if (stays.length > 0 && keptHere.length > 0 && keptHere.length < plan.items.length) {
              mailKeepUnresolvedRef.current = false;
              const off = plan.items.filter((item) => !has(item));
              const who = Array.from(new Set(off.map((item) => item.from.replace(/<.*$/, "").trim() || item.from))).join(", ");
              answerHere(draftText, es ? `Quitado del plan: ${who}. Quedan ${keptHere.length}. No pasa nada hasta que confirmes.` : t(`Taken off the plan: ${who}. ${keptHere.length} left. Nothing happens until you confirm.`));
              setMailAction({ ...mailAction, plan: { ...plan, items: keptHere } });
              return;
            }
          }
          if (addAsk && !keepAsk) {
            const targets = words(said);
            if (targets.length > 0) {
              const verb = plan.action.kind === "move" ? `move the emails from ${targets.join(" ")} to a folder called ${plan.action.folder}` : plan.action.kind === "unsubscribe" ? `unsubscribe me from ${targets.join(" ")}` : `archive the emails from ${targets.join(" ")}`;
              const more = await invoke<MailPlan | null>("mail_action_plan", { prompt: verb }).catch(() => null);
              const fresh = (more?.items ?? []).filter((item) => !plan.items.some((have) => have.id === item.id));
              if (fresh.length > 0) {
                answerHere(draftText, es ? `Añadidos al plan: ${fresh.length}. No pasa nada hasta que confirmes.` : t(`Added to the plan: ${fresh.length}. Nothing happens until you confirm.`));
                setMailAction({ ...mailAction, plan: { ...plan, items: [...plan.items, ...fresh] } });
                return;
              }
            }
          }
        }
        if (goAhead && mailAction?.stage === "ready" && mailAction.plan && mailAction.plan.items.length > 0) {
          if (mailKeepUnresolvedRef.current) {
            const es = mailAction.spanish;
            answerHere(draftText, es ? "Antes dime cuál dejar fuera, o pulsa Confirmar en la tarjeta si la lista ya está bien." : t("First tell me which one to leave out, or press Confirm on the card if the list is right as it is."));
            return;
          }
          keepAsked(draftText);
          void applyMailPlan(mailAction.spanish, mailAction.plan, false);
          return;
        }
      }
      // Organising their mail ("archive the linkedin emails", "unsubscribe me from..."): the app
      // plans it and shows exactly what changes; nothing happens before Confirm.
      if (isTextOnly && !options?.deckMode) {
        const spanish = /[áéíóúñ¿¡]|\b(correos?|bandeja|baja|archiva|mueve|carpeta|mis?)\b/i.test(draftText);
        const planned = await invoke<MailPlan | null>("mail_action_plan", { prompt: draftText })
          .then((plan) => ({ plan, error: null as string | null }))
          .catch((e) => ({ plan: null, error: String(e) }));
        if (planned.error && /No email is connected/.test(planned.error)) {
          const [, , google] = await invoke<[boolean, string | null, GoogleMailOffer]>("mail_request", { prompt: draftText }).catch(() => [false, null, "none"] as [boolean, string | null, GoogleMailOffer]);
          setMailConnect({ text: draftText, spanish, google });
          return;
        }
        if (planned.error || planned.plan) {
          keepAsked(draftText);
          // Allowed always for this sender, inbox and action: done now, with Undo on the card.
          if (planned.plan && planned.plan.items.length > 0 && mailAlwaysAllowed(planned.plan)) {
            void applyMailPlan(spanish, planned.plan, true);
            return;
          }
          mailKeepUnresolvedRef.current = false;
          setMailAction(planned.plan ? { spanish, stage: "ready", plan: planned.plan } : { spanish, stage: "error", error: planned.error ?? "" });
          return;
        }
      }
      // "connect my school email": one more inbox, even with one connected (see mail_accounts).
      if (isTextOnly && !options?.deckMode) {
        const adds = await invoke<boolean>("mail_adds_inbox", { prompt: draftText }).catch(() => false);
        if (adds) {
          const spanish = /[áéíóúñ¿¡]|\b(correos?|conecta|añade|mis?|trabajo|escuela)\b/i.test(draftText);
          keepAsked(draftText);
          setMailConnect({ text: draftText, spanish, adding: true });
          return;
        }
      }
      // Their email asked about with none connected: connect first, then the same question.
      if (isTextOnly && !options?.deckMode) {
        const [mailAsked, mailConnected, google] = await invoke<[boolean, string | null, GoogleMailOffer]>("mail_request", { prompt: draftText }).catch(() => [false, null, "none"] as [boolean, string | null, GoogleMailOffer]);
        if (mailAsked && !mailConnected) {
          const spanish = /[áéíóúñ¿¡]|\b(correos?|bandeja|busca|resume|tengo|mis?)\b/i.test(draftText);
          setMailConnect({ text: draftText, spanish, google });
          return;
        }
      }
      // A folder to tidy: the app plans it itself, and nothing moves until they say so.
      if (isTextOnly && !options?.deckMode) {
        const folder = await invoke<string | null>("tidy_request", { prompt: draftText }).catch(() => null);
        if (folder) {
          const spanish = /[áéíóúñ¿¡]|\b(ordena|ordename|organiza|limpia|descargas|escritorio|carpeta|capturas|fotos|imagenes|mis?)\b/i.test(draftText);
          tidyPromptRef.current = draftText;
          // Asked for what tidying does not do: said before the plan, never done quietly another way.
          // "bin that old installer" and "sort the photos by month" got the usual plan with no word
          // (devil set, m32, 22 Nov).
          const asked = draftText.toLowerCase();
          const notes: string[] = [];
          if (/\bdelete\b|\bbin\b|trash|papelera|borra|elimina|esborra|paperera|get rid/.test(asked)) {
            notes.push(spanish ? "Ordenar nunca borra nada: los instaladores viejos van a su propia carpeta para que los borres tú si quieres." : t("Tidying never deletes anything: old installers go to their own folder for you to delete if you want."));
          }
          // A pictures or screenshots folder is sorted by month already.
          const byMonth = /[\\/](screenshots|pictures|capturas de pantalla|captures de pantalla|imágenes|imagenes|imatges)$/i.test(folder);
          if (!byMonth && /by (month|date|year)|por (mes|fecha|año|ano)|per (mes|data|any)/.test(asked)) {
            notes.push(spanish ? "Ordeno por tipo (fotos, documentos, música…), todavía no por fecha." : t("I sort by kind (photos, documents, music…), not by date yet."));
          }
          if (notes.length > 0) {
            answerHere(draftText, notes.join(" "));
          }
          setTidy({ folder, spanish, stage: "planning" });
          invoke<NonNullable<typeof tidy>["plan"]>("tidy_plan", { folder, prompt: draftText })
            .then((plan) => setTidy({ folder, spanish, stage: "ready", plan }))
            .catch((e) => setTidy({ folder, spanish, stage: "error", error: String(e) }));
          return;
        }
      }
      let deckMode = options?.deckMode;
      if (isTextOnly && !deckMode) {
        const ask = await invoke<string | null>("deck_needs_choice", { prompt: draftText }).catch(() => null);
        // Slides asked for plainly are built at once; only a guess is asked about.
        if (ask === "build") {
          deckMode = "build";
        } else if (ask) {
          setDeckChoice({ text: draftText, spanish: ask === "es" });
          return;
        }
      }
      // Queue the pictures for keeping before the composer is cleared — after
      // this the object URLs belong to the message, not the composer.
      for (const f of filesToSend) {
        if (f.isImage && f.previewUrl) {
          pendingSentImagesRef.current.push({ name: f.name, url: f.previewUrl });
        }
      }
      clearAttachedFiles();
      setIsPreparingSend(false);
      handedOffToStreaming = true;
      await startStreamingRequest({
        prompt: fullPrompt,
        historyPrompt,
        allowSlowWebpage: options?.allowSlowWebpage,
        deckMode,
        // A plain-text bubble was already added above; only let
        // startStreamingRequest add the bubble when files are attached.
        userText: isTextOnly ? undefined : userText,
        attachedFileNames:
          filesToSend.length > 0 ? filesToSend.map((f) => f.name) : undefined,
        attachedFilePreviews:
          filesToSend.length > 0
            ? filesToSend.map((f) => ({
                name: f.name,
                text: sanitizePromptText(f.content).trim(),
                // Hand the object URLs to the message so the sent attachment stays
                // viewable; the composer no longer revokes them on send.
                imageUrl: f.isImage ? f.previewUrl : undefined,
                docUrl: f.docUrl,
              }))
            : undefined,
        attachedFileNotes: (() => {
          const notes = filesToSend
            .map((f) => f.readTruncatedNote)
            .filter((n): n is string => !!n);
          return notes.length > 0 ? notes : undefined;
        })(),
      });
    } finally {
      if (!handedOffToStreaming) {
        setIsPreparingSend(false);
        setAssistantActivity(null);
      }
    }
  }

  async function confirmMailAction(always = false) {
    if (!mailAction?.plan || mailAction.stage !== "ready") return;
    const { spanish, plan } = mailAction;
    if (always) setMailAlwaysAllowed(plan, true);
    await applyMailPlan(spanish, plan, false);
  }

  function mailPlanText(spanish: boolean, plan: MailPlan): string {
    const what =
      plan.action.kind === "move"
        ? spanish ? `Mover a «${plan.action.folder}»` : `Move to "${plan.action.folder}"`
        : plan.action.kind === "unsubscribe"
          ? spanish ? "Darte de baja de" : "Unsubscribe from"
          : spanish ? "Archivar" : "Archive";
    const lines = plan.items.map((item) => `- ${item.from} · ${item.subject}`);
    return [`${what} (${plan.items.length}):`, ...lines].join("\n");
  }

  async function applyMailPlan(spanish: boolean, plan: MailPlan, auto: boolean) {
    // The plan stays in the chat as it was confirmed (Hector, 23 Nov: nothing shown disappears).
    keepInChat(mailPlanText(spanish, plan));
    setMailAction({ spanish, plan, stage: "working", auto });
    try {
      const done = await invoke<number>("mail_action_apply", { plan });
      keepInChat(spanish ? `Hecho: ${done} de ${plan.items.length}.${plan.action.kind === "unsubscribe" ? "" : " Se puede deshacer."}` : `Done: ${done} of ${plan.items.length}.${plan.action.kind === "unsubscribe" ? "" : " It can be undone."}`);
      setMailAction({ spanish, plan, stage: "done", done, auto });
    } catch (e) {
      setMailAction({ spanish, plan, stage: "error", error: String(e) });
    }
  }

  async function undoMailAction() {
    if (!mailAction?.plan || mailAction.stage !== "done") return;
    const { spanish, plan } = mailAction;
    try {
      const done = await invoke<number>("mail_action_undo", { plan });
      keepInChat(spanish ? `Deshecho: ${done} correos han vuelto a la bandeja de entrada.` : `Undone: ${done} emails are back in the inbox.`);
      setMailAction({ spanish, plan, stage: "undone", done });
    } catch (e) {
      setMailAction({ spanish, plan, stage: "error", error: String(e) });
    }
  }

  // "Continue with Google": the browser opens Google's own screen; once the person allows it,
  // the question they asked is asked again, now with their mail.
  async function connectMailWithGoogle() {
    const pending = mailConnect;
    if (!pending) return;
    setMailConnect({ ...pending, googleWaiting: true, error: undefined });
    try {
      await invoke("begin_google_workspace_oauth_connect");
      const started = Date.now();
      while (Date.now() - started < 5 * 60e3) {
        await new Promise((r) => setTimeout(r, 1000));
        const status = await invoke<{ stage: string; error?: string | null }>("get_google_workspace_oauth_status");
        if (status.stage === "completed") {
          setMailConnect(null);
          setMessages((prev) =>
            prev.length > 0 && prev[prev.length - 1].role === "user" && prev[prev.length - 1].content === pending.text ? prev.slice(0, -1) : prev
          );
          void sendMessage(pending.text, { webpageAnswered: true });
          return;
        }
        if (status.stage === "error") throw new Error(status.error || "Google sign-in failed");
      }
      throw new Error(pending.spanish ? "Google no respondió a tiempo. Inténtalo de nuevo." : t("Google did not answer in time. Try again."));
    } catch (e) {
      setMailConnect({ ...pending, googleWaiting: false, error: String(e instanceof Error ? e.message : e) });
    }
  }

  async function connectMail(email: string, password: string, label = "") {
    const pending = mailConnect;
    if (!pending) return;
    setMailConnect({ ...pending, busy: true, error: undefined });
    try {
      await invoke<string>("mail_connect", { email, appPassword: password, label: label || null });
      setMailConnect(null);
      // One more inbox: said so, not asked again.
      if (pending.adding) {
        setMessages((prev) => [
          ...prev,
          {
            role: "assistant",
            content: pending.spanish
              ? "Hecho: ese correo está conectado. Pídelo por su nombre, por ejemplo «mira mi correo de la escuela»."
              : t("Done: that inbox is connected. Ask for it by its name, for example \"check my school email\"."),
          },
        ] as typeof prev);
        return;
      }
      setMessages((prev) =>
        prev.length > 0 && prev[prev.length - 1].role === "user" && prev[prev.length - 1].content === pending.text ? prev.slice(0, -1) : prev
      );
      void sendMessage(pending.text, { webpageAnswered: true });
    } catch (e) {
      setMailConnect({ ...pending, busy: false, error: String(e) });
    }
  }

  // Every stage of an agent card stays in the chat as its own message, saved with the conversation
  // (Hector, 23 Nov: "nothing shown may ever disappear"; the tidy plan was replaced by "Done").
  function keepInChat(content: string) {
    const text = content.trim();
    if (!text) return;
    setMessages((prev) => [...prev, { role: "assistant", content: text }] as typeof prev);
    if (conversationId) void invoke("save_card_note", { conversationId, content: text }).catch(() => null);
  }

  /// A message the app answers itself, without the engine: it is on screen from the moment it was sent, and this keeps
  /// it in the chat. Added to the screen again it showed twice, and every card after it sat one place off.
  function keepAsked(asked: string) {
    if (conversationId) void invoke("save_card_note", { conversationId, content: asked, byUser: true }).catch(() => null);
  }

  function answerHere(asked: string, answer: string) {
    keepAsked(asked);
    keepInChat(answer);
  }

  function tidyPlanText(t: NonNullable<typeof tidy>): string {
    const es = t.spanish;
    const name = t.folder.split(/[\\/]/).filter(Boolean).pop() ?? t.folder;
    const moves = t.plan?.moves ?? [];
    const where = (m: { from: string; to: string }) => {
      const to = m.to.replace(/\\/g, "/");
      const base = t.folder.replace(/\\/g, "/").replace(/\/$/, "");
      const dir = to.slice(0, to.lastIndexOf("/"));
      return dir.startsWith(base) ? dir.slice(base.length + 1) || name : dir;
    };
    const lines = moves.map((m) => `- ${m.from.replace(/\\/g, "/").split("/").pop()} → ${where(m)}`);
    const head = es ? `Plan para ordenar ${name} (${moves.length} archivos):` : `Plan to tidy ${name} (${moves.length} files):`;
    return [head, ...lines].join("\n");
  }

  async function applyTidy() {
    if (!tidy || tidy.stage !== "ready") return;
    const { folder, spanish, plan } = tidy;
    keepInChat(tidyPlanText(tidy));
    setTidy({ folder, spanish, plan, stage: "working" });
    try {
      const [moved, left] = await invoke<[number, [string, string][]]>("tidy_apply", { folder, prompt: tidyPromptRef.current });
      const kept = left.length > 0 ? (spanish ? ` Se quedan donde estaban: ${left.map(([n, why]) => `${n} (${why})`).join(", ")}.` : ` Left where they were: ${left.map(([n, why]) => `${n} (${why})`).join(", ")}.`) : "";
      keepInChat((spanish ? `Hecho: ${moved} archivos movidos. Nada se ha borrado y se puede deshacer.` : `Done: ${moved} files moved. Nothing was deleted, and it can be undone.`) + kept);
      setTidy({ folder, spanish, plan, stage: "done", moved, left });
    } catch (e) {
      setTidy({ folder, spanish, plan, stage: "error", error: String(e) });
    }
  }

  async function undoTidy() {
    if (!tidy || !(tidy.stage === "done" || (tidy.stage === "ready" && (tidy.plan?.moves.length ?? 0) === 0))) return;
    const { folder, spanish, plan } = tidy;
    setTidy({ folder, spanish, plan, stage: "working" });
    try {
      const [moved, left] = await invoke<[number, [string, string][]]>("tidy_undo", { folder });
      keepInChat(
        moved === 0
          ? spanish ? "No había nada que deshacer: no se ha movido ningún archivo." : "There was nothing to undo: no file had been moved."
          : spanish ? `Deshecho: ${moved} archivos han vuelto a su sitio.` : `Undone: ${moved} files are back where they were.`,
      );
      setTidy({ folder, spanish, plan, stage: "undone", moved, left });
    } catch (e) {
      setTidy({ folder, spanish, plan, stage: "error", error: String(e) });
    }
  }

  // A WhatsApp rewrite: the quoted message in the reply, else the reply's own words.
  useEffect(() => {
    if (!waDraft || waDraft.stage !== "waiting" || streaming) return;
    if (waDraft.since !== undefined && messages.length < waDraft.since + 2) return;
    const last = messages[messages.length - 1];
    if (!last || last.role !== "assistant") return;
    const quoted = last.content.match(/[“"«]([^”"»]{2,600})[”"»]/);
    const text = (quoted ? quoted[1] : withoutAppNotes(replyTextFrom(last.content))).trim();
    setWaDraft({ ...waDraft, text: text || waDraft.text, stage: "ready" });
  }, [waDraft, streaming, messages]);

  // The reply's words, once the engine has written them: a document card's text, else the answer.
  useEffect(() => {
    if (!mailDraft || mailDraft.stage !== "waiting" || streaming) return;
    if (mailDraft.since !== undefined && messages.length < mailDraft.since + 2) return;
    const last = messages[messages.length - 1];
    if (!last || last.role !== "assistant") return;
    // A new email and a rewrite are asked for with a "Subject:" line. An answer without one is no email: "which neighbour
    // do you mean?" went on the card, ready to send. It stays in the chat, and a card already there keeps its text.
    const rewrite = mailDraft.was !== undefined;
    const answers = !!(mailDraft.inReplyTo || mailDraft.forward);
    const known = draftSubjectFrom(last.content);
    const shaped = !known && (rewrite || !answers) ? last.content.match(SUBJECT_SHAPE) : null;
    const written = known || (shaped?.[1].trim() ?? "");
    if (!written && (rewrite || (!mailDraft.subject && !answers))) {
      setMailDraft(rewrite ? { ...mailDraft, body: mailDraft.was ?? "", was: undefined, since: undefined, stage: "ready" } : null);
      return;
    }
    // "Make it room D" changes the subject too, unless the email answers or forwards another.
    const subject = answers ? mailDraft.subject || written : written || mailDraft.subject;
    const note = withoutToLine(withoutRecipientSignature(withoutAppNotes(replyTextFrom(shaped ? shaped[2] : last.content)), mailDraft.to), mailDraft.to);
    const body = mailDraft.forward ? `${note.trim()}\n\n${mailDraft.forward}` : note;
    const ready = () => setMailDraft({ ...mailDraft, subject, body, was: undefined, stage: "ready" });
    if (answers) {
      ready();
      return;
    }
    // Two emails on one card would leave together with one press: they stay in the chat, and a card already there keeps its text.
    let stale = false;
    const message = rewrite ? "" : [...messages].reverse().find((m) => m.role === "user")?.content ?? "";
    void invoke<boolean>("more_than_one_email", { answer: last.content, body, to: mailDraft.to, message }).catch(() => true).then((two) => {
      if (stale) return;
      if (!two) {
        ready();
        return;
      }
      setMailDraft(rewrite ? { ...mailDraft, body: mailDraft.was ?? "", was: undefined, since: undefined, stage: "ready" } : null);
      keepInChat(t("This looks like more than one email. Ask for one at a time to send them from here."));
    });
    return () => {
      stale = true;
    };
  }, [mailDraft, streaming, messages]);

  useEffect(() => {
    if (!mailDraft || streaming || !conversationId || mailDraft.stage !== "ready") return;
    if (mailDraft.cardId === undefined) {
      const draft = mailDraft;
      keepCard({ kind: "mail", to: draft.to, subject: draft.subject, body: draft.body, status: "draft" }, messages.length, (id) =>
        setMailDraft((d) => (d && d.cardId === undefined && d.to === draft.to ? { ...d, cardId: id } : d)),
      );
    } else {
      const kept = savedCards.find((c) => c.id === mailDraft.cardId);
      if (kept && (kept.body !== mailDraft.body || kept.subject !== mailDraft.subject || kept.to !== mailDraft.to)) {
        // A rewrite is a new card under the answer that made it, not a change to the one above
        // (Hector, 25 Nov); the earlier one stays where it was, marked as replaced.
        if (kept.position < messages.length) {
          const draft = mailDraft;
          updateCard(kept.id, { status: "replaced" });
          keepCard({ kind: "mail", to: draft.to, subject: draft.subject, body: draft.body, status: "draft" }, messages.length, (id) =>
            setMailDraft((d) => (d && d.body === draft.body ? { ...d, cardId: id } : d)),
          );
        } else {
          updateCard(mailDraft.cardId, { body: mailDraft.body, subject: mailDraft.subject, to: mailDraft.to });
        }
      }
    }
  }, [mailDraft, streaming, conversationId]);
  useEffect(() => {
    if (!waDraft || streaming || !conversationId || waDraft.stage !== "ready") return;
    const to = waDraft.phone ? `+${waDraft.phone}` : waDraft.to;
    if (waDraft.cardId === undefined) {
      const draft = waDraft;
      keepCard({ kind: "whatsapp", to, body: draft.text, status: "draft" }, messages.length, (id) =>
        setWaDraft((d) => (d && d.cardId === undefined && d.text === draft.text ? { ...d, cardId: id } : d)),
      );
    } else {
      const kept = savedCards.find((c) => c.id === waDraft.cardId);
      if (kept && (kept.body !== waDraft.text || kept.to !== to)) {
        if (kept.position < messages.length) {
          const draft = waDraft;
          updateCard(kept.id, { status: "replaced" });
          keepCard({ kind: "whatsapp", to, body: draft.text, status: "draft" }, messages.length, (id) =>
            setWaDraft((d) => (d && d.text === draft.text ? { ...d, cardId: id } : d)),
          );
        } else {
          updateCard(waDraft.cardId, { body: waDraft.text, to });
        }
      }
    }
  }, [waDraft, streaming, conversationId]);
  function dismissMailDraft() {
    if (!mailDraft) return;
    if (mailDraft.cardId !== undefined) updateCard(mailDraft.cardId, { status: "not_sent", body: mailDraft.body });
    else keepInChat(`${t("Not sent. The draft to {to} was:", { to: mailDraft.to })}\n\n${mailDraft.body}`);
    setMailDraft({ ...mailDraft, stage: "dismissed" });
  }
  function dismissWaDraft() {
    if (!waDraft) return;
    if (waDraft.cardId !== undefined) updateCard(waDraft.cardId, { status: "not_sent", body: waDraft.text });
    else keepInChat(`${t("Not sent. The WhatsApp was:")}\n\n«${waDraft.text}»`);
    setWaDraft({ ...waDraft, stage: "dismissed" });
  }
  function cardView(card: SavedCard) {
    if (card.kind === "mail" && mailDraft && mailDraft.cardId === card.id && mailDraft.stage !== "waiting" && mailDraft.stage !== "dismissed" && mailDraft.stage !== "sent" && !streaming) {
      return (
        <div key={`card-${card.id}`} className="animate-fade-up flex justify-start">
          <MailSendCard draft={mailDraft} cards={savedCards} onSend={(body, subject) => void sendMailDraft(body, subject)} onDismiss={dismissMailDraft} />
        </div>
      );
    }
    if (card.kind === "whatsapp" && waDraft && waDraft.cardId === card.id && (waDraft.stage === "ready" || waDraft.stage === "sending") && !streaming) {
      return (
        <div key={`card-${card.id}`} className="animate-fade-up flex justify-start">
          <WhatsAppSendCard key={waDraft.text} draft={waDraft} onSend={(text) => void sendWhatsApp(text)} onDismiss={dismissWaDraft} />
        </div>
      );
    }
    return (
      <div key={`card-${card.id}`} className="flex justify-start">
        <SavedCardView card={card} />
      </div>
    );
  }

  async function sendMailDraft(body: string, subject: string) {
    if (!mailDraft) return;
    const draft = { ...mailDraft, body, subject };
    setMailDraft({ ...draft, stage: "sending", error: undefined });
    // A new email can go to several addresses ("ana@x.com, luis@y.es").
    const to = draft.to.split(",").map((address) => address.trim()).filter(Boolean);
    try {
      await invoke("mail_send", { to, subject, body, inReplyTo: draft.inReplyTo || null });
      if (draft.cardId !== undefined) updateCard(draft.cardId, { status: "sent", body, subject });
      else keepInChat(`${t("Sent to {to}.", { to: draft.to })}\n\n${t("Subject")}: ${subject}\n\n${body}`);
      setMailDraft({ ...draft, stage: "sent" });
    } catch (e) {
      setMailDraft({ ...draft, stage: "error", error: String(e) });
    }
  }

  async function sendWhatsApp(text: string) {
    if (!waDraft) return;
    const draft = { ...waDraft, text };
    setWaDraft({ ...draft, stage: "sending", note: undefined });
    const who = draft.phone ? `+${draft.phone}` : draft.to;
    let note: string;
    let went = false;
    try {
      const result = await invoke<string>("whatsapp_send", { phone: draft.phone, text });
      went = result === "sent";
      note =
        result === "sent"
          ? t("Sent on WhatsApp to {who}.", { who })
          : result === "not_in_front"
            ? t("WhatsApp didn't come to the front, so I didn't type anything and nothing was sent. Open WhatsApp and press Send again.")
            : result === "interrupted"
              ? t("WhatsApp stopped being the window in front while I was writing, so I didn't press Enter. Nothing was sent; check the chat box.")
              : t("WhatsApp is open with the message ready: pick the chat if needed and press Enter to send it.");
    } catch (e) {
      note = String(e);
    }
    if (draft.cardId !== undefined) updateCard(draft.cardId, { status: went ? "sent" : "draft", body: text, note });
    setWaDraft({ ...draft, stage: "done", note });
    // What happened stays in the chat, saved (Hector, 23 Nov: nothing shown may disappear).
    keepInChat(`${note}\n\n«${text}»`);
  }

  // Their answer to "build the slides, or answer in chat?".
  function answerDeckChoice(build: boolean) {
    const pending = deckChoice;
    if (!pending) return;
    setDeckChoice(null);
    // sendMessage puts the message on screen again, so drop the waiting copy.
    setMessages((prev) =>
      prev.length > 0 &&
      prev[prev.length - 1].role === "user" &&
      prev[prev.length - 1].content === pending.text
        ? prev.slice(0, -1)
        : prev
    );
    void sendMessage(pending.text, { deckMode: build ? "build" : "chat", webpageAnswered: true });
  }

  // Their answer to the warning: wait for the page, or take a text answer.
  function answerWebpageConfirm(build: boolean) {
    const pending = webpageConfirm;
    if (!pending) return;
    setWebpageConfirm(null);
    // sendMessage puts the message on screen again, so drop the waiting copy.
    setMessages((prev) =>
      prev.length > 0 &&
      prev[prev.length - 1].role === "user" &&
      prev[prev.length - 1].content === pending.text
        ? prev.slice(0, -1)
        : prev
    );
    void sendMessage(pending.text, {
      allowSlowWebpage: build,
      webpageAnswered: true,
    });
  }

  // A manually launched Workbench task is simply prefilled for review. Scheduled
  // automations use the same normal send path, but submit once after the fresh
  // MainArea is mounted. Keeping this here means workspace runs get every existing
  // safety check, conversation record, connector gate, and streaming behavior.
  useEffect(() => {
    if (!initialDraft) return;
    onInitialDraftConsumed?.();
    if (!autoSubmitInitialDraft) return;

    // The flag is set inside the timer so React StrictMode's development-only
    // effect cleanup can cancel the first timer and let the second one run.
    const timer = window.setTimeout(() => {
      if (initialDraftSubmittedRef.current) return;
      initialDraftSubmittedRef.current = true;
      void sendMessage(initialDraft);
    }, 100);
    return () => window.clearTimeout(timer);
    // This is deliberately mount-only: App changes the MainArea key for every
    // prepared workspace run, giving each task exactly one fresh submission attempt.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  async function confirmPendingAgentAction() {
    if (!pendingAgentAction || pendingAgentActionBusy) return;

    setPendingAgentActionBusy(true);
    setPendingAgentActionError(null);
    try {
      const result = await invoke<AgentActionConfirmResult>("confirm_agent_action", {
        actionId: pendingAgentAction.action_id,
        conversationId: activeConvId.current,
      });
      setMessages((prev) => [...prev, { role: "assistant", content: result.message }]);
      setPendingAgentAction(null);
      onConversationUpdated();
    } catch (error) {
      setPendingAgentActionError(String(error));
    } finally {
      setPendingAgentActionBusy(false);
    }
  }

  async function cancelPendingAgentAction() {
    const action = pendingAgentAction;
    setPendingAgentAction(null);
    setPendingAgentActionError(null);
    setPendingAgentActionBusy(false);
    if (action) {
      await invoke("cancel_agent_action", { actionId: action.action_id }).catch(() => {});
    }
  }

  useEffect(() => {
    if (!googleOauthPolling) return;

    let cancelled = false;
    const interval = window.setInterval(() => {
      invoke<{
        active: boolean;
        stage: string;
        auth_url: string | null;
        redirect_uri: string | null;
        account_email: string | null;
        error: string | null;
        started_at: number | null;
      }>("get_google_workspace_oauth_status")
        .then((nextStatus) => {
          if (cancelled) return;

          if (nextStatus.stage === "completed") {
            setGoogleOauthPolling(false);
            setGoogleOauthAuthUrl(null);
            setGoogleConnectError(null);
            setGoogleConnectStatusText(
              nextStatus.account_email
                ? `Connected ${nextStatus.account_email}. Retrying your request now.`
                : "Connected Google account. Retrying your request now."
            );
            void refreshGoogleWorkspaceStatus().catch(() => {});

            const pendingRetry = googlePendingRetryRef.current;
            googlePendingRetryRef.current = null;
            if (pendingRetry) {
              setGoogleConnectPrompt(null);
              void startStreamingRequest({
                prompt: pendingRetry.prompt,
                historyPrompt: pendingRetry.historyPrompt,
                storeUserMessage: false,
              });
            }
            return;
          }

          if (nextStatus.stage === "error") {
            setGoogleOauthPolling(false);
            setGoogleOauthAuthUrl(nextStatus.auth_url);
            setGoogleConnectError(nextStatus.error || "Google sign-in failed.");
            setGoogleConnectStatusText(null);
            return;
          }

          if (nextStatus.stage === "pending") {
            setGoogleConnectStatusText(
              "Waiting for Google to finish sign-in. GreenCube will retry automatically when access is ready."
            );
          }
        })
        .catch((error) => {
          if (cancelled) return;
          setGoogleOauthPolling(false);
          setGoogleConnectError(String(error));
        });
    }, 1250);

    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [googleOauthPolling]);

  useEffect(() => {
    if (!githubDeviceFlowPolling) return;

    let cancelled = false;
    const interval = window.setInterval(() => {
      invoke<GitHubDeviceFlowStatusSnapshot>("get_github_device_flow_status")
        .then((nextStatus) => {
          if (cancelled) return;

          setGitHubDeviceFlowStatus(nextStatus);

          if (nextStatus.stage === "completed") {
            setGitHubDeviceFlowPolling(false);
            setGitHubConnectError(null);
            setGitHubConnectStatusText(
              nextStatus.account_login
                ? `Connected ${nextStatus.account_login}. Retrying your request now.`
                : "Connected GitHub account. Retrying your request now."
            );
            void refreshGitHubStatus().catch(() => {});

            const pendingRetry = githubPendingRetryRef.current;
            githubPendingRetryRef.current = null;
            if (pendingRetry) {
              setGitHubConnectPrompt(null);
              void startStreamingRequest({
                prompt: pendingRetry.prompt,
                historyPrompt: pendingRetry.historyPrompt,
                storeUserMessage: false,
              });
            }
            return;
          }

          if (nextStatus.stage === "error") {
            setGitHubDeviceFlowPolling(false);
            setGitHubConnectError(nextStatus.error || "GitHub sign-in failed.");
            setGitHubConnectStatusText(null);
            return;
          }

          setGitHubConnectStatusText(
            nextStatus.user_code
              ? `Finish GitHub sign-in in your browser. If GitHub asks for a code, enter ${nextStatus.user_code}. GreenCube will retry automatically once access is ready.`
              : "Waiting for GitHub to finish sign-in. GreenCube will retry automatically when access is ready."
          );
        })
        .catch((error) => {
          if (cancelled) return;
          setGitHubDeviceFlowPolling(false);
          setGitHubConnectError(String(error));
        });
    }, 1500);

    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [githubDeviceFlowPolling]);

  useEffect(() => {
    if (!notionOauthPolling) return;

    let cancelled = false;
    const interval = window.setInterval(() => {
      invoke<NotionOAuthFlowStatusSnapshot>("get_notion_oauth_status")
        .then((nextStatus) => {
          if (cancelled) return;

          setNotionOauthStatus(nextStatus);

          if (nextStatus.stage === "completed") {
            setNotionOauthPolling(false);
            setNotionConnectError(null);
            setNotionConnectStatusText(
              nextStatus.workspace_name
                ? `Connected ${nextStatus.workspace_name}. Retrying your request now.`
                : nextStatus.account_name
                  ? `Connected Notion for ${nextStatus.account_name}. Retrying your request now.`
                  : "Connected Notion workspace. Retrying your request now."
            );
            void refreshNotionStatus().catch(() => {});

            const pendingRetry = notionPendingRetryRef.current;
            notionPendingRetryRef.current = null;
            if (pendingRetry) {
              setNotionConnectPrompt(null);
              void startStreamingRequest({
                prompt: pendingRetry.prompt,
                historyPrompt: pendingRetry.historyPrompt,
                storeUserMessage: false,
              });
            }
            return;
          }

          if (nextStatus.stage === "error") {
            setNotionOauthPolling(false);
            setNotionConnectError(nextStatus.error || "Notion sign-in failed.");
            setNotionConnectStatusText(null);
            return;
          }

          setNotionConnectStatusText(
            "Waiting for Notion to finish sign-in. GreenCube will retry automatically when access is ready."
          );
        })
        .catch((error) => {
          if (cancelled) return;
          setNotionOauthPolling(false);
          setNotionConnectError(String(error));
        });
    }, 1250);

    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [notionOauthPolling]);

  useEffect(() => {
    if (!dropboxOauthPolling) return;

    let cancelled = false;
    const interval = window.setInterval(() => {
      invoke<DropboxOAuthFlowStatusSnapshot>("get_dropbox_oauth_status")
        .then((nextStatus) => {
          if (cancelled) return;

          setDropboxOauthStatus(nextStatus);

          if (nextStatus.stage === "completed") {
            setDropboxOauthPolling(false);
            setDropboxConnectError(null);
            setDropboxConnectStatusText(
              nextStatus.account_name
                ? `Connected ${nextStatus.account_name}. Retrying your request now.`
                : nextStatus.account_email
                  ? `Connected ${nextStatus.account_email}. Retrying your request now.`
                  : "Connected Dropbox account. Retrying your request now."
            );
            void refreshDropboxStatus().catch(() => {});

            const pendingRetry = dropboxPendingRetryRef.current;
            dropboxPendingRetryRef.current = null;
            if (pendingRetry) {
              setDropboxConnectPrompt(null);
              void startStreamingRequest({
                prompt: pendingRetry.prompt,
                historyPrompt: pendingRetry.historyPrompt,
                storeUserMessage: false,
              });
            }
            return;
          }

          if (nextStatus.stage === "error") {
            setDropboxOauthPolling(false);
            setDropboxConnectError(nextStatus.error || "Dropbox sign-in failed.");
            setDropboxConnectStatusText(null);
            return;
          }

          setDropboxConnectStatusText(
            "Waiting for Dropbox to finish sign-in. GreenCube will retry automatically when access is ready."
          );
        })
        .catch((error) => {
          if (cancelled) return;
          setDropboxOauthPolling(false);
          setDropboxConnectError(String(error));
        });
    }, 1250);

    return () => {
      cancelled = true;
      window.clearInterval(interval);
    };
  }, [dropboxOauthPolling]);

  // --- Chat view ---
  // Show the chat surface (not the home hero) whenever we're inside a
  // conversation — including the brief window between mount and load_conversation
  // resolving. Without this gate the home view flashes for one frame.
  const inConversation =
    messages.length > 0 ||
    streaming ||
    isPreparingSend ||
    (conversationId !== null && !messagesLoaded);

  if (inConversation) {
    return (
      <main
        className="relative flex-1 flex flex-row bg-cream overflow-hidden"
        onDragEnter={handleDragEnter}
        onDragOver={handleDragOver}
        onDragLeave={handleDragLeave}
        onDrop={handleDrop}
      >
        <DropOverlay visible={isDragActive} />
        {/* Hidden file input — shared across the whole chat view */}
        <input
          ref={fileInputRef}
          type="file"
          multiple
          accept="*"
          className="hidden"
          onChange={handleFilesSelected}
        />

        {/* Left column: top bar (Offline/Online toggle), chat scroll area, and composer.
            Keeping the toggle in its own flex row guarantees scrolled chat lines never pass
            underneath or collide with the "Offline" badge at any window width. */}
        <div className="relative flex min-w-0 flex-1 flex-col">
        <div className="flex shrink-0 items-center justify-end px-5 pt-3 pb-1">
          <div id="tour-online">
            <OnlineModeToggle
              enabled={onlineModeEnabled}
              available={onlineFeatureAvailable}
              busy={onlineModeBusy}
              onToggle={() => void toggleOnlineMode()}
            />
          </div>
        </div>
        <div
          ref={scrollContainerRef}
          onScroll={handleMessagesScroll}
          className="flex-1 overflow-y-auto no-scrollbar px-6 pt-3 pb-8"
        >
          <div className="mx-auto flex max-w-[660px] flex-col gap-5">
            {messages.map((msg, i) => (
              <Fragment key={i}>
              <div
                data-question={msg.role === "user" ? "" : undefined}
                className={`flex ${msg.role === "user" ? "justify-end" : "justify-start"}`}
              >
                {msg.role === "user" ? (
                  <div className="max-w-[75%] flex flex-col items-end gap-1">
                    {/* A picture shows as a picture. Clicking it opens the full
                        size along with whatever GreenCube read from it. */}
                    {msg.attachedFilePreviews?.some((p) => p.imageUrl) && (
                      <div className="flex flex-wrap gap-1 justify-end">
                        {msg.attachedFilePreviews
                          .filter((p) => p.imageUrl)
                          .map((p, j) => (
                            <button
                              key={j}
                              type="button"
                              title={t("Open this picture")}
                              onClick={() =>
                                setAttachmentPreview({
                                  name: p.name,
                                  text:
                                    p.text ||
                                    t("No description was saved for this picture."),
                                  imageUrl: p.imageUrl,
                                  docUrl: p.docUrl,
                                })
                              }
                              className="border-0 bg-transparent p-0 cursor-pointer"
                            >
                              <img
                                src={p.imageUrl}
                                alt={p.name}
                                className="max-h-[132px] max-w-[180px] rounded-lg border border-[var(--hairline)] object-cover"
                              />
                            </button>
                          ))}
                      </div>
                    )}
                    {/* Everything else stays a badge. Anything shown as a picture
                        above is left out, so it is not listed twice. */}
                    {msg.attachedFileNames && msg.attachedFileNames.length > 0 && (
                      <div className="flex flex-wrap gap-1 justify-end">
                        {msg.attachedFileNames
                          .filter(
                            (name) =>
                              !msg.attachedFilePreviews?.some(
                                (p) => p.name === name && p.imageUrl
                              )
                          )
                          .map((name, j) => (
                          <button
                            key={j}
                            type="button"
                            title={t("See what GreenCube read from this file")}
                            onClick={() => {
                              const preview = msg.attachedFilePreviews?.find(
                                (f) => f.name === name
                              );
                              setAttachmentPreview({
                                name,
                                text:
                                  preview?.text ||
                                  t("No preview is available for this attachment."),
                                imageUrl: preview?.imageUrl,
                                docUrl: preview?.docUrl,
                              });
                            }}
                            className="inline-flex items-center gap-1 bg-chip-warm text-ink text-[11px] px-2 py-0.5 rounded-full border-0 cursor-pointer hover:opacity-75 transition-opacity"
                          >
                            <svg width="9" height="9" viewBox="0 0 16 16" fill="none">
                              <path
                                d="M4 2h6l4 4v8a2 2 0 01-2 2H4a2 2 0 01-2-2V4a2 2 0 012-2z"
                                stroke="currentColor"
                                strokeWidth="1.5"
                                fill="none"
                              />
                              <path d="M10 2v4h4" stroke="currentColor" strokeWidth="1.5" />
                            </svg>
                            {name}
                          </button>
                        ))}
                      </div>
                    )}
                    {msg.attachedFileNotes && msg.attachedFileNotes.length > 0 && (
                      <div className="flex flex-col items-end gap-0.5">
                        {msg.attachedFileNotes.map((note, j) => (
                          <div key={j} className="text-[11px] text-ink-faint text-right">
                            {note}
                          </div>
                        ))}
                      </div>
                    )}
                    <UserBubble
                      content={msg.content}
                      onEdit={
                        streaming || isPreparingSend || agentRunning || !conversationId
                          ? undefined
                          : (text) => void editMessage(i, text)
                      }
                    />
                  </div>
                ) : (
                  <div className="flex w-full flex-col gap-2">
                    {msg.content.startsWith("Error: ") ? (
                      // A failed answer (stored as "Error: <raw>" so it survives a
                      // reload): said plainly, with a way out; the raw text under
                      // Details. Try again re-asks the message above it.
                      <ChatProblem
                        raw={msg.content.slice("Error: ".length)}
                        onRetry={
                          i > 0 && messages[i - 1]?.role === "user" && conversationId && !streaming && !isPreparingSend
                            ? () => void editMessage(i - 1, messages[i - 1].content)
                            : undefined
                        }
                        onEngines={() => onOpenSetup?.("models")}
                        onNewChat={onNewChat}
                      />
                    ) : (
                      <AssistantBubble
                        content={withoutCardText(msg.content, savedCards, i, messages.slice(0, i).filter((m) => m.role === "user").slice(-4).map((m) => m.content).join(" "))}
                        artifactKey={String(i)}
                        openArtifactKey={openArtifact?.key ?? null}
                        onOpenArtifact={(key, artifact) => setOpenArtifact({ key, artifact })}
                      />
                    )}
                    {msg.found && <FoundFiles paths={msg.found} />}
                    {msg.work && msg.work.ms >= 10_000 && <WorkLine work={msg.work} />}
                    {/* Stated by the app, not by the model — see
                        asksToBeRemembered. It used to say GreenCube could not
                        save this on its own, while the backend had already
                        saved it (2026-09-17). This wording is true either way:
                        what was saved is in Memory, and anything missed can be
                        added there. */}
                    {i > 0 &&
                      messages[i - 1]?.role === "user" &&
                      asksToBeRemembered(messages[i - 1]?.content ?? "") && (
                        <div className="flex flex-wrap items-center gap-2 rounded-xl border border-[var(--border)] bg-[var(--surface-card)] px-3 py-2 text-[12px] text-ink-soft">
                          <span>
                            {t("Things you ask GreenCube to remember are kept in Memory, where you can check or change them.")}
                          </span>
                          <button
                            type="button"
                            onClick={() => window.dispatchEvent(new Event("gc-open-memory"))}
                            className="cursor-pointer rounded-lg border border-[var(--border)] bg-transparent px-2.5 py-1 text-[12px] text-ink transition-colors hover:border-[var(--border-strong)]"
                          >
                            {t("Open Memory")}
                          </button>
                        </div>
                      )}
                  </div>
                )}
              </div>
              {savedCards.filter((c) => c.position === i + 1).map(cardView)}
              </Fragment>
            ))}
            {savedCards.filter((c) => c.position > messages.length).map(cardView)}

            {/* "Build the slides, or answer here?" — GreenCube's turn in the
                conversation, where its answer will appear, not a box above
                the composer (Hector, 2026-10-07). */}
            {deckChoice && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <div className="w-full max-w-[520px]">
                  <div className="text-[14.5px] leading-6 text-ink">{deckChoice.spanish ? "¿Cómo lo quieres?" : t("How do you want it?")}</div>
                  <div className="mt-3 grid grid-cols-2 gap-3">
                    {(deckChoice.spanish
                      ? [
                          { build: true, pastel: "jasmine", Icon: Presentation, title: "Haz las diapositivas", detail: "Una presentación para enseñar y guardar como PowerPoint" },
                          { build: false, pastel: "wisteria", Icon: MessageSquareText, title: "Escríbelo aquí", detail: "Una respuesta en el chat" },
                        ]
                      : [
                          { build: true, pastel: "jasmine", Icon: Presentation, title: t("Build the slides"), detail: t("A deck to present and save as PowerPoint") },
                          { build: false, pastel: "wisteria", Icon: MessageSquareText, title: t("Write it here"), detail: t("An answer in the chat") },
                        ]
                    ).map(({ build, pastel, Icon, title, detail }) => (
                      <button
                        key={title}
                        type="button"
                        onClick={() => answerDeckChoice(build)}
                        style={{ "--tint": `var(--m-${pastel})`, "--tint-deep": `var(--m-${pastel}-deep)` } as CSSProperties}
                        className="gc-artifact-card group flex flex-col items-start gap-2 rounded-xl border border-[var(--border-strong)] px-4 py-3 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--tint-deep)] hover:shadow-[0_8px_22px_-10px_rgba(0,0,0,0.25)]"
                      >
                        <span className="gc-artifact-icon flex h-8 w-8 items-center justify-center rounded-lg transition-transform duration-base ease-spring group-hover:scale-110 group-hover:-rotate-6">
                          <Icon size={16} strokeWidth={1.9} />
                        </span>
                        <span className="mt-0.5 text-[13.5px] font-semibold text-ink">{title}</span>
                        <span className="text-[11.5px] leading-4 text-ink-soft">{detail}</span>
                      </button>
                    ))}
                  </div>
                </div>
              </div>
            )}

            {mailDraft && mailDraft.cardId === undefined && mailDraft.stage !== "waiting" && mailDraft.stage !== "dismissed" && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <MailSendCard draft={mailDraft} cards={savedCards} onSend={(body, subject) => void sendMailDraft(body, subject)} onDismiss={dismissMailDraft} />
              </div>
            )}

            {waDraft && waDraft.cardId === undefined && (waDraft.stage === "ready" || waDraft.stage === "sending") && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <WhatsAppSendCard key={waDraft.text} draft={waDraft} onSend={(text) => void sendWhatsApp(text)} onDismiss={dismissWaDraft} />
              </div>
            )}

            {!streaming && (() => {
              const last = messages[messages.length - 1];
              const labels = last && last.role === "assistant" ? whichInboxLabels(last.content) : null;
              if (!labels) return null;
              return (
                <div className="animate-fade-up flex flex-wrap justify-start gap-2">
                  {labels.map((label) => (
                    <button
                      key={label}
                      type="button"
                      onClick={() => void sendMessage(label)}
                      className="rounded-full border border-[var(--border-strong)] px-3 py-1 text-[13px] font-medium text-ink transition-colors hover:border-[var(--m-sage-deep)]"
                    >
                      {label}
                    </button>
                  ))}
                </div>
              );
            })()}

            {mailConnect && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <MailConnectCard
                  spanish={mailConnect.spanish}
                  busy={!!mailConnect.busy}
                  error={mailConnect.error}
                  googleAvailable={mailGoogleAvailable && mailConnect.google !== "none"}
                  googleSendsOnly={mailConnect.google === "send"}
                  googleWaiting={!!mailConnect.googleWaiting}
                  onGoogle={() => void connectMailWithGoogle()}
                  onConnect={(email, password, label) => void connectMail(email, password, label)}
                  onNotNow={() => setMailConnect(null)}
                />
              </div>
            )}

            {mailAction && mailAction.stage !== "dismissed" && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <MailActionCard
                  state={mailAction as { spanish: boolean; stage: "ready" | "working" | "done" | "undone" | "error"; plan?: MailPlan; done?: number; error?: string }}
                  onConfirm={() => void confirmMailAction()}
                  onAlways={() => void confirmMailAction(true)}
                  onAskAgain={() => {
                    if (mailAction.plan) setMailAlwaysAllowed(mailAction.plan, false);
                    setMailAction({ ...mailAction, auto: false });
                  }}
                  onNotNow={() => setMailAction({ ...mailAction, stage: "dismissed" })}
                  onUndo={() => void undoMailAction()}
                />
              </div>
            )}

            {tidy && tidy.stage !== "dismissed" && !streaming && (
              <div className="animate-fade-up flex justify-start">
                <TidyCard
                  tidy={tidy}
                  onTidy={() => void applyTidy()}
                  onNotNow={() => setTidy({ ...tidy, stage: "dismissed" })}
                  onUndo={() => void undoTidy()}
                />
              </div>
            )}

            {madeOnPcSeconds !== null && !streaming && !isPreparingSend && <MadeOnThisPc seconds={madeOnPcSeconds} />}

            {isPreparingSend && !streaming && !agentRunning && (
              <div className="flex justify-start">
                <AssistantActivityStrip activity={assistantActivity} waking={engineWaking} />
              </div>
            )}

            {streaming && (
              <div className="flex justify-start">
                <div className="w-full">
                  {!streamingContent.trim() ? (
                    <AssistantActivityStrip activity={assistantActivity} waking={engineWaking} />
                  ) : (
                    <StreamingBubble
                      raw={streamingContent}
                      artifactKey={String(messages.length)}
                      openArtifactKey={openArtifact?.key ?? null}
                      onOpenArtifact={(key, artifact) => setOpenArtifact({ key, artifact })}
                    />
                  )}
                </div>
              </div>
            )}

            {/* Came back to a chat the backend is still generating for. The answer
                is on its way and will be written to the DB, so say so rather than
                showing a silent, dead-looking snapshot. */}
            {remoteGenerating && !streaming && (
              <div className="flex justify-start">
                {remoteText.trim() ? (
                  <div className="w-full">
                    <StreamingBubble
                      raw={remoteText}
                      artifactKey={String(messages.length)}
                      openArtifactKey={openArtifact?.key ?? null}
                      onOpenArtifact={(key, artifact) => setOpenArtifact({ key, artifact })}
                    />
                  </div>
                ) : (
                  <div className="mb-2 flex max-w-[700px] items-center">
                    <TurtleWorking scene="write" label={t("Still writing your answer…")} />
                  </div>
                )}
              </div>
            )}

            {agentRunning && (
              <div className="flex justify-start">
                <AgentActivityRow
                  steps={agentSteps}
                  onStop={() => {
                    void invoke("stop_computer_use_uia").catch(() => {});
                  }}
                />
              </div>
            )}

            {studyProgress && (
              <div className="flex justify-start">
                <div className="flex items-center text-[13.5px]">
                  <span className="gc-shimmer font-medium">
                    {studyProgress.stage === "reducing"
                      ? t("Putting it together…") // flashcards and answers pass here too, not only guides
                      : studyProgress.total > 0
                        ? t("Reading your documents — section {current} of {total}", {
                            current: studyProgress.current + 1,
                            total: studyProgress.total,
                          })
                        : t("Reading your documents…")}
                  </span>
                </div>
              </div>
            )}

            <div ref={messagesEndRef} />
            {questionRoom > 0 && <div aria-hidden="true" style={{ height: questionRoom }} />}
          </div>
        </div>



        <div className="relative px-6 pt-2 pb-4">
          {/* Above the composer, whatever its height: it sat inside a tall composer (Hector, 11-11). */}
          {showScrollToBottom && (
            <button
              type="button"
              onClick={() => scrollToBottom()}
              aria-label={t("Scroll to latest")}
              title={t("Scroll to latest")}
              // Exact pixels: this app's spacing scale is its own ("9" is var(--space-9), far
              // bigger than 36 px), and h-9/w-9 drew a huge disc over the text (Hector, 11-11).
              style={{ width: 32, height: 32, top: -40 }}
              className="absolute left-1/2 z-20 flex -translate-x-1/2 items-center justify-center rounded-full border border-[var(--hairline)] bg-[var(--surface-card)] text-ink-soft shadow-[0_1px_6px_rgba(0,0,0,0.12)] transition-colors duration-fast hover:text-ink"
            >
              <svg width="14" height="14" viewBox="0 0 24 24" fill="none">
                <path d="M6 10l6 6 6-6" stroke="currentColor" strokeWidth="2.2" strokeLinecap="round" strokeLinejoin="round" />
              </svg>
            </button>
          )}
          <div className="mx-auto flex max-w-[660px] flex-col gap-2">
            <FileChips files={attachedFiles} onRemove={removeAttachedFile} onPreview={previewAttachedFile} />
            {!largeFileWarnDismissed && (
              <LargeFileWarning
                files={attachedFiles}
                onDismiss={dismissLargeFileWarn}
                onDismissPermanently={dismissLargeFileWarnPermanently}
              />
            )}
            <ContextWarning
              files={attachedFiles}
              message={inputValue}
              contextSize={contextSize}
            />
            <LongChatWarning
              messages={messages}
              contextSize={contextSize}
              contextStatus={contextStatus}
              onNewChat={onNewChat}
            />
            {compactNotice && (
              <div className="mx-auto text-center text-[11px] text-ink-soft bg-[var(--surface-sunken)] border border-[var(--hairline)] rounded-full px-3.5 py-1">
                {compactNotice}
              </div>
            )}
            {attachmentStatus && (
              <div className="text-[11px] rounded-full px-4 py-1.5 bg-[var(--surface-sunken)] border border-[var(--hairline)] text-ink-soft text-center">
                {attachmentStatus}
              </div>
            )}
            {codeOffer && RELEASE_FEATURES.workbenchAgents && (
              <div className="text-[11px] rounded-full px-4 py-1.5 bg-[var(--surface-sunken)] border border-[var(--hairline)] text-ink-soft text-center">
                {t("This looks like a project.")}
                <button
                  type="button"
                  onClick={() => {
                    // Stop the chat's own answer first (a no-op once it has
                    // finished), then hand the request to Code, typed in and
                    // waiting for them to press go.
                    stopCurrentRequestRef.current?.();
                    window.dispatchEvent(new CustomEvent("gc-open-code", { detail: codeOffer }));
                    setCodeOffer(null);
                  }}
                  className="ml-2 cursor-pointer border-0 bg-transparent p-0 text-[11px] font-medium text-ink underline underline-offset-2"
                >
                  {t("Open it in Code →")}
                </button>
              </div>
            )}
            {imageOffer && RELEASE_FEATURES.images && (
              <div className="text-[11px] rounded-full px-4 py-1.5 bg-[var(--surface-sunken)] border border-[var(--hairline)] text-ink-soft text-center">
                {t("This looks like a picture.")}
                <button
                  type="button"
                  onClick={() => {
                    // As with Code: stop the chat's answer, then carry the
                    // description over, typed in and waiting for them.
                    stopCurrentRequestRef.current?.();
                    window.dispatchEvent(new CustomEvent("gc-open-images", { detail: imageOffer }));
                    setImageOffer(null);
                  }}
                  className="ml-2 cursor-pointer border-0 bg-transparent p-0 text-[11px] font-medium text-ink underline underline-offset-2"
                >
                  {t("Make it in Images →")}
                </button>
              </div>
            )}
            {webpageConfirm && (
              <div className="rounded-2xl border border-[var(--hairline)] bg-[var(--surface-sunken)] px-4 py-3 text-[11.5px] text-ink-soft">
                <div>
                  {webpageConfirm.minutes !== null
                    ? webpageConfirm.minutes === 1
                      ? t("A web page takes about 1 minute to build on this computer.")
                      : t("A web page takes about {count} minutes to build on this computer.", { count: webpageConfirm.minutes })
                    : t("A web page can take several minutes to build on this computer.")}
                </div>
                <div className="mt-2 flex flex-wrap gap-2">
                  <button
                    type="button"
                    onClick={() => answerWebpageConfirm(true)}
                    className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] font-medium text-ink transition-colors hover:border-[var(--accent)] hover:text-[var(--accent-strong)]"
                  >
                    {t("Build it")}
                  </button>
                  <button
                    type="button"
                    onClick={() => answerWebpageConfirm(false)}
                    className="cursor-pointer border-0 bg-transparent p-0 text-[12px] font-medium text-ink underline underline-offset-2"
                  >
                    {t("Answer in text instead")}
                  </button>
                </div>
              </div>
            )}
            {bgIsGenerating && (
              <div className="text-[11px] text-ink-soft bg-[var(--surface-sunken)] border border-[var(--hairline)] rounded-full px-4 py-1.5 text-center">
                {t("Still answering in another chat. GreenCube does one thing at a time so it stays quick. Yours can go as soon as it finishes.")}
              </div>
            )}
            <Composer
              value={inputValue}
              onChange={setInputValueAndDraft}
              onSubmit={() => sendMessage(inputValue)}
              onStop={() => {
                if (stopCurrentRequestRef.current) stopCurrentRequestRef.current();
                else if (remoteGenerating) void invoke("stop_generation", { conversationId }).catch(() => {});
              }}
              // Typing stays live while Gemma writes — draft the next message
              // freely; only SENDING waits (sendDisabled + the sendMessage guard).
              disabled={agentRunning}
              attachDisabled={attachDisabled}
              streaming={streaming || remoteGenerating}
              sendDisabled={sendDisabled}
              placeholder={
                agentRunning
                  ? t("Working… click Stop to interrupt.")
                  : bgIsGenerating
                  ? t("Waiting for background response…")
                  : t("Message GreenCube…")
              }
              onAttachFiles={() => fileInputRef.current?.click()}
              onPasteLongText={handlePasteLongText}
              onPasteFiles={(files) => void processSelectedFiles(files)}
              voice
              leadingActions={
                <ModelPicker
                  models={models}
                  selectedId={selectedModelId}
                  onSelect={handleSelectModel}
                  disabled={agentRunning}
                  onManage={() => onOpenSetup?.("models")}
                />
              }
              trailingActions={
                <ContextMeter
                  status={contextStatus}
                  fallbackContextSize={contextSize}
                  draftTokens={draftTokens}
                  compacting={compactingChat}
                  disabled={streaming || remoteGenerating || agentRunning || bgIsGenerating}
                  compactError={compactError}
                  onCompact={conversationId ? () => void handleCompactConversation() : undefined}
                />
              }
            />
            <div className="grid w-full grid-cols-[1fr_auto_1fr] items-center gap-2 py-0.5">
              <div />
              <div className="flex min-w-0 flex-col items-center text-center">
                <ModelStatus
                  modelLabel={activeModelLabel}
                  directMode={directModeEnabled}
                  networked={onlineFeatureAvailable && onlineModeEnabled}
                  compact
                />
                <div className="text-[10px] tracking-wide text-ink-faint">
                  {t("AI can make mistakes · double-check important info.")}
                </div>
              </div>
              <div className="justify-self-end">
                <FolderPicker
                  folders={memoryFolders}
                  selected={selectedFolderPath}
                  onSelect={handleFolderSelect}
                  onCreate={handleCreateFolder}
                />
              </div>
            </div>
          </div>
        </div>
        </div>
        {/* Right column: Claude-style artifact canvas. */}
        {openArtifact && (
          <ArtifactPanel
            key={openArtifact.key}
            artifact={openArtifact.artifact}
            onClose={() => setOpenArtifact(null)}
            width={artifactWidth}
            onWidthChange={handleArtifactWidth}
          />
        )}
        {RELEASE_FEATURES.experimentalAutomation && permissionPrompt && (
          <PermissionRequiredModal
            prompt={permissionPrompt}
            onClose={() => setPermissionPrompt(null)}
            onOpenSettings={() => {
              setPermissionPrompt(null);
              onOpenSetup?.("admin");
            }}
          />
        )}
        {(RELEASE_FEATURES.workbenchAgents || RELEASE_FEATURES.messagingAgents) && pendingAgentAction && (
          <AgentActionConfirmModal
            action={pendingAgentAction}
            busy={pendingAgentActionBusy}
            error={pendingAgentActionError}
            onConfirm={() => {
              void confirmPendingAgentAction();
            }}
            onCancel={() => {
              void cancelPendingAgentAction();
            }}
          />
        )}
        {RELEASE_FEATURES.integrations && googleConnectPrompt && (
          <GoogleConnectRequiredModal
            prompt={googleConnectPrompt}
            status={googleWorkspaceStatus}
            busy={googleConnectBusy}
            statusText={googleConnectStatusText}
            error={googleConnectError}
            authUrl={googleOauthAuthUrl}
            onClose={() => {
              setGoogleConnectPrompt(null);
              setGoogleOauthPolling(false);
              googlePendingRetryRef.current = null;
            }}
            onOpenSettings={() => {
              setGoogleConnectPrompt(null);
              setGoogleOauthPolling(false);
              googlePendingRetryRef.current = null;
              onOpenSetup?.("admin");
            }}
            onBeginConnect={() => {
              void beginGoogleWorkspaceConnect();
            }}
            onOpenAuthUrl={() => {
              if (!googleOauthAuthUrl) return;
              void invoke("open_external_url", { url: googleOauthAuthUrl }).catch((error) =>
                setGoogleConnectError(String(error))
              );
            }}
          />
        )}
        {RELEASE_FEATURES.integrations && githubConnectPrompt && (
          <GitHubConnectRequiredModal
            prompt={githubConnectPrompt}
            status={githubStatus}
            flowStatus={githubDeviceFlowStatus}
            busy={githubConnectBusy}
            statusText={githubConnectStatusText}
            error={githubConnectError}
            onClose={() => {
              setGitHubConnectPrompt(null);
              setGitHubDeviceFlowPolling(false);
              githubPendingRetryRef.current = null;
            }}
            onOpenSettings={() => {
              setGitHubConnectPrompt(null);
              setGitHubDeviceFlowPolling(false);
              githubPendingRetryRef.current = null;
              onOpenSetup?.("admin");
            }}
            onBeginConnect={() => {
              void beginGitHubConnect();
            }}
            onOpenAuthUrl={() => {
              const authUrl = githubDeviceFlowStatus?.auth_url;
              if (!authUrl) return;
              void invoke("open_external_url", { url: authUrl }).catch((error) =>
                setGitHubConnectError(String(error))
              );
            }}
          />
        )}
        {RELEASE_FEATURES.integrations && notionConnectPrompt && (
          <NotionConnectRequiredModal
            prompt={notionConnectPrompt}
            status={notionStatus}
            flowStatus={notionOauthStatus}
            busy={notionConnectBusy}
            statusText={notionConnectStatusText}
            error={notionConnectError}
            onClose={() => {
              setNotionConnectPrompt(null);
              setNotionOauthPolling(false);
              notionPendingRetryRef.current = null;
            }}
            onOpenSettings={() => {
              setNotionConnectPrompt(null);
              setNotionOauthPolling(false);
              notionPendingRetryRef.current = null;
              onOpenSetup?.("admin");
            }}
            onBeginConnect={() => {
              void beginNotionConnect();
            }}
            onOpenAuthUrl={() => {
              const authUrl = notionOauthStatus?.auth_url;
              if (!authUrl) return;
              void invoke("open_external_url", { url: authUrl }).catch((error) =>
                setNotionConnectError(String(error))
              );
            }}
          />
        )}
        {RELEASE_FEATURES.integrations && dropboxConnectPrompt && (
          <DropboxConnectRequiredModal
            prompt={dropboxConnectPrompt}
            status={dropboxStatus}
            flowStatus={dropboxOauthStatus}
            busy={dropboxConnectBusy}
            statusText={dropboxConnectStatusText}
            error={dropboxConnectError}
            onClose={() => {
              setDropboxConnectPrompt(null);
              setDropboxOauthPolling(false);
              dropboxPendingRetryRef.current = null;
            }}
            onOpenSettings={() => {
              setDropboxConnectPrompt(null);
              setDropboxOauthPolling(false);
              dropboxPendingRetryRef.current = null;
              onOpenSetup?.("admin");
            }}
            onBeginConnect={() => {
              void beginDropboxConnect();
            }}
            onOpenAuthUrl={() => {
              const authUrl = dropboxOauthStatus?.auth_url;
              if (!authUrl) return;
              void invoke("open_external_url", { url: authUrl }).catch((error) =>
                setDropboxConnectError(String(error))
              );
            }}
          />
        )}
        {attachmentPreviewNode}
      </main>
    );
  }

  // --- Home view ---
  return (
    <main
      className="relative flex-1 flex items-center justify-center bg-cream px-6"
      onDragEnter={handleDragEnter}
      onDragOver={handleDragOver}
      onDragLeave={handleDragLeave}
      onDrop={handleDrop}
    >
      <DropOverlay visible={isDragActive} />
      {/* Same switch, same corner, on the home view — see the chat view above. */}
      <div id="tour-online-home" className="absolute right-5 top-4 z-30">
        <OnlineModeToggle
          enabled={onlineModeEnabled}
          available={onlineFeatureAvailable}
          busy={onlineModeBusy}
          onToggle={() => void toggleOnlineMode()}
        />
      </div>
      {/* Hidden file input — shared across the home view */}
      <input
        ref={fileInputRef}
        type="file"
        multiple
        accept="*"
        className="hidden"
        onChange={handleFilesSelected}
      />

      <div className="w-full max-w-[720px] flex flex-col items-center">

        <div className="mb-8 flex items-center justify-center animate-fade-up">
          {/* The line is held until the name settles, and a non-breaking space
              holds its height meanwhile, so the hero fades in once — already
              right — instead of rewriting itself under you. */}
          {/* No negative tracking here. At 34px the display serif already kerns
              "At" tightly, and pulling another -0.01em out of it ran the A into
              the t — the greeting read as one broken glyph (2026-09-17). Normal
              spacing, and a little leading so descenders are not clipped. */}
          <h1
            className="gc-halo text-[34px] leading-[1.15] text-ink tracking-normal transition-opacity duration-base"
            style={{ fontFamily: "var(--serif)", fontWeight: 400, opacity: nameSettled ? 1 : 0, "--tint": "var(--m-sage)" } as CSSProperties}
          >
            {nameSettled ? homeGreeting(userName) : " "}
          </h1>
        </div>

        <FileChips files={attachedFiles} onRemove={removeAttachedFile} onPreview={previewAttachedFile} />
        {!largeFileWarnDismissed && (
          <LargeFileWarning
            files={attachedFiles}
            onDismiss={dismissLargeFileWarn}
            onDismissPermanently={dismissLargeFileWarnPermanently}
          />
        )}
        <ContextWarning
          files={attachedFiles}
          message={inputValue}
          contextSize={contextSize}
        />
        {attachmentStatus && (
          <div className="w-full text-[11px] rounded-full px-4 py-1.5 bg-[var(--surface-sunken)] border border-[var(--hairline)] text-ink-soft text-center">
            {attachmentStatus}
          </div>
        )}
        {bgIsGenerating && (
          <div className="w-full text-[11px] text-ink-soft bg-[var(--surface-sunken)] border border-[var(--hairline)] rounded-full px-4 py-1.5 text-center">
            {t("Still answering in another chat. GreenCube does one thing at a time so it stays quick. Yours can go as soon as it finishes.")}
          </div>
        )}

        <div id="tour-composer" className="relative w-full mb-2 mt-2">
          <Composer
            value={inputValue}
            onChange={setInputValueAndDraft}
            onSubmit={() => sendMessage(inputValue)}
            onStop={() => stopCurrentRequestRef.current?.()}
            disabled={agentRunning}
            attachDisabled={attachDisabled}
            streaming={streaming}
            sendDisabled={sendDisabled}
            placeholder={t(HOME_PLACEHOLDER)}
            large
            onAttachFiles={() => fileInputRef.current?.click()}
            onPasteLongText={handlePasteLongText}
            onPasteFiles={(files) => void processSelectedFiles(files)}
            voice
            leadingActions={
              <ModelPicker
                models={models}
                selectedId={selectedModelId}
                onSelect={handleSelectModel}
                disabled={agentRunning}
                onManage={() => onOpenSetup?.("models")}
              />
            }
            trailingActions={
              <ContextMeter
                status={contextStatus}
                fallbackContextSize={contextSize}
                draftTokens={draftTokens}
                compacting={compactingChat}
                disabled={streaming || agentRunning || bgIsGenerating}
                compactError={compactError}
                onCompact={conversationId ? () => void handleCompactConversation() : undefined}
              />
            }
          />
        </div>

        {showFirstTry && <FirstTryCards onPick={setInputValueAndDraft} />}
        <BetterEngineCard activeId={selectedModelId} onSwitch={handleSelectModel} />

        <div className="relative flex w-full items-center justify-center">
          <ModelStatus
            modelLabel={activeModelLabel}
            directMode={directModeEnabled}
            networked={onlineFeatureAvailable && onlineModeEnabled}
          />
          <div className="absolute right-0 top-1/2 -translate-y-1/2">
            <FolderPicker
              folders={memoryFolders}
              selected={selectedFolderPath}
              onSelect={handleFolderSelect}
              onCreate={handleCreateFolder}
            />
          </div>
        </div>

        <WaterHome />
        <MonthRecap />

        {RELEASE_FEATURES.integrations && <ConnectAppsBanner />}
      </div>
      {RELEASE_FEATURES.experimentalAutomation && permissionPrompt && (
        <PermissionRequiredModal
          prompt={permissionPrompt}
          onClose={() => setPermissionPrompt(null)}
          onOpenSettings={() => {
            setPermissionPrompt(null);
            onOpenSetup?.("admin");
          }}
        />
      )}
      {(RELEASE_FEATURES.workbenchAgents || RELEASE_FEATURES.messagingAgents) && pendingAgentAction && (
        <AgentActionConfirmModal
          action={pendingAgentAction}
          busy={pendingAgentActionBusy}
          error={pendingAgentActionError}
          onConfirm={() => {
            void confirmPendingAgentAction();
          }}
          onCancel={() => {
            void cancelPendingAgentAction();
          }}
        />
      )}
      {RELEASE_FEATURES.integrations && googleConnectPrompt && (
        <GoogleConnectRequiredModal
          prompt={googleConnectPrompt}
          status={googleWorkspaceStatus}
          busy={googleConnectBusy}
          statusText={googleConnectStatusText}
          error={googleConnectError}
          authUrl={googleOauthAuthUrl}
          onClose={() => {
            setGoogleConnectPrompt(null);
            setGoogleOauthPolling(false);
            googlePendingRetryRef.current = null;
          }}
          onOpenSettings={() => {
            setGoogleConnectPrompt(null);
            setGoogleOauthPolling(false);
            googlePendingRetryRef.current = null;
            onOpenSetup?.("admin");
          }}
          onBeginConnect={() => {
            void beginGoogleWorkspaceConnect();
          }}
          onOpenAuthUrl={() => {
            if (!googleOauthAuthUrl) return;
            void invoke("open_external_url", { url: googleOauthAuthUrl }).catch((error) =>
              setGoogleConnectError(String(error))
            );
          }}
        />
      )}
      {RELEASE_FEATURES.integrations && githubConnectPrompt && (
        <GitHubConnectRequiredModal
          prompt={githubConnectPrompt}
          status={githubStatus}
          flowStatus={githubDeviceFlowStatus}
          busy={githubConnectBusy}
          statusText={githubConnectStatusText}
          error={githubConnectError}
          onClose={() => {
            setGitHubConnectPrompt(null);
            setGitHubDeviceFlowPolling(false);
            githubPendingRetryRef.current = null;
          }}
          onOpenSettings={() => {
            setGitHubConnectPrompt(null);
            setGitHubDeviceFlowPolling(false);
            githubPendingRetryRef.current = null;
            onOpenSetup?.("admin");
          }}
          onBeginConnect={() => {
            void beginGitHubConnect();
          }}
          onOpenAuthUrl={() => {
            const authUrl = githubDeviceFlowStatus?.auth_url;
            if (!authUrl) return;
            void invoke("open_external_url", { url: authUrl }).catch((error) =>
              setGitHubConnectError(String(error))
            );
          }}
        />
      )}
      {RELEASE_FEATURES.integrations && notionConnectPrompt && (
        <NotionConnectRequiredModal
          prompt={notionConnectPrompt}
          status={notionStatus}
          flowStatus={notionOauthStatus}
          busy={notionConnectBusy}
          statusText={notionConnectStatusText}
          error={notionConnectError}
          onClose={() => {
            setNotionConnectPrompt(null);
            setNotionOauthPolling(false);
            notionPendingRetryRef.current = null;
          }}
          onOpenSettings={() => {
            setNotionConnectPrompt(null);
            setNotionOauthPolling(false);
            notionPendingRetryRef.current = null;
            onOpenSetup?.("admin");
          }}
          onBeginConnect={() => {
            void beginNotionConnect();
          }}
          onOpenAuthUrl={() => {
            const authUrl = notionOauthStatus?.auth_url;
            if (!authUrl) return;
            void invoke("open_external_url", { url: authUrl }).catch((error) =>
              setNotionConnectError(String(error))
            );
          }}
        />
      )}
      {RELEASE_FEATURES.integrations && dropboxConnectPrompt && (
        <DropboxConnectRequiredModal
          prompt={dropboxConnectPrompt}
          status={dropboxStatus}
          flowStatus={dropboxOauthStatus}
          busy={dropboxConnectBusy}
          statusText={dropboxConnectStatusText}
          error={dropboxConnectError}
          onClose={() => {
            setDropboxConnectPrompt(null);
            setDropboxOauthPolling(false);
            dropboxPendingRetryRef.current = null;
          }}
          onOpenSettings={() => {
            setDropboxConnectPrompt(null);
            setDropboxOauthPolling(false);
            dropboxPendingRetryRef.current = null;
            onOpenSetup?.("admin");
          }}
          onBeginConnect={() => {
            void beginDropboxConnect();
          }}
          onOpenAuthUrl={() => {
            const authUrl = dropboxOauthStatus?.auth_url;
            if (!authUrl) return;
            void invoke("open_external_url", { url: authUrl }).catch((error) =>
              setDropboxConnectError(String(error))
            );
          }}
        />
      )}
      {attachmentPreviewNode}
    </main>
  );
}
