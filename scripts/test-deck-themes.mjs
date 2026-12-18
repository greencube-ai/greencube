import { build } from "esbuild";

// Bundle TypeScript in memory, as scripts/test-entitlement.mjs does.
const result = await build({
  entryPoints: ["scripts/deckThemes.test.ts"],
  bundle: true,
  write: false,
  platform: "node",
  format: "esm",
});
await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].contents).toString("base64")}`);
