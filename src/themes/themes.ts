// App themes (Hector, 18-19 Nov): the plain looks (Paper, Light, Dark), six illustrated
// scenes with the turtle, and your own wallpaper.
//
// Plain looks colour the whole app: their tokens (styles/tokens.css names) go on <html>.
// Pictures are for the HOME screen only (Hector, 19 Nov: "keep them only in the homepage,
// and when you chat it just goes white"): their tokens are scoped to the home view's
// <main> by a small generated stylesheet, so the chat, Code, Images and every other
// screen keep the normal look. "New each time" (the default) picks another scene each
// time the app opens, not each chat.
//
// Switches on <html>: data-gc-theme (the choice), data-gc-scene (a picture is behind the
// home screen), data-gc-dark (plain Dark: light text everywhere), data-gc-homedark (a
// night picture: light text on the home screen only).

import { msg } from "../i18n";

export type ThemeId = "rotate" | "paper" | "light" | "dark" | "dragon" | "moon" | "space" | "snow" | "desert" | "bloom" | "wallpaper";
export type SceneId = "dragon" | "moon" | "space" | "snow" | "desert" | "bloom";

export interface Theme {
  id: ThemeId;
  name: string;
  scene?: SceneId;
  dark: boolean;
  /** What the picker tile shows behind the name when there is no scene to draw. */
  swatch: string;
  tokens: Record<string, string>;
}

const STORAGE_KEY = "gc-theme";
const WALLPAPER_KEY = "gc-wallpaper";
const MOTION_KEY = "gc-theme-motion";
const LAST_SCENE_KEY = "gc-theme-last-scene";
/** The home view's root (components/MainArea.tsx); the only place a picture shows. */
export const HOME_VIEW = "main.justify-center.bg-cream";
export const THEME_EVENT = "gc-theme-changed";

/** The accent family from one colour: buttons, the cube, links, active rows. */
function accent(main: string, strong: string, ink: string, contrast: string, rgb: string): Record<string, string> {
  return {
    "--accent": main,
    "--accent-strong": strong,
    "--accent-ink": ink,
    "--accent-on-dark": strong,
    "--accent-contrast": contrast,
    "--accent-tint": `rgba(${rgb}, 0.16)`,
    "--accent-tint-strong": `rgba(${rgb}, 0.28)`,
  };
}

/** Glass surfaces over a light picture: the picture shows through, the text stays dark. */
function lightGlass(rgb: string, page: string, sidebarRgb = rgb): Record<string, string> {
  return {
    "--gc-page": page,
    "--cream": page,
    "--gc-glass": `rgba(${rgb}, 0.80)`,
    // Near-solid, for what floats straight on the picture (the composer).
    "--gc-solid": `rgba(${rgb}, 0.96)`,
    // The soft calm patch behind the home column, so small text reads on any picture.
    "--gc-veil": `rgba(${rgb}, 0.70)`,
    // Behind the water counter.
    "--gc-pill": `rgba(${rgb}, 0.82)`,
    "--sidebar-bg": `rgba(${sidebarRgb}, 0.62)`,
    "--sidebar-hover": "rgba(31, 27, 22, 0.07)",
    "--sidebar-active": "rgba(31, 27, 22, 0.11)",
    "--surface-card": `rgba(${rgb}, 0.86)`,
    "--surface-warm": `rgba(${rgb}, 0.88)`,
    "--surface-elevated": `rgba(${rgb}, 0.94)`,
    "--surface-sunken": "rgba(31, 27, 22, 0.06)",
    "--chip-warm": "rgba(31, 27, 22, 0.08)",
  };
}

