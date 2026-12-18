// @ts-nocheck -- pure string-building drawing code (SVG markup), ported 1:1 from the
// approved preview (Hector, 18 Nov). Typed at the boundary in themes.ts instead.
//
// Each scene returns { bg, heroes, fg }:
//   bg / fg  full-size layers drawn in a 1280x720 box that is stretched to cover the window;
//   heroes   the parts that must never hide behind the chat column. `box` is the part that
//            must be seen [x, y, w, h], `side` the free margin it lives in, `v` the edge that
//            stays put when it shrinks. ThemeBackdrop places them.
// Motion is CSS only (themes.css, `gcs-` keyframes): transforms and opacity on their own
// layers, stop-motion steps, nothing under prefers-reduced-motion.

export const SCENE_DEFS = `<filter id="gcs-pencil" x="-3%" y="-3%" width="106%" height="106%"><feTurbulence type="fractalNoise" baseFrequency="0.04" numOctaves="2" seed="4" result="n"/><feDisplacementMap in="SourceGraphic" in2="n" scale="2.6" xChannelSelector="R" yChannelSelector="G"/></filter>
  <filter id="gcs-grainF"><feTurbulence type="fractalNoise" baseFrequency="0.9" numOctaves="2" stitchTiles="stitch"/><feColorMatrix values="0 0 0 0 .5  0 0 0 0 .45  0 0 0 0 .4  1 0 0 0 0"/></filter>
  <filter id="gcs-soft" x="-60%" y="-60%" width="220%" height="220%"><feGaussianBlur stdDeviation="30"/></filter>
  <pattern id="gcs-hatch" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(35)"><line x1="0" y1="0" x2="0" y2="6" stroke="#3A3530" stroke-width="1" opacity=".22"/></pattern>
  <pattern id="gcs-hatchN" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(35)"><line x1="0" y1="0" x2="0" y2="6" stroke="#05081A" stroke-width="1.2" opacity=".35"/></pattern>
  <pattern id="gcs-check" width="20" height="20" patternUnits="userSpaceOnUse"><rect width="20" height="20" fill="#FBF3EE"/><rect width="10" height="10" fill="#E86A6A"/><rect x="10" y="10" width="10" height="10" fill="#E86A6A"/></pattern>
  <radialGradient id="gcs-warm"><stop offset="0" stop-color="#FFD98A" stop-opacity=".9"/><stop offset=".45" stop-color="#FFC56A" stop-opacity=".3"/><stop offset="1" stop-color="#FFC56A" stop-opacity="0"/></radialGradient>
  <radialGradient id="gcs-halo"><stop offset=".6" stop-color="#B9E0C0" stop-opacity=".35"/><stop offset="1" stop-color="#B9E0C0" stop-opacity="0"/></radialGradient>
  <radialGradient id="gcs-sunD"><stop offset="0" stop-color="#FFF0C2" stop-opacity=".9"/><stop offset=".5" stop-color="#FFD58A" stop-opacity=".35"/><stop offset="1" stop-color="#FFD58A" stop-opacity="0"/></radialGradient>
  <radialGradient id="gcs-sunHalo"><stop offset="0" stop-color="#FFF1C4" stop-opacity=".95"/><stop offset=".45" stop-color="#FCE2A4" stop-opacity=".45"/><stop offset="1" stop-color="#FCE2A4" stop-opacity="0"/></radialGradient>
  <radialGradient id="gcs-moonGlow"><stop offset="0" stop-color="#F4ECCF" stop-opacity=".5"/><stop offset=".35" stop-color="#C9C6E8" stop-opacity=".16"/><stop offset="1" stop-color="#C9C6E8" stop-opacity="0"/></radialGradient>
  <linearGradient id="gcs-duskSky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#E9917F"/><stop offset=".3" stop-color="#F2B48E"/><stop offset=".6" stop-color="#F8D6A2"/><stop offset=".8" stop-color="#FCEDCD"/></linearGradient>
  <linearGradient id="gcs-haze" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#FCEDCD" stop-opacity="0"/><stop offset="1" stop-color="#FCEDCD" stop-opacity=".7"/></linearGradient>
  <linearGradient id="gcs-nightSky" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#090D24"/><stop offset=".55" stop-color="#18224C"/><stop offset="1" stop-color="#36427D"/></linearGradient>
  <linearGradient id="gcs-sea" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#202D5E"/><stop offset="1" stop-color="#070A1E"/></linearGradient>
  <linearGradient id="gcs-beamG" x1="1" y1="0" x2="0" y2="0"><stop offset="0" stop-color="#FFF2C0" stop-opacity=".9"/><stop offset="1" stop-color="#FFF2C0" stop-opacity="0"/></linearGradient>
  <linearGradient id="gcs-lhStripe" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#E9E2D0"/><stop offset=".25" stop-color="#E9E2D0"/><stop offset=".25" stop-color="#B14A42"/><stop offset=".5" stop-color="#B14A42"/><stop offset=".5" stop-color="#E9E2D0"/><stop offset=".75" stop-color="#E9E2D0"/><stop offset=".75" stop-color="#B14A42"/><stop offset="1" stop-color="#B14A42"/></linearGradient>
  <linearGradient id="gcs-skyTree" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0E1A28"/><stop offset=".6" stop-color="#1D3044"/><stop offset="1" stop-color="#2B4558"/></linearGradient>
  <linearGradient id="gcs-skySpace" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#0A071D"/><stop offset=".6" stop-color="#170F33"/><stop offset="1" stop-color="#2A1A4A"/></linearGradient>
  <linearGradient id="gcs-skySnow" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#5A6A9C"/><stop offset=".45" stop-color="#97A3CD"/><stop offset=".75" stop-color="#E3C3C3"/><stop offset=".9" stop-color="#F3D9C8"/></linearGradient>
  <linearGradient id="gcs-skyDesert" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#57397A"/><stop offset=".3" stop-color="#B95E7C"/><stop offset=".55" stop-color="#F08F6A"/><stop offset=".7" stop-color="#FBCB86"/></linearGradient>
  <linearGradient id="gcs-skyBloom" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#C6DEF0"/><stop offset=".5" stop-color="#EEDDE8"/><stop offset=".75" stop-color="#FBEDE8"/></linearGradient>
  <linearGradient id="gcs-sandF" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#E9A462"/><stop offset="1" stop-color="#B9693E"/></linearGradient>
  <linearGradient id="gcs-sandM" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#E4A26C"/><stop offset="1" stop-color="#C98250"/></linearGradient>
  <linearGradient id="gcs-snowG" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="#F6F8FD"/><stop offset="1" stop-color="#D6DEEF"/></linearGradient>

  <symbol id="gcs-turtle" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2.3" stroke-linejoin="round" stroke-linecap="round">
      <ellipse cx="40" cy="91" rx="12" ry="8" fill="#B9CC9C"/><ellipse cx="80" cy="92" rx="12" ry="8" fill="#B9CC9C"/>
      <g transform="rotate(15 40 64)"><ellipse cx="40" cy="64" rx="15" ry="27" fill="#6F8A55"/><ellipse cx="42" cy="64" rx="10" ry="20" fill="#8EA674" stroke-width="1.8"/>
        <path d="M34,52 L42,48 L50,52 M33,64 L51,64 M34,76 L42,80 L50,76 M42,48 L42,80" fill="none" stroke-width="1.3" opacity=".55"/></g>
      <ellipse cx="68" cy="69" rx="24" ry="22" fill="#B9CC9C"/><ellipse cx="74" cy="73" rx="13" ry="15" fill="#F5F1E8" stroke-width="1.8"/>
      <path d="M64,68 h20 M63,76 h22" fill="none" stroke-width="1.1" opacity=".35"/>
      <ellipse cx="92" cy="66" rx="6.5" ry="11" fill="#B9CC9C"/><circle cx="80" cy="37" r="25" fill="#B9CC9C"/>
    </g>
    <circle cx="89" cy="34" r="3.4" fill="#3A3530"/><circle cx="101.5" cy="33.5" r="2.5" fill="#3A3530"/><circle cx="90.2" cy="32.8" r="1" fill="#fff"/>
    <ellipse cx="95" cy="43" rx="4.5" ry="2.6" fill="#FA9F75" opacity=".55"/>
    <path d="M92,47 q3,2.2 6,0" fill="none" stroke="#3A3530" stroke-width="2" stroke-linecap="round"/>
  </symbol>
  <symbol id="gcs-goggles" viewBox="0 0 120 104" overflow="visible">
    <path d="M57,26 C66,18 90,14 108,19" fill="none" stroke="#7A4E32" stroke-width="4.5" stroke-linecap="round"/>
    <g stroke="#3A3530" stroke-width="2"><circle cx="86" cy="18" r="7" fill="#BFE3F0"/><circle cx="101" cy="17" r="6" fill="#BFE3F0"/></g>
    <path d="M82,15 q3,-3 6,-1 M98,14 q2,-2 4,-1" fill="none" stroke="#fff" stroke-width="1.6" stroke-linecap="round"/>
  </symbol>
  <symbol id="gcs-beanie" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2.2" stroke-linejoin="round"><path d="M56,30 C52,4 106,-2 106,26 C90,20 72,22 56,30 Z" fill="#8EABE1"/>
      <path d="M56,30 C72,22 90,20 106,26 L106,31 C90,26 72,27 57,35 Z" fill="#5F7FBE"/><circle cx="80" cy="3" r="6.5" fill="#FAE289"/></g>
    <path d="M66,12 l2,10 M78,8 l1,12 M90,9 l0,11" stroke="#3A3530" stroke-width="1.1" opacity=".35"/>
  </symbol>
  <symbol id="gcs-helmet" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2.2"><ellipse cx="72" cy="63" rx="18" ry="6" fill="#D9DDE8"/><circle cx="80" cy="37" r="32" fill="#CFE6F5" fill-opacity=".25"/>
      <path d="M100,9 L106,-6" fill="none"/><circle cx="106" cy="-8" r="4" fill="#FA9F75"/></g>
    <path d="M60,22 C66,12 76,8 86,8" fill="none" stroke="#fff" stroke-width="3.5" stroke-linecap="round" opacity=".8"/>
    <path d="M104,40 C104,50 98,58 92,62" fill="none" stroke="#fff" stroke-width="2" stroke-linecap="round" opacity=".5"/>
  </symbol>
  <symbol id="gcs-pack" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2.2" stroke-linejoin="round"><rect x="14" y="40" width="26" height="44" rx="6" fill="#D9DDE8" transform="rotate(15 27 62)"/><rect x="18" y="50" width="10" height="8" rx="2" fill="#FA9F75" transform="rotate(15 27 62)"/></g>
  </symbol>
  <symbol id="gcs-scarfW" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2" stroke-linejoin="round"><path d="M60,54 C70,62 90,62 100,54 L102,62 C90,70 70,70 58,62 Z" fill="#C8463C"/><path d="M64,60 L58,84 L68,84 L72,62 Z" fill="#C8463C"/>
      <path d="M70,58 l0,8 M80,60 l0,8 M90,59 l0,8 M60,72 h10 M59,78 h10" fill="none" stroke="#F5F1E8" stroke-width="2"/></g>
  </symbol>
  <symbol id="gcs-mug" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2" stroke-linejoin="round"><path d="M94,56 L110,56 L108,74 L96,74 Z" fill="#E8B04A"/><path d="M110,60 Q117,64 109,70" fill="none"/><ellipse cx="102" cy="56" rx="8" ry="2.5" fill="#6B3E26"/></g>
  </symbol>
  <symbol id="gcs-book" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2" stroke-linejoin="round"><path d="M84,60 L100,52 L116,60 L116,80 L100,72 L84,80 Z" fill="#F5F1E8"/><path d="M100,52 L100,72" fill="none"/>
      <path d="M84,80 L100,72 L116,80 L116,83 L100,75 L84,83 Z" fill="#8EABE1"/><path d="M88,64 l9,-4 M88,69 l9,-4 M103,60 l9,4 M103,65 l9,4" fill="none" stroke-width="1" opacity=".5"/></g>
  </symbol>
  <symbol id="gcs-turban" viewBox="0 0 120 104" overflow="visible">
    <g stroke="#3A3530" stroke-width="2" stroke-linejoin="round"><path d="M58,32 C46,38 40,50 34,62 L44,62 C48,50 54,42 62,37 Z" fill="#FA9F75"/>
      <path d="M56,32 C52,6 106,0 106,26 C90,20 72,22 56,32 Z" fill="#F4EBDD"/><path d="M60,24 C72,14 92,12 104,18 M58,30 C72,20 92,18 106,24" fill="none" stroke-width="1.4" opacity=".6"/></g>
  </symbol>
  <symbol id="gcs-cloud" viewBox="0 0 120 52" overflow="visible">
    <path d="M6,48 C-2,48 -2,34 10,32 C8,18 26,12 36,20 C40,6 64,2 72,16 C82,8 102,12 100,28 C116,28 118,46 106,48 Z" fill="#FFF6E8"/>
    <path d="M6,48 C14,42 30,44 40,40 C52,46 70,40 84,44 C94,40 104,42 108,47 Z" fill="#F5D7BD"/>
    <path d="M18,30 C22,24 30,22 34,24 M46,14 C52,10 60,10 64,14" fill="none" stroke="#fff" stroke-width="2.4" stroke-linecap="round"/>
    <path d="M6,48 C-2,48 -2,34 10,32 C8,18 26,12 36,20 C40,6 64,2 72,16 C82,8 102,12 100,28 C116,28 118,46 106,48 Z" fill="none" stroke="#3A3530" stroke-width="2" stroke-linejoin="round"/>
  </symbol>`;

