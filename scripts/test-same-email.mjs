// Whether a Send card says that its text is another person's email again (src/lib/sameEmail.ts).
//   node scripts/test-same-email.mjs
import assert from "node:assert/strict";
import { build } from "esbuild";

const { outputFiles } = await build({ entryPoints: ["src/lib/sameEmail.ts"], bundle: true, write: false, format: "esm" });
const { sameTextAsTo } = await import(`data:text/javascript;base64,${Buffer.from(outputFiles[0].text).toString("base64")}`);
const card = (to, body, status = "draft", kind = "mail") => ({ kind, to, body, status });
const boiler = card("ruth@example.org", "Hi Ruth,\n\nThe boiler man comes on Friday at nine.\n\nBest regards,\nSam");

const says = (body, to, cards) => sameTextAsTo(body, to, cards);
assert.equal(says("Dear Omar,\n\nThe boiler man comes on Friday, at nine!\n\nThanks", "omar@example.org", [boiler]), "ruth@example.org", "another greeting, the same text");
assert.equal(says("Hi Omar,\n\nYour ladder is back in the shed now.\n\nBest regards,\nSam", "omar@example.org", [boiler]), null, "only the goodbye is the same");
assert.equal(says("The boiler man comes on Friday at nine.\nPlease leave the side door open.", "omar@example.org", [boiler]), null, "a line of its own");
assert.equal(says(boiler.body, "Ruth@example.org", [boiler]), null, "the same person");
assert.equal(says(boiler.body, "omar@example.org", [{ ...boiler, status: "replaced" }]), null, "an earlier version");
assert.equal(says(boiler.body, "omar@example.org", [{ ...boiler, kind: "whatsapp" }]), null, "a WhatsApp");
assert.equal(says("Thanks!\nSam", "omar@example.org", [card("ruth@example.org", "Thanks!\nSam")]), null, "too short to tell");
assert.equal(says("金曜日の九時に業者が来ます。", "omar@example.org", [card("ruth@example.org", "ルースさん\n金曜日の九時に業者が来ます。")]), "ruth@example.org", "written without spaces");
assert.equal(says("", "omar@example.org", [boiler]), null);
console.log("same email: ok");
