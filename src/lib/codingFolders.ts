// The folders Code has opened with a coding agent, newest first, and the agent
// last used. Kept apart from the Code screen so the sidebar can list them
// without loading the terminal.

const STORAGE_KEY = "greencube.coding.v1";
/** The list of folders changed. */
export const CODING_FOLDERS_EVENT = "gc-coding-folders";
/** Open a folder with the last agent, or (null) start over with the agent picker. */
export const CODING_OPEN_EVENT = "gc-coding-open";
export const MAX_RECENT = 12;

export interface CodingFolders {
  folders: string[];
  active: string | null;
}

export interface CodingStored {
  folder: string | null;
  recent: string[];
  agent: string | null;
}

export function readCoding(): CodingStored {
  try {
    const parsed = JSON.parse(localStorage.getItem(STORAGE_KEY) ?? "{}");
    return {
      folder: typeof parsed.folder === "string" ? parsed.folder : null,
      recent: Array.isArray(parsed.recent) ? parsed.recent.filter((f: unknown): f is string => typeof f === "string") : [],
      agent: typeof parsed.agent === "string" ? parsed.agent : null,
    };
  } catch {
    return { folder: null, recent: [], agent: null };
  }
}

export function saveCoding(next: CodingStored) {
  try {
    localStorage.setItem(STORAGE_KEY, JSON.stringify(next));
  } catch {
    // storage unavailable: the choice lasts until GreenCube closes
  }
  window.dispatchEvent(
    new CustomEvent<CodingFolders>(CODING_FOLDERS_EVENT, { detail: { folders: next.recent, active: next.folder } }),
  );
}

// A request from the sidebar, kept until the Code screen takes it: the screen
// loads on first use, after the click that asked for it.
let pendingOpen: { folder: string | null } | null = null;

/** Open a folder with the last agent, or (null) start over with the agent picker. */
export function openCodingFolder(folder: string | null) {
  pendingOpen = { folder };
  window.dispatchEvent(new CustomEvent<string | null>(CODING_OPEN_EVENT, { detail: folder }));
}

/** The sidebar's last request, once. */
export function takePendingOpen(): { folder: string | null } | null {
  const request = pendingOpen;
  pendingOpen = null;
  return request;
}

/** Take a folder off the list (the files stay on disk). */
export function forgetCodingFolder(folder: string) {
  const stored = readCoding();
  saveCoding({
    ...stored,
    recent: stored.recent.filter((f) => f !== folder),
    folder: stored.folder === folder ? null : stored.folder,
  });
}

export function folderName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}