const NS = "http://www.w3.org/2000/svg", INK = "#3A3530";
let seed = 1; const rnd = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
const R = (a, b) => a + rnd() * (b - a);
const f1 = n => n.toFixed(1);
const svgL = (cls = "L", inner = "", extra = "") => `<svg class="${cls}" viewBox="0 0 1280 720" ${extra}>${inner}</svg>`;
const curve = (f, x0, x1, step = 8) => { let d = `M${x0},${f1(f(x0))}`; for (let x = x0 + step; x <= x1; x += step) d += ` L${x},${f1(f(x))}`; return d; };
const bez = (p, t) => { const u = 1 - t; return [0, 1].map(i => u*u*u*p[0][i] + 3*u*u*t*p[1][i] + 3*u*t*t*p[2][i] + t*t*t*p[3][i]); };
const blob = (cx, cy, rx, ry, n, j = .16) => { const p = []; for (let i = 0; i < n; i++) { const a = i / n * Math.PI * 2, r = 1 + (rnd() - .5) * j; p.push([cx + rx * r * Math.cos(a), cy + ry * r * Math.sin(a)]); }
  let d = `M${f1(p[0][0])},${f1(p[0][1])}`; for (let i = 1; i <= n; i++) { const a = p[i - 1], b = p[i % n], rr = Math.hypot(b[0] - a[0], b[1] - a[1]) * .62; d += ` A${f1(rr)},${f1(rr)} 0 0 1 ${f1(b[0])},${f1(b[1])}`; } return d + " Z"; };
const pine = (x, y, s, dark, light, snow) => { let g = `<rect x="${f1(x - 2 * s)}" y="${f1(y - 8 * s)}" width="${f1(4 * s)}" height="${f1(10 * s)}" fill="#6B4A32"/>`;
  for (let k = 0; k < 3; k++) { const top = y - (46 - k * 10) * s, bot = y - (14 + k * 7) * s, hw = (12 + k * 3) * s;
    g += `<path d="M${f1(x)},${f1(top)} L${f1(x - hw)},${f1(bot)} L${f1(x + hw)},${f1(bot)} Z" fill="${dark}"/><path d="M${f1(x)},${f1(top)} L${f1(x - hw)},${f1(bot)} L${f1(x)},${f1(bot)} Z" fill="${light}"/>`;
    if (snow) g += `<path d="M${f1(x)},${f1(top)} L${f1(x - hw * .5)},${f1(top + (bot - top) * .5)} L${f1(x - hw * .2)},${f1(top + (bot - top) * .4)} L${f1(x)},${f1(top + (bot - top) * .55)} L${f1(x + hw * .25)},${f1(top + (bot - top) * .42)} L${f1(x + hw * .5)},${f1(top + (bot - top) * .5)} Z" fill="#F7F9FE"/>`; }
  return `<g stroke="${INK}" stroke-width="1.4" stroke-linejoin="round">${g}</g>`; };
const turtleAt = (x, y, s, acc = [], flip = false, under = []) => {
  const t = flip ? `translate(${f1(x + 62 * s)} ${f1(y - 99 * s)}) scale(${-s} ${s})` : `translate(${f1(x - 62 * s)} ${f1(y - 99 * s)}) scale(${s})`;
  const u = id => `<use href="#gcs-${id}" width="120" height="104"/>`;
  return `<g transform="${t}">${under.map(u).join("")}${u("turtle")}${acc.map(u).join("")}</g>`; };
const fallLayer = (dur, inner) => `<div class="fall anim" style="animation-duration:${dur}s"><svg viewBox="0 0 1280 1440" width="1280" height="1440">${inner}</svg></div>`;
const tiled = make => { let a = ""; for (const dy of [0, 720]) a += `<g transform="translate(0 ${dy})">${make()}</g>`; return a; };
const stars = (n, h, col = "#F4ECCF") => { let s = ""; for (let i = 0; i < n; i++) s += `<circle cx="${f1(R(0, 1280))}" cy="${f1(R(0, h))}" r="${R(.4, 1.3).toFixed(2)}" fill="${col}" opacity="${R(.3, .9).toFixed(2)}"/>`; return s; };
const sparks = (n, x0, x1, y0, y1, col = "#FBF3D6", avoid) => { let h = ""; for (let i = 0; i < n; i++) { const x = R(x0, x1), y = R(y0, y1), r = R(3, 6.5); if (avoid && Math.hypot(x - avoid[0], y - avoid[1]) < avoid[2]) continue;
  h += `<path d="M${f1(x)},${f1(y - r)} Q${f1(x)},${f1(y)} ${f1(x + r)},${f1(y)} Q${f1(x)},${f1(y)} ${f1(x)},${f1(y + r)} Q${f1(x)},${f1(y)} ${f1(x - r)},${f1(y)} Q${f1(x)},${f1(y)} ${f1(x)},${f1(y - r)} Z" fill="${col}"/><circle cx="${f1(x)}" cy="${f1(y)}" r="${f1(r * 1.8)}" fill="${col}" opacity=".12"/>`; } return h; };
// a hero = the thing that must never hide behind the chat. box = the part that must be seen [x, y, w, h];
// side = which free margin it lives in; v = which edge stays put when it shrinks.
// bleed = how much of it may run past the window's outer edge when it must shrink (a tree may, a dragon's head may not).
const hero = (box, side, v, html, bleed = 0) => ({ box, side, v, html, bleed });

