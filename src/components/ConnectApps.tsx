import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import type { AppIntegrationStatus } from "../types";
import { t, msg } from "../i18n";

// The user-facing one-click sign-ins, in the order we want to present them.
// Everything else (owner-connected Slack, keyless search, etc.) stays in Settings.
const SIGN_IN_APP_IDS = [
  "google-workspace",
  "microsoft-365",
  "github",
  "notion",
] as const;

// Maps each app to the backend command that opens its sign-in.
// Mirrors SetupScreen's connectIntegration so behaviour stays identical.
const CONNECT_COMMAND: Record<string, string> = {
  "google-workspace": "begin_google_workspace_oauth_connect",
  "microsoft-365": "begin_microsoft_365_oauth_connect",
  github: "begin_github_device_connect",
  notion: "begin_notion_oauth_connect",
};

// Short, human blurb so users know what each sign-in unlocks.
const APP_BLURB: Record<string, string> = {
  "google-workspace": "Gmail, Calendar, Drive",
  "microsoft-365": msg("Outlook mail & Calendar"),
  github: msg("Repos & issues"),
  notion: msg("Pages & search"),
};

// How often to re-check after a sign-in has been started, and for how long.
// Three minutes covers finding the right account and a password manager
// getting in the way; past that they have probably closed the tab.
const SIGN_IN_POLL_MS = 2_500;
const SIGN_IN_WATCH_MS = 3 * 60 * 1_000;

function isConnected(app: AppIntegrationStatus): boolean {
  return app.remembered_on_device || app.status === "ready";
}

// Can the user actually start a sign-in right now? Requires the owner to have
// packaged OAuth credentials for this app (owner_setup_complete).
function canConnect(app: AppIntegrationStatus): boolean {
  return app.user_sign_in_required && app.owner_setup_complete && !isConnected(app);
}

interface ConnectStart {
  browser_opened?: boolean;
  browser_open_error?: string | null;
  user_code?: string;
}

export interface UseConnectApps {
  apps: AppIntegrationStatus[];
  loaded: boolean;
  busyId: string | null;
  statusText: string | null;
  error: string | null;
  connect: (app: AppIntegrationStatus) => Promise<void>;
  refresh: () => Promise<AppIntegrationStatus[] | null>;
  connectedCount: number;
  connectableCount: number;
}

