import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { SCENE_DEFS, SCENE_DRAW } from "./scenes";
import { HOME_VIEW, THEME_EVENT, activeTheme, loadWallpaper, type SceneId } from "./themes";
import "../styles/themes-scenes.css";

// The picture behind the home screen. It sits under everything (z 0) and never takes
// a click; every other screen is opaque and covers it, so it only shows on home
// (Hector, 19 Nov). Its main things (the boat, the camels, the planet...) are kept in
// the free space beside the home column, shrinking to fit, so the greeting, the box
// and the water counter never cover them.

const HOME_COLUMN = 720; // the home view's max-w-[720px] column
const HOME_PADDING = 24; // its px-6
const GAP = 10;

interface SceneParts {
  html: string;
}

function buildScene(scene: SceneId): SceneParts {
  const d = SCENE_DRAW[scene]() as { bg: string; heroes: { box: number[]; side: string; v: string; html: string; bleed?: number }[]; fg: string };
  let html = d.bg;
  for (const h of d.heroes) {
    html += `<div class="hero" data-box="${h.box.join(",")}" data-side="${h.side}" data-v="${h.v}" data-bleed="${h.bleed ?? 0}"><div class="in" style="left:${-h.box[0]}px; top:${-h.box[1]}px">${h.html}</div></div>`;
  }
  // The paper grain, tuned per scene: multiply on light pictures, soft-light at night.
  const night = scene === "moon" || scene === "space";
  const grain = `<svg class="L" viewBox="0 0 1280 720" style="mix-blend-mode:${night ? "soft-light" : "multiply"}; opacity:${night ? 0.3 : 0.1}"><rect width="1280" height="720" filter="url(#gcs-grainF)"/></svg>`;
  return { html: html + d.fg + grain };
}

/** Fits the 1280x720 drawing to a box (cover, bottom-anchored) and places the main things.
 *  `columnFor` returns the chat column's left and right edge in box pixels, and the band it fills
 *  (greeting top to its last line), or null for "no chat here" (picker thumbnails), where
 *  everything stays where it was drawn. */
export function layoutScene(art: HTMLElement, width: number, height: number, columnFor: (() => ColumnBand | null) | null): void {
  const k = Math.max(width / 1280, height / 720);
  const left = (width - 1280 * k) / 2;
  const top = height - 720 * k;
  art.style.transform = `translate(${left}px, ${top}px) scale(${k})`;
  const col = columnFor ? columnFor() : null;
  const toArt = (px: number) => (px - left) / k;
  const toArtY = (py: number) => (py - top) / k;
  const gap = GAP / k;
  // The band the column's words fill, in drawing units: things above or below it may stay over the column.
  const band = col ? [toArtY(col[3] ?? 0) - gap, toArtY(col[4] ?? height) + gap] : null;
  art.querySelectorAll<HTMLElement>(".hero").forEach((hero) => {
    const [bx, by, bw, bh] = (hero.dataset.box ?? "0,0,1,1").split(",").map(Number);
    let x = bx;
    let y = by;
    let s = 1;
    if (col && band) {
      const [sideRight, colL, colR] = col;
      // The declared box grown to what is really drawn on the column's side: the cherry tree's canopy reached
      // 150 units past its box, over the chat box and the "still answering" line (Hector, 8 Dec).
      const [x0, y0, w, h] = drawnBox(hero, [bx, by, bw, bh]);
      const bleed = Number(hero.dataset.bleed ?? 0) * w;
      const right = hero.dataset.side !== "left";
      const zone = right ? [toArt(colR + GAP), toArt(width) + bleed] : [toArt(sideRight) - bleed, toArt(colL - GAP)];
      const colArt = [toArt(colL - GAP), toArt(colR + GAP)];
      const clearOfColumn = x0 + w <= colArt[0] || x0 >= colArt[1];
      const clearOfBand = y0 + h <= band[0] || y0 >= band[1];
      if (clearOfColumn || clearOfBand) {
        // Where it was drawn, kept inside the window and out from under the sidebar.
        s = 1;
        x = right ? Math.min(x0, toArt(width) + bleed - w) : Math.max(x0, toArt(sideRight) + gap);
        y = y0;
      } else {
        // Beside the column, shrunk to the free margin...
        const sSide = Math.max(0.2, Math.min(1, (zone[1] - zone[0]) / w));
        // ...or where it was drawn, shrunk from its fixed edge until it clears the band.
        const sBand = hero.dataset.v === "bottom" ? (y0 + h - band[1]) / h : (band[0] - y0) / h;
        if (sBand > sSide && sBand >= 0.35) {
          s = Math.min(1, sBand);
          x = right ? x0 + w - w * s : x0;
          y = hero.dataset.v === "bottom" ? y0 + h - h * s : y0;
        } else {
          s = sSide;
          x = right ? (s < 1 ? zone[0] : Math.min(Math.max(x0, zone[0]), zone[1] - w)) : s < 1 ? zone[1] - w * s : Math.min(Math.max(x0, zone[0]), zone[1] - w);
          y = hero.dataset.v === "bottom" ? y0 + h - h * s : y0;
        }
      }
      // Never past the window's outer edge (beyond what it may bleed) or under the sidebar: at 1100 px the dragon's
      // head and the space turtle's planet were off the window.
      x = right ? Math.min(x, toArt(width) + bleed - w * s) : Math.max(x, toArt(sideRight) + gap - bleed);
      // The box measured is where the hero now starts: its picture is drawn from the declared box.
      x -= (x0 - bx) * s;
      y -= (y0 - by) * s;
    }
    hero.style.left = `${x}px`;
    hero.style.top = `${y}px`;
    hero.style.transform = `scale(${s})`;
  });
  // Clouds and sky streaks crossing the words slide out to the nearer side, or hide when there is no room
  // ("Ready when you are" sat under a cloud, Hector, 8 Dec).
  art.querySelectorAll<SVGGraphicsElement>(".sky").forEach((el) => {
    el.removeAttribute("transform");
    el.style.opacity = "";
    if (!col || !band) return;
    const [sideRight, colL, colR] = col;
    let b: DOMRect;
    try {
      b = el.getBBox();
    } catch {
      return;
    }
    const colArt = [toArt(colL - GAP), toArt(colR + GAP)];
    const drift = 50; // the sky layers drift up to 46 units
    if (b.y + b.height <= band[0] || b.y >= band[1] || b.x + b.width <= colArt[0] - drift || b.x >= colArt[1] + drift) return;
    const toLeft = colArt[0] - drift - (b.x + b.width);
    const toRight = colArt[1] + drift - b.x;
    const fitsLeft = b.x + toLeft >= toArt(sideRight);
    const fitsRight = b.x + b.width + toRight <= toArt(width);
    const dx = fitsLeft && (!fitsRight || -toLeft <= toRight) ? toLeft : fitsRight ? toRight : null;
    if (dx === null) el.style.opacity = "0";
    else el.setAttribute("transform", `translate(${dx.toFixed(1)} 0)`);
  });
}

