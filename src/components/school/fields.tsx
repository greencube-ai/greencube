// Figures for the other school fields: geography (an earthquake, coastal landforms), music
// (a piano keyboard, notes on the treble staff), computing (the parts of a computer) and
// maths (the net of a cube). Note names and words are labels, so they come in each language.
type Pt = [number, number];
const INK = "#4a4238";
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
function Arrow({ a, b, color, w = 3, size = 13 }: { a: Pt; b: Pt; color: string; w?: number; size?: number }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const e: Pt = [b[0] - ((b[0] - a[0]) / l) * size * 0.8, b[1] - ((b[1] - a[1]) / l) * size * 0.8];
  return (
    <g>
      <line x1={a[0]} y1={a[1]} x2={e[0]} y2={e[1]} stroke={color} strokeWidth={w} />
      {head(b, a, size, color)}
    </g>
  );
}

/* ---------- An earthquake: the focus underground, the epicentre above it, waves spreading out ---------- */
const EQ = { surface: 130, focus: [228, 300] as Pt, fault: [[180, 130], [276, 410]] as Pt[] };
function Earthquake() {
  const [f0, f1] = EQ.fault;
  const t = (EQ.focus[1] - f0[1]) / (f1[1] - f0[1]);
  const fx = f0[0] + (f1[0] - f0[0]) * t;
  const epi: Pt = [fx, EQ.surface];
  return (
    <g>
      <defs>
        <clipPath id="greencubeQuakeGround">
          <rect x={10} y={EQ.surface} width={470} height={290} />
        </clipPath>
      </defs>
      <rect x={10} y={EQ.surface} width={470} height={290} fill="#d8b98a" stroke={INK} strokeWidth={2.5} />
      {[180, 240, 300, 360].map((y) => (
        <path key={y} d={`M10,${y} Q120,${y - 10} 240,${y} T480,${y}`} fill="none" stroke="#b39064" strokeWidth={1.5} />
      ))}
      <g clipPath="url(#greencubeQuakeGround)">
        {[34, 70, 110, 154].map((r) => (
          <circle key={r} cx={fx} cy={EQ.focus[1]} r={r} fill="none" stroke={RED} strokeWidth={2} strokeOpacity={0.8 - r / 300} strokeDasharray="7 6" />
        ))}
      </g>
      <line x1={f0[0]} y1={f0[1]} x2={f1[0]} y2={f1[1]} stroke={INK} strokeWidth={4} />
      <Arrow a={[120, 370]} b={[60, 370]} color={INK} />
      <Arrow a={[360, 370]} b={[420, 370]} color={INK} />
      <polygon points={Array.from({ length: 10 }, (_, k) => { const r = k % 2 ? 6 : 15; const a = (k * Math.PI) / 5 - Math.PI / 2; return `${fx + r * Math.cos(a)},${EQ.focus[1] + r * Math.sin(a)}`; }).join(" ")} fill="#f4d35e" stroke={RED} strokeWidth={2} />
      {/* the surface: a house shaking near the epicentre */}
      <g transform={`rotate(-6 ${epi[0] + 120} ${EQ.surface})`}>
        <rect x={epi[0] + 100} y={EQ.surface - 42} width={44} height={42} fill="#f4efe4" stroke={INK} strokeWidth={2} />
        <path d={`M${epi[0] + 94},${EQ.surface - 40} L${epi[0] + 122},${EQ.surface - 64} L${epi[0] + 150},${EQ.surface - 40} Z`} fill="#c9714d" stroke={INK} strokeWidth={2} />
      </g>
      <path d={`M${epi[0] + 84},${EQ.surface - 30} q-6,-8 0,-16 M${epi[0] + 160},${EQ.surface - 30} q6,-8 0,-16`} fill="none" stroke={GREY} strokeWidth={2} />
      <path d={`M${epi[0]},${EQ.surface - 4} V${EQ.surface - 46}`} stroke={RED} strokeWidth={2} strokeDasharray="4 4" />
      <circle cx={epi[0]} cy={EQ.surface} r={7} fill={RED} />
      <line x1={fx} y1={EQ.focus[1] - 18} x2={epi[0]} y2={EQ.surface + 8} stroke={RED} strokeWidth={1.5} strokeDasharray="3 5" />
    </g>
  );
}
const eqEpicentreX = EQ.fault[0][0] + (EQ.fault[1][0] - EQ.fault[0][0]) * ((EQ.focus[1] - EQ.fault[0][1]) / (EQ.fault[1][1] - EQ.fault[0][1]));

