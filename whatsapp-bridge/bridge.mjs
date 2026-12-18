// Standalone process GreenCube's Rust backend spawns to link a personal
// WhatsApp number and relay messages over stdio. Kept out-of-process (rather
// than a Rust WhatsApp client) because there is no mature, trustworthy
// Rust implementation of WhatsApp's multi-device protocol — Baileys is the
// actively-maintained reference implementation, and it's JS-only.
//
// Protocol: newline-delimited JSON in both directions.
//   stdin  (Rust -> bridge): {"cmd":"send"|"edit"|"logout"|"shutdown", ...}
//   stdout (bridge -> Rust): {"type":"ready"|"qr"|"connected"|"disconnected"|"message"|"sent"|"edited"|"error", ...}
//
// DEV-MODE CAVEAT: this runs under the system `node` binary. Shipping to end
// users without Node.js installed needs a follow-up packaging step (a
// bundled portable runtime or a compiled standalone binary) — not done here.

import { makeWASocket, useMultiFileAuthState, DisconnectReason } from "@whiskeysockets/baileys";
import QRCode from "qrcode";
import readline from "node:readline";
import { mkdirSync } from "node:fs";

const sessionDir = process.argv[2];
if (!sessionDir) {
  process.stderr.write("Usage: bridge.mjs <session-dir>\n");
  process.exit(1);
}
mkdirSync(sessionDir, { recursive: true });

function emit(event) {
  process.stdout.write(JSON.stringify(event) + "\n");
}

// Baileys' default pino logger writes straight to stdout, which is also
// this bridge's protocol channel — an internal log line would look like a
// malformed protocol message to the Rust side. A no-op logger keeps stdout
// exclusively for the newline-JSON protocol above.
const silentLogger = (() => {
  const noop = () => {};
  const logger = { trace: noop, debug: noop, info: noop, warn: noop, error: noop, fatal: noop, level: "silent" };
  logger.child = () => logger;
  return logger;
})();

let sock = null;

async function start() {
  const { state, saveCreds } = await useMultiFileAuthState(sessionDir);
  sock = makeWASocket({
    auth: state,
    printQRInTerminal: false,
    syncFullHistory: false,
    logger: silentLogger,
  });

  sock.ev.on("creds.update", saveCreds);

  sock.ev.on("connection.update", async (update) => {
    const { connection, lastDisconnect, qr } = update;
    if (qr) {
      try {
        const dataUrl = await QRCode.toDataURL(qr, { margin: 1, scale: 6 });
        emit({ type: "qr", dataUrl });
      } catch (error) {
        emit({ type: "error", message: `Failed to render QR: ${error.message}` });
      }
    }
    if (connection === "open") {
      emit({ type: "connected", jid: sock?.user?.id || null });
    }
    if (connection === "close") {
      const statusCode = lastDisconnect?.error?.output?.statusCode;
      const loggedOut = statusCode === DisconnectReason.loggedOut;
      emit({ type: "disconnected", reason: loggedOut ? "logged_out" : String(statusCode || "unknown") });
      if (loggedOut) {
        process.exit(0);
      } else {
        start().catch((error) => emit({ type: "error", message: `Reconnect failed: ${error.message}` }));
      }
    }
  });

  sock.ev.on("messages.upsert", ({ messages, type }) => {
    if (type !== "notify") return;
    for (const m of messages) {
      if (m.key?.fromMe) continue;
      const jid = m.key?.remoteJid || "";
      // Personal-number replies only for v1 — group and broadcast chats are
      // skipped so a family/group chat never gets an unsolicited AI reply.
      if (!jid || jid.endsWith("@g.us") || jid.endsWith("@broadcast")) continue;
      const text = m.message?.conversation ?? m.message?.extendedTextMessage?.text ?? "";
      if (!text.trim()) continue;
      emit({
        type: "message",
        chatId: jid,
        fromName: m.pushName || "",
        text,
        messageId: m.key?.id || "",
        timestamp: Number(m.messageTimestamp) || Math.floor(Date.now() / 1000),
      });
    }
  });
}

const rl = readline.createInterface({ input: process.stdin });
rl.on("line", async (line) => {
  const trimmed = line.trim();
  if (!trimmed) return;
  let command;
  try {
    command = JSON.parse(trimmed);
  } catch {
    return;
  }
  // Shutdown must work even while the socket is still starting. Rust uses
  // this to clean up a helper that did not complete its ready handshake.
  if (command.cmd === "shutdown") {
    process.exit(0);
  }
  if (command.cmd === "logout" && !sock) {
    process.exit(0);
  }
  if (!sock) {
    emit({ type: "error", message: "Not connected yet", requestId: command.requestId });
    return;
  }
  try {
    if (command.cmd === "send") {
      const sent = await sock.sendMessage(command.chatId, { text: command.text });
      emit({ type: "sent", chatId: command.chatId, messageId: sent?.key?.id || "", requestId: command.requestId });
    } else if (command.cmd === "edit") {
      const key = { remoteJid: command.chatId, id: command.messageId, fromMe: true };
      await sock.sendMessage(command.chatId, { text: command.text, edit: key });
      emit({ type: "edited", chatId: command.chatId, requestId: command.requestId });
    } else if (command.cmd === "logout") {
      await sock.logout();
      process.exit(0);
    }
  } catch (error) {
    emit({ type: "error", message: error.message || String(error), requestId: command.requestId });
  }
});

// Do not claim readiness until auth state was loaded, Baileys imported and
// the socket/listeners were constructed. The desktop process waits for this
// handshake, so missing production dependencies and startup failures are
// reported to the user instead of looking like a successful connection.
start()
  .then(() => emit({ type: "ready" }))
  .catch((error) => {
    emit({ type: "error", message: `Failed to start: ${error.message}` });
    process.exit(1);
  });
