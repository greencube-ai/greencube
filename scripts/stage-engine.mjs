#!/usr/bin/env node
// Stages the llama.cpp engine of a `--features dynamic-backends` build where the
// installer picks it up (src-tauri/tauri.engine.conf.json), after
// `cargo build --release --features dynamic-backends` and before `tauri build`:
//
//   src-tauri/engine/core/      llama.dll, llama-common.dll, ggml.dll, ggml-base.dll -> beside app.exe
//   src-tauri/engine/backends/  every ggml-cpu-*.dll                          -> engine/
//   src-tauri/engine/backends/vulkan/ggml-vulkan.dll                          -> engine/vulkan/
//
// Why two steps: llama-cpp-sys-2 writes these files during the cargo build, and
// tauri-build checks that every bundled resource exists before it compiles. The
// layout is what src-tauri/src/engine_backends.rs loads at startup.
//
// `--cuda-pack <out.zip>` instead packs the CUDA engine of a `--features cuda`
// build (ggml-cuda.dll plus the NVIDIA libraries it needs from the CUDA Toolkit)
// and prints the folder name, size and SHA-256 for engine_backends::CUDA_PACK.
// Used by .github/workflows/build-cuda-engine.yml.

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, rmSync, statSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

if (process.platform !== "win32") {
  console.log("stage-engine: Windows only; skipping.");
  process.exit(0);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const targetDir = process.env.CARGO_TARGET_DIR || join(root, "src-tauri", "target");
const release = join(targetDir, "release");

function fail(message) {
  console.error(`stage-engine: ${message}`);
  process.exit(1);
}

function walkFindDirs(rootDir, matchFn, maxDepth = 7) {
  const found = [];
  if (!existsSync(rootDir)) return found;
  const stack = [[rootDir, 0]];
  while (stack.length) {
    const [dir, depth] = stack.pop();
    let entries;
    try {
      entries = readdirSync(dir, { withFileTypes: true });
    } catch {
      continue;
    }
    if (entries.some((e) => e.isFile() && matchFn(e.name))) {
      found.push(dir);
    }
    if (depth < maxDepth) {
      for (const e of entries) {
        if (e.isDirectory() && e.name !== "CMakeFiles" && e.name !== "incremental" && e.name !== "deps") {
          stack.push([join(dir, e.name), depth + 1]);
        }
      }
    }
  }
  return found;
}

// Find the newest directory containing the required backend DLL(s). Walks
// CARGO_TARGET_DIR/release (and src-tauri/target/release as fallback) so any
// CMake/Ninja layout (out/backends, out/bin, out/build/bin, release/) works.
function findBackendFile(matchFn, label) {
  const roots = [release, join(root, "src-tauri", "target", "release")].filter(
    (d, i, arr) => existsSync(d) && arr.indexOf(d) === i,
  );
  if (!roots.length) fail(`no ${release}; run cargo build --release --features dynamic-backends first`);
  const candidates = roots
    .flatMap((r) => walkFindDirs(r, matchFn))
    .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
  if (!candidates.length) {
    fail(`no ${label} found anywhere under ${roots.join(", ")}; was the build made with --features dynamic-backends?`);
  }
  return candidates[0];
}

function backendsDir() {
  return findBackendFile((f) => f.toLowerCase().startsWith("ggml-cpu") && f.toLowerCase().endsWith(".dll"), "ggml-cpu*.dll");
}

function copyInto(dir, files) {
  mkdirSync(dir, { recursive: true });
  for (const file of files) copyFileSync(file, join(dir, basename(file)));
}

const cudaIndex = process.argv.indexOf("--cuda-pack");
if (cudaIndex !== -1) {
  const out = process.argv[cudaIndex + 1] || fail("--cuda-pack needs an output .zip path");
  const cudaDir = findBackendFile((f) => f.toLowerCase() === "ggml-cuda.dll", "ggml-cuda.dll");
  const cudaDll = join(cudaDir, "ggml-cuda.dll");
  const cudaBin = join(process.env.CUDA_PATH || fail("CUDA_PATH is not set"), "bin");
  // What ggml-cuda.dll imports from the toolkit. The driver (nvcuda.dll) comes
  // with the card's driver, never with us.
  const runtime = readdirSync(cudaBin).filter((f) => /^(cudart64|cublas64|cublasLt64)_\d+\.dll$/i.test(f));
  for (const prefix of ["cudart64", "cublas64", "cublasLt64"]) {
    if (!runtime.some((f) => f.toLowerCase().startsWith(prefix.toLowerCase()))) fail(`${prefix}_*.dll not found in ${cudaBin}`);
  }
  const work = join(dirname(out), "cuda-pack");
  rmSync(work, { recursive: true, force: true });
  copyInto(work, [cudaDll, ...runtime.map((f) => join(cudaBin, f))]);
  rmSync(out, { force: true });
  execFileSync("powershell", ["-NoProfile", "-Command", `Compress-Archive -Path '${work}\\*' -DestinationPath '${out}'`], { stdio: "inherit" });
  const bytes = readFileSync(out);
  console.log(`stage-engine: CUDA pack ${out}`);
  console.log(`  files:  ${readdirSync(work).join(", ")}`);
  console.log(`  bytes:  ${bytes.length}`);
  console.log(`  sha256: ${createHash("sha256").update(bytes).digest("hex")}`);
  process.exit(0);
}

// What app.exe imports (dumpbin /dependents, 2026-10-20); vision is inside llama-common.
const core = ["llama.dll", "llama-common.dll", "ggml.dll", "ggml-base.dll"].map((f) => join(release, f));
for (const file of core) if (!existsSync(file)) fail(`missing ${file}; run cargo build --release --features dynamic-backends first`);

const backends = backendsDir();
const cpu = readdirSync(backends).filter((f) => /^ggml-cpu.*\.dll$/i.test(f)).map((f) => join(backends, f));
const vulkan = join(backends, "ggml-vulkan.dll");
if (!existsSync(vulkan)) fail(`no ggml-vulkan.dll in ${backends}`);

const engine = join(root, "src-tauri", "engine");
rmSync(engine, { recursive: true, force: true });
copyInto(join(engine, "core"), core);
copyInto(join(engine, "backends"), cpu);
copyInto(join(engine, "backends", "vulkan"), [vulkan]);
console.log(`stage-engine: ${core.length} core pieces, ${cpu.length} processor variants and Vulkan staged in src-tauri/engine`);
