#!/usr/bin/env node
// Scans the built Tauri binary for plaintext secret patterns.
// Exits 1 if anything looks like a real API key or OAuth secret.
// Wired as a `post*` hook on the release build npm scripts so it runs
// automatically after every `npm run tauri:build:*`.

import { readFileSync, existsSync, statSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";

// Cargo's build folder: CARGO_TARGET_DIR when the build sets one (the Windows release does).
const target = process.env.CARGO_TARGET_DIR || "src-tauri/target";
const DEFAULT_CANDIDATES = [
  "release/app.exe",
  "release/app",
  "x86_64-pc-windows-msvc/release/app.exe",
  "x86_64-unknown-linux-gnu/release/app",
  "release/bundle/macos/GreenCube.app/Contents/MacOS/app",
  "aarch64-apple-darwin/release/bundle/macos/GreenCube.app/Contents/MacOS/app",
  "x86_64-apple-darwin/release/bundle/macos/GreenCube.app/Contents/MacOS/app",
].map((path) => join(target, path));

function findBinary() {
  for (const candidate of DEFAULT_CANDIDATES) {
    if (existsSync(candidate)) return candidate;
  }
  return null;
}

const binary = process.argv[2] ?? findBinary();
if (!binary) {
  console.error(`No release binary found. Looked in:\n  ${DEFAULT_CANDIDATES.join("\n  ")}`);
  console.error("Build it first, or pass the path: node scripts/check-no-secrets.mjs <path>");
  process.exit(2);
}
if (!existsSync(binary)) {
  console.error(`Binary not found: ${binary}`);
  process.exit(2);
}

// Patterns that must never appear in the shipped binary.
// Regexes are tuned to avoid the intentional embeds we still allow:
//   - Google places_api_key (starts with "AIzaSy") — NOT in this list.
//   - OAuth client_ids (UUIDs, *.apps.googleusercontent.com, etc.) — NOT in this list.
//   - Notion / Dropbox client_secret (random alphanumeric, no distinctive prefix) — relies on the
//     embedded fields being short opaque strings; if a future Notion/Dropbox secret format starts
//     using a distinctive prefix, add it here.
const FORBIDDEN = [
  { name: "Google OAuth client_secret",   regex: /GOCSPX-[A-Za-z0-9_-]{20,}/g },
  { name: "Anthropic API key",            regex: /sk-ant-[A-Za-z0-9_-]{20,}/g },
  { name: "OpenAI API key",               regex: /sk-(proj|svcacct|org)-[A-Za-z0-9_-]{20,}/g },
  { name: "Slack bot/user token",         regex: /xox[bposr]-[0-9]{8,}-[0-9A-Za-z-]{8,}/g },
  { name: "GitHub personal access token", regex: /(ghp|gho|ghs|ghr|ghu)_[A-Za-z0-9]{30,}/g },
  { name: "GitLab personal access token", regex: /glpat-[A-Za-z0-9_-]{20,}/g },
  { name: "Private key PEM block",        regex: /BEGIN (OPENSSH|RSA|EC|DSA|PGP) PRIVATE KEY/g },
  { name: "Nango secret key",             regex: /nango_[A-Za-z0-9_]{30,}/g },
  { name: "AWS access key id",            regex: /\b(AKIA|ASIA)[0-9A-Z]{16}\b/g },
  { name: "Resend API key",               regex: /\bre_[A-Za-z0-9]{20,}\b/g },
];

// The one Google secret that may ship: the "Desktop app" client of the Gmail sign-in, which
// Google documents as not secret for installed apps (PKCE protects the sign-in). It is read from
// where build.rs reads it, so any OTHER Google client secret in the binary still blocks the release.
function allowedGoogleDesktopSecret() {
  const fromEnv = (process.env.GREENCUBE_GMAIL_CLIENT_SECRET || "").trim();
  if (fromEnv) return fromEnv;
  const config = "src-tauri/gmail_agent.config.json";
  if (!existsSync(config)) return null;
  try {
    const value = JSON.parse(readFileSync(config, "utf8")).client_secret;
    return typeof value === "string" && value.trim() ? value.trim() : null;
  } catch {
    return null;
  }
}
const ALLOWED = new Set([allowedGoogleDesktopSecret()].filter(Boolean));


const size = statSync(binary).size;
console.log(`Scanning ${resolve(binary)} (${size.toLocaleString()} bytes)...`);

const buf = readFileSync(binary);
// Latin-1 maps every byte 0-255 to a single character with no UTF-8 munging, so
// ASCII-secret patterns are reliably found regardless of surrounding bytes.
const text = buf.toString("latin1");

const findings = [];
for (const p of FORBIDDEN) {
    const matches = [...text.matchAll(p.regex)].filter((m) => !ALLOWED.has(m[0]));
  if (matches.length > 0) {
    findings.push({
      name: p.name,
      count: matches.length,
    });
  }
}

if (findings.length > 0) {
  console.error("");
  console.error("SECRETS FOUND IN BINARY:");
  for (const f of findings) {
    const plural = f.count === 1 ? "" : "es";
    console.error(`  - ${f.name} (${f.count} match${plural})`);
  }
  console.error("");
  console.error("Release blocked. Investigate the source of these strings before shipping.");
  process.exit(1);
}

console.log("OK — no forbidden secret patterns found.");
