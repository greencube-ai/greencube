// Physics, chemistry and geometry diagrams. Every coordinate that carries a fact is computed
// from the numbers it stands for (thin lens equation, mirror equation, trig), never eyeballed.
type Pt = [number, number];
const INK = "#4a4238";
const AXIS = "#8c8878";
const ORANGE = "#d9622b";
const VIOLET = "#8a5fd0";
const TEAL = "#1f9e8f";
const BLUE = "#3b83c4";
const RED = "#cf4a43";
const GREEN = "#3f9a55";
const GOLD = "#b98a1f";

const rad = (d: number) => (d * Math.PI) / 180;
// Point at math angle deg (counter-clockwise from +x, y up on the page).
const pol = (cx: number, cy: number, r: number, deg: number): Pt => [cx + r * Math.cos(rad(deg)), cy - r * Math.sin(rad(deg))];
const sector = (cx: number, cy: number, r: number, a0: number, a1: number) => {
  const p = pol(cx, cy, r, a0), q = pol(cx, cy, r, a1);
  return `M${cx},${cy} L${p[0]},${p[1]} A${r},${r} 0 ${a1 - a0 > 180 ? 1 : 0} 0 ${q[0]},${q[1]} Z`;
};
const arc = (cx: number, cy: number, r: number, a0: number, a1: number) => {
  const p = pol(cx, cy, r, a0), q = pol(cx, cy, r, a1);
  return `M${p[0]},${p[1]} A${r},${r} 0 ${a1 - a0 > 180 ? 1 : 0} 0 ${q[0]},${q[1]}`;
};
const lerp = (a: Pt, b: Pt, t: number): Pt => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
const round = (p: Pt): Pt => [Math.round(p[0]), Math.round(p[1])];

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
// A straight arrow. both = a head at each end, for a measured distance.
function Arrow({ a, b, color, w = 3.5, size = 13, both = false }: { a: Pt; b: Pt; color: string; w?: number; size?: number; both?: boolean }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const s = lerp(a, b, both ? (size * 0.8) / l : 0), e = lerp(a, b, 1 - (size * 0.8) / l);
  return (
    <g>
      <line x1={s[0]} y1={s[1]} x2={e[0]} y2={e[1]} stroke={color} strokeWidth={w} />
      {head(b, a, size, color)}
      {both && head(a, b, size, color)}
    </g>
  );
}
// A small head in the middle of a ray, showing which way the light goes.
const midHead = (a: Pt, b: Pt, color: string, t = 0.5) => head(lerp(a, b, t + 0.02), a, 11, color);
function Txt({ x, y, s, size = 15, fill = "currentColor", anchor = "middle", italic = false }: { x: number; y: number; s: string; size?: number; fill?: string; anchor?: "start" | "middle" | "end"; italic?: boolean }) {
  return <text x={x} y={y} fontSize={size} fill={fill} textAnchor={anchor} fontWeight={600} fontStyle={italic ? "italic" : undefined}>{s}</text>;
}
// An upright thick arrow from the axis to its tip: object or image in a ray diagram.
function Fat({ x, base, tip, fill, stroke }: { x: number; base: number; tip: number; fill: string; stroke: string }) {
  const d = tip < base ? 1 : -1;
  const n = tip + d * 22;
  return <polygon points={`${x - 5},${base} ${x - 5},${n} ${x - 14},${n} ${x},${tip} ${x + 14},${n} ${x + 5},${n} ${x + 5},${base}`} fill={fill} stroke={stroke} strokeWidth={2} />;
}

// ---------- Wave: y = rest - A sin(2 pi (x - x0) / wavelength), two and a half wavelengths.
const WV = { x0: 28, lam: 176, A: 115, y: 225 };
const waveY = (x: number) => WV.y - WV.A * Math.sin((2 * Math.PI * (x - WV.x0)) / WV.lam);
function Wave() {
  const lobes = [0, 1, 2, 3, 4].map((n) => {
    const s = WV.x0 + (n * WV.lam) / 2;
    const pts: string[] = [];
    for (let i = 0; i <= 44; i++) { const x = s + (i * WV.lam) / 88; pts.push(`${x},${waveY(x)}`); }
    return { n, d: `M${s},${WV.y} L${pts.join(" L")} Z` };
  });
  const curve: string[] = [];
  for (let x = WV.x0; x <= WV.x0 + 2.5 * WV.lam + 0.1; x += 2) curve.push(`${x},${waveY(x)}`);
  const c1 = WV.x0 + WV.lam / 4, c2 = c1 + WV.lam, c3 = c2 + WV.lam;
  const top = WV.y - WV.A;
  return (
    <g>
      {lobes.map((l) => <path key={l.n} d={l.d} fill={l.n % 2 ? "#b9d9e8" : "#cfe6d8"} />)}
      <line x1={14} y1={WV.y} x2={478} y2={WV.y} stroke={AXIS} strokeWidth={3} strokeDasharray="10 7" />
      <polyline points={curve.join(" ")} fill="none" stroke={BLUE} strokeWidth={5} strokeLinejoin="round" />
      {[c1, c2].map((x) => <line key={x} x1={x} y1={top - 3} x2={x} y2={42} stroke={AXIS} strokeWidth={2} strokeDasharray="5 5" />)}
      <Arrow a={[c1, 58]} b={[c2, 58]} color={VIOLET} both />
      <Arrow a={[c3, WV.y]} b={[c3, top]} color={ORANGE} both />
      <Arrow a={[WV.x0 + WV.lam / 2, WV.y - 62]} b={[WV.x0 + WV.lam / 2, WV.y + 62]} color={RED} both />
      <circle cx={WV.x0 + WV.lam / 2} cy={WV.y} r={8} fill="#f0c9c0" stroke={RED} strokeWidth={2.5} />
      <Arrow a={[110, 400]} b={[370, 400]} color={TEAL} w={5} size={18} />
    </g>
  );
}

// ---------- Convex lens: 1/v = 1/f - 1/u. Object beyond 2F, so a real, inverted, smaller image between F and 2F.
const LN = { x: 245, y: 215, f: 95, u: 215, h: 130, half: 150 };
const lnV = (LN.u * LN.f) / (LN.u - LN.f);
const lnObj: Pt = [LN.x - LN.u, LN.y - LN.h];
const lnImg: Pt = [LN.x + lnV, LN.y + (LN.h * lnV) / LN.u];
function ConvexLens() {
  const R = (LN.half * LN.half + 24 * 24) / 48;
  const T = LN.y - LN.half, B = LN.y + LN.half;
  const hitA: Pt = [LN.x, lnObj[1]], hitC: Pt = [LN.x, lnImg[1]];
  return (
    <g>
      <path d={`M${LN.x},${T} A${R},${R} 0 0 1 ${LN.x},${B} A${R},${R} 0 0 1 ${LN.x},${T} Z`} fill="#c9e4f2" stroke="#3f7fa8" strokeWidth={3} />
      <line x1={14} y1={LN.y} x2={476} y2={LN.y} stroke={AXIS} strokeWidth={3} />
      <polyline points={`${lnObj} ${hitA} ${lnImg}`} fill="none" stroke={ORANGE} strokeWidth={3} />
      {midHead(lnObj, hitA, ORANGE, 0.45)}{midHead(hitA, lnImg, ORANGE, 0.3)}
      <polyline points={`${lnObj} ${lnImg}`} fill="none" stroke={VIOLET} strokeWidth={3} />
      {midHead(lnObj, [LN.x, LN.y], VIOLET, 0.25)}{midHead([LN.x, LN.y], lnImg, VIOLET, 0.3)}
      <polyline points={`${lnObj} ${hitC} ${lnImg}`} fill="none" stroke={TEAL} strokeWidth={3} />
      {midHead(lnObj, hitC, TEAL, 0.72)}{midHead(hitC, lnImg, TEAL, 0.45)}
      <Fat x={lnObj[0]} base={LN.y} tip={lnObj[1]} fill="#9fcf8f" stroke="#3f7a35" />
      <Fat x={lnImg[0]} base={LN.y} tip={lnImg[1]} fill="#eda59c" stroke="#a33f39" />
      {[-2, -1, 1, 2].map((k) => (
        <g key={k}>
          <circle cx={LN.x + k * LN.f} cy={LN.y} r={5} fill="#f2c23e" stroke={INK} strokeWidth={1.5} />
          <Txt x={LN.x + k * LN.f + (k === 2 ? 17 : k === 1 ? -11 : k === -1 ? -11 : 16)} y={LN.y + (Math.abs(k) === 2 ? -10 : 23)} s={Math.abs(k) === 2 ? "2F" : "F"} />
        </g>
      ))}
      <circle cx={LN.x} cy={LN.y} r={5} fill="#fff" stroke={INK} strokeWidth={2} />
      <line x1={LN.x + LN.f} y1={LN.y + 8} x2={LN.x + LN.f} y2={LN.y + 196} stroke={AXIS} strokeWidth={1.5} strokeDasharray="4 5" />
      <Arrow a={[LN.x, LN.y + 188]} b={[LN.x + LN.f, LN.y + 188]} color={GOLD} both size={11} />
    </g>
  );
}

