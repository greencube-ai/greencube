// Nature's cycles and machines drawn as scenes, not flowcharts: the water cycle over sea and
// mountains, photosynthesis in a plant, the carbon cycle, a four-stroke engine.
type Pt = [number, number];
const INK = "#4a4238";
const BLUE = "#3b83c4";
const GREEN = "#3f9a55";
const ORANGE = "#d9622b";
const RED = "#cf4a43";
const GREY = "#7d8590";
const BROWN = "#8a5a2b";

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
// A curved arrow from a to b bending through c (quadratic), head at b.
function Curve({ a, c, b, color, w = 3.5, dash }: { a: Pt; c: Pt; b: Pt; color: string; w?: number; dash?: string }) {
  return (
    <g>
      <path d={`M${a[0]},${a[1]} Q${c[0]},${c[1]} ${b[0]},${b[1]}`} fill="none" stroke={color} strokeWidth={w} strokeDasharray={dash} strokeLinecap="round" />
      {head(b, c, 13, color)}
    </g>
  );
}
// A wavy arrow going up (evaporation, transpiration, heat).
function Wavy({ x, y0, y1, color }: { x: number; y0: number; y1: number; color: string }) {
  const n = 6;
  const pts = Array.from({ length: n + 1 }, (_, i) => `${x + (i % 2 ? 6 : -6)},${y0 - ((y0 - y1 - 12) * i) / n}`);
  return (
    <g>
      <polyline points={pts.join(" ")} fill="none" stroke={color} strokeWidth={2.5} strokeLinejoin="round" />
      {head([x, y1], [x, y1 + 14], 11, color)}
    </g>
  );
}
function Sun({ c, r }: { c: Pt; r: number }) {
  return (
    <g>
      {Array.from({ length: 12 }, (_, k) => {
        const a = (k * Math.PI) / 6;
        return <line key={k} x1={c[0] + (r + 6) * Math.cos(a)} y1={c[1] + (r + 6) * Math.sin(a)} x2={c[0] + (r + 16) * Math.cos(a)} y2={c[1] + (r + 16) * Math.sin(a)} stroke="#e0a526" strokeWidth={3} strokeLinecap="round" />;
      })}
      <circle cx={c[0]} cy={c[1]} r={r} fill="#f6c945" stroke="#d99a1e" strokeWidth={2.5} />
    </g>
  );
}
function Cloud({ c, s = 1, dark = false }: { c: Pt; s?: number; dark?: boolean }) {
  const [x, y] = c;
  return (
    <path
      d={`M${x - 52 * s},${y + 14 * s} Q${x - 62 * s},${y - 6 * s} ${x - 38 * s},${y - 10 * s} Q${x - 32 * s},${y - 34 * s} ${x - 6 * s},${y - 28 * s} Q${x + 12 * s},${y - 44 * s} ${x + 32 * s},${y - 24 * s} Q${x + 60 * s},${y - 22 * s} ${x + 54 * s},${y + 2 * s} Q${x + 62 * s},${y + 18 * s} ${x + 40 * s},${y + 18 * s} L${x - 46 * s},${y + 18 * s} Q${x - 56 * s},${y + 18 * s} ${x - 52 * s},${y + 14 * s} Z`}
      fill={dark ? "#9aa6b5" : "#f4f6fa"}
      stroke={dark ? "#5d6675" : "#9aa6b5"}
      strokeWidth={2.5}
    />
  );
}
function Tree({ x, base, h = 90 }: { x: number; base: number; h?: number }) {
  return (
    <g>
      <rect x={x - 7} y={base - h * 0.45} width={14} height={h * 0.45} fill="#9b6b3c" stroke={BROWN} strokeWidth={2} />
      <circle cx={x} cy={base - h * 0.62} r={h * 0.3} fill="#6fae5a" stroke="#3f7a35" strokeWidth={2.5} />
      <circle cx={x - h * 0.2} cy={base - h * 0.48} r={h * 0.2} fill="#6fae5a" stroke="#3f7a35" strokeWidth={2.5} />
      <circle cx={x + h * 0.2} cy={base - h * 0.5} r={h * 0.21} fill="#6fae5a" stroke="#3f7a35" strokeWidth={2.5} />
    </g>
  );
}
const Formula = ({ x, y, s, color }: { x: number; y: number; s: string; color: string }) => (
  <text x={x} y={y} fontSize={15} fontWeight={700} fill={color} textAnchor="middle">{s}</text>
);