/** [chat column left edge of the free area, column left, column right, band top, band bottom], box pixels. */
export type ColumnBand = [number, number, number, number?, number?];

/** A hero's declared box grown to what its picture really covers, measured once. */
function drawnBox(hero: HTMLElement, box: number[]): number[] {
  const kept = hero.dataset.drawn;
  if (kept) return kept.split(",").map(Number);
  const [bx, by, bw, bh] = box;
  let [x0, y0, x1, y1] = [bx, by, bx + bw, by + bh];
  const inner = hero.querySelector<HTMLElement>(".in");
  inner?.childNodes.forEach((node) => {
    let r: { x: number; y: number; width: number; height: number } | null = null;
    if (node instanceof SVGSVGElement) {
      try {
        r = node.getBBox();
      } catch {
        r = null;
      }
    } else if (node instanceof HTMLElement) {
      r = { x: node.offsetLeft, y: node.offsetTop, width: node.offsetWidth, height: node.offsetHeight };
    }
    if (!r || r.width === 0) return;
    x0 = Math.min(x0, r.x - 4);
    y0 = Math.min(y0, r.y - 4);
    x1 = Math.max(x1, r.x + r.width + 4);
    y1 = Math.max(y1, r.y + r.height + 4);
  });
  // Only on the column's side: what runs off the picture's own edge was drawn to be cut there.
  const right = hero.dataset.side !== "left";
  const grown = right ? [Math.max(0, x0), Math.max(0, y0), bx + bw - Math.max(0, x0), Math.min(720, y1) - Math.max(0, y0)] : [bx, Math.max(0, y0), Math.min(1280, x1) - bx, Math.min(720, y1) - Math.max(0, y0)];
  hero.dataset.drawn = grown.join(",");
  return grown;
}

export function ScenePicture({ scene, className = "", paused = false }: { scene: SceneId; className?: string; paused?: boolean }) {
  const parts = useMemo(() => buildScene(scene), [scene]);
  const boxRef = useRef<HTMLDivElement>(null);
  const artRef = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const box = boxRef.current;
    const art = artRef.current;
    if (!box || !art) return;
    const fit = () => layoutScene(art, box.clientWidth, box.clientHeight, null);
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(box);
    return () => ro.disconnect();
  }, [parts]);
  return (
    <div ref={boxRef} className={`gc-backdrop gc-backdrop--inline ${paused ? "paused" : ""} ${className}`} aria-hidden="true">
      <div ref={artRef} className="gcs-art" dangerouslySetInnerHTML={{ __html: parts.html }} />
    </div>
  );
}

