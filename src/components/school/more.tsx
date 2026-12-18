// More fields: the greenhouse effect, a food web, supply and demand, filtration, paper
// chromatography and an electromagnet. Curves that carry a fact come from their formulas.
type Pt = [number, number];
const INK = "#4a4238";
const RED = "#cf4a43";
const BLUE = "#3b83c4";
const GREEN = "#3f9a55";
const ORANGE = "#d9622b";
const GREY = "#7d8590";
const SUN = "#e0a526";
const GLASS = { fill: "#eef6fb", line: "#7d93a8" };

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
function Arrow({ a, b, color, w = 3, size = 13, dash }: { a: Pt; b: Pt; color: string; w?: number; size?: number; dash?: string }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const e: Pt = [b[0] - ((b[0] - a[0]) / l) * size * 0.8, b[1] - ((b[1] - a[1]) / l) * size * 0.8];
  return (
    <g>
      <line x1={a[0]} y1={a[1]} x2={e[0]} y2={e[1]} stroke={color} strokeWidth={w} strokeDasharray={dash} />
      {head(b, a, size, color)}
    </g>
  );
}
// A wavy heat ray from a to b.
function HeatRay({ a, b }: { a: Pt; b: Pt }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]);
  const ux = (b[0] - a[0]) / l, uy = (b[1] - a[1]) / l;
  const n = Math.max(4, Math.round(l / 14));
  const pts = Array.from({ length: n + 1 }, (_, i) => {
    const t = (i / n) * (l - 12);
    const off = i === 0 || i === n ? 0 : i % 2 ? 6 : -6;
    return `${a[0] + ux * t - uy * off},${a[1] + uy * t + ux * off}`;
  });
  return (
    <g>
      <polyline points={pts.join(" ")} fill="none" stroke={RED} strokeWidth={2.8} strokeLinejoin="round" />
      {head(b, [b[0] - ux * 14, b[1] - uy * 14], 12, RED)}
    </g>
  );
}

/* ---------- The greenhouse effect ---------- */
function Greenhouse() {
  const gas: Pt[] = [[90, 150], [170, 136], [260, 152], [340, 138], [420, 150], [130, 168], [300, 170]];
  return (
    <g>
      <rect x={0} y={0} width={480} height={430} fill="#232a45" />
      {[[30, 30], [140, 20], [300, 40], [440, 24], [380, 70], [210, 60]].map(([x, y], i) => (
        <circle key={i} cx={x} cy={y} r={1.6} fill="#ffffff" />
      ))}
      <circle cx={44} cy={58} r={30} fill="#f6c945" stroke={SUN} strokeWidth={3} />
      <path d="M0,118 Q240,100 480,118 V196 Q240,178 0,196 Z" fill="#7fb2e8" fillOpacity={0.35} stroke="#9fc5ee" strokeWidth={2} />
      {gas.map(([x, y], i) => (
        <g key={i}>
          <line x1={x - 9} y1={y} x2={x + 9} y2={y} stroke="#e7e7e7" strokeWidth={2} />
          <circle cx={x} cy={y} r={5} fill="#5d6675" stroke="#e7e7e7" strokeWidth={1.2} />
          <circle cx={x - 10} cy={y} r={4} fill="#e0736b" />
          <circle cx={x + 10} cy={y} r={4} fill="#e0736b" />
        </g>
      ))}
      <path d="M0,330 Q240,300 480,330 V430 H0 Z" fill="#6fae5a" stroke="#3f7a35" strokeWidth={2.5} />
      <path d="M0,330 Q60,320 120,318 L100,430 H0 Z" fill="#4f9ad6" />
      {[300, 360, 410].map((x, i) => (
        <g key={x}>
          <rect x={x} y={300 - i * 2} width={30} height={22} fill="#f4efe4" stroke={INK} strokeWidth={1.5} />
          <path d={`M${x - 4},${300 - i * 2} L${x + 15},${286 - i * 2} L${x + 34},${300 - i * 2} Z`} fill="#c9714d" stroke={INK} strokeWidth={1.5} />
        </g>
      ))}
      {/* sunlight in, part reflected */}
      <Arrow a={[70, 84]} b={[200, 314]} color={SUN} w={5} size={17} />
      <Arrow a={[86, 84]} b={[150, 112]} color={SUN} w={3} size={12} />
      <Arrow a={[150, 112]} b={[226, 30]} color={SUN} w={3} size={12} dash="6 5" />
      {/* heat out: some escapes, some is sent back down by the gases */}
      <HeatRay a={[240, 312]} b={[300, 40]} />
      <HeatRay a={[290, 312]} b={[360, 176]} />
      <HeatRay a={[372, 172]} b={[430, 300]} />
    </g>
  );
}

