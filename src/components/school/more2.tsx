// Tides, 3D solids, Pythagoras' theorem shown with squares, an enzyme (lock and key), osmosis
// and the parts of a bicycle.
type Pt = [number, number];
const INK = "#4a4238";
const BLUE = "#3b83c4";
const GREEN = "#3f9a55";
const ORANGE = "#d9622b";
const GREY = "#7d8590";
const VIOLET = "#8a5fd0";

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

/* ---------- Tides: the Moon's pull makes two bulges of water (not to scale) ---------- */
const TD = { earth: [200, 215] as Pt, r: 62, moon: [430, 215] as Pt };
function Tides() {
  const [ex, ey] = TD.earth;
  return (
    <g>
      <rect x={0} y={0} width={480} height={430} fill="#1f2640" />
      <ellipse cx={ex} cy={ey} rx={TD.r + 46} ry={TD.r + 14} fill="#6aaee0" fillOpacity={0.55} stroke="#9fc5ee" strokeWidth={2} />
      <circle cx={ex} cy={ey} r={TD.r} fill="#4f9ad6" stroke="#2f6f9e" strokeWidth={2.5} />
      <path d={`M${ex - 40},${ey - 30} Q${ex - 10},${ey - 50} ${ex + 20},${ey - 30} Q${ex + 30},${ey} ${ex},${ey + 10} Q${ex - 30},${ey + 20} ${ex - 40},${ey - 30} Z`} fill="#6fae5a" />
      <path d={`M${ex + 10},${ey + 24} Q${ex + 34},${ey + 18} ${ex + 40},${ey + 40} Q${ex + 20},${ey + 52} ${ex + 10},${ey + 24} Z`} fill="#6fae5a" />
      <circle cx={TD.moon[0]} cy={TD.moon[1]} r={24} fill="#c9ced6" stroke="#8c8878" strokeWidth={2} />
      <circle cx={TD.moon[0] - 7} cy={TD.moon[1] - 6} r={5} fill="#a9b1bd" />
      <circle cx={TD.moon[0] + 8} cy={TD.moon[1] + 8} r={4} fill="#a9b1bd" />
      <Arrow a={[TD.moon[0] - 30, ey - 40]} b={[ex + TD.r + 60, ey - 40]} color="#f4d35e" w={3} size={13} />
      <path d={`M${ex},${ey - TD.r - 14} V${ey - TD.r - 40} M${ex},${ey + TD.r + 14} V${ey + TD.r + 40}`} stroke="#9fc5ee" strokeWidth={1.5} strokeDasharray="4 4" />
    </g>
  );
}

