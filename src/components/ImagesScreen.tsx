import { useEffect, useRef, useState, type CSSProperties } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { ArrowLeft, FolderOpen, Images, Plus, Square, RectangleHorizontal, RectangleVertical, Trash2 } from "lucide-react";
import { MorphSendButton } from "./Composer";
import { t, msg } from "../i18n";
import TurtlePainter from "./brand/TurtlePainter";

// Making pictures, and the Library of every picture made. The engine runs in
// its own process (image_gen.rs), so leaving this screen does not stop a
// picture: coming back asks the backend whether one is still being made.

interface ImageStatus {
  engine_ready: boolean;
  models_ready: boolean;
  missing_bytes: number;
  machine_can_fit: boolean;
  total_gb: number;
  min_total_gb: number;
  can_fit: boolean;
  tight: boolean;
  free_gb: number;
  needed_gb: number;
  estimated_seconds: number;
  busy: boolean;
}

interface ImageRecord {
  path: string;
  prompt: string;
  width: number;
  height: number;
  created_ms: number;
}

interface ImageProgress {
  stage: "starting" | "loading" | "drawing" | "finishing";
  step: number;
  steps: number;
}

interface ImageDone {
  ok: boolean;
  path: string | null;
  error: string | null;
  seconds: number;
}

// The model files, in download order. Progress events carry only the current
// file's bytes; its total tells which file it is, so the bar can show the
// whole download rather than restarting three times.
const IMAGE_FILE_SIZES = [3_864_250_304, 2_497_281_120, 335_304_388];
const IMAGE_TOTAL_BYTES = IMAGE_FILE_SIZES.reduce((a, b) => a + b, 0);

// The picture download keeps going when they leave this screen (design 08).
// Remembered here, outside the screen, so coming back shows the bar where it
// is instead of a fresh Download button.
const downloadInFlight: { bytes: number | null } = { bytes: null };

const SIZES = [
  { id: "square", label: "Square", width: 512, height: 512, icon: <Square size={12} strokeWidth={2} /> },
  { id: "wide", label: "Wide", width: 768, height: 512, icon: <RectangleHorizontal size={12} strokeWidth={2} /> },
  { id: "tall", label: "Tall", width: 512, height: 768, icon: <RectangleVertical size={12} strokeWidth={2} /> },
] as const;
type SizeId = (typeof SIZES)[number]["id"];

// Ideas shown in turn as the example in the empty box.
const NEW_PICTURE_IDEAS = [
  "A red fox asleep in the snow, soft morning light",
  "A cosy desk at night with a lamp, books and a cup of tea, watercolour",
  "A turtle skateboarding through a neon city, comic style",
  "A mountain lake at sunrise, wide photo",
  "A tiny island with a lighthouse, 3D render",
  "A robot watering plants in a greenhouse, pencil sketch",
  "A bowl of ramen on a wooden table, close-up photo",
  "A medieval castle on a cliff in a storm, oil painting",
  "An astronaut reading in a hammock on the Moon",
  "A street market in Marrakesh at dusk, warm colours",
];

const STAGE_TEXT: Record<ImageProgress["stage"], string> = {
  starting: msg("Starting…"),
  loading: msg("Getting ready…"),
  drawing: msg("Drawing"),
  finishing: msg("Finishing…"),
};

export function formatWait(seconds: number): string {
  if (seconds < 90) return t("about a minute");
  return t("about {count} minutes", { count: Math.round(seconds / 60) });
}

function gb(bytes: number): string {
  if (bytes < 100 * 1024 * 1024) {
    return `${Math.max(1, Math.round(bytes / (1024 * 1024)))} MB`;
  }
  return `${(bytes / 1_073_741_824).toFixed(1)} GB`;
}

