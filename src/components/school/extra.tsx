// School diagrams, group "extra". Plain SVG, labels come from extra.json.
// Light paths are computed with Snell's law and the thin lens equation, never eyeballed.
type Pt = [number, number];
type Anchors = Record<string, [number, number]>;
const INK = "#4a4238";
const AXIS = "#8c8878";
const ORANGE = "#d9622b";
const VIOLET = "#8a5fd0";
const GOLD = "#b98a1f";

const rad = (d: number) => (d * Math.PI) / 180;
const lerp = (a: Pt, b: Pt, t: number): Pt => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
const round = (p: Pt): Pt => [Math.round(p[0]), Math.round(p[1])];
const add = (p: Pt, d: Pt, s: number): Pt => [p[0] + d[0] * s, p[1] + d[1] * s];
const dot = (a: Pt, b: Pt) => a[0] * b[0] + a[1] * b[1];

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size, w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
const midHead = (a: Pt, b: Pt, color: string, t = 0.5) => head(lerp(a, b, t + 0.02), a, 11, color);
function Txt({ x, y, s }: { x: number; y: number; s: string }) {
  return <text x={x} y={y} fontSize={15} fill="currentColor" textAnchor="middle" fontWeight={600}>{s}</text>;
}
// A tube: a dark outline stroke under a lighter fill stroke.
function Tube({ d, w, f, o = INK }: { d: string; w: number; f: string; o?: string }) {
  return (
    <g fill="none" strokeLinecap="round" strokeLinejoin="round">
      <path d={d} stroke={o} strokeWidth={w + 2.5} />
      <path d={d} stroke={f} strokeWidth={w} />
    </g>
  );
}