// ---------- Concave mirror: 1/v = 1/f - 1/u, f = R/2, object beyond C. Image between C and F.
const MR = { p: 465, y: 215, R: 345, u: 435, h: 80, half: 170 };
const mrC = MR.p - MR.R, mrF = MR.p - MR.R / 2, mrf = MR.R / 2;
const mrV = (MR.u * mrf) / (MR.u - mrf);
const mrObj: Pt = [MR.p - MR.u, MR.y - MR.h];
const mrImg: Pt = [MR.p - mrV, MR.y + (MR.h * mrV) / MR.u];
const mrX = (dy: number, r = MR.R) => mrC + Math.sqrt(r * r - dy * dy);
function ConcaveMirror() {
  const b = MR.R + 14;
  const hit1: Pt = [mrX(mrObj[1] - MR.y), mrObj[1]];
  const hit3: Pt = [mrX(mrImg[1] - MR.y), mrImg[1]];
  const pole: Pt = [MR.p, MR.y];
  return (
    <g>
      <path d={`M${mrX(-MR.half)},${MR.y - MR.half} A${MR.R},${MR.R} 0 0 1 ${mrX(MR.half)},${MR.y + MR.half} L${mrX(MR.half, b)},${MR.y + MR.half} A${b},${b} 0 0 0 ${mrX(-MR.half, b)},${MR.y - MR.half} Z`} fill="#c9d3dc" stroke="#55657a" strokeWidth={3} />
      {Array.from({ length: 13 }, (_, i) => { const dy = -MR.half + 14 + i * 26; return <line key={i} x1={mrX(dy, MR.R + 4)} y1={dy + MR.y} x2={mrX(dy + 7, b - 1)} y2={dy + 7 + MR.y} stroke="#55657a" strokeWidth={1.5} />; })}
      <line x1={14} y1={MR.y} x2={MR.p} y2={MR.y} stroke={AXIS} strokeWidth={3} />
      <polyline points={`${mrObj} ${hit1} ${mrImg}`} fill="none" stroke={ORANGE} strokeWidth={3} />
      {midHead(mrObj, hit1, ORANGE, 0.5)}{midHead(hit1, mrImg, ORANGE, 0.28)}
      <polyline points={`${mrObj} ${hit3} ${mrImg}`} fill="none" stroke={TEAL} strokeWidth={3} />
      {midHead(mrObj, hit3, TEAL, 0.8)}{midHead(hit3, mrImg, TEAL, 0.5)}
      <polyline points={`${mrObj} ${pole} ${mrImg}`} fill="none" stroke={VIOLET} strokeWidth={3} />
      {midHead(mrObj, pole, VIOLET, 0.3)}{midHead(pole, mrImg, VIOLET, 0.3)}
      <Fat x={mrObj[0] + 0} base={MR.y} tip={mrObj[1]} fill="#9fcf8f" stroke="#3f7a35" />
      <Fat x={mrImg[0]} base={MR.y} tip={mrImg[1]} fill="#eda59c" stroke="#a33f39" />
      {[mrC, mrF].map((x) => <circle key={x} cx={x} cy={MR.y} r={5} fill="#f2c23e" stroke={INK} strokeWidth={1.5} />)}
      <circle cx={MR.p} cy={MR.y} r={5} fill="#fff" stroke={INK} strokeWidth={2} />
      <Txt x={mrC} y={MR.y - 12} s="C" />
      <Txt x={mrF - 3} y={MR.y + 24} s="F" />
      <Txt x={MR.p - 14} y={MR.y - 11} s="P" />
      <line x1={mrF} y1={MR.y + 8} x2={mrF} y2={MR.y + 195} stroke={AXIS} strokeWidth={1.5} strokeDasharray="4 5" />
      <Arrow a={[mrF, MR.y + 188]} b={[MR.p, MR.y + 188]} color={GOLD} both size={11} />
    </g>
  );
}

// ---------- Lever, first class, balanced: effort x effort arm = load x load arm, so arrows are 1:2 and arms 2:1.
const LV = { f: 170, loadArm: 114, effArm: 228, beam: 228, force: 72 };
function Lever() {
  const lx = LV.f - LV.loadArm, ex = LV.f + LV.effArm, under = LV.beam + 16;
  return (
    <g>
      <rect x={15} y={395} width={460} height={20} rx={3} fill="#b9a98c" stroke={INK} strokeWidth={2} />
      <path d={`M${LV.f},${under} L${LV.f + 62},395 L${LV.f - 62},395 Z`} fill="#8fb48c" stroke="#3f6a3c" strokeWidth={3} strokeLinejoin="round" />
      <path d={`M${lx - 38},${LV.beam} L${lx - 30},150 Q${lx},142 ${lx + 30},150 L${lx + 38},${LV.beam} Z`} fill="#9aa4b4" stroke="#465266" strokeWidth={3} strokeLinejoin="round" />
      <rect x={18} y={LV.beam} width={414} height={16} rx={3} fill="#d8ae72" stroke="#7a5426" strokeWidth={2.5} />
      <path d={`M40,${LV.beam + 8} H150 M190,${LV.beam + 8} H300 M330,${LV.beam + 8} H410`} stroke="#a67c43" strokeWidth={1.2} fill="none" />
      <Arrow a={[ex, LV.beam - 4 - LV.force]} b={[ex, LV.beam - 4]} color={RED} w={9} size={24} />
      <Arrow a={[lx, under + 6]} b={[lx, under + 6 + 2 * LV.force]} color={BLUE} w={9} size={24} />
      <line x1={ex} y1={under + 2} x2={ex} y2={310} stroke={AXIS} strokeWidth={1.5} strokeDasharray="4 5" />
      <Arrow a={[lx, 300]} b={[LV.f, 300]} color={VIOLET} both size={12} />
      <Arrow a={[LV.f, 300]} b={[ex, 300]} color={ORANGE} both size={12} />
    </g>
  );
}

