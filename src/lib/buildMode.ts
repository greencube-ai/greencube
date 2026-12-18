import { useCallback, useSyncExternalStore } from "react";

// How much the coding AI may do on its own, shared by Vibecoder and Developer.
//   manual  every change waits for you to accept it (the default)
//   auto    it keeps going until the task is done
//   plan    it only plans; nothing is touched until you switch
export type BuildMode = "manual" | "auto" | "plan";

const KEY = "greencube.code.buildMode";
const listeners = new Set<() => void>();

function read(): BuildMode {
  try {
    const value = localStorage.getItem(KEY);
    return value === "auto" || value === "plan" ? value : "manual";
  } catch {
    return "manual";
  }
}

let current: BuildMode | null = null;

function snapshot(): BuildMode {
  if (current === null) current = read();
  return current;
}

function subscribe(listener: () => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

const BEFORE_PLAN_KEY = "greencube.code.modeBeforePlan";

/** Remember the mode a request switched away from, to go back to on "go ahead". */
export function rememberModeBeforePlan(mode: BuildMode): void {
  if (mode === "plan") return;
  try {
    localStorage.setItem(BEFORE_PLAN_KEY, mode);
  } catch {
    // Blocked storage: "go ahead" falls back to Manual, the careful choice.
  }
}

export function modeBeforePlan(): BuildMode {
  try {
    return localStorage.getItem(BEFORE_PLAN_KEY) === "auto" ? "auto" : "manual";
  } catch {
    return "manual";
  }
}

export function useBuildMode(): [BuildMode, (mode: BuildMode) => void] {
  const mode = useSyncExternalStore(subscribe, snapshot, snapshot);
  const setMode = useCallback((next: BuildMode) => {
    current = next;
    try {
      localStorage.setItem(KEY, next);
    } catch {
      // Blocked storage: the choice still holds for this session.
    }
    listeners.forEach((listener) => listener());
  }, []);
  return [mode, setMode];
}
