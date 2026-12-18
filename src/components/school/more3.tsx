// An AC generator, the parts of a guitar, a compass rose and fractions as shaded circles.
// Letters for directions and fraction names are labels, so they change with the language.
type Pt = [number, number];
const INK = "#4a4238";
const RED = "#cf4a43";
const BLUE = "#3b83c4";
const GREY = "#7d8590";
const VIOLET = "#8a5fd0";

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}

/* ---------- An AC generator: turning the coil in the field makes a current ---------- */
function Generator() {
  return (
    <g>
      <rect x={28} y={110} width={80} height={160} rx={6} fill="#e0736b" stroke="#9c3a33" strokeWidth={3} />
      <rect x={312} y={110} width={80} height={160} rx={6} fill="#7fa8d6" stroke="#2f5d8c" strokeWidth={3} />
      <text x={68} y={202} fontSize={32} fontWeight={700} textAnchor="middle" fill="#ffffff">N</text>
      <text x={352} y={202} fontSize={32} fontWeight={700} textAnchor="middle" fill="#ffffff">S</text>
      {[140, 190, 240].map((y) => (
        <g key={y}>
          <line x1={112} y1={y} x2={308} y2={y} stroke={GREY} strokeWidth={1.3} strokeDasharray="6 6" />
          {head([300, y], [280, y], 9, GREY)}
        </g>
      ))}
      <path d="M150,252 L150,158 L270,138 L270,232" fill="none" stroke="#b5651d" strokeWidth={6} strokeLinejoin="round" />
      <path d="M150,252 L196,300 M270,232 L224,316" fill="none" stroke="#b5651d" strokeWidth={4} />
      {/* two whole slip rings on the axle */}
      <ellipse cx={210} cy={300} rx={22} ry={8} fill="none" stroke="#d6a23a" strokeWidth={6} />
      <ellipse cx={210} cy={318} rx={22} ry={8} fill="none" stroke="#d6a23a" strokeWidth={6} />
      <line x1={210} y1={286} x2={210} y2={352} stroke="#5d6675" strokeWidth={5} />
      <rect x={236} y={294} width={18} height={10} fill="#555" />
      <rect x={236} y={312} width={18} height={10} fill="#555" />
      <path d="M254,299 H420 V250 M254,317 H440 V250" fill="none" stroke={INK} strokeWidth={2.5} />
      <circle cx={430} cy={226} r={24} fill="#fff4c2" stroke={INK} strokeWidth={2.5} />
      <path d="M414,210 L446,242 M446,210 L414,242" stroke={INK} strokeWidth={2.5} />
      {/* turning handle */}
      <path d="M210,352 V384 H170 V404" fill="none" stroke="#8a5a2b" strokeWidth={7} strokeLinecap="round" strokeLinejoin="round" />
      <path d="M150,96 Q210,66 270,88" fill="none" stroke={VIOLET} strokeWidth={3} />
      {head([274, 91], [252, 80], 13, VIOLET)}
      {/* the output: a sine wave */}
      <path d={`M330,330 ${Array.from({ length: 41 }, (_, i) => `L${330 + i * 3.5},${360 - 22 * Math.sin((i / 40) * 4 * Math.PI)}`).join(" ")}`} fill="none" stroke={BLUE} strokeWidth={2.5} />
      <line x1={330} y1={360} x2={474} y2={360} stroke={GREY} strokeWidth={1.2} />
    </g>
  );
}

