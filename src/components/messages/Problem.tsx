import { invoke } from "@tauri-apps/api/core";
import { useState, type ReactNode } from "react";
import { t } from "../../i18n";
import TurtleMood from "../brand/TurtleMood";

// One way to say something went wrong, everywhere (design 09, approved
// 2026-11-08). Five rules:
//   1. Say what happened, in plain words.
//   2. Say what is safe (your message, your chats, your files).
//   3. One way out, as a button.
//   4. One problem, one message (not four versions of "not enough memory").
//   5. The raw text only under Details, with a copy for support.

export type ProblemTone = "error" | "warn" | "info";

export default function Problem({
  tone = "error",
  title,
  text,
  actions,
  detail,
}: {
  tone?: ProblemTone;
  title: string;
  text: string;
  actions?: ReactNode;
  detail?: string;
}) {
  const color = tone === "error" ? "var(--m-tangerine)" : tone === "warn" ? "var(--m-jasmine)" : "var(--m-wisteria)";
  return (
    <div
      className="flex w-full max-w-[620px] gap-3.5 rounded-[16px] border px-4 py-3.5 animate-fade-up"
      style={{
        background: `color-mix(in srgb, ${color} 12%, var(--surface-card))`,
        borderColor: `color-mix(in srgb, ${color} 40%, transparent)`,
      }}
      role={tone === "error" ? "alert" : "status"}
    >
      <div className="w-[58px] flex-none">
        <TurtleMood mood={tone === "info" ? "calm" : "sad"} width={58} />
      </div>
      <div className="min-w-0 flex-1">
        <h3 className="m-0 text-[17px] leading-snug text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
          {title}
        </h3>
        <p className="mt-1 text-[13.5px] leading-snug text-ink-soft">{text}</p>
        {(actions || detail) && (
          <div className="mt-2.5 flex flex-wrap items-center gap-2">
            {actions}
            {detail && <Details text={detail} />}
          </div>
        )}
      </div>
    </div>
  );
}

export function ProblemButton({ children, onClick, main }: { children: ReactNode; onClick: () => void; main?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      className={
        "cursor-pointer rounded-[10px] px-3 py-1.5 text-[12.5px] " +
        (main ? "border-0 bg-ink-rich text-white" : "border border-[var(--border)] bg-[var(--surface-card)] text-ink")
      }
    >
      {children}
    </button>
  );
}

function Details({ text }: { text: string }) {
  const [open, setOpen] = useState(false);
  const [copied, setCopied] = useState(false);
  return (
    <span className="text-[11.5px] text-ink-faint">
      <button type="button" onClick={() => setOpen((o) => !o)} className="cursor-pointer border-0 bg-transparent p-0 text-[11.5px] text-ink-faint underline underline-offset-2">
        {t("Details")}
      </button>
      {open && (
        <span className="mt-1.5 block break-words rounded-lg bg-[var(--surface-sunken)] px-2.5 py-1.5 font-mono text-[11px] text-ink-soft">
          {text}{" "}
          <button
            type="button"
            onClick={() => {
              void navigator.clipboard?.writeText(text).then(() => {
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1800);
              });
            }}
            className="cursor-pointer border-0 bg-transparent p-0 font-sans text-[11px] text-ink-soft underline"
          >
            {copied ? t("Copied") : t("Copy for support")}
          </button>
        </span>
      )}
    </span>
  );
}

export type ChatErrorKind = "no-engine" | "memory" | "too-long" | "crash" | "other";

/** What a failed answer was, from the backend's raw text. One problem, one
 *  message: the four "not enough memory" variants all land on "memory". */
export function chatErrorKind(raw: string): ChatErrorKind {
  const text = raw.toLowerCase();
  if (text.includes("no model file found") || text.includes("no engine") || text.includes("model not found")) return "no-engine";
  if (
    text.includes("not enough free memory") ||
    text.includes("not enough memory") ||
    text.includes("out of memory") ||
    text.includes("outofdevicememory") ||
    text.includes("memory allocation") ||
    text.includes("failed to allocate")
  )
    return "memory";
  if (text.includes("prompt is too long") || text.includes("too long for")) return "too-long";
  if (text.includes("crashed unexpectedly") || text.includes("panicked")) return "crash";
  return "other";
}

/** A failed answer in the chat, in place of "Error: <raw text>". */
export function ChatProblem({
  raw,
  onRetry,
  onEngines,
  onNewChat,
}: {
  raw: string;
  onRetry?: () => void;
  onEngines?: () => void;
  onNewChat?: () => void;
}) {
  const kind = chatErrorKind(raw);
  if (kind === "no-engine") {
    return (
      <Problem
        tone="warn"
        title={t("GreenCube needs its engine first")}
        text={t("The engine is the part that writes the answers. It's a one-time download, then everything works offline.")}
        actions={onEngines && <ProblemButton main onClick={onEngines}>{t("Get the engine")}</ProblemButton>}
        detail={raw}
      />
    );
  }
  if (kind === "memory") {
    return (
      <Problem
        tone="warn"
        title={t("Your PC is short on free memory")}
        text={t("Other apps are using most of it. Close a few and try again, or use a lighter engine for now. Your message is still here.")}
        actions={
          <>
            {onRetry && <ProblemButton main onClick={onRetry}>{t("Try again")}</ProblemButton>}
            {onEngines && <ProblemButton onClick={onEngines}>{t("Use a lighter engine")}</ProblemButton>}
            <ProblemButton onClick={() => void invoke("open_memory_monitor").catch(() => {})}>
              {t("Show me what's using memory")}
            </ProblemButton>
          </>
        }
        detail={raw}
      />
    );
  }
  if (kind === "too-long") {
    return (
      <Problem
        tone="warn"
        title={t("That's more than the engine can read at once")}
        text={t("This chat, with what's attached, has grown too long. A new chat starts fresh; attach only the part you need.")}
        actions={onNewChat && <ProblemButton main onClick={onNewChat}>{t("Start a new chat")}</ProblemButton>}
        detail={raw}
      />
    );
  }
  return (
    <Problem
      title={kind === "crash" ? t("Something broke on our side") : t("That answer didn't come through")}
      text={
        kind === "crash"
          ? t("Your chats are safe. Trying again usually works; if it keeps happening, send us the logs from Settings > Help.")
          : t("Something stopped it this time. Your message is still here.")
      }
      actions={onRetry && <ProblemButton main onClick={onRetry}>{t("Try again")}</ProblemButton>}
      detail={raw}
    />
  );
}