// ---------- Bar magnet: field lines traced numerically from two opposite poles, not sketched.
const MG = { cx: 245, cy: 215, a: 46, halfL: 64, halfH: 27 };
const N: Pt = [MG.cx - MG.a, MG.cy], S: Pt = [MG.cx + MG.a, MG.cy];
function fieldLine(alpha: number): Pt[] {
  let p = pol(N[0], N[1], 3, 180 - alpha);
  const out: Pt[] = [p];
  for (let i = 0; i < 4000; i++) {
    const step = (q: Pt): Pt => {
      const d1 = Math.hypot(q[0] - N[0], q[1] - N[1]) ** 3, d2 = Math.hypot(q[0] - S[0], q[1] - S[1]) ** 3;
      const fx = (q[0] - N[0]) / d1 - (q[0] - S[0]) / d2, fy = (q[1] - N[1]) / d1 - (q[1] - S[1]) / d2;
      const m = Math.hypot(fx, fy);
      return [fx / m, fy / m];
    };
    const k = step(p);
    const k2 = step([p[0] + k[0], p[1] + k[1]]);
    p = [p[0] + k2[0] * 2, p[1] + k2[1] * 2];
    out.push(p);
    if (Math.hypot(p[0] - S[0], p[1] - S[1]) < 3) break;
  }
  return out;
}
const MG_LINES = [110, 92, 78, 67, 58].map(fieldLine);
function BarMagnet() {
  const mirror = (l: Pt[]): Pt[] => l.map((q) => [q[0], 2 * MG.cy - q[1]] as Pt);
  const all = MG_LINES.flatMap((l) => [l, mirror(l)]);
  return (
    <g>
      {all.map((l, i) => {
        const m = Math.floor(l.length / 2);
        return (
          <g key={i}>
            <polyline points={l.map((q) => `${q[0].toFixed(1)},${q[1].toFixed(1)}`).join(" ")} fill="none" stroke={TEAL} strokeWidth={2.6} />
            {head(l[m + 4], l[m - 4], 13, TEAL)}
          </g>
        );
      })}
      <Arrow a={[MG.cx - MG.halfL, MG.cy]} b={[16, MG.cy]} color={TEAL} w={2.6} size={13} />
      <Arrow a={[474, MG.cy]} b={[MG.cx + MG.halfL + 1, MG.cy]} color={TEAL} w={2.6} size={13} />
      <rect x={MG.cx - MG.halfL} y={MG.cy - MG.halfH} width={MG.halfL} height={2 * MG.halfH} fill="#e0635a" stroke="#8c2f29" strokeWidth={3} />
      <rect x={MG.cx} y={MG.cy - MG.halfH} width={MG.halfL} height={2 * MG.halfH} fill="#6f93cf" stroke="#37568c" strokeWidth={3} />
      <Txt x={MG.cx - MG.halfL / 2 + 8} y={MG.cy + 10} s="N" size={26} fill="#fff" />
      <Txt x={MG.cx + MG.halfL / 2 - 8} y={MG.cy + 10} s="S" size={26} fill="#fff" />
    </g>
  );
}

// ---------- Electromagnetic spectrum: bands on a true log scale of wavelength (28.75 px per power of ten).
const smX = (log10: number) => 15 + (3 - log10) * 28.75;
const SM_BANDS: [string, number, number, string][] = [
  ["radio", 3, 0, "#e6b8a2"], ["microwave", 0, -3, "#e8cf8f"], ["infrared", -3, Math.log10(7e-7), "#e39a8a"],
  ["visible", Math.log10(7e-7), Math.log10(4e-7), "#fff"], ["ultraviolet", Math.log10(4e-7), -8, "#c7a6e6"],
  ["xray", -8, -11, "#a9c6ea"], ["gamma", -11, -13, "#8fd0b8"],
];
const SM = { top: 128, bot: 205, rtop: 270, rbot: 340, rl: 80, rr: 450 };
function Spectrum() {
  const k = Math.log(10) / 460, phase = (x: number) => ((2 * Math.PI) / (70 * k)) * (Math.exp(k * (x - 15)) - 1);
  const pts: string[] = [];
  for (let x = 15; x <= 475; x += 0.5) pts.push(`${x},${66 - 28 * Math.sin(phase(x))}`);
  const vis0 = smX(Math.log10(7e-7)), vis1 = smX(Math.log10(4e-7));
  const nm = (n: number) => SM.rl + ((700 - n) / 300) * (SM.rr - SM.rl);
  const stops: [number, string][] = [[700, "#c9201f"], [620, "#ef6c1f"], [585, "#f6d32a"], [530, "#3fae49"], [475, "#2a7fd0"], [440, "#3a3fc0"], [400, "#7a2fb5"]];
  return (
    <g>
      <defs>
        <linearGradient id="gc-electromagnetic-spectrum-rainbow">
          {stops.map(([n, c]) => <stop key={n} offset={(700 - n) / 300} stopColor={c} />)}
        </linearGradient>
      </defs>
      <polyline points={pts.join(" ")} fill="none" stroke={BLUE} strokeWidth={2.6} />
      {[3, 0, -3, -6, -9, -12].map((l) => (
        <g key={l}>
          <line x1={smX(l)} y1={SM.top - 7} x2={smX(l)} y2={SM.top} stroke={AXIS} strokeWidth={2} />
          <Txt x={Math.max(smX(l), 28)} y={SM.top - 11} size={13} s={l === 0 ? "1 m" : `10${String(l).replace("-", "⁻").replace("12", "¹²").replace("3", "³").replace("6", "⁶").replace("9", "⁹")} m`} />
        </g>
      ))}
      {SM_BANDS.map(([id, a, b, c]) => <rect key={id} x={smX(a)} y={SM.top} width={smX(b) - smX(a)} height={SM.bot - SM.top} fill={id === "visible" ? "url(#gc-electromagnetic-spectrum-rainbow)" : c} stroke={INK} strokeWidth={id === "visible" ? 1 : 2} />)}
      <path d={`M${vis0},${SM.bot} L${SM.rl},${SM.rtop} M${vis1},${SM.bot} L${SM.rr},${SM.rtop}`} stroke={AXIS} strokeWidth={2} strokeDasharray="6 5" fill="none" />
      <rect x={SM.rl} y={SM.rtop} width={SM.rr - SM.rl} height={SM.rbot - SM.rtop} fill="url(#gc-electromagnetic-spectrum-rainbow)" stroke={INK} strokeWidth={2} />
      {[700, 600, 500, 400].map((n) => (
        <g key={n}>
          <line x1={nm(n)} y1={SM.rbot} x2={nm(n)} y2={SM.rbot + 7} stroke={AXIS} strokeWidth={2} />
          <Txt x={nm(n)} y={SM.rbot + 23} size={13} s={`${n} nm`} />
        </g>
      ))}
      <Arrow a={[15, 398]} b={[475, 398]} color={ORANGE} w={5} size={18} />
    </g>
  );
}