/** The home view's column: the greeting, the box and what sits under them. */
function homeColumn(): HTMLElement | null {
  return document.querySelector<HTMLElement>(`${HOME_VIEW} .max-w-\\[720px\\]`);
}

/** Whether the home screen is what's showing (a chat, Code or Library hides it). */
function homeShowing(): boolean {
  for (const el of document.querySelectorAll<HTMLElement>(HOME_VIEW)) {
    const visible = typeof el.checkVisibility === "function" ? el.checkVisibility({ visibilityProperty: true }) : el.offsetParent !== null;
    if (visible) return true;
  }
  return false;
}

export default function ThemeBackdrop() {
  const [themeKey, setThemeKey] = useState(0);
  const [hidden, setHidden] = useState(() => document.hidden);
  const [onHome, setOnHome] = useState(true);
  useEffect(() => {
    const onTheme = () => setThemeKey((k) => k + 1);
    const onVis = () => setHidden(document.hidden);
    window.addEventListener(THEME_EVENT, onTheme);
    document.addEventListener("visibilitychange", onVis);
    return () => {
      window.removeEventListener(THEME_EVENT, onTheme);
      document.removeEventListener("visibilitychange", onVis);
    };
  }, []);

  const theme = useMemo(() => activeTheme(), [themeKey]);
  const scene = theme.scene;
  const parts = useMemo(() => (scene ? buildScene(scene) : null), [scene]);
  const wallpaper = useMemo(() => (theme.id === "wallpaper" ? loadWallpaper() : null), [theme]);
  const artRef = useRef<HTMLDivElement>(null);
  const pictured = Boolean(parts || wallpaper);

  // Off home the picture is covered anyway: hide it so it costs nothing (and, with
  // Moving pictures on, stops animating). Checked once per frame at most, only when
  // the app's screens change.
  useEffect(() => {
    if (!pictured) return;
    const host = document.querySelector(".gc-app > .flex-1");
    let frame = 0;
    const check = () => {
      frame = 0;
      setOnHome(homeShowing());
    };
    check();
    if (!host) return;
    const mo = new MutationObserver(() => {
      if (!frame) frame = requestAnimationFrame(check);
    });
    mo.observe(host, { subtree: true, childList: true, attributes: true, attributeFilter: ["style", "class"] });
    return () => {
      mo.disconnect();
      if (frame) cancelAnimationFrame(frame);
    };
  }, [pictured]);

  useLayoutEffect(() => {
    const art = artRef.current;
    if (!art || !parts) return;
    // The home column is centred in whatever the sidebar leaves free.
    const column = (): ColumnBand => {
      const side = document.querySelector(".gc-app > aside")?.getBoundingClientRect().right ?? 0;
      const width = Math.min(HOME_COLUMN, window.innerWidth - side - 2 * HOME_PADDING);
      const colL = side + (window.innerWidth - side - width) / 2;
      // The band the greeting, the box and the lines under it fill; the whole height when it can't be found.
      const words = homeColumn()?.getBoundingClientRect();
      return words && words.height > 0 ? [side, colL, colL + width, words.top, words.bottom] : [side, colL, colL + width];
    };
    const fit = () => layoutScene(art, window.innerWidth, window.innerHeight, column);
    fit();
    window.addEventListener("resize", fit);
    const aside = document.querySelector(".gc-app > aside");
    const ro = new ResizeObserver(fit);
    if (aside) ro.observe(aside);
    // The column grows and shrinks (a "still answering" line, attached files): the band follows.
    const words = homeColumn();
    if (words) ro.observe(words);
    return () => {
      window.removeEventListener("resize", fit);
      ro.disconnect();
    };
  }, [parts]);

  // The shared drawings (turtle, gradients, pencil filter) are always mounted: the
  // theme picker's thumbnails use them even while Paper is on.
  const defs = (
    <svg width="0" height="0" style={{ position: "absolute" }} aria-hidden="true">
      <defs dangerouslySetInnerHTML={{ __html: SCENE_DEFS }} />
    </svg>
  );
  if (!pictured) return defs;
  return (
    <>
      {defs}
      <div className={`gc-backdrop ${hidden || !onHome ? "paused" : ""}`} style={onHome ? undefined : { visibility: "hidden" }} aria-hidden="true">
        {parts && <div ref={artRef} className="gcs-art" dangerouslySetInnerHTML={{ __html: parts.html }} />}
        {wallpaper && <div className="gc-wallpaper" style={{ backgroundImage: `url(${wallpaper.url})` }} />}
      </div>
    </>
  );
}