// Shared sign-in state + actions. Used by both the onboarding step and the
// home-screen reminder so they behave consistently and never duplicate logic.
export function useConnectApps(): UseConnectApps {
  const [integrations, setIntegrations] = useState<AppIntegrationStatus[]>([]);
  const [loaded, setLoaded] = useState(false);
  const [busyId, setBusyId] = useState<string | null>(null);
  const [statusText, setStatusText] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  const watchTimer = useRef<number | null>(null);

  const refresh = useCallback(async (): Promise<AppIntegrationStatus[] | null> => {
    try {
      const next = await invoke<AppIntegrationStatus[]>("list_app_integrations");
      setIntegrations(next);
      setError(null);
      return next;
    } catch (nextError) {
      setError(nextError instanceof Error ? nextError.message : String(nextError));
      return null;
    } finally {
      setLoaded(true);
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  // Signing in happens in the browser: pick an account, read the consent
  // screen, maybe type a password. That is a minute of someone's life, not the
  // 2.5 seconds this used to wait before its single check — so the card still
  // said "not connected" after you had just connected it. Keep looking until
  // it lands, or until it is clear they walked away.
  const stopWatching = useCallback(() => {
    if (watchTimer.current !== null) {
      window.clearInterval(watchTimer.current);
      watchTimer.current = null;
    }
  }, []);

  useEffect(() => stopWatching, [stopWatching]);

  const watchForConnection = useCallback(
    (app: AppIntegrationStatus) => {
      stopWatching();
      const startedAt = Date.now();
      watchTimer.current = window.setInterval(() => {
        void (async () => {
          const next = await refresh();
          const now = next?.find((item) => item.id === app.id);
          if (now && isConnected(now)) {
            stopWatching();
            setStatusText(
              now.connected_account
                ? t("{app} connected as {account}.", { app: app.title, account: now.connected_account })
                : t("{app} connected.", { app: app.title }),
            );
            return;
          }
          if (Date.now() - startedAt > SIGN_IN_WATCH_MS) {
            stopWatching();
            setStatusText(
              t("Still waiting on {app}. Finish signing in in your browser, then reopen this screen.", { app: app.title }),
            );
          }
        })();
      }, SIGN_IN_POLL_MS);
    },
    [refresh, stopWatching],
  );

  const apps = SIGN_IN_APP_IDS.map((id) =>
    integrations.find((item) => item.id === id),
  ).filter((item): item is AppIntegrationStatus =>
    Boolean(item) && (item!.owner_setup_complete || isConnected(item!)),
  );

  const connect = useCallback(
    async (app: AppIntegrationStatus) => {
      if (busyId || !canConnect(app)) return;
      const command = CONNECT_COMMAND[app.id];
      if (!command) return;

      setBusyId(app.id);
      setError(null);
      setStatusText(null);
      try {
        const start = await invoke<ConnectStart>(command);
        const browserNote =
          start.browser_opened === false && start.browser_open_error
            ? t("Your browser didn't open automatically: {error}", { error: start.browser_open_error })
            : t("The sign-in page opened in your browser.");
        const codeNote = start.user_code
          ? t("Enter code {code} if the page asks for one.", { code: start.user_code })
          : "";
        setStatusText([t("{app} sign-in started.", { app: app.title }), browserNote, codeNote].filter(Boolean).join(" "));
        watchForConnection(app);
      } catch (nextError) {
        setError(nextError instanceof Error ? nextError.message : String(nextError));
      } finally {
        setBusyId(null);
      }
    },
    [busyId, refresh],
  );

  const connectedCount = apps.filter(isConnected).length;
  const connectableCount = apps.filter(canConnect).length;

  return {
    apps,
    loaded,
    busyId,
    statusText,
    error,
    connect,
    refresh,
    connectedCount,
    connectableCount,
  };
}

// ---------------------------------------------------------------------------
// BrandLogo — the real brand mark for each app, on a clean tile.
// ---------------------------------------------------------------------------

// Exported so Workbench automations can show the same real brand
// marks instead of inventing their own icon per integration.
export function brandMark(id: string) {
  switch (id) {
    case "google-workspace":
      return (
        <svg width="24" height="24" viewBox="0 0 48 48" aria-hidden="true">
          <path fill="#FFC107" d="M43.611 20.083H42V20H24v8h11.303c-1.649 4.657-6.08 8-11.303 8-6.627 0-12-5.373-12-12s5.373-12 12-12c3.059 0 5.842 1.154 7.961 3.039l5.657-5.657C34.046 6.053 29.268 4 24 4 12.955 4 4 12.955 4 24s8.955 20 20 20 20-8.955 20-20c0-1.341-.138-2.65-.389-3.917z" />
          <path fill="#FF3D00" d="M6.306 14.691l6.571 4.819C14.655 15.108 18.961 12 24 12c3.059 0 5.842 1.154 7.961 3.039l5.657-5.657C34.046 6.053 29.268 4 24 4 16.318 4 9.656 8.337 6.306 14.691z" />
          <path fill="#4CAF50" d="M24 44c5.166 0 9.86-1.977 13.409-5.192l-6.19-5.238C29.211 35.091 26.715 36 24 36c-5.202 0-9.619-3.317-11.283-7.946l-6.522 5.025C9.505 39.556 16.227 44 24 44z" />
          <path fill="#1976D2" d="M43.611 20.083H42V20H24v8h11.303c-.792 2.237-2.231 4.166-4.087 5.571l6.19 5.238C36.971 39.205 44 34 44 24c0-1.341-.138-2.65-.389-3.917z" />
        </svg>
      );
    case "microsoft-365":
      return (
        <svg width="21" height="21" viewBox="0 0 23 23" aria-hidden="true">
          <rect x="1" y="1" width="10" height="10" fill="#F25022" />
          <rect x="12" y="1" width="10" height="10" fill="#7FBA00" />
          <rect x="1" y="12" width="10" height="10" fill="#00A4EF" />
          <rect x="12" y="12" width="10" height="10" fill="#FFB900" />
        </svg>
      );
    case "github":
      return (
        <svg width="23" height="23" viewBox="0 0 24 24" fill="#181717" aria-hidden="true">
          <path d="M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113.82-.258.82-.577 0-.285-.01-1.04-.015-2.04-3.338.724-4.042-1.61-4.042-1.61C4.422 18.07 3.633 17.7 3.633 17.7c-1.087-.744.084-.729.084-.729 1.205.084 1.838 1.236 1.838 1.236 1.07 1.835 2.809 1.305 3.495.998.108-.776.417-1.305.76-1.605-2.665-.305-5.467-1.334-5.467-5.931 0-1.311.469-2.381 1.236-3.221-.124-.303-.535-1.524.117-3.176 0 0 1.008-.322 3.301 1.23A11.509 11.509 0 0112 5.803c1.02.005 2.047.138 3.006.404 2.291-1.552 3.297-1.23 3.297-1.23.653 1.653.242 2.874.118 3.176.77.84 1.235 1.911 1.235 3.221 0 4.609-2.807 5.624-5.479 5.921.43.372.823 1.102.823 2.222 0 1.606-.014 2.898-.014 3.293 0 .322.216.694.825.576C20.565 22.092 24 17.592 24 12.297c0-6.627-5.373-12-12-12" />
        </svg>
      );
    case "notion":
      return (
        <svg width="22" height="22" viewBox="0 0 24 24" fill="#0a0a0a" aria-hidden="true">
          <path d="M4.459 4.208c.746.606 1.026.56 2.428.466l13.215-.793c.28 0 .047-.28-.046-.326L17.86 1.968c-.42-.326-.981-.7-2.055-.607L3.01 2.295c-.466.046-.56.28-.374.466l1.823 1.447zm.793 3.08v13.904c0 .747.373 1.027 1.214.98l14.523-.84c.841-.046.935-.56.935-1.167V6.354c0-.606-.233-.933-.748-.887l-15.177.887c-.56.047-.747.327-.747.933zm14.337.745c.093.42 0 .84-.42.888l-.7.14v10.264c-.608.327-1.168.514-1.635.514-.748 0-.935-.234-1.495-.933l-4.577-7.186v6.952l1.448.327s0 .84-1.168.84l-3.222.186c-.093-.186 0-.653.327-.746l.84-.233V9.854L7.822 9.76c-.094-.42.14-1.026.793-1.073l3.456-.233 4.764 7.279v-6.44l-1.215-.139c-.093-.514.28-.887.747-.933z" />
        </svg>
      );
    case "dropbox":
      return (
        <svg width="22" height="22" viewBox="0 0 528 512" fill="#0061FE" aria-hidden="true">
          <path d="M264.4 116.3l-132 84.3 132 84.3-132 84.3L0 284.1l132.3-84.3L0 116.3 132.4 32l132 84.3zM131.6 395.7l132-84.3 132 84.3-132 84.3-132-84.3zm132.8-111.6l132-84.3-132-83.6 131.3-84.3L528 116.3 396.4 200.6 528 284.8l-132.3 84.3-131.3-85z" />
        </svg>
      );
    case "apple":
    case "apple-icloud":
      return (
        <svg width="20" height="20" viewBox="0 0 24 24" fill="#000000" aria-hidden="true">
          <path d="M16.365 1.43c0 1.14-.493 2.27-1.177 3.08-.744.9-1.99 1.57-2.987 1.57-.12 0-.23-.02-.3-.03-.01-.06-.04-.22-.04-.39 0-1.15.572-2.27 1.207-2.98.804-.94 2.142-1.64 3.248-1.68.03.13.05.28.05.43zm4.565 16.4c-.03.07-.463 1.58-1.518 3.12-.945 1.34-1.94 2.71-3.43 2.71-1.517 0-1.9-.88-3.63-.88-1.698 0-2.302.91-3.67.91-1.377 0-2.332-1.26-3.428-2.8-1.287-1.82-2.323-4.63-2.323-7.28 0-4.28 2.797-6.55 5.552-6.55 1.448 0 2.675.95 3.6.95.865 0 2.222-1.01 3.902-1.01.633 0 2.935.06 4.395 2.19-.114.07-2.394 1.4-2.394 4.3 0 3.44 3.028 4.66 3.05 4.67z" />
        </svg>
      );
    default:
      return <span className="text-[15px] font-semibold text-ink">{id.charAt(0).toUpperCase()}</span>;
  }
}

function BrandLogo({ id }: { id: string }) {
  return (
    <div className="flex h-10 w-10 shrink-0 items-center justify-center">
      {brandMark(id)}
    </div>
  );
}

// ---------------------------------------------------------------------------
// ConnectAppRow — one app with its connect/connected state.
// ---------------------------------------------------------------------------

function ConnectAppRow({
  app,
  busyId,
  onConnect,
}: {
  app: AppIntegrationStatus;
  busyId: string | null;
  onConnect: (app: AppIntegrationStatus) => void;
}) {
  const connected = isConnected(app);
  const connectable = canConnect(app);
  const busy = busyId === app.id;

  return (
    <div className="flex items-center gap-3 px-4 py-3.5">
      <BrandLogo id={app.id} />
      <div className="min-w-0 flex-1">
        <div className="text-[14px] font-medium text-ink">{app.title}</div>
        <div className="truncate text-[12px] text-ink-soft">
          {app.connected_account || (APP_BLURB[app.id] ? t(APP_BLURB[app.id]) : app.summary)}
        </div>
      </div>

      {connected ? (
        <span className="shrink-0 inline-flex items-center gap-1 rounded-full bg-[var(--success-bg)] px-2.5 py-1 text-[12px] font-medium text-ink-rich">
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="3" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
            <path d="M20 6 9 17l-5-5" />
          </svg>
          {t("Connected")}
        </span>
      ) : connectable ? (
        <button
          type="button"
          onClick={() => onConnect(app)}
          disabled={Boolean(busyId)}
          className="shrink-0 rounded-lg bg-ink-rich px-4 py-1.5 text-[13px] font-medium text-white shadow-[0_1px_2px_rgba(0,0,0,0.06)] transition-opacity hover:opacity-90 disabled:opacity-40"
        >
          {busy ? t("Opening…") : t("Sign in")}
        </button>
      ) : (
        <span className="shrink-0 rounded-full border border-[var(--hairline)] px-2.5 py-1 text-[12px] font-medium text-ink-soft/60">
          {t("Setup needed")}
        </span>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// ConnectAppsPanel — the full list, used in the onboarding wizard step.
// ---------------------------------------------------------------------------

export function ConnectAppsPanel({ connect }: { connect: UseConnectApps }) {
  const { apps, loaded, busyId, statusText, error } = connect;

  return (
    <div className="flex flex-col gap-3">
      {!loaded && <div className="text-[13px] text-ink-soft">{t("Loading your apps…")}</div>}

      {apps.length > 0 && (
        <div className="divide-y divide-[var(--hairline)]">
          {apps.map((app) => (
            <ConnectAppRow key={app.id} app={app} busyId={busyId} onConnect={connect.connect} />
          ))}
        </div>
      )}

      {loaded && apps.length === 0 && (
        <div className="rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-3 text-[13px] text-ink-soft">
          {t("No sign-in apps are configured in this build yet.")}
        </div>
      )}

      {statusText && (
        <div className="mt-1 rounded-xl bg-[var(--success-bg)] px-4 py-2 text-[12px] leading-5 text-ink-rich">
          {statusText}
        </div>
      )}
      {error && (
        <div className="mt-1 rounded-xl bg-[#FBEDED] px-4 py-2 text-[12px] leading-5 text-[#9c5252]">
          {error}
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// ConnectAppsBanner — compact home-screen reminder for unconnected apps.
// Renders nothing if there is nothing the user can connect, or if dismissed.
// ---------------------------------------------------------------------------

const BANNER_DISMISS_KEY = "gc_connect_banner_dismissed";

export function ConnectAppsBanner() {
  const connect = useConnectApps();
  const { apps, loaded, busyId, statusText, connectableCount } = connect;
  const [dismissed, setDismissed] = useState(
    () => localStorage.getItem(BANNER_DISMISS_KEY) === "1",
  );

  if (dismissed || !loaded || connectableCount === 0) return null;

  const pending = apps.filter((app) => canConnect(app));

  function dismiss() {
    localStorage.setItem(BANNER_DISMISS_KEY, "1");
    setDismissed(true);
  }

  return (
    <div className="mx-auto mt-3 w-full max-w-[680px] rounded-2xl border border-[var(--hairline)] bg-[var(--surface-card)] px-4 py-3 shadow-[0_1px_2px_rgba(0,0,0,0.04)]">
      <div className="flex items-center justify-between gap-3">
        <div className="min-w-0">
          <div className="text-[13px] font-medium text-ink">{t("Connect your apps")}</div>
          <div className="truncate text-[12px] text-ink-soft">
            {t("Sign in once so GreenCube can use Gmail, Calendar, GitHub and more.")}
          </div>
        </div>
        <button
          type="button"
          onClick={dismiss}
          className="shrink-0 rounded-lg px-2 py-1 text-[12px] text-ink-soft transition-colors hover:text-ink"
          aria-label={t("Dismiss")}
        >
          {t("Not now")}
        </button>
      </div>

      <div className="mt-2 flex flex-wrap gap-2">
        {pending.map((app) => (
          <button
            key={app.id}
            type="button"
            onClick={() => connect.connect(app)}
            disabled={Boolean(busyId)}
            className="rounded-xl border border-[var(--hairline)] bg-[var(--surface-card)] px-3 py-1.5 text-[12px] font-medium text-ink transition-colors hover:border-ink hover:text-ink-rich disabled:opacity-40"
          >
            {busyId === app.id ? t("Opening…") : `Connect ${app.title}`}
          </button>
        ))}
      </div>

      {statusText && (
        <div className="mt-2 rounded-lg bg-[var(--success-bg)] px-3 py-1.5 text-[12px] leading-5 text-ink-rich">
          {statusText}
        </div>
      )}
    </div>
  );
}