/* ---------- 3D solids: cylinder, cone, sphere, square-based pyramid ---------- */
function Solids() {
  const ell = (cx: number, cy: number, rx: number, ry: number, dashedBack = false, fill = "none") => (
    <g>
      <path d={`M${cx - rx},${cy} A${rx},${ry} 0 0 0 ${cx + rx},${cy}`} fill="none" stroke={INK} strokeWidth={2.5} />
      <path d={`M${cx - rx},${cy} A${rx},${ry} 0 0 1 ${cx + rx},${cy}`} fill={fill} stroke={INK} strokeWidth={dashedBack ? 1.5 : 2.5} strokeDasharray={dashedBack ? "5 5" : undefined} />
    </g>
  );
  return (
    <g>
      {/* cylinder */}
      <path d="M50,70 V170 A60,16 0 0 0 170,170 V70" fill="#cfe1f3" stroke={INK} strokeWidth={2.5} />
      <ellipse cx={110} cy={70} rx={60} ry={16} fill="#e5eef8" stroke={INK} strokeWidth={2.5} />
      {ell(110, 170, 60, 16, true)}
      <line x1={110} y1={70} x2={170} y2={70} stroke={ORANGE} strokeWidth={2.5} />
      <line x1={186} y1={70} x2={186} y2={170} stroke={VIOLET} strokeWidth={2.5} />
      {/* cone */}
      <path d="M340,40 L280,170 A60,16 0 0 0 400,170 Z" fill="#f6dcc0" stroke={INK} strokeWidth={2.5} strokeLinejoin="round" />
      {ell(340, 170, 60, 16, true)}
      <line x1={340} y1={40} x2={340} y2={170} stroke={VIOLET} strokeWidth={2} strokeDasharray="5 4" />
      <line x1={340} y1={170} x2={400} y2={170} stroke={ORANGE} strokeWidth={2.5} />
      <path d="M340,160 H350 V170" fill="none" stroke={INK} strokeWidth={1.5} />
      {/* sphere */}
      <circle cx={110} cy={318} r={70} fill="#d8ecd6" stroke={INK} strokeWidth={2.5} />
      {ell(110, 318, 70, 18, true)}
      <circle cx={110} cy={318} r={4} fill={INK} />
      <line x1={110} y1={318} x2={180} y2={318} stroke={ORANGE} strokeWidth={2.5} />
      {/* square-based pyramid */}
      <path d="M340,240 L270,368 L370,392 Z" fill="#f2e2a8" stroke={INK} strokeWidth={2.5} strokeLinejoin="round" />
      <path d="M340,240 L370,392 L420,350 Z" fill="#e6cf86" stroke={INK} strokeWidth={2.5} strokeLinejoin="round" />
      <path d="M270,368 L320,330 L420,350 M340,240 L320,330" fill="none" stroke={INK} strokeWidth={1.5} strokeDasharray="5 5" />
    </g>
  );
}

/* ---------- Pythagoras: on a 3-4-5 triangle the squares hold 9 + 16 = 25 unit squares ---------- */
const PY = { u: 30, A: [170, 300] as Pt, a: 3, b: 4 };
function Pythagoras() {
  const { u, A } = PY;
  const B: Pt = [A[0] + PY.b * u, A[1]];
  const C: Pt = [A[0], A[1] - PY.a * u];
  // Outward from the triangle, square on the hypotenuse C-B.
  const n: Pt = [(B[1] - C[1]), -(B[0] - C[0])].map((v) => v) as Pt;
  const B2: Pt = [B[0] + n[0], B[1] + n[1]], C2: Pt = [C[0] + n[0], C[1] + n[1]];
  const grid = (o: Pt, e1: Pt, e2: Pt, k: number, color: string) =>
    Array.from({ length: k - 1 }, (_, i) => {
      const t = (i + 1) / k;
      return (
        <g key={i}>
          <line x1={o[0] + e1[0] * t} y1={o[1] + e1[1] * t} x2={o[0] + e1[0] * t + e2[0]} y2={o[1] + e1[1] * t + e2[1]} stroke={color} strokeWidth={1} />
          <line x1={o[0] + e2[0] * t} y1={o[1] + e2[1] * t} x2={o[0] + e2[0] * t + e1[0]} y2={o[1] + e2[1] * t + e1[1]} stroke={color} strokeWidth={1} />
        </g>
      );
    });
  return (
    <g>
      <polygon points={`${C[0]},${C[1]} ${A[0]},${A[1]} ${A[0] - PY.a * u},${A[1]} ${A[0] - PY.a * u},${C[1]}`} fill="#cfe1f3" stroke={INK} strokeWidth={2.5} />
      {grid([A[0] - PY.a * u, C[1]], [PY.a * u, 0], [0, PY.a * u], PY.a, "#7fa8d6")}
      <polygon points={`${A[0]},${A[1]} ${B[0]},${B[1]} ${B[0]},${B[1] + PY.b * u} ${A[0]},${A[1] + PY.b * u}`} fill="#f6dcc0" stroke={INK} strokeWidth={2.5} />
      {grid(A, [PY.b * u, 0], [0, PY.b * u], PY.b, "#e0a070")}
      <polygon points={`${C[0]},${C[1]} ${B[0]},${B[1]} ${B2[0]},${B2[1]} ${C2[0]},${C2[1]}`} fill="#d8ecd6" stroke={INK} strokeWidth={2.5} />
      {grid(C, [B[0] - C[0], B[1] - C[1]], n, 5, "#8cc48a")}
      <polygon points={`${A[0]},${A[1]} ${B[0]},${B[1]} ${C[0]},${C[1]}`} fill="#fffdf8" stroke={INK} strokeWidth={3} strokeLinejoin="round" />
      <path d={`M${A[0]},${A[1] - 14} H${A[0] + 14} V${A[1]}`} fill="none" stroke={INK} strokeWidth={2} />
    </g>
  );
}
const pyHyp: Pt = [(PY.A[0] + PY.A[0] + PY.b * PY.u) / 2, (PY.A[1] + PY.A[1] - PY.a * PY.u) / 2];

