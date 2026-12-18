import { lazy, Suspense, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import Sidebar from "./components/Sidebar";
import MainArea from "./components/MainArea";
import SplashScreen from "./components/SplashScreen";
import type { SettingsTabRequest } from "./components/settings/SettingsScreen";
import UpdateBanner, { NEW_CHAT_STARTED } from "./components/UpdateBanner";
import ModelUpgradeBanner from "./components/ModelUpgradeBanner";
import WelcomeBack, { welcomeBackDue } from "./components/update/WelcomeBack";
import LowMemoryNotice from "./components/LowMemoryNotice";
import WhatsNewCard from "./components/WhatsNewCard";
import OnboardingTour, { hasSeenTour } from "./components/OnboardingTour";
import type { WorkbenchRunOutcome } from "./workbench/types";
import { RELEASE_FEATURES, sectionShipped } from "./releaseScope";
import { type Section } from "./lib/sections";
import { t } from "./i18n";
import ThemeBackdrop from "./themes/ThemeBackdrop";

// Retired with the separate Workbench. Cleared on start so an old "workbench"
// value cannot resurrect a mode that no longer exists.
const LEGACY_APP_MODE_KEY = "greencube.app.mode";
// Lazy-loaded screens keep the initial cold-launch JS bundle lean so Chat paints faster.
const Workbench = lazy(() => import("./components/workbench/Workbench"));
const SettingsScreen = lazy(() => import("./components/settings/SettingsScreen"));
const ArtifactsScreen = lazy(() => import("./components/ArtifactsScreen"));
const ImagesScreen = lazy(() => import("./components/ImagesScreen"));
const MemoryScreen = lazy(() => import("./components/MemoryScreen"));
const ChatsScreen = lazy(() => import("./components/ChatsScreen"));
const WizardScreen = lazy(() => import("./components/WizardScreen"));
const ActivationScreen = lazy(() => import("./components/ActivationScreen"));
// Code: the person's own coding agent, in a terminal, on GreenCube's model.
const CodingAgents = lazy(() => import("./components/code/CodingAgents"));

interface AccountGate {
  enforcement_enabled: boolean;
  entitled: boolean;
  email: string | null;
}

interface BgSlot {
  navKey: number;
  convId: string | null;
}

interface AutomationSlot {
  id: string;
  prompt: string;
  ticketId: string;
  onlineAccess: boolean;
  conversationId: string | null;
  onComplete: (outcome: WorkbenchRunOutcome) => void;
}

interface AutomationQueueSnapshot {
  items: Array<{ id: string }>;
}

interface DlProgressEvent {
  model_id: string;
  downloaded_bytes: number;
  total_bytes: number;
}

interface DlCompleteEvent {
  model_id: string;
}

interface DlErrorEvent {
  model_id: string;
  error: string;
}

export default function App() {
  // One app, one place at a time. The Workbench no longer exists as a separate
  // mode: its parts are sections in the sidebar. Always opens on Chat.
  const [section, setSection] = useState<Section>(() => {
    try {
      localStorage.removeItem(LEGACY_APP_MODE_KEY);
    } catch {
      // storage unavailable; nothing to clean up
    }
    return "chat";
  });
  // Every web link opens in the person's own browser. A link that asks for a
  // new window is swallowed by the app's web view, so a source in an answer,
  // a link in a reply or on the Licenses page did nothing at all when clicked
  // (robot, 2026-10-18). The backend opener accepts web and mail links only.
  useEffect(() => {
    const open = (event: MouseEvent) => {
      if (event.defaultPrevented || (event.type === "auxclick" && event.button !== 1)) return;
      const link = (event.target as Element | null)?.closest?.("a[href]") as HTMLAnchorElement | null;
      if (!link || !/^(https?:|mailto:)/i.test(link.href)) return;
      event.preventDefault();
      void invoke("open_external_url", { url: link.href }).catch(() => {});
    };
    document.addEventListener("click", open);
    document.addEventListener("auxclick", open);
    return () => {
      document.removeEventListener("click", open);
      document.removeEventListener("auxclick", open);
    };
  }, []);
  const [workbenchLaunchDraft, setWorkbenchLaunchDraft] = useState("");
  const [autoSubmitWorkbenchLaunch, setAutoSubmitWorkbenchLaunch] = useState(false);
  const [workbenchLaunchWorkTicketId, setWorkbenchLaunchWorkTicketId] = useState<string | null>(null);
  const [splashVisible, setSplashVisible] = useState(true);
  const [splashFading, setSplashFading] = useState(false);
  const [showSetup, setShowSetup] = useState(false);
  // Artifacts and Memory cover the chat area but keep the sidebar, so a running
  // generation underneath stays mounted and never gets torn down.
  const showArtifacts = section === "artifacts";
  const showMemory = section === "memories";
  const showImages = section === "images";
  // Opened from the note under a reply, when someone asked GreenCube to
  // remember something and it cannot. An event rather than a prop so it does
  // not have to be threaded through MainArea, which already receives plenty.
  useEffect(() => {
    function open() {
      // Memory lives in Settings now (2026-09-17 strip-down), so the note under
      // a reply opens it there rather than at a section that is no longer shown.
      if (RELEASE_FEATURES.memorySection) {
        setSection("memories");
        return;
      }
      openSetup("memory");
    }
    window.addEventListener("gc-open-memory", open);
    return () => window.removeEventListener("gc-open-memory", open);
  }, []);
  const [showChats, setShowChats] = useState(false);
  // The same, from the chat's "open it in Images?" offer.
  const [imageDraft, setImageDraft] = useState("");
  // Screens deep inside the Workbench (Automations) ask for another section or
  // for a Settings page with an event instead of a prop chain.
  useEffect(() => {
    function onNavigateEvent(event: Event) {
      setShowSetup(false);
      navigateTo((event as CustomEvent<Section>).detail);
    }
    function onOpenSettingsEvent(event: Event) {
      openSetup((event as CustomEvent<"apps" | "memory">).detail);
    }
    function onOpenCodeEvent() {
      if (!sectionShipped("code")) return;
      setShowSetup(false);
      navigateTo("code");
    }
    function onOpenImagesEvent(event: Event) {
      if (!sectionShipped("images")) return;
      setShowSetup(false);
      setImageDraft((event as CustomEvent<string>).detail ?? "");
      navigateTo("images");
    }
    window.addEventListener("gc-navigate", onNavigateEvent);
    window.addEventListener("gc-open-settings", onOpenSettingsEvent);
    window.addEventListener("gc-open-code", onOpenCodeEvent);
    window.addEventListener("gc-open-images", onOpenImagesEvent);
    // Settings → Help → "Show the tour again". The tour starts in the chat.
    function onShowTourEvent() {
      setShowSetup(false);
      setSection("chat");
      setShowTour(true);
    }
    window.addEventListener("gc-show-tour", onShowTourEvent);
    // A chat got its title a moment after its first answer: show it.
    const renamed = listen<string>("conversation-renamed", () => setSidebarRefreshKey((key) => key + 1));
    return () => {
      window.removeEventListener("gc-navigate", onNavigateEvent);
      window.removeEventListener("gc-open-settings", onOpenSettingsEvent);
      window.removeEventListener("gc-open-code", onOpenCodeEvent);
      window.removeEventListener("gc-open-images", onOpenImagesEvent);
      window.removeEventListener("gc-show-tour", onShowTourEvent);
      void renamed.then((stop) => stop());
    };
    // navigateTo and openSetup only set state.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const [setupInitialTab, setSetupInitialTab] = useState<SettingsTabRequest>("general");
  // Bumped when Settings loads another language: drawing the app again is all
  // a language change needs (t() reads the loaded words on every draw), so the
  // window no longer reloads.
  const [, setLanguageTick] = useState(0);
  const [showWizard, setShowWizard] = useState(false);
  const [showTour, setShowTour] = useState(false);
  // The big update's welcome back, once per install (design 11).
  const [showWelcomeBack, setShowWelcomeBack] = useState(false);
  const [activeConversationId, setActiveConversationId] = useState<string | null>(null);
  const [navigationKey, setNavigationKey] = useState(0);
  // Launch gate. The license is checked once at sign-in (Google or Microsoft)
  // and cached, so later launches need no server request.
  const [accountGate, setAccountGate] = useState<AccountGate | null>(null);
  const [unlocked, setUnlocked] = useState(false);
  const [sidebarRefreshKey, setSidebarRefreshKey] = useState(0);
  // Whether the foreground MainArea is currently streaming.
  const [fgIsStreaming, setFgIsStreaming] = useState(false);
  const fgIsStreamingRef = useRef(false);
  // Background streaming slot - keeps the old MainArea alive (hidden) while user browses elsewhere.
  const [bgSlot, setBgSlot] = useState<BgSlot | null>(null);
  // Workbench automations get their own hidden MainArea. They no longer borrow
  // the foreground chat, so switching away from Workbench cannot cancel them.
  const [automationSlot, setAutomationSlot] = useState<AutomationSlot | null>(null);
  const automationSlotRef = useRef<AutomationSlot | null>(null);
  const automationStopRef = useRef<(() => void) | null>(null);

  // Shared download state - persists across wizard / settings navigation.
  const [dlProgress, setDlProgress] = useState<Record<string, number>>({});
  const [dlActive, setDlActive] = useState<Set<string>>(new Set());

  // True when the user is currently looking at the background streaming conversation.
  const showBg = bgSlot !== null && activeConversationId === bgSlot.convId;

  useEffect(() => {
    invoke<AccountGate>("get_account_gate")
      .then(setAccountGate)
      .catch(() =>
        // Fail closed: if the gate cannot be read, ask for sign-in rather than
        // opening the app. Signing in re-checks the purchase and unlocks it.
        setAccountGate({ enforcement_enabled: true, entitled: false, email: null }),
      );
  }, []);

  // A native worker normally emits chat-done/chat-error before releasing its
  // queue ticket. If a worker exits abnormally and only the ticket disappears,
  // fail the run after a short event-delivery grace period instead of leaving
  // Chat disabled and the automation stuck on "Running" forever.
  useEffect(() => {
    if (!automationSlot) return;
    const slotId = automationSlot.id;
    const ticketId = automationSlot.ticketId;
    let disposed = false;
    let missingTimer: number | null = null;

    const observe = (snapshot: AutomationQueueSnapshot) => {
      if (disposed) return;
      const present = snapshot.items.some((item) => item.id === ticketId);
      if (present) {
        if (missingTimer !== null) window.clearTimeout(missingTimer);
        missingTimer = null;
        return;
      }
      if (missingTimer !== null) return;
      missingTimer = window.setTimeout(() => {
        const current = automationSlotRef.current;
        if (disposed || current?.id !== slotId) return;
        automationSlotRef.current = null;
        automationStopRef.current = null;
        setAutomationSlot(null);
        current.onComplete({
          status: "failed",
          error: t("The local worker ended without returning a final result."),
          conversationId: current.conversationId,
        });
      }, 3_000);
    };

    const unlistenPromise = listen<AutomationQueueSnapshot>(
      "work-queue-status",
      (event) => observe(event.payload),
    );
    void invoke<AutomationQueueSnapshot>("get_work_queue_status")
      .then(observe)
      .catch(() => {});
    return () => {
      disposed = true;
      if (missingTimer !== null) window.clearTimeout(missingTimer);
      void unlistenPromise.then((unlisten) => unlisten());
    };
  }, [automationSlot]);

  useEffect(() => {
    invoke<boolean>("is_first_run")
      .then((first) => {
        if (first) setShowWizard(true);
      })
      .catch(() => {});

    // Ctrl+Shift+Alt+S: go through setup again (Hector, 2026-11-10; replaces the
    // "Setup Wizard" link that only the old admin page showed). Nothing is
    // deleted: engines already on this PC are just picked again. Three keys so
    // nobody lands in it by accident.
    const onSetupKeys = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.shiftKey && e.altKey && e.code === "KeyS") {
        e.preventDefault();
        setShowWizard(true);
      }
    };
    window.addEventListener("keydown", onSetupKeys);

    const fadeTimer = setTimeout(() => setSplashFading(true), 800);
    const removeTimer = setTimeout(() => setSplashVisible(false), 1300);

    // Persistent download event listeners - survive wizard close / settings open.
    const unsubs: Array<() => void> = [];
    listen<DlProgressEvent>("download-progress", (event) => {
      const { model_id, downloaded_bytes, total_bytes } = event.payload;
      setDlProgress((prev) => ({
        ...prev,
        [model_id]:
          total_bytes > 0 ? Math.round((downloaded_bytes / total_bytes) * 100) : 0,
      }));
    }).then((fn) => unsubs.push(fn));
    listen<DlCompleteEvent>("download-complete", (event) => {
      setDlActive((prev) => {
        const next = new Set(prev);
        next.delete(event.payload.model_id);
        return next;
      });
      setDlProgress((prev) => ({ ...prev, [event.payload.model_id]: 100 }));
    }).then((fn) => unsubs.push(fn));
    listen<DlErrorEvent>("download-error", (event) => {
      setDlActive((prev) => {
        const next = new Set(prev);
        next.delete(event.payload.model_id);
        return next;
      });
      console.error("download-error", event.payload.error);
    }).then((fn) => unsubs.push(fn));

    return () => {
      clearTimeout(fadeTimer);
      clearTimeout(removeTimer);
      window.removeEventListener("keydown", onSetupKeys);
      unsubs.forEach((fn) => fn());
    };
  }, []);

  function handleDownloadStarted(modelId: string) {
    setDlActive((prev) => new Set(prev).add(modelId));
    setDlProgress((prev) => ({ ...prev, [modelId]: 0 }));
  }

  function handleNewChat() {
    // A snoozed update ("After this chat") may ask again now.
    window.dispatchEvent(new Event(NEW_CHAT_STARTED));
    // If the foreground is streaming and there is no existing background slot, park it.
    if (fgIsStreaming && bgSlot === null) {
      setBgSlot({ navKey: navigationKey, convId: activeConversationId });
      fgIsStreamingRef.current = false;
      setFgIsStreaming(false);
    }
    setActiveConversationId(null);
    setWorkbenchLaunchDraft("");
    setAutoSubmitWorkbenchLaunch(false);
    setSection("chat");
    setNavigationKey((key) => key + 1);
  }

  function handleSelectConversation(id: string) {
    setSection("chat");
    setWorkbenchLaunchDraft("");
    setAutoSubmitWorkbenchLaunch(false);
    // Navigating TO the background streaming conversation - just swap visibility via CSS.
    if (bgSlot !== null && id === bgSlot.convId) {
      setActiveConversationId(id);
      return;
    }

    // Navigating away from any conversation (including the BG-viewed one):
    // park the current foreground stream if it's streaming and no slot exists yet.
    if (fgIsStreaming && bgSlot === null) {
      setBgSlot({ navKey: navigationKey, convId: activeConversationId });
      fgIsStreamingRef.current = false;
      setFgIsStreaming(false);
    }

    setActiveConversationId(id);
    setNavigationKey((key) => key + 1);
  }

  // Called by the foreground MainArea when a brand-new conversation is created.
  function handleConversationCreated(id: string) {
    setActiveConversationId(id);
    setSidebarRefreshKey((key) => key + 1);
  }

  function handleConversationUpdated() {
    setSidebarRefreshKey((key) => key + 1);
  }

  // Surface the first-run tour once the main screen is actually on-screen —
  // after the splash fades and with no other full-screen flow (wizard, setup,
  // chats browser, activation gate) covering it. Runs for brand-new installs
  // right after the setup wizard, and once for anyone upgrading from a build
  // that predates the tour, since it's gated on its own localStorage flag
  // rather than on first-run/wizard state.
  useEffect(() => {
    if (splashVisible || showWizard || showSetup || showChats || section !== "chat") return;
    if (accountGate?.enforcement_enabled && !accountGate.entitled && !unlocked) return;
    let cancelled = false;
    void hasSeenTour().then((seen) => {
      if (!cancelled && !seen) setShowTour(true);
    });
    // Someone who used GreenCube before this update: the welcome back first.
    void welcomeBackDue().then((due) => {
      if (!cancelled && due) setShowWelcomeBack(true);
    });
    return () => {
      cancelled = true;
    };
  }, [splashVisible, showWizard, showSetup, showChats, accountGate, unlocked, section]);

  function openSetup(preferredTab: SettingsTabRequest = "models") {
    setSetupInitialTab(preferredTab);
    setShowSetup(true);
  }

  // Pro sections only exist when this build ships them.
  // Every route into a section comes through here, so a flag that hides a
  // screen is enforced here and not only in the sidebar. Until 2026-09-22
  // `phoneAgents` gated nothing: Settings → Connected apps → "Set up" opened the
  // Telegram/WhatsApp screen, whose WhatsApp bridge needs a Node.js install
  // GreenCube never ships. See sectionShipped.
  function navigateTo(next: Section) {
    if (!sectionShipped(next)) return;
    setSection(next);
  }

  // What the always-mounted Workbench should show. It keeps its last view while
  // hidden, so leaving Code and coming back lands where you were.
  const workbenchView = section === "automations" ? "automations" : section === "agents" ? "agents" : "code";
  const showWorkbench =
    section === "automations" || section === "agents";
  // Once opened, Code stays mounted: a coding agent keeps running in its
  // terminal while the person is in Chat.
  const [codeOpened, setCodeOpened] = useState(false);
  useEffect(() => {
    if (section === "code") setCodeOpened(true);
  }, [section]);

  function launchWorkbenchPrompt(
    prompt: string,
    options?: {
      background?: boolean;
      onComplete?: (outcome: WorkbenchRunOutcome) => void;
      workTicketId?: string;
      onlineAccess?: boolean;
    },
  ): boolean {
    if (!RELEASE_FEATURES.workbenchAgents) return false;
    const background = options?.background === true;
    if (background) {
      if (
        automationSlotRef.current !== null
        || fgIsStreamingRef.current
        || bgSlot !== null
        || !options?.workTicketId
        || !options.onComplete
      ) {
        return false;
      }
      const slot: AutomationSlot = {
        id: crypto.randomUUID(),
        prompt,
        ticketId: options.workTicketId,
        onlineAccess: options.onlineAccess === true,
        conversationId: null,
        onComplete: options.onComplete,
      };
      automationSlotRef.current = slot;
      setAutomationSlot(slot);
      return true;
    }

    if (fgIsStreaming && bgSlot === null) {
      setBgSlot({ navKey: navigationKey, convId: activeConversationId });
      fgIsStreamingRef.current = false;
      setFgIsStreaming(false);
    }

    setActiveConversationId(null);
    setWorkbenchLaunchDraft(prompt);
    setAutoSubmitWorkbenchLaunch(false);
    setWorkbenchLaunchWorkTicketId(null);
    setNavigationKey((key) => key + 1);
    setSection("chat");
    return true;
  }

  function cancelWorkbenchPrompt(ticketId: string): boolean {
    const current = automationSlotRef.current;
    if (!current || current.ticketId !== ticketId) return false;
    const stop = automationStopRef.current;
    if (stop) {
      stop();
      return true;
    }

    // The hidden runner has been mounted but has not reached generation yet.
    // Removing it cancels its mount-only submit timer; its completion callback
    // lets Workbench release the still-unclaimed native queue reservation.
    automationSlotRef.current = null;
    setAutomationSlot(null);
    current.onComplete({
      status: "cancelled",
      error: t("Run cancelled before it started."),
      conversationId: current.conversationId,
    });
    return true;
  }

  // Called by the background MainArea when its stream finishes.
  function handleBgStreamDone() {
    const bgConvId = bgSlot?.convId ?? null;
    const wasViewingBg = bgSlot !== null && activeConversationId === bgConvId;

    setBgSlot(null);
    setSidebarRefreshKey((key) => key + 1);

    if (wasViewingBg) {
      // User was looking at the BG conv - reload FG from DB so the final response appears.
      setNavigationKey((key) => key + 1);
      // activeConversationId stays the same (already = bgConvId).
    }
  }

  // The parked MainArea is a NEW instance (another place in the tree, its own
  // key), so it never started the stream it stands for and its
  // onStreamingChange(false) never fires: Send stayed blocked in every chat
  // until a restart (test robot, 2026-10-15). The backend emits "chat-finished"
  // on every way a generation ends (GeneratingGuard), so release the slot on
  // that, and on a slow check of what the backend is generating in case the
  // event was missed.
  const bgStreamDoneRef = useRef(handleBgStreamDone);
  bgStreamDoneRef.current = handleBgStreamDone;
  useEffect(() => {
    if (bgSlot === null) return;
    const convId = bgSlot.convId;
    let released = false;
    const release = () => {
      if (released) return;
      released = true;
      bgStreamDoneRef.current();
    };
    // A slot parked before its conversation had an id is still the only
    // generation running: sending is blocked while the slot exists.
    const mine = (id: string | null) => id !== null && (convId === null || id === convId);
    const unlisten = listen<string>("chat-finished", (e) => {
      if (convId === null || e.payload === convId) release();
    });
    let idleChecks = 0;
    const timer = window.setInterval(() => {
      invoke<string | null>("generating_conversation_id")
        .then((id) => {
          idleChecks = mine(id) ? 0 : idleChecks + 1;
          // Twice in a row: a generation parked the instant it was sent may not
          // be published yet on the first check.
          if (idleChecks >= 2) release();
        })
        .catch(() => {});
    }, 3000);
    return () => {
      released = true;
      window.clearInterval(timer);
      void unlisten.then((fn) => fn());
    };
  }, [bgSlot]);

  if (accountGate?.enforcement_enabled && !accountGate.entitled && !unlocked) {
    return (
      <Suspense fallback={null}>
        <ActivationScreen
          email={accountGate.email}
          onUnlocked={() => setUnlocked(true)}
        />
      </Suspense>
    );
  }

  return (
    <div className="gc-app h-screen flex">
      {/* Paper grain over everything — the site's texture, so cream reads as
          paper. Inert and unclickable; see .gc-grain. */}
      <div className="gc-grain" aria-hidden="true" />
      {/* The theme's picture, under everything (themes/ThemeBackdrop). */}
      <ThemeBackdrop />
      <Sidebar
        onNewChat={handleNewChat}
        activeConversationId={activeConversationId}
        onSelectConversation={handleSelectConversation}
        refreshKey={sidebarRefreshKey}
        onOpenSetup={() => openSetup("general")}
        onOpenChats={() => setShowChats(true)}
        activeSection={section}
        onNavigate={navigateTo}
        proSections={RELEASE_FEATURES.workbenchAgents}
        bgStreamingConvId={bgSlot?.convId ?? null}
      />

      {/* Main content area */}
      <div className="flex-1 relative overflow-hidden">
        {/* Chat area */}
        <div
          className="absolute inset-0 flex flex-col"
          style={{ display: section === "chat" ? "flex" : "none" }}
        >
          {/* Background slot: keeps the streaming MainArea alive while user browses elsewhere */}
          {bgSlot && (
            <div
              className="absolute inset-0 flex flex-col"
              style={{ display: showBg ? "flex" : "none" }}
            >
              <MainArea
                key={bgSlot.navKey}
                conversationId={bgSlot.convId}
                onConversationCreated={(id) => {
                  // BG created a new conv - update the slot but don't hijack active conv.
                  setBgSlot((prev) => (prev ? { ...prev, convId: id } : null));
                  setSidebarRefreshKey((key) => key + 1);
                }}
                onConversationUpdated={() => setSidebarRefreshKey((key) => key + 1)}
                onStreamingChange={(isStreaming) => {
                  if (!isStreaming) handleBgStreamDone();
                }}
                onOpenSetup={openSetup}
              />
            </div>
          )}

          {/* Foreground slot: what the user is currently viewing */}
          <div
            className="absolute inset-0 flex flex-col"
            style={{ display: showBg ? "none" : "flex" }}
          >
            <MainArea
              key={navigationKey}
              conversationId={activeConversationId}
              onConversationCreated={handleConversationCreated}
              onConversationUpdated={handleConversationUpdated}
              onStreamingChange={(isStreaming) => {
                fgIsStreamingRef.current = isStreaming;
                setFgIsStreaming(isStreaming);
              }}
              onOpenSetup={openSetup}
              onNewChat={handleNewChat}
              bgIsGenerating={bgSlot !== null || automationSlot !== null}
              initialDraft={workbenchLaunchDraft}
              autoSubmitInitialDraft={autoSubmitWorkbenchLaunch}
              initialWorkTicketId={workbenchLaunchWorkTicketId}
              onInitialDraftConsumed={() => {
                setWorkbenchLaunchDraft("");
                setAutoSubmitWorkbenchLaunch(false);
                setWorkbenchLaunchWorkTicketId(null);
              }}
            />
          </div>
        </div>

        {/* App-wide local automation runner. React effects still run while the
            surface is hidden, but it never steals navigation or the user's
            foreground draft. The shared queue/model gate keeps execution
            single-filed with chat, agents, and coding work. */}
        {RELEASE_FEATURES.workbenchAgents && automationSlot && (
          <div className="pointer-events-none absolute inset-0 invisible" aria-hidden="true">
            <MainArea
              key={automationSlot.id}
              conversationId={automationSlot.conversationId}
              onConversationCreated={(id) => {
                if (automationSlotRef.current?.id === automationSlot.id) {
                  automationSlotRef.current = {
                    ...automationSlotRef.current,
                    conversationId: id,
                  };
                }
                setAutomationSlot((current) =>
                  current?.id === automationSlot.id
                    ? { ...current, conversationId: id }
                    : current,
                );
                setSidebarRefreshKey((key) => key + 1);
              }}
              onConversationUpdated={() => setSidebarRefreshKey((key) => key + 1)}
              onOpenSetup={openSetup}
              bgIsGenerating={false}
              initialDraft={automationSlot.prompt}
              autoSubmitInitialDraft
              initialWorkTicketId={automationSlot.ticketId}
              initialOnlineAccess={automationSlot.onlineAccess}
              onStopReady={(stop) => {
                if (automationSlotRef.current?.id === automationSlot.id) {
                  automationStopRef.current = stop;
                }
              }}
              onRequestSettled={(outcome) => {
                if (automationSlotRef.current?.id !== automationSlot.id) return;
                const complete = automationSlot.onComplete;
                automationSlotRef.current = null;
                automationStopRef.current = null;
                setAutomationSlot(null);
                setSidebarRefreshKey((key) => key + 1);
                complete(outcome);
              }}
            />
          </div>
        )}

        {RELEASE_FEATURES.workbenchAgents && (showWorkbench || RELEASE_FEATURES.automations) && (
          <div
            className="absolute inset-0"
            style={{ display: showWorkbench ? "block" : "none" }}
          >
            <Suspense fallback={<div role="status" className="p-8 text-ink-soft">{t("Opening…")}</div>}>
            <Workbench
              onLaunchPrompt={launchWorkbenchPrompt}
              onCancelRunningPrompt={cancelWorkbenchPrompt}
              onOpenChats={() => setShowChats(true)}
              view={workbenchView}
              onNavigate={(next) => navigateTo(next === "overview" ? "chat" : next)}
              chromeless
              codeDraft=""
              onCodeDraftConsumed={() => {}}
            />
            </Suspense>
          </div>
        )}

        {/* Artifacts and Memory sit over the chat area, leaving the sidebar (and
            any in-flight generation underneath) alone. */}
        <Suspense fallback={null}>
          {RELEASE_FEATURES.workbenchAgents && codeOpened && (
            <div className="absolute inset-0 z-10" style={{ display: section === "code" ? "block" : "none" }}>
              <CodingAgents visible={section === "code"} />
            </div>
          )}
          {showArtifacts && (
            <div className="absolute inset-0 z-10">
              <ArtifactsScreen onClose={() => setSection("chat")} />
            </div>
          )}
          {showImages && (
            <div className="absolute inset-0 z-10">
              <ImagesScreen
                onClose={() => setSection("chat")}
                initialDraft={imageDraft}
                onInitialDraftConsumed={() => setImageDraft("")}
              />
            </div>
          )}
          {showMemory && (
            <div className="absolute inset-0 z-10">
              <MemoryScreen onClose={() => setSection("chat")} />
            </div>
          )}
        </Suspense>
      </div>

      <Suspense fallback={null}>
        {showSetup && (
          <SettingsScreen
            onClose={() => setShowSetup(false)}
            onDeleteAllChats={() => {
              setBgSlot(null);
              fgIsStreamingRef.current = false;
              setFgIsStreaming(false);
              setActiveConversationId(null);
              setNavigationKey((key) => key + 1);
              setSidebarRefreshKey((key) => key + 1);
            }}
            dlProgress={dlProgress}
            dlActive={dlActive}
            onDownloadStarted={handleDownloadStarted}
            initialTab={setupInitialTab}
            conversationId={activeConversationId}
            onLanguageChanged={() => setLanguageTick((tick) => tick + 1)}
          />
        )}
        {showChats && (
          <ChatsScreen
            onClose={() => setShowChats(false)}
            onNewChat={handleNewChat}
            onSelectConversation={handleSelectConversation}
          />
        )}
        {showWizard && (
          <WizardScreen
            onDone={() => {
              setShowWizard(false);
              // Load the chosen engine now, while the person looks around: setup
              // can end without the tune-up that used to do it, and then the
              // first message paid the load and the card's first-run warm-up
              // (Gabriel, 54 s, 2026-10-12). Nothing happens if it is loaded.
              void invoke("preload_chosen_engine").catch(() => {});
            }}
            dlProgress={dlProgress}
            onDownloadStarted={handleDownloadStarted}
          />
        )}
      </Suspense>
      {splashVisible && <SplashScreen fadingOut={splashFading} />}
      {showTour && (
        <OnboardingTour
          // The tour drives the real app: each beat opens the place it is
          // about, so nobody finishes having been told about five rooms from
          // the doorway of one. Settings renders at z-40 and the tour at z-80,
          // so the panel appears behind the dimmed room rather than over it.
          onNavigate={navigateTo}
          onOpenSettings={openSetup}
          onCloseSettings={() => setShowSetup(false)}
          onDone={() => {
            setShowTour(false);
            // The last beats come home to chat, but Settings may still be open
            // behind the dim — closing it here means the tour always ends on
            // the thing it told you to go and do.
            setShowSetup(false);
            navigateTo("chat");
          }}
        />
      )}
      {/* After the tour, and only after an update — never on a first run. */}
      {showWelcomeBack && (
        <WelcomeBack
          onTour={() => {
            setShowWelcomeBack(false);
            navigateTo("chat");
            setShowTour(true);
          }}
          onSkip={() => setShowWelcomeBack(false)}
        />
      )}
      {!showTour && !showWelcomeBack && <WhatsNewCard />}
      <LowMemoryNotice onSwitchEngine={() => openSetup("models")} />
      <ModelUpgradeBanner />
      <UpdateBanner />
    </div>
  );
}
