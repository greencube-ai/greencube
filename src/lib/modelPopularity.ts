import type { ModelStatus } from "../types";

// How often each catalog model was downloaded from Hugging Face in 30 days,
// counting the 100 most downloaded GGUF versions of it (tag
// base_model:quantized:<model>), read 22 Dec 2026. Only the order of the
// catalog depends on it. Refresh with the monthly model check.
const DOWNLOADS_30_DAYS: Record<string, number> = {
  "qwen4-35b-a3b": 99_568_925,
  "qwen3.8-27b": 45_197_618,
  "inkling2-mini": 14_765_366,
  "muse-glimmer-1.5-30b": 11_820_126,
  "muse-glimmer-1.5-30b-compact": 11_820_126,
  "qwen3.5-9b": 11_529_247,
  "qwen3.6-35b-a3b": 9_737_230,
  "gemma4-26b-moe": 6_981_381,
  "qwen3.5-4b": 6_581_498,
  "gemma4-e4b": 6_055_042,
  "gemma4-12b": 4_262_591,
  "gemma4-12b-compact": 4_262_591,
  "ornith1.5-35b-a3b": 4_138_939,
  "gemma4-e2b": 2_318_029,
  "gemma4-31b": 1_896_643,
  "qwen3-coder-30b-a3b": 1_826_299,
  "gpt-oss-20b": 1_691_222,
  "qwen3-14b": 990_108,
  "phi4-mini": 845_985,
  "llama3-8b": 745_498,
  "ornith1.5-9b": 681_353,
  "llama3.2-3b": 622_055,
  "qwen25-coder-32b": 371_002,
  "lfm2.5-8b-a1b": 303_220,
  "minicpm5-2b": 159_485,
  "mellum2-12b": 18_694,
};

/** Most downloaded first; two versions of one model, the fuller one first. */
export function byPopularity(a: ModelStatus, b: ModelStatus): number {
  return (DOWNLOADS_30_DAYS[b.id] ?? 0) - (DOWNLOADS_30_DAYS[a.id] ?? 0) || b.size_bytes - a.size_bytes;
}