// ---------- States of matter: same particle in all three, with the arrangement the textbook shows.
const ST = { w: 125, top: 95, bot: 325, x: [15, 180, 345], r: 10 };
const stWarm: [Pt, Pt][] = [[[144, 195], [176, 195]], [[309, 195], [341, 195]]];
const stCool: [Pt, Pt][] = [[[176, 240], [144, 240]], [[341, 240], [309, 240]]];
function Particle({ p }: { p: Pt }) {
  return <circle cx={p[0]} cy={p[1]} r={ST.r} fill="#e49a5c" stroke="#7d4a22" strokeWidth={1.8} />;
}
function States() {
  const solid: Pt[] = [];
  for (let r = 0; r < 7; r++) for (let c = 0; c < 5; c++) solid.push([ST.x[0] + 22.5 + c * 20, ST.bot - 12 - r * 20]);
  const j = [1.8, -1.5, 0.6, -1.9, 1.2, -0.7, 1.6, -1.2, 0.3, -1.7, 1.9, -0.4];
  const liquid: Pt[] = [];
  let n = 0;
  for (let r = 0; r < 7; r++) for (let c = 0; c < 5; c++) {
    if ((r === 6 && (c === 1 || c === 4)) || (r === 3 && c === 2) || (r === 5 && c === 0)) continue;
    n++;
    liquid.push([ST.x[1] + 16.5 + c * 23 + (r % 2 ? 2.5 : -2.5) + j[n % 12], ST.bot - 12 - r * 23 + (r ? j[(n * 5) % 12] : 0)]);
  }
  // Liquid particles touch but never overlap: push apart any pair closer than a diameter, a little at a time.
  for (let it = 0; it < 60; it++) {
    for (let a = 0; a < liquid.length; a++) for (let b = a + 1; b < liquid.length; b++) {
      const dx = liquid[b][0] - liquid[a][0], dy = liquid[b][1] - liquid[a][1], d = Math.hypot(dx, dy) || 1;
      if (d < 2.1 * ST.r) { const k = (2.1 * ST.r - d) / 2 / d; liquid[a][0] -= dx * k; liquid[a][1] -= dy * k; liquid[b][0] += dx * k; liquid[b][1] += dy * k; }
    }
    for (const p of liquid) { p[0] = Math.min(Math.max(p[0], ST.x[1] + 13), ST.x[1] + ST.w - 13); p[1] = Math.min(Math.max(p[1], ST.bot - 158), ST.bot - 12); }
  }
  const g = ST.x[2];
  const gas: Pt[] = [[g + 26, 125], [g + 78, 118], [g + 104, 165], [g + 52, 170], [g + 20, 210], [g + 88, 222], [g + 45, 255], [g + 105, 280], [g + 22, 300], [g + 70, 300]];
  const fills = ["#a89f8a", "#6fb4dc", "#9cc4dc"];
  const stroke = ["#6d675a", "#3f7fa8", "#7fa6bf"];
  const heads = (a: Pt, _b: Pt, c: Pt, col: string) => head(c, lerp(a, c, 0.5), 18, col);
  return (
    <g>
      {ST.x.map((x, i) => <rect key={i} x={x} y={ST.top} width={ST.w} height={ST.bot - ST.top} rx={4} fill={i === 1 ? "none" : fills[i]} fillOpacity={0.3} stroke={stroke[i]} strokeWidth={3} />)}
      <rect x={ST.x[1] + 1.5} y={ST.bot - 170} width={ST.w - 3} height={168.5} fill={fills[1]} fillOpacity={0.5} />
      <line x1={ST.x[1] + 1.5} y1={ST.bot - 170} x2={ST.x[1] + ST.w - 1.5} y2={ST.bot - 170} stroke="#3f7fa8" strokeWidth={2.5} />
      {[...solid, ...liquid, ...gas].map((p, i) => <Particle key={i} p={p} />)}
      {stWarm.map(([a, b], i) => <Arrow key={i} a={a} b={b} color={ORANGE} w={6} size={17} />)}
      {stCool.map(([a, b], i) => <Arrow key={i} a={a} b={b} color={BLUE} w={6} size={17} />)}
      <path d="M77,92 Q242,-12 400,84" fill="none" stroke={ORANGE} strokeWidth={6} />
      {heads([77, 92], [242, -12], [407, 93], ORANGE)}
      <path d="M407,328 Q242,432 84,336" fill="none" stroke={BLUE} strokeWidth={6} />
      {heads([407, 328], [242, 432], [77, 327], BLUE)}
    </g>
  );
}

// ---------- Bunsen burner, side view, roaring flame (air hole open).
function Bunsen() {
  const cx = 245;
  return (
    <g>
      <defs>
        <linearGradient id="gc-bunsen-burner-metal"><stop offset="0" stopColor="#9c7f46" /><stop offset="0.45" stopColor="#ecd9a4" /><stop offset="1" stopColor="#a68a50" /></linearGradient>
        <linearGradient id="gc-bunsen-burner-collar"><stop offset="0" stopColor="#6e7f8f" /><stop offset="0.45" stopColor="#c4d2dd" /><stop offset="1" stopColor="#71828f" /></linearGradient>
        <linearGradient id="gc-bunsen-burner-tube" x2="0" y2="1"><stop offset="0" stopColor="#ecd9a4" /><stop offset="1" stopColor="#9c7f46" /></linearGradient>
      </defs>
      <path d={`M${cx - 18},150 C${cx - 52},108 ${cx - 28},55 ${cx},12 C${cx + 28},55 ${cx + 52},108 ${cx + 18},150 Z`} fill="#94b9ef" stroke="#3f6fbf" strokeWidth={2.5} />
      <path d={`M${cx - 15},150 C${cx - 24},125 ${cx - 12},98 ${cx},80 C${cx + 12},98 ${cx + 24},125 ${cx + 15},150 Z`} fill="#dff0ff" stroke="#3f7fd0" strokeWidth={2} />
      <ellipse cx={cx} cy={64} rx={11} ry={13} fill="#c8aaf0" stroke="#7a56b8" strokeWidth={1.5} />
      <path d="M50,322 h168 v24 H50 Z" fill="url(#gc-bunsen-burner-tube)" stroke="#6e5a2f" strokeWidth={2.5} />
      {[58, 74, 90].map((x) => <rect key={x} x={x} y={318} width={7} height={32} rx={2.5} fill="url(#gc-bunsen-burner-tube)" stroke="#6e5a2f" strokeWidth={2} />)}
      <path d={`M${cx - 115},410 Q${cx - 118},384 ${cx - 90},378 Q${cx - 48},368 ${cx - 24},350 H${cx + 24} Q${cx + 48},368 ${cx + 90},378 Q${cx + 118},384 ${cx + 115},410 Z`} fill="#7f8791" stroke="#3b424b" strokeWidth={3} strokeLinejoin="round" />
      <rect x={cx - 21} y={150} width={42} height={204} fill="url(#gc-bunsen-burner-metal)" stroke="#6e5a2f" strokeWidth={3} />
      <rect x={cx - 29} y={250} width={58} height={56} rx={3} fill="url(#gc-bunsen-burner-collar)" stroke="#44525e" strokeWidth={3} />
      <ellipse cx={cx} cy={278} rx={15} ry={14} fill="#6d6253" stroke="#2f2a24" strokeWidth={2.5} />
    </g>
  );
}