/* ---------- The water cycle ---------- */
function WaterCycle() {
  return (
    <g>
      <rect x={0} y={0} width={480} height={430} fill="#eef6fb" />
      <Sun c={[56, 58]} r={28} />
      {/* land: hills rising to a snowy mountain on the right */}
      <path d="M190,330 Q230,300 268,296 L330,206 L372,160 L410,196 L440,170 L480,214 L480,430 L190,430 Z" fill="#a7c788" stroke="#5f7f45" strokeWidth={2.5} strokeLinejoin="round" />
      <path d="M352,182 L372,160 L392,182 L382,178 L372,186 L362,178 Z" fill="#ffffff" stroke="#5f7f45" strokeWidth={1.5} />
      <rect x={190} y={372} width={290} height={58} fill="#c9a97a" />
      <path d="M190,372 H480" stroke="#8a6a3c" strokeWidth={1.5} strokeDasharray="5 4" />
      {/* sea */}
      <path d="M0,318 Q24,310 48,318 T96,318 T144,318 T192,318 L236,330 L250,430 L0,430 Z" fill="#6aaee0" stroke="#2f6f9e" strokeWidth={2.5} />
      {/* river from the mountain to the sea */}
      <path d="M380,192 Q352,240 330,262 Q300,292 262,306 Q236,318 214,328" fill="none" stroke="#4f9ad6" strokeWidth={7} strokeLinecap="round" />
      <Tree x={292} base={300} h={70} />
      <Cloud c={[200, 92]} s={0.9} />
      <Cloud c={[392, 84]} s={1} dark />
      {[360, 378, 396, 414].map((x, i) => (
        <line key={x} x1={x} y1={110 + (i % 2) * 6} x2={x - 8} y2={142 + (i % 2) * 6} stroke={BLUE} strokeWidth={2.5} strokeLinecap="round" />
      ))}
      {[60, 110, 160].map((x) => (
        <Wavy key={x} x={x} y0={304} y1={196} color={ORANGE} />
      ))}
      <Wavy x={292} y0={232} y1={170} color={GREEN} />
      <Curve a={[150, 160]} c={[150, 110]} b={[176, 102]} color={GREY} />
      <Curve a={[260, 78]} c={[300, 60]} b={[330, 70]} color={GREY} />
      <Curve a={[300, 270]} c={[262, 300]} b={[228, 318]} color={BLUE} />
      <Curve a={[430, 392]} c={[330, 410]} b={[250, 396]} color={BLUE} dash="6 5" />
    </g>
  );
}

