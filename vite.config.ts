import { readFileSync } from "node:fs";
import { resolve } from "node:path";
import { defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

// When Developer Code mode is off in src/releaseScope.ts, skip bundling the
// ~13.4 MB Monaco editor + language workers into the shipped binary. Flipping
// DEVELOPER_CODE_IN_THIS_RELEASE = true automatically brings them right back.
function gateDeveloperCode(): Plugin {
  const scope = readFileSync(resolve(import.meta.dirname, "src/releaseScope.ts"), "utf8");
  const enabled = /const\s+DEVELOPER_CODE_IN_THIS_RELEASE\s*=\s*true\b/.test(scope);
  const virtualId = "\0greencube-code-workspace-stub";
  return {
    name: "greencube-gate-developer-code",
    enforce: "pre",
    resolveId(source, importer) {
      if (
        !enabled &&
        (source === "./CodeWorkspace" || source.replace(/\\/g, "/").endsWith("/CodeWorkspace")) &&
        importer &&
        importer.replace(/\\/g, "/").includes("Workbench.tsx")
      ) {
        return virtualId;
      }
      return null;
    },
    load(id) {
      if (id === virtualId) {
        return "export default function CodeWorkspace() { return null; }\n";
      }
      return null;
    },
  };
}

// Windows WebView2 (Chromium 130+), macOS WKWebView and modern WebKitGTK all
// load WOFF2 natively. Stripping the 40 legacy KaTeX .ttf/.woff fallback fonts
// removes ~780 KB of dead embedded assets from dist/ and app.exe while keeping
// every KaTeX .woff2 font intact.
function stripLegacyKatexFonts(): Plugin {
  return {
    name: "greencube-strip-legacy-katex-fonts",
    generateBundle(_options, bundle) {
      for (const fileName of Object.keys(bundle)) {
        if (/KaTeX_.*\.(?:ttf|woff)$/i.test(fileName)) {
          delete bundle[fileName];
        }
      }
      for (const item of Object.values(bundle)) {
        if (item.type === "asset" && item.fileName.endsWith(".css") && typeof item.source === "string") {
          item.source = item.source
            .replace(/,?\s*url\([^)]*KaTeX_[^)]*\.(?:woff|ttf)\)\s*format\([^)]*\)/gi, "")
            .replace(/src:\s*,/g, "src:");
        }
      }
    },
  };
}

export default defineConfig({
  plugins: [gateDeveloperCode(), stripLegacyKatexFonts(), react()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    host: false,
    hmr: {
      protocol: "ws",
      host: "localhost",
      port: 1421,
    },
    watch: {
      ignored: ["**/src-tauri/**"],
    },
  },
});
