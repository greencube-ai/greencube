import { build } from "esbuild";

// Bundle TypeScript in memory, as scripts/test-html-tables.mjs does.
const result = await build({
  entryPoints: ["scripts/lineBreakTags.test.tsx"],
  bundle: true,
  write: false,
  platform: "node",
  format: "esm",
  jsx: "automatic",
  // Vite fills this one in; the test needs no translations.
  define: { "import.meta.glob": "noLocales" },
  // React for the server is CommonJS and asks for Node's own modules.
  banner: { js: `import { createRequire } from "node:module"; const require = createRequire(${JSON.stringify(import.meta.url)}); const noLocales = () => ({});` },
});
await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].contents).toString("base64")}`);