/* ---------- A food web: arrows go from food to eater (the way energy flows) ---------- */
type Org = { id: string; c: Pt };
const FW: Org[] = [
  { id: "grass", c: [110, 370] }, { id: "oak", c: [360, 360] },
  { id: "rabbit", c: [60, 262] }, { id: "mouse", c: [210, 262] }, { id: "caterpillar", c: [372, 262] },
  { id: "fox", c: [110, 150] }, { id: "thrush", c: [340, 150] },
  { id: "hawk", c: [230, 52] },
];
const FW_EATS: [string, string][] = [["grass", "rabbit"], ["grass", "mouse"], ["oak", "mouse"], ["oak", "caterpillar"], ["caterpillar", "thrush"], ["rabbit", "fox"], ["mouse", "fox"], ["mouse", "hawk"], ["thrush", "hawk"], ["rabbit", "hawk"]];
const fwAt = (id: string) => FW.find((o) => o.id === id)!.c;
function Animal({ id, c }: Org) {
  const [x, y] = c;
  const ink = { stroke: INK, strokeWidth: 2 };
  switch (id) {
    case "grass":
      return <g>{[-24, -12, 0, 12, 24].map((d, i) => <path key={i} d={`M${x + d},${y + 18} Q${x + d - 4},${y} ${x + d + (i % 2 ? 6 : -6)},${y - 22}`} fill="none" stroke={GREEN} strokeWidth={4} strokeLinecap="round" />)}</g>;
    case "oak":
      return (
        <g>
          <rect x={x - 6} y={y - 6} width={12} height={30} fill="#9b6b3c" {...ink} />
          <circle cx={x} cy={y - 22} r={24} fill="#6fae5a" {...ink} />
          <circle cx={x - 18} cy={y - 8} r={14} fill="#6fae5a" {...ink} />
          <circle cx={x + 18} cy={y - 8} r={14} fill="#6fae5a" {...ink} />
        </g>
      );
    case "rabbit":
      return (
        <g>
          <ellipse cx={x - 10} cy={y - 28} rx={5} ry={14} fill="#d9c6ad" {...ink} />
          <ellipse cx={x} cy={y - 30} rx={5} ry={14} fill="#d9c6ad" {...ink} />
          <ellipse cx={x + 6} cy={y + 4} rx={22} ry={15} fill="#d9c6ad" {...ink} />
          <circle cx={x - 6} cy={y - 10} r={11} fill="#d9c6ad" {...ink} />
          <circle cx={x + 28} cy={y + 2} r={5} fill="#ffffff" {...ink} />
        </g>
      );
    case "mouse":
      return (
        <g>
          <path d={`M${x + 20},${y + 6} Q${x + 40},${y + 14} ${x + 38},${y - 4}`} fill="none" stroke={INK} strokeWidth={2} />
          <ellipse cx={x + 4} cy={y + 4} rx={18} ry={11} fill="#a9a29a" {...ink} />
          <circle cx={x - 12} cy={y - 2} r={8} fill="#a9a29a" {...ink} />
          <circle cx={x - 10} cy={y - 12} r={5} fill="#d9a7a0" {...ink} />
        </g>
      );
    case "caterpillar":
      return <g>{[0, 1, 2, 3, 4].map((i) => <circle key={i} cx={x - 24 + i * 12} cy={y + (i % 2 ? -3 : 3)} r={8} fill={i === 4 ? "#9ad06a" : "#7fbf4f"} {...ink} />)}</g>;
    case "fox":
      return (
        <g>
          {[-14, -4, 10, 20].map((d) => (
            <line key={d} x1={x + d} y1={y + 12} x2={x + d} y2={y + 28} stroke={INK} strokeWidth={3.5} strokeLinecap="round" />
          ))}
          <path d={`M${x - 22},${y + 2} Q${x - 44},${y - 10} ${x - 52},${y + 8} Q${x - 46},${y + 20} ${x - 22},${y + 10} Z`} fill="#d9622b" {...ink} />
          <path d={`M${x - 52},${y + 8} Q${x - 50},${y + 16} ${x - 44},${y + 15} L${x - 47},${y + 6} Z`} fill="#ffffff" />
          <ellipse cx={x} cy={y + 6} rx={24} ry={11} fill="#d9622b" {...ink} />
          <path d={`M${x + 18},${y - 2} L${x + 22},${y - 20} L${x + 28},${y - 8} L${x + 34},${y - 20} L${x + 36},${y - 4} L${x + 52},${y + 4} L${x + 34},${y + 10} Q${x + 22},${y + 8} ${x + 18},${y - 2} Z`} fill="#d9622b" {...ink} />
          <path d={`M${x + 36},${y + 6} L${x + 52},${y + 4} L${x + 36},${y + 10} Z`} fill="#ffffff" />
          <circle cx={x + 52} cy={y + 4} r={2.5} fill={INK} />
          <circle cx={x + 32} cy={y - 2} r={2} fill={INK} />
        </g>
      );
    case "thrush":
      return (
        <g>
          <ellipse cx={x} cy={y} rx={22} ry={14} fill="#b48a5a" {...ink} />
          <circle cx={x + 20} cy={y - 8} r={9} fill="#b48a5a" {...ink} />
          <path d={`M${x + 28},${y - 10} L${x + 38},${y - 7} L${x + 28},${y - 4} Z`} fill="#e0a526" {...ink} />
          <path d={`M${x - 20},${y - 2} L${x - 34},${y - 8} L${x - 30},${y + 6} Z`} fill="#8a6a3c" {...ink} />
        </g>
      );
    case "hawk":
      return (
        <g>
          <path d={`M${x},${y} Q${x - 30},${y - 22} ${x - 62},${y - 8} Q${x - 30},${y - 6} ${x - 8},${y + 8} Z M${x},${y} Q${x + 30},${y - 22} ${x + 62},${y - 8} Q${x + 30},${y - 6} ${x + 8},${y + 8} Z`} fill="#7a5a32" {...ink} />
          <ellipse cx={x} cy={y + 6} rx={9} ry={18} fill="#8a6a3c" {...ink} />
          <circle cx={x} cy={y - 12} r={7} fill="#8a6a3c" {...ink} />
        </g>
      );
  }
  return null;
}
function FoodWeb() {
  const edge = (from: Pt, to: Pt): [Pt, Pt] => {
    const l = Math.hypot(to[0] - from[0], to[1] - from[1]);
    const ux = (to[0] - from[0]) / l, uy = (to[1] - from[1]) / l;
    return [[from[0] + ux * 30, from[1] + uy * 30], [to[0] - ux * 30, to[1] - uy * 30]];
  };
  return (
    <g>
      {FW_EATS.map(([food, eater]) => {
        const [a, b] = edge(fwAt(food), fwAt(eater));
        return <Arrow key={food + eater} a={a} b={b} color={GREY} w={2.2} size={11} />;
      })}
      {FW.map((o) => (
        <Animal key={o.id} {...o} />
      ))}
    </g>
  );
}