/* ======================= DRAGON RIDER ======================= */
function dragon() {
  seed = 11;
  let far = "";
  for (const [px, py, w] of [[90,450,150],[300,410,170],[520,470,140],[760,430,170],[1010,400,190],[1230,450,150]]) { const base = 600, h = base - py;
    const sh = `M${px},${py} Q${px+w*.45},${py+h*.35} ${px+w},${base} L${px+w*.2},${base} Q${px+w*.08},${py+h*.5} ${px},${py} Z`;
    far += `<path d="M${px-w},${base} Q${px-w*.45},${py+h*.35} ${px},${py} Q${px+w*.45},${py+h*.35} ${px+w},${base} Z" fill="#CDBDE0" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/><path d="${sh}" fill="#B3A2D2"/><path d="${sh}" fill="url(#gcs-hatch)"/>`;
    const lx = px - w*.16, ly = py + h*.13, rx = px + w*.16;
    far += `<path d="M${px},${py} L${lx},${ly} L${lx+w*.06},${ly-7} L${px-w*.03},${ly+6} L${px+w*.05},${ly-5} L${px+w*.1},${ly+4} L${rx},${ly} Z" fill="#FBF6EE" stroke="${INK}" stroke-width="1.6" stroke-linejoin="round"/>`; }
  const hm = x => 548 + 22*Math.sin(x/130) + 12*Math.sin(x/57 + 1);
  let mid = `<path d="${curve(hm, 0, 1280)} L1280,720 L0,720 Z" fill="#A9BF8E" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/>`;
  for (let i = 0; i < 46; i++) { const x = rnd()*1280, y = hm(x) + 4 + rnd()*14, s = .55 + rnd()*.6; mid += pine(x, y, s, "#5E7A48", "#7A9660"); }
  const hf = x => 628 + 16*Math.sin(x/170 + 2) + 8*Math.sin(x/60), hg = x => 684 + 9*Math.sin(x/210 + 1);
  let front = `<path d="${curve(hf, 0, 1280)} L1280,720 L0,720 Z" fill="#86A265" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/>
    <path d="M700,720 C730,690 760,664 800,640 L812,641 C786,664 790,694 800,720 Z" fill="#EAD9AE" stroke="${INK}" stroke-width="1.6"/>
    <path d="${curve(hg, 0, 1280)} L1280,720 L0,720 Z" fill="#6A8550" stroke="${INK}" stroke-width="2"/>`;
  let tufts = ""; for (let i = 0; i < 90; i++) { const x = rnd()*1280, y = (rnd() < .5 ? hf(x) + 10 + rnd()*30 : hg(x) + 8 + rnd()*24); tufts += `M${f1(x)},${f1(y)} l-3,-8 M${f1(x)},${f1(y)} l0,-10 M${f1(x)},${f1(y)} l3,-8 `; }
  front += `<path d="${tufts}" stroke="#3E5530" stroke-width="1.4" fill="none" stroke-linecap="round"/>`;
  const fc = ["#FA9F75", "#FAE289", "#FFFFFF", "#E8A0C0"]; for (let i = 0; i < 70; i++) { const x = rnd()*1280, y = hf(x) + 14 + rnd()*40; front += `<circle cx="${f1(x)}" cy="${f1(y)}" r="${(1.6+rnd()*1.6).toFixed(1)}" fill="${fc[i%4]}"/>`; }
  const bg = svgL("L", `<rect width="1280" height="720" fill="url(#gcs-duskSky)"/>
    <g opacity=".55"><path class="sky" d="M40,90 C200,80 330,96 480,88" stroke="#F7C7A2" stroke-width="10" stroke-linecap="round" fill="none"/><path class="sky" d="M620,140 C760,130 860,146 1000,136" stroke="#F7C7A2" stroke-width="8" stroke-linecap="round" fill="none"/></g>
    <circle cx="640" cy="482" r="230" fill="url(#gcs-sunHalo)"/><circle cx="640" cy="482" r="118" fill="#FFE8AC"/>
    <path d="M520,440 C600,434 690,446 770,438 M540,464 C610,458 680,470 740,462" stroke="#F6C99C" stroke-width="7" stroke-linecap="round" fill="none" opacity=".8"/>
    <g filter="url(#gcs-pencil)">${far}</g><rect y="470" width="1280" height="120" fill="url(#gcs-haze)"/><g filter="url(#gcs-pencil)">${mid}</g><g filter="url(#gcs-pencil)">${front}</g>`) +
    svgL("L anim drift-b", `<g filter="url(#gcs-pencil)"><use class="sky" href="#gcs-cloud" x="300" y="96" width="170" height="74"/><use class="sky" href="#gcs-cloud" x="540" y="196" width="110" height="48"/></g>`) +
    `<div class="anim cross" style="position:absolute; left:1300px; top:120px; width:130px; height:60px"><svg viewBox="0 0 130 60" width="130" height="60" overflow="visible"><g fill="none" stroke="${INK}" stroke-width="2.2" stroke-linecap="round">
      <path class="flapbird" d="M10,30 q8,-9 16,0 q8,-9 16,0"/><path class="flapbird" style="animation-delay:-.2s" d="M60,14 q6,-7 12,0 q6,-7 12,0"/><path class="flapbird" style="animation-delay:-.1s" d="M92,40 q6,-7 12,0 q6,-7 12,0"/></g></svg></div>` +
    svgL("L anim drift-a", `<g filter="url(#gcs-pencil)"><use class="sky" href="#gcs-cloud" x="1060" y="372" width="190" height="82"/><use class="sky" href="#gcs-cloud" x="250" y="330" width="120" height="52"/></g>`);
  // the dragon
  const body = [[160,215],[230,228],[310,212],[365,178]], belly = [[185,227],[240,236],[300,224],[345,198]];
  let scales = "", seg = "";
  for (let t = .05; t < .96; t += .055) { const [x, y] = bez(body, t); for (const off of [-9, -18]) scales += `M${f1(x-5+(off===-18?4:0))},${f1(y+off)} q5,5 10,0 `; }
  for (let t = .04; t < .97; t += .07) { const [x, y] = bez(belly, t); seg += `M${f1(x)},${f1(y-6)} l1,12 `; }
  const dsvg = `<g filter="url(#gcs-pencil)">
   <g class="wing-far" stroke="${INK}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"><path d="M270,160 C270,100 300,50 350,30 C345,65 365,75 385,68 C380,100 395,115 415,115 C385,140 330,155 290,170 Z" fill="#C97C62"/><path d="M282,164 L350,32 M284,166 L384,70 M286,168 L414,116" fill="none" stroke-width="1.4" opacity=".6"/></g>
   <g stroke="${INK}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"><ellipse cx="200" cy="240" rx="10" ry="17" transform="rotate(30 200 240)" fill="#7E9BD6"/><path d="M190,254 l-3,6 M196,256 l-1,7 M202,256 l1,6" fill="none" stroke-width="1.8"/>
     <ellipse cx="345" cy="214" rx="9" ry="16" transform="rotate(-25 345 214)" fill="#7E9BD6"/><path d="M350,228 l2,6 M356,226 l4,5" fill="none" stroke-width="1.8"/></g>
   <g class="tail" stroke="${INK}" stroke-width="2.4" stroke-linejoin="round"><path d="M170,203 C120,212 80,232 34,224 C62,246 112,242 172,229 Z" fill="#8EABE1"/>
     <path d="M150,212 l-6,-10 l-4,12 M118,220 l-6,-9 l-3,11 M88,228 l-5,-8 l-3,9" fill="#3D5E93" stroke-width="1.6"/><path d="M44,221 L10,204 L20,229 L6,250 L45,234 Z" fill="#FA9F75"/><path d="M40,226 L18,214 M40,230 L16,244" fill="none" stroke-width="1.3" opacity=".6"/></g>
   <path d="M160,215 C230,228 310,212 365,178" fill="none" stroke="${INK}" stroke-width="52" stroke-linecap="round"/><path d="M355,185 C395,160 420,125 448,105" fill="none" stroke="${INK}" stroke-width="32" stroke-linecap="round"/>
   <path d="M160,215 C230,228 310,212 365,178" fill="none" stroke="#8EABE1" stroke-width="47" stroke-linecap="round"/><path d="M355,185 C395,160 420,125 448,105" fill="none" stroke="#8EABE1" stroke-width="27" stroke-linecap="round"/>
   <path d="M170,205 C235,214 305,200 356,170" fill="none" stroke="#A9C0EC" stroke-width="10" stroke-linecap="round" opacity=".8"/>
   <path d="${scales}" fill="none" stroke="#5F7FBE" stroke-width="1.4" stroke-linecap="round"/>
   <path d="M185,227 C240,236 300,224 345,198" fill="none" stroke="#FAE289" stroke-width="13" stroke-linecap="round"/><path d="M368,184 C395,166 412,145 428,128" fill="none" stroke="#FAE289" stroke-width="8" stroke-linecap="round"/>
   <path d="${seg}" fill="none" stroke="#C9A54A" stroke-width="1.4" stroke-linecap="round"/>
   <g stroke="${INK}" stroke-width="2" stroke-linejoin="round" fill="#3D5E93"><path d="M300,190 L311,172 L321,188 Z"/><path d="M335,172 L349,158 L355,176 Z"/><path d="M380,152 L396,142 L396,160 Z"/><path d="M405,128 L421,120 L418,138 Z"/></g>
   <g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><path d="M196,198 C210,186 250,186 268,198 L262,214 C240,206 220,206 200,214 Z" fill="#B5643E"/><path d="M232,212 L228,240" fill="none" stroke="#7A4E32" stroke-width="3"/><path d="M200,200 C215,194 248,194 264,200" fill="none" stroke="#FAE289" stroke-width="2"/></g>
   <g class="scarf"><path d="M228,160 C206,150 190,166 156,150 C170,166 196,176 234,170 Z" fill="#D65A4A" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/><path d="M156,150 l-8,-4 M160,156 l-9,1" stroke="${INK}" stroke-width="1.6" stroke-linecap="round"/></g>
   <use href="#gcs-turtle" x="175" y="118" width="96" height="83"/><use href="#gcs-goggles" x="175" y="118" width="96" height="83"/>
   <path d="M252,174 C290,150 360,120 446,92" fill="none" stroke="#7A4E32" stroke-width="1.8"/>
   <g stroke="${INK}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round"><path d="M452,76 C445,60 440,52 428,44 C446,48 458,58 464,72 Z" fill="#FAE289"/><path d="M470,72 C468,56 466,48 460,36 C476,44 480,58 480,72 Z" fill="#FAE289"/>
     <path d="M436,52 l6,2 M442,60 l7,1 M466,48 l7,-2 M470,58 l7,-1" fill="none" stroke-width="1.3"/><path d="M440,92 L424,84 L436,100 Z" fill="#3D5E93" stroke-width="1.8"/>
     <ellipse cx="470" cy="94" rx="32" ry="24" fill="#8EABE1"/><ellipse cx="503" cy="104" rx="25" ry="16" fill="#8EABE1"/></g>
   <ellipse cx="470" cy="104" rx="16" ry="9" fill="#8EABE1"/><path d="M468,78 q10,-6 20,0" fill="none" stroke="${INK}" stroke-width="2.4" stroke-linecap="round"/>
   <circle cx="479" cy="88" r="5" fill="${INK}"/><circle cx="480.6" cy="86.4" r="1.6" fill="#fff"/><circle cx="520" cy="99" r="2.2" fill="${INK}"/><ellipse cx="489" cy="108" rx="6" ry="3.2" fill="#FA9F75" opacity=".6"/>
   <path d="M494,115 q11,7 24,-1" fill="none" stroke="${INK}" stroke-width="2.2" stroke-linecap="round"/><path d="M500,117 l2,5 l3,-4" fill="#fff" stroke="${INK}" stroke-width="1.4" stroke-linejoin="round"/>
   <path d="M526,104 C540,106 548,116 556,112 M524,110 C534,118 540,128 550,128" fill="none" stroke="${INK}" stroke-width="1.6" stroke-linecap="round"/>
   <g class="wing-near" stroke="${INK}" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round">
     <path d="M285,182 C275,112 312,46 372,22 C364,62 386,74 409,66 C402,100 420,116 442,114 C406,146 346,170 305,192 Z" fill="#FA9F75"/>
     <path d="M300,184 L372,24 C364,62 386,74 409,66 Z" fill="#F7B48F" stroke="none"/><path d="M302,186 L440,115 C406,146 346,170 305,192 Z" fill="#F08C6B" stroke="none"/>
     <path d="M285,182 C275,112 312,46 372,22 C364,62 386,74 409,66 C402,100 420,116 442,114 C406,146 346,170 305,192 Z" fill="none"/>
     <path d="M300,184 L372,24 M302,186 L408,68 M304,188 L440,115" fill="none" stroke-width="2.6"/><path d="M372,22 l6,-8 M409,66 l8,-6 M442,114 l9,-3" fill="none" stroke-width="2"/></g></g>`;
  // Hector 18 Nov: the dragon stays big where it was (v2), it does not shrink into the margin
  return { bg, heroes:[ hero([812, 26, 460, 246], "right", "top", `<div class="dragonbox anim"><svg viewBox="0 0 560 300" width="460" height="246" overflow="visible">${dsvg}</svg></div>`) ], fg:"" };
}