// ---------- Prism: 60 degree glass prism, Snell's law at both faces for each colour.
// The spread is exaggerated (n from 1.46 to 1.66) as in every textbook, so the colours can be seen.
const PR = { A: [205, 40] as Pt, BL: [38, 330] as Pt, BR: [372, 330] as Pt, inc: 48, end: 476 };
const PR_COLS = ["#d8312c", "#ee7a22", "#f2d02c", "#45ad4c", "#2f86d6", "#4148b8", "#8a3fc0"];
const prN = (i: number) => 1.46 + (0.2 * i) / PR_COLS.length;
// Snell's law in vector form: d = travel direction, n = unit normal facing the incoming side, eta = n1 / n2.
function refract(d: Pt, n: Pt, eta: number): Pt {
  const c = -dot(n, d), s = eta * c - Math.sqrt(1 - eta * eta * (1 - c * c));
  return [eta * d[0] + s * n[0], eta * d[1] + s * n[1]];
}
// Where the line p + t d meets the line through a and b.
function meet(p: Pt, d: Pt, a: Pt, b: Pt): Pt {
  const e: Pt = [b[0] - a[0], b[1] - a[1]];
  return add(p, d, ((a[0] - p[0]) * e[1] - (a[1] - p[1]) * e[0]) / (d[0] * e[1] - d[1] * e[0]));
}
const prNL: Pt = [-Math.cos(rad(30)), -Math.sin(rad(30))]; // outward normal of the left face
const prNR: Pt = [-Math.cos(rad(30)), Math.sin(rad(30))]; // inward normal of the right face
const prD: Pt = [Math.cos(rad(-30 + PR.inc)), -Math.sin(rad(-30 + PR.inc))]; // white ray, angle of incidence inc
const prP = lerp(PR.A, PR.BL, 0.5);
const prStart = add(prP, prD, (14 - prP[0]) / prD[0]);
const prRay = (n: number) => {
  const t = refract(prD, prNL, 1 / n), q = meet(prP, t, PR.A, PR.BR), e = refract(t, prNR, n);
  return { q, e, end: add(q, e, (PR.end - q[0]) / e[0]) };
};
const prB = PR_COLS.map((_, i) => prRay(prN(i))).concat([prRay(prN(PR_COLS.length))]);
const prMid = (i: number) => prRay((prN(i) + prN(i + 1)) / 2);
const prV = prMid(6);
const prC = meet(prP, prD, prV.q, prV.e); // where the undeviated line and the violet ray cross
const prR = PR.end - 70 - prC[0];
const prAng = (d: Pt) => Math.atan2(-d[1], d[0]);
const prArc = (k: number): Pt => { const a = prAng(prD) + (prAng(prV.e) - prAng(prD)) * k; return [prC[0] + prR * Math.cos(a), prC[1] - prR * Math.sin(a)]; };
function Prism() {
  const g = prMid(3);
  const a0 = prArc(0), a1 = prArc(1);
  return (
    <g>
      <polygon points={`${PR.A} ${PR.BL} ${PR.BR}`} fill="#d3eaf3" stroke="#3f7fa8" strokeWidth={3.5} strokeLinejoin="round" />
      <line x1={prP[0]} y1={prP[1]} x2={add(prP, prD, (PR.end - prP[0]) / prD[0])[0]} y2={add(prP, prD, (PR.end - prP[0]) / prD[0])[1]} stroke={AXIS} strokeWidth={2} strokeDasharray="7 6" />
      <line x1={prC[0]} y1={prC[1]} x2={prV.q[0]} y2={prV.q[1]} stroke={AXIS} strokeWidth={2} strokeDasharray="7 6" />
      {[[prP, prNL], [g.q, [-prNR[0], -prNR[1]] as Pt]].map(([p, n], i) => (
        <line key={i} x1={add(p as Pt, n as Pt, 62)[0]} y1={add(p as Pt, n as Pt, 62)[1]} x2={add(p as Pt, n as Pt, -62)[0]} y2={add(p as Pt, n as Pt, -62)[1]} stroke={INK} strokeWidth={2} strokeDasharray="5 5" />
      ))}
      <path d={`M${prStart} L${prP}`} stroke={INK} strokeWidth={8} strokeLinecap="round" />
      <path d={`M${prStart} L${prP}`} stroke="#fffdf6" strokeWidth={5} strokeLinecap="round" />
      <g stroke={INK} strokeWidth={1.5} strokeLinejoin="round">{head(lerp(prStart, prP, 0.62), prStart, 17, "#fffdf6")}</g>
      {PR_COLS.map((c, i) => <polygon key={"in" + i} points={`${prP} ${prB[i].q} ${prB[i + 1].q}`} fill={c} opacity={0.75} />)}
      {PR_COLS.map((c, i) => <polygon key={"out" + i} points={`${prB[i].q} ${prB[i].end} ${prB[i + 1].end} ${prB[i + 1].q}`} fill={c} />)}
      <polygon points={`${prB[0].q} ${prB[0].end} ${prB[7].end} ${prB[7].q}`} fill="none" stroke={INK} strokeWidth={1.5} strokeLinejoin="round" />
      <polygon points={`${prP} ${prB[0].q} ${prB[7].q}`} fill="none" stroke={INK} strokeWidth={1} strokeLinejoin="round" />
      <path d={`M${a0} A${prR},${prR} 0 0 1 ${a1}`} fill="none" stroke={GOLD} strokeWidth={3} />
      {head(a1, prArc(0.85), 11, GOLD)}
    </g>
  );
}

