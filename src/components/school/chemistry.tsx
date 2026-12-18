// Chemistry set-ups and scales: electrolysis, a titration, fractional distillation of crude oil,
// the pH scale. Symbols (+, −, numbers) are the same in every language; words are labels.
type Pt = [number, number];
const INK = "#4a4238";
const GLASS = { fill: "#eef6fb", line: "#7d93a8" };
const RED = "#cf4a43";
const BLUE = "#3b83c4";
const GREY = "#7d8590";

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
function Arrow({ a, b, color, w = 2.5, size = 11 }: { a: Pt; b: Pt; color: string; w?: number; size?: number }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const e: Pt = [b[0] - ((b[0] - a[0]) / l) * size * 0.8, b[1] - ((b[1] - a[1]) / l) * size * 0.8];
  return (
    <g>
      <line x1={a[0]} y1={a[1]} x2={e[0]} y2={e[1]} stroke={color} strokeWidth={w} />
      {head(b, a, size, color)}
    </g>
  );
}
function Ion({ c, plus }: { c: Pt; plus: boolean }) {
  return (
    <g>
      <circle cx={c[0]} cy={c[1]} r={11} fill={plus ? "#f2b8b3" : "#b8d3ef"} stroke={plus ? RED : BLUE} strokeWidth={2} />
      <text x={c[0]} y={c[1] + 5} textAnchor="middle" fontSize={15} fontWeight={700} fill={plus ? RED : BLUE}>{plus ? "+" : "−"}</text>
    </g>
  );
}

/* ---------- Electrolysis: positive ions to the cathode (−), negative ions to the anode (+) ---------- */
const EL = { anode: 180, cathode: 300, top: 120, bottom: 330, liquid: 212 };
function Electrolysis() {
  return (
    <g>
      <path d={`M100,160 V372 Q100,384 112,384 H368 Q380,384 380,372 V160`} fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} />
      <path d={`M103,${EL.liquid} H377 V372 Q377,381 368,381 H112 Q103,381 103,372 Z`} fill="#bfe0d9" />
      {/* wires and the battery: long plate is + */}
      <path d={`M${EL.anode},${EL.top} V60 H222 M258,60 H${EL.cathode} V${EL.top}`} fill="none" stroke={INK} strokeWidth={2.5} />
      <line x1={226} y1={40} x2={226} y2={80} stroke={INK} strokeWidth={3} />
      <line x1={254} y1={50} x2={254} y2={70} stroke={INK} strokeWidth={6} />
      <text x={214} y={36} fontSize={16} fontWeight={700} fill={RED}>+</text>
      <text x={262} y={36} fontSize={18} fontWeight={700} fill={BLUE}>−</text>
      {[EL.anode, EL.cathode].map((x) => (
        <rect key={x} x={x - 9} y={EL.top} width={18} height={EL.bottom - EL.top} rx={3} fill="#4f5560" stroke="#2b2f36" strokeWidth={2} />
      ))}
      {/* metal coating on the cathode, gas bubbles at the anode */}
      <rect x={EL.cathode - 12} y={250} width={24} height={EL.bottom - 250 + 3} rx={4} fill="#c47a3a" stroke="#7a4a1e" strokeWidth={2} />
      {[[168, 300, 4], [194, 284, 5], [172, 262, 3.5], [190, 244, 4.5], [170, 228, 3]].map(([x, y, r], i) => (
        <circle key={i} cx={x} cy={y} r={r} fill="#ffffff" stroke="#7d93a8" strokeWidth={1.5} />
      ))}
      <text x={EL.anode} y={EL.top - 8} textAnchor="middle" fontSize={16} fontWeight={700} fill={RED}>+</text>
      <text x={EL.cathode} y={EL.top - 8} textAnchor="middle" fontSize={18} fontWeight={700} fill={BLUE}>−</text>
      {[[236, 252], [262, 312], [228, 346]].map(([x, y], i) => (
        <g key={`p${i}`}>
          <Ion c={[x, y]} plus />
          <Arrow a={[x + 14, y]} b={[x + 34, y]} color={RED} />
        </g>
      ))}
      {[[250, 282], [216, 318], [140, 270]].map(([x, y], i) => (
        <g key={`n${i}`}>
          <Ion c={[x + (i === 2 ? 0 : 0), y]} plus={false} />
          {i < 2 ? <Arrow a={[x - 14, y]} b={[x - 34, y]} color={BLUE} /> : <Arrow a={[x + 14, y]} b={[x + 26, y]} color={BLUE} />}
        </g>
      ))}
    </g>
  );
}

