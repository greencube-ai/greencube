import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { listen } from "@tauri-apps/api/event";
import { t, msg } from "../../i18n";
import type { DownloadComplete, DownloadError, HardwareProfile, ModelStatus } from "../../types";
import LicensesScreen from "../LicensesScreen";
import YouPage from "./YouPage";
import EnginePage from "./EnginePage";
import MakesPage from "./MakesPage";
import ComputerPage from "./ComputerPage";
import AccountPage from "./AccountPage";
import HelpPage from "./HelpPage";
import ConnectionsPage from "./ConnectionsPage";

// Settings (design 10, approved 2026-11-08). Six pages, each with one job:
// You, Engine, What it makes, Your computer, Account, Help. Replaces
// SetupScreen.tsx, whose AI page ran three screens long, kept a second engine
// setting the chat box overwrote, and hid an Admin page behind a password.

export type SettingsPage = "you" | "engine" | "makes" | "connections" | "computer" | "account" | "help";

/** The page names callers already use (App, the tour, MainArea, the
 *  Automations "connect" prompt). All still accepted. */
export type SettingsTabRequest =
  | "general"
  | "models"
  | "admin"
  | "apps"
  | "memory"
  | "ai"
  | "machine"
  | "code"
  | "account"
  | "connections"
  | "help";

export function pageFor(tab: SettingsTabRequest): SettingsPage {
  switch (tab) {
    case "models":
    case "ai":
      return "engine";
    case "code":
      return "makes";
    case "machine":
      return "computer";
    case "account":
      return "account";
    case "connections":
      return "connections";
    case "help":
      return "help";
    default:
      // general, memory, and the retired admin / apps pages.
      return "you";
  }
}

const PAGES: { id: SettingsPage; name: string; dot: string }[] = [
  { id: "you", name: msg("You"), dot: "#AFCB7C" },
  { id: "engine", name: msg("Engine"), dot: "var(--m-sage)" },
  { id: "makes", name: msg("What it makes"), dot: "var(--m-tangerine)" },
  { id: "connections", name: msg("Connections"), dot: "#8FB8C9" },
  { id: "computer", name: msg("Your computer"), dot: "var(--m-wisteria)" },
  { id: "account", name: msg("Account"), dot: "#C9B79A" },
  { id: "help", name: msg("Help"), dot: "#B9B4AA" },
];

interface Props {
  onClose: () => void;
  onDeleteAllChats?: () => void;
  dlProgress: Record<string, number>;
  dlActive: Set<string>;
  onDownloadStarted: (modelId: string) => void;
  initialTab?: SettingsTabRequest;
  /** The chat that is open, so choosing an engine here does exactly what the
   *  chat box's picker does (set_active_model with this chat). */
  conversationId?: string | null;
  /** The new language is loaded; App draws everything again. */
  onLanguageChanged?: () => void;
}