/* ======================= MOON BOAT ======================= */
function moon() {
  seed = 7;
  const bgStars = (() => { let s = ""; for (let i = 0; i < 260; i++) s += `<circle cx="${f1(rnd()*1280)}" cy="${f1(rnd()*455)}" r="${(.4 + rnd()*.9).toFixed(2)}" fill="#F4ECCF" opacity="${(.3+rnd()*.6).toFixed(2)}"/>`; return s; })();
  const spA = sparks(12, 240, 1280, 20, 420, "#FBF3D6", [1010, 160, 110]), spB = sparks(12, 240, 1280, 20, 420, "#FBF3D6", [1010, 160, 110]);
  let w = ""; for (let i = 0; i < 90; i++) { const y = 476 + Math.pow(rnd(), 1.4)*240, len = 10 + (y-470)*.28*rnd() + 6, x = rnd()*1280, near = Math.abs(x - 1010) < 140;
    w += `<path d="M${f1(x)},${f1(y)} q${f1(len/2)},-3 ${f1(len)},0" stroke="${near ? '#8C97CF' : '#3E4C8C'}" stroke-width="${(1 + (y-470)/160).toFixed(2)}" fill="none" stroke-linecap="round" opacity=".7"/>`; }
  const refl = () => { let h = ""; for (let i = 0; i < 22; i++) { const y = 480 + i*11 + rnd()*5, ww = 130 - i*3.6 + rnd()*36, x = 1010 - ww/2 + (rnd()-.5)*34;
    h += `<path d="M${f1(x)},${f1(y)} h${f1(ww)}" stroke="#F4ECCF" stroke-width="${(3.2-i*.1).toFixed(2)}" stroke-linecap="round" opacity="${(.8-i*.03).toFixed(2)}"/>`; } return h; };
  const rA = refl(), rB = refl();
  let reeds = `<path d="M1080,720 C1090,670 1140,640 1200,646 C1250,650 1280,670 1280,720 Z" fill="#0C1130" stroke="#05081A" stroke-width="2"/><path d="M1110,668 C1140,650 1180,646 1210,652" fill="none" stroke="#4A5795" stroke-width="2" stroke-linecap="round" opacity=".7"/>`;
  for (let i = 0; i < 16; i++) { const x = 1060 + rnd()*220, h = 70 + rnd()*90, bend = (rnd()-.5)*40;
    reeds += `<path d="M${f1(x)},722 Q${f1(x+bend*.3)},${f1(722-h*.6)} ${f1(x+bend)},${f1(722-h)}" fill="none" stroke="#1E2A55" stroke-width="2.6" stroke-linecap="round"/>`;
    if (i % 3 === 0) reeds += `<ellipse cx="${f1(x+bend)}" cy="${f1(722-h+8)}" rx="3.5" ry="10" fill="#4A3424" stroke="#05081A" stroke-width="1.2" transform="rotate(${f1(bend/3)} ${f1(x+bend)} ${f1(722-h+8)})"/>`; }
  const bg = svgL("L", `<rect width="1280" height="720" fill="url(#gcs-nightSky)"/>
      <ellipse cx="560" cy="200" rx="560" ry="70" transform="rotate(-18 560 200)" fill="#8D90D6" opacity=".16" filter="url(#gcs-soft)"/><ellipse cx="560" cy="200" rx="420" ry="26" transform="rotate(-18 560 200)" fill="#C7C4EE" opacity=".12" filter="url(#gcs-soft)"/>
      ${bgStars}<rect y="470" width="1280" height="250" fill="url(#gcs-sea)"/>
      <g filter="url(#gcs-pencil)"><path d="M260,470 C330,446 420,444 520,458 C600,450 700,452 760,470 Z" fill="#1A2350" stroke="#0D1230" stroke-width="1.5"/>
        <path d="M0,470 L0,446 C50,430 120,434 170,452 C200,446 230,452 250,470 Z" fill="#10173A" stroke="#05081A" stroke-width="2"/>
        <path d="M860,470 C930,424 1020,418 1090,446 C1150,436 1220,440 1280,452 L1280,470 Z" fill="#10173A" stroke="#05081A" stroke-width="2"/>
        <path d="M1166,446 L1170,388 L1186,388 L1190,446 Z" fill="url(#gcs-lhStripe)" stroke="#05081A" stroke-width="1.8"/><rect x="1166" y="376" width="24" height="13" rx="2" fill="#FFE8A6" stroke="#05081A" stroke-width="1.8"/>
        <path d="M1162,377 L1178,362 L1194,377 Z" fill="#B14A42" stroke="#05081A" stroke-width="1.8"/><rect x="1150" y="444" width="56" height="6" fill="#0B1130"/>${w}</g>`) +
    svgL("L anim beam", `<path d="M1170,382 L880,340 L880,420 Z" fill="url(#gcs-beamG)"/><circle cx="1178" cy="382" r="22" fill="#FFF2C0" opacity=".5"/>`) +
    svgL("L anim tw-a", spA) + svgL("L anim tw-b", spB) + svgL("L", `<g filter="url(#gcs-pencil)">${reeds}</g>`) +
    [[1100,600,0],[1160,570,-2.3],[1220,610,-4.1],[1130,640,-5.5]].map(([x,y,d]) => `<div class="anim ff" style="left:${x}px; top:${y}px; animation-delay:${d}s"></div>`).join("") +
    `<div class="shoot anim" style="left:760px; top:70px"><i></i></div>`;
  const moonH = svgL("L", `<circle cx="1010" cy="160" r="240" fill="url(#gcs-moonGlow)"/><g filter="url(#gcs-pencil)">
      <circle cx="1010" cy="160" r="76" fill="#F4ECCF" stroke="#1A1626" stroke-width="2"/><path d="M952,110 A76,76 0 0 0 1010,236 A64,76 0 0 1 952,110 Z" fill="url(#gcs-hatchN)"/>
      <g fill="#E3D8B4" stroke="#C9BD98" stroke-width="1.2"><circle cx="985" cy="138" r="13"/><circle cx="1033" cy="185" r="17"/><circle cx="1040" cy="128" r="7"/><circle cx="1000" cy="196" r="6"/><circle cx="1058" cy="160" r="5"/></g>
      <path d="M1040,206 C1080,200 1120,206 1170,200" stroke="#2A356A" stroke-width="5" stroke-linecap="round" fill="none" opacity=".5"/></g>`);
  const reflH = svgL("L anim sh-a", rA) + svgL("L anim sh-b", rB);
  const boatSvg = `<g filter="url(#gcs-pencil)">
    <path d="M190,104 C230,52 270,30 300,20" fill="none" stroke="#C49A6C" stroke-width="3.2" stroke-linecap="round"/><path d="M300,20 C304,90 312,150 322,206" fill="none" stroke="#E8E2D0" stroke-width="1" opacity=".75"/>
    <g stroke="#1A1626" stroke-width="1.8"><circle cx="322" cy="206" r="5" fill="#E05A4A"/><path d="M317,206 h10"/></g>
    <use href="#gcs-turtle" x="92" y="38" width="118" height="102"/><use href="#gcs-beanie" x="92" y="38" width="118" height="102"/>
    <g stroke="#1A1626" stroke-width="2.4" stroke-linejoin="round" stroke-linecap="round">
      <path d="M44,132 L38,40" fill="none" stroke="#6E4630" stroke-width="4.5"/><path d="M38,40 L20,38" fill="none" stroke="#6E4630" stroke-width="3.2"/>
      <path d="M38,46 L60,40 L38,34" fill="#D65A4A" stroke-width="1.6"/><path d="M22,38 L22,46" fill="none" stroke-width="1.6"/>
      <rect x="14" y="46" width="16" height="22" rx="3" fill="#FAE289"/><path d="M14,52 h16 M14,62 h16 M22,46 v22" fill="none" stroke-width="1.2" opacity=".6"/>
      <path d="M226,124 L236,100 L262,100 L270,126 Z" fill="#9AA0B8"/><path d="M232,108 C242,102 256,102 266,108" fill="none" stroke-width="1.4"/>
      <path d="M244,100 C240,86 250,82 256,90 C262,82 270,90 262,100" fill="#FA9F75" stroke-width="1.8"/>
      <path d="M22,128 C40,190 270,196 312,124 Z" fill="#A86B45"/><path d="M24,134 C100,148 220,148 310,130" fill="none" stroke-width="1.8"/>
      <path d="M32,152 C100,166 220,166 300,148" fill="none" stroke-width="1.4" opacity=".7"/><path d="M48,170 C110,182 210,182 284,166" fill="none" stroke-width="1.4" opacity=".6"/>
      <path d="M22,128 C100,140 220,140 312,124" fill="none" stroke="#7A4E32" stroke-width="5"/><path d="M150,150 C170,190 220,214 250,226" fill="none" stroke="#C49A6C" stroke-width="5"/>
      <path d="M242,222 L262,234 L250,214 Z" fill="#C49A6C" stroke-width="1.6"/></g>
    <path d="M40,150 C90,170 200,172 290,146 L296,140 C210,166 90,166 34,142 Z" fill="url(#gcs-hatchN)" opacity=".8"/></g>`;
  const boatH = svgL("L", `<g fill="none" stroke="#9AA6DA" stroke-width="2" stroke-linecap="round"><ellipse class="ripple2 anim" cx="340" cy="612" rx="170" ry="16"/><ellipse class="ripple2 anim" style="animation-delay:-1.8s" cx="340" cy="612" rx="170" ry="16"/><ellipse class="ripple2 anim" style="animation-delay:-.9s" cx="492" cy="602" rx="20" ry="5"/></g>`) +
    `<div class="boatbox anim"><svg viewBox="0 0 340 236" width="340" height="236" overflow="visible">${boatSvg}</svg><div class="glow" style="left:-38px; top:-3px; width:120px; height:120px"></div></div>`;
  return { bg, heroes:[ hero([930, 82, 160, 160], "right", "top", moonH), hero([930, 470, 160, 250], "right", "top", reflH), hero([160, 380, 350, 250], "left", "bottom", boatH) ], fg:"" };
}