/* ---------- Supply and demand: P = 9 - Q (demand) and P = 1 + Q (supply) meet at Q = 4, P = 5 ---------- */
const SD = { x0: 70, y0: 380, sx: 44, sy: 36 };
const sd = (q: number, p: number): Pt => [SD.x0 + q * SD.sx, SD.y0 - p * SD.sy];
function SupplyDemand() {
  const eq = sd(4, 5);
  return (
    <g>
      <Arrow a={sd(0, 0)} b={[SD.x0, 30]} color={INK} w={2.5} size={12} />
      <Arrow a={sd(0, 0)} b={[470, SD.y0]} color={INK} w={2.5} size={12} />
      <line x1={sd(0, 9)[0]} y1={sd(0, 9)[1]} x2={sd(8, 1)[0]} y2={sd(8, 1)[1]} stroke={BLUE} strokeWidth={4} />
      <line x1={sd(0, 1)[0]} y1={sd(0, 1)[1]} x2={sd(8, 9)[0]} y2={sd(8, 9)[1]} stroke={ORANGE} strokeWidth={4} />
      <path d={`M${SD.x0},${eq[1]} H${eq[0]} V${SD.y0}`} fill="none" stroke={GREY} strokeWidth={2} strokeDasharray="6 5" />
      <circle cx={eq[0]} cy={eq[1]} r={7} fill={INK} />
      {/* above the meeting price more is offered than bought; below it, the other way round */}
      <line x1={sd(2, 7)[0]} y1={sd(2, 7)[1]} x2={sd(6, 7)[0]} y2={sd(6, 7)[1]} stroke={GREEN} strokeWidth={3} />
      <line x1={sd(2, 3)[0]} y1={sd(2, 3)[1]} x2={sd(6, 3)[0]} y2={sd(6, 3)[1]} stroke={RED} strokeWidth={3} />
      <path d={`M${SD.x0 - 6},${sd(0, 7)[1]} H${SD.x0 + 6} M${SD.x0 - 6},${sd(0, 3)[1]} H${SD.x0 + 6}`} stroke={INK} strokeWidth={2} />
    </g>
  );
}

