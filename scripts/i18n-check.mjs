// The app's words, and how complete each language is.
//
//   node scripts/i18n-check.mjs            how many words each language is missing
//   node scripts/i18n-check.mjs --keys     every English text, one JSON array (for translating)
//   node scripts/i18n-check.mjs --missing es   the English texts es.json does not have yet
//   node scripts/i18n-check.mjs --by-file  how many texts each file has
//
// The English text is the key (see src/i18n/index.ts). The words are found in
// t("..."), tr("...") and msg("...") calls. A translation must keep every
// {name} the English has, or a value would vanish from the sentence.
import fs from "node:fs";
import path from "node:path";
import ts from "typescript";

const ROOT = path.resolve(path.dirname(new URL(import.meta.url).pathname.replace(/^\/(\w:)/, "$1")), "..");
const SRC = path.join(ROOT, "src");
const LOCALES = path.join(SRC, "i18n", "locales");

function files(dir) {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = path.join(dir, entry.name);
    if (entry.isDirectory()) return files(full);
    return /\.tsx?$/.test(entry.name) && !entry.name.endsWith(".d.ts") ? [full] : [];
  });
}

function englishKeys() {
  const keys = new Map();
  for (const file of files(SRC)) {
    const source = ts.createSourceFile(file, fs.readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true,
      file.endsWith("x") ? ts.ScriptKind.TSX : ts.ScriptKind.TS);
    const visit = (node) => {
      if (ts.isCallExpression(node) && ["t", "tr", "msg"].includes(node.expression.getText(source))) {
        const first = node.arguments[0];
        if (first && (ts.isStringLiteral(first) || ts.isNoSubstitutionTemplateLiteral(first)) && first.text.trim()) {
          if (!keys.has(first.text)) keys.set(first.text, path.relative(SRC, file).split(path.sep).join("/"));
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  return keys;
}

const placeholders = (text) => [...text.matchAll(/\{(\w+)\}/g)].map((match) => match[1]).sort().join(",");

const keys = englishKeys();
const args = process.argv.slice(2);

if (args[0] === "--keys") {
  process.stdout.write(JSON.stringify([...keys.keys()], null, 1));
} else if (args[0] === "--missing") {
  const file = path.join(LOCALES, `${args[1]}.json`);
  const have = fs.existsSync(file) ? JSON.parse(fs.readFileSync(file, "utf8")) : {};
  process.stdout.write(JSON.stringify([...keys.keys()].filter((key) => !have[key]), null, 1));
} else if (!["--by-file", "--keys-with-files"].includes(args[0])) {
  console.log(`${keys.size} English texts`);
  let broken = 0;
  for (const name of fs.existsSync(LOCALES) ? fs.readdirSync(LOCALES).sort() : []) {
    const words = JSON.parse(fs.readFileSync(path.join(LOCALES, name), "utf8"));
    const missing = [...keys.keys()].filter((key) => !words[key]).length;
    const unused = Object.keys(words).filter((key) => !keys.has(key)).length;
    const bad = Object.entries(words).filter(([key, value]) => keys.has(key) && placeholders(key) !== placeholders(value));
    broken += bad.length;
    console.log(`${name.padEnd(11)} missing ${String(missing).padStart(4)}  unused ${String(unused).padStart(4)}  wrong {names} ${bad.length}`);
    for (const [key, value] of bad.slice(0, 5)) console.log(`   ${JSON.stringify(key)} -> ${JSON.stringify(value)}`);
  }
  if (broken) process.exitCode = 1;
}

if (args[0] === "--by-file") {
  const counts = {};
  for (const file of keys.values()) counts[file] = (counts[file] ?? 0) + 1;
  for (const [file, count] of Object.entries(counts).sort((a, b) => b[1] - a[1])) console.log(String(count).padStart(5), file);
}

if (args[0] === "--keys-with-files") {
  process.stdout.write(JSON.stringify([...keys.entries()], null, 1));
}
