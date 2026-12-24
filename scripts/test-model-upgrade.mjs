// A model is only ever replaced by a newer file of itself, or after the person says so.
//   node scripts/test-model-upgrade.mjs
import assert from "node:assert/strict";
import { build } from "esbuild";

const out = await build({ entryPoints: ["src/lib/modelUpgrade.ts"], bundle: true, format: "esm", write: false });
const { upgradeFor } = await import(`data:text/javascript;base64,${Buffer.from(out.outputFiles[0].text).toString("base64")}`);

const own = "C:\\models\\";
const model = (id, extra = {}) => ({ id, filename: `${id}.gguf`, path: `${own}${id}.gguf`, downloaded: false, recommended: false, ...extra });
const suggested = (extra) => model("suggested", { recommended: true, ...extra });
const mine = model("mine", { downloaded: true });
const other = model("other", { downloaded: true });

// Another model is never swapped without asking.
assert.equal(upgradeFor([suggested(), mine], "mine").sameModel, false);
// What would be replaced is the model in use, not the first one installed.
assert.equal(upgradeFor([other, suggested(), mine], "mine").oldModel.id, "mine");
// Several installed and none chosen: nobody can say which one to replace.
assert.equal(upgradeFor([other, suggested(), mine], null), null);
assert.equal(upgradeFor([suggested(), mine], null).oldModel.id, "mine");
// Files GreenCube did not download are left alone.
assert.equal(upgradeFor([suggested(), model("custom:x", { downloaded: true })], "custom:x"), null);
assert.equal(upgradeFor([suggested(), model("mine", { downloaded: true, path: "D:\\LM Studio\\mine.gguf" })], "mine"), null);
// Already on the suggested one: only a newer file of it counts.
assert.equal(upgradeFor([suggested({ downloaded: true }), mine], "mine"), null);
assert.equal(upgradeFor([suggested({ downloaded: true, upgrade_available: true })], "suggested").sameModel, true);
assert.equal(upgradeFor([suggested({ downloaded: true, upgrade_available: true })], null).sameModel, true);
// Working on another model: an old file of the suggested one must not move them to it.
assert.equal(upgradeFor([suggested({ downloaded: true, upgrade_available: true }), mine], "mine"), null);
console.log("model upgrade: OK");