/** Night surfaces: dark glass, light text. Every ink and line token flips. */
function darkGlass(rgb: string, page: string, text: string, reading: string, soft: string, faint: string, onInk: string): Record<string, string> {
  return {
    "--gc-page": page,
    "--cream": page,
    "--gc-glass": `rgba(${rgb}, 0.76)`,
    "--gc-solid": `rgba(${rgb}, 0.95)`,
    "--gc-veil": `rgba(${rgb}, 0.66)`,
    "--gc-pill": `rgba(${rgb}, 0.80)`,
    "--gc-on-ink": onInk,
    // The send button with nothing to send: dark-on-dark was invisible.
    "--gc-send-off": "rgba(255, 255, 255, 0.14)",
    "--sidebar-bg": `rgba(${rgb}, 0.62)`,
    "--sidebar-hover": "rgba(255, 255, 255, 0.06)",
    "--sidebar-active": "rgba(255, 255, 255, 0.10)",
    "--surface-card": `rgba(${rgb}, 0.82)`,
    "--surface-warm": `rgba(${rgb}, 0.86)`,
    "--surface-elevated": `rgba(${rgb}, 0.94)`,
    "--surface-sunken": "rgba(255, 255, 255, 0.06)",
    "--chip-warm": "rgba(255, 255, 255, 0.09)",
    "--ink": text,
    "--ink-rich": text,
    "--ink-reading": reading,
    "--ink-soft": soft,
    "--ink-faint": faint,
    "--logo": text,
    "--eyebrow": faint,
    "--hairline": "rgba(230, 225, 255, 0.16)",
    "--hairline-strong": "rgba(230, 225, 255, 0.26)",
    "--hairline-soft": "rgba(230, 225, 255, 0.09)",
    "--border": "rgba(230, 225, 255, 0.16)",
    "--border-strong": "rgba(230, 225, 255, 0.24)",
    "--border-selected": "rgba(230, 225, 255, 0.40)",
    "--divider": "rgba(230, 225, 255, 0.10)",
    "--code-bg": `rgba(${rgb}, 0.9)`,
    "--code-chrome": "rgba(255, 255, 255, 0.06)",
    "--code-sunken": "rgba(255, 255, 255, 0.04)",
    "--code-panel": `rgba(${rgb}, 0.85)`,
    "--code-text": reading,
    "--success-bg": "rgba(201, 169, 97, 0.16)",
    "--success-border": "rgba(201, 169, 97, 0.40)",
    "--success": "#D9BC72",
    "--success-ink": "#E8D193",
    "--danger-bg": "rgba(214, 90, 74, 0.16)",
    "--danger-border": "rgba(214, 90, 74, 0.40)",
    "--danger": "#E89A8E",
    "--danger-strong": "#F0ADA2",
    "--info": soft,
    "--info-bg": "rgba(255, 255, 255, 0.06)",
  };
}

export const THEMES: Theme[] = [
  {
    id: "snow", name: msg("Snow Cabin"), scene: "snow", dark: false, swatch: "linear-gradient(160deg,#5A6A9C,#E3C3C3 70%,#F4F6FC)",
    tokens: { ...lightGlass("250, 251, 255", "#E9ECF6", "244, 246, 252"), ...accent("#B5523F", "#9C4333", "#7E3527", "#FFFFFF", "181, 82, 63") },
  },
  // Three looks from 0.1.53 (Hector, 8 Dec): the season's picture, Paper and Dark. One picture per season from now
  // on; the five other scenes, White and "New each time" are gone (their drawings stay in scenes.ts, unused).
  { id: "paper", name: msg("Paper"), dark: false, swatch: "#F5F1E8", tokens: {} },
  {
    id: "dark", name: msg("Dark"), dark: true, swatch: "#1B1C1E",
    tokens: {
      ...darkGlass("32, 33, 36", "#17181A", "#ECEAE4", "#DEDBD3", "#A9A7A0", "#7E7C76", "#1B1C1E"),
      "--gc-glass": "#202124", "--sidebar-bg": "#1D1E20", "--surface-card": "#232427", "--surface-warm": "#232427", "--surface-elevated": "#2A2B2E", "--code-bg": "#1E1F21", "--code-panel": "#202124",
      ...accent("#A9BD84", "#BCD096", "#D3E2B4", "#1B1C1E", "169, 189, 132"),
    },
  },
];

