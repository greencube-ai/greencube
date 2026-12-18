import { loader } from "@monaco-editor/react";
import * as monaco from "monaco-editor";
import editorWorker from "monaco-editor/editor/editor.worker.js?worker";
import cssWorker from "monaco-editor/language/css/css.worker.js?worker";
import htmlWorker from "monaco-editor/language/html/html.worker.js?worker";
import jsonWorker from "monaco-editor/language/json/json.worker.js?worker";
import tsWorker from "monaco-editor/language/typescript/ts.worker.js?worker";

type MonacoWorkerEnvironment = {
  getWorker: (_moduleId: string, label: string) => Worker;
};

(self as typeof self & { MonacoEnvironment: MonacoWorkerEnvironment }).MonacoEnvironment = {
  getWorker(_moduleId, label) {
    if (label === "json") return new jsonWorker();
    if (label === "css" || label === "scss" || label === "less") return new cssWorker();
    if (label === "html" || label === "handlebars" || label === "razor") return new htmlWorker();
    if (label === "typescript" || label === "javascript") return new tsWorker();
    return new editorWorker();
  },
};

loader.config({ monaco });

// Cream, like the app around it. Syntax colours are muted so the page still
// reads as GreenCube rather than a pasted-in IDE.
monaco.editor.defineTheme("greencube-light", {
  base: "vs",
  inherit: true,
  rules: [
    { token: "comment", foreground: "8a8f78", fontStyle: "italic" },
    { token: "keyword", foreground: "7c5295" },
    { token: "string", foreground: "8a6a1f" },
    { token: "number", foreground: "5e7a3a" },
    { token: "type", foreground: "2f6f73" },
    { token: "tag", foreground: "7c5295" },
    { token: "attribute.name", foreground: "5e7a3a" },
  ],
  colors: {
    "editor.background": "#fbf8f1",
    "editor.foreground": "#2b2824",
    "editorLineNumber.foreground": "#b9b2a6",
    "editorLineNumber.activeForeground": "#6b665e",
    "editor.lineHighlightBackground": "#f3eee4",
    "editor.lineHighlightBorder": "#00000000",
    "editor.selectionBackground": "#7e8a5a40",
    "editor.inactiveSelectionBackground": "#7e8a5a22",
    "editorCursor.foreground": "#6e7a3c",
    "editorIndentGuide.background1": "#e8e2d6",
    "editorIndentGuide.activeBackground1": "#cfc7b8",
    "editorWidget.background": "#f7f3eb",
    "editorWidget.border": "#e5dfd4",
    "minimap.background": "#fbf8f1",
    "scrollbarSlider.background": "#d9d2c566",
    "scrollbarSlider.hoverBackground": "#c9c1b288",
    "diffEditor.insertedTextBackground": "#7e8a5a26",
    "diffEditor.removedTextBackground": "#9c525222",
  },
});

export default monaco;
