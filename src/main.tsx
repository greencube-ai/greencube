import React from "react";
import ReactDOM from "react-dom/client";
import App from "./App";
import { CrashBoundary } from "./components/messages/CrashScreen";
import { invoke } from "@tauri-apps/api/core";
import { loadLanguage, savedLanguage, systemLanguage, t } from "./i18n";
import "katex/dist/katex.min.css";
import "./styles/index.css";

const root = ReactDOM.createRoot(document.getElementById("root")!);

function start(code: string) {
  void loadLanguage(code).then(() => {
    // The tray menu is made by the app before any words are loaded.
    invoke("set_tray_words", { open: t("Open GreenCube"), quit: t("Quit") }).catch(() => {});
    root.render(
      <React.StrictMode>
        <CrashBoundary>
          <App />
        </CrashBoundary>
      </React.StrictMode>,
    );
  });
}

// The app's words are loaded before it draws, so every screen is in one
// language from the first frame. A first launch starts in the Windows language
// (what the old picker grid pre-selected anyway); the sign-in screen has a
// switch in the corner, and Settings > You changes it later.
start(savedLanguage() ?? systemLanguage());
