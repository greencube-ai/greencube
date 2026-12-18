#!/usr/bin/env node
// Every DLL app.exe imports must sit beside it or come with Windows. Run on the
// installer's unpacked contents: a DLL the app links to but the installer leaves
// out stops the app before its first window, on every PC.
// Usage: node scripts/check-app-imports.mjs <folder holding app.exe>

import { existsSync, readFileSync } from "node:fs";
import { join } from "node:path";

const dir = process.argv[2];
if (!dir) {
  console.error("Usage: node scripts/check-app-imports.mjs <folder holding app.exe>");
  process.exit(2);
}
const exe = join(dir, "app.exe");
if (!existsSync(exe)) {
  console.error(`No app.exe in ${dir}`);
  process.exit(2);
}

// The DLL names in a PE file's import directory.
function imports(file) {
  const pe = readFileSync(file);
  const header = pe.readUInt32LE(0x3c);
  const sections = pe.readUInt16LE(header + 6);
  const optionalSize = pe.readUInt16LE(header + 20);
  const optional = header + 24;
  const dataDirectories = optional + (pe.readUInt16LE(optional) === 0x20b ? 112 : 96);
  const importRva = pe.readUInt32LE(dataDirectories + 8);
  const table = [];
  for (let i = 0; i < sections; i++) {
    const at = optional + optionalSize + i * 40;
    table.push({ size: Math.max(pe.readUInt32LE(at + 8), pe.readUInt32LE(at + 16)), rva: pe.readUInt32LE(at + 12), raw: pe.readUInt32LE(at + 20) });
  }
  const offset = (rva) => {
    const section = table.find((s) => rva >= s.rva && rva < s.rva + s.size);
    if (!section) throw new Error(`RVA ${rva} is outside every section of ${file}`);
    return rva - section.rva + section.raw;
  };
  const names = [];
  for (let at = offset(importRva); ; at += 20) {
    const nameRva = pe.readUInt32LE(at + 12);
    if (nameRva === 0) break;
    const start = offset(nameRva);
    names.push(pe.toString("latin1", start, pe.indexOf(0, start)));
  }
  return names;
}

const system32 = join(process.env.SystemRoot || "C:\\Windows", "System32");
const needed = imports(exe).filter((name) => !/^(api|ext)-ms-/i.test(name));
const missing = needed.filter((name) => !existsSync(join(dir, name)) && !existsSync(join(system32, name)));
if (missing.length) {
  console.error(`app.exe needs ${missing.join(", ")}, which the installer does not carry and Windows does not have.`);
  process.exit(1);
}
console.log(`app.exe imports ${needed.length} DLLs; each is beside it or in Windows.`);