/* ---------- Filtration ---------- */
function Filtration() {
  return (
    <g>
      <rect x={300} y={40} width={10} height={370} fill="#a9b1bd" stroke="#5d6675" strokeWidth={1.5} />
      <rect x={140} y={396} width={260} height={14} rx={3} fill="#8c8878" stroke={INK} strokeWidth={2} />
      <path d="M232,190 H306" stroke="#5d6675" strokeWidth={6} />
      {/* funnel with the folded filter paper */}
      <path d="M150,150 H306 L240,232 V280 H216 V232 Z" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} strokeLinejoin="round" />
      <path d="M160,154 H296 L228,232 Z" fill="#ffffff" stroke="#c9c2b4" strokeWidth={2} />
      <path d="M186,186 H270 L228,230 Z" fill="#c9a26b" />
      {Array.from({ length: 14 }, (_, i) => (
        <circle key={i} cx={198 + (i % 7) * 10} cy={196 + Math.floor(i / 7) * 10} r={3} fill="#8a6a3c" />
      ))}
      <path d="M228,282 Q226,290 228,294 Q230,290 228,282 Z" fill="#9cc3e6" />
      {/* flask with the clear filtrate */}
      <path d="M214,300 V320 L164,384 Q160,388 166,388 H290 Q296,388 292,384 L242,320 V300" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} strokeLinejoin="round" />
      <path d="M190,354 H266 L290,386 H166 Z" fill="#cfe6f2" />
      {/* the mixture poured in */}
      <path d="M40,60 L96,52 L104,118 Q104,126 96,126 L56,130 Q48,130 48,122 Z" transform="rotate(-24 70 90)" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} />
      <path d="M58,98 L100,92 L104,118 Q104,124 96,124 L58,128 Q50,128 50,120 Z" transform="rotate(-24 70 90)" fill="#c9a26b" />
      <path d="M116,92 Q150,110 178,168" fill="none" stroke="#c9a26b" strokeWidth={5} strokeLinecap="round" />
    </g>
  );
}

/* ---------- Paper chromatography ---------- */
const CH = { x0: 196, x1: 284, top: 60, base: 330, front: 104, solvent: 352 };
function Chromatography() {
  const spots: [number, string][] = [[CH.base - 60, "#3b83c4"], [CH.base - 128, "#cf4a43"], [CH.base - 188, "#e0a526"]];
  return (
    <g>
      <path d="M120,110 V392 Q120,404 132,404 H348 Q360,404 360,392 V110" fill={GLASS.fill} stroke={GLASS.line} strokeWidth={3} />
      <path d={`M123,${CH.solvent} H357 V392 Q357,401 348,401 H132 Q123,401 123,392 Z`} fill="#cfe6f2" />
      <rect x={110} y={CH.top - 14} width={260} height={10} rx={3} fill="#9b6b3c" stroke={INK} strokeWidth={1.5} />
      <rect x={CH.x0} y={CH.top - 4} width={CH.x1 - CH.x0} height={CH.solvent + 20 - CH.top} fill="#ffffff" stroke="#c9c2b4" strokeWidth={2} />
      <rect x={CH.x0 + 1} y={CH.front} width={CH.x1 - CH.x0 - 2} height={CH.solvent + 19 - CH.front} fill="#e8f1f8" />
      <line x1={CH.x0} y1={CH.front} x2={CH.x1} y2={CH.front} stroke={BLUE} strokeWidth={1.5} strokeDasharray="5 4" />
      <line x1={CH.x0 + 6} y1={CH.base} x2={CH.x1 - 6} y2={CH.base} stroke={INK} strokeWidth={1.5} />
      <circle cx={(CH.x0 + CH.x1) / 2} cy={CH.base} r={7} fill="#3d3548" />
      {spots.map(([y, c], i) => (
        <ellipse key={i} cx={(CH.x0 + CH.x1) / 2} cy={y} rx={13} ry={9} fill={c} fillOpacity={0.85} />
      ))}
    </g>
  );
}

