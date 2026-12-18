#!/usr/bin/env node

import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { basename, resolve } from "node:path";

function usage(message) {
  if (message) console.error(message);
  console.error(
    "Usage: node scripts/build-update-manifest.mjs " +
      "--version <semver> --base-url <https-url> --output <file> " +
      "--platform <os-arch=artifact> [--platform ...] [--notes <text>]",
  );
  process.exit(2);
}

const values = new Map();
const platforms = [];
for (let index = 2; index < process.argv.length; index += 2) {
  const flag = process.argv[index];
  const value = process.argv[index + 1];
  if (!flag?.startsWith("--") || value === undefined) usage(`Invalid argument: ${flag ?? ""}`);
  if (flag === "--platform") platforms.push(value);
  else values.set(flag, value);
}

const version = values.get("--version");
const baseUrl = values.get("--base-url");
const output = values.get("--output");
const notes = values.get("--notes") ?? `GreenCube ${version ?? ""}`;
if (!version || !/^\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?$/.test(version)) {
  usage("--version must be a valid semantic version");
}
if (!baseUrl || !baseUrl.startsWith("https://")) usage("--base-url must use HTTPS");
if (!output) usage("--output is required");
if (platforms.length === 0) usage("At least one --platform is required");

const manifestPlatforms = {};
for (const specification of platforms) {
  const separator = specification.indexOf("=");
  if (separator <= 0) usage(`Invalid platform specification: ${specification}`);
  const platform = specification.slice(0, separator);
  const artifact = specification.slice(separator + 1);
  if (!/^(windows|darwin|linux)-(x86_64|aarch64|i686|armv7)$/.test(platform)) {
    usage(`Unsupported updater platform key: ${platform}`);
  }
  if (manifestPlatforms[platform]) usage(`Duplicate updater platform: ${platform}`);
  if (!existsSync(artifact)) usage(`Update artifact does not exist: ${artifact}`);
  const signaturePath = `${artifact}.sig`;
  if (!existsSync(signaturePath)) usage(`Update signature does not exist: ${signaturePath}`);
  const signature = readFileSync(signaturePath, "utf8").trim();
  if (!signature) usage(`Update signature is empty: ${signaturePath}`);

  manifestPlatforms[platform] = {
    signature,
    url: `${baseUrl.replace(/\/$/, "")}/${encodeURIComponent(basename(artifact))}`,
  };
}

const manifest = {
  version,
  notes,
  pub_date: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
  platforms: manifestPlatforms,
};
writeFileSync(output, `${JSON.stringify(manifest, null, 2)}\n`, "utf8");
console.log(`Wrote ${resolve(output)} for ${Object.keys(manifestPlatforms).join(", ")}`);