/* ---------- A titration ---------- */
function Titration() {
  const marks = Array.from({ length: 11 }, (_, i) => 70 + i * 21);
  return (
    <g>
      <rect x={50} y={394} width={230} height={16} rx={3} fill="#8c8878" stroke={INK} strokeWidth={2} />
      <rect x={84} y={24} width={10} height={372} fill="#a9b1bd" stroke="#5d6675" strokeWidth={1.5} />
      <rect x={90} y={150} width={140} height={10} fill="#a9b1bd" stroke="#5d6675" strokeWidth={1.5} />
      <rect x={224} y={142} width={30} height={26} rx={4} fill="#8c8878" stroke={INK} strokeWidth={1.5} />
      {/* burette */}
      <rect x={232} y={40} width={16} height={262} fill={GLASS.fill} stroke={GLASS.line} strokeWidth={2} />
      <rect x={234} y={92} width={12} height={208} fill="#cfe1f3" />
      {marks.map((y, i) => (
        <line key={y} x1={232} y1={y} x2={i % 5 === 0 ? 242 : 238} y2={y} stroke={INK} strokeWidth={1.2} />
      ))}
      <rect x={222} y={302} width={36} height={8} rx={2} fill="#5d6675" />
      <path d="M236,302 L240,330 L244,302 Z" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={2} />
      <path d="M240,340 Q236,348 240,352 Q244,348 240,340 Z" fill="#9cc3e6" />
      {/* conical flask with the indicator */}
      <rect x={160} y={386} width={160} height={8} fill="#ffffff" stroke={GREY} strokeWidth={1.5} />
      <path d="M226,334 V352 L176,384 Q172,386 176,386 H304 Q308,386 304,384 L254,352 V334" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} strokeLinejoin="round" />
      <path d="M200,370 L280,370 L302,384 H178 Z" fill="#f2a7c8" />
    </g>
  );
}

/* ---------- Fractional distillation of crude oil: cooler at the top, small molecules rise highest ---------- */
const FD = { x0: 196, x1: 276, top: 40, bottom: 386, outs: [70, 130, 190, 250, 310, 372] };
function FractionalDistillation() {
  return (
    <g>
      <defs>
        <linearGradient id="greencubeColumnHeat" x1="0" x2="0" y1="1" y2="0">
          <stop offset="0" stopColor="#f3b38a" />
          <stop offset="1" stopColor="#dfe9f5" />
        </linearGradient>
      </defs>
      <path d={`M${FD.x0},${FD.bottom} V${FD.top + 20} Q${(FD.x0 + FD.x1) / 2},${FD.top - 6} ${FD.x1},${FD.top + 20} V${FD.bottom} Z`} fill="url(#greencubeColumnHeat)" stroke={INK} strokeWidth={3} />
      {FD.outs.slice(0, 5).map((y) => (
        <g key={y}>
          <line x1={FD.x0} y1={y + 18} x2={FD.x1} y2={y + 18} stroke={INK} strokeWidth={1.5} strokeDasharray="5 4" />
          <rect x={FD.x1} y={y - 6} width={70} height={12} fill="#c9ced6" stroke={INK} strokeWidth={1.5} />
          <Arrow a={[FD.x1 + 70, y]} b={[FD.x1 + 100, y]} color={GREY} />
        </g>
      ))}
      <rect x={FD.x1} y={FD.outs[5] - 6} width={70} height={12} fill="#3d3a36" stroke={INK} strokeWidth={1.5} />
      {/* crude oil heated in the furnace, vapour into the column */}
      <rect x={40} y={330} width={100} height={60} rx={6} fill="#b9a98c" stroke={INK} strokeWidth={2.5} />
      {[64, 90, 116].map((x) => (
        <path key={x} d={`M${x - 8},388 Q${x - 10},372 ${x},360 Q${x + 10},372 ${x + 8},388 Z`} fill="#f29d38" stroke="#c4561d" strokeWidth={1.5} />
      ))}
      <path d="M140,350 H196" stroke={INK} strokeWidth={10} />
      <path d="M140,350 H196" stroke="#5b4a3a" strokeWidth={6} />
      <Arrow a={[10, 350]} b={[40, 350]} color={INK} />
      <Arrow a={[180, 300]} b={[180, 80]} color={RED} w={3} size={13} />
    </g>
  );
}

