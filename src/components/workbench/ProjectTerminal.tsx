import { useEffect, useRef } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { Terminal as XTerm } from "@xterm/xterm";
import { FitAddon } from "@xterm/addon-fit";
import "@xterm/xterm/css/xterm.css";

// A real shell in the project folder, like VS Code's terminal. The shell keeps
// running while the panel is hidden (a dev server started here survives a
// closed panel), and ends when the project changes or GreenCube quits.

interface TerminalOutputEvent {
  id: string;
  data: string;
}

// Muted ANSI colours that stay readable on cream paper.
const CREAM_THEME = {
  background: "#f7f3eb",
  foreground: "#2b2824",
  cursor: "#6e7a3c",
  cursorAccent: "#f7f3eb",
  selectionBackground: "#7e8a5a40",
  black: "#2b2824",
  red: "#9c5252",
  green: "#5e7a3a",
  yellow: "#8a6a1f",
  blue: "#3f6a8a",
  magenta: "#7c5295",
  cyan: "#2f6f73",
  white: "#8a8580",
  brightBlack: "#6b665e",
  brightRed: "#b45f5f",
  brightGreen: "#6e7a3c",
  brightYellow: "#9d7a26",
  brightBlue: "#4a7aa0",
  brightMagenta: "#8e62a8",
  brightCyan: "#3a8085",
  brightWhite: "#555555",
};

export default function ProjectTerminal({
  folder,
  visible,
  env,
  run,
}: {
  folder: string;
  visible: boolean;
  /** Settings for the shell, such as a coding agent's server address. */
  env?: Record<string, string>;
  /** Lines typed in when the shell first starts (not when it is restarted). */
  run?: string[];
}) {
  const hostRef = useRef<HTMLDivElement>(null);
  // Read when the shell starts; a new agent or folder remounts this panel.
  const envRef = useRef(env);
  const runRef = useRef(run);
  const termRef = useRef<XTerm | null>(null);
  const fitRef = useRef<FitAddon | null>(null);
  const idRef = useRef<string | null>(null);

  useEffect(() => {
    const host = hostRef.current;
    if (!host) return;
    let disposed = false;
    let exited = false;
    const term = new XTerm({
      theme: CREAM_THEME,
      fontFamily: 'ui-monospace, "JetBrains Mono", "Cascadia Mono", Consolas, monospace',
      fontSize: 12.5,
      lineHeight: 1.25,
      cursorBlink: true,
      scrollback: 5_000,
      allowProposedApi: false,
    });
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(host);
    termRef.current = term;
    fitRef.current = fit;
    try {
      fit.fit();
    } catch {
      // Hidden hosts have no size yet; the resize observer fits it later.
    }

    let firstStart = true;
    const start = () => {
      exited = false;
      const run = firstStart ? runRef.current : undefined;
      firstStart = false;
      invoke<string>("terminal_start", { folder, cols: term.cols, rows: term.rows, env: envRef.current, run })
        .then((id) => {
          if (disposed) {
            void invoke("terminal_close", { id });
            return;
          }
          idRef.current = id;
        })
        .catch((error) => term.writeln(`\r\n${String(error).replace(/^Error:\s*/, "")}`));
    };

    const unlistenOutput = listen<TerminalOutputEvent>("terminal-output", (event) => {
      if (event.payload.id === idRef.current) term.write(event.payload.data);
    });
    const unlistenExit = listen<{ id: string }>("terminal-exit", (event) => {
      if (event.payload.id !== idRef.current) return;
      idRef.current = null;
      exited = true;
      term.writeln("\r\n\x1b[90mThe shell ended. Press Enter to start a new one.\x1b[0m");
    });

    const input = term.onData((data) => {
      if (exited) {
        if (data === "\r") {
          term.clear();
          start();
        }
        return;
      }
      const id = idRef.current;
      if (id) void invoke("terminal_write", { id, data }).catch(() => {});
    });

    const observer = new ResizeObserver(() => {
      if (!host.offsetParent) return;
      try {
        fit.fit();
      } catch {
        return;
      }
      const id = idRef.current;
      if (id) void invoke("terminal_resize", { id, cols: term.cols, rows: term.rows }).catch(() => {});
    });
    observer.observe(host);

    start();

    return () => {
      disposed = true;
      observer.disconnect();
      input.dispose();
      void unlistenOutput.then((stop) => stop());
      void unlistenExit.then((stop) => stop());
      const id = idRef.current;
      idRef.current = null;
      if (id) void invoke("terminal_close", { id });
      term.dispose();
      termRef.current = null;
      fitRef.current = null;
    };
  }, [folder]);

  // Coming back into view: fit to the panel and take the keyboard.
  useEffect(() => {
    if (!visible) return;
    const frame = requestAnimationFrame(() => {
      try {
        fitRef.current?.fit();
      } catch {
        // not laid out yet
      }
      termRef.current?.focus();
    });
    return () => cancelAnimationFrame(frame);
  }, [visible]);

  return <div ref={hostRef} className="h-full w-full px-3 pt-2" />;
}