/* ======================= TINY PLANET ======================= */
function space() {
  seed = 33;
  const bg = svgL("L", `<rect width="1280" height="720" fill="url(#gcs-skySpace)"/>
    <ellipse cx="720" cy="260" rx="300" ry="140" fill="#8EABE1" opacity=".22" filter="url(#gcs-soft)"/><ellipse cx="560" cy="420" rx="220" ry="110" fill="#E8A0C0" opacity=".2" filter="url(#gcs-soft)"/>
    <ellipse cx="900" cy="380" rx="220" ry="120" fill="#FA9F75" opacity=".15" filter="url(#gcs-soft)"/>${stars(320, 720)}`) +
    svgL("L anim tw-a", sparks(14, 240, 1280, 10, 470)) + svgL("L anim tw-b", sparks(14, 240, 1280, 10, 470)) +
    `<div class="anim cross" style="position:absolute; left:1300px; top:250px; width:60px; height:30px;"><svg viewBox="0 0 60 30" width="60" height="30"><g stroke="#1A1430" stroke-width="1.6"><rect x="0" y="9" width="18" height="12" fill="#8EABE1"/><rect x="42" y="9" width="18" height="12" fill="#8EABE1"/><rect x="22" y="6" width="16" height="18" rx="3" fill="#D9DDE8"/><path d="M18,15 h4 M38,15 h4 M30,6 l0,-5" fill="none"/></g></svg></div>
    <div class="shoot anim" style="left:820px; top:90px"><i></i></div>`;
  const ringed = svgL("L", `<g filter="url(#gcs-pencil)" transform="rotate(-16 420 150)" stroke="#1A1430" stroke-width="2.2">
    <path d="M300,150 A120,24 0 0 1 540,150" fill="none" stroke="#E9C9A0" stroke-width="10"/><circle cx="420" cy="150" r="62" fill="#F2A779"/>
    <path d="M362,130 C390,124 450,124 478,132 M358,152 C400,146 440,146 482,154 M364,174 C392,170 448,170 476,176" fill="none" stroke="#C9714C" stroke-width="7" stroke-linecap="round" opacity=".7"/>
    <path d="M420,88 A62,62 0 0 1 420,212 A50,62 0 0 0 420,88 Z" fill="url(#gcs-hatch)" stroke="none"/>
    <path d="M300,150 A120,24 0 0 0 540,150" fill="none" stroke="#E9C9A0" stroke-width="10"/></g>
    <g filter="url(#gcs-pencil)"><circle cx="560" cy="80" r="14" fill="#C9C6E8" stroke="#1A1430" stroke-width="2"/><circle cx="556" cy="76" r="3" fill="#ABA8D0"/></g>`);
  let pl = `<g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="2.2" stroke-linejoin="round"><circle r="200" fill="#8EA674"/>
     <path d="M-200,0 A200,200 0 0 1 200,0 A200,170 0 0 0 -200,0 Z" fill="#A2B886" stroke="none"/>
     <circle cx="-60" cy="-110" r="22" fill="#7A9462"/><circle cx="80" cy="-60" r="30" fill="#7A9462"/><circle cx="-110" cy="40" r="26" fill="#7A9462"/><circle cx="40" cy="90" r="18" fill="#7A9462"/><circle cx="120" cy="60" r="12" fill="#7A9462"/><circle cx="-150" cy="-60" r="10" fill="#7A9462"/></g>`;
  const rim = [[-40, pine(0, 0, 1.2, "#4E6B3C", "#6F8A55")], [-28, pine(0, 0, .8, "#4E6B3C", "#6F8A55")],
    [25, `<g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><path d="M0,0 L0,-60" fill="none"/><path d="M0,-60 L28,-52 L0,-44 Z" fill="#FA9F75"/></g>`],
    [55, `<g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><path d="M-14,0 L-14,-34 L14,-34 L14,0 Z" fill="#F5F1E8"/><path d="M-20,-32 L0,-52 L20,-32 Z" fill="#D65A4A"/><rect x="-5" y="-16" width="10" height="16" fill="#8EABE1"/></g>`],
    [100, `<g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><path d="M-12,-2 L-12,-60 C-12,-80 0,-96 0,-96 C0,-96 12,-80 12,-60 L12,-2 Z" fill="#F5F1E8"/><circle cx="0" cy="-58" r="6" fill="#8EABE1"/><path d="M-12,-20 L-24,0 L-12,-2 Z M12,-20 L24,0 L12,-2 Z" fill="#D65A4A"/></g>`],
    [150, pine(0, 0, 1, "#4E6B3C", "#6F8A55")], [180, `<g stroke="${INK}" stroke-width="2"><path d="M0,0 l0,-22" fill="none"/><circle cx="0" cy="-26" r="6" fill="#FAE289"/></g>`],
    [210, pine(0, 0, 1.3, "#4E6B3C", "#6F8A55")], [250, `<g stroke="${INK}" stroke-width="2"><path d="M-18,0 C-16,-14 16,-14 18,0 Z" fill="#9AA0B8"/></g>`],
    [290, `<g stroke="${INK}" stroke-width="2"><path d="M0,0 l0,-18" fill="none"/><circle cx="0" cy="-22" r="5" fill="#F2A7BF"/></g>`], [320, pine(0, 0, .9, "#4E6B3C", "#6F8A55")]];
  for (const [a, g] of rim) pl += `<g transform="rotate(${a}) translate(0 -198)" filter="url(#gcs-pencil)">${g}</g>`;
  const planetH = svgL("L", `<circle cx="1110" cy="720" r="250" fill="url(#gcs-halo)"/>`) +
    `<div class="anim spin" style="position:absolute; left:910px; top:520px; width:400px; height:400px;"><svg viewBox="-200 -200 400 400" width="400" height="400" overflow="visible">${pl}</svg></div>
     <div class="anim hop" style="position:absolute; left:0; top:0; width:1280px; height:720px;">${svgL("L", `<g filter="url(#gcs-pencil)">${turtleAt(1110, 524, 1.05, ["helmet"], false, ["pack"])}</g>`)}</div>`;
  return { bg, heroes:[ hero([1010, 372, 210, 348], "right", "bottom", planetH), hero([292, 64, 284, 150], "left", "top", ringed) ], fg:"" };
}