/* ---------- Coastal landforms: a headland worn into a cave, an arch, a stack and a stump ---------- */
function Coast() {
  const sea = 300;
  return (
    <g>
      <rect x={0} y={0} width={480} height={sea} fill="#eef6fb" />
      {/* the headland, seen from the sea: cliff with a crack, a cave and an arch */}
      <path d={`M0,${sea} V96 Q60,84 120,92 L250,100 L258,${sea} Z`} fill="#c8a678" stroke="#7a5a32" strokeWidth={3} strokeLinejoin="round" />
      <path d="M0,96 Q60,84 120,92 L250,100 L250,108 Q120,100 0,104 Z" fill="#8fb36b" />
      <path d="M46,110 L52,160 L44,200" fill="none" stroke="#5a4024" strokeWidth={2.5} />
      <path d={`M88,${sea} V232 Q108,196 128,232 V${sea} Z`} fill="#5a4024" />
      <path d={`M176,${sea} V208 Q206,150 236,208 V${sea} Z`} fill="#eef6fb" stroke="#7a5a32" strokeWidth={2.5} />
      {/* the stack and the stump, cut off from the headland */}
      <path d={`M300,${sea} L304,128 Q318,116 334,126 L340,${sea} Z`} fill="#c8a678" stroke="#7a5a32" strokeWidth={3} strokeLinejoin="round" />
      <path d={`M396,${sea} L400,252 Q414,242 428,252 L432,${sea} Z`} fill="#c8a678" stroke="#7a5a32" strokeWidth={3} strokeLinejoin="round" />
      {/* the notch the waves cut at the foot of the cliff */}
      <path d={`M0,${sea - 14} Q30,${sea - 30} 60,${sea - 14}`} fill="#7a5a32" />
      <rect x={0} y={sea} width={480} height={130} fill="#6aaee0" />
      {[sea + 26, sea + 62, sea + 98].map((y, i) => (
        <path key={y} d={`M${-20 + i * 14},${y} q20,-12 40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0 t40,0`} fill="none" stroke="#ffffff" strokeWidth={2.5} />
      ))}
      <Arrow a={[460, sea + 44]} b={[380, sea + 44]} color={BLUE} w={4} size={15} />
    </g>
  );
}

/* ---------- A piano keyboard: one octave from middle C ---------- */
const PK = { x0: 16, w: 56, top: 110, h: 220, bw: 32, bh: 136 };
const WHITE = ["c", "d", "e", "f", "g", "a", "b", "c2"];
const BLACK: [string, number][] = [["c-sharp", 0], ["d-sharp", 1], ["f-sharp", 3], ["g-sharp", 4], ["a-sharp", 5]];
const pkWhite = (i: number) => PK.x0 + i * PK.w + PK.w / 2;
const pkBlack = (after: number) => PK.x0 + (after + 1) * PK.w;
function Piano() {
  return (
    <g>
      {WHITE.map((k, i) => (
        <rect key={k} x={PK.x0 + i * PK.w} y={PK.top} width={PK.w} height={PK.h} rx={4} fill={i === 0 ? "#fff1c9" : "#ffffff"} stroke={INK} strokeWidth={2.5} />
      ))}
      {BLACK.map(([k, after]) => (
        <rect key={k} x={pkBlack(after) - PK.bw / 2} y={PK.top} width={PK.bw} height={PK.bh} rx={3} fill="#2b2620" stroke="#000" strokeWidth={1.5} />
      ))}
      {WHITE.map((k, i) => (
        <circle key={k} cx={pkWhite(i)} cy={PK.top + PK.h - 26} r={5} fill={i === 0 ? "#d9a21e" : "#c9c2b4"} />
      ))}
      <path d={`M${pkWhite(0)},${PK.top - 18} V${PK.top - 30} H${pkWhite(7)} V${PK.top - 18}`} fill="none" stroke={BLUE} strokeWidth={2.5} />
    </g>
  );
}