export default function ImagesScreen({
  onClose,
  initialDraft = "",
  onInitialDraftConsumed,
}: {
  onClose: () => void;
  initialDraft?: string;
  onInitialDraftConsumed?: () => void;
}) {
  const [status, setStatus] = useState<ImageStatus | null>(null);
  const [prompt, setPrompt] = useState("");
  // The example in the empty box rotates through ideas (Hector, 2026-10-16);
  // Tab takes the one showing.
  const [ideaTurn, setIdeaTurn] = useState(() => Math.floor(Math.random() * 100));
  // What is being drawn right now, shown as the newest turn of the chat.
  const [makingPrompt, setMakingPrompt] = useState<string | null>(null);
  const [showLibrary, setShowLibrary] = useState(false);
  // Like a new chat (Hector, 2026-10-17): Images opens blank and shows only
  // the pictures made since; every earlier one is in the Library.
  const [session, setSession] = useState<{ path: string; prompt: string }[]>([]);
  const askedRef = useRef("");
  const feedRef = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<SizeId>("square");
  const [progress, setProgress] = useState<ImageProgress | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [library, setLibrary] = useState<ImageRecord[]>([]);
  const [openPath, setOpenPath] = useState<string | null>(null);
  const [downloaded, setDownloadedState] = useState<number | null>(() => downloadInFlight.bytes);
  const setDownloaded = (bytes: number | null) => {
    downloadInFlight.bytes = bytes;
    setDownloadedState(bytes);
  };
  // A download that stopped: said plainly, with Try again; raw text under Details.
  const [downloadProblem, setDownloadProblem] = useState<string | null>(null);
  const [startedAt, setStartedAt] = useState<number | null>(null);
  const [, setTick] = useState(0);
  const promptRef = useRef<HTMLTextAreaElement>(null);

  const busy = status?.busy || progress !== null;

  function refreshStatus() {
    invoke<ImageStatus>("image_status")
      .then((s) => {
        setStatus(s);
        if (s.busy) setProgress((p) => p ?? { stage: "starting", step: 0, steps: 8 });
      })
      .catch((e) => console.error("image_status failed:", e));
  }

  function refreshLibrary() {
    invoke<ImageRecord[]>("list_images")
      .then(setLibrary)
      .catch((e) => console.error("list_images failed:", e));
  }

  useEffect(() => {
    refreshStatus();
    refreshLibrary();
  }, []);

  // A request carried over from the chat's "open it in Images?" offer.
  useEffect(() => {
    if (!initialDraft) return;
    setPrompt(initialDraft);
    onInitialDraftConsumed?.();
    requestAnimationFrame(() => promptRef.current?.focus());
  }, [initialDraft, onInitialDraftConsumed]);

  useEffect(() => {
    const unsubs: Array<() => void> = [];
    listen<ImageProgress>("image-progress", (event) => {
      setProgress(event.payload);
    }).then((fn) => unsubs.push(fn));
    listen<ImageDone>("image-done", (event) => {
      setProgress(null);
      setStartedAt(null);
      setMakingPrompt(null);
      if (event.payload.ok && event.payload.path) {
        setError(null);
        const made = { path: event.payload.path, prompt: askedRef.current };
        setSession((list) => (list.some((p) => p.path === made.path) ? list : [...list, made]));
      } else if (event.payload.error && event.payload.error !== "Stopped.") {
        setError(event.payload.error);
      }
      refreshStatus();
      refreshLibrary();
    }).then((fn) => unsubs.push(fn));
    listen<{ model_id: string; downloaded_bytes: number; total_bytes: number }>("download-progress", (event) => {
      if (event.payload.model_id !== "image-engine") return;
      const index = IMAGE_FILE_SIZES.findIndex((s) => Math.abs(s - event.payload.total_bytes) < 1024 * 1024);
      const before = index > 0 ? IMAGE_FILE_SIZES.slice(0, index).reduce((a, b) => a + b, 0) : 0;
      setDownloaded(before + event.payload.downloaded_bytes);
    }).then((fn) => unsubs.push(fn));
    listen<{ ok: boolean; error: string | null }>("image-download-done", (event) => {
      setDownloaded(null);
      if (!event.payload.ok) setDownloadProblem(event.payload.error ?? "");
      refreshStatus();
    }).then((fn) => unsubs.push(fn));
    return () => unsubs.forEach((fn) => fn());
  }, []);

  // A clock for the elapsed time while a picture is being made.
  useEffect(() => {
    if (!busy) return;
    const timer = setInterval(() => setTick((t) => t + 1), 1000);
    return () => clearInterval(timer);
  }, [busy]);

  useEffect(() => {
    function onKey(e: KeyboardEvent) {
      if (e.key !== "Escape") return;
      if (openPath) setOpenPath(null);
      else if (showLibrary) setShowLibrary(false);
      else onClose();
    }
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [openPath, showLibrary, onClose]);

  // A new idea in the empty box every few seconds.
  useEffect(() => {
    if (prompt) return;
    const timer = setInterval(() => setIdeaTurn((n) => n + 1), 3500);
    return () => clearInterval(timer);
  }, [prompt]);

  // Like a chat: the newest picture (or the one being drawn) is in view.
  useEffect(() => {
    const feed = feedRef.current;
    if (feed) feed.scrollTo({ top: feed.scrollHeight, behavior: "smooth" });
  }, [session.length, makingPrompt, openPath, showLibrary]);

  function startNew() {
    setSession([]);
    setError(null);
    setPrompt("");
    requestAnimationFrame(() => promptRef.current?.focus());
  }

  async function generate() {
    const text = prompt.trim();
    if (!text || busy) return;
    const chosen = SIZES.find((s) => s.id === size)!;
    setError(null);
    // Like a chat: the words move up into the conversation and the box clears.
    setMakingPrompt(text);
    askedRef.current = text;
    setPrompt("");
    try {
      await invoke("generate_image", {
        prompt: text,
        width: chosen.width,
        height: chosen.height,
        startFrom: null,
      });
      setStartedAt(Date.now());
      setProgress({ stage: "starting", step: 0, steps: 8 });
    } catch (e) {
      setMakingPrompt(null);
      setPrompt(text);
      setError(String(e));
      refreshStatus();
    }
  }

  async function startDownload() {
    setError(null);
    setDownloadProblem(null);
    setDownloaded(Math.max(0, IMAGE_TOTAL_BYTES - (status?.missing_bytes ?? IMAGE_TOTAL_BYTES)));
    try {
      await invoke("download_image_models");
    } catch (e) {
      setDownloaded(null);
      setDownloadProblem(String(e));
    }
  }

  async function remove(path: string) {
    try {
      await invoke("delete_image", { path });
      setLibrary((list) => list.filter((r) => r.path !== path));
      setSession((list) => list.filter((p) => p.path !== path));
      if (openPath === path) setOpenPath(null);
    } catch (e) {
      setError(String(e));
    }
  }

  const chosenSize = SIZES.find((s) => s.id === size)!;
  // Time grows with the number of pixels; the estimate is for a square.
  const estimate = status
    ? Math.round((status.estimated_seconds * chosenSize.width * chosenSize.height) / (512 * 512))
    : 0;
  const elapsed = startedAt ? Math.floor((Date.now() - startedAt) / 1000) : null;

  const opened = openPath ? library.find((r) => r.path === openPath) : null;
  if (opened) {
    return (
      <div className="gc-images-theme flex h-full flex-col bg-cream">
        <div className="flex items-center gap-3 px-8 pt-7 pb-4">
          <button
            type="button"
            onClick={() => setOpenPath(null)}
            className="flex items-center gap-1.5 rounded-lg border-0 bg-transparent px-2 py-1 text-[13px] text-ink-soft cursor-pointer transition-colors hover:text-ink"
          >
            <ArrowLeft size={15} strokeWidth={2} />
            {t("All pictures")}
          </button>
          <div className="flex-1" />
          <button
            type="button"
            onClick={() => invoke("reveal_export_file", { path: opened.path }).catch((e) => setError(String(e)))}
            className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
          >
            <FolderOpen size={13} strokeWidth={2} />
            {t("Show in folder")}
          </button>
          <button
            type="button"
            onClick={() => remove(opened.path)}
            className="flex items-center gap-1.5 rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] text-ink-soft transition-colors hover:border-[var(--danger,#b4553f)] hover:text-ink"
          >
            <Trash2 size={13} strokeWidth={2} />
            {t("Delete")}
          </button>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-8 pb-8">
          <div className="mx-auto flex max-w-[900px] flex-col items-center gap-4">
            <Picture path={opened.path} className="max-h-[70vh] w-auto rounded-2xl" />
            {opened.prompt && (
              <div className="max-w-[640px] text-center text-[14px] leading-relaxed text-ink-soft">
                {opened.prompt}
                <button
                  type="button"
                  onClick={() => {
                    setPrompt(opened.prompt);
                    setOpenPath(null);
                    requestAnimationFrame(() => promptRef.current?.focus());
                  }}
                  className="ml-2 border-0 bg-transparent p-0 text-[13px] text-[var(--accent-strong)] cursor-pointer hover:underline"
                >
                  {t("Use this description →")}
                </button>
              </div>
            )}
          </div>
        </div>
      </div>
    );
  }

  const idea = NEW_PICTURE_IDEAS[ideaTurn % NEW_PICTURE_IDEAS.length];
  // Like a chat (Hector, 2026-10-16): this visit's pictures as turns, oldest
  // first, the newest at the bottom beside the box.
  const feed = session;
  const progressBar = progress && (
    <ProgressBar
      fraction={
        progress.stage === "drawing"
          ? 0.1 + (0.8 * progress.step) / progress.steps
          : progress.stage === "finishing"
            ? 0.93
            : progress.stage === "loading"
              ? 0.05
              : 0.01
      }
      label={`${t(STAGE_TEXT[progress.stage])}${
        progress.stage === "drawing" ? ` — ${t("step {step} of {steps}", { step: progress.step, steps: progress.steps })}` : ""
      }${
        elapsed !== null
          ? ` · ${Math.floor(elapsed / 60)}:${String(elapsed % 60).padStart(2, "0")} (${t("usually {wait}", { wait: formatWait(estimate) })})`
          : ""
      }`}
    />
  );

  return (
    // Opaque cream: the screen covers the chat underneath. A chat of pictures
    // with the box at the bottom; the Library opens over it.
    <div className="gc-images-theme relative flex h-full flex-col bg-cream">
      <div className="flex items-center gap-3 px-8 pt-5 pb-2">
        <h1
          className="gc-halo gc-halo--bold text-[24px] text-ink"
          style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em", "--tint": "var(--m-tangerine)" } as CSSProperties}
        >
          {t("Images")}
        </h1>
        <div className="flex-1" />
        {(feed.length > 0 || error) && (
          <button
            type="button"
            onClick={startNew}
            disabled={busy}
            className="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-1.5 text-[12.5px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink disabled:cursor-default disabled:opacity-40"
          >
            <Plus size={14} strokeWidth={2} />
            {t("New")}
          </button>
        )}
        <button
          type="button"
          onClick={() => setShowLibrary(true)}
          className="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-1.5 text-[12.5px] text-ink-soft transition-colors hover:border-[var(--accent)] hover:text-ink"
        >
          <Images size={14} strokeWidth={2} />
          {t("Library")}{library.length > 0 ? ` · ${library.length}` : ""}
        </button>
      </div>

      <div ref={feedRef} className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-8">
        <div className="mx-auto flex min-h-full max-w-[680px] flex-col justify-end gap-6 py-6">
          {feed.length === 0 && !makingPrompt && (
            <div className="my-auto text-center text-[14px] leading-relaxed text-ink-soft">
              {t("Describe a picture below and GreenCube draws it here.")}
            </div>
          )}
          {feed.map((record) => (
            <div key={record.path} className="flex flex-col gap-2">
              {record.prompt && (
                <div
                  className="max-w-[75%] self-end rounded-[18px] px-4 py-2.5 text-[15px] leading-[1.6] text-ink"
                  style={{ backgroundColor: "var(--surface-sunken)" }}
                >
                  {record.prompt}
                </div>
              )}
              <button
                type="button"
                onClick={() => setOpenPath(record.path)}
                title={t("Open this picture")}
                className="self-start border-0 bg-transparent p-0 cursor-pointer"
              >
                <Picture path={record.path} className="max-h-[340px] w-auto rounded-2xl shadow-[var(--shadow-xs)]" lazy />
              </button>
            </div>
          ))}
          {makingPrompt && (
            <div className="flex flex-col gap-2">
              <div
                className="max-w-[75%] self-end rounded-[18px] px-4 py-2.5 text-[15px] leading-[1.6] text-ink"
                style={{ backgroundColor: "var(--surface-sunken)" }}
              >
                {makingPrompt}
              </div>
              <div className="flex w-full max-w-[560px] items-center gap-4 self-start">
                <div className="w-[104px] flex-none">
                  <TurtlePainter width={104} />
                </div>
                <div className="min-w-0 flex-1">
                  {progressBar}
                  <div className="mt-1.5 text-[12px] leading-snug text-ink-faint">
                    {t("The chat pauses while it draws, so the picture gets all of your PC's memory.")}
                  </div>
                </div>
              </div>
            </div>
          )}
          {error && <div className="text-[13px] leading-relaxed text-[var(--danger,#b4553f)]">{error}</div>}
        </div>
      </div>

      <div className="px-8 pb-5 pt-2">
        <div className="mx-auto max-w-[680px]">
          {status === null ? null : !status.engine_ready ? (
            <Notice
              title={t("Pictures aren't available in this install yet.")}
              body={t("The picture engine is missing. Installing the latest GreenCube should bring it back.")}
            />
          ) : !status.machine_can_fit ? (
            <Notice
              title={t("This computer doesn't have enough memory for pictures.")}
              body={t("Pictures need at least {need} GB of memory; this one has {have} GB. The chat can still explain things with a drawing: ask it to explain something \"with a drawing\".", {
                need: status.min_total_gb.toFixed(0),
                have: status.total_gb.toFixed(0),
              })}
            />
          ) : !status.models_ready ? (
            <div className="rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] px-6 py-5 shadow-[var(--shadow-xs)]">
              <div className="text-[17px] text-ink" style={{ fontFamily: "var(--serif)" }}>{t("Pictures need one download first")}</div>
              <div className="mt-1 text-[13.5px] leading-relaxed text-ink-soft">
                {t("It's a one-time download of {size}. After that, pictures are made on this computer: nothing you describe leaves it. Here, one picture takes {wait}, and the chat pauses while it draws.", { size: gb(IMAGE_TOTAL_BYTES), wait: formatWait(status.estimated_seconds) })}
              </div>
              {prompt.trim() && (
                <div className="mt-3 rounded-xl border border-[var(--border)] bg-[var(--surface-sunken)] px-3.5 py-2.5 text-[13px] text-ink-soft">
                  {t("Your picture is waiting:")} <span className="text-ink">“{prompt.trim()}”</span>
                  <div className="mt-0.5 text-[12px] text-ink-faint">{t("It's ready to draw as soon as the download finishes.")}</div>
                </div>
              )}
              {downloadProblem !== null && downloaded === null && (
                <div className="mt-3 text-[13px] leading-snug text-ink">
                  <b className="font-semibold">{t("The download stopped.")}</b> {t("Nothing is lost: it picks up where it left off.")}
                  {downloadProblem && (
                    <details className="mt-1 text-[11.5px] text-ink-soft">
                      <summary className="cursor-pointer">{t("Details")}</summary>
                      <div className="mt-1 break-words">{downloadProblem}</div>
                    </details>
                  )}
                </div>
              )}
              {downloaded === null ? (
                <button
                  type="button"
                  onClick={startDownload}
                  className="mt-4 h-8 cursor-pointer rounded-full border-0 bg-[var(--accent)] px-4 text-[12.5px] font-medium text-[var(--accent-contrast)] transition-[filter] hover:brightness-105 active:brightness-95"
                >
                  {downloadProblem !== null
                    ? t("Try again")
                    : status.missing_bytes < IMAGE_TOTAL_BYTES - 1024 * 1024
                      ? t("Finish the download ({size} left)", { size: gb(status.missing_bytes) })
                      : t("Download ({size})", { size: gb(IMAGE_TOTAL_BYTES) })}
                </button>
              ) : (
                <ProgressBar
                  fraction={downloaded / IMAGE_TOTAL_BYTES}
                  label={t("Downloading… {done} of {total}", { done: gb(downloaded), total: gb(IMAGE_TOTAL_BYTES) })}
                />
              )}
            </div>
          ) : (
            <div className="gc-image-composer rounded-2xl border px-4 pb-3 pt-3.5 shadow-[var(--shadow-xs)] transition-colors">
              <textarea
                ref={promptRef}
                autoFocus
                rows={2}
                value={prompt}
                disabled={busy}
                onChange={(e) => setPrompt(e.target.value)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" && !e.shiftKey) {
                    e.preventDefault();
                    generate();
                  } else if (e.key === "Tab" && !e.shiftKey && !prompt.trim()) {
                    // Tab takes the idea showing in the empty box.
                    e.preventDefault();
                    setPrompt(idea);
                  }
                }}
                placeholder={`${idea}…`}
                aria-label={t("Describe the picture")}
                className="w-full resize-none border-0 bg-transparent px-1 text-[15px] leading-relaxed text-ink outline-none placeholder:text-ink-faint"
              />
              <div className="mt-1 flex items-center gap-2">
                <SizePicker value={size} onChange={setSize} disabled={busy} />
                <div className="min-w-0 flex-1 truncate text-[11.5px] text-ink-faint">
                  {busy ? null : t("Takes {wait} here", { wait: formatWait(estimate) })}
                </div>
                {/* The chat's own send button (Hector: the big "Make picture" pill was ugly). */}
                <MorphSendButton
                  streaming={busy}
                  onSubmit={generate}
                  onStop={() => void invoke("cancel_image")}
                  sendDisabled={!prompt.trim()}
                />
              </div>
              {!busy && !status.can_fit && (
                <div className="mt-2 px-1 text-[12px] leading-relaxed text-ink-soft">
                  {t("Memory and disk are both nearly full, so a picture can't be made right now. Closing other apps or freeing some disk space fixes it.")}
                </div>
              )}
              {!busy && status.can_fit && status.tight && (
                <div className="mt-2 px-1 text-[12px] leading-relaxed text-ink-soft">
                  {t("Memory is tight right now, so this picture may take a bit longer. Closing other apps speeds it up.")}
                </div>
              )}
              {/* Drawn before the chat ever showed it (opened mid-picture). */}
              {progress && !makingPrompt && <div className="mt-2">{progressBar}</div>}
            </div>
          )}
          {/* People are told the pictures are AI-made, and each file says so
              (EU AI Act art 50; the mark is written in image_gen.rs). */}
          <p className="mt-2 text-center text-[11.5px] text-ink-faint">
            {t("GreenCube's AI draws pictures on this computer and marks them as made by AI.")}
          </p>
        </div>
      </div>

      {showLibrary && (
        <div className="absolute inset-0 z-20 flex flex-col bg-cream">
          <div className="flex items-center gap-3 px-8 pt-5 pb-3">
            <button
              type="button"
              onClick={() => setShowLibrary(false)}
              className="flex items-center gap-1.5 rounded-lg border-0 bg-transparent px-2 py-1 text-[13px] text-ink-soft cursor-pointer transition-colors hover:text-ink"
            >
              <ArrowLeft size={15} strokeWidth={2} />
              {t("Back")}
            </button>
            <h2 className="text-[15px] font-medium text-ink">{t("Library")}</h2>
            <div className="flex-1" />
            {/* Kept in GreenCube's own folder since 2026-10-07 (OneDrive synced
                Pictures); open a picture and "Show in folder" to reach it. */}
            {library.length > 0 && <span className="text-[12px] text-ink-faint">{t("Kept on this computer only")}</span>}
          </div>
          <div className="no-scrollbar min-h-0 flex-1 overflow-y-auto px-8 pb-8">
            {library.length === 0 ? (
              <div className="mx-auto max-w-[900px] text-[13.5px] leading-relaxed text-ink-soft">
                {t("Every picture you make is kept here, on this computer only. Open one and choose \"Show in folder\" to find the file.")}
              </div>
            ) : (
              <div className="mx-auto grid max-w-[900px] grid-cols-2 gap-3 sm:grid-cols-3 md:grid-cols-4">
                {library.map((record) => (
                  <button
                    key={record.path}
                    type="button"
                    onClick={() => setOpenPath(record.path)}
                    title={record.prompt}
                    className="aspect-square overflow-hidden rounded-xl border border-[var(--border)] bg-[var(--surface-sunken)] p-0 cursor-pointer transition-transform hover:scale-[1.02]"
                  >
                    <Picture path={record.path} className="h-full w-full object-cover" lazy />
                  </button>
                ))}
              </div>
            )}
          </div>
        </div>
      )}
    </div>
  );
}

