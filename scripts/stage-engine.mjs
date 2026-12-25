#!/usr/bin/env node
// Stages the llama.cpp engine of a `--features dynamic-backends` build where the
// installer picks it up (src-tauri/tauri.engine.conf.json), after
// `cargo build --release --features dynamic-backends` and before `tauri build`:
//
//   src-tauri/engine/core/      llama.dll, llama-common.dll, mtmd.dll, ggml.dll, ggml-base.dll,
//                               msvcp140.dll, msvcp140_codecvt_ids.dll, vcruntime140.dll,
//                               vcruntime140_1.dll, vcomp140.dll, libomp.dll  -> beside app.exe
//   src-tauri/engine/backends/  every ggml-cpu-*.dll                          -> engine/
//   src-tauri/engine/backends/vulkan/ggml-vulkan.dll                          -> engine/vulkan/
//
// The engine is built with clang-cl (LLAMA_CMAKE_C_COMPILER and LLAMA_CMAKE_CXX_COMPILER):
// its processor code is 11 to 14% faster than cl.exe's, and it needs LLVM's libomp.dll.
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

// The engine's own CMake output under CARGO_TARGET_DIR (and src-tauri/target as
// fallback), in either of Cargo's layouts: release/build/llama-cpp-sys-2-<hash>/out
// (Cargo 1.94) or release/build/llama-cpp-sys-2/<hash>/out (Cargo 1.100, GitHub's
// runners). Only there: the picture engine's build folder has ggml DLLs of its own.
function engineOutDirs() {
  const roots = [release, join(root, "src-tauri", "target", "release")].filter(
    (d, i, arr) => existsSync(d) && arr.indexOf(d) === i,
  );
  if (!roots.length) fail(`no ${release}; run cargo build --release --features dynamic-backends first`);
  const subdirs = (dir) => readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory()).map((e) => join(dir, e.name));
  return roots.flatMap((r) => {
    const build = join(r, "build");
    if (!existsSync(build)) return [];
    return subdirs(build)
      .filter((d) => /^llama-cpp-sys-2(-[0-9a-f]+)?$/.test(basename(d)))
      .flatMap((d) => (basename(d) === "llama-cpp-sys-2" ? subdirs(d) : [d]))
      .map((d) => join(d, "out"))
      .filter((d) => existsSync(d));
  });
}

// The newest folder of the engine's output holding the DLL(s) asked for, in any
// CMake layout (out/backends, out/bin, out/build/bin, out/build/bin/Release).
function findBackendFile(matchFn, label, complete = () => true) {
  const outs = engineOutDirs();
  const candidates = outs
    .flatMap((out) => walkFindDirs(out, matchFn))
    .filter(complete)
    .sort((a, b) => statSync(b).mtimeMs - statSync(a).mtimeMs);
  if (!candidates.length) {
    fail(`no ${label} found under ${outs.join(", ") || "build/llama-cpp-sys-2-*/out"}; was the build made with --features dynamic-backends?`);
  }
  return candidates[0];
}

function backendsDir() {
  return findBackendFile(
    (f) => /^ggml-cpu.*\.dll$/i.test(f),
    "ggml-cpu*.dll beside ggml-vulkan.dll",
    (dir) => existsSync(join(dir, "ggml-vulkan.dll")),
  );
}

function copyInto(dir, files) {
  mkdirSync(dir, { recursive: true });
  for (const file of files) copyFileSync(file, join(dir, basename(file)));
}

// Official Microsoft Visual C++ Redistributable DLLs needed by app.exe, the
// llama/ggml engine DLLs, and the NVIDIA CUDA pack on a fresh Windows PC.
const VC_REDIST_NAMES = [
  "msvcp140.dll",
  "msvcp140_codecvt_ids.dll",
  "vcruntime140.dll",
  "vcruntime140_1.dll",
  "vcomp140.dll",
];

// LLVM's thread library, from the LLVM whose clang-cl built the engine. Visual Studio's own
// copy (libomp140.x86_64.dll) may not be shipped with an app, so an engine that asks for it
// is refused here.
function findLlvmOpenMp(engineDlls) {
  const asksFor = (name) => engineDlls.filter((f) => readFileSync(f).includes(name));
  const wrong = asksFor("libomp140");
  if (wrong.length) fail(`${wrong.map((f) => basename(f)).join(", ")} asks for Visual Studio's libomp140, which may not be shipped`);
  if (!asksFor("libomp.dll").length) fail("the engine was not built with clang-cl; set LLAMA_CMAKE_C_COMPILER and LLAMA_CMAKE_CXX_COMPILER to clang-cl");
  const compiler = process.env.LLAMA_CMAKE_C_COMPILER || "clang-cl";
  let resources;
  try {
    resources = execFileSync(compiler, ["-print-resource-dir"], { encoding: "utf8" }).trim();
  } catch {
    fail(`${compiler} did not run, so LLVM's libomp.dll cannot be found`);
  }
  const dll = join(resources, "..", "..", "..", "bin", "libomp.dll");
  if (!existsSync(dll)) fail(`libomp.dll not found at ${dll}`);
  return dll;
}

