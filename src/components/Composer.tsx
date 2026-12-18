import { useEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react";
import { ArrowUp, Square, Plus, Mic, LoaderCircle } from "lucide-react";
import { t } from "../i18n";
import { MAX_RECORDING_SECONDS, heardSpeech, startRecording, transcribe, type Recording } from "../lib/voice";

// The chat composer — claude.ai shape: a quiet white card with the textarea on
// top and one compact control bar underneath ("+" attach left; mode controls
// and send on the right). Shared by the home view and the in-conversation view
// so they can never drift apart. Extra controls slot in via leadingActions /
// trailingActions. `large` is the home hero variant — roomier, the centerpiece.

interface ComposerProps {
  value: string;
  onChange: (v: string) => void;
  onSubmit: () => void;
  onStop?: () => void;

  /** Disables the whole composer, textarea included (e.g. agent running). */
  disabled?: boolean;
  /** Disables only the attach button (files can't be ingested mid-stream,
      but typing the next message stays live). */
  attachDisabled?: boolean;
  /** Switches the right-side button between Send and Stop. */
  streaming?: boolean;
  /** Send button disabled state (e.g. empty input). Distinct from `disabled`. */
  sendDisabled?: boolean;

  placeholder?: string;

  /** Home hero variant: bigger type, taller field, softer radius. */
  large?: boolean;

  /** If provided, shows the "+" attach button on the left of the control bar. */
  onAttachFiles?: () => void;

  /** Controls rendered in the bottom bar after attach, before the spacer. */
  leadingActions?: ReactNode;
  /** Controls rendered in the bottom bar after the spacer, before send. */
  trailingActions?: ReactNode;

  /** Claude-style long-paste: very long pasted text becomes an attachment chip
      instead of flooding the field. Called with the pasted text. */
  onPasteLongText?: (text: string) => void;

  /** Files pasted from the clipboard - a screenshot, or a copied image. Takes
      the same path as dropping or attaching them. */
  onPasteFiles?: (files: File[]) => void;

  /** Shows the mic: speak, and what was said is written into the box, on this PC. */
  voice?: boolean;
}

/** Pastes longer than this leave the textarea and become an attachment. */
const LONG_PASTE_CHARS = 2_500;

export default function Composer({
  value,
  onChange,
  onSubmit,
  onStop,
  disabled,
  attachDisabled,
  streaming,
  sendDisabled,
  placeholder,
  large,
  onAttachFiles,
  leadingActions,
  trailingActions,
  onPasteLongText,
  onPasteFiles,
  voice,
}: ComposerProps) {
  const textareaRef = useRef<HTMLTextAreaElement>(null);
  // What was said joins whatever is in the box by then (typing goes on while it is written down).
  const valueRef = useRef(value);
  valueRef.current = value;
  // Callers pass a new function on every render; the window-wide listener
  // below reads the latest one instead of being added again each time.
  const pasteFilesRef = useRef(onPasteFiles);
  pasteFilesRef.current = onPasteFiles;
  const takesFiles = !!onPasteFiles;

  // Auto-resize: grow with content up to a cap, then scroll.
  const minHeight = large ? 88 : 44;
  useEffect(() => {
    const el = textareaRef.current;
    if (!el) return;
    const fit = () => {
      el.style.height = "auto";
      el.style.height = `${Math.max(minHeight, Math.min(el.scrollHeight, 190))}px`;
    };
    fit();
    window.addEventListener("resize", fit);
    return () => window.removeEventListener("resize", fit);
  }, [value, minHeight]);

  // Ctrl+V works wherever the person is in the window, not only with the
  // cursor in the box: a screenshot pasted while looking at the chat lands
  // here. A paste into another text field is left to that field.
  useEffect(() => {
    if (!takesFiles || disabled || attachDisabled) return;
    const onPaste = (e: ClipboardEvent) => {
      const box = textareaRef.current;
      if (e.defaultPrevented || !box || box.offsetParent === null) return;
      const target = e.target as HTMLElement | null;
      if (target?.closest("input, textarea, [contenteditable='true']")) return;
      const pasted = filesOnClipboard(e.clipboardData);
      if (pasted.length === 0) return;
      e.preventDefault();
      pasteFilesRef.current?.(pasted);
      box.focus();
    };
    document.addEventListener("paste", onPaste);
    return () => document.removeEventListener("paste", onPaste);
  }, [takesFiles, disabled, attachDisabled]);

  function handleKeyDown(e: KeyboardEvent<HTMLTextAreaElement>) {
    if (e.key === "Enter" && !e.shiftKey) {
      e.preventDefault();
      if (!sendDisabled) onSubmit();
    }
  }

  return (
    <div
      className={`gc-composer flex cursor-text flex-col border bg-[var(--surface-card)] transition-[border-color,box-shadow,transform] duration-base ease-spring border-[rgba(126,138,90,0.34)] focus-within:-translate-y-px focus-within:border-[var(--accent)] focus-within:shadow-[0_0_0_3px_var(--accent-tint),0_4px_16px_rgba(0,0,0,0.06)] ${
        large ? "rounded-[28px] px-5 pb-3 pt-4" : "rounded-[22px] px-3.5 pb-2.5 pt-3"
      }`}
      style={{ boxShadow: "0 1px 2px rgba(0,0,0,0.03), 0 2px 10px rgba(0,0,0,0.04)" }}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest("button")) return;
        e.currentTarget.querySelector("textarea")?.focus();
      }}
    >
      <textarea
        ref={textareaRef}
        rows={1}
        value={value}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={handleKeyDown}
        onPaste={(e) => {
          if (onPasteFiles) {
            const pasted = filesOnClipboard(e.clipboardData);
            if (pasted.length > 0) {
              e.preventDefault();
              onPasteFiles(pasted);
              return;
            }
          }
          if (!onPasteLongText) return;
          const text = e.clipboardData?.getData("text/plain") ?? "";
          if (text.length >= LONG_PASTE_CHARS) {
            e.preventDefault();
            onPasteLongText(text);
          }
        }}
        disabled={disabled}
        placeholder={placeholder}
        aria-label={t("Message GreenCube")}
        className={`no-scrollbar block max-h-[190px] w-full resize-none overflow-y-auto border-0 bg-transparent px-1.5 pt-0.5 text-ink outline-none placeholder:text-ink-faint disabled:opacity-50 ${
          large ? "text-[16.5px] leading-7" : "text-[15px] leading-6"
        }`}
      />

      <div className={`flex items-center gap-3 ${large ? "mt-2" : "mt-1.5"}`}>
        {onAttachFiles && (
          <AttachButton onClick={onAttachFiles} disabled={disabled || attachDisabled} />
        )}
        {leadingActions}

        <div className="flex-1" />

        {trailingActions}
        {voice && (
          <MicButton
            disabled={disabled || streaming}
            onText={(text) => {
              const now = valueRef.current;
              onChange(now.trim() ? `${now.trimEnd()} ${text}` : text);
              textareaRef.current?.focus();
            }}
          />
        )}
        <MorphSendButton
          streaming={!!streaming}
          onSubmit={onSubmit}
          onStop={onStop}
          sendDisabled={sendDisabled ?? false}
        />
      </div>
    </div>
  );
}

