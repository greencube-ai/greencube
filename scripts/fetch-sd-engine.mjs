#!/usr/bin/env node
// Fetches the picture engine (stable-diffusion.cpp's sd-cli, Vulkan build) into
// src-tauri/sd-engine, which the Windows installer bundles
// (src-tauri/tauri.windows.conf.json). Not committed: 90 MB of someone else's
// binaries do not belong in git history. Pinned to one release and checked
// against its SHA-256, so a build never ships an engine nobody has tested.
//
// The Vulkan build is the only one shipped: it carries every CPU backend too,
// and picks the graphics card or the processor by itself (measured 2026-09-23,
// docs/MEASUREMENTS.md).

import { createHash } from "node:crypto";
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, writeFileSync, copyFileSync } from "node:fs";
import { join, dirname } from "node:path";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";

const RELEASE = "master-899-28b454b";
const ZIP = "sd-master-28b454b-bin-win-vulkan-x64.zip";
const SHA256 = "3a4e5a75f022e4c0cad3e5a28c5921683adcb1808c0dd8e8a3536493497c793b";
const URL = `https://github.com/leejet/stable-diffusion.cpp/releases/download/${RELEASE}/${ZIP}`;

// sd-server.exe is left out: GreenCube only runs the command-line tool.
const KEEP = [
  "sd-cli.exe",
  "stable-diffusion.dll",
  "ggml.dll",
  "ggml-base.dll",
  "ggml-vulkan.dll",
  "ggml-cpu-alderlake.dll",
  "ggml-cpu-cannonlake.dll",
  "ggml-cpu-cascadelake.dll",
  "ggml-cpu-haswell.dll",
  "ggml-cpu-icelake.dll",
  "ggml-cpu-sandybridge.dll",
  "ggml-cpu-skylakex.dll",
  "ggml-cpu-sse42.dll",
  "ggml-cpu-x64.dll",
  "libsharpyuv.dll",
  "libwebp.dll",
  "libwebpmux.dll",
  "webm.dll",
  "stable-diffusion.cpp.txt",
  "ggml.txt",
];

if (process.platform !== "win32") {
  console.log("fetch-sd-engine: Windows only for now; skipping.");
  process.exit(0);
}

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const target = join(root, "src-tauri", "sd-engine");
const stamp = join(target, "RELEASE.txt");

if (existsSync(stamp) && readFileSync(stamp, "utf8").trim() === RELEASE && KEEP.every((f) => existsSync(join(target, f)))) {
  console.log(`fetch-sd-engine: ${RELEASE} already in place.`);
  process.exit(0);
}

console.log(`fetch-sd-engine: downloading ${ZIP}…`);
const response = await fetch(URL);
if (!response.ok) {
  console.error(`fetch-sd-engine: download failed (${response.status}) ${URL}`);
  process.exit(1);
}
const bytes = Buffer.from(await response.arrayBuffer());
const actual = createHash("sha256").update(bytes).digest("hex");
if (actual !== SHA256) {
  console.error(`fetch-sd-engine: checksum mismatch — expected ${SHA256}, got ${actual}. Not using it.`);
  process.exit(1);
}

const work = join(tmpdir(), `greencube-sd-${process.pid}`);
rmSync(work, { recursive: true, force: true });
mkdirSync(work, { recursive: true });
const zipPath = join(work, ZIP);
writeFileSync(zipPath, bytes);
// Windows' own tar (bsdtar, in System32 since Windows 10) unzips. Expand-Archive broke on the
// GitHub runner on 29 Nov 2026: Windows PowerShell inherited PowerShell 7's module path from the
// build step and failed with "Cannot find an overload for ExtractToDirectory". It stays as the
// fallback, run with the module path of Windows PowerShell itself.
const out = join(work, "x");
mkdirSync(out, { recursive: true });
const systemTar = join(process.env.SystemRoot || "C:\\Windows", "System32", "tar.exe");
if (existsSync(systemTar)) {
  execFileSync(systemTar, ["-xf", zipPath, "-C", out], { stdio: "inherit" });
} else {
  const env = { ...process.env };
  delete env.PSModulePath;
  execFileSync(
    "powershell.exe",
    ["-NoProfile", "-NonInteractive", "-Command", `Expand-Archive -LiteralPath '${zipPath}' -DestinationPath '${out}' -Force`],
    { stdio: "inherit", env },
  );
}

rmSync(target, { recursive: true, force: true });
mkdirSync(target, { recursive: true });
for (const file of KEEP) {
  const source = join(work, "x", file);
  if (!existsSync(source)) {
    console.error(`fetch-sd-engine: ${file} is missing from ${ZIP}.`);
    process.exit(1);
  }
  copyFileSync(source, join(target, file));
}
writeFileSync(stamp, `${RELEASE}\n`);
rmSync(work, { recursive: true, force: true });
console.log(`fetch-sd-engine: ${KEEP.length} files in src-tauri/sd-engine.`);