// ---------- Simple distillation: thermometer bulb level with the side arm; cold water enters the condenser at its lower end.
const DS = { s: [103, 120] as Pt, deg: 18, jack0: 62, jack1: 280, end: 312, jh: 22, fx: 92, fy: 235, fr: 62 };
const dsU: Pt = [Math.cos(rad(DS.deg)), Math.sin(rad(DS.deg))];
const dsN: Pt = [-dsU[1], dsU[0]]; // perpendicular, pointing down the page
const dsAt = (t: number, n = 0): Pt => [DS.s[0] + dsU[0] * t + dsN[0] * n, DS.s[1] + dsU[1] * t + dsN[1] * n];
function Distillation() {
  const end = dsAt(DS.end);
  const glass = "#e6f2f6", line = "#4f7486";
  const quad = (a: number, b: number) => `${dsAt(a, -DS.jh)} ${dsAt(b, -DS.jh)} ${dsAt(b, DS.jh)} ${dsAt(a, DS.jh)}`;
  const tInner = `M${DS.s} L${end} L412,244 L412,330`;
  const inTop = dsAt(DS.jack1 - 16, DS.jh), inEnd = dsAt(DS.jack1 - 16, DS.jh + 42);
  const outTop = dsAt(DS.jack0 + 16, -DS.jh), outEnd = dsAt(DS.jack0 + 16, -DS.jh - 42);
  return (
    <g>
      <defs><clipPath id="gc-distillation-flask"><circle cx={DS.fx} cy={DS.fy} r={DS.fr} /></clipPath></defs>
      <path d="M28,415 L44,304 M156,415 L140,304" stroke="#6e7680" strokeWidth={6} strokeLinecap="round" fill="none" />
      <rect x={22} y={298} width={140} height={7} rx={2} fill="#8f98a3" stroke="#3b424b" strokeWidth={1.5} />
      <path d="M92,310 C70,335 82,352 86,372 H98 C102,352 114,335 92,310 Z" fill="#7fb0ee" stroke="#3f6fbf" strokeWidth={2} />
      <rect x={85} y={372} width={14} height={34} fill="#c8ad6c" stroke="#6e5a2f" strokeWidth={2} />
      <rect x={64} y={404} width={56} height={11} rx={3} fill="#7f8791" stroke="#3b424b" strokeWidth={2} />
      <path d={tInner} fill="none" stroke={line} strokeWidth={13} strokeLinejoin="round" />
      <polygon points={quad(DS.jack0, DS.jack1)} fill="#a9d6ee" stroke="#3f7fa8" strokeWidth={3} strokeLinejoin="round" />
      <path d={tInner} fill="none" stroke={line} strokeWidth={13} strokeLinejoin="round" strokeDasharray="0" opacity={0.95} />
      <path d={tInner} fill="none" stroke="#f4fafc" strokeWidth={8} strokeLinejoin="round" />
      {[[inTop, inEnd], [outTop, outEnd]].map(([a, b], i) => (
        <g key={i}><line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke="#3f7fa8" strokeWidth={15} /><line x1={a[0]} y1={a[1]} x2={b[0]} y2={b[1]} stroke="#a9d6ee" strokeWidth={10} /></g>
      ))}
      <Arrow a={dsAt(DS.jack1 - 16, DS.jh + 74)} b={dsAt(DS.jack1 - 16, DS.jh + 46)} color={BLUE} w={5} size={15} />
      <Arrow a={dsAt(DS.jack0 + 16, -DS.jh - 46)} b={dsAt(DS.jack0 + 16, -DS.jh - 74)} color={RED} w={5} size={15} />
      <path d={`M81,92 V${DS.fy - 58} A${DS.fr},${DS.fr} 0 1 0 103,${DS.fy - 58} V92 Z`} fill={glass} stroke={line} strokeWidth={3} strokeLinejoin="round" />
      <rect x={32} y={238} width={120} height={70} fill="#d4a3d8" clipPath="url(#gc-distillation-flask)" />
      <path d={`M81,92 V${DS.fy - 58} A${DS.fr},${DS.fr} 0 1 0 103,${DS.fy - 58} V92`} fill="none" stroke={line} strokeWidth={3} strokeLinejoin="round" />
      <line x1={103} y1={120} x2={110} y2={122} stroke="#f4fafc" strokeWidth={8} />
      <rect x={78} y={78} width={28} height={16} rx={2} fill="#8d6e4a" stroke="#4d3a24" strokeWidth={2} />
      <rect x={88.5} y={14} width={7} height={106} rx={3} fill="#f7f7f2" stroke="#55606a" strokeWidth={1.8} />
      <line x1={92} y1={60} x2={92} y2={120} stroke={RED} strokeWidth={2.6} />
      <circle cx={92} cy={122} r={6.5} fill={RED} stroke="#7d2a25" strokeWidth={1.5} />
      <path d="M398,330 V340 L368,404 Q364,414 376,414 H448 Q460,414 456,404 L426,340 V330" fill={glass} stroke={line} strokeWidth={3} strokeLinejoin="round" />
      <path d="M379,380 H445 L456,404 Q460,414 448,414 H376 Q364,414 368,404 Z" fill="#9fd0ec" stroke="#3f7fa8" strokeWidth={1.5} />
      <path d="M412,346 q-5,9 0,13 q5,-4 0,-13 Z" fill="#9fd0ec" stroke="#3f7fa8" strokeWidth={1.5} />
    </g>
  );
}

// ---------- Triangle.
const TR = { A: [165, 52] as Pt, B: [40, 372] as Pt, C: [388, 372] as Pt };
const ang = (from: Pt, to: Pt) => (Math.atan2(from[1] - to[1], to[0] - from[0]) * 180) / Math.PI;
const norm = (d: number) => (d + 360) % 360;
function TriangleParts() {
  const { A, B, C } = TR;
  const aB = norm(ang(A, B)), aC = norm(ang(A, C)), bA = norm(ang(B, A)), cA = norm(ang(C, A));
  return (
    <g>
      <line x1={C[0]} y1={C[1]} x2={476} y2={C[1]} stroke={AXIS} strokeWidth={4} strokeDasharray="10 7" />
      <path d={sector(C[0], C[1], 46, 0, cA)} fill="#f4c3a0" stroke={ORANGE} strokeWidth={2} />
      <polygon points={`${A} ${B} ${C}`} fill="#8fbf6a" fillOpacity={0.32} />
      <path d={sector(B[0], B[1], 52, 0, bA)} fill="#f2dc8a" stroke={GOLD} strokeWidth={2} />
      <path d={sector(C[0], C[1], 46, cA, 180)} fill="#f2dc8a" stroke={GOLD} strokeWidth={2} />
      <path d={sector(A[0], A[1], 52, aB, aC)} fill="#f2dc8a" stroke={GOLD} strokeWidth={2} />
      <line x1={A[0]} y1={A[1]} x2={A[0]} y2={C[1]} stroke={BLUE} strokeWidth={3.5} strokeDasharray="10 6" />
      <path d={`M${A[0]},${C[1] - 18} h18 v18 h-18 Z`} fill="#bcd5ea" stroke={BLUE} strokeWidth={2} />
      <polyline points={`${A} ${B}`} fill="none" stroke="#4e7a3a" strokeWidth={5} strokeLinecap="round" />
      <polyline points={`${A} ${C}`} fill="none" stroke="#4e7a3a" strokeWidth={5} strokeLinecap="round" />
      <line x1={B[0]} y1={B[1]} x2={C[0]} y2={C[1]} stroke={VIOLET} strokeWidth={7} strokeLinecap="round" />
      {[A, B, C].map((p, i) => <circle key={i} cx={p[0]} cy={p[1]} r={6.5} fill="#f6efdc" stroke={INK} strokeWidth={2.5} />)}
      <Txt x={A[0]} y={A[1] - 15} s="A" size={18} />
      <Txt x={B[0] - 8} y={B[1] + 25} s="B" size={18} />
      <Txt x={C[0]} y={C[1] + 26} s="C" size={18} />
      <Txt x={(B[0] + C[0]) / 2 + 10} y={B[1] + 26} s="a" size={18} italic />
      <Txt x={(A[0] + C[0]) / 2 + 16} y={(A[1] + C[1]) / 2 - 6} s="b" size={18} italic />
      <Txt x={(A[0] + B[0]) / 2 - 18} y={(A[1] + B[1]) / 2 - 6} s="c" size={18} italic />
    </g>
  );
}