/* ---------- An enzyme works like a lock and key ---------- */
function Enzyme({ x, y, open = true }: { x: number; y: number; open?: boolean }) {
  return (
    <path
      d={`M${x - 50},${y + 40} Q${x - 62},${y - 10} ${x - 34},${y - 34} L${x - 16},${y - 34} L${x - 16},${y - 12} L${x + 16},${y - 12} L${x + 16},${y - 34} L${x + 34},${y - 34} Q${x + 62},${y - 10} ${x + 50},${y + 40} Q${x},${y + 62} ${x - 50},${y + 40} Z`}
      fill={open ? "#9fd0a4" : "#9fd0a4"}
      stroke="#3f7a35"
      strokeWidth={2.5}
      strokeLinejoin="round"
    />
  );
}
function LockAndKey() {
  const sub = (x: number, y: number) => <path d={`M${x - 26},${y - 30} H${x + 26} V${y - 6} H${x + 16} V${y + 16} H${x - 16} V${y - 6} H${x - 26} Z`} fill="#f2a7a0" stroke="#9c3a33" strokeWidth={2.5} strokeLinejoin="round" />;
  return (
    <g>
      {/* 1: enzyme and substrate apart */}
      <Enzyme x={70} y={270} />
      {sub(70, 150)}
      <Arrow a={[70, 176]} b={[70, 226]} color={GREY} w={2.5} size={11} />
      {/* 2: the substrate fits the active site */}
      <Enzyme x={240} y={270} />
      {sub(240, 252)}
      {/* 3: products leave, the enzyme is unchanged */}
      <Enzyme x={410} y={270} />
      <path d="M372,150 H396 V176 H386 V196 H372 Z" fill="#f2a7a0" stroke="#9c3a33" strokeWidth={2.5} strokeLinejoin="round" transform="rotate(-18 384 172)" />
      <path d="M424,150 H448 V196 H434 V176 H424 Z" fill="#f2a7a0" stroke="#9c3a33" strokeWidth={2.5} strokeLinejoin="round" transform="rotate(18 436 172)" />
      <Arrow a={[132, 270]} b={[172, 270]} color={GREY} />
      <Arrow a={[302, 270]} b={[342, 270]} color={GREY} />
      {[70, 240, 410].map((x, i) => (
        <g key={x}>
          <circle cx={x} cy={372} r={12} fill="#3d5a80" />
          <text x={x} y={377} textAnchor="middle" fontSize={13} fontWeight={700} fill="#ffffff">{i + 1}</text>
        </g>
      ))}
    </g>
  );
}

