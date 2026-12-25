#!/usr/bin/env node

import { readFileSync } from "node:fs";

const DEFAULT_MANIFEST_URL = "https://models.greencube.app/updates/latest.json";

function fail(message) {
  console.error(`Release check failed: ${message}`);
  process.exit(1);
}

function parseVersion(value, label) {
  const match = /^(\d+)\.(\d+)\.(\d+)$/.exec(value ?? "");
  if (!match) fail(`${label} must be a stable x.y.z version (received ${JSON.stringify(value)})`);
  return match.slice(1).map(Number);
}

function compareVersions(left, right) {
  for (let index = 0; index < 3; index += 1) {
    if (left[index] !== right[index]) return left[index] - right[index];
  }
  return 0;
}

const packageJson = JSON.parse(readFileSync("package.json", "utf8"));
const tauriConfig = JSON.parse(readFileSync("src-tauri/tauri.conf.json", "utf8"));
const cargoToml = readFileSync("src-tauri/Cargo.toml", "utf8");
const cargoVersion = /^version\s*=\s*"([^"]+)"/m.exec(cargoToml)?.[1];

const localVersion = tauriConfig.version;
parseVersion(localVersion, "src-tauri/tauri.conf.json version");
for (const [label, version] of [
  ["package.json", packageJson.version],
  ["src-tauri/Cargo.toml", cargoVersion],
]) {
  if (version !== localVersion) {
    fail(`${label} version ${JSON.stringify(version)} does not match Tauri version ${localVersion}`);
  }
}

// NVIDIA computers get their engine from a pack that fits one llama.cpp only.
const engine = readFileSync("src-tauri/src/engine_backends.rs", "utf8").replaceAll("\r\n", "\n");
const cargoLock = readFileSync("src-tauri/Cargo.lock", "utf8").replaceAll("\r\n", "\n");
const engineVersion = /name = "llama-cpp-sys-2"\nversion = "([^"]+)"/.exec(cargoLock)?.[1];
const pack = /#\[cfg\(windows\)\]\npub static CUDA_PACK[^=]*= Some\(CudaPack \{\s*folder: "([^"]+)"/.exec(engine)?.[1];
if (!engineVersion) fail("llama-cpp-sys-2 is not in src-tauri/Cargo.lock");
if (!pack) fail(`engine_backends::CUDA_PACK is None: NVIDIA computers would lose their engine. Build the pack for llama-cpp-sys-2 ${engineVersion}`);
if (!pack.endsWith(`llama-cpp-sys-2-${engineVersion}`)) fail(`the CUDA pack ${pack} was built for another llama.cpp than ${engineVersion}`);

const manifestUrl = process.env.GREENCUBE_UPDATE_MANIFEST_URL ?? DEFAULT_MANIFEST_URL;
let response;
try {
  response = await fetch(manifestUrl, {
    headers: { "cache-control": "no-cache" },
    signal: AbortSignal.timeout(20_000),
  });
} catch (error) {
  fail(`could not read the published updater manifest at ${manifestUrl}: ${error.message}`);
}
if (!response.ok) fail(`published updater manifest returned HTTP ${response.status}`);

let manifest;
try {
  manifest = await response.json();
} catch (error) {
  fail(`published updater manifest is not valid JSON: ${error.message}`);
}
const publishedVersion = manifest?.version;
const localParts = parseVersion(localVersion, "local version");
const publishedParts = parseVersion(publishedVersion, "published manifest version");
if (compareVersions(localParts, publishedParts) <= 0) {
  fail(`local ${localVersion} must be newer than already-published ${publishedVersion}`);
}

console.log(`Release version check passed: ${localVersion} > published ${publishedVersion}`);