/* ---------- The pH scale ---------- */
const PH = { x0: 15, w: 30, y: 150, h: 56 };
const PH_COLOURS = ["#d7263d", "#e8453c", "#f26b38", "#f79a3a", "#f8c43d", "#e9dc3f", "#b9d846", "#6fbf5a", "#3fae6b", "#2f9e8f", "#2f86b0", "#3b6cc4", "#5a4fc0", "#6b3fae", "#5a2f8a"];
const phX = (v: number) => PH.x0 + PH.w * v + PH.w / 2;
function PhScale() {
  return (
    <g>
      {PH_COLOURS.map((c, i) => (
        <g key={i}>
          <rect x={PH.x0 + i * PH.w} y={PH.y} width={PH.w} height={PH.h} fill={c} stroke="#ffffff" strokeWidth={1} />
          <text x={phX(i)} y={PH.y + PH.h / 2 + 6} textAnchor="middle" fontSize={16} fontWeight={700} fill="#ffffff">{i}</text>
        </g>
      ))}
      <rect x={PH.x0} y={PH.y} width={PH.w * 15} height={PH.h} fill="none" stroke={INK} strokeWidth={2.5} />
      {/* acid, neutral, alkali brackets */}
      <path d={`M${phX(0) - 12},${PH.y - 14} V${PH.y - 26} H${phX(6) + 12} V${PH.y - 14}`} fill="none" stroke={RED} strokeWidth={2.5} />
      <path d={`M${phX(8) - 12},${PH.y - 14} V${PH.y - 26} H${phX(14) + 12} V${PH.y - 14}`} fill="none" stroke="#5a4fc0" strokeWidth={2.5} />
      <path d={`M${phX(7)},${PH.y - 6} V${PH.y - 40}`} stroke="#3f9a55" strokeWidth={2.5} />
      {[0, 2, 3, 7, 9, 10, 13].map((v) => (
        <g key={v}>
          <line x1={phX(v)} y1={PH.y + PH.h} x2={phX(v)} y2={PH.y + PH.h + 26 + (v % 2) * 70} stroke={INK} strokeWidth={1.5} />
          <circle cx={phX(v)} cy={PH.y + PH.h + 26 + (v % 2) * 70} r={4} fill={PH_COLOURS[v]} stroke={INK} strokeWidth={1.5} />
        </g>
      ))}
      <path d={`M${phX(0)},${PH.y + PH.h + 160} H${phX(14)}`} stroke={GREY} strokeWidth={2} />
      {head([phX(0), PH.y + PH.h + 160], [phX(2), PH.y + PH.h + 160], 12, RED)}
      {head([phX(14), PH.y + PH.h + 160], [phX(12), PH.y + PH.h + 160], 12, "#5a4fc0")}
    </g>
  );
}

export const DRAWINGS = {
  electrolysis: {
    draw: Electrolysis,
    anchors: {
      battery: [240, 60], anode: [EL.anode, 170], cathode: [EL.cathode + 10, 200], electrolyte: [330, 356], "positive-ion": [262, 312], "negative-ion": [216, 318], "gas-bubbles": [190, 244], "metal-coating": [EL.cathode + 12, 300], beaker: [380, 260],
    } as Record<string, [number, number]>,
  },
  titration: {
    draw: Titration,
    anchors: {
      burette: [248, 60], scale: [238, 154], tap: [254, 306], "solution-in-burette": [240, 230], drop: [240, 346], flask: [290, 372], indicator: [240, 378], "white-tile": [310, 390], stand: [89, 300], clamp: [254, 155],
    } as Record<string, [number, number]>,
  },
  "fractional-distillation": {
    draw: FractionalDistillation,
    anchors: {
      gases: [FD.x1 + 100, FD.outs[0]], petrol: [FD.x1 + 100, FD.outs[1]], kerosene: [FD.x1 + 100, FD.outs[2]], diesel: [FD.x1 + 100, FD.outs[3]], "fuel-oil": [FD.x1 + 100, FD.outs[4]], bitumen: [FD.x1 + 70, FD.outs[5]],
      column: [FD.x0 + 10, 200], heater: [90, 336], "crude-oil": [20, 350], temperature: [180, 150],
    } as Record<string, [number, number]>,
  },
  "ph-scale": {
    draw: PhScale,
    anchors: {
      acid: [phX(3), PH.y - 26], neutral: [phX(7), PH.y - 40], alkali: [phX(11), PH.y - 26], "battery-acid": [phX(0), PH.y + PH.h + 26], "lemon-juice": [phX(2), PH.y + PH.h + 26], vinegar: [phX(3), PH.y + PH.h + 96],
      water: [phX(7), PH.y + PH.h + 96], "more-acidic": [phX(0) + 6, PH.y + PH.h + 160], "more-alkaline": [phX(14) - 6, PH.y + PH.h + 160], "baking-soda": [phX(9), PH.y + PH.h + 96], soap: [phX(10), PH.y + PH.h + 26], bleach: [phX(13), PH.y + PH.h + 96],
    } as Record<string, [number, number]>,
  },
};