/* ---------- Osmosis: water moves through the membrane into the sugar solution ---------- */
function Osmosis() {
  const left = 248, right = 168;
  const water: Pt[] = [];
  for (let i = 0; i < 42; i++) water.push([70 + (i * 37) % 130, 390 - ((i * 53) % (390 - left - 10))]);
  const water2: Pt[] = [];
  for (let i = 0; i < 26; i++) water2.push([270 + (i * 41) % 140, 390 - ((i * 59) % (390 - right - 10))]);
  const sugar: Pt[] = [[300, 300], [350, 250], [390, 330], [320, 210], [372, 190], [290, 360], [400, 270]];
  return (
    <g>
      <path d={`M60,90 V392 Q60,404 72,404 H408 Q420,404 420,392 V90`} fill="none" stroke="#7d93a8" strokeWidth={3} />
      <rect x={62} y={left} width={176} height={154} fill="#dbeefb" />
      <rect x={242} y={right} width={176} height={234} fill="#fbe7cf" />
      <line x1={240} y1={110} x2={240} y2={402} stroke={VIOLET} strokeWidth={4} strokeDasharray="10 6" />
      {water.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3.5} fill={BLUE} />)}
      {water2.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3.5} fill={BLUE} />)}
      {sugar.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={9} fill={ORANGE} stroke="#a84a1e" strokeWidth={1.5} />)}
      <Arrow a={[196, 330]} b={[286, 330]} color={BLUE} w={4} size={15} />
      <path d={`M440,${left} V${right + 4}`} stroke={GREEN} strokeWidth={3} />
      {head([440, right], [440, right + 20], 12, GREEN)}
      <line x1={420} y1={left} x2={448} y2={left} stroke={GREEN} strokeWidth={1.5} strokeDasharray="4 3" />
    </g>
  );
}

/* ---------- The parts of a bicycle ---------- */
const BK = { back: [110, 300] as Pt, front: [370, 300] as Pt, r: 70, crank: [218, 300] as Pt };
function Bicycle() {
  const [bx, by] = BK.back, [fx, fy] = BK.front, [cx, cy] = BK.crank;
  const seat: Pt = [196, 172], head: Pt = [334, 178];
  const wheel = (x: number, y: number) => (
    <g>
      <circle cx={x} cy={y} r={BK.r} fill="none" stroke="#2b2620" strokeWidth={7} />
      <circle cx={x} cy={y} r={BK.r - 6} fill="none" stroke="#a9b1bd" strokeWidth={2} />
      {Array.from({ length: 12 }, (_, k) => {
        const a = (k * Math.PI) / 6;
        return <line key={k} x1={x} y1={y} x2={x + (BK.r - 6) * Math.cos(a)} y2={y + (BK.r - 6) * Math.sin(a)} stroke="#a9b1bd" strokeWidth={1.2} />;
      })}
      <circle cx={x} cy={y} r={6} fill="#5d6675" />
    </g>
  );
  return (
    <g>
      {wheel(bx, by)}
      {wheel(fx, fy)}
      {/* frame */}
      <path d={`M${bx},${by} L${cx},${cy} L${seat[0]},${seat[1] + 14} Z M${seat[0] + 4},${seat[1] + 24} L${head[0]},${head[1] + 18} L${cx},${cy}`} fill="none" stroke="#cf4a43" strokeWidth={8} strokeLinejoin="round" />
      <path d={`M${head[0]},${head[1]} L${fx},${fy}`} stroke="#8c8878" strokeWidth={7} />
      <path d={`M${head[0]},${head[1]} L${head[0] - 8},${head[1] - 24} Q${head[0] + 20},${head[1] - 36} ${head[0] + 30},${head[1] - 18}`} fill="none" stroke="#5d6675" strokeWidth={6} strokeLinecap="round" />
      <path d={`M${seat[0]},${seat[1] + 14} V${seat[1]}`} stroke="#5d6675" strokeWidth={6} />
      <path d={`M${seat[0] - 26},${seat[1] - 4} Q${seat[0]},${seat[1] - 14} ${seat[0] + 22},${seat[1] - 6} Q${seat[0]},${seat[1] + 4} ${seat[0] - 26},${seat[1] - 4} Z`} fill="#2b2620" />
      {/* chain from the chainring to the back sprocket */}
      <path d={`M${bx},${by - 14} L${cx},${cy - 24} A24,24 0 0 1 ${cx},${cy + 24} L${bx},${by + 14} A14,14 0 0 1 ${bx},${by - 14} Z`} fill="none" stroke="#5d6675" strokeWidth={3} strokeDasharray="4 2" />
      <circle cx={cx} cy={cy} r={24} fill="none" stroke="#2b2620" strokeWidth={4} />
      <circle cx={bx} cy={by} r={14} fill="none" stroke="#2b2620" strokeWidth={4} />
      <line x1={cx} y1={cy} x2={cx + 28} y2={cy + 34} stroke="#5d6675" strokeWidth={6} strokeLinecap="round" />
      <rect x={cx + 18} y={cy + 34} width={24} height={8} rx={2} fill="#2b2620" />
      <path d={`M${fx - 12},${fy - BK.r - 4} L${fx + 10},${fy - BK.r + 2}`} stroke={GREY} strokeWidth={5} />
    </g>
  );
}