// ---------- Circle. All points lie on the true circle; the tangent is perpendicular to the radius at its touching point.
const CI = { x: 215, y: 215, r: 182 };
const ciP = (deg: number, r = CI.r) => pol(CI.x, CI.y, r, deg);
function CircleParts() {
  const { x, y, r } = CI;
  const c0 = ciP(205), c1 = ciP(295), t = ciP(-25);
  const dx = Math.sin(rad(-25)), dy = Math.cos(rad(-25)); // along the tangent: perpendicular to the radius at t
  const t0: Pt = [t[0] - dx * 115, t[1] - dy * 115], t1: Pt = [t[0] + dx * 115, t[1] + dy * 115];
  const q0 = ciP(-25, r - 16), corner = (s: number): Pt => [q0[0] + s * dx * 16, q0[1] + s * dy * 16], e = (s: number): Pt => [t[0] + s * dx * 16, t[1] + s * dy * 16];
  return (
    <g>
      <circle cx={x} cy={y} r={r} fill="#8fbf6a" fillOpacity={0.25} />
      <path d={sector(x, y, r, 100, 150)} fill="#f4dfa6" stroke={GOLD} strokeWidth={2.5} />
      <path d={`M${c0} A${r},${r} 0 0 0 ${c1} Z`} fill="#bcd5ea" stroke={BLUE} strokeWidth={0} />
      <circle cx={x} cy={y} r={r} fill="none" stroke="#4e7a3a" strokeWidth={5} />
      <path d={arc(x, y, r, 100, 150)} fill="none" stroke={ORANGE} strokeWidth={9} />
      <line x1={x - r} y1={y} x2={x + r} y2={y} stroke={VIOLET} strokeWidth={5} />
      <line x1={x} y1={y} x2={ciP(35)[0]} y2={ciP(35)[1]} stroke={RED} strokeWidth={5} />
      <line x1={c0[0]} y1={c0[1]} x2={c1[0]} y2={c1[1]} stroke={BLUE} strokeWidth={5} />
      <line x1={x} y1={y} x2={t[0]} y2={t[1]} stroke={AXIS} strokeWidth={2} strokeDasharray="6 5" />
      <path d={`M${q0} L${corner(-1)} L${e(-1)}`} fill="none" stroke={TEAL} strokeWidth={2} />
      <line x1={t0[0]} y1={t0[1]} x2={t1[0]} y2={t1[1]} stroke={TEAL} strokeWidth={5} />
      <circle cx={t[0]} cy={t[1]} r={5} fill="#d5f0ea" stroke={TEAL} strokeWidth={2} />
      <circle cx={x} cy={y} r={6.5} fill="#f6efdc" stroke={INK} strokeWidth={2.5} />
    </g>
  );
}

// ---------- Angle types: each angle at its exact measure.
function Angle({ x, y, a, len = 112, r = 44, fill, stroke, deg, tx, ty }: { x: number; y: number; a: number; len?: number; r?: number; fill: string; stroke: string; deg: string; tx: number; ty: number }) {
  const e = pol(x, y, len, a), s = pol(x, y, len, 0);
  return (
    <g>
      {a < 360 ? <path d={sector(x, y, r, 0, a)} fill={fill} stroke={stroke} strokeWidth={2} /> : <circle cx={x} cy={y} r={r} fill={fill} stroke={stroke} strokeWidth={2} />}
      <line x1={x} y1={y} x2={s[0]} y2={s[1]} stroke={stroke} strokeWidth={5} strokeLinecap="round" />
      {a < 360 && <line x1={x} y1={y} x2={e[0]} y2={e[1]} stroke={stroke} strokeWidth={5} strokeLinecap="round" />}
      <circle cx={x} cy={y} r={4.5} fill="#f6efdc" stroke={INK} strokeWidth={2} />
      <Txt x={tx} y={ty} s={deg} size={18} />
    </g>
  );
}
const AT = { row1: 165, row2: 325 };
function AngleTypes() {
  return (
    <g>
      <Angle x={28} y={AT.row1} a={50} fill="#cfe0b4" stroke={GREEN} deg="50°" tx={82} ty={AT.row1 + 30} />
      <Angle x={170} y={AT.row1} a={90} fill="#bcd5ea" stroke={BLUE} deg="90°" tx={224} ty={AT.row1 + 30} />
      <rect x={170} y={AT.row1 - 18} width={18} height={18} fill="#e3eef8" stroke={BLUE} strokeWidth={2} />
      <Angle x={370} y={AT.row1} a={130} fill="#f4dfa6" stroke={GOLD} deg="130°" tx={410} ty={AT.row1 + 30} />
      <Angle x={95} y={AT.row2} a={180} len={80} fill="#f4c3a0" stroke={ORANGE} deg="180°" tx={95} ty={AT.row2 + 30} />
      <Angle x={270} y={AT.row2 - 5} a={240} len={80} r={40} fill="#d6c4ee" stroke={VIOLET} deg="240°" tx={320} ty={AT.row2 + 62} />
      <Angle x={415} y={AT.row2 - 5} a={360} len={60} r={44} fill="#f2c3c0" stroke={RED} deg="360°" tx={415} ty={AT.row2 + 62} />
    </g>
  );
}

// ---------- Right triangle: sides exactly 3, 4 and 5 units (110 px per unit), so 3 squared + 4 squared = 5 squared.
const RT = { A: [30, 390] as Pt, B: [470, 390] as Pt, C: [470, 60] as Pt, th: (Math.atan2(3, 4) * 180) / Math.PI };
function RightTriangle() {
  const { A, B, C, th } = RT;
  const t = pol(A[0], A[1], 58, th / 2);
  const dark = "#2f2a24";
  return (
    <g>
      <polygon points={`${A} ${B} ${C}`} fill="#8fbf6a" fillOpacity={0.25} />
      <path d={sector(A[0], A[1], 84, 0, th)} fill="#f2dc8a" stroke={GOLD} strokeWidth={2} />
      <path d={sector(C[0], C[1], 58, 180 + th, 270)} fill="#d6c4ee" stroke={VIOLET} strokeWidth={2} />
      <rect x={B[0] - 26} y={B[1] - 26} width={26} height={26} fill="#f6efdc" stroke={INK} strokeWidth={2} />
      <line x1={A[0]} y1={A[1]} x2={C[0]} y2={C[1]} stroke={RED} strokeWidth={9} strokeLinecap="round" />
      <line x1={B[0]} y1={B[1]} x2={C[0]} y2={C[1]} stroke={BLUE} strokeWidth={9} strokeLinecap="round" />
      <line x1={A[0]} y1={A[1]} x2={B[0]} y2={B[1]} stroke={GREEN} strokeWidth={9} strokeLinecap="round" />
      <Txt x={t[0]} y={t[1] + 7} s="θ" size={21} fill={dark} />
      {/* No side lengths: shown beside a word problem, a 3-4-5 read as its numbers (2026-11-05). */}
    </g>
  );
}

