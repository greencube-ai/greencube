import type { HardwareProfile, ModelStatus } from "../types";

const GIB = 1024 ** 3;

/** Memory a PC without a graphics card needs for this model. The catalog's own number,
 *  or the sum machine_can_run (models.rs) does: weights, working room, 4 GB for the system. */
export function memoryNeededGb(model: ModelStatus): number {
  if (model.min_ram_gb > 0) return model.min_ram_gb;
  const weights = Math.ceil(model.size_bytes / GIB);
  return weights + Math.max(Math.floor(weights / 3), 2) + 4;
}

/** Total RAM plus dedicated graphics-card memory (0 on built-in graphics), matching machine_can_run. */
export function machineMemoryGb(hw: HardwareProfile): number {
  return hw.total_ram_gb + (hw.gpu_vram_gb > 0 ? hw.gpu_vram_gb : 0);
}

/** Whether to offer it as running here. What we recommend always is, and so is anything
 *  no bigger: small PCs run Cube 2B although the sum above says they are a little short. */
export function runsOnThisPc(model: ModelStatus, hw: HardwareProfile | null, models: ModelStatus[]): boolean {
  if (!hw || hw.total_ram_gb === 0 || model.runs_here) return true;
  const recommended = models.find((m) => m.id === hw.recommended_model_id);
  return memoryNeededGb(model) <= machineMemoryGb(hw) || (!!recommended && model.size_bytes <= recommended.size_bytes);
}