export const DRAWINGS = {
  tides: {
    draw: Tides,
    anchors: { earth: [TD.earth[0], TD.earth[1] + 30], moon: TD.moon, "high-tide-near": [TD.earth[0] + TD.r + 42, TD.earth[1]], "high-tide-far": [TD.earth[0] - TD.r - 42, TD.earth[1]], "low-tide": [TD.earth[0], TD.earth[1] - TD.r - 10], "low-tide-2": [TD.earth[0], TD.earth[1] + TD.r + 10], gravity: [TD.moon[0] - 80, TD.earth[1] - 40] } as Record<string, [number, number]>,
  },
  "3d-shapes": {
    draw: Solids,
    anchors: {
      cylinder: [60, 120], "cylinder-radius": [140, 70], "cylinder-height": [186, 120], cone: [300, 140], apex: [340, 40], "cone-height": [340, 110], "cone-radius": [370, 170], sphere: [70, 290], "sphere-radius": [150, 318], centre: [110, 318],
      pyramid: [330, 340], "square-base": [320, 360], "triangular-face": [390, 330],
    } as Record<string, [number, number]>,
  },
  pythagoras: {
    draw: Pythagoras,
    anchors: {
      "square-a": [PY.A[0] - 45, PY.A[1] - 45], "square-b": [PY.A[0] + 60, PY.A[1] + 60], "square-c": [PY.A[0] + 165, PY.A[1] - 150], "side-a": [PY.A[0], PY.A[1] - 45], "side-b": [PY.A[0] + 60, PY.A[1]], hypotenuse: pyHyp, "right-angle": [PY.A[0] + 7, PY.A[1] - 7],
    } as Record<string, [number, number]>,
  },
  "lock-and-key": {
    draw: LockAndKey,
    anchors: { enzyme: [70, 300], "active-site": [70, 248], substrate: [70, 140], "enzyme-substrate-complex": [240, 236], products: [436, 160], "enzyme-unchanged": [410, 300] } as Record<string, [number, number]>,
  },
  osmosis: {
    draw: Osmosis,
    anchors: { membrane: [240, 130], water: [100, 300], "sugar-solution": [400, 220], "water-molecule": [100, 380], "sugar-molecule": [350, 250], "water-moves": [240, 330], "level-rises": [440, 210] } as Record<string, [number, number]>,
  },
  bicycle: {
    draw: Bicycle,
    anchors: {
      frame: [265, 200], "front-wheel": [370, 236], "back-wheel": [60, 260], saddle: [196, 162], handlebars: [354, 156], fork: [352, 240], chain: [164, 316], chainring: [218, 280], "rear-sprocket": [110, 288], pedal: [248, 338], brake: [370, 226], spokes: [110, 260],
    } as Record<string, [number, number]>,
  },
};
void GREEN;
