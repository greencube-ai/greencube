import { useCallback, useSyncExternalStore } from "react";
import { t } from "../i18n";

// Vibecoder projects and their conversations. Kept in localStorage like the
// rest of the Workbench state: the code itself lives on disk in each project's
// protected workspace, and this only remembers what was asked and how it went.

export type VibeTurnState = "working" | "done" | "error" | "stopped";

export interface VibeTurn {
  id: string;
  prompt: string;
  jobId: string | null;
  startedAt: number;
  endedAt: number | null;
  state: VibeTurnState;
  filesChanged: string[];
  message: string;
  /** The last code GreenCube was writing, kept so the folded-up turn can be
   *  reopened. Trimmed: this is a reminder, the real files are on disk. */
  codeTail: string;
  lastFile: string | null;
  /** The build mode it was asked in. Older turns have none and were Auto. */
  mode?: "manual" | "auto" | "plan";
  /** Plan mode: what it would build. */
  plan?: { fileName: string; brief: string }[];
  /** How much each file changed, for the green/red counts on a finished turn. */
  changes?: { fileName: string; added: number; removed: number }[];
  /** Manual mode: changes waiting to be accepted. */
  review?: { id: string; files: { fileName: string; isNew: boolean }[] };
  reviewState?: "pending" | "applying" | "accepted" | "discarded";
}

export interface VibeProject {
  id: string;
  name: string;
  createdAt: number;
  updatedAt: number;
  turns: VibeTurn[];
  /** The AI that builds this project. Missing or null means automatic. */
  modelId?: string | null;
}

interface VibeState {
  projects: VibeProject[];
  activeId: string | null;
}

const STORAGE_KEY = "greencube.vibe.projects";
const MODEL_KEY = "greencube.vibe.model";
const MAX_CODE_TAIL = 4_000;

/** Every project runs as its own local-only coding agent. */
export function agentIdFor(projectId: string): string {
  return `vibe-${projectId}`;
}

export function projectIdFromAgent(agentId: string): string | null {
  return agentId.startsWith("vibe-") ? agentId.slice(5) : null;
}

const GREETING = new Set([
  "hi", "hello", "hey", "hola", "buenas", "yo", "ok", "okay", "thanks", "gracias", "sup",
]);

/** Hello, ok, thanks: nothing to name a project after (Hector, 2026-09-27). */
export function saysNothingToNameAfter(prompt: string): boolean {
  const words = prompt.toLowerCase().replace(/[^\p{L}\p{N}\s]/gu, " ").split(/\s+/).filter(Boolean);
  return words.length < 2 || words.every((word) => GREETING.has(word));
}

/** "a website for my bakery with a menu" -> "Website for my bakery". */
export function nameFromPrompt(prompt: string): string {
  if (saysNothingToNameAfter(prompt)) return t("New project");
  const words = prompt
    .replace(/[^\p{L}\p{N}\s'-]/gu, " ")
    .split(/\s+/)
    .filter(Boolean);
  const skip = new Set([
    "a", "an", "the", "make", "build", "create", "me", "please", "i", "want", "can", "could",
    "you", "u", "need", "to", "help", "hey", "hi", "hello", "so", "ok", "hazme", "haz", "crea",
    "quiero", "un", "una", "puedes", "por", "favor",
  ]);
  while (words.length > 1 && skip.has(words[0].toLowerCase())) words.shift();
  const name = words.slice(0, 5).join(" ");
  if (!name) return t("New project");
  const trimmed = name.length > 32 ? `${name.slice(0, 31).trimEnd()}…` : name;
  return trimmed.charAt(0).toUpperCase() + trimmed.slice(1);
}

/** The AI last picked in Vibecoder, which a new project starts on. */
export function readLastVibeModel(): string | null {
  try {
    return localStorage.getItem(MODEL_KEY) || null;
  } catch {
    return null;
  }
}

export function saveLastVibeModel(modelId: string | null) {
  try {
    if (modelId) localStorage.setItem(MODEL_KEY, modelId);
    else localStorage.removeItem(MODEL_KEY);
  } catch {
    // Blocked storage: the pick still holds for this session.
  }
}

export function trimCode(code: string): string {
  return code.length > MAX_CODE_TAIL ? code.slice(-MAX_CODE_TAIL) : code;
}

function read(): VibeState {
  try {
    const raw = localStorage.getItem(STORAGE_KEY);
    if (!raw) return { projects: [], activeId: null };
    const parsed = JSON.parse(raw) as VibeState;
    const projects = Array.isArray(parsed.projects) ? parsed.projects : [];
    // A turn still marked working was interrupted by the app closing. Its real
    // status is re-read from the backend when the screen opens.
    return {
      projects,
      activeId: projects.some((project) => project.id === parsed.activeId) ? parsed.activeId : projects[0]?.id ?? null,
    };
  } catch {
    return { projects: [], activeId: null };
  }
}

function write(state: VibeState) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Storage full or blocked: the conversation lasts for this session.
  }
}

