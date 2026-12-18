// The app's words in the person's language. The English text is the key:
// t("Delete chat") finds "Borrar chat" in es.json, and anything not yet
// translated stays English rather than showing a key. The language is picked
// once, on the first launch, and loaded before the app draws anything, so t()
// is a plain function and no screen has to wait for it.

import { createElement, Fragment, type ReactNode } from "react";

export interface Language {
  code: string;
  /** The language's own name, as its speakers write it. */
  name: string;
  /** Written right to left. */
  rtl?: boolean;
}

export const LANGUAGES: Language[] = [
  { code: "en", name: "English" },
  { code: "es", name: "Español" },
  { code: "pt", name: "Português" },
  { code: "fr", name: "Français" },
  { code: "de", name: "Deutsch" },
  { code: "it", name: "Italiano" },
  { code: "nl", name: "Nederlands" },
  { code: "pl", name: "Polski" },
  { code: "tr", name: "Türkçe" },
  { code: "ru", name: "Русский" },
  { code: "uk", name: "Українська" },
  { code: "ar", name: "العربية", rtl: true },
  { code: "hi", name: "हिन्दी" },
  { code: "id", name: "Bahasa Indonesia" },
  { code: "vi", name: "Tiếng Việt" },
  { code: "th", name: "ไทย" },
  { code: "ja", name: "日本語" },
  { code: "ko", name: "한국어" },
  { code: "zh-CN", name: "简体中文" },
  { code: "zh-TW", name: "繁體中文" },
];

const STORAGE_KEY = "greencube.language";

const files = import.meta.glob<Record<string, string>>("./locales/*.json", { import: "default" });

let dictionary: Record<string, string> = {};
let current = "en";

/** The language picked on the first launch, or null if none was picked yet. */
export function savedLanguage(): string | null {
  try {
    const code = localStorage.getItem(STORAGE_KEY);
    return code && LANGUAGES.some((language) => language.code === code) ? code : null;
  } catch {
    return null;
  }
}

/** The Windows language when the app has it, to put first in the picker. */
export function systemLanguage(): string {
  const tags = navigator.languages?.length ? navigator.languages : [navigator.language];
  for (const tag of tags) {
    const lower = tag.toLowerCase();
    if (lower.startsWith("zh")) return /tw|hk|mo|hant/.test(lower) ? "zh-TW" : "zh-CN";
    const exact = LANGUAGES.find((language) => language.code === lower.split("-")[0]);
    if (exact) return exact.code;
  }
  return "en";
}

export function currentLanguage(): string {
  return current;
}

/** "5 minutes ago" in the person's language, from the browser's own words for
 *  every language (Spanish screens said "5 minutes ago" in English, 2026-10-23).
 *  `short` gives the narrow form ("5 min ago", "hace 5 min"). */
export function timeAgo(unixSeconds: number, short = false): string {
  const diff = Math.max(0, Date.now() / 1000 - unixSeconds);
  let rtf: Intl.RelativeTimeFormat;
  try {
    rtf = new Intl.RelativeTimeFormat(current, { numeric: "auto", style: short ? "narrow" : "long" });
  } catch {
    rtf = new Intl.RelativeTimeFormat("en", { numeric: "auto", style: short ? "narrow" : "long" });
  }
  if (diff < 60) return rtf.format(0, "second");
  if (diff < 3600) return rtf.format(-Math.floor(diff / 60), "minute");
  if (diff < 86400) return rtf.format(-Math.floor(diff / 3600), "hour");
  if (diff < 7 * 86400) return rtf.format(-Math.floor(diff / 86400), "day");
  if (diff < 30 * 86400) return rtf.format(-Math.floor(diff / (7 * 86400)), "week");
  if (diff < 365 * 86400) return rtf.format(-Math.floor(diff / (30 * 86400)), "month");
  return rtf.format(-Math.floor(diff / (365 * 86400)), "year");
}

/** Loads a language's words and remembers the choice. */
export async function loadLanguage(code: string): Promise<void> {
  const loader = code === "en" ? undefined : files[`./locales/${code}.json`];
  dictionary = loader ? await loader() : {};
  current = loader ? code : "en";
  // Only the language, not the direction: the layout is built left to right,
  // and turning it round for Arabic needs its own pass over every screen.
  document.documentElement.lang = current;
  try {
    localStorage.setItem(STORAGE_KEY, current);
  } catch {
    // storage unavailable: the picker shows again next launch
  }
}

/**
 * The text in the person's language. `{name}` in the text is filled from
 * `values`: t("Downloading {model}…", { model }) keeps the word order each
 * language needs.
 */
export function t(text: string, values?: Record<string, string | number>): string {
  const translated = dictionary[text] || text;
  if (!values) return translated;
  return translated.replace(/\{(\w+)\}/g, (all, name: string) =>
    name in values ? String(values[name]) : all,
  );
}

/**
 * Like t(), for a sentence with a part drawn differently (a bold name, a
 * link): t("We sent a code to {email}.", { email: <b>{email}</b> }) keeps
 * the whole sentence together, so each language can put the part where it
 * belongs instead of translating the pieces around it.
 */
export function tr(text: string, parts: Record<string, ReactNode>): ReactNode[] {
  return (dictionary[text] || text).split(/(\{\w+\})/).map((piece, index) => {
    const name = piece.match(/^\{(\w+)\}$/)?.[1];
    if (name && name in parts) return createElement(Fragment, { key: index }, parts[name]);
    return piece;
  });
}

/**
 * Marks English kept in a list made when the file loads (menu labels, filter
 * names), before the language is known. It is translated where it is shown,
 * with t(label); the mark is how the word list finds it.
 */
export function msg(text: string): string {
  return text;
}
