import { RELEASE_FEATURES } from "../releaseScope";

// The app's top-level places. The sidebar lists them and App shows one at a
// time. "agents" is deliberately not in the sidebar: agents are being rethought
// as "control your desktop from your phone", so for now they are only reachable
// from inside Code and Automations, where a coding or messaging agent is needed.
export type Section = "chat" | "code" | "images" | "automations" | "artifacts" | "memories" | "agents";

// How Code behaves. Named openly on purpose — vibecoders are happy to be called
// that, and developers like being told apart.
export type CodeMode = "vibecoder" | "developer";

const CODE_MODE_KEY = "greencube.code.mode";

/** With Developer mode hidden, everyone is a vibecoder — including someone who
 *  chose Developer in an earlier version — and the first-run chooser, which
 *  only appears while no mode is set, never shows. */
export function readCodeMode(): CodeMode | null {
  if (!RELEASE_FEATURES.developerCode) return "vibecoder";
  try {
    const saved = localStorage.getItem(CODE_MODE_KEY);
    return saved === "vibecoder" || saved === "developer" ? saved : null;
  } catch {
    return null;
  }
}

export function saveCodeMode(chosen: CodeMode): void {
  const mode: CodeMode = RELEASE_FEATURES.developerCode ? chosen : "vibecoder";
  try {
    localStorage.setItem(CODE_MODE_KEY, mode);
  } catch {
    // Storage can be unavailable; the choice then lasts for this session only.
  }
  window.dispatchEvent(new CustomEvent<CodeMode>("gc-code-mode-changed", { detail: mode }));
}