// ---------- Unit circle: radius 1 = 165 px. P = (cos 40, sin 40) and the tangent length tan 40 are computed.
const UC = { x: 205, y: 215, r: 165, th: 40 };
const ucP = pol(UC.x, UC.y, UC.r, UC.th);
const ucT: Pt = [UC.x + UC.r, UC.y - UC.r * Math.tan(rad(UC.th))];
function UnitCircle() {
  const { x, y, r, th } = UC;
  const ticks: [number, number, string, number, number][] = [[r, 0, "1", 10, 23], [-r, 0, "−1", -16, 23], [0, -r, "1", 14, -3], [0, r, "−1", 18, 16]];
  const t = pol(x, y, 58, th / 2);
  return (
    <g>
      <circle cx={x} cy={y} r={r} fill="#8fbf6a" fillOpacity={0.25} stroke="#4e7a3a" strokeWidth={5} />
      <path d={sector(x, y, 40, 0, th)} fill="#f2dc8a" stroke={GOLD} strokeWidth={2} />
      <Arrow a={[14, y]} b={[472, y]} color={AXIS} w={3} size={14} />
      <Arrow a={[x, 416]} b={[x, 14]} color={AXIS} w={3} size={14} />
      {ticks.map(([dx, dy, s, ox, oy], i) => (
        <g key={i}>
          <line x1={x + dx - (dy ? 6 : 0)} y1={y + dy - (dx ? 6 : 0)} x2={x + dx + (dy ? 6 : 0)} y2={y + dy + (dx ? 6 : 0)} stroke={AXIS} strokeWidth={3} />
          <Txt x={x + dx + ox} y={y + dy + oy} s={s} size={15} />
        </g>
      ))}
      <Txt x={464} y={y - 12} s="x" size={17} italic />
      <Txt x={x - 16} y={26} s="y" size={17} italic />
      <line x1={ucP[0]} y1={ucP[1]} x2={ucT[0]} y2={ucT[1]} stroke={AXIS} strokeWidth={2.5} strokeDasharray="7 5" />
      <line x1={ucT[0]} y1={ucT[1]} x2={x + r} y2={y} stroke={ORANGE} strokeWidth={7} />
      <rect x={ucP[0] - 13} y={y - 13} width={13} height={13} fill="#f6efdc" stroke={INK} strokeWidth={1.5} />
      <line x1={x} y1={y} x2={ucP[0]} y2={y} stroke={GREEN} strokeWidth={7} />
      <line x1={ucP[0]} y1={ucP[1]} x2={ucP[0]} y2={y} stroke={RED} strokeWidth={7} />
      <line x1={x} y1={y} x2={ucP[0]} y2={ucP[1]} stroke={VIOLET} strokeWidth={5} />
      <circle cx={ucP[0]} cy={ucP[1]} r={7} fill="#f6efdc" stroke={INK} strokeWidth={2.5} />
      <circle cx={x} cy={y} r={5.5} fill="#f6efdc" stroke={INK} strokeWidth={2} />
      <Txt x={t[0]} y={t[1] + 6} s="θ" size={17} />
      <Txt x={ucP[0] - 22} y={ucP[1] + 8} s="P" size={18} italic />
    </g>
  );
}

// ---------- Parallel lines cut by a transversal at exactly 65 degrees: four angles of 65, four of 115.
const PL = { y1: 120, y2: 310, deg: 65, r: 62 };
const plP: Pt = [278, PL.y1];
const plQ: Pt = [plP[0] - (PL.y2 - PL.y1) / Math.tan(rad(PL.deg)), PL.y2];
// Angle n (1 to 8) at the top or bottom crossing: [start, end] in math degrees.
const plSpan = (i: number): [number, number] => { const d = PL.deg; return ([[d, 180], [0, d], [180 + d, 360], [180, 180 + d]] as [number, number][])[i]; };
const plMid = (n: number, r: number): Pt => {
  const i = (n - 1) % 4, c = n <= 4 ? plP : plQ, [a, b] = plSpan(i);
  return pol(c[0], c[1], r, (a + b) / 2);
};
function ParallelLines() {
  const cross = (y: number) => plP[0] + (PL.y1 - y) / Math.tan(rad(PL.deg));
  const nums = [1, 2, 3, 4, 5, 6, 7, 8];
  return (
    <g>
      {nums.map((n) => {
        const i = (n - 1) % 4, c = n <= 4 ? plP : plQ, [a, b] = plSpan(i);
        const acute = i === 1 || i === 3;
        return <path key={n} d={sector(c[0], c[1], PL.r, a, b)} fill={acute ? "#bcd5ea" : "#f4dfa6"} stroke={acute ? BLUE : GOLD} strokeWidth={2} />;
      })}
      {[PL.y1, PL.y2].map((y) => (
        <g key={y}>
          <line x1={14} y1={y} x2={476} y2={y} stroke={GREEN} strokeWidth={6} />
          <path d={`M410,${y - 10} L423,${y} L410,${y + 10}`} fill="none" stroke={GREEN} strokeWidth={4} />
          <path d={`M60,${y - 10} L73,${y} L60,${y + 10}`} fill="none" stroke={GREEN} strokeWidth={4} />
        </g>
      ))}
      <line x1={cross(16)} y1={16} x2={cross(414)} y2={414} stroke={RED} strokeWidth={6} />
      {nums.map((n) => { const p = plMid(n, 36); return <Txt key={n} x={p[0]} y={p[1] + 6} s={String(n)} size={17} fill="#2f2a24" />; })}
    </g>
  );
}

// ---------- Cube, cabinet projection: depth drawn at half scale at 30 degrees, the school convention.
const CB = { x: 40, y: 110, a: 290, dx: 145 * Math.cos(rad(30)), dy: 145 * Math.sin(rad(30)) };
const cbF = (i: number, j: number): Pt => [CB.x + i * CB.a, CB.y + j * CB.a];
const cbB = (i: number, j: number): Pt => [CB.x + i * CB.a + CB.dx, CB.y + j * CB.a - CB.dy];
function Cube() {
  const ftl = cbF(0, 0), ftr = cbF(1, 0), fbl = cbF(0, 1), fbr = cbF(1, 1), btl = cbB(0, 0), btr = cbB(1, 0), bbl = cbB(0, 1), bbr = cbB(1, 1);
  const hidden = "#6a4fa0";
  const vis = [ftl, ftr, fbl, fbr, btl, btr, bbr];
  return (
    <g>
      <polygon points={`${ftl} ${btl} ${btr} ${ftr}`} fill="#8db6dc" stroke={INK} strokeWidth={3.5} strokeLinejoin="round" />
      <polygon points={`${ftr} ${btr} ${bbr} ${fbr}`} fill="#e3c069" stroke={INK} strokeWidth={3.5} strokeLinejoin="round" />
      <polygon points={`${ftl} ${ftr} ${fbr} ${fbl}`} fill="#9cbf7a" stroke={INK} strokeWidth={3.5} strokeLinejoin="round" />
      {[fbl, btl, bbr].map((p, i) => <line key={i} x1={bbl[0]} y1={bbl[1]} x2={p[0]} y2={p[1]} stroke={hidden} strokeWidth={3} strokeDasharray="11 7" />)}
      <line x1={fbl[0]} y1={fbl[1]} x2={btr[0]} y2={btr[1]} stroke={RED} strokeWidth={3} strokeDasharray="3 5" />
      <line x1={ftr[0]} y1={ftr[1]} x2={bbr[0]} y2={bbr[1]} stroke={BLUE} strokeWidth={3} />
      {vis.map((p, i) => <circle key={i} cx={p[0]} cy={p[1]} r={6} fill="#f6efdc" stroke={INK} strokeWidth={2.5} />)}
      <circle cx={bbl[0]} cy={bbl[1]} r={6} fill="#efe6fb" stroke={hidden} strokeWidth={2.5} />
      <Arrow a={[CB.x - 18, CB.y]} b={[CB.x - 18, CB.y + CB.a]} color={TEAL} both size={12} />
      <Arrow a={[CB.x, CB.y + CB.a + 15]} b={[CB.x + CB.a, CB.y + CB.a + 15]} color={ORANGE} both size={12} />
      <Arrow a={[fbr[0] + 10, fbr[1] + 13]} b={[bbr[0] + 10, bbr[1] + 13]} color={VIOLET} both size={12} />
    </g>
  );
}

const mid = (a: Pt, b: Pt) => round(lerp(a, b, 0.5));