// ---------- Concave lens: virtual image at v = u f / (u + f) on the object's side, height h v / u.
const CL = { x: 245, y: 215, f: 140, u: 210, h: 100, half: 150 };
const clV = (CL.u * CL.f) / (CL.u + CL.f);
const clObj: Pt = [CL.x - CL.u, CL.y - CL.h];
const clImg: Pt = [CL.x - clV, CL.y - (CL.h * clV) / CL.u];
const clF: Pt = [CL.x - CL.f, CL.y];
const clHit: Pt = [CL.x, clObj[1]];
const clOut = add(clHit, [clHit[0] - clF[0], clHit[1] - clF[1]], (clHit[1] - 20) / (clF[1] - clHit[1]));
const clEnd: Pt = [476, CL.y + ((476 - CL.x) * CL.h) / CL.u];
function Arrowup({ x, tip, fill, stroke, dash }: { x: number; tip: number; fill: string; stroke: string; dash?: string }) {
  const n = tip + 22;
  return <polygon points={`${x - 5},${CL.y} ${x - 5},${n} ${x - 14},${n} ${x},${tip} ${x + 14},${n} ${x + 5},${n} ${x + 5},${CL.y}`} fill={fill} stroke={stroke} strokeWidth={2} strokeDasharray={dash} />;
}
function ConcaveLens() {
  const e = 24, sag = 18, R = (CL.half * CL.half + sag * sag) / (2 * sag);
  const T = CL.y - CL.half, B = CL.y + CL.half;
  return (
    <g>
      <path d={`M${CL.x - e},${T} L${CL.x + e},${T} A${R},${R} 0 0 0 ${CL.x + e},${B} L${CL.x - e},${B} A${R},${R} 0 0 0 ${CL.x - e},${T} Z`} fill="#c9e4f2" stroke="#3f7fa8" strokeWidth={3} strokeLinejoin="round" />
      <line x1={14} y1={CL.y} x2={476} y2={CL.y} stroke={AXIS} strokeWidth={3} />
      <line x1={clHit[0]} y1={clHit[1]} x2={clF[0]} y2={clF[1]} stroke={ORANGE} strokeWidth={2.5} strokeDasharray="8 6" />
      <polyline points={`${clObj} ${clHit} ${round(clOut)}`} fill="none" stroke={ORANGE} strokeWidth={3} />
      {midHead(clObj, clHit, ORANGE, 0.45)}{midHead(clHit, clOut, ORANGE, 0.55)}
      <polyline points={`${clObj} ${round(clEnd)}`} fill="none" stroke={VIOLET} strokeWidth={3} />
      {midHead(clObj, [CL.x, CL.y], VIOLET, 0.75)}{midHead([CL.x, CL.y], clEnd, VIOLET, 0.55)}
      <Arrowup x={clObj[0]} tip={clObj[1]} fill="#9fcf8f" stroke="#3f7a35" />
      <Arrowup x={clImg[0]} tip={clImg[1]} fill="#f3c6c0" stroke="#a33f39" dash="5 3" />
      {[-1, 1].map((k) => (
        <g key={k}>
          <circle cx={CL.x + k * CL.f} cy={CL.y} r={5} fill="#f2c23e" stroke={INK} strokeWidth={1.5} />
          <Txt x={CL.x + k * CL.f + (k < 0 ? -12 : 12)} y={CL.y + 23} s="F" />
        </g>
      ))}
      <circle cx={CL.x} cy={CL.y} r={5} fill="#fff" stroke={INK} strokeWidth={2} />
      <line x1={clF[0]} y1={CL.y + 8} x2={clF[0]} y2={CL.y + 186} stroke={AXIS} strokeWidth={1.5} strokeDasharray="4 5" />
      <line x1={CL.x} y1={B + 4} x2={CL.x} y2={CL.y + 186} stroke={AXIS} strokeWidth={1.5} strokeDasharray="4 5" />
      <line x1={clF[0] + 9} y1={CL.y + 180} x2={CL.x - 9} y2={CL.y + 180} stroke={GOLD} strokeWidth={3.5} />
      {head([clF[0], CL.y + 180], [CL.x, CL.y + 180], 11, GOLD)}{head([CL.x, CL.y + 180], [clF[0], CL.y + 180], 11, GOLD)}
    </g>
  );
}