// The plus twists a quarter-turn and fills warm as you reach for it.
function AttachButton({ onClick, disabled }: { onClick: () => void; disabled?: boolean }) {
  return (
    <button
      type="button"
      onClick={onClick}
      disabled={disabled}
      title={t("Attach files")}
      aria-label={t("Attach files")}
      className="group flex h-[30px] w-[30px] shrink-0 cursor-pointer items-center justify-center rounded-full border border-[var(--hairline)] bg-transparent text-ink-soft transition-all duration-base ease-spring hover:scale-110 hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink active:scale-90 disabled:opacity-40"
    >
      <Plus
        size={16}
        strokeWidth={2}
        className="transition-transform duration-base ease-spring group-hover:rotate-90"
      />
    </button>
  );
}

// The mic: click to talk, click again and what was said is written into the box by the model's
// own ears on this PC. Esc while talking throws the recording away.
function MicButton({ disabled, onText }: { disabled?: boolean; onText: (text: string) => void }) {
  const [state, setState] = useState<"idle" | "talking" | "writing">("idle");
  const [seconds, setSeconds] = useState(0);
  const [note, setNote] = useState<string | null>(null);
  const recording = useRef<Recording | null>(null);
  const noteTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined);

  const tell = (message: string) => {
    setNote(message);
    clearTimeout(noteTimer.current);
    noteTimer.current = setTimeout(() => setNote(null), 5000);
  };
  const finish = async () => {
    const current = recording.current;
    if (!current) return;
    recording.current = null;
    setState("writing");
    try {
      const samples = await current.stop();
      if (!heardSpeech(samples)) {
        tell(t("Nothing was heard. Try again a little closer to the mic."));
        return;
      }
      const text = await transcribe(samples);
      if (text) onText(text);
      else tell(t("Nothing was heard. Try again a little closer to the mic."));
    } catch (error) {
      tell(String(error).replace(/^Error:\s*/, ""));
    } finally {
      setState("idle");
    }
  };
  const finishRef = useRef(finish);
  finishRef.current = finish;

  useEffect(() => {
    if (state !== "talking") return;
    const started = Date.now();
    const timer = setInterval(() => {
      const elapsed = Math.floor((Date.now() - started) / 1000);
      setSeconds(elapsed);
      if (elapsed >= MAX_RECORDING_SECONDS) void finishRef.current();
    }, 250);
    const onKey = (event: globalThis.KeyboardEvent) => {
      if (event.key !== "Escape") return;
      recording.current?.cancel();
      recording.current = null;
      setState("idle");
    };
    window.addEventListener("keydown", onKey);
    return () => {
      clearInterval(timer);
      window.removeEventListener("keydown", onKey);
    };
  }, [state]);
  useEffect(() => () => {
    recording.current?.cancel();
    clearTimeout(noteTimer.current);
  }, []);

  const begin = async () => {
    try {
      recording.current = await startRecording();
      setSeconds(0);
      setState("talking");
    } catch {
      tell(t("GreenCube can't use the microphone. In Windows Settings, open Privacy & security, then Microphone, and let apps use it."));
    }
  };

  const label =
    state === "talking" ? t("Stop and write it down") : state === "writing" ? t("Writing down what you said…") : t("Talk instead of typing");
  return (
    <span className="relative flex shrink-0 items-center">
      {note && (
        <span role="status" className="absolute bottom-[calc(100%+8px)] right-0 z-10 w-[260px] rounded-lg border border-[var(--hairline)] bg-[var(--surface-card)] px-3 py-2 text-left text-[12.5px] leading-snug text-ink-soft shadow-[var(--shadow-md)]">
          {note}
        </span>
      )}
      <button
        type="button"
        onClick={() => void (state === "talking" ? finish() : state === "idle" ? begin() : undefined)}
        disabled={(disabled && state === "idle") || state === "writing"}
        title={label}
        aria-label={label}
        aria-pressed={state === "talking"}
        className={`flex h-[30px] shrink-0 cursor-pointer items-center justify-center gap-1.5 rounded-full border transition-all duration-base ease-spring disabled:cursor-default disabled:opacity-40 ${
          state === "talking"
            ? "border-transparent bg-[#C42B1C] px-2.5 text-white"
            : "w-[30px] border-[var(--hairline)] bg-transparent text-ink-soft hover:scale-110 hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink active:scale-90"
        }`}
      >
        {state === "writing" ? (
          <LoaderCircle size={15} strokeWidth={2} className="animate-spin" />
        ) : (
          <Mic size={15} strokeWidth={2} />
        )}
        {state === "talking" && (
          <span className="text-[12px] font-medium tabular-nums">
            {Math.floor(seconds / 60)}:{String(seconds % 60).padStart(2, "0")}
          </span>
        )}
      </button>
    </span>
  );
}