/* ---------- Photosynthesis in a plant ---------- */
function Photosynthesis() {
  const leaf = (x: number, y: number, a: number, s = 1) => (
    <g transform={`translate(${x} ${y}) rotate(${a}) scale(${s})`}>
      <path d="M0,0 Q40,-30 92,0 Q40,30 0,0 Z" fill="#6fbf5a" stroke="#3f7a35" strokeWidth={2.5} />
      <path d="M4,0 H86" stroke="#3f7a35" strokeWidth={1.5} />
    </g>
  );
  return (
    <g>
      <Sun c={[62, 62]} r={30} />
      <rect x={20} y={330} width={440} height={95} fill="#b48a5a" />
      <path d="M20,330 H460" stroke="#7a5426" strokeWidth={2.5} />
      {/* roots */}
      <path d="M240,330 Q236,360 214,392 M240,330 Q246,366 270,398 M240,334 Q240,370 242,410 M226,360 Q206,368 196,364 M252,372 Q272,376 284,370" fill="none" stroke="#e9d9b5" strokeWidth={3} strokeLinecap="round" />
      {/* stem and leaves */}
      <path d="M240,330 C238,270 244,210 240,140" fill="none" stroke="#3f7a35" strokeWidth={7} strokeLinecap="round" />
      {leaf(240, 272, -28)}
      {leaf(240, 230, 206, 0.95)}
      {leaf(240, 182, -36, 0.9)}
      {leaf(240, 152, 214, 0.8)}
      {/* sunlight to the leaf */}
      <path d="M96,92 L268,232" stroke="#e0a526" strokeWidth={4} strokeDasharray="10 6" />
      {head([272, 236], [96, 92], 15, "#e0a526")}
      {/* CO2 in, O2 out, water up, sugar made */}
      <Curve a={[40, 246]} c={[110, 236]} b={[176, 252]} color={GREY} w={4} />
      <Formula x={64} y={232} s="CO₂" color={GREY} />
      <Curve a={[330, 222]} c={[380, 200]} b={[438, 212]} color={BLUE} w={4} />
      <Formula x={420} y={192} s="O₂" color={BLUE} />
      <path d="M252,392 C254,340 252,300 250,262" fill="none" stroke={BLUE} strokeWidth={3.5} strokeDasharray="6 5" />
      {head([250, 256], [251, 290], 12, BLUE)}
      <Formula x={300} y={358} s="H₂O" color={BLUE} />
      <path d="M228,206 C226,250 228,290 230,318" fill="none" stroke={ORANGE} strokeWidth={3.5} strokeDasharray="6 5" />
      {head([230, 322], [229, 290], 12, ORANGE)}
    </g>
  );
}

/* ---------- The carbon cycle ---------- */
function CarbonCycle() {
  return (
    <g>
      <rect x={0} y={0} width={480} height={430} fill="#f3f7fb" />
      <path d="M20,26 H460 Q476,26 476,42 V78 Q476,94 460,94 H20 Q4,94 4,78 V42 Q4,26 20,26 Z" fill="#dfe7ef" stroke="#9aa6b5" strokeWidth={2} />
      <Formula x={240} y={66} s="CO₂" color={GREY} />
      <rect x={0} y={300} width={480} height={50} fill="#a7c788" />
      <rect x={0} y={350} width={480} height={34} fill="#b48a5a" />
      <rect x={0} y={384} width={480} height={46} fill="#4a4238" />
      <path d="M30,404 Q60,394 90,404 T150,404 M220,410 Q250,400 280,410" stroke="#8c8878" strokeWidth={3} fill="none" />
      <Tree x={78} base={300} h={120} />
      {/* a sheep: body, head, legs */}
      <g>
        <ellipse cx={196} cy={268} rx={36} ry={22} fill="#f4f1ea" stroke={INK} strokeWidth={2.5} />
        <ellipse cx={236} cy={258} rx={13} ry={10} fill="#4a4238" />
        {[176, 188, 204, 216].map((x) => (
          <line key={x} x1={x} y1={286} x2={x} y2={300} stroke={INK} strokeWidth={4} />
        ))}
      </g>
      {/* decomposers: two mushrooms */}
      {[288, 312].map((x, i) => (
        <g key={x}>
          <rect x={x - 4} y={290 - i * 4} width={8} height={14 + i * 4} fill="#f1e6cf" stroke={BROWN} strokeWidth={1.5} />
          <path d={`M${x - 16},${292 - i * 4} Q${x},${270 - i * 6} ${x + 16},${292 - i * 4} Z`} fill="#c9714d" stroke={BROWN} strokeWidth={1.5} />
        </g>
      ))}
      {/* a factory burning fossil fuel */}
      <g>
        <rect x={378} y={236} width={78} height={64} fill="#b9a98c" stroke={INK} strokeWidth={2.5} />
        <rect x={396} y={184} width={16} height={52} fill="#8c8878" stroke={INK} strokeWidth={2} />
        <rect x={426} y={198} width={14} height={38} fill="#8c8878" stroke={INK} strokeWidth={2} />
        <circle cx={404} cy={170} r={10} fill="#c9ced6" />
        <circle cx={414} cy={156} r={13} fill="#c9ced6" />
      </g>
      <Curve a={[60, 100]} c={[46, 140]} b={[58, 176]} color={GREEN} w={4} />
      <Curve a={[104, 176]} c={[118, 136]} b={[104, 100]} color={GREY} w={4} />
      <Curve a={[124, 252]} c={[146, 236]} b={[158, 252]} color={BROWN} w={3.5} />
      <Curve a={[204, 240]} c={[214, 170]} b={[200, 100]} color={GREY} w={4} />
      <Curve a={[132, 300]} c={[210, 330]} b={[276, 306]} color={BROWN} w={3} dash="6 5" />
      <Curve a={[300, 262]} c={[316, 180]} b={[300, 100]} color={GREY} w={4} />
      <Curve a={[130, 380]} c={[300, 372]} b={[398, 304]} color={INK} w={3} dash="6 5" />
      <Curve a={[420, 144]} c={[424, 120]} b={[416, 100]} color={RED} w={4} />
    </g>
  );
}

