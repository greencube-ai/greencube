import type { ModelStatus } from "../types";

export interface UpgradeOffer {
  newModel: ModelStatus;
  oldModel: ModelStatus;
  /** A newer file of the model already in use, not another model. */
  sameModel: boolean;
}

function inOwnFolder(path: string): boolean {
  const p = path.replace(/\\/g, "/").toLowerCase();
  return p.startsWith("c:/models/") || p.includes("/.greencube/models/") || p.includes("/share/greencube/models/");
}

/** Remembers that the person does not want this model instead of theirs. */
export function upgradeDismissKey(model: ModelStatus): string {
  return `gc_model_upgrade_dismissed_${model.id}_${model.filename}`;
}

/** What this PC could move to, if anything. `active` is the model in use (null =
 *  automatic). Only a model GreenCube downloaded itself is ever replaced, and only
 *  the one in use: never a file from LM Studio, Ollama or the person's own folder,
 *  nor another model that happens to be installed. */
export function upgradeFor(models: ModelStatus[], active: string | null): UpgradeOffer | null {
  const chat = models.filter((m) => !m.vision_action && !m.vision_captioner);
  const recommended = chat.find((m) => m.recommended);
  if (!recommended) return null;
  if (recommended.downloaded) {
    // Someone working on another model is not moved off it by an old file of this one.
    if (active && active !== recommended.id) return null;
    return recommended.upgrade_available && inOwnFolder(recommended.path)
      ? { newModel: recommended, oldModel: recommended, sameModel: true }
      : null;
  }
  const own = chat.filter((m) => m.downloaded && !m.id.startsWith("custom:") && inOwnFolder(m.path));
  const inUse = active ? own.find((m) => m.id === active) : own.length === 1 ? own[0] : undefined;
  return inUse ? { newModel: recommended, oldModel: inUse, sameModel: false } : null;
}