const WALLPAPER_LIGHT = { ...lightGlass("252, 250, 246", "#EDEAE4"), ...accent("#6E7A3C", "#5D6830", "#4A5326", "#FFFFFF", "110, 122, 60") };
const WALLPAPER_DARK = { ...darkGlass("24, 24, 28", "#141416", "#F0EDE6", "#E2DED6", "#ABA8A0", "#807D76", "#1A1A1C"), ...accent("#B6CB8C", "#C8DAA2", "#DCE8C2", "#1A1A1C", "182, 203, 140") };

export interface Wallpaper {
  /** A downscaled JPEG as a data URL, kept on this PC only. */
  url: string;
  /** Measured from the picture: light pictures get dark text, dark ones light text. */
  dark: boolean;
}

export function loadWallpaper(): Wallpaper | null {
  try {
    const raw = localStorage.getItem(WALLPAPER_KEY);
    return raw ? (JSON.parse(raw) as Wallpaper) : null;
  } catch {
    return null;
  }
}

export function themeById(id: string | null | undefined): Theme {
  if (id === "wallpaper") {
    const wp = loadWallpaper();
    if (wp) return { id: "wallpaper", name: msg("Your wallpaper"), dark: wp.dark, swatch: `center / cover url(${wp.url})`, tokens: wp.dark ? WALLPAPER_DARK : WALLPAPER_LIGHT };
  }
  // A look that is gone: White becomes Paper, a removed picture or "New each time" the season's picture.
  if (id === "light") return THEMES.find((theme) => theme.id === "paper") ?? THEMES[0];
  return THEMES.find((theme) => theme.id === id) ?? THEMES[0];
}

/** What is chosen in Settings. Nothing chosen yet = the season's picture (the first look). */
export function currentThemeId(): ThemeId {
  try {
    const stored = localStorage.getItem(STORAGE_KEY);
    return stored ? themeById(stored).id : THEMES[0].id;
  } catch {
    return THEMES[0].id;
  }
}

export const SCENE_THEMES = THEMES.filter((theme) => theme.scene);

/** Picks this session's scene once, never the same as last time. */
function pickScene(): Theme {
  let last: string | null = null;
  try {
    last = localStorage.getItem(LAST_SCENE_KEY);
  } catch {
    // no storage: any scene will do
  }
  const pool = SCENE_THEMES.filter((theme) => theme.id !== last);
  const pick = pool[Math.floor(Math.random() * pool.length)] ?? SCENE_THEMES[0];
  try {
    localStorage.setItem(LAST_SCENE_KEY, pick.id);
  } catch {
    // fine
  }
  return pick;
}

let sessionScene: Theme | null = null;
/** The scene "New each time" shows until the app is closed. */
export function rotationScene(): Theme {
  if (!sessionScene) sessionScene = pickScene();
  return sessionScene;
}

/** The look actually showing: the choice, with "New each time" resolved. */
export function activeTheme(): Theme {
  const id = currentThemeId();
  return id === "rotate" ? rotationScene() : themeById(id);
}

let applied: string[] = [];

function homeStyle(): HTMLStyleElement {
  let el = document.getElementById("gc-theme-home") as HTMLStyleElement | null;
  if (!el) {
    el = document.createElement("style");
    el.id = "gc-theme-home";
    document.head.appendChild(el);
  }
  return el;
}