/* ---------- The parts of an acoustic guitar ---------- */
function Guitar() {
  const strings = [0, 1, 2, 3, 4, 5].map((i) => 227 + i * 4.4);
  return (
    <g transform="translate(119 47) scale(0.78)">
    <g transform="rotate(-90 240 215)">
      {/* body (drawn upright, turned to lie across the page) */}
      <path d="M232,250 C150,250 140,330 176,370 C130,420 150,500 230,505 L250,505 C330,500 350,420 304,370 C340,330 330,250 248,250 Z" transform="translate(0 -40) scale(1 0.9)" fill="#e2a65d" stroke="#8a5a2b" strokeWidth={3} />
      <circle cx={240} cy={330} r={30} fill="#3d2a1a" />
      <circle cx={240} cy={330} r={36} fill="none" stroke="#8a5a2b" strokeWidth={2} />
      <rect x={214} y={378} width={52} height={12} rx={3} fill="#5a3a1e" />
      <rect x={218} y={-60} width={44} height={330} fill="#6b4524" stroke="#3d2a1a" strokeWidth={2} />
      {Array.from({ length: 12 }, (_, i) => -40 + i * 26).map((y) => (
        <line key={y} x1={218} y1={y} x2={262} y2={y} stroke="#cfcfcf" strokeWidth={2} />
      ))}
      <rect x={216} y={-64} width={48} height={6} fill="#f1e6cf" />
      <path d="M212,-64 L208,-150 Q240,-162 272,-150 L268,-64 Z" fill="#8a5a2b" stroke="#3d2a1a" strokeWidth={2} />
      {[0, 1, 2].map((i) => (
        <g key={i}>
          <circle cx={198} cy={-128 + i * 24} r={7} fill="#cfcfcf" stroke={INK} strokeWidth={1.5} />
          <circle cx={282} cy={-128 + i * 24} r={7} fill="#cfcfcf" stroke={INK} strokeWidth={1.5} />
        </g>
      ))}
      {strings.map((x, i) => (
        <line key={i} x1={x + 2} y1={-64} x2={x + 2} y2={384} stroke="#f4f1ea" strokeWidth={1 + i * 0.25} />
      ))}
    </g>
    </g>
  );
}
// The guitar is drawn upright, turned 90° to the left and scaled to fit: (x, y) lands at
// ((y + 25) * 0.78 + 119, (455 - x) * 0.78 + 47).
const gt = (x: number, y: number): [number, number] => [(y + 25) * 0.78 + 119, (455 - x) * 0.78 + 47];

/* ---------- A compass rose ---------- */
const CR = { c: [240, 215] as Pt, big: 150, small: 92, inner: 26 };
const crAt = (deg: number, r: number): [number, number] => [CR.c[0] + r * Math.sin((deg * Math.PI) / 180), CR.c[1] - r * Math.cos((deg * Math.PI) / 180)];
function CompassRose() {
  const point = (deg: number, r: number, light: string, dark: string) => {
    const tip = crAt(deg, r), l = crAt(deg - 45, CR.inner), rr = crAt(deg + 45, CR.inner);
    return (
      <g key={deg}>
        <polygon points={`${CR.c[0]},${CR.c[1]} ${tip[0]},${tip[1]} ${l[0]},${l[1]}`} fill={light} stroke={INK} strokeWidth={1.5} />
        <polygon points={`${CR.c[0]},${CR.c[1]} ${tip[0]},${tip[1]} ${rr[0]},${rr[1]}`} fill={dark} stroke={INK} strokeWidth={1.5} />
      </g>
    );
  };
  return (
    <g>
      <circle cx={CR.c[0]} cy={CR.c[1]} r={CR.big + 14} fill="#f7f1e3" stroke={INK} strokeWidth={2} />
      <circle cx={CR.c[0]} cy={CR.c[1]} r={CR.small + 18} fill="none" stroke={GREY} strokeWidth={1} strokeDasharray="4 4" />
      {[45, 135, 225, 315].map((d) => point(d, CR.small, "#f1e6cf", "#c9a26b"))}
      {[90, 180, 270].map((d) => point(d, CR.big, "#e8e4dc", "#5d6675"))}
      {point(0, CR.big, "#f2a7a0", RED)}
      <circle cx={CR.c[0]} cy={CR.c[1]} r={7} fill={INK} />
    </g>
  );
}