/* ======================= SNOW CABIN ======================= */
function snow() {
  seed = 45;
  let back = `<rect width="1280" height="720" fill="url(#gcs-skySnow)"/>${stars(60, 220, "#FFFFFF")}
    <g filter="url(#gcs-pencil)"><path d="M380,90 A30,30 0 1 0 404,138 A24,24 0 1 1 380,90 Z" fill="#FBF6E6" stroke="${INK}" stroke-width="1.6"/></g><g filter="url(#gcs-pencil)">`;
  for (const [px, py, w] of [[150, 420, 190], [420, 380, 210], [700, 430, 170], [960, 370, 220], [1220, 420, 180]]) { const base = 560, h = base - py, sh = `M${px},${py} Q${px + w * .45},${py + h * .35} ${px + w},${base} L${px + w * .2},${base} Q${px + w * .08},${py + h * .5} ${px},${py} Z`;
    back += `<path d="M${px - w},${base} Q${px - w * .45},${py + h * .35} ${px},${py} Q${px + w * .45},${py + h * .35} ${px + w},${base} Z" fill="#E7EAF6" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/><path d="${sh}" fill="#C3CBE5"/><path d="${sh}" fill="url(#gcs-hatch)"/>`; }
  back += `</g>`;
  const hm = x => 560 + 18 * Math.sin(x / 150) + 8 * Math.sin(x / 47 + 2);
  back += `<g filter="url(#gcs-pencil)"><path d="${curve(hm, 0, 1280)} L1280,720 L0,720 Z" fill="url(#gcs-snowG)" stroke="${INK}" stroke-width="2"/>`;
  for (let i = 0; i < 40; i++) { const x = R(0, 1280); back += pine(x, hm(x) + R(4, 20), R(.6, 1.2), "#3F5E4A", "#56775F", true); }
  back += `</g>`;
  const hf = x => 640 + 12 * Math.sin(x / 200 + 1);
  back += `<g filter="url(#gcs-pencil)"><path d="${curve(hf, 0, 1280)} L1280,720 L0,720 Z" fill="#F4F6FC" stroke="${INK}" stroke-width="2"/>
    <path d="M0,700 C200,690 420,700 640,694 C860,688 1060,700 1280,692" fill="none" stroke="#C9D3E8" stroke-width="10" stroke-linecap="round" opacity=".7"/>`;
  for (let x = 460; x < 820; x += 46) back += `<path d="M${x},${f1(hf(x) + 6)} l0,-38" stroke="#6B4A32" stroke-width="6" stroke-linecap="round"/><path d="M${x - 4},${f1(hf(x) - 32)} l8,0" stroke="#F7F9FE" stroke-width="6" stroke-linecap="round"/>`;
  back += `<path d="M460,${f1(hf(460) - 12)} L820,${f1(hf(820) - 12)} M460,${f1(hf(460) - 24)} L820,${f1(hf(820) - 24)}" stroke="#6B4A32" stroke-width="3"/>`;
  for (let i = 0; i < 9; i++) back += `<ellipse cx="${f1(640 + i * 32)}" cy="${f1(708 - i * 7 + (i % 2) * 6)}" rx="5" ry="2.6" fill="#C9D3E8"/>`;
  back += `</g>`;
  // left hero: snowman + the turtle on a log with cocoa
  const leftH = svgL("L", `<g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="2" stroke-linejoin="round" stroke-linecap="round">
    <circle cx="300" cy="652" r="32" fill="#FAFBFF"/><circle cx="300" cy="604" r="23" fill="#FAFBFF"/><circle cx="300" cy="570" r="16" fill="#FAFBFF"/>
    <path d="M285,557 L315,557 L311,530 L289,530 Z" fill="#2E2A30"/><path d="M279,557 h42" stroke-width="3"/>
    <path d="M301,572 L319,576 L301,578 Z" fill="#FA9F75"/><circle cx="295" cy="566" r="2" fill="${INK}"/><circle cx="306" cy="565" r="2" fill="${INK}"/>
    <path d="M285,588 C293,594 307,594 315,588 L315,594 C307,600 293,600 285,594 Z" fill="#4E7FC0"/><path d="M309,594 L315,612 L307,612 Z" fill="#4E7FC0"/>
    <path d="M279,600 L254,586 M260,589 l-6,-8" fill="none" stroke="#6B4A32" stroke-width="2.6"/><circle cx="300" cy="598" r="2" fill="${INK}"/><circle cx="300" cy="610" r="2" fill="${INK}"/>
    <rect x="336" y="652" width="92" height="18" rx="9" fill="#8A5A3C"/><ellipse cx="428" cy="661" rx="6" ry="9" fill="#C9935A"/><circle cx="428" cy="661" r="3" fill="none" stroke-width="1.2"/>
    <path d="M346,658 h40 M360,664 h50" fill="none" stroke-width="1.1" opacity=".5"/></g>
    <g filter="url(#gcs-pencil)">${turtleAt(382, 658, .74, ["scarfW", "mug"])}</g>`) +
    [0, 1, 2].map(i => `<div class="steam anim" style="left:404px; top:611px; animation-delay:${-i * .85}s"></div>`).join("");
  // right hero: the cabin
  let logs = ""; for (let y = 470; y < 600; y += 13) logs += `<path d="M900,${y} h250" stroke="${INK}" stroke-width="1.2" opacity=".5"/><circle cx="902" cy="${y + 6}" r="5" fill="#B88A5E" stroke="${INK}" stroke-width="1.2"/><circle cx="1148" cy="${y + 6}" r="5" fill="#B88A5E" stroke="${INK}" stroke-width="1.2"/>`;
  let ic = ""; for (let x = 890; x < 1170; x += 14) ic += `<path d="M${x},468 l4,${f1(R(8, 18))} l4,-${f1(R(8, 18))}" fill="#E6F0FA" stroke="${INK}" stroke-width="1"/>`;
  const cabin = `<g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round">
    <rect x="1080" y="360" width="34" height="80" fill="#9AA0B8"/><path d="M1080,380 h34 M1080,400 h34 M1080,420 h34 M1097,360 v20 M1090,380 v20 M1104,400 v20" fill="none" stroke-width="1.2" opacity=".6"/>
    <rect x="1076" y="350" width="42" height="14" rx="4" fill="#F7F9FE"/>
    <rect x="900" y="466" width="250" height="134" fill="#8A5A3C"/>${logs}
    <path d="M870,472 L1025,380 L1180,472 Z" fill="#6E3B2E"/>
    <path d="M862,476 C900,466 940,472 980,462 C1020,452 1040,380 1025,372 C1040,380 1070,452 1110,462 C1140,468 1170,466 1188,476 L1180,466 L1025,368 L870,466 Z" fill="#F7F9FE"/>${ic}
    <rect x="920" y="500" width="60" height="50" fill="#FFD98A"/><path d="M950,500 v50 M920,525 h60" fill="none" stroke="#6B4A32" stroke-width="3"/><path d="M916,552 h68" stroke="#F7F9FE" stroke-width="6"/>
    <rect x="1070" y="500" width="56" height="50" fill="#FFD98A"/><path d="M1098,500 v50 M1070,525 h56" fill="none" stroke="#6B4A32" stroke-width="3"/><path d="M1066,552 h64" stroke="#F7F9FE" stroke-width="6"/>
    <path d="M1000,600 L1000,520 C1000,505 1050,505 1050,520 L1050,600 Z" fill="#5A3A28"/><circle cx="1042" cy="562" r="3" fill="#FAE289"/>
    <path d="M1012,520 C1012,512 1038,512 1038,520 Z" fill="#3B7A50"/><circle cx="1025" cy="512" r="3" fill="#D65A4A"/>
    <rect x="880" y="598" width="290" height="12" fill="#6B4A32"/></g>`;
  const lp = []; for (let i = 0; i <= 16; i++) { const t = i / 16; lp.push([872 + t * 306, 474 - (t < .5 ? t : 1 - t) * 2 * 92 + 4]); }
  const lc = ["#FAE289", "#D65A4A", "#8EA674", "#8EABE1"]; let la = "", lb = "";
  lp.forEach(([x, y], i) => { const b = `<circle cx="${f1(x)}" cy="${f1(y + 4)}" r="3.5" fill="${lc[i % 4]}" stroke="${INK}" stroke-width="1"/><circle cx="${f1(x)}" cy="${f1(y + 4)}" r="10" fill="${lc[i % 4]}" opacity=".35"/>`; if (i % 2) la += b; else lb += b; });
  const rightH = svgL("L", cabin) + svgL("L anim breathe", `<circle cx="950" cy="525" r="80" fill="url(#gcs-warm)"/><circle cx="1098" cy="525" r="80" fill="url(#gcs-warm)"/>`) +
    svgL("L anim tw-a", la) + svgL("L anim tw-b", lb) + [0, 1, 2, 3].map(i => `<div class="puff anim" style="left:1080px; top:330px; animation-delay:${-i * 1.25}s"></div>`).join("");
  const flakes = (n, a, b, op) => () => { let s = ""; for (let i = 0; i < n; i++) s += `<circle cx="${f1(R(0, 1280))}" cy="${f1(R(0, 720))}" r="${R(a, b).toFixed(2)}" fill="#FFFFFF" opacity="${op}"/>`; return s; };
  return { bg: svgL("L", back), heroes:[ hero([862, 345, 328, 267], "right", "bottom", rightH), hero([250, 526, 185, 148], "left", "bottom", leftH) ],
    fg: fallLayer(22, tiled(flakes(120, .8, 1.8, .8))) + fallLayer(13, tiled(flakes(50, 2, 3.4, .9))) };
}

