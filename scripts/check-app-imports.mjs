#!/usr/bin/env node
// Every DLL app.exe and every bundled DLL imports must sit beside it (or in
// the app root) or come with clean Windows. Run on the installer's unpacked
// contents: a missing DLL in app.exe OR any DLL it loads (like llama-common.dll
// linking unbundled OpenSSL on CI) stops the app before its first window.
// Usage: node scripts/check-app-imports.mjs <folder holding app.exe>

import { existsSync, readdirSync, readFileSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";

const rawDir = process.argv[2];
if (!rawDir) {
  console.error("Usage: node scripts/check-app-imports.mjs <folder holding app.exe>");
  process.exit(2);
}
const dir = resolve(rawDir);
const exe = join(dir, "app.exe");
if (!existsSync(exe)) {
  console.error(`No app.exe in ${dir}`);
  process.exit(2);
}

// Non-Windows runtime DLLs that CI runners and dev machines often have in
// System32 (OpenSSL, Visual C++ redistributable, LLVM/MSVC OpenMP, MinGW)
// but a fresh Windows PC does NOT guarantee. Must NEVER be satisfied from
// System32 — they must be bundled beside the app or not linked at all.
const FORBIDDEN_SYSTEM32_RE =
  /^(libcrypto|libssl|libcurl|openssl|libgcc|libstdc\+\+|libwinpthread|msvcp140|vcruntime140|vcomp140|concrt140|libomp)/i;

// The DLL names in a PE file's import directory.
function imports(file) {
  const pe = readFileSync(file);
  if (pe.length < 0x40 || pe.readUInt16LE(0) !== 0x5a4d) return [];
  const header = pe.readUInt32LE(0x3c);
  if (header + 24 > pe.length || pe.readUInt32LE(header) !== 0x00004550) return [];
  const sections = pe.readUInt16LE(header + 6);
  const optionalSize = pe.readUInt16LE(header + 20);
  const optional = header + 24;
  const dataDirectories = optional + (pe.readUInt16LE(optional) === 0x20b ? 112 : 96);
  const importRva = pe.readUInt32LE(dataDirectories + 8);
  if (importRva === 0) return [];
  const table = [];
  for (let i = 0; i < sections; i++) {
    const at = optional + optionalSize + i * 40;
    table.push({
      size: Math.max(pe.readUInt32LE(at + 8), pe.readUInt32LE(at + 16)),
      rva: pe.readUInt32LE(at + 12),
      raw: pe.readUInt32LE(at + 20),
    });
  }
  const offset = (rva) => {
    const section = table.find((s) => rva >= s.rva && rva < s.rva + s.size);
    if (!section) throw new Error(`RVA ${rva} is outside every section of ${file}`);
    return rva - section.rva + section.raw;
  };
  const names = [];
  for (let at = offset(importRva); ; at += 20) {
    const nameRva = pe.readUInt32LE(at + 12);
    if (nameRva === 0) break;
    const start = offset(nameRva);
    names.push(pe.toString("latin1", start, pe.indexOf(0, start)));
  }
  return names;
}

// Collect app.exe and all bundled DLLs (excluding NSIS uninstall.exe and optional
// dynamic backends loaded on demand like vulkan/cuda packs where GPU drivers supply
// vulkan-1.dll / nvcuda.dll).
function collectBinaries(root) {
  const out = [];
  function walk(folder) {
    for (const entry of readdirSync(folder)) {
      const full = join(folder, entry);
      const st = statSync(full);
      if (st.isDirectory()) {
        walk(full);
      } else if (/\.(dll|exe)$/i.test(entry) && !/^uninstall\.exe$/i.test(entry)) {
        out.push(full);
      }
    }
  }
  walk(root);
  return out.sort();
}

const system32 = join(process.env.SystemRoot || "C:\\Windows", "System32");
const binaries = collectBinaries(dir);
const failures = [];
let totalImports = 0;

const dirFilesCache = new Map();
function hasFileCaseInsensitive(folder, name) {
  let set = dirFilesCache.get(folder);
  if (!set) {
    set = new Set(readdirSync(folder).map((entry) => entry.toLowerCase()));
    dirFilesCache.set(folder, set);
  }
  return set.has(name.toLowerCase());
}

for (const bin of binaries) {
  const rel = relative(dir, bin);
  const binDir = dirname(bin);
  // Optional GPU driver DLLs loaded only when that hardware/backend is selected.
  const isGpuBackend = /(?:^|[\\/])ggml-(vulkan|cuda)\.dll$/i.test(rel);
  // A standalone .exe in a subfolder does not search app.exe's root folder by
  // default on Windows; only require sibling DLLs for it.
  const isSubfolderExe = /\.exe$/i.test(bin) && binDir !== dir;
  const needed = imports(bin).filter((name) => !/^(api|ext)-ms-/i.test(name));
  totalImports += needed.length;
  const missing = needed.filter((name) => {
    if (hasFileCaseInsensitive(binDir, name) || (!isSubfolderExe && hasFileCaseInsensitive(dir, name))) return false;
    if (FORBIDDEN_SYSTEM32_RE.test(name)) return true;
    if (isGpuBackend && /^(vulkan-1|nvcuda|cudart64_\d+|cublas64_\d+|cublasLt64_\d+)\.dll$/i.test(name)) {
      return false;
    }
    return !existsSync(join(system32, name));
  });
  if (missing.length) {
    failures.push(`${rel} needs ${missing.join(", ")}`);
  }
}

if (failures.length) {
  for (const line of failures) {
    console.error(`MISSING DLL: ${line} (not bundled and not a clean Windows system DLL).`);
  }
  process.exit(1);
}
console.log(`Checked ${binaries.length} binaries (${totalImports} DLL imports); each is bundled or in clean Windows.`);