/* ---------- Fractions: a whole cut into equal parts, one part shaded ---------- */
const FR = [{ k: "half", n: 2, c: [70, 150] as Pt }, { k: "third", n: 3, c: [190, 150] as Pt }, { k: "quarter", n: 4, c: [310, 150] as Pt }, { k: "eighth", n: 8, c: [430, 150] as Pt }];
function Fractions() {
  const r = 46;
  const slice = (c: Pt, n: number, i: number) => {
    const a0 = (i / n) * 2 * Math.PI - Math.PI / 2, a1 = ((i + 1) / n) * 2 * Math.PI - Math.PI / 2;
    return `M${c[0]},${c[1]} L${c[0] + r * Math.cos(a0)},${c[1] + r * Math.sin(a0)} A${r},${r} 0 ${n === 1 ? 1 : 0} 1 ${c[0] + r * Math.cos(a1)},${c[1] + r * Math.sin(a1)} Z`;
  };
  return (
    <g>
      {FR.map(({ k, n, c }) => (
        <g key={k}>
          {Array.from({ length: n }, (_, i) => (
            <path key={i} d={slice(c, n, i)} fill={i === 0 ? "#8fc3e6" : "#fffdf8"} stroke={INK} strokeWidth={2} />
          ))}
          <text x={c[0]} y={c[1] + 82} textAnchor="middle" fontSize={22} fontWeight={700} fill={INK}>1</text>
          <line x1={c[0] - 12} y1={c[1] + 90} x2={c[0] + 12} y2={c[1] + 90} stroke={INK} strokeWidth={2.5} />
          <text x={c[0]} y={c[1] + 112} textAnchor="middle" fontSize={22} fontWeight={700} fill={INK}>{n}</text>
        </g>
      ))}
      {/* a fraction wall: one whole, then halves, quarters and eighths */}
      {[1, 2, 4, 8].map((n, row) => (
        <g key={n}>
          {Array.from({ length: n }, (_, i) => (
            <rect key={i} x={30 + (i * 420) / n} y={300 + row * 28} width={420 / n} height={28} fill={row === 0 ? "#f6d57a" : row === 1 ? "#9fd0a4" : row === 2 ? "#8fc3e6" : "#c9b6e6"} stroke={INK} strokeWidth={1.5} />
          ))}
        </g>
      ))}
    </g>
  );
}

export const DRAWINGS = {
  generator: {
    draw: Generator,
    anchors: { "north-pole": [68, 140], "south-pole": [352, 140], field: [290, 190], coil: [210, 148], "slip-rings": [210, 318], brushes: [245, 299], handle: [170, 400], rotation: [210, 76], lamp: [430, 226], "alternating-current": [380, 350] } as Record<string, [number, number]>,
  },
  guitar: {
    draw: Guitar,
    anchors: {
      body: gt(180, 300), "sound-hole": gt(240, 330), bridge: gt(240, 384), strings: gt(226, 230), frets: gt(240, 90), fretboard: gt(250, 160), nut: gt(240, -61), headstock: gt(240, -110), "tuning-pegs": gt(282, -128),
    } as Record<string, [number, number]>,
  },
  "compass-rose": {
    draw: CompassRose,
    anchors: {
      north: crAt(0, CR.big - 10), "north-east": crAt(45, CR.small - 8), east: crAt(90, CR.big - 10), "south-east": crAt(135, CR.small - 8), south: crAt(180, CR.big - 10), "south-west": crAt(225, CR.small - 8),
      west: crAt(270, CR.big - 10), "north-west": crAt(315, CR.small - 8),
    } as Record<string, [number, number]>,
  },
  fractions: {
    draw: Fractions,
    anchors: { half: [FR[0].c[0] + 20, FR[0].c[1] - 10], third: [FR[1].c[0] + 14, FR[1].c[1] - 20], quarter: [FR[2].c[0] + 14, FR[2].c[1] - 20], eighth: [FR[3].c[0] + 8, FR[3].c[1] - 30], numerator: [FR[0].c[0], FR[0].c[1] + 76], denominator: [FR[0].c[0], FR[0].c[1] + 106], "fraction-wall": [240, 314] } as Record<string, [number, number]>,
  },
};