// ---------- Nervous system, seen from behind: brain and spinal cord (central), nerves (peripheral).
// The cord ends at the waist (first lumbar vertebra); the nerve roots carry on below it.
const SKIN = "#f2dcc6", CNS = "#ec9a9a", CNS_O = "#9c3d3d", PNS = "#f2c53d", PNS_O = "#8a6a10";
const NS_SIDE = {
  arm: ["M192,110 L160,175", "M160,175 L128,232"], armW: [26, 21],
  leg: ["M223,222 L208,318", "M208,318 L198,396"], legW: [40, 28],
  armNerve: "M243,94 Q210,96 190,112 L161,175 M161,175 L131,232 M161,175 L125,228 M126,236 L114,268 M126,236 L110,267 M126,236 L106,263",
  ribs: [0, 1, 2, 3, 4, 5, 6].map((i) => `M243,${112 + i * 11} Q220,${109 + i * 11} 200,${124 + i * 12}`),
  cauda: "M244,186 L237,231 M245,186 L241,233",
  sciatic: "M238,232 Q226,232 221,244 L209,318",
  legNerves: "M209,318 L199,402 M209,318 Q197,332 192,388",
};
const mirror = (el: JSX.Element) => <g>{el}<g transform="matrix(-1 0 0 1 490 0)">{el}</g></g>;
function NsBody({ pass }: { pass: 0 | 1 }) {
  const s = pass ? "none" : INK, sw = pass ? 0 : 4, add2 = pass ? 0 : 4;
  return (
    <g fill={SKIN} stroke={s} strokeWidth={sw}>
      <ellipse cx={245} cy={46} rx={32} ry={35} />
      <path d="M182,98 Q245,86 308,98 L300,150 Q290,180 294,200 Q302,222 296,234 L194,234 Q188,222 196,200 Q200,180 190,150 Z" />
      <path d="M245,76 L245,98" stroke={pass ? SKIN : INK} strokeWidth={26 + add2} />
      {mirror(
        <g>
          {NS_SIDE.arm.map((d, i) => <path key={d} d={d} fill="none" stroke={pass ? SKIN : INK} strokeWidth={NS_SIDE.armW[i] + add2} strokeLinecap="round" />)}
          {NS_SIDE.leg.map((d, i) => <path key={d} d={d} fill="none" stroke={pass ? SKIN : INK} strokeWidth={NS_SIDE.legW[i] + add2} strokeLinecap="round" />)}
          <ellipse cx={118} cy={252} rx={11} ry={20} transform="rotate(29 118 252)" />
          <ellipse cx={196} cy={407} rx={16} ry={9} />
        </g>,
      )}
    </g>
  );
}
function NervousSystem() {
  return (
    <g>
      <NsBody pass={0} />
      <NsBody pass={1} />
      {mirror(
        <g>
          {NS_SIDE.ribs.map((d) => <Tube key={d} d={d} w={3} f={PNS} o={PNS_O} />)}
          <Tube d={NS_SIDE.armNerve} w={3.5} f={PNS} o={PNS_O} />
          <Tube d={NS_SIDE.legNerves} w={3.5} f={PNS} o={PNS_O} />
          <Tube d={NS_SIDE.sciatic} w={6.5} f={PNS} o={PNS_O} />
          <Tube d={NS_SIDE.cauda} w={2} f={PNS} o={PNS_O} />
        </g>,
      )}
      <Tube d="M245,74 L245,188" w={8} f={CNS} o={CNS_O} />
      <ellipse cx={245} cy={68} rx={19} ry={10} fill="#d98aa0" stroke={CNS_O} strokeWidth={2.5} />
      {mirror(<path d="M240,66 Q251,67 259,72 M240,72 Q249,73 256,77" fill="none" stroke={CNS_O} strokeWidth={1.2} />)}
      <line x1={245} y1={59} x2={245} y2={77} stroke={CNS_O} strokeWidth={1.5} />
      <ellipse cx={245} cy={39} rx={28} ry={25} fill={CNS} stroke={CNS_O} strokeWidth={2.5} />
      <line x1={245} y1={15} x2={245} y2={64} stroke={CNS_O} strokeWidth={2} />
      {mirror(
        <path d="M226,20 q6,5 1,10 q-6,5 1,11 M237,18 q-6,7 1,12 q6,6 -1,12 M222,46 q7,-2 9,5 M232,57 q4,-5 10,-2 M219,34 q4,2 2,7" fill="none" stroke={CNS_O} strokeWidth={1.5} strokeLinecap="round" />,
      )}
    </g>
  );
}

export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Anchors }> = {
  "prism-dispersion": {
    draw: Prism,
    anchors: {
      prism: [205, 285], "white-light": round(lerp(prStart, prP, 0.35)), normal: round(add(prP, prNL, 45)), "refracted-ray": round(lerp(prP, prMid(3).q, 0.5)),
      spectrum: round(lerp(prMid(3).q, prMid(3).end, 0.8)), red: round(lerp(prMid(0).q, prMid(0).end, 0.9)), violet: round(lerp(prV.q, prV.end, 0.9)),
      deviation: round(prArc(0.4)),
    },
  },
  "concave-lens": {
    draw: ConcaveLens,
    anchors: {
      lens: [CL.x, 320], "principal-axis": [466, CL.y], "optical-centre": [CL.x, CL.y], focus: clF, object: [clObj[0], 175], image: [Math.round(clImg[0]), 200],
      "parallel-ray": [140, clObj[1]], "central-ray": round(lerp([CL.x, CL.y], clEnd, 0.5)), "virtual-ray": round(lerp(clHit, clF, 0.25)), "focal-length": [Math.round((clF[0] + CL.x) / 2), CL.y + 180],
    },
  },
  "nervous-system": {
    draw: NervousSystem,
    anchors: {
      brain: [234, 35], cerebellum: [256, 71], cns: [245, 100], "spinal-cord": [245, 165], intercostal: [269, 136],
      "arm-nerves": [317, 150], sciatic: [274, 270], pns: [287, 365],
    },
  },
};