function newId(): string {
  const uuid = typeof crypto !== "undefined" && "randomUUID" in crypto ? crypto.randomUUID() : `${Date.now()}${Math.random()}`;
  return uuid.replace(/[^a-z0-9]/gi, "").slice(0, 12).toLowerCase();
}

// One shared store, not one copy per component: the sidebar's project list and
// the Vibecoder screen must always agree on which project is open.
let current: VibeState | null = null;
const listeners = new Set<() => void>();

function snapshot(): VibeState {
  if (current === null) current = read();
  return current;
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function setState(update: (previous: VibeState) => VibeState) {
  const next = update(snapshot());
  if (next === current) return;
  current = next;
  write(next);
  listeners.forEach((listener) => listener());
}

export function useVibeProjects() {
  const state = useSyncExternalStore(subscribe, snapshot, snapshot);

  const active = state.projects.find((project) => project.id === state.activeId) ?? null;

  const createProject = useCallback((name: string, modelId: string | null = null): VibeProject => {
    const now = Date.now();
    const project: VibeProject = { id: newId(), name, createdAt: now, updatedAt: now, turns: [], modelId };
    setState((current) => ({ projects: [project, ...current.projects], activeId: project.id }));
    return project;
  }, []);

  const selectProject = useCallback((id: string | null) => {
    setState((current) => ({ ...current, activeId: id }));
  }, []);

  const renameProject = useCallback((id: string, name: string) => {
    const clean = name.trim().slice(0, 40);
    if (!clean) return;
    setState((current) => ({
      ...current,
      projects: current.projects.map((project) => (project.id === id ? { ...project, name: clean } : project)),
    }));
  }, []);

  const setProjectModel = useCallback((id: string, modelId: string | null) => {
    setState((current) => ({
      ...current,
      projects: current.projects.map((project) => (project.id === id ? { ...project, modelId } : project)),
    }));
  }, []);

  /** Forgets the project. Its files stay on disk: code is not something to
   *  lose to a mis-click, and nothing else points at that folder. */
  const deleteProject = useCallback((id: string) => {
    setState((previous) => {
      const projects = previous.projects.filter((project) => project.id !== id);
      return {
        projects,
        activeId: previous.activeId === id ? null : previous.activeId,
      };
    });
  }, []);

  const addTurn = useCallback((projectId: string, prompt: string, mode?: VibeTurn["mode"]): VibeTurn => {
    const turn: VibeTurn = {
      mode,
      id: newId(),
      prompt,
      jobId: null,
      startedAt: Date.now(),
      endedAt: null,
      state: "working",
      filesChanged: [],
      message: "",
      codeTail: "",
      lastFile: null,
    };
    setState((current) => ({
      ...current,
      projects: current.projects.map((project) =>
        project.id === projectId ? { ...project, updatedAt: Date.now(), turns: [...project.turns, turn] } : project,
      ),
    }));
    return turn;
  }, []);

  const updateTurn = useCallback((projectId: string, turnId: string, patch: Partial<VibeTurn>) => {
    setState((current) => ({
      ...current,
      projects: current.projects.map((project) =>
        project.id === projectId
          ? {
              ...project,
              updatedAt: Date.now(),
              turns: project.turns.map((turn) => (turn.id === turnId ? { ...turn, ...patch } : turn)),
            }
          : project,
      ),
    }));
  }, []);

  return {
    projects: state.projects,
    active,
    createProject,
    selectProject,
    renameProject,
    deleteProject,
    setProjectModel,
    addTurn,
    updateTurn,
  };
}