/* ---------- A four-stroke petrol engine, its four strokes in order ---------- */
const FE = { xs: [62, 182, 302, 422], top: 96, bore: 72, bottom: 268, crankY: 336, crankR: 24 };
function Stroke({ x, k }: { x: number; k: number }) {
  const half = FE.bore / 2;
  // The piston travels twice the crank radius, so the rod keeps its length.
  const pistonTop = k === 0 || k === 2 ? 200 : 200 - 2 * FE.crankR;
  const pin = k === 0 || k === 2 ? [x, FE.crankY + FE.crankR] : [x, FE.crankY - FE.crankR];
  const inletOpen = k === 0, exhaustOpen = k === 3;
  const valve = (vx: number, open: boolean) => (
    <g>
      <line x1={vx} y1={FE.top - 34} x2={vx} y2={FE.top + (open ? 12 : 2)} stroke={INK} strokeWidth={3} />
      <path d={`M${vx - 11},${FE.top + (open ? 12 : 2)} H${vx + 11} L${vx + 6},${FE.top + (open ? 6 : -4)} H${vx - 6} Z`} fill="#8c8878" stroke={INK} strokeWidth={1.5} />
    </g>
  );
  return (
    <g>
      {/* gas in the cylinder */}
      <rect x={x - half} y={FE.top} width={FE.bore} height={pistonTop - FE.top} fill={k === 0 ? "#cfe6f2" : k === 1 ? "#a9cde6" : k === 2 ? "#f5c26b" : "#c9ced6"} />
      <path d={`M${x - half - 8},${FE.top - 10} V${FE.bottom} M${x + half + 8},${FE.top - 10} V${FE.bottom}`} stroke={INK} strokeWidth={8} />
      <path d={`M${x - half - 12},${FE.top - 2} H${x - 18} M${x + 18},${FE.top - 2} H${x + half + 12}`} stroke={INK} strokeWidth={5} />
      {valve(x - 22, inletOpen)}
      {valve(x + 22, exhaustOpen)}
      <rect x={x - 4} y={FE.top - 30} width={8} height={26} fill="#d6a23a" stroke={INK} strokeWidth={1.5} />
      {k === 2 && <polygon points={`${x},${FE.top + 2} ${x + 8},${FE.top + 14} ${x + 2},${FE.top + 12} ${x + 6},${FE.top + 26} ${x - 6},${FE.top + 10} ${x},${FE.top + 12}`} fill="#f4d35e" stroke="#c9a227" strokeWidth={1} />}
      <rect x={x - half + 2} y={pistonTop} width={FE.bore - 4} height={34} rx={4} fill="#b8c0cc" stroke="#5d6675" strokeWidth={2.5} />
      <line x1={x} y1={pistonTop + 20} x2={pin[0]} y2={pin[1]} stroke="#5d6675" strokeWidth={7} strokeLinecap="round" />
      <circle cx={x} cy={FE.crankY} r={FE.crankR + 8} fill="none" stroke="#5d6675" strokeWidth={2} strokeDasharray="4 4" />
      <circle cx={x} cy={FE.crankY} r={8} fill="#5d6675" />
      <line x1={x} y1={FE.crankY} x2={pin[0]} y2={pin[1]} stroke="#5d6675" strokeWidth={6} />
      <circle cx={pin[0]} cy={pin[1]} r={5} fill="#ffffff" stroke="#5d6675" strokeWidth={2} />
      {k === 0 && <path d={`M${x - 46},${FE.top - 24} Q${x - 26},${FE.top - 22} ${x - 24},${FE.top + 24}`} fill="none" stroke={BLUE} strokeWidth={3} />}
      {k === 0 && head([x - 24, FE.top + 28], [x - 25, FE.top + 10], 10, BLUE)}
      {k === 3 && <path d={`M${x + 24},${FE.top + 22} Q${x + 26},${FE.top - 20} ${x + 46},${FE.top - 26}`} fill="none" stroke={GREY} strokeWidth={3} />}
      {k === 3 && head([x + 50, FE.top - 27], [x + 36, FE.top - 24], 10, GREY)}
      {/* which way the piston moves */}
      <path d={`M${x + half + 22},${k === 0 || k === 2 ? 150 : 230} V${k === 0 || k === 2 ? 222 : 158}`} stroke={RED} strokeWidth={3} />
      {head([x + half + 22, k === 0 || k === 2 ? 228 : 152], [x + half + 22, k === 0 || k === 2 ? 200 : 180], 10, RED)}
      <circle cx={x - half - 2} cy={FE.top - 52} r={11} fill="#3d5a80" />
      <text x={x - half - 2} y={FE.top - 47.5} textAnchor="middle" fontSize={13} fontWeight={700} fill="#ffffff">{k + 1}</text>
    </g>
  );
}
function FourStrokeEngine() {
  return (
    <g>
      {FE.xs.map((x, k) => (
        <Stroke key={k} x={x} k={k} />
      ))}
    </g>
  );
}