/* ======================= DESERT CARAVAN ======================= */
function desert() {
  seed = 57;
  const d1 = x => 505 + 22 * Math.sin(x / 160 + .5) + 8 * Math.sin(x / 70);
  const w = x => Math.min(1, Math.max(0, (900 - x) / 320));
  const d2 = x => 548 + 28 * w(x) * Math.sin(x / 140);
  const d3 = x => 640 + 30 * Math.sin(x / 240 + 2);
  let rip = ""; for (let i = 0; i < 60; i++) { const x = R(0, 1280), y = d3(x) + R(14, 80), l = R(20, 60); rip += `M${f1(x)},${f1(y)} q${f1(l / 2)},-4 ${f1(l)},0 `; }
  for (let i = 0; i < 30; i++) { const x = R(0, 800), y = d2(x) + R(10, 60), l = R(16, 40); rip += `M${f1(x)},${f1(y)} q${f1(l / 2)},-3 ${f1(l)},0 `; }
  const bg = svgL("L", `<rect width="1280" height="720" fill="url(#gcs-skyDesert)"/>${stars(40, 140, "#FFF4E0")}
    <circle cx="640" cy="490" r="240" fill="url(#gcs-sunD)"/><circle cx="640" cy="490" r="112" fill="#FFDC8E"/>
    <path d="M520,450 C600,444 690,456 770,448 M550,474 C610,468 680,480 740,472" stroke="#F7B27A" stroke-width="6" stroke-linecap="round" fill="none" opacity=".8"/>
    <g opacity=".6"><path class="sky" d="M60,120 C220,110 340,126 500,116" stroke="#E7889A" stroke-width="10" stroke-linecap="round" fill="none"/><path class="sky" d="M760,200 C900,190 1000,206 1160,196" stroke="#F3A487" stroke-width="8" stroke-linecap="round" fill="none"/></g>
    <g filter="url(#gcs-pencil)"><path d="${curve(d1, 0, 1280)} L1280,720 L0,720 Z" fill="#E7AE78" stroke="${INK}" stroke-width="2"/>
    <path d="${curve(d2, 0, 1280)} L1280,720 L0,720 Z" fill="url(#gcs-sandM)" stroke="${INK}" stroke-width="2"/><path d="${curve(x => d2(x) + 3, 0, 1280)}" fill="none" stroke="#F6C894" stroke-width="3" opacity=".8"/>
    <path d="${curve(d3, 0, 1280)} L1280,720 L0,720 Z" fill="url(#gcs-sandF)" stroke="${INK}" stroke-width="2"/><path d="${curve(x => d3(x) + 3, 0, 1280)}" fill="none" stroke="#F8CF9A" stroke-width="3" opacity=".8"/>
    <path d="${rip}" fill="none" stroke="#9C5733" stroke-width="1.3" stroke-linecap="round" opacity=".55"/></g>`) +
    `<div class="anim cross" style="position:absolute; left:1300px; top:170px; width:120px; height:50px;"><svg viewBox="0 0 120 50" width="120" height="50"><path d="M10,30 q8,-9 16,0 q8,-9 16,0 M60,14 q6,-7 12,0 q6,-7 12,0 M90,36 q6,-7 12,0 q6,-7 12,0" fill="none" stroke="#3A2A40" stroke-width="2.2" stroke-linecap="round"/></svg></div>` +
    svgL("L", [[300, 680, 0], [700, 660, -3], [1000, 700, -6], [520, 600, -4.5]].map(([x, y, d]) => `<path class="wisp anim" style="animation-delay:${d}s" d="M${x},${y} q30,-6 60,0 q30,6 60,0" fill="none" stroke="#FCE3BE" stroke-width="2.2" stroke-linecap="round"/>`).join(""));
  const palm = (x, y, h, lean) => { let g = `<path d="M${x},${y} Q${x + lean * .3},${y - h * .6} ${x + lean},${y - h}" fill="none" stroke="${INK}" stroke-width="11" stroke-linecap="round"/><path d="M${x},${y} Q${x + lean * .3},${y - h * .6} ${x + lean},${y - h}" fill="none" stroke="#8A6040" stroke-width="7.5" stroke-linecap="round"/>`;
    for (let k = 1; k < 8; k++) { const t = k / 8, px = x + lean * (.6 * t * (1 - t) + t * t), py = y - h * (1.2 * t * (1 - t) + t * t); g += `<path d="M${f1(px - 4)},${f1(py)} l8,-2" stroke="${INK}" stroke-width="1.2"/>`; }
    const tx = x + lean, ty = y - h;
    for (const [a, l] of [[-160, 70], [-130, 80], [-95, 60], [-60, 82], [-25, 72], [10, 60], [170, 64]]) { const r = a * Math.PI / 180, ex = tx + Math.cos(r) * l, ey = ty + Math.sin(r) * l * .6 + 20;
      g += `<path d="M${tx},${ty} Q${f1(tx + Math.cos(r) * l * .5)},${f1(ty + Math.sin(r) * l * .5 - 18)} ${f1(ex)},${f1(ey)} Q${f1(tx + Math.cos(r) * l * .45)},${f1(ty + Math.sin(r) * l * .45 - 4)} ${tx},${ty} Z" fill="#4E7A45" stroke="${INK}" stroke-width="1.8" stroke-linejoin="round"/>`; }
    return g + `<circle cx="${tx - 4}" cy="${ty + 6}" r="5" fill="#7A4E32" stroke="${INK}" stroke-width="1.4"/><circle cx="${tx + 5}" cy="${ty + 8}" r="5" fill="#7A4E32" stroke="${INK}" stroke-width="1.4"/>`; };
  const oasisH = svgL("L", `<g filter="url(#gcs-pencil)"><ellipse cx="320" cy="604" rx="88" ry="16" fill="#6FB3C9" stroke="${INK}" stroke-width="2"/><path d="M270,600 h40 M340,606 h34" stroke="#D8F0F5" stroke-width="2.4" stroke-linecap="round"/>
    <path d="M226,604 C236,590 256,592 262,600 M384,606 C392,594 414,594 420,604" fill="#5E8A4E" stroke="${INK}" stroke-width="1.6"/>${palm(282, 600, 150, -26)}${palm(352, 604, 118, 24)}${palm(250, 606, 88, -12)}</g>`);
  const camel = (ox, rider, packs) => {
    const leg = (x1, y1, x2, y2) => `<path d="M${x1},${y1} L${x2},${y2}" stroke="${INK}" stroke-width="9" stroke-linecap="round"/><path d="M${x1},${y1} L${x2},${y2}" stroke="#C98B56" stroke-width="6" stroke-linecap="round"/>`;
    const A = leg(52, 90, 42, 134) + leg(62, 90, 66, 134) + leg(108, 90, 100, 134) + leg(118, 90, 124, 134), B = leg(52, 90, 58, 134) + leg(62, 90, 54, 134) + leg(108, 90, 114, 134) + leg(118, 90, 110, 134);
    let g = `<g transform="translate(${ox} 0)"><g class="legA">${A}</g><g class="legB">${B}</g><g class="plod">
      <path d="M128,70 C138,78 138,92 134,100" fill="none" stroke="${INK}" stroke-width="2.4" stroke-linecap="round"/>
      <path d="M54,72 C44,60 34,44 28,34" fill="none" stroke="${INK}" stroke-width="18" stroke-linecap="round"/><path d="M54,72 C44,60 34,44 28,34" fill="none" stroke="#C98B56" stroke-width="14" stroke-linecap="round"/>
      <path d="M40,90 C30,72 44,56 58,58 C68,28 96,28 104,50 C112,42 132,50 130,72 C132,88 116,96 100,94 L50,94 C44,94 40,92 40,90 Z" fill="#C98B56" stroke="${INK}" stroke-width="2.4" stroke-linejoin="round"/>
      <path d="M62,60 C72,40 92,38 100,54" fill="none" stroke="#E2AE78" stroke-width="5" stroke-linecap="round" opacity=".8"/>
      <ellipse cx="18" cy="34" rx="15" ry="9" fill="#C98B56" stroke="${INK}" stroke-width="2.4"/><path d="M24,26 l4,-7 l3,7" fill="#C98B56" stroke="${INK}" stroke-width="1.8" stroke-linejoin="round"/>
      <circle cx="16" cy="31" r="2" fill="${INK}"/><path d="M5,37 q4,3 8,1" fill="none" stroke="${INK}" stroke-width="1.6" stroke-linecap="round"/>`;
    if (packs) g += `<g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><rect x="66" y="52" width="34" height="30" rx="6" fill="#8EABE1"/><path d="M66,60 h34 M66,74 h34" stroke="#F5F1E8" stroke-width="3"/><rect x="74" y="36" width="20" height="16" rx="4" fill="#D65A4A"/></g>`;
    else g += `<g stroke="${INK}" stroke-width="2" stroke-linejoin="round"><path d="M64,58 C70,44 96,42 102,56 L98,66 C90,58 74,58 68,66 Z" fill="#D65A4A"/><path d="M68,60 l-4,22 M98,60 l4,22" fill="none" stroke="#FAE289" stroke-width="2"/></g>`;
    if (rider) g += `<g transform="translate(${f1(84 + 62 * .5)} ${f1(46 - 99 * .5)}) scale(-.5 .5)"><use href="#gcs-turtle" width="120" height="104"/><use href="#gcs-turban" width="120" height="104"/></g>`;
    return g + `</g></g>`; };
  const camelsH = `<div style="position:absolute; left:1008px; top:${548 - 134}px; width:270px; height:140px;"><svg viewBox="0 0 270 140" width="270" height="140" overflow="visible"><g filter="url(#gcs-pencil)">
      ${camel(108, false, true)}<path d="M134,74 C140,66 138,50 134,40" fill="none" stroke="#7A4E32" stroke-width="1.6"/>${camel(0, true, false)}</g></svg></div>`;
  return { bg, heroes:[ hero([1004, 400, 274, 150], "right", "bottom", camelsH), hero([200, 440, 240, 176], "left", "bottom", oasisH) ], fg:"" };
}