/* ---------- Notes on the treble staff ---------- */
const MS = { x0: 20, x1: 470, top: 150, gap: 20 };
// Steps above the bottom line (E4 = 0): E F G A B C D E F.
const NOTES = ["e4", "f4", "g4", "a4", "b4", "c5", "d5", "e5", "f5"];
const msY = (step: number) => MS.top + 4 * MS.gap - (step * MS.gap) / 2;
const msX = (i: number) => 150 + i * 36;
function Staff() {
  return (
    <g>
      {[0, 1, 2, 3, 4].map((i) => (
        <line key={i} x1={MS.x0} y1={MS.top + i * MS.gap} x2={MS.x1} y2={MS.top + i * MS.gap} stroke={INK} strokeWidth={1.8} />
      ))}
      <line x1={MS.x1} y1={MS.top} x2={MS.x1} y2={MS.top + 4 * MS.gap} stroke={INK} strokeWidth={2.5} />
      <line x1={MS.x0} y1={MS.top} x2={MS.x0} y2={MS.top + 4 * MS.gap} stroke={INK} strokeWidth={1.8} />
      <text x={30} y={MS.top + 4 * MS.gap + 20} fontSize={118} fill={INK}>𝄞</text>
      <text x={104} y={MS.top + 38} fontSize={36} fontWeight={700} fill={INK} textAnchor="middle">4</text>
      <text x={104} y={MS.top + 78} fontSize={36} fontWeight={700} fill={INK} textAnchor="middle">4</text>
      {NOTES.map((n, i) => {
        const x = msX(i), y = msY(i);
        const up = i < 4;
        return (
          <g key={n}>
            <ellipse cx={x} cy={y} rx={11} ry={8} transform={`rotate(-20 ${x} ${y})`} fill={INK} />
            <line x1={up ? x + 10 : x - 10} y1={y} x2={up ? x + 10 : x - 10} y2={up ? y - 58 : y + 58} stroke={INK} strokeWidth={2} />
          </g>
        );
      })}
      <line x1={msX(9) - 6} y1={MS.top} x2={msX(9) - 6} y2={MS.top + 4 * MS.gap} stroke={INK} strokeWidth={1.8} />
    </g>
  );
}

/* ---------- The parts of a computer: input, the processor and memory, storage, output ---------- */
function ComputerParts() {
  const box = (x: number, y: number, w: number, h: number, fill: string) => <rect x={x} y={y} width={w} height={h} rx={10} fill={fill} stroke={INK} strokeWidth={2.5} />;
  return (
    <g>
      {/* keyboard and mouse (input) */}
      {box(14, 168, 96, 92, "#eef1f5")}
      <rect x={24} y={192} width={64} height={28} rx={3} fill="#c9ced6" stroke={INK} strokeWidth={1.5} />
      {Array.from({ length: 12 }, (_, i) => (
        <rect key={i} x={27 + (i % 6) * 10} y={195 + Math.floor(i / 6) * 12} width={8} height={9} rx={1.5} fill="#ffffff" />
      ))}
      <ellipse cx={98} cy={236} rx={7} ry={11} fill="#c9ced6" stroke={INK} strokeWidth={1.5} />
      {/* the processor: control unit, arithmetic unit, registers */}
      {box(160, 130, 160, 170, "#dfeee0")}
      <rect x={176} y={146} width={128} height={40} rx={6} fill="#ffffff" stroke={INK} strokeWidth={1.5} />
      <rect x={176} y={196} width={128} height={40} rx={6} fill="#ffffff" stroke={INK} strokeWidth={1.5} />
      <rect x={176} y={246} width={128} height={40} rx={6} fill="#ffffff" stroke={INK} strokeWidth={1.5} />
      <rect x={220} y={152} width={40} height={28} rx={3} fill="#5d6675" />
      {[0, 1, 2, 3].map((i) => (
        <rect key={i} x={186 + i * 28} y={258} width={22} height={16} rx={2} fill="#9aa4b4" />
      ))}
      <path d="M212,216 L226,206 L240,216 L254,206 L268,216" fill="none" stroke={INK} strokeWidth={2} />
      {/* memory (RAM) above, storage below */}
      {box(176, 26, 128, 66, "#fff4c2")}
      <rect x={190} y={44} width={100} height={30} rx={3} fill="#2f7d4a" />
      {[0, 1, 2, 3].map((i) => (
        <rect key={i} x={196 + i * 24} y={50} width={16} height={18} fill="#1d1d1d" />
      ))}
      {box(176, 334, 128, 74, "#f1e3f7")}
      <circle cx={240} cy={371} r={24} fill="#c9ced6" stroke={INK} strokeWidth={2} />
      <circle cx={240} cy={371} r={5} fill={INK} />
      {/* a monitor (output) */}
      {box(370, 162, 100, 104, "#eef1f5")}
      <rect x={382} y={176} width={76} height={52} rx={3} fill="#bcd6ee" stroke={INK} strokeWidth={1.5} />
      <path d="M412,228 V242 H404 M428,228 V242 H436 M400,246 H440" stroke={INK} strokeWidth={2.5} fill="none" />
      <Arrow a={[112, 214]} b={[156, 214]} color={BLUE} />
      <Arrow a={[324, 214]} b={[366, 214]} color={BLUE} />
      <Arrow a={[226, 96]} b={[226, 126]} color={GREY} />
      <Arrow a={[254, 126]} b={[254, 96]} color={GREY} />
      <Arrow a={[226, 304]} b={[226, 330]} color={GREY} />
      <Arrow a={[254, 330]} b={[254, 304]} color={GREY} />
    </g>
  );
}