// Square, Wide or Tall — one quiet pill that opens a small menu, in the same
// style as the engine picker and the Online switch.
function SizePicker({
  value,
  onChange,
  disabled,
}: {
  value: SizeId;
  onChange: (next: SizeId) => void;
  disabled: boolean;
}) {
  const [open, setOpen] = useState(false);
  const ref = useRef<HTMLDivElement>(null);
  const current = SIZES.find((s) => s.id === value) ?? SIZES[0];

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (ref.current && !ref.current.contains(event.target as Node)) setOpen(false);
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setOpen(false);
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  return (
    <div ref={ref} className="relative shrink-0">
      <button
        type="button"
        disabled={disabled}
        onClick={() => setOpen((v) => !v)}
        aria-haspopup="menu"
        aria-expanded={open}
        className="flex cursor-pointer items-center gap-1.5 rounded-full border border-[var(--hairline)] bg-transparent px-2.5 py-1 text-[11px] text-ink-soft transition-colors duration-base hover:border-transparent hover:bg-[var(--chip-warm)] hover:text-ink disabled:opacity-40"
      >
        <span className="opacity-70">{current.icon}</span>
        {current.label}
        <svg width="8" height="8" viewBox="0 0 10 10" fill="none" className="opacity-50">
          <path d="M2 4l3 3 3-3" stroke="currentColor" strokeWidth="1.4" strokeLinecap="round" strokeLinejoin="round" />
        </svg>
      </button>
      {open && (
        <div
          role="menu"
          className="absolute left-0 top-full z-20 mt-1.5 w-[190px] overflow-hidden rounded-xl border border-[var(--hairline)] bg-[var(--surface-card)] py-1 shadow-lg"
        >
          {SIZES.map((s) => (
            <button
              key={s.id}
              type="button"
              role="menuitemradio"
              aria-checked={s.id === value}
              onClick={() => {
                onChange(s.id);
                setOpen(false);
              }}
              className={`flex w-full cursor-pointer items-center gap-2 border-0 px-3 py-1.5 text-left text-[12.5px] transition-colors ${
                s.id === value ? "bg-[var(--accent-tint)] text-ink" : "bg-transparent text-ink-soft hover:bg-[var(--chip-warm)] hover:text-ink"
              }`}
            >
              <span className="opacity-70">{s.icon}</span>
              <span className="flex-1">{s.label}</span>
              <span className="text-[11px] text-ink-faint">
                {s.width}×{s.height}
              </span>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

// A picture from the pictures folder. The web view cannot read the disk, so the
// backend hands it over as a data URL — only for files inside that folder.
// `lazy` waits until the tile scrolls into view, so a long Library does not
// read every file at once.
function Picture({ path, className, lazy = false }: { path: string; className?: string; lazy?: boolean }) {
  const [src, setSrc] = useState<string | null>(null);
  const holder = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let cancelled = false;
    const load = () =>
      invoke<string>("read_image", { path })
        .then((url) => !cancelled && setSrc(url))
        .catch((e) => console.error("read_image failed:", e));
    if (!lazy || !holder.current || typeof IntersectionObserver === "undefined") {
      load();
      return () => {
        cancelled = true;
      };
    }
    const observer = new IntersectionObserver((entries) => {
      if (entries.some((e) => e.isIntersecting)) {
        observer.disconnect();
        load();
      }
    });
    observer.observe(holder.current);
    return () => {
      cancelled = true;
      observer.disconnect();
    };
  }, [path, lazy]);

  if (!src) return <div ref={holder} className={`${className ?? ""} min-h-[120px] bg-[var(--surface-sunken)]`} />;
  return <img src={src} alt="" className={className} draggable={false} />;
}

function ProgressBar({ fraction, label }: { fraction: number; label: string }) {
  const percent = Math.max(0, Math.min(100, fraction * 100));
  return (
    <div className="mt-3">
      <div className="h-1.5 overflow-hidden rounded-full bg-[var(--surface-sunken)]">
        <div className="h-full rounded-full bg-[var(--accent)] transition-[width] duration-500" style={{ width: `${percent}%` }} />
      </div>
      <div className="mt-1.5 text-[12px] tabular-nums text-ink-soft">{label}</div>
    </div>
  );
}

function Notice({ title, body }: { title: string; body: string }) {
  return (
    <div className="mt-5 rounded-2xl border border-[var(--border)] bg-[var(--surface-card)] px-6 py-5">
      <div className="text-[15px] font-medium text-ink">{title}</div>
      <div className="mt-1 text-[14px] leading-relaxed text-ink-soft">{body}</div>
    </div>
  );
}
