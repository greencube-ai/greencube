import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, resolve } from "node:path";
import { execSync } from "node:child_process";

const root = resolve(import.meta.dirname, "..");
const scope = readFileSync(resolve(root, "src/releaseScope.ts"), "utf8");
const enabled = /const\s+PHONE_AGENTS_IN_THIS_RELEASE\s*=\s*true\b/.test(scope);
const outFile = resolve(root, "whatsapp-bridge/dist/bridge.cjs");

mkdirSync(dirname(outFile), { recursive: true });

if (!enabled) {
  writeFileSync(
    outFile,
    "// Phone agents are gated off in src/releaseScope.ts (PHONE_AGENTS_IN_THIS_RELEASE = false).\n" +
      "console.error('Phone agents are disabled in this release.');\n" +
      "process.exit(1);\n",
    "utf8",
  );
  console.log("[build:whatsapp] PHONE_AGENTS_IN_THIS_RELEASE=false -> wrote 160-byte stub (saved ~4.9 MB)");
  process.exit(0);
}

execSync("npm run prepare:whatsapp", { cwd: root, stdio: "inherit" });
execSync(
  "npx esbuild whatsapp-bridge/bridge.mjs --bundle --minify --platform=node --format=cjs --outfile=whatsapp-bridge/dist/bridge.cjs",
  { cwd: root, stdio: "inherit" },
);