export default function SettingsScreen({
  onClose,
  onDeleteAllChats,
  dlProgress,
  dlActive,
  onDownloadStarted,
  initialTab = "general",
  conversationId = null,
  onLanguageChanged,
}: Props) {
  const [page, setPage] = useState<SettingsPage>(() => pageFor(initialTab));
  const [models, setModels] = useState<ModelStatus[]>([]);
  const [hardware, setHardware] = useState<HardwareProfile | null>(null);
  const [downloadErrors, setDownloadErrors] = useState<Record<string, string>>({});
  const [appVersion, setAppVersion] = useState("");
  const [showLicenses, setShowLicenses] = useState(false);
  const bodyRef = useRef<HTMLDivElement>(null);

  function refreshModels() {
    invoke<ModelStatus[]>("list_models").then(setModels).catch(() => {});
  }

  useEffect(() => {
    refreshModels();
    invoke<HardwareProfile>("get_hardware_profile").then(setHardware).catch(() => {});
    getVersion().then(setAppVersion).catch(() => {});
    const complete = listen<DownloadComplete>("download-complete", () => refreshModels());
    const failed = listen<DownloadError>("download-error", (event) => {
      const { model_id, error } = event.payload;
      setDownloadErrors((current) => ({ ...current, [model_id]: error }));
    });
    window.addEventListener("gc-models-rescanned", refreshModels);
    return () => {
      void complete.then((stop) => stop());
      void failed.then((stop) => stop());
      window.removeEventListener("gc-models-rescanned", refreshModels);
    };
  }, []);

  // Follow a page asked for while already open.
  useEffect(() => {
    setPage(pageFor(initialTab));
  }, [initialTab]);

  useEffect(() => {
    bodyRef.current?.scrollTo({ top: 0 });
  }, [page]);

  // Close only once there is an engine to go back to (as before): with none,
  // the rest of the app has nothing to answer with.
  const canClose = models.some((m) => m.downloaded);

  useEffect(() => {
    if (!canClose) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      if (showLicenses) {
        setShowLicenses(false);
        return;
      }
      // A confirm dialog on top takes the Escape for itself.
      if (document.querySelector('[role="dialog"][aria-modal="true"]')) return;
      onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [canClose, showLicenses, onClose]);

  function startDownload(modelId: string) {
    setDownloadErrors((current) => {
      const next = { ...current };
      delete next[modelId];
      return next;
    });
    onDownloadStarted(modelId);
    invoke("download_model", { modelId }).catch((error) => {
      setDownloadErrors((current) => ({ ...current, [modelId]: String(error) }));
    });
  }

  return (
    <div
      className="fixed inset-0 z-40 flex items-center justify-center bg-[rgba(19,18,16,0.28)] px-6 py-[4vh]"
      onClick={() => {
        if (canClose) onClose();
      }}
    >
      <div
        role="dialog"
        aria-label={t("Settings")}
        onClick={(event) => event.stopPropagation()}
        className="animate-fade-up relative grid h-[min(88vh,720px)] w-full max-w-[880px] grid-cols-[200px_minmax(0,1fr)] overflow-hidden rounded-[20px] bg-cream shadow-[0_2px_8px_rgba(0,0,0,0.06),0_28px_70px_rgba(26,34,29,0.22)] max-[720px]:grid-cols-1 max-[720px]:grid-rows-[auto_minmax(0,1fr)]"
      >
        <nav
          aria-label={t("Settings sections")}
          className="flex flex-col gap-0.5 border-r border-[var(--divider)] bg-[var(--sidebar-bg)] px-3 py-[22px] max-[720px]:flex-row max-[720px]:flex-wrap max-[720px]:border-b max-[720px]:border-r-0 max-[720px]:py-3"
        >
          <div
            className="px-2.5 pb-3.5 text-[24px] text-ink max-[720px]:hidden"
            style={{ fontFamily: "var(--serif)", fontWeight: 400 }}
          >
            {t("Settings")}
          </div>
          {PAGES.map((entry) => {
            const on = entry.id === page;
            return (
              <button
                key={entry.id}
                id={`settings-tab-${entry.id}`}
                type="button"
                aria-current={on ? "page" : undefined}
                onClick={() => setPage(entry.id)}
                className={
                  "flex cursor-pointer items-center gap-2.5 rounded-[10px] border-0 px-2.5 py-[9px] text-left text-[14px] transition-colors " +
                  (on
                    ? "bg-[var(--surface-card)] font-medium text-ink shadow-[var(--shadow-sm)]"
                    : "bg-transparent text-[#333] hover:bg-[var(--sidebar-hover)]")
                }
              >
                <i className="block h-[9px] w-[9px] flex-none rounded-full" style={{ background: entry.dot }} />
                {t(entry.name)}
              </button>
            );
          })}
          <div className="mt-auto px-2.5 text-[11.5px] leading-relaxed text-ink-faint max-[720px]:hidden">
            {appVersion && (
              <>
                {t("GreenCube {version}", { version: appVersion })}
                <br />
              </>
            )}
            {t("Your chats stay on this PC.")}
          </div>
        </nav>

        <div
          ref={bodyRef}
          className="min-h-0 overflow-y-auto px-[32px] pb-[30px] pt-[26px] max-[720px]:px-4"
          style={{ scrollbarWidth: "thin", scrollbarColor: "#CFC8BA transparent" }}
        >
          {page === "you" && <YouPage focusMemory={initialTab === "memory"} onLanguageChanged={onLanguageChanged} />}
          {page === "engine" && (
            <EnginePage
              models={models}
              hardware={hardware}
              dlProgress={dlProgress}
              dlActive={dlActive}
              downloadErrors={downloadErrors}
              conversationId={conversationId}
              onDownload={startDownload}
              onModelsChanged={refreshModels}
            />
          )}
          {page === "makes" && <MakesPage />}
          {page === "connections" && <ConnectionsPage />}
          {page === "computer" && <ComputerPage />}
          {page === "account" && <AccountPage />}
          {page === "help" && (
            <HelpPage appVersion={appVersion} onOpenLicenses={() => setShowLicenses(true)} onDeleteAllChats={onDeleteAllChats} />
          )}
        </div>

        {canClose && (
          <button
            type="button"
            onClick={onClose}
            aria-label={t("Close settings")}
            title={t("Close (esc)")}
            className="absolute right-5 top-[18px] flex h-[30px] w-[30px] cursor-pointer items-center justify-center rounded-full border border-[var(--border)] bg-[var(--surface-card)] text-ink-soft transition-spring hover:text-ink"
          >
            <svg width="13" height="13" viewBox="0 0 24 24" fill="none" aria-hidden="true">
              <path d="M6 6l12 12M18 6L6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
            </svg>
          </button>
        )}
      </div>

      {/* Over everything; its clicks must not reach the dim behind Settings,
          which closes it. */}
      {showLicenses && (
        <div onClick={(event) => event.stopPropagation()}>
          <LicensesScreen onClose={() => setShowLicenses(false)} />
        </div>
      )}
    </div>
  );
}