export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Record<string, [number, number]> }> = {
  wave: {
    draw: Wave,
    anchors: {
      crest: [248, 130], trough: [160, 322], wavelength: [160, 58], amplitude: [424, 165],
      "rest-position": [292, 225], "travel-direction": [240, 400], vibration: [116, 185],
    },
  },
  "convex-lens": {
    draw: ConvexLens,
    anchors: {
      lens: [LN.x, 110], "principal-axis": [466, LN.y], "optical-centre": [LN.x, LN.y], focus: [LN.x + LN.f, LN.y], "double-focus": [LN.x + 2 * LN.f, LN.y],
      object: [lnObj[0], 165], image: [round(lnImg)[0], 265], "parallel-ray": [160, lnObj[1]], "central-ray": round(lerp([LN.x, LN.y], lnImg, 0.5)),
      "focal-ray": [300, round(lnImg)[1]], "focal-length": [LN.x + LN.f / 2, LN.y + 188],
    },
  },
  "concave-mirror": {
    draw: ConcaveMirror,
    anchors: {
      mirror: [Math.round(mrX(-120, MR.R + 7)), MR.y - 120], "principal-axis": [62, MR.y], pole: [MR.p, MR.y], centre: [mrC, MR.y], focus: [mrF, MR.y],
      object: [mrObj[0], 180], image: [Math.round(mrImg[0]), 245], "parallel-ray": [220, mrObj[1]], "focal-ray": [400, Math.round(mrImg[1])],
      "pole-ray": round(lerp(mrObj, [MR.p, MR.y], 0.75)), "focal-length": [Math.round((mrF + MR.p) / 2), MR.y + 188],
    },
  },
  lever: {
    draw: Lever,
    anchors: {
      load: [56, 190], effort: [398, 180], fulcrum: [170, 345], beam: [300, 236], "load-force": [56, 345],
      "load-arm": [113, 300], "effort-arm": [290, 300],
    },
  },
  "bar-magnet-field": {
    draw: BarMagnet,
    anchors: {
      "north-pole": [MG.cx - 52, MG.cy], "south-pole": [MG.cx + 52, MG.cy],
      "field-line": round(MG_LINES[2][Math.floor(MG_LINES[2].length / 4)]),
      direction: round(MG_LINES[3][Math.floor(MG_LINES[3].length / 2)]),
      "strong-field": [MG.cx + 78, MG.cy + 18], "weak-field": [430, 50],
    },
  },
  "electromagnetic-spectrum": {
    draw: Spectrum,
    anchors: {
      wave: [60, 40], radio: [58, 170], microwave: [144, 170], infrared: [232, 170], visible: [265, 305], ultraviolet: [305, 170],
      xray: [370, 170], gamma: [446, 170], energy: [240, 398],
    },
  },
  "states-of-matter": {
    draw: States,
    anchors: {
      solid: [77, 262], liquid: [242, 262], gas: [397, 170], melting: [158, 195], freezing: [162, 240], evaporation: [323, 195],
      condensation: [327, 240], sublimation: [242, 40], deposition: [242, 380],
    },
  },
  "bunsen-burner": {
    draw: Bunsen,
    anchors: {
      "outer-flame": [228, 100], "hot-zone": [245, 64], "inner-cone": [245, 120], barrel: [245, 205], collar: [226, 278],
      "air-hole": [245, 278], "gas-inlet": [150, 334], base: [245, 392],
    },
  },
  distillation: {
    draw: Distillation,
    anchors: {
      thermometer: [92, 40], stopper: [83, 86], flask: [92, 205], mixture: [92, 270], heat: [92, 340], tripod: [37, 365],
      condenser: round(dsAt(120, 14)), "inner-tube": round(dsAt(180)), "water-in": round(dsAt(DS.jack1 - 16, DS.jh + 60)), "water-out": round(dsAt(DS.jack0 + 16, -DS.jh - 60)),
      receiver: [393, 372], distillate: [412, 398],
    },
  },
  "triangle-parts": {
    draw: TriangleParts,
    anchors: {
      vertex: TR.A, side: mid(TR.A, TR.C), base: [300, TR.B[1]], height: [TR.A[0], 210],
      "interior-angle": [68, 355], "exterior-angle": [410, 348],
    },
  },
  "circle-parts": {
    draw: CircleParts,
    anchors: {
      centre: [CI.x, CI.y], radius: round(ciP(35, 112)), diameter: [120, CI.y], chord: mid(ciP(205), ciP(295)), arc: round(ciP(125)), sector: round(ciP(125, 120)),
      segment: round(ciP(250, 160)), tangent: round([ciP(-25)[0] + Math.sin(rad(25)) * 62, ciP(-25)[1] - Math.cos(rad(25)) * 62]), circumference: round(ciP(68)),
    },
  },
  "angle-types": {
    draw: AngleTypes,
    anchors: {
      acute: round(pol(28, AT.row1, 28, 25)), right: [205, 130], obtuse: round(pol(370, AT.row1, 28, 65)),
      straight: round(pol(95, AT.row2, 26, 90)), reflex: round(pol(270, AT.row2 - 5, 26, 120)), full: round(pol(415, AT.row2 - 5, 28, 90)),
    },
  },
  "right-triangle": {
    draw: RightTriangle,
    anchors: {
      hypotenuse: mid(RT.A, RT.C), opposite: mid(RT.B, RT.C), adjacent: mid(RT.A, RT.B), angle: round(pol(RT.A[0], RT.A[1], 34, RT.th / 2)),
      "right-angle": [RT.B[0] - 13, RT.B[1] - 13], "other-angle": round(pol(RT.C[0], RT.C[1], 38, 180 + RT.th + (90 - RT.th) / 2)),
    },
  },
  "unit-circle": {
    draw: UnitCircle,
    anchors: {
      circle: round(pol(UC.x, UC.y, UC.r, 135)), radius: round(lerp([UC.x, UC.y], ucP, 0.62)), angle: round(pol(UC.x, UC.y, 26, 20)), point: round(ucP),
      sine: [Math.round(ucP[0]), Math.round((ucP[1] + UC.y) / 2)], cosine: [Math.round((UC.x + ucP[0]) / 2) - 10, UC.y], tangent: [UC.x + UC.r, Math.round((ucT[1] + UC.y) / 2)],
      origin: [UC.x, UC.y], "x-axis": [440, UC.y], "y-axis": [UC.x, 28],
    },
  },
  "parallel-lines-angles": {
    draw: ParallelLines,
    anchors: {
      "parallel-lines": [130, PL.y1], transversal: round([plP[0] + 28, PL.y1 - 60]), opposite: round(plMid(1, 52)), "co-interior": round(plMid(4, 52)),
      "alternate-interior": round(plMid(5, 52)), corresponding: round(plMid(6, 52)), "alternate-exterior": round(plMid(7, 52)),
    },
  },
  "cube-3d-parts": {
    draw: Cube,
    anchors: {
      face: [100, 170], edge: [CB.x + CB.a, 330], vertex: cbF(1, 0), "hidden-edge": [255, Math.round(cbB(0, 1)[1])], "hidden-vertex": round(cbB(0, 1)),
      "face-diagonal": mid(cbF(1, 0), cbB(1, 1)), "space-diagonal": round(lerp(cbF(0, 1), cbB(1, 0), 0.34)),
      height: [CB.x - 18, 250], width: [190, CB.y + CB.a + 15], depth: round(lerp([cbF(1, 1)[0] + 10, cbF(1, 1)[1] + 13], [cbB(1, 1)[0] + 10, cbB(1, 1)[1] + 13], 0.5)),
    },
  },
};
