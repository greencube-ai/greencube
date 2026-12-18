import { build } from "esbuild";

// Bundle TypeScript in memory using the existing build dependency.
const result = await build({
  entryPoints: ["scripts/workbench.test.ts"],
  bundle: true,
  write: false,
  platform: "node",
  format: "esm",
  // Vite's word for finding the language files; outside Vite the tests run in English.
  define: { "import.meta.glob": "__noLanguageFiles" },
  banner: { js: "const __noLanguageFiles = () => ({});" },
});
await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].contents).toString("base64")}`);