// One button, two states: the send arrow melts into the stop square and back.
// Same ink fill throughout so the morph reads as one object changing its mind.
export function MorphSendButton({
  streaming,
  onSubmit,
  onStop,
  sendDisabled,
}: {
  streaming: boolean;
  onSubmit: () => void;
  onStop?: () => void;
  sendDisabled: boolean;
}) {
  const disabled = !streaming && sendDisabled;
  // Pop the button awake the instant the message becomes sendable (disabled →
  // enabled). Tracks the previous disabled state so it fires on the transition,
  // not on every render.
  const [justReady, setJustReady] = useState(false);
  const prevDisabled = useRef(disabled);
  useEffect(() => {
    if (prevDisabled.current && !disabled && !streaming) {
      setJustReady(true);
      const t = setTimeout(() => setJustReady(false), 380);
      prevDisabled.current = disabled;
      return () => clearTimeout(t);
    }
    prevDisabled.current = disabled;
  }, [disabled, streaming]);
  return (
    <button
      type="button"
      onClick={() => (streaming ? onStop?.() : onSubmit())}
      disabled={disabled}
      aria-label={streaming ? t("Stop generating") : t("Send message")}
      className={`relative flex h-[30px] w-[30px] shrink-0 cursor-pointer items-center justify-center rounded-lg border-0 transition-all duration-base ease-spring hover:-translate-y-px hover:scale-105 hover:brightness-110 active:translate-y-0 active:scale-90 disabled:cursor-default disabled:hover:translate-y-0 disabled:hover:scale-100 disabled:hover:brightness-100 ${
        justReady ? "gc-send-pop" : ""
      }`}
      style={{
        // Dark mode flips --ink-rich to the light text colour, so the arrow and the stop square take the page's dark
        // ink (--gc-on-ink): a white square on a near-white button was what showed (Hector, 7 Dec). Light mode: white.
        backgroundColor: disabled ? "var(--gc-send-off, rgba(31, 27, 22, 0.20))" : "var(--ink-rich)",
        color: "var(--gc-on-ink, #FFFFFF)",
        boxShadow: disabled ? "none" : "0 1px 2px rgba(0,0,0,0.12)",
      }}
    >
      <ArrowUp
        size={16}
        strokeWidth={2.4}
        className="absolute transition-all duration-base ease-spring"
        style={{
          opacity: streaming ? 0 : 1,
          transform: streaming ? "scale(0.4) rotate(90deg)" : "scale(1) rotate(0deg)",
        }}
      />
      <Square
        size={10}
        fill="currentColor"
        className="absolute transition-all duration-base ease-spring"
        style={{
          opacity: streaming ? 1 : 0,
          transform: streaming ? "scale(1) rotate(0deg)" : "scale(0.4) rotate(-90deg)",
        }}
      />
    </button>
  );
}

/** The files on a paste: a screenshot, or an image copied from anywhere. Some
    copies list the image only as a clipboard item, not in `files`. It usually
    arrives unnamed ("image.png"), so it gets a name people will recognise in
    the attachment chip. */
function filesOnClipboard(data: DataTransfer | null): File[] {
  if (!data) return [];
  let files = Array.from(data.files ?? []);
  if (files.length === 0) {
    files = Array.from(data.items ?? [])
      .filter((item) => item.kind === "file")
      .map((item) => item.getAsFile())
      .filter((file): file is File => file !== null);
  }
  const stamp = new Date().toISOString().slice(0, 19).replace(/[:T]/g, "-");
  return files.map((file, index) => {
    if (file.name && file.name !== "image.png") return file;
    const extension = (file.type.split("/")[1] || "png").replace("jpeg", "jpg");
    return new File([file], `pasted-${stamp}${index ? `-${index + 1}` : ""}.${extension}`, { type: file.type });
  });
}