function findVcRedistRoots() {
  const roots = [];
  if (process.env.VCToolsRedistDir && existsSync(process.env.VCToolsRedistDir)) {
    roots.push(process.env.VCToolsRedistDir);
  }
  const vswhere = join(
    process.env["ProgramFiles(x86)"] || "C:\\Program Files (x86)",
    "Microsoft Visual Studio",
    "Installer",
    "vswhere.exe",
  );
  if (existsSync(vswhere)) {
    try {
      const installPath = execFileSync(
        vswhere,
        ["-latest", "-products", "*", "-property", "installationPath"],
        { encoding: "utf8" },
      ).trim();
      const msvcRedist = join(installPath, "VC", "Redist", "MSVC");
      if (installPath && existsSync(msvcRedist)) {
        const versions = readdirSync(msvcRedist, { withFileTypes: true })
          .filter((e) => e.isDirectory() && /^\d+\.\d+/.test(e.name))
          .map((e) => e.name)
          .sort((a, b) => b.localeCompare(a, undefined, { numeric: true }));
        for (const ver of versions) {
          roots.push(join(msvcRedist, ver));
        }
      }
    } catch {
      // Fall through to fail loudly if no other root supplies all DLLs.
    }
  }
  return roots;
}

function findVcRedistDlls() {
  const roots = findVcRedistRoots();
  for (const base of roots) {
    const x64 = join(base, "x64");
    if (!existsSync(x64)) continue;
    const subdirs = readdirSync(x64, { withFileTypes: true })
      .filter((e) => e.isDirectory() && !/onecore|spectre|debug/i.test(e.name))
      .map((e) => join(x64, e.name));
    const found = new Map();
    for (const dir of subdirs) {
      for (const name of VC_REDIST_NAMES) {
        if (found.has(name)) continue;
        const candidate = join(dir, name);
        if (existsSync(candidate)) found.set(name, candidate);
      }
    }
    if (VC_REDIST_NAMES.every((name) => found.has(name))) {
      return { base: x64, files: VC_REDIST_NAMES.map((name) => found.get(name)) };
    }
  }
  fail(
    `could not find all Visual C++ redistributable DLLs (${VC_REDIST_NAMES.join(", ")}) under ${roots.join(", ") || "Visual Studio VC\\Redist\\MSVC"}`,
  );
}

const cudaIndex = process.argv.indexOf("--cuda-pack");
if (process.argv.includes("--check-vc-redist")) {
  const vc = findVcRedistDlls();
  console.log(`stage-engine: found ${vc.files.length} VC++ redistributable DLLs in ${vc.base}`);
  for (const f of vc.files) console.log(`  ${f}`);
  process.exit(0);
}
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

// What app.exe imports (its import table, 18 Dec 2026; check-app-imports.mjs checks the installer).
// llama-cpp-sys-2 links them into release/ from its install folder; when they are not
// there (the 0.1.55 release build on GitHub's runners), take them from the engine's output.
const coreNames = ["llama.dll", "llama-common.dll", "mtmd.dll", "ggml.dll", "ggml-base.dll"];
const hasCore = (dir) => coreNames.every((f) => existsSync(join(dir, f)));
const coreDir = hasCore(release)
  ? release
  : findBackendFile((f) => f.toLowerCase() === "llama.dll", coreNames.join(", "), hasCore);
const core = coreNames.map((f) => join(coreDir, f));

const vcRedist = findVcRedistDlls();
const backends = backendsDir();
const cpu = readdirSync(backends).filter((f) => /^ggml-cpu.*\.dll$/i.test(f)).map((f) => join(backends, f));
const vulkan = join(backends, "ggml-vulkan.dll");
const openMp = findLlvmOpenMp([...core, ...cpu]);
console.log(`stage-engine: core from ${coreDir}, backends from ${backends}, VC++ runtime from ${vcRedist.base}, OpenMP from ${openMp}`);

const engine = join(root, "src-tauri", "engine");
rmSync(engine, { recursive: true, force: true });
copyInto(join(engine, "core"), [...core, ...vcRedist.files, openMp]);
copyInto(join(engine, "backends"), cpu);
copyInto(join(engine, "backends", "vulkan"), [vulkan]);
console.log(`stage-engine: ${core.length} core pieces, ${vcRedist.files.length} VC++ runtime DLLs, ${cpu.length} processor variants and Vulkan staged in src-tauri/engine`);