/* ======================= CHERRY BLOSSOM HILL ======================= */
function bloom() {
  seed = 69;
  let back = `<rect width="1280" height="720" fill="url(#gcs-skyBloom)"/><g filter="url(#gcs-pencil)">`;
  for (const [cx, cy, rx, ry] of [[360, 110, 90, 26], [700, 70, 120, 30], [560, 190, 70, 18]]) back += `<g class="sky"><path d="${blob(cx, cy, rx, ry, 10)}" fill="#FFFFFF" stroke="${INK}" stroke-width="1.8"/><path d="${blob(cx, cy + 8, rx * .8, ry * .45, 8)}" fill="#F5E4EC"/></g>`;
  for (const [px, py, w] of [[420, 400, 260], [820, 430, 240], [1180, 410, 230]]) { const base = 560, h = base - py;
    back += `<path d="M${px - w},${base} Q${px - w * .5},${py + h * .2} ${px},${py} Q${px + w * .5},${py + h * .2} ${px + w},${base} Z" fill="#C9CDEB" stroke="${INK}" stroke-width="2" stroke-linejoin="round"/><path d="M${px},${py} Q${px + w * .5},${py + h * .2} ${px + w},${base} L${px + w * .3},${base} Q${px + w * .1},${py + h * .4} ${px},${py} Z" fill="#B4B9E0"/>`; }
  back += `</g>`;
  const hm = x => 560 + 20 * Math.sin(x / 170) + 10 * Math.sin(x / 63 + 1);
  const hf = x => 620 - 50 * Math.exp(-Math.pow((x - 1050) / 260, 2)) + 10 * Math.sin(x / 90);
  back += `<g filter="url(#gcs-pencil)"><path d="${curve(hm, 0, 1280)} L1280,720 L0,720 Z" fill="#BFD8A0" stroke="${INK}" stroke-width="2"/>`;
  for (let i = 0; i < 14; i++) { const x = R(240, 860), y = hm(x) + R(2, 10); back += `<path d="${blob(x, y - 12, 14, 12, 7)}" fill="${i % 2 ? '#F6C3D3' : '#9DBF7E'}" stroke="${INK}" stroke-width="1.3"/><path d="M${f1(x)},${f1(y)} l0,8" stroke="#6B4A32" stroke-width="2"/>`; }
  back += `<path d="${curve(hf, 0, 1280)} L1280,720 L0,720 Z" fill="#A6C987" stroke="${INK}" stroke-width="2"/>
    <path d="M440,720 C520,690 600,700 700,684 C780,672 860,690 940,720 Z" fill="#9CCBE0" stroke="${INK}" stroke-width="1.8"/>
    <path d="M520,704 h40 M660,692 h30 M780,690 h30" stroke="#E8F6FB" stroke-width="2" stroke-linecap="round"/>
    <path d="M640,700 C660,670 730,670 750,700" fill="none" stroke="#C8463C" stroke-width="9"/>
    <path d="M650,692 l0,-14 M670,681 l0,-14 M695,677 l0,-14 M720,681 l0,-14 M740,692 l0,-14" stroke="#C8463C" stroke-width="3"/><path d="M646,680 C666,656 724,656 744,680" fill="none" stroke="#C8463C" stroke-width="3"/>`;
  let fl = ""; const fc = ["#F6B7C9", "#FFFFFF", "#FAE289", "#F2A7BF"];
  for (let i = 0; i < 80; i++) { const x = R(0, 1280), y = hf(x) + R(8, 90); fl += `<circle cx="${f1(x)}" cy="${f1(y)}" r="${R(1.4, 3).toFixed(1)}" fill="${fc[i % 4]}"/>`; }
  let tuft = ""; for (let i = 0; i < 60; i++) { const x = R(0, 1280), y = hf(x) + R(10, 80); tuft += `M${f1(x)},${f1(y)} l-3,-8 M${f1(x)},${f1(y)} l0,-10 M${f1(x)},${f1(y)} l3,-8 `; }
  back += `<path d="${tuft}" stroke="#6E8F55" stroke-width="1.3" fill="none" stroke-linecap="round"/>${fl}</g>`;
  // left hero: picnic
  const picnicH = svgL("L", `<g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="2" stroke-linejoin="round">
    <path d="M250,604 L400,598 L428,636 L236,646 Z" fill="url(#gcs-check)"/>
    <path d="M378,600 L418,598 L416,624 L380,626 Z" fill="#C9935A"/><path d="M382,600 C384,582 414,580 414,598" fill="none" stroke="#8A6040" stroke-width="3"/><path d="M380,608 h36 M380,616 h36" fill="none" stroke="#8A6040" stroke-width="1.2"/>
    <circle cx="262" cy="628" r="9" fill="#E86A6A"/><path d="M262,619 l2,-5" fill="none"/>
    <ellipse cx="358" cy="626" rx="12" ry="4" fill="#FBF3EE"/><path d="M350,612 L366,612 L364,626 L352,626 Z" fill="#FBF3EE"/></g>
    <g filter="url(#gcs-pencil)">${turtleAt(310, 632, .72, ["book"])}</g>`) +
    [[400, 560, "#FAE289", 0], [330, 585, "#8EABE1", -6]].map(([x, y, c, d]) => `<div class="bfly anim" style="left:${x}px; top:${y}px; animation-delay:${d}s"><svg viewBox="0 0 26 20" width="26" height="20"><g stroke="${INK}" stroke-width="1.2"><path d="M13,10 C6,0 0,4 4,10 C0,16 6,20 13,10 Z" fill="${c}"/><path d="M13,10 C20,0 26,4 22,10 C26,16 20,20 13,10 Z" fill="${c}"/></g></svg></div>`).join("");
  // right hero: the tree
  let tree = `<g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="2.2" stroke-linejoin="round" stroke-linecap="round">
    <path d="M1090,700 C1100,620 1104,540 1100,470 C1096,420 1080,380 1060,340 L1100,332 C1116,380 1130,420 1136,470 C1144,540 1150,620 1170,700 Z" fill="#5A3A33"/>
    <path d="M1080,360 C1040,320 990,300 930,300 M1110,350 C1150,310 1200,290 1260,288 M1100,420 C1060,400 1030,400 1000,410" fill="none" stroke="#3E2824" stroke-width="16"/>
    <path d="M1080,360 C1040,320 990,300 930,300 M1110,350 C1150,310 1200,290 1260,288 M1100,420 C1060,400 1030,400 1000,410" fill="none" stroke="#5A3A33" stroke-width="11"/>
    <path d="M1110,480 C1112,560 1120,620 1130,690 M1124,400 C1130,440 1134,470 1134,500" fill="none" stroke="#3E2824" stroke-width="1.6"/></g><g filter="url(#gcs-pencil)">`;
  for (const [cx, cy, rx, ry, c] of [[1110, 200, 220, 140, "#F2A7BF"], [960, 260, 120, 80, "#F2A7BF"], [1240, 230, 110, 90, "#F2A7BF"], [1090, 150, 170, 90, "#F6BFD0"], [1010, 220, 85, 50, "#FAD3DF"], [1185, 160, 95, 60, "#FAD3DF"], [1115, 110, 85, 40, "#FDE3EA"]])
    tree += `<path d="${blob(cx, cy, rx, ry, 18, .22)}" fill="${c}" stroke="#7A3F52" stroke-width="1.8"/>`;
  for (let i = 0; i < 90; i++) { const a = R(0, 6.28), r = Math.sqrt(rnd()); tree += `<circle cx="${f1(1100 + Math.cos(a) * r * 240)}" cy="${f1(200 + Math.sin(a) * r * 140)}" r="${R(1.5, 3).toFixed(1)}" fill="${i % 3 ? '#FFFFFF' : '#D9708F'}" opacity=".85"/>`; }
  tree += `</g><g filter="url(#gcs-pencil)" stroke="${INK}" stroke-width="1.6" stroke-linejoin="round"><ellipse cx="1180" cy="282" rx="11" ry="8" fill="#8EABE1"/><circle cx="1190" cy="276" r="6" fill="#8EABE1"/><path d="M1196,276 l6,1 l-6,2 Z" fill="#FAE289"/><circle cx="1191" cy="275" r="1.2" fill="${INK}"/><path d="M1170,282 l-8,-3 l2,6 Z" fill="#6E8FCB"/></g>`;
  const petal = (x, y, r, rot, c) => `<ellipse cx="${f1(x)}" cy="${f1(y)}" rx="${f1(r)}" ry="${f1(r * .55)}" transform="rotate(${f1(rot)} ${f1(x)} ${f1(y)})" fill="${c}" stroke="#B8607C" stroke-width=".8"/>`;
  const petals = (n, a, b) => () => { let s = ""; for (let i = 0; i < n; i++) s += petal(R(0, 1280), R(0, 720), R(a, b), R(0, 180), i % 2 ? "#F6BFD0" : "#FBD9E3"); return s; };
  return { bg: svgL("L", back), heroes:[ hero([990, 60, 290, 640], "right", "bottom", svgL("L anim sway", tree), .15), hero([232, 556, 200, 92], "left", "bottom", picnicH) ],
    fg: fallLayer(26, tiled(petals(36, 3, 5))) + fallLayer(16, tiled(petals(14, 5, 8))) };
}


export const SCENE_DRAW = { dragon, moon, space, snow, desert, bloom };