export function applyTheme(): void {
  const theme = activeTheme();
  const root = document.documentElement;
  for (const name of applied) root.style.removeProperty(name);
  applied = [];
  const pictured = Boolean(theme.scene) || theme.id === "wallpaper";
  root.dataset.gcTheme = theme.id;
  if (pictured) {
    // Home screen only: the tokens live on the home view's <main>, nowhere else.
    const decls = Object.entries(theme.tokens).map(([name, value]) => `${name}: ${value};`).join(" ");
    homeStyle().textContent = `${HOME_VIEW} { ${decls} color-scheme: ${theme.dark ? "dark" : "light"}; }`;
    root.dataset.gcScene = theme.scene ?? "wallpaper";
    if (theme.dark) root.dataset.gcHomedark = "";
    else delete root.dataset.gcHomedark;
    delete root.dataset.gcDark;
    root.style.colorScheme = "light";
  } else {
    homeStyle().textContent = "";
    for (const [name, value] of Object.entries(theme.tokens)) root.style.setProperty(name, value);
    applied = Object.keys(theme.tokens);
    delete root.dataset.gcScene;
    delete root.dataset.gcHomedark;
    if (theme.dark) root.dataset.gcDark = "";
    else delete root.dataset.gcDark;
    root.style.colorScheme = theme.dark ? "dark" : "light";
  }
}

export function setTheme(id: ThemeId): void {
  try {
    localStorage.setItem(STORAGE_KEY, id);
  } catch {
    // storage unavailable: the theme still applies for this session
  }
  applyTheme();
  window.dispatchEvent(new Event(THEME_EVENT));
}

/** Shrinks the picture (long side 2560 px, JPEG), measures how light it is, keeps it on this PC. */
export async function saveWallpaper(file: File): Promise<void> {
  const url = URL.createObjectURL(file);
  try {
    const img = await new Promise<HTMLImageElement>((resolve, reject) => {
      const el = new Image();
      el.onload = () => resolve(el);
      el.onerror = () => reject(new Error("not a picture"));
      el.src = url;
    });
    const scale = Math.min(1, 2560 / Math.max(img.naturalWidth, img.naturalHeight));
    const canvas = document.createElement("canvas");
    canvas.width = Math.round(img.naturalWidth * scale);
    canvas.height = Math.round(img.naturalHeight * scale);
    const ctx = canvas.getContext("2d");
    if (!ctx) throw new Error("no canvas");
    ctx.drawImage(img, 0, 0, canvas.width, canvas.height);
    // Brightness of the middle band, where the chat sits.
    const sample = ctx.getImageData(Math.floor(canvas.width * 0.2), 0, Math.max(1, Math.floor(canvas.width * 0.6)), canvas.height).data;
    let sum = 0;
    let n = 0;
    for (let i = 0; i < sample.length; i += 4 * 16) {
      sum += 0.2126 * sample[i] + 0.7152 * sample[i + 1] + 0.0722 * sample[i + 2];
      n++;
    }
    const dark = n > 0 && sum / n < 128;
    let quality = 0.86;
    let data = canvas.toDataURL("image/jpeg", quality);
    while (data.length > 3_500_000 && quality > 0.5) {
      quality -= 0.12;
      data = canvas.toDataURL("image/jpeg", quality);
    }
    localStorage.setItem(WALLPAPER_KEY, JSON.stringify({ url: data, dark } satisfies Wallpaper));
  } finally {
    URL.revokeObjectURL(url);
  }
}

/** Moving pictures are off unless switched on in Settings (Hector, 18 Nov: too laggy on his laptop). */
export function motionOn(): boolean {
  try {
    return localStorage.getItem(MOTION_KEY) === "on";
  } catch {
    return false;
  }
}

function applyMotion(on: boolean): void {
  if (on) document.documentElement.dataset.gcMotion = "";
  else delete document.documentElement.dataset.gcMotion;
}

export function setMotion(on: boolean): void {
  try {
    if (on) localStorage.setItem(MOTION_KEY, "on");
    else localStorage.removeItem(MOTION_KEY);
  } catch {
    // storage unavailable: applies for this session only
  }
  applyMotion(on);
  window.dispatchEvent(new Event(THEME_EVENT));
}

// Apply the saved theme as soon as this module loads, before the first paint.
applyTheme();
applyMotion(motionOn());
