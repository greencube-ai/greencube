import { build } from "esbuild";

// Bundle TypeScript in memory, as scripts/test-math-in-html.mjs does.
const result = await build({
  entryPoints: ["scripts/htmlTables.test.ts"],
  bundle: true,
  write: false,
  platform: "node",
  format: "esm",
});
await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].contents).toString("base64")}`);