/* ---------- The net of a cube and the cube it folds into ---------- */
const CN = { s: 66, x0: 30, y0: 80 };
// The cross: a column of four (top, front, bottom, back) with left and right beside the front.
const CN_FACES: [string, number, number, string][] = [["top", 1, 0, "#f6d57a"], ["left", 0, 1, "#9fd0a4"], ["front", 1, 1, "#8fc3e6"], ["right", 2, 1, "#f2a7a0"], ["bottom", 1, 2, "#c9b6e6"], ["back", 1, 3, "#f5c26b"]];
const cnAt = (c: number, r: number): Pt => [CN.x0 + c * CN.s + CN.s / 2, CN.y0 + r * CN.s + CN.s / 2];
function CubeNet() {
  const { s } = CN;
  const iso = (x: number, y: number, z: number): Pt => [356 + (x - y) * 52, 210 + (x + y) * 30 - z * 60];
  const face = (pts: Pt[], fill: string) => <polygon points={pts.map((p) => p.join(",")).join(" ")} fill={fill} stroke={INK} strokeWidth={2.5} strokeLinejoin="round" />;
  return (
    <g>
      {CN_FACES.map(([k, c, r, fill]) => (
        <rect key={k} x={CN.x0 + c * s} y={CN.y0 + r * s} width={s} height={s} fill={fill} stroke={INK} strokeWidth={2.5} />
      ))}
      {[[1, 1, 2, 1], [1, 2, 2, 2], [1, 3, 2, 3], [1, 1, 1, 2], [2, 1, 2, 2]].map(([c0, r0, c1, r1], i) => (
        <line key={i} x1={CN.x0 + c0 * s} y1={CN.y0 + r0 * s} x2={CN.x0 + c1 * s} y2={CN.y0 + r1 * s} stroke="#ffffff" strokeWidth={2.5} strokeDasharray="6 5" />
      ))}
      <Arrow a={[250, 220]} b={[290, 220]} color={GREY} />
      {face([iso(0, 0, 1), iso(1, 0, 1), iso(1, 1, 1), iso(0, 1, 1)], "#f6d57a")}
      {face([iso(0, 1, 1), iso(1, 1, 1), iso(1, 1, 0), iso(0, 1, 0)], "#8fc3e6")}
      {face([iso(1, 0, 1), iso(1, 1, 1), iso(1, 1, 0), iso(1, 0, 0)], "#f2a7a0")}
    </g>
  );
}

export const DRAWINGS = {
  earthquake: {
    draw: Earthquake,
    anchors: { focus: [eqEpicentreX, EQ.focus[1]], epicentre: [eqEpicentreX, EQ.surface], "seismic-waves": [eqEpicentreX + 110, EQ.focus[1] + 10], fault: [EQ.fault[0][0] + 20, 190], "plates-move": [80, 370], surface: [60, EQ.surface], "shaking-house": [eqEpicentreX + 122, EQ.surface - 30] } as Record<string, [number, number]>,
  },
  "coastal-landforms": {
    draw: Coast,
    anchors: { headland: [40, 140], crack: [50, 160], cave: [108, 262], arch: [206, 190], stack: [320, 200], stump: [414, 270], "wave-cut-notch": [30, 290], waves: [420, 344], "cliff-top": [150, 96] } as Record<string, [number, number]>,
  },
  piano: {
    draw: Piano,
    anchors: {
      ...Object.fromEntries(WHITE.map((k, i) => [k, [pkWhite(i), PK.top + PK.h - 26]])),
      ...Object.fromEntries(BLACK.map(([k, after]) => [k, [pkBlack(after), PK.top + 90]])),
      octave: [pkWhite(3.5), PK.top - 30],
    } as Record<string, [number, number]>,
  },
  "music-staff": {
    draw: Staff,
    anchors: { ...Object.fromEntries(NOTES.map((n, i) => [n, [msX(i), msY(i)]])), staff: [MS.x1 - 20, MS.top + 2 * MS.gap], "treble-clef": [60, MS.top + 40], "time-signature": [104, MS.top + 20], "bar-line": [msX(9) - 6, MS.top + 4 * MS.gap] } as Record<string, [number, number]>,
  },
  "computer-parts": {
    draw: ComputerParts,
    anchors: { input: [56, 206], cpu: [240, 136], "control-unit": [290, 166], alu: [288, 216], registers: [292, 266], memory: [290, 59], storage: [264, 371], output: [420, 202], bus: [254, 112] } as Record<string, [number, number]>,
  },
  "cube-net": {
    draw: CubeNet,
    anchors: { ...Object.fromEntries(CN_FACES.map(([k, c, r]) => [k, cnAt(c, r)])), "fold-line": [CN.x0 + 1.5 * CN.s, CN.y0 + 2 * CN.s], "folded-cube": [356, 240] } as Record<string, [number, number]>,
  },
};
