import { Component, useState, type ErrorInfo, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t } from "../../i18n";
import TurtleMood from "../brand/TurtleMood";

// If a screen breaks while drawing, React used to leave a blank white window
// with no way out. Now: what happened, what is safe, and the way out
// (design 09, approved 2026-11-08).

export class CrashBoundary extends Component<{ children: ReactNode }, { error: Error | null }> {
  state: { error: Error | null } = { error: null };

  static getDerivedStateFromError(error: Error) {
    return { error };
  }

  componentDidCatch(error: Error, info: ErrorInfo) {
    console.error("[crash] screen failed to draw:", error, info.componentStack);
    // Into the app's log, so "Save logs" carries it: the console alone never reached it, and a
    // crash in the robot's run left no trace of what broke (19 Nov).
    invoke("log_ui_crash", { message: String(error?.message ?? error), whereInScreen: info.componentStack ?? "" }).catch(() => {});
  }

  render() {
    if (this.state.error) return <CrashScreen error={this.state.error} />;
    return this.props.children;
  }
}

function CrashScreen({ error }: { error: Error }) {
  const [saved, setSaved] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);
  return (
    <div className="flex h-screen flex-col items-center justify-center bg-cream px-8 text-center text-ink">
      <TurtleMood mood="sad" width={96} />
      <h1 className="m-0 mt-3 text-[30px] leading-tight" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
        {t("Something broke on our side")}
      </h1>
      <p className="mt-2 max-w-[440px] text-[14.5px] leading-relaxed text-ink-soft">
        {t("Your chats and files are safe. Reopening fixes it almost every time. If it happens again, send us the logs and we'll fix it.")}
      </p>
      <div className="mt-5 flex gap-2">
        <button
          type="button"
          onClick={() => window.location.reload()}
          className="cursor-pointer rounded-xl border-0 bg-ink-rich px-5 py-2.5 text-[14px] text-white"
        >
          {t("Reopen GreenCube")}
        </button>
        <button
          type="button"
          onClick={() => {
            setFailed(false);
            invoke<string>("save_logs_bundle", { includeLatestChat: false })
              .then((path) => setSaved(path))
              .catch(() => setFailed(true));
          }}
          className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-4 py-2.5 text-[13.5px] text-ink"
        >
          {t("Save logs for us")}
        </button>
      </div>
      {saved && (
        <p className="mt-3 max-w-[480px] break-words text-[12.5px] text-ink-soft">
          {t("Saved to {path}. Attach it to an email to support@greencube.app.", { path: saved })}
        </p>
      )}
      {failed && <p className="mt-3 text-[12.5px] text-ink-soft">{t("The logs couldn't be saved. Please email support@greencube.app instead.")}</p>}
      <details className="mt-4 max-w-[520px] text-[11.5px] text-ink-faint">
        <summary className="cursor-pointer">{t("Details")}</summary>
        <div className="mt-1 break-words font-mono">{error.message}</div>
      </details>
    </div>
  );
}
