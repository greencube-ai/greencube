import { build } from "esbuild";

// Bundle TypeScript in memory using the existing build dependency — the same
// way scripts/test-workbench.mjs runs its tests.
const result = await build({
  entryPoints: ["scripts/entitlement.test.ts"],
  bundle: true,
  write: false,
  platform: "node",
  format: "esm",
});
await import(`data:text/javascript;base64,${Buffer.from(result.outputFiles[0].contents).toString("base64")}`);