export const DRAWINGS = {
  "water-cycle": {
    draw: WaterCycle,
    anchors: {
      sun: [56, 58], evaporation: [110, 250], condensation: [200, 100], precipitation: [388, 130], transpiration: [292, 200], "surface-runoff": [300, 280], infiltration: [340, 404], groundwater: [420, 400],
      ocean: [90, 380], snow: [372, 172],
    } as Record<string, [number, number]>,
  },
  photosynthesis: {
    draw: Photosynthesis,
    anchors: {
      sunlight: [180, 160], leaf: [300, 262], "carbon-dioxide": [110, 240], oxygen: [384, 205], water: [252, 380], glucose: [229, 300], roots: [212, 390], stem: [241, 210],
    } as Record<string, [number, number]>,
  },
  "carbon-cycle": {
    draw: CarbonCycle,
    anchors: {
      atmosphere: [330, 60], photosynthesis: [48, 140], "plant-respiration": [116, 136], feeding: [146, 240], "animal-respiration": [212, 170], "death-and-decay": [210, 322], decomposers: [312, 284],
      "decomposer-respiration": [314, 180], "fossil-fuels": [60, 404], combustion: [422, 124],
    } as Record<string, [number, number]>,
  },
  "four-stroke-engine": {
    draw: FourStrokeEngine,
    anchors: {
      intake: [FE.xs[0], 180], compression: [FE.xs[1], 116], power: [FE.xs[2], 180], exhaust: [FE.xs[3], 116],
      piston: [FE.xs[1] + 20, 168], cylinder: [FE.xs[0] - FE.bore / 2 - 8, 240], "inlet-valve": [FE.xs[0] - 22, FE.top + 8], "exhaust-valve": [FE.xs[3] + 22, FE.top + 8], "spark-plug": [FE.xs[2], FE.top - 24],
      "connecting-rod": [FE.xs[2] + 2, 300], crankshaft: [FE.xs[3], FE.crankY],
    } as Record<string, [number, number]>,
    key: ["intake", "compression", "power", "exhaust"],
  },
};