/* ---------- An electromagnet: current in a coil round an iron nail ---------- */
function Electromagnet() {
  const turns = Array.from({ length: 11 }, (_, i) => 150 + i * 18);
  return (
    <g>
      <path d="M120,214 H360 L384,222 L360,230 H120 Z" fill="#9aa4b4" stroke="#465266" strokeWidth={2.5} strokeLinejoin="round" />
      <rect x={108} y={200} width={14} height={44} rx={3} fill="#9aa4b4" stroke="#465266" strokeWidth={2.5} />
      {turns.map((x) => (
        <ellipse key={x} cx={x} cy={222} rx={7} ry={24} fill="none" stroke="#b5651d" strokeWidth={4} />
      ))}
      <path d="M150,246 V340 H200 M240,340 H330 V246" fill="none" stroke="#b5651d" strokeWidth={3} />
      <line x1={206} y1={324} x2={206} y2={356} stroke={INK} strokeWidth={3} />
      <line x1={220} y1={332} x2={220} y2={348} stroke={INK} strokeWidth={6} />
      <line x1={200} y1={340} x2={206} y2={340} stroke="#b5651d" strokeWidth={3} />
      <line x1={220} y1={340} x2={240} y2={340} stroke="#b5651d" strokeWidth={3} />
      <circle cx={276} cy={340} r={4} fill={INK} />
      <circle cx={306} cy={340} r={4} fill={INK} />
      <line x1={276} y1={340} x2={302} y2={326} stroke={INK} strokeWidth={3} />
      <rect x={270} y={338} width={40} height={6} fill="#fffdf8" />
      <circle cx={276} cy={340} r={4} fill={INK} />
      <circle cx={306} cy={340} r={4} fill={INK} />
      {[[400, 212, 0], [404, 236, 20], [396, 256, -15]].map(([x, y, a], i) => (
        <rect key={i} x={x} y={y} width={30} height={10} rx={5} fill="none" stroke="#7d8590" strokeWidth={3} transform={`rotate(${a} ${x + 15} ${y + 5})`} />
      ))}
      {[46, 70].map((r) => (
        <ellipse key={r} cx={250} cy={222} rx={140 + r} ry={r + 20} fill="none" stroke={GREY} strokeWidth={1.3} strokeDasharray="5 6" />
      ))}
    </g>
  );
}

export const DRAWINGS = {
  "greenhouse-effect": {
    draw: Greenhouse,
    anchors: {
      sun: [44, 58], sunlight: [160, 230], reflected: [200, 60], "ground-warms": [200, 316], "heat-out": [256, 240], escapes: [292, 70], "sent-back": [410, 254], "greenhouse-gases": [340, 138], atmosphere: [460, 150],
    } as Record<string, [number, number]>,
  },
  "food-web": {
    draw: FoodWeb,
    anchors: { ...Object.fromEntries(FW.map((o) => [o.id, o.c])), "energy-flow": [160, 206] } as Record<string, [number, number]>,
  },
  "supply-demand": {
    draw: SupplyDemand,
    anchors: {
      price: [SD.x0, 40], quantity: [460, SD.y0], demand: sd(7, 2), supply: sd(7, 8), equilibrium: sd(4, 5), "equilibrium-price": [SD.x0, sd(4, 5)[1]], "equilibrium-quantity": [sd(4, 0)[0], SD.y0],
      surplus: sd(5, 7), shortage: sd(5, 3),
    } as Record<string, [number, number]>,
  },
  filtration: {
    draw: Filtration,
    anchors: { mixture: [76, 104], funnel: [270, 170], "filter-paper": [180, 160], residue: [228, 210], filtrate: [228, 372], flask: [270, 340], stand: [305, 120] } as Record<string, [number, number]>,
  },
  chromatography: {
    draw: Chromatography,
    anchors: {
      paper: [CH.x1 - 10, 160], "start-line": [CH.x1 - 10, CH.base], "ink-spot": [(CH.x0 + CH.x1) / 2, CH.base], "separated-dyes": [(CH.x0 + CH.x1) / 2 + 12, CH.base - 128], "solvent-front": [CH.x1 - 10, CH.front], solvent: [330, 376], beaker: [358, 200], rod: [340, CH.top - 9],
    } as Record<string, [number, number]>,
  },
  electromagnet: {
    draw: Electromagnet,
    anchors: { "iron-core": [372, 222], coil: [240, 198], battery: [213, 340], switch: [290, 334], "paper-clips": [418, 240], "magnetic-field": [250, 132] } as Record<string, [number, number]>,
  },
};
