// School diagrams, group "body". Plain SVG, labels come from body.json.
type Anchors = Record<string, [number, number]>;
const INK = "#5a4632";

// A tube: a dark outline stroke under a lighter fill stroke.
function Tube({ d, w, f, o = INK, cap = "round" }: { d: string; w: number; f: string; o?: string; cap?: "round" | "butt" }) {
  return (
    <g fill="none" strokeLinecap={cap} strokeLinejoin="round">
      <path d={d} stroke={o} strokeWidth={w + 2} />
      <path d={d} stroke={f} strokeWidth={w} />
    </g>
  );
}

// A long bone between two points: a shaft of width w with knobs of half-width e.
function Bone({ x1, y1, x2, y2, w, e, f, o = INK, sw = 1 }: { x1: number; y1: number; x2: number; y2: number; w: number; e: number; f: string; o?: string; sw?: number }) {
  const L = Math.hypot(x2 - x1, y2 - y1);
  const a = (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI;
  const h = w / 2;
  const d = `M0,${-e} C${-e},${-e} ${-e},${e} 0,${e} C${e * 1.4},${e} ${e * 1.2},${h} ${e * 2.6},${h} L${L - e * 2.6},${h} C${L - e * 1.2},${h} ${L - e * 1.4},${e} ${L},${e} C${L + e},${e} ${L + e},${-e} ${L},${-e} C${L - e * 1.4},${-e} ${L - e * 1.2},${-h} ${L - e * 2.6},${-h} L${e * 2.6},${-h} C${e * 1.2},${-h} ${e * 1.4},${-e} 0,${-e} Z`;
  return <path transform={`translate(${x1},${y1}) rotate(${a})`} d={d} fill={f} stroke={o} strokeWidth={sw} />;
}

// A lumpy outline: arcs between consecutive points, bulging outward when listed clockwise.
function scallop(pts: [number, number][], r: number) {
  return `M${pts[0][0]},${pts[0][1]} ` + pts.slice(1).concat([pts[0]]).map((p) => `A${r},${r} 0 0 1 ${p[0]},${p[1]}`).join(" ") + " Z";
}

function Skeleton() {
  const C = 235;
  const RIB = "#f3e6bf", CART = "#cfe3e6", HUM = "#bcd5ea", RAD = "#cfe0b4", ULN = "#f1c7a4", FEM = "#d6c7e6", TIB = "#f0d58f", FIB = "#a9d3c3", HAND = "#efe6cf";
  const W = [20, 31, 39, 45, 50, 53, 55, 56, 55, 52];
  const side = (
    <g>
      {/* Two floating ribs reach no further than the side of the trunk. */}
      {[0, 1].map((i) => <Tube key={i} d={`M${C + 6},${166 + i * 6} Q${C + 26 - i * 8},${166 + i * 6} ${C + 40 - i * 12},${178 + i * 6}`} w={2.4} f={RIB} o={INK} />)}
      {W.map((w, i) => {
        const yl = 100 + i * 6.3;
        const end = i < 7 ? [C + 15 + i * 1.6, 98 + i * 7.8] : [C + 25 + (i - 7) * 10, 152 + (i - 7) * 6];
        const to = i < 7 ? [C + 8, 94 + i * 7.4] : [C + 8 + (i - 7) * 13, 146 + (i - 7) * 5];
        return (
          <g key={i}>
            <Tube d={`M${C + 6},${yl - 8} Q${C + w * 0.6},${yl - 10} ${C + w - 4},${yl - 3} Q${C + w + 3},${yl + 2} ${C + w - 4},${yl + 6} Q${C + w * 0.6},${yl + 12} ${end[0]},${end[1]}`} w={2.5} f={RIB} />
            <Tube d={`M${end[0]},${end[1]} L${to[0]},${to[1]}`} w={2.5} f={CART} />
          </g>
        );
      })}
      <path d={`M${C + 9},90 C${C + 22},83 ${C + 34},93 ${C + 50},84 C${C + 54},82 ${C + 57},86 ${C + 54},89 C${C + 40},98 ${C + 24},90 ${C + 10},96 Z`} fill="#e7b9a8" stroke={INK} strokeWidth={1.1} />
      <Bone x1={C + 58} y1={94} x2={C + 76} y2={174} w={8} e={7} f={HUM} />
      <Bone x1={C + 84} y1={180} x2={C + 102} y2={240} w={4} e={4} f={RAD} />
      <Bone x1={C + 72} y1={180} x2={C + 92} y2={243} w={4} e={4} f={ULN} />
      {[[4, 244], [9, 243], [14, 242], [19, 240], [6, 250], [11, 249], [16, 248], [21, 246]].map(([x, y], i) => <circle key={i} cx={C + 88 + x} cy={y} r={3} fill={HAND} stroke={INK} strokeWidth={0.8} />)}
      {[0, 1, 2, 3].map((j) => {
        // Fingers: index on the outside, little finger on the inside (palm facing forward).
        const a = ((60 + j * 9) * Math.PI) / 180, ux = Math.cos(a), uy = Math.sin(a);
        const sx = C + 108 - j * 5.5, sy = 252 + j * 0.5, k = [1, 1.05, 0.98, 0.8][j];
        let at = 2;
        return [16, 11, 7, 5].map((len, n) => {
          const l = len * k, b = <Bone key={j + "-" + n} x1={sx + ux * at} y1={sy + uy * at} x2={sx + ux * (at + l)} y2={sy + uy * (at + l)} w={2} e={1.7} f={HAND} sw={0.7} />;
          at += l + 2;
          return b;
        });
      })}
      <Bone x1={C + 112} y1={248} x2={C + 122} y2={256} w={2.4} e={2} f={HAND} sw={0.7} />
      <Bone x1={C + 124} y1={258} x2={C + 130} y2={264} w={2} e={1.7} f={HAND} sw={0.7} />
      <Bone x1={C + 132} y1={266} x2={C + 135} y2={270} w={2} e={1.7} f={HAND} sw={0.7} />
      <path fillRule="evenodd" d={`M${C + 13},198 C${C + 22},180 ${C + 50},178 ${C + 62},190 C${C + 67},198 ${C + 63},208 ${C + 55},214 C${C + 49},222 ${C + 45},232 ${C + 41},240 C${C + 37},250 ${C + 27},256 ${C + 23},250 C${C + 17},244 ${C + 9},246 ${C + 2},244 L${C + 2},230 C${C + 13},228 ${C + 21},222 ${C + 17},208 Z M${C + 22},237 a8,7 0 1,0 16,0 a8,7 0 1,0 -16,0 Z`} fill="#e8c6c0" stroke={INK} strokeWidth={1.3} />
      <Tube d={`M${C + 51},230 L${C + 38},222`} w={7} f={FEM} />
      <circle cx={C + 37} cy={221} r={8.5} fill={FEM} stroke={INK} strokeWidth={1.2} />
      <Bone x1={C + 52} y1={232} x2={C + 32} y2={306} w={9} e={8} f={FEM} />
      <Bone x1={C + 32} y1={324} x2={C + 32} y2={396} w={8} e={8} f={TIB} />
      <Bone x1={C + 45} y1={328} x2={C + 45} y2={399} w={3.4} e={3.6} f={FIB} />
      <ellipse cx={C + 32} cy={314} rx={7.5} ry={8.5} fill="#f4a9a0" stroke={INK} strokeWidth={1.2} />
      {[[28, 403], [35, 403], [42, 404], [31, 408], [39, 408]].map(([x, y], i) => <circle key={i} cx={C + x} cy={y} r={3.2} fill={HAND} stroke={INK} strokeWidth={0.8} />)}
      {[0, 1, 2, 3, 4].map((j) => (
        <g key={j}>
          <Bone x1={C + 25 + j * 5.5} y1={411} x2={C + 24 + j * 6.5} y2={414} w={j === 0 ? 3 : 2.2} e={j === 0 ? 2.4 : 1.8} f={HAND} sw={0.7} />
          <circle cx={C + 24 + j * 6.5} cy={418} r={j === 0 ? 2 : 1.5} fill={HAND} stroke={INK} strokeWidth={0.7} />
        </g>
      ))}
    </g>
  );
  return (
    <g>
      {Array.from({ length: 24 }, (_, i) => {
        // 7 neck, 12 chest, 5 lower back, top to bottom.
        const n = i < 7 ? i : i < 19 ? i - 7 : i - 19;
        const y = i < 7 ? 64 + n * 3.6 : i < 19 ? 90 + n * 5 : 151 + n * 8;
        const h = i < 7 ? 2.8 : i < 19 ? 4 : 7;
        const hw = i < 7 ? 6 : i < 19 ? 7 + n * 0.3 : 11 + n * 0.5;
        return <rect key={i} x={C - hw} y={y} width={hw * 2} height={h} rx={1.2} fill="#f1e2c4" stroke={INK} strokeWidth={0.8} />;
      })}
      <path d={`M${C - 17},192 L${C + 17},192 C${C + 16},210 ${C + 8},228 ${C},238 C${C - 8},228 ${C - 16},210 ${C - 17},192 Z`} fill="#e3c4a8" stroke={INK} strokeWidth={1.2} />
      <path d={`M${C - 12},200 H${C + 12} M${C - 10},208 H${C + 10} M${C - 8},216 H${C + 8} M${C - 5},224 H${C + 5}`} stroke={INK} strokeWidth={0.7} fill="none" />
      {side}
      <g transform={`translate(${2 * C},0) scale(-1,1)`}>{side}</g>
      <path d={`M${C - 11},92 L${C + 11},92 L${C + 8},108 L${C + 7},136 L${C + 3},141 L${C},150 L${C - 3},141 L${C - 7},136 L${C - 8},108 Z`} fill="#d7c2e2" stroke={INK} strokeWidth={1.3} />
      <path d={`M${C - 8},108 H${C + 8}`} stroke={INK} strokeWidth={0.8} />
      {/* Skull: cranium, cheekbones, nasal opening, jaw with teeth. */}
      <path d={`M${C},12 C${C + 21},12 ${C + 30},27 ${C + 28},41 C${C + 27},49 ${C + 24},53 ${C + 21},56 C${C + 20},66 ${C + 12},72 ${C},72 C${C - 12},72 ${C - 20},66 ${C - 21},56 C${C - 24},53 ${C - 27},49 ${C - 28},41 C${C - 30},27 ${C - 21},12 ${C},12 Z`} fill="#f1e8d2" stroke={INK} strokeWidth={1.6} />
      <path d={`M${C - 21},56 C${C - 12},60 ${C + 12},60 ${C + 21},56`} fill="none" stroke={INK} strokeWidth={0.8} />
      <ellipse cx={C - 11} cy={38} rx={7.5} ry={6.5} fill="#6d5a45" stroke={INK} />
      <ellipse cx={C + 11} cy={38} rx={7.5} ry={6.5} fill="#6d5a45" stroke={INK} />
      <path d={`M${C},44 L${C + 4},53 L${C},55 L${C - 4},53 Z`} fill="#6d5a45" stroke={INK} strokeWidth={0.8} />
      <path d={`M${C - 9},60 V65 M${C - 6},60 V65 M${C - 3},60 V65 M${C},60 V65 M${C + 3},60 V65 M${C + 6},60 V65 M${C + 9},60 V65 M${C - 11},62.5 H${C + 11}`} fill="none" stroke={INK} strokeWidth={0.6} />
    </g>
  );
}

function Liver() {
  const shape = "M38,140 C34,70 120,28 236,30 C330,32 424,58 458,96 C472,114 446,138 404,156 C350,180 306,214 262,232 C214,250 150,262 96,252 C56,244 42,190 38,140 Z";
  return (
    <g>
      <defs><clipPath id="gc-liver-shape"><path d={shape} /></clipPath></defs>
      {/* The large vein lies behind the liver: seen above and below it. */}
      <path d="M186,10 H222 V60 H186 Z M186,210 H222 V420 H186 Z" fill="#6f93cf" stroke="#3f5f96" strokeWidth={2} />
      <Tube d="M274,226 C282,290 310,350 356,420" w={30} f="#9b86c9" o="#5f4a8f" cap="butt" />
      <g clipPath="url(#gc-liver-shape)">
        <rect x={20} y={10} width={460} height={280} fill="#b5604c" />
        <path d="M268,10 C252,90 246,170 258,260 L480,260 L480,10 Z" fill="#c9795f" />
        <path d="M268,10 C252,90 246,170 258,260" fill="none" stroke="#7a3c2c" strokeWidth={10} />
        <path d="M268,10 C252,90 246,170 258,260" fill="none" stroke="#eed9c0" strokeWidth={7} />
      </g>
      <path d={shape} fill="none" stroke="#6e3425" strokeWidth={3} />
      {/* The gallbladder hangs under the right lobe, fundus down. */}
      <Tube d="M238,240 L240,322" w={12} f="#8fb45a" o="#55732f" cap="butt" />
      <Tube d="M184,280 C204,276 220,296 240,316" w={10} f="#a9c86f" o="#55732f" cap="butt" />
      <path d="M190,276 C186,290 172,296 162,312 C150,338 128,366 102,358 C76,350 82,314 102,294 C122,274 150,270 170,266 C180,264 192,268 190,276 Z" fill="#88b04f" stroke="#55732f" strokeWidth={2.4} />
      <Tube d="M240,322 C242,350 244,385 250,420" w={13} f="#c8d65f" o="#6f7a22" cap="butt" />
      <Tube d="M304,212 C306,250 306,270 322,300 C340,326 400,330 462,306" w={13} f="#d9685f" o="#a33f39" cap="butt" />
    </g>
  );
}

function Pancreas() {
  const outline: [number, number][] = [[138, 116], [170, 100], [204, 110], [240, 118], [280, 110], [320, 96], [360, 80], [400, 64], [436, 54], [468, 62], [474, 92], [452, 116], [414, 136], [376, 152], [336, 170], [296, 182], [262, 192], [246, 222], [242, 256], [226, 286], [192, 296], [158, 292], [134, 268], [126, 232], [124, 190], [126, 150]];
  const pts = outline;
  const isl = [[0, 0], [10, 0], [-10, 0], [5, 9], [-5, 9], [5, -9], [-5, -9], [15, 9], [-15, 9], [15, -9], [-15, -9], [0, 18], [10, 18], [-10, 18], [0, -18], [10, -18], [-10, -18], [20, 0], [-20, 0]];
  return (
    <g>
      <defs>
        <clipPath id="gc-pancreas-shape"><path d={scallop(pts, 15)} /></clipPath>
        <clipPath id="gc-pancreas-zoom"><circle cx={370} cy={325} r={92} /></clipPath>
      </defs>
      <Tube d="M196,10 V50" w={14} f="#a9c86f" o="#55732f" cap="butt" />
      {/* Duodenum, the C-shaped start of the small intestine, opened to show its lining. */}
      <path d="M262,72 C190,58 86,50 66,130 C48,210 56,310 118,350 C160,372 220,372 262,352" fill="none" stroke="#a65a4c" strokeWidth={60} strokeLinecap="butt" />
      <path d="M262,72 C190,58 86,50 66,130 C48,210 56,310 118,350 C160,372 220,372 262,352" fill="none" stroke="#e29a86" strokeWidth={56} strokeLinecap="butt" />
      <path d="M262,72 C190,58 86,50 66,130 C48,210 56,310 118,350 C160,372 220,372 262,352" fill="none" stroke="#f3c7b4" strokeWidth={30} strokeLinecap="butt" />
      <g clipPath="url(#gc-pancreas-shape)">
        <rect x={100} y={40} width={380} height={270} fill="#efd08c" />
        <path d="M252,40 L480,40 V300 H252 Z" fill="#f2bd7c" />
        <path d="M392,40 L480,40 V180 H392 Z" fill="#e6a765" />
      </g>
      <path d={scallop(pts, 15)} fill="none" stroke="#8c6a2c" strokeWidth={2.2} />
      <Tube d="M196,104 C192,130 170,170 112,214" w={10} f="#a9c86f" o="#55732f" cap="butt" />
      <Tube d="M450,84 C390,104 330,132 276,146 C226,158 170,200 112,214" w={8} f="#f6efc4" o="#8c6a2c" cap="butt" />
      <path d="M124,201 C110,204 96,210 90,214 C96,220 112,226 124,226 Z" fill="#b4c97a" stroke="#55732f" strokeWidth={1.8} />
      {/* A small piece of the tail, magnified: most cells make juices, the islets make hormones. */}
      <path d="M430,98 L298,258 M452,110 L456,300" fill="none" stroke="#8c6a2c" strokeWidth={1} strokeDasharray="4 3" />
      <circle cx={370} cy={325} r={92} fill="#f2bd7c" stroke="#8c6a2c" strokeWidth={2.4} />
      <g clipPath="url(#gc-pancreas-zoom)">
        {Array.from({ length: 49 }, (_, i) => {
          const x = 280 + (i % 7) * 30 + (Math.floor(i / 7) % 2) * 15, y = 240 + Math.floor(i / 7) * 28;
          if (Math.hypot(x - 370, y - 325) < 50) return null;
          return <g key={i}><circle cx={x} cy={y} r={14} fill="#eeb06e" stroke="#8c6a2c" strokeWidth={1.2} />{[0, 72, 144, 216, 288].map((a) => <line key={a} x1={x} y1={y} x2={x + 14 * Math.cos((a * Math.PI) / 180)} y2={y + 14 * Math.sin((a * Math.PI) / 180)} stroke="#8c6a2c" strokeWidth={0.7} />)}<circle cx={x} cy={y} r={3} fill="#fbe7c4" stroke="#8c6a2c" strokeWidth={0.7} /></g>;
        })}
      </g>
      <circle cx={370} cy={325} r={42} fill="#c9b6dd" stroke="#6d4f8f" strokeWidth={2} />
      {isl.map(([x, y], i) => <circle key={i} cx={370 + x * 1.7} cy={325 + y * 1.7} r={7} fill="#a78cc7" stroke="#6d4f8f" strokeWidth={1.2} />)}
      <circle cx={370} cy={325} r={92} fill="none" stroke="#8c6a2c" strokeWidth={2.4} />
    </g>
  );
}

function Stomach() {
  const outer = "M196,-26 L196,62 C176,80 186,110 192,140 C200,190 186,230 150,250 C118,266 84,262 66,256 L42,250 L36,312 L56,316 C110,344 170,398 260,404 C360,410 448,330 462,220 C472,130 440,44 352,24 C310,14 276,30 256,60 L254,-26 Z";
  const inner = "M210,-26 L210,70 C198,90 204,116 208,146 C214,204 196,246 156,268 C124,284 96,280 84,276 L38,272 L38,296 L76,298 C124,322 182,380 260,386 C350,392 432,316 444,218 C454,136 424,60 348,42 C312,34 284,48 266,74 L240,74 L240,-26 Z";
  const folds = ["M238,100 C224,190 240,300 150,300", "M272,88 C252,190 276,310 170,328", "M308,70 C282,190 316,320 208,356", "M348,70 C322,190 356,330 256,372", "M390,92 C364,200 390,320 308,368", "M420,146 C404,220 416,300 366,340"];
  return (
    <g transform="translate(0,28) scale(1,0.93)">
      <defs><clipPath id="gc-stomach-inner"><path d={inner} /></clipPath></defs>
      {/* Seen from the front: the person's right, and the duodenum, on the left of the page. */}
      <Tube d="M46,281 C22,281 34,300 34,330 V421" w={46} f="#e8b87f" o="#8c6a2c" cap="butt" />
      <Tube d="M46,284 C30,284 34,300 34,330 V421" w={20} f="#f5ddb8" o="#c49a58" cap="butt" />
      <path d={outer} fill="#c9695c" stroke="#7a2f28" strokeWidth={3} />
      <path d={inner} fill="#f4c3b6" stroke="#a33f39" strokeWidth={1.8} />
      <g clipPath="url(#gc-stomach-inner)">
        {folds.map((d, i) => <Tube key={i} d={d} w={7} f="#e79e90" o="#b5574c" />)}
      </g>
      {/* Both rings are thickenings of the wall around an open channel, not plugs. */}
      <path d="M194,48 L220,50 C222,58 218,68 208,74 L190,74 Z M260,48 L234,50 C232,58 236,68 246,74 L266,78 Z" fill="#8f3b34" stroke="#5e211c" strokeWidth={1.6} />
      <path d="M44,250 L82,258 C84,266 82,272 78,275 L42,272 Z M38,296 L74,298 C78,304 76,312 70,322 L36,314 Z" fill="#8f3b34" stroke="#5e211c" strokeWidth={1.6} />
    </g>
  );
}

// The cells lining one villus: a straight-sided finger with a round tip.
function liningCells(cx: number, r: number, yc: number, yb: number, depth: number, step: number, goblet: number) {
  const side = yb - yc, arc = Math.PI * r, total = 2 * side + arc;
  const at = (s: number, rr: number): [number, number] => {
    if (s < side) return [cx - rr, yb - s];
    if (s < side + arc) { const a = (s - side) / r; return [cx - rr * Math.cos(a), yc - rr * Math.sin(a)]; }
    return [cx + rr, yc + (s - side - arc)];
  };
  const n = Math.round(total / step);
  return Array.from({ length: n }, (_, i) => {
    const s0 = (i * total) / n, s1 = ((i + 1) * total) / n, m = (s0 + s1) / 2;
    const q = [at(s0, r), at(s1, r), at(s1, r - depth), at(s0, r - depth)];
    const nuc = at(m, r - depth * 0.72);
    const isG = i % goblet === goblet - 3;
    return (
      <g key={i}>
        <polygon points={q.map((p) => p.join(",")).join(" ")} fill={isG ? "#bcd5ea" : "#f6cdb8"} stroke="#9a5f4d" strokeWidth={0.9} />
        <circle cx={nuc[0]} cy={nuc[1]} r={depth * 0.15} fill="#7d5a9a" />
      </g>
    );
  });
}

function Villus() {
  const finger = (cx: number, r: number, yc: number, yb: number) => `M${cx - r},${yb} V${yc} A${r},${r} 0 0 1 ${cx + r},${yc} V${yb}`;
  return (
    <g>
      <defs>
        <linearGradient id="gc-small-intestine-villus-blood" gradientUnits="userSpaceOnUse" x1="170" y1="0" x2="310" y2="0">
          <stop offset="0.2" stopColor="#d9685f" /><stop offset="0.8" stopColor="#6f93cf" />
        </linearGradient>
        <clipPath id="gc-small-intestine-villus-panel"><rect x={10} y={10} width={470} height={410} rx={8} /></clipPath>
      </defs>
      <g clipPath="url(#gc-small-intestine-villus-panel)">
        {/* The space inside the gut, then the tissue under the lining. */}
        <rect x={10} y={10} width={470} height={410} fill="#f3ead0" />
        <rect x={10} y={345} width={470} height={55} fill="#f7dcc8" />
        <rect x={10} y={398} width={470} height={24} fill="#c9695c" stroke="#7a2f28" strokeWidth={1.5} />
        {Array.from({ length: 24 }, (_, i) => <path key={i} d={`M${14 + i * 20},404 q10,3 16,0 M${6 + i * 20},413 q10,3 16,0`} fill="none" stroke="#7a2f28" strokeWidth={0.9} />)}
        {[115, 365].map((x) => (
          <g key={x}>
            <path d={`M${x - 21},338 V375 A21,21 0 0 0 ${x + 21},375 V338`} fill="#f6cdb8" stroke="#9a5f4d" strokeWidth={1.2} />
            <path d={`M${x - 7},336 V375 A7,7 0 0 0 ${x + 7},375 V336 Z`} fill="#f3ead0" stroke="#9a5f4d" strokeWidth={1} />
            {[350, 366].map((y) => <g key={y}><circle cx={x - 14} cy={y} r={3.4} fill="#7d5a9a" /><circle cx={x + 14} cy={y} r={3.4} fill="#7d5a9a" /></g>)}
            <circle cx={x} cy={389} r={3.4} fill="#7d5a9a" />
          </g>
        ))}
        {[[52, 40], [428, 40]].map(([cx, r]) => (
          <g key={cx}>
            <path d={finger(cx, r - 19, 88, 346) + " Z"} fill="#f7dcc8" />
            {liningCells(cx, r, 88, 345, 19, 13, 6)}
            <path d={finger(cx, r + 3, 88, 345)} fill="none" stroke="#a8862c" strokeWidth={7} />
            <path d={finger(cx, r + 3, 88, 345)} fill="none" stroke="#efd58a" strokeWidth={5} />
          </g>
        ))}
        <path d={finger(240, 78, 130, 346) + " Z"} fill="#f7dcc8" />
        {/* Capillary loop: arteriole up one side, venule down the other, with links between. */}
        {[176, 226, 276, 326].map((y) => <Tube key={y} d={`M172,${y} Q240,${y + 18} 308,${y}`} w={3} f="url(#gc-small-intestine-villus-blood)" o="#7a3f55" />)}
        <Tube d="M172,421 V130 A68,68 0 0 1 308,130 V421" w={8} f="url(#gc-small-intestine-villus-blood)" o="#7a3f55" />
        <Tube d="M240,421 V122" w={30} f="#eef3d2" o="#7f9150" />
        {liningCells(240, 104, 130, 345, 26, 18, 6)}
        <path d={finger(240, 108, 130, 345)} fill="none" stroke="#a8862c" strokeWidth={9} />
        <path d={finger(240, 108, 130, 345)} fill="none" stroke="#efd58a" strokeWidth={7} />
        {Array.from({ length: 32 }, (_, i) => { const a = (Math.PI * (i + 0.5)) / 32; return <line key={i} x1={240 - 104.5 * Math.cos(a)} y1={130 - 104.5 * Math.sin(a)} x2={240 - 111 * Math.cos(a)} y2={130 - 111 * Math.sin(a)} stroke="#a8862c" strokeWidth={0.9} />; })}
        {Array.from({ length: 22 }, (_, i) => <g key={i}><line x1={132} x2={129} y1={132 + i * 10} y2={132 + i * 10} stroke="#a8862c" strokeWidth={0.9} /><line x1={348} x2={351} y1={132 + i * 10} y2={132 + i * 10} stroke="#a8862c" strokeWidth={0.9} /></g>)}
      </g>
      <rect x={10} y={10} width={470} height={410} rx={8} fill="none" stroke="#7a6a50" strokeWidth={1.6} />
    </g>
  );
}

function Skin() {
  const edge = (x: number) => 108 + 10 * Math.sin((2 * Math.PI * (x - 20)) / 46);
  const xs = Array.from({ length: 91 }, (_, i) => 20 + i * 5);
  const under = xs.map((x) => `${x},${edge(x).toFixed(1)}`).join(" L");
  const top = "M20,62 C80,54 140,68 200,60 C260,54 320,56 380,62 C420,64 450,60 470,58";
  return (
    <g>
      <defs><clipPath id="gc-skin-fat"><rect x={20} y={296} width={450} height={124} /></clipPath></defs>
      <rect x={20} y={290} width={450} height={130} fill="#f6e3a8" stroke="#a8862c" strokeWidth={2} />
      <g clipPath="url(#gc-skin-fat)">
        {Array.from({ length: 70 }, (_, i) => {
          const r = Math.floor(i / 14), x = 28 + (i % 14) * 34 + (r % 2) * 17, y = 312 + r * 30;
          return <circle key={i} cx={x} cy={y} r={16.5} fill="#f8e7a0" stroke="#b89a45" strokeWidth={1.2} />;
        })}
      </g>
      <path d={`M20,100 L${under} L470,296 C400,288 340,300 270,294 C200,288 100,300 20,292 Z`} fill="#f3c9b8" stroke="#a5604f" strokeWidth={1.6} />
      <path d="M50,180 q24,-8 46,4 M50,240 q20,8 40,-4 M250,200 q22,-10 46,0 M240,260 q26,8 48,-2 M400,200 q18,-8 38,2 M300,150 q20,8 40,-2 M420,260 q14,-8 30,0" fill="none" stroke="#d29a8b" strokeWidth={1.4} />
      {/* Blood vessels in the deep layer, with looping capillaries up into the bumps of the dermis. */}
      <Tube d="M20,352 C120,342 300,362 470,348" w={11} f="#d9685f" o="#a33f39" cap="butt" />
      <Tube d="M20,378 C120,368 300,388 470,374" w={13} f="#6f93cf" o="#3f5f96" cap="butt" />
      {[284.5, 422.5].map((x) => (
        <g key={x}>
          <Tube d={`M${x - 8},352 C${x - 14},280 ${x - 10},170 ${x - 3},108 Q${x},97 ${x + 3},108`} w={3.4} f="#d9685f" o="#a33f39" />
          <Tube d={`M${x + 3},108 C${x + 8},170 ${x + 14},280 ${x + 14},376`} w={3.4} f="#6f93cf" o="#3f5f96" />
        </g>
      ))}
      <path d={`M20,66 ${top.replace("M20,62", "L20,62")} L470,${edge(470).toFixed(1)} L${[...xs].reverse().map((x) => `${x},${edge(x).toFixed(1)}`).join(" L")} Z`} fill="#e7b296" stroke="#8c5a42" strokeWidth={1.6} />
      <Tube d={top} w={6} f="#c98f6c" o="#8c5a42" cap="butt" />
      {/* Nerves: one to a deep pressure receptor, one up to a touch receptor in a bump of the dermis. */}
      <Tube d="M64,421 C70,412 78,408 84,404" w={4} f="#f0d24f" o="#8c7a1f" />
      <g transform="rotate(14 92 364)">
        {[30, 24, 18, 12, 6].map((rr, i) => <ellipse key={rr} cx={92} cy={364} rx={rr * 0.68} ry={rr * 1.22} fill={i % 2 ? "#f5ecd8" : "#e8d7b8"} stroke="#8c7a4a" strokeWidth={1} />)}
      </g>
      <Tube d="M452,421 C440,380 396,350 382,260 C376,200 376,160 376.5,126" w={4} f="#f0d24f" o="#8c7a1f" />
      <ellipse cx={376.5} cy={112} rx={7} ry={15} fill="#e8d7b8" stroke="#8c7a4a" strokeWidth={1.2} />
      <path d="M371,104 h11 M370,110 h13 M370,116 h13 M371,122 h11" stroke="#8c7a4a" strokeWidth={0.9} />
      {/* Sweat gland: a coil deep in the skin, a duct up to a pore. */}
      <Tube d="M342,268 C336,220 352,180 342,130 C338,112 346,92 338,78 C334,70 340,66 340,60" w={6} f="#a5cfe6" o="#44789a" cap="butt" />
      <Tube d="M342,268 C300,270 298,316 336,322 C376,328 392,282 352,278 C318,276 314,308 342,310 C366,310 368,290 350,292" w={9} f="#7fb4d6" o="#44789a" />
      {/* Hair: the erector muscle and the oil gland lie on the side the hair leans toward. */}
      <Tube d="M112,262 L164,66" w={28} f="#efdcc4" o="#8c6a4a" />
      <ellipse cx={110} cy={272} rx={22} ry={18} transform="rotate(14 110 272)" fill="#c99a6c" stroke="#6e4a2a" strokeWidth={1.6} />
      <ellipse cx={108} cy={280} rx={9} ry={8} fill="#d9685f" stroke="#a33f39" strokeWidth={1} />
      <Tube d="M133,190 C170,170 212,140 238,102" w={8} f="#c9695c" o="#7a2f28" cap="butt" />
      <path d={scallop([[152, 142], [165, 124], [186, 128], [190, 148], [176, 164], [156, 162]], 10)} fill="#f2d675" stroke="#a8862c" strokeWidth={1.5} />
      <Tube d="M156,144 L146,136" w={4} f="#f2d675" o="#a8862c" />
      <Tube d="M112,268 L162,74 C170,44 176,28 196,12" w={7} f="#5c3b22" o="#2e1c0e" />
    </g>
  );
}

function Nephron() {
  const knot = [0, 51, 103, 154, 206, 257, 309];
  return (
    <g>
      <rect x={10} y={10} width={470} height={205} rx={6} fill="#f4e6c8" stroke="#a08a5a" strokeWidth={1.6} />
      <rect x={10} y={215} width={470} height={205} rx={6} fill="#e8c6b4" stroke="#a5604f" strokeWidth={1.6} />
      {/* Capillaries leave by the smaller arteriole, wrap the tubules, then drain away as blue. */}
      <Tube d="M112,152 C150,200 180,190 176,150 C168,70 186,16 280,16 C366,18 410,62 404,120 C400,170 342,200 334,240 C326,300 336,360 322,396 C308,420 240,420 224,396" w={4.5} f="#d9685f" o="#a33f39" />
      <Tube d="M224,396 C212,360 226,300 214,250 C206,232 120,232 11,232" w={4.5} f="#6f93cf" o="#3f5f96" />
      {/* Filter: the double-walled cup with the capillary knot inside. */}
      <circle cx={92} cy={102} r={62} fill="#eef0dc" stroke="#6d7a4a" strokeWidth={3} />
      <circle cx={92} cy={102} r={37} fill="#c9544c" stroke="#7a2f28" strokeWidth={1.6} />
      {knot.map((a) => { const r = (a * Math.PI) / 180, x = 92 + 21 * Math.cos(r), y = 102 + 21 * Math.sin(r); return <circle key={a} cx={x} cy={y} r={13} fill="#e27a6c" stroke="#7a2f28" strokeWidth={1.4} />; })}
      <circle cx={92} cy={102} r={9} fill="#e27a6c" stroke="#7a2f28" strokeWidth={1.4} />
      <Tube d="M20,194 C44,186 64,172 80,136" w={15} f="#d9685f" o="#a33f39" />
      <Tube d="M110,136 C114,146 114,150 112,152" w={7} f="#d9685f" o="#a33f39" />
      <Tube d="M148,84 C172,40 222,28 236,56 C250,84 190,92 196,122 C202,150 262,146 268,112 C274,80 300,70 306,100 C312,132 270,150 252,170" w={13} f="#b79ad6" o="#6d4f8f" />
      <Tube d="M252,170 C248,250 240,350 248,385" w={13} f="#7fa8dc" o="#3f5f96" />
      <Tube d="M248,385 C252,412 284,412 288,385" w={13} f="#83c9c0" o="#2f7a70" />
      <Tube d="M288,385 C296,320 296,250 296,190" w={13} f="#83c9c0" o="#2f7a70" />
      <Tube d="M296,190 C296,165 345,178 352,140 C358,110 316,106 322,76 C328,48 380,42 388,72 C394,100 362,118 384,138 C398,150 420,140 430,130" w={13} f="#a9cf7a" o="#55732f" />
      <Tube d="M438,11 V419" w={22} f="#f0cf7a" o="#a8862c" cap="butt" />
    </g>
  );
}

function LongBone() {
  const outline = "M170,14 C222,12 262,36 258,72 C254,98 218,106 208,130 L206,330 C216,352 254,362 260,386 C262,410 240,420 218,416 C200,412 190,406 170,406 C150,406 140,412 122,416 C100,420 78,410 80,386 C86,362 124,352 134,330 L132,130 C122,106 86,98 82,72 C78,36 118,12 170,14 Z";
  const up = "M170,24 C214,22 250,42 248,72 C244,94 212,100 198,130 L198,138 L142,138 L142,130 C128,100 96,94 92,72 C90,42 126,22 170,24 Z";
  const low = "M198,322 C206,348 246,360 250,386 C252,404 234,410 218,406 C200,402 190,396 170,396 C150,396 140,402 122,406 C106,410 88,404 90,386 C94,360 134,348 142,322 Z";
  const lattice: JSX.Element[] = [];
  const jit = (i: number, j: number) => [Math.sin(i * 12.9 + j * 78.2) * 3, Math.cos(i * 39.3 + j * 11.1) * 3];
  for (let i = 0; i < 18; i++) for (let j = 0; j < 42; j++) {
    const px = 76 + i * 11, py = 14 + j * 10;
    const [a, b] = jit(i, j), [c, d] = jit(i + 1, j), [e, f] = jit(i, j + 1);
    lattice.push(<path key={i + "-" + j} d={`M${px + c + 11},${py + d} L${px + a},${py + b} L${px + e},${py + f + 10}`} fill="none" stroke="#f4e6c6" strokeWidth={2.4} />);
  }
  return (
    <g transform="translate(65,0)">
      <defs><clipPath id="gc-long-bone-spongy"><path d={up} /><path d={low} /></clipPath></defs>
      <path d={outline} fill="#f1e4c0" stroke="#7a5f30" strokeWidth={2.2} />
      <path d={up} fill="#cf6f60" />
      <path d={low} fill="#cf6f60" />
      <g clipPath="url(#gc-long-bone-spongy)">{lattice}</g>
      <path d={up} fill="none" stroke="#a88c50" strokeWidth={1} />
      <path d={low} fill="none" stroke="#a88c50" strokeWidth={1} />
      {/* The lines left where each end stopped growing. */}
      <Tube d="M92,82 C120,100 220,100 248,82" w={5} f="#fff8e4" o="#a88c50" cap="butt" />
      <Tube d="M94,372 C120,358 220,358 246,372" w={5} f="#fff8e4" o="#a88c50" cap="butt" />
      <path d="M148,138 C148,128 192,128 192,138 L192,322 C192,332 148,332 148,322 Z" fill="#f2d675" stroke="#a8862c" strokeWidth={1.4} />
      {[[160, 150], [180, 172], [158, 196], [178, 236], [160, 262], [182, 290], [164, 310], [176, 140]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3} fill="#f8e7a0" stroke="#c9a845" strokeWidth={0.8} />)}
      <path d="M138,150 V312 M143,146 V316 M197,146 V316 M202,150 V312" stroke="#c9b078" strokeWidth={0.9} fill="none" />
      <path d="M92,46 C108,22 140,13 170,13 C200,13 232,22 248,46 C254,56 258,64 259,72 C256,60 250,54 244,48 C226,30 198,23 170,23 C142,23 114,30 96,48 C90,54 84,60 81,72 C82,64 86,56 92,46 Z" fill="#bfe0ea" stroke="#4f8496" strokeWidth={1.2} />
      <Tube d="M84,402 C96,420 120,420 140,412 C158,404 182,404 200,412 C220,420 244,420 256,402" w={6} f="#bfe0ea" o="#4f8496" />
      {[0, 1].map((m) => (
        <g key={m} transform={m ? "translate(340,0) scale(-1,1)" : undefined}>
          <Tube d="M84,84 C98,110 124,110 130,130 L132,330 C124,352 88,358 77,386" w={4} f="#e58f86" o="#a33f39" cap="butt" />
        </g>
      ))}
      <Tube d="M280,200 C240,200 220,204 172,216" w={5} f="#d9685f" o="#a33f39" />
      <Tube d="M172,216 C164,200 166,172 172,150 M172,216 C180,240 170,270 174,304" w={3} f="#d9685f" o="#a33f39" />
      {([[14, 90, "#f0b6a8"], [96, 362, "#c8dcb0"], [368, 418, "#f0b6a8"]] as [number, number, string][]).map(([a, b, f], i) => (
        <path key={i} d={`M300,${a} H320 V${b} H300 V${b - 5} H314 V${a + 5} H300 Z`} fill={f} stroke="#7a5f30" strokeWidth={1.2} />
      ))}
    </g>
  );
}

function Knee() {
  // A slice down the middle of a knee seen from the side: the front of the knee is on the right.
  const BONE = "#f1e4c0", CART = "#bfe0ea", OUT = "#7a5f30";
  return (
    <g transform="translate(-48,0) scale(1.25,1)">
      <path d="M272,92 C305,84 320,110 320,150 L322,226 C318,252 306,268 296,272 L108,272 C92,265 84,235 88,200 C92,165 108,150 124,140 L140,120 Z" fill="#cfe6f2" stroke="#4f8496" strokeWidth={1} />
      <path d="M140,10 L140,120 C130,150 105,165 110,195 C116,222 160,232 205,222 C250,232 290,215 290,180 C290,150 270,130 270,110 L270,10 Z" fill={BONE} stroke={OUT} strokeWidth={2.2} />
      <path d="M108,268 L296,268 C306,285 316,304 304,320 C286,332 272,345 266,370 L262,420 L162,420 L158,370 C150,330 110,305 108,268 Z" fill={BONE} stroke={OUT} strokeWidth={2.2} />
      <path d="M160,30 V170 M180,24 V190 M200,24 V200 M220,24 V200 M240,30 V180 M180,300 V410 M200,290 V410 M220,290 V410 M240,300 V410 M145,290 Q160,320 170,350 M270,290 Q258,320 250,350" fill="none" stroke="#d8c594" strokeWidth={1.2} />
      {/* Smooth cartilage capping each bone. */}
      <Tube d="M110,190 C116,222 160,232 205,222 C250,232 290,215 290,180 C290,160 284,148 278,138" w={6} f={CART} o="#4f8496" />
      <Tube d="M110,267 H296" w={6} f={CART} o="#4f8496" />
      {/* The two cruciate ligaments cross between the bones. */}
      <Tube d="M172,264 L232,224" w={10} f="#e3a68a" o="#8c5a42" cap="butt" />
      <Tube d="M232,264 L176,226" w={10} f="#f0c79f" o="#8c5a42" cap="butt" />
      {/* Menisci: wedges of cartilage on the tibia, thick at the rim. */}
      <path d="M99,264 L158,264 C140,256 116,240 96,236 C92,246 94,258 99,264 Z" fill="#f6efd8" stroke="#8c7a4a" strokeWidth={1.8} />
      <path d="M305,264 L246,264 C264,256 288,240 308,236 C312,246 310,258 305,264 Z" fill="#f6efd8" stroke="#8c7a4a" strokeWidth={1.8} />
      {/* Muscle tendon above the kneecap, patellar ligament below it. */}
      <path d="M322,10 L364,10 C360,60 360,100 366,134 L330,134 C330,92 326,50 322,10 Z" fill="#e8d6a8" stroke="#8c6a2c" strokeWidth={2} />
      <path d="M332,200 L362,204 C350,250 332,296 318,324 L298,312 C312,280 324,240 332,200 Z" fill="#e8d6a8" stroke="#8c6a2c" strokeWidth={2} />
      <ellipse cx={346} cy={165} rx={26} ry={46} fill={BONE} stroke={OUT} strokeWidth={2.2} />
      <path d="M326,130 C318,150 318,180 326,200" fill="none" stroke="#4f8496" strokeWidth={7} />
      <path d="M326,130 C318,150 318,180 326,200" fill="none" stroke={CART} strokeWidth={5} />
      {/* The capsule closing the joint, in three visible stretches. */}
      <Tube d="M272,88 C296,78 316,96 322,124" w={5} f="#c9b6dd" o="#6d4f8f" cap="butt" />
      <Tube d="M325,206 C326,236 316,262 300,276" w={5} f="#c9b6dd" o="#6d4f8f" cap="butt" />
      <Tube d="M140,116 C110,140 84,176 84,214 C84,244 94,266 110,276" w={5} f="#c9b6dd" o="#6d4f8f" cap="butt" />
    </g>
  );
}

// Lateral view of the spine: front of the body on the left. Exact counts: 7, 12, 5.
const SPINE = (() => {
  const ky = [10, 67, 124, 181, 238, 295, 352, 409], kx = [250, 234, 252, 270, 257, 240, 246, 275];
  const X = (y: number) => {
    let i = 0;
    while (i < ky.length - 2 && y > ky[i + 1]) i++;
    const t = (y - ky[i]) / (ky[i + 1] - ky[i]);
    const p0 = kx[Math.max(i - 1, 0)], p1 = kx[i], p2 = kx[i + 1], p3 = kx[Math.min(i + 2, kx.length - 1)];
    return 0.5 * (2 * p1 + (p2 - p0) * t + (2 * p0 - 5 * p1 + 4 * p2 - p3) * t * t + (3 * p1 - p0 - 3 * p2 + p3) * t * t * t);
  };
  let y = 14;
  return Array.from({ length: 24 }, (_, i) => {
    const kind = i < 7 ? 0 : i < 19 ? 1 : 2;
    const h = [9, 11, 15][kind], gap = [2.6, 2.6, 3.6][kind];
    const mid = y + h / 2, x = X(mid);
    const ang = (-Math.atan2(X(mid + 2) - X(mid - 2), 4) * 180) / Math.PI;
    const v = { i, kind, h, gap, x, y: mid, ang };
    y += h + gap;
    return v;
  });
})();
const spineAt = (i: number): [number, number] => [Math.round(SPINE[i].x), Math.round(SPINE[i].y)];

function VertebralColumn() {
  const fills = ["#a9cce6", "#bcdca0", "#f2d675"], outs = ["#44789a", "#55732f", "#a8862c"];
  const bw = (v: (typeof SPINE)[number]) => (v.kind === 0 ? 26 + v.i * 0.5 : v.kind === 1 ? 31 + (v.i - 7) * 0.6 : 42 + (v.i - 19) * 1);
  return (
    <g>
      {SPINE.map((v) => {
        const w = bw(v) / 2, h = v.h / 2, f = fills[v.kind], o = outs[v.kind];
        const len = v.kind === 0 ? (v.i === 6 ? 28 : 18) : v.kind === 1 ? 30 : 28;
        const drop = v.kind === 0 ? 5 : v.kind === 1 ? 12 : 3;
        return (
          <g key={v.i} transform={`translate(${v.x},${v.y}) rotate(${v.ang})`}>
            {/* The spiny bit at the back of each bone points back and down. */}
            <path d={`M${w - 2},${-h + 1} L${w + 8},${-h + 1} L${w + len},${drop - 2} C${w + len + 3},${drop + 1} ${w + len},${drop + 4} ${w + len - 4},${drop + 3} L${w + 8},${h} L${w - 2},${h - 1} Z`} fill={f} stroke={o} strokeWidth={1.1} />
            <rect x={-w} y={-h} width={w * 2} height={v.h} rx={2.6} fill={f} stroke={o} strokeWidth={1.3} />
            {v.i < 23 && <rect x={-w + 2} y={h + 0.3} width={w * 2 - 4} height={v.gap - 0.6} rx={1} fill="#f6d8d0" stroke="#a5604f" strokeWidth={0.8} />}
          </g>
        );
      })}
      {/* Sacrum (five fused bones) and coccyx (the small tail). */}
      <path d="M222,362 L266,347 C286,366 296,388 290,408 L276,406 C264,394 238,386 222,362 Z" fill="#e8b4a8" stroke="#8c4a3a" strokeWidth={1.6} />
      <path d="M233,373 L273,357 M245,383 L281,369 M258,392 L287,382 M269,400 L291,396" fill="none" stroke="#8c4a3a" strokeWidth={1} />
      {[[282, 412, 5.5], [274, 415, 4.5], [267, 417, 3.6], [261, 418, 3]].map(([x, y, r], i) => <circle key={i} cx={x} cy={y} r={r} fill="#c9b6dd" stroke="#6d4f8f" strokeWidth={1.2} />)}
    </g>
  );
}

function MuscleStructure() {
  const RED = "#c9574c", DARK = "#7a2f28", ZOOM = "#8c7a6a";
  return (
    <g>
      <path d="M12,14 C24,10 44,10 56,14 L52,62 C50,88 50,108 54,128 C40,132 26,132 14,128 C18,100 18,50 12,14 Z" fill="#f1e4c0" stroke="#7a5f30" strokeWidth={2} />
      <path d="M50,60 C70,62 88,62 104,52 L104,92 C88,84 70,82 50,84 Z" fill="#f2e3c2" stroke="#8c6a2c" strokeWidth={1.6} />
      {/* Whole muscle, its wrapping, and the cut end showing bundles inside. */}
      <path d="M92,72 C120,20 220,12 330,16 L330,128 C220,132 120,124 92,72 Z" fill="#f2d3c4" stroke={DARK} strokeWidth={2} />
      <path d="M108,72 C134,30 220,22 330,24 L330,120 C220,122 134,114 108,72 Z" fill={RED} stroke={DARK} strokeWidth={1} />
      <path d="M140,56 Q230,36 318,40 M130,72 H318 M140,90 Q230,108 318,104 M170,46 Q240,28 300,30 M170,100 Q240,118 300,114" fill="none" stroke={DARK} strokeWidth={1} />
      <ellipse cx={330} cy={72} rx={22} ry={56} fill="#f2d3c4" stroke={DARK} strokeWidth={2} />
      {[[330, 32], [322, 48], [339, 50], [323, 66], [339, 68], [323, 84], [339, 86], [330, 102], [330, 116]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={7} fill={RED} stroke={DARK} strokeWidth={1} />)}
      <path d="M333,72 L140,150 M339,86 L394,212" fill="none" stroke={ZOOM} strokeWidth={1} strokeDasharray="4 3" />
      {/* One bundle of fibres. */}
      <path d="M100,160 C160,148 300,146 380,150 L380,214 C300,218 160,216 100,204 C92,188 92,176 100,160 Z" fill="#d9786a" stroke={DARK} strokeWidth={1.8} />
      {[0, 1, 2, 3, 4].map((i) => <path key={i} d={`M104,${166 + i * 8.5} C200,${158 + i * 11} 300,${158 + i * 11} 372,${158 + i * 11}`} fill="none" stroke={DARK} strokeWidth={0.9} />)}
      <ellipse cx={380} cy={182} rx={15} ry={32} fill="#f2d3c4" stroke={DARK} strokeWidth={1.8} />
      {[[380, 158], [375, 170], [386, 170], [375, 182], [386, 182], [375, 194], [386, 194], [380, 206]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={4.4} fill={RED} stroke={DARK} strokeWidth={0.9} />)}
      <path d="M375,194 L80,240 M386,194 L456,300" fill="none" stroke={ZOOM} strokeWidth={1} strokeDasharray="4 3" />
      {/* One fibre: a long cell with many nuclei at its edge, packed with myofibrils. */}
      <path d="M60,250 C150,240 260,238 372,238 L372,296 C260,296 150,296 60,288 C52,276 52,262 60,250 Z" fill="#e39a8b" stroke={DARK} strokeWidth={1.8} />
      {Array.from({ length: 36 }, (_, i) => <path key={i} d={`M${70 + i * 8.4},${246 - i * 0.2} V${290}`} stroke="#b5574c" strokeWidth={i % 2 ? 1.6 : 0.7} fill="none" />)}
      {[[106, 252], [210, 244], [316, 246], [160, 286], [268, 288]].map(([x, y], i) => <ellipse key={i} cx={x} cy={y} rx={10} ry={4} fill="#7d5a9a" stroke="#4a2f66" strokeWidth={1} />)}
      {[244, 257, 270, 283].map((y, i) => (
        <g key={y}>
          <rect x={372} y={y - 5} width={[70, 96, 60, 84][i]} height={10} rx={3} fill="#f0b3a6" stroke={DARK} strokeWidth={1.1} />
          {Array.from({ length: Math.floor([70, 96, 60, 84][i] / 14) }, (_, k) => <rect key={k} x={378 + k * 14} y={y - 5} width={6} height={10} fill="#b5574c" />)}
        </g>
      ))}
      <path d="M440,254 L78,312 M468,262 L420,312" fill="none" stroke={ZOOM} strokeWidth={1} strokeDasharray="4 3" />
      {/* One sarcomere: thin actin from each Z line, thick myosin in the middle, not touching Z. */}
      <rect x={60} y={316} width={360} height={104} fill="#f8e4dc" stroke={DARK} strokeWidth={1.2} />
      {[334, 368, 402].map((y) => <g key={y}><path d={`M72,${y} H208 M408,${y} H272`} stroke="#3f7a5a" strokeWidth={5} /><path d={`M72,${y} H208 M408,${y} H272`} stroke="#8fd0a8" strokeWidth={3} /></g>)}
      {[351, 385].map((y) => (
        <g key={y}>
          <rect x={122} y={y - 6} width={236} height={12} rx={3} fill="#c97a4a" stroke="#7a4220" strokeWidth={1.2} />
          {Array.from({ length: 8 }, (_, k) => <g key={k}><ellipse cx={132 + k * 11} cy={y - 8} rx={3.4} ry={2.4} fill="#c97a4a" stroke="#7a4220" strokeWidth={0.7} /><ellipse cx={132 + k * 11} cy={y + 8} rx={3.4} ry={2.4} fill="#c97a4a" stroke="#7a4220" strokeWidth={0.7} /><ellipse cx={348 - k * 11} cy={y - 8} rx={3.4} ry={2.4} fill="#c97a4a" stroke="#7a4220" strokeWidth={0.7} /><ellipse cx={348 - k * 11} cy={y + 8} rx={3.4} ry={2.4} fill="#c97a4a" stroke="#7a4220" strokeWidth={0.7} /></g>)}
        </g>
      ))}
      <rect x={68} y={318} width={7} height={100} fill="#5a4a7a" stroke="#2f2448" strokeWidth={0.8} />
      <rect x={405} y={318} width={7} height={100} fill="#5a4a7a" stroke="#2f2448" strokeWidth={0.8} />
      <path d="M72,300 H408 V306 H72 Z M72,300 V314 H77 V300 Z M408,300 V314 H403 V300 Z" fill="#f2d675" stroke="#a8862c" strokeWidth={1} />
    </g>
  );
}

function UpperAirway() {
  // A slice down the middle of the head and neck, the face looking left.
  const TISSUE = "#f3cdb8", TOUT = "#a5604f", AIR = "#cfe6f2", AOUT = "#4f8496";
  return (
    <g>
      <path d="M88,12 L410,12 L410,258 C410,300 396,350 392,420 L190,420 C188,380 176,344 158,322 C130,316 92,312 64,300 C46,292 44,276 50,262 C44,252 44,240 52,234 C44,226 44,216 50,208 C44,200 46,192 56,190 C42,186 24,176 24,162 C24,152 46,124 66,92 C72,78 80,46 88,12 Z" fill={TISSUE} stroke={TOUT} strokeWidth={2.4} />
      {/* The air path: nostril, nasal cavity, and the throat behind it. */}
      <path d="M46,176 C50,160 70,132 92,110 C110,90 150,80 200,82 C240,84 268,92 290,100 C318,96 340,104 348,124 C354,176 354,250 352,312 C350,332 350,342 348,352 L300,352 C306,328 304,312 296,300 L280,262 C284,248 288,236 280,214 C274,196 262,180 258,176 L80,184 C64,186 52,184 46,176 Z" fill={AIR} stroke={AOUT} strokeWidth={1.8} />
      {/* Three shelves on the side wall of the nose. */}
      {[[108, 262, 110, 12], [92, 268, 136, 14], [76, 262, 164, 13]].map(([x, x2, y, t], i) => (
        <path key={i} d={`M${x2},${y - t / 2} C${x2 - 50},${y - t} ${x + 40},${y - t * 0.8} ${x + 8},${y - 2} C${x},${y + 3} ${x + 8},${y + t * 0.5} ${x + 30},${y + t * 0.4} C${x + 90},${y + t * 0.5} ${x2 - 30},${y + t * 0.7} ${x2},${y + t / 2} Q${x2 + 8},${y} ${x2},${y - t / 2} Z`} fill="#e79e90" stroke="#a5604f" strokeWidth={1.4} />
      ))}
      {/* Roof of the mouth: bone in front, soft muscle behind, ending in the uvula. */}
      <path d="M72,186 L204,180 L208,200 L78,206 Z" fill="#f1e4c0" stroke="#7a5f30" strokeWidth={1.8} />
      <path d="M204,180 L258,176 C274,194 288,224 288,246 C288,258 278,262 276,250 C272,232 252,214 208,200 Z" fill="#e0838c" stroke="#a33f4f" strokeWidth={1.8} />
      {/* Mouth space, tongue, tonsil. */}
      <path d="M58,216 C60,210 66,208 78,206 L208,200 C240,210 262,226 272,246 L280,262 C296,290 306,312 300,328 C280,300 250,280 222,276 C180,262 110,240 58,226 Z" fill={AIR} stroke={AOUT} strokeWidth={1.4} />
      <path d="M62,236 C100,214 190,216 244,252 C270,272 288,300 290,324 C276,348 240,352 200,336 C160,322 120,296 96,270 C80,254 64,250 62,236 Z" fill="#d9786a" stroke="#8f3b34" strokeWidth={2} />
      <ellipse cx={264} cy={236} rx={11} ry={18} transform="rotate(-20 264 236)" fill="#c9708a" stroke="#8f3b5a" strokeWidth={1.6} />
      <rect x={60} y={206} width={14} height={9} rx={2} fill="#fbf7ea" stroke="#8c7a4a" strokeWidth={1} />
      <rect x={58} y={218} width={14} height={9} rx={2} fill="#fbf7ea" stroke="#8c7a4a" strokeWidth={1} />
      {/* Epiglottis: a leaf above the entrance to the voice box. */}
      <path d="M292,334 C288,316 296,298 310,288 C318,300 314,324 304,344 Z" fill="#f0d27a" stroke="#a8862c" strokeWidth={1.8} />
      {/* Food goes on down behind; air goes forward through the voice box to the windpipe. */}
      <path d="M326,352 L348,352 C352,376 352,400 352,421 L322,421 C322,400 322,376 326,352 Z" fill="#e0838c" stroke="#a33f4f" strokeWidth={1.8} />
      <path d="M337,356 V421" stroke="#a33f4f" strokeWidth={1.4} fill="none" />
      <path d="M302,344 C312,350 320,352 326,352 L322,421 L238,421 C238,400 240,380 236,366 C238,352 262,340 296,340 Z" fill="#a9c4d8" stroke="#3f5f7a" strokeWidth={2} />
      <path d="M254,352 C262,344 282,342 298,346 L314,356 L316,421 L256,421 C256,400 258,380 254,366 Z" fill={AIR} stroke={AOUT} strokeWidth={1.4} />
      <path d="M254,370 C266,372 274,374 282,376 L256,380 Z M318,370 C308,372 298,374 290,376 L316,380 Z" fill="#f4f0dc" stroke="#6d5a3a" strokeWidth={1.4} />
      {[392, 404, 416].map((y) => <rect key={y} x={238} y={y - 3.5} width={18} height={7} rx={2.5} fill="#e7f0f2" stroke="#3f5f7a" strokeWidth={1} />)}
    </g>
  );
}

function BloodCells() {
  // Relative sizes are true: red cell about 7.5 micrometres across, neutrophil about 12, platelet about 2.5.
  const reds = [[258, 72], [62, 232], [172, 252], [278, 186], [404, 212], [214, 356], [330, 340], [438, 340]];
  const plate = [[46, 36], [212, 164], [341, 176], [122, 322], [282, 268], [400, 280], [448, 40]];
  return (
    <g>
      <defs>
        <radialGradient id="gc-blood-cells-red">
          <stop offset="0.25" stopColor="#ef9f94" /><stop offset="0.8" stopColor="#c9453c" /><stop offset="1" stopColor="#b53a33" />
        </radialGradient>
      </defs>
      <rect x={10} y={10} width={470} height={410} rx={10} fill="#f5e3a0" stroke="#a8862c" strokeWidth={2} />
      {reds.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={36} fill="url(#gc-blood-cells-red)" stroke="#7a2420" strokeWidth={1.8} />)}
      {/* A red cell from the side: a disc pinched in at the middle. */}
      <path d="M58,350 C58,334 74,332 86,340 C92,344 100,344 106,340 C118,332 134,334 134,350 C134,366 118,368 106,360 C100,356 92,356 86,360 C74,368 58,366 58,350 Z" fill="#c9453c" stroke="#7a2420" strokeWidth={1.8} />
      {/* Neutrophil: granules in the cell body, a nucleus of joined lobes. */}
      <circle cx={126} cy={116} r={58} fill="#e4d6ee" stroke="#6d4f8f" strokeWidth={2} />
      {Array.from({ length: 46 }, (_, i) => { const a = i * 2.4, r = 8 + 46 * Math.sqrt((i + 1) / 46); return <circle key={i} cx={126 + r * Math.cos(a)} cy={116 + r * Math.sin(a)} r={1.4} fill="#a78cc7" />; })}
      <path d="M92,104 C92,84 118,84 120,100 C122,108 128,110 134,106 C146,92 170,102 164,120 C160,134 142,134 134,128 C128,126 124,128 124,134 C126,152 96,152 96,134 C96,124 92,116 92,104 Z" fill="#6d4a9a" stroke="#40286a" strokeWidth={1.6} />
      {/* Lymphocyte: a large round nucleus nearly filling the cell. */}
      <circle cx={374} cy={108} r={44} fill="#cfe0f2" stroke="#44608f" strokeWidth={2} />
      <circle cx={368} cy={110} r={35} fill="#4f4a9a" stroke="#2c2866" strokeWidth={1.6} />
      {plate.map(([x, y], i) => (
        <g key={i} transform={`rotate(${i * 50} ${x} ${y})`}>
          <path d={scallop([[x - 11, y - 2], [x - 4, y - 9], [x + 7, y - 7], [x + 11, y + 2], [x + 4, y + 8], [x - 7, y + 7]], 7)} fill="#e7bfd8" stroke="#8f4a7a" strokeWidth={1.4} />
          <circle cx={x - 3} cy={y} r={1.5} fill="#8f4a7a" /><circle cx={x + 3} cy={y - 2} r={1.5} fill="#8f4a7a" /><circle cx={x + 2} cy={y + 3} r={1.5} fill="#8f4a7a" />
        </g>
      ))}
    </g>
  );
}

function ArteryVeinCapillary() {
  return (
    <g>
      {/* Artery in cross section: small round lumen, thick muscular wall. */}
      <circle cx={120} cy={118} r={104} fill="#ead2a8" stroke="#8c6a2c" strokeWidth={2} />
      <circle cx={120} cy={118} r={86} fill="#d9685f" stroke="#7a2f28" strokeWidth={1.6} />
      {[78, 70, 62, 54].map((r) => <circle key={r} cx={120} cy={118} r={r} fill="none" stroke="#a33f39" strokeWidth={1} strokeDasharray="5 3" />)}
      <circle cx={120} cy={118} r={46} fill="#f6e3da" stroke="#7a2f28" strokeWidth={1.4} />
      <circle cx={120} cy={118} r={36} fill="#b83a32" stroke="#7a2f28" strokeWidth={1.2} />
      {/* Vein in cross section: wide lumen, thin wall. */}
      <ellipse cx={356} cy={118} rx={118} ry={100} fill="#ead2a8" stroke="#8c6a2c" strokeWidth={2} />
      <ellipse cx={356} cy={118} rx={106} ry={88} fill="#e0948c" stroke="#7a2f28" strokeWidth={1.4} />
      <ellipse cx={356} cy={118} rx={97} ry={79} fill="#f6e3da" stroke="#3f5f96" strokeWidth={1.2} />
      <ellipse cx={356} cy={118} rx={89} ry={71} fill="#5f7fb8" stroke="#3f5f96" strokeWidth={1.2} />
      {/* A capillary cut lengthwise: walls one flat cell thick, red cells in single file. */}
      <rect x={14} y={262} width={270} height={124} rx={4} fill="#f6d6cc" stroke="#a5604f" strokeWidth={1.2} />
      {[262, 366].map((y) => (
        <g key={y}>
          <rect x={14} y={y} width={270} height={20} fill="#f0c0a8" stroke="#8c5a42" strokeWidth={1.4} />
          {[100, 190].map((x) => <line key={x} x1={x} x2={x} y1={y} y2={y + 20} stroke="#8c5a42" strokeWidth={1.2} />)}
          {[58, 146, 236].map((x) => <ellipse key={x} cx={x} cy={y + 10} rx={16} ry={6} fill="#7d5a9a" stroke="#4a2f66" strokeWidth={1} />)}
        </g>
      ))}
      {[62, 148, 234].map((x) => <g key={x}><ellipse cx={x} cy={324} rx={36} ry={37} fill="#c9453c" stroke="#7a2420" strokeWidth={1.6} /><ellipse cx={x} cy={324} rx={15} ry={16} fill="#e88a80" /></g>)}
      {/* A vein cut lengthwise: the valve flaps let blood pass only upward, toward the heart. */}
      <path d="M310,232 V330 C298,350 298,380 312,402 V422 H428 V402 C442,380 442,350 430,330 V232 Z" fill="#ead2a8" stroke="#8c6a2c" strokeWidth={2} />
      <path d="M322,232 V332 C312,352 312,376 324,396 V422 H416 V396 C428,376 428,352 418,332 V232 Z" fill="#5f7fb8" stroke="#3f5f96" strokeWidth={1.4} />
      <path d="M318,384 C338,356 356,318 362,278 C366,322 350,368 330,398 Z" fill="#f6e3da" stroke="#3f5f96" strokeWidth={1.6} />
      <path d="M422,384 C402,356 384,318 378,278 C374,322 390,368 410,398 Z" fill="#f6e3da" stroke="#3f5f96" strokeWidth={1.6} />
      <path d="M370,420 V398 M370,272 V252" stroke="#2c3f6a" strokeWidth={6} fill="none" />
      <path d="M370,420 V398 M370,272 V252" stroke="#dce8f8" strokeWidth={4} fill="none" />
      <path d="M359,398 L370,380 L381,398 Z M359,254 L370,238 L381,254 Z" fill="#dce8f8" stroke="#2c3f6a" strokeWidth={1.2} />
    </g>
  );
}

function FemaleReproductive() {
  // A front view of the organs, the uterus and the vagina cut open down the middle.
  const OUT = "#8f3b4a";
  const side = (
    <g>
      <Tube d="M312,104 C340,92 362,78 384,70" w={9} f="#e8a0a8" o={OUT} cap="butt" />
      <Tube d="M384,70 C416,58 446,76 450,112" w={16} f="#e8a0a8" o={OUT} cap="butt" />
      {/* Finger-like fringes reach over the ovary. */}
      {[[450, 118, 462, 150], [446, 118, 450, 158], [442, 116, 436, 158], [437, 114, 424, 150], [454, 114, 472, 136]].map(([a, b, c, d], i) => <Tube key={i} d={`M${a},${b} Q${(a + c) / 2 + 3},${(b + d) / 2} ${c},${d}`} w={5} f="#efb4ba" o={OUT} />)}
      <Tube d="M304,158 C322,164 336,168 350,172" w={7} f="#e7cfa0" o="#8c6a2c" cap="butt" />
      <ellipse cx={392} cy={182} rx={46} ry={28} fill="#f0d7c0" stroke="#8c6a4a" strokeWidth={2.2} transform="rotate(8 392 182)" />
      {[[372, 178, 7], [396, 170, 5], [416, 188, 8], [392, 194, 4], [358, 188, 3.5]].map(([x, y, r], i) => <circle key={i} cx={x} cy={y} r={r} fill="#f8ecc4" stroke="#a8862c" strokeWidth={1.2} />)}
    </g>
  );
  return (
    <g>
      {side}
      <g transform="translate(480,0) scale(-1,1)">{side}</g>
      {/* Vagina: a muscular tube with a folded lining. */}
      <path d="M188,262 C192,310 198,370 204,420 L276,420 C282,370 288,310 292,262 C276,246 204,246 188,262 Z" fill="#d98a94" stroke={OUT} strokeWidth={2.2} />
      <path d="M204,272 C208,316 214,370 220,420 L260,420 C266,370 272,316 276,272 C262,258 218,258 204,272 Z" fill="#f4cdd0" stroke={OUT} strokeWidth={1.4} />
      {[300, 320, 340, 360, 380, 400].map((y) => <path key={y} d={`M${210 + (y - 272) * 0.12},${y} q10,-5 16,0 M${270 - (y - 272) * 0.12},${y} q-10,-5 -16,0`} fill="none" stroke={OUT} strokeWidth={1.2} />)}
      {/* Uterus: thick muscular wall, inner lining, narrow triangular cavity, neck below. */}
      <path d="M160,104 C160,64 204,44 240,44 C276,44 320,64 320,104 C320,158 290,214 270,240 L266,296 C256,304 224,304 214,296 L210,240 C190,214 160,158 160,104 Z" fill="#d9707a" stroke={OUT} strokeWidth={2.6} />
      {[0, 1, 2, 3].map((i) => <path key={i} d={`M${172 + i * 6},${112 + i * 24} q10,10 18,${20 + i * 2} M${308 - i * 6},${112 + i * 24} q-10,10 -18,${20 + i * 2}`} fill="none" stroke="#a84a58" strokeWidth={1.1} />)}
      <path d="M192,96 C210,86 270,86 288,96 C286,144 262,204 250,232 L230,232 C218,204 194,144 192,96 Z" fill="#a84a64" stroke={OUT} strokeWidth={1.4} />
      <path d="M206,106 C222,102 258,102 274,106 C270,146 252,192 244,222 L236,222 C228,192 210,146 206,106 Z" fill="#f8dfe0" stroke={OUT} strokeWidth={1.2} />
      <path d="M236,220 H244 L243,300 H237 Z" fill="#f8dfe0" stroke={OUT} strokeWidth={1.2} />
    </g>
  );
}

function MaleReproductive() {
  // A side view of the organs cut down the middle: the front of the body is on the left.
  return (
    <g>
      {/* Scrotum, a skin pouch holding the testis. */}
      <path d="M192,296 C222,276 300,276 332,300 C360,330 356,386 318,408 C282,424 228,420 204,396 C180,368 176,324 192,296 Z" fill="#eec7a8" stroke="#8c5a42" strokeWidth={2.2} />
      {/* Penis: spongy tissue around the urethra, firmer columns above it, a rounded end. */}
      <Tube d="M232,284 C186,264 134,268 106,316 C94,342 94,362 94,380" w={64} f="#eec7a8" o="#8c5a42" cap="butt" />
      <Tube d="M226,268 C180,248 124,258 92,308 C78,338 76,356 76,372" w={22} f="#d98a7a" o="#8c4a3a" cap="butt" />
      <Tube d="M238,304 C190,284 150,292 124,328 C114,346 112,362 112,376" w={22} f="#f2b8a8" o="#a5604f" cap="butt" />
      <path d="M64,376 C66,362 124,362 128,378 C130,398 112,418 96,420 C78,420 60,398 64,376 Z" fill="#f2b8a8" stroke="#a5604f" strokeWidth={2.2} />
      {/* Testis with its lobules, epididymis behind it. */}
      <ellipse cx={266} cy={352} rx={44} ry={54} fill="#f6e3c0" stroke="#8c6a2c" strokeWidth={2.4} />
      {[-60, -35, -10, 15, 40, 65, 215, 240, 265, 290, 120, 150].map((a) => { const r = (a * Math.PI) / 180; return <line key={a} x1={266 + 12 * Math.cos(r)} y1={352 + 14 * Math.sin(r)} x2={266 + 42 * Math.cos(r)} y2={352 + 52 * Math.sin(r)} stroke="#c9a868" strokeWidth={1.2} />; })}
      <path d="M294,306 C314,296 330,312 328,332 C326,356 322,376 316,396 C310,410 296,408 298,398 C304,376 310,350 304,332 C300,322 288,316 294,306 Z" fill="#c9b6dd" stroke="#6d4f8f" strokeWidth={2} />
      {/* Sperm duct: up from the epididymis, in front of and over the bladder, down behind it. */}
      <Tube d="M308,402 C340,402 350,350 340,310 C330,270 200,270 166,226 C138,186 130,100 170,48 C204,8 310,8 350,52 C378,90 372,150 342,186" w={5} f="#8fb8d6" o="#3f6f96" />
      {/* Bladder, with its muscular wall. */}
      <path d="M170,96 C170,56 212,36 256,36 C300,36 336,60 336,100 C336,140 300,166 272,172 L262,186 L242,186 L232,172 C204,166 170,140 170,96 Z" fill="#e8c26f" stroke="#8c6a2c" strokeWidth={2.2} />
      <path d="M186,98 C186,68 220,50 256,50 C292,50 320,70 320,100 C320,130 292,152 256,156 C220,156 186,130 186,98 Z" fill="#faeeb8" stroke="#a8862c" strokeWidth={1.2} />
      {/* Seminal vesicle behind the bladder, prostate below it, small gland below that. */}
      <path d={scallop([[340, 186], [352, 158], [372, 142], [392, 150], [388, 174], [372, 192], [352, 204]], 12)} fill="#b6d48a" stroke="#55732f" strokeWidth={2} />
      <path d="M212,204 C212,180 300,178 306,206 C310,236 282,252 256,252 C232,252 210,232 212,204 Z" fill="#e39a6c" stroke="#8c4a2a" strokeWidth={2.4} />
      <Tube d="M344,192 C326,202 300,214 262,226" w={3.6} f="#8fb8d6" o="#3f6f96" />
      <circle cx={282} cy={272} r={10} fill="#d7a8c9" stroke="#7a4a6a" strokeWidth={1.8} />
      <Tube d="M274,276 L256,280" w={2.6} f="#d7a8c9" o="#7a4a6a" />
      {/* Urethra: from the bladder, through the prostate, along the whole penis to the tip. */}
      <Tube d="M252,156 L252,256 C252,288 222,302 192,296 C160,292 132,308 120,336 C110,360 102,390 98,418" w={6} f="#f8eab0" o="#a8862c" cap="butt" />
    </g>
  );
}

export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Anchors }> = {
  skeleton: {
    draw: Skeleton,
    anchors: { skull: [250, 26], clavicle: [266, 89], sternum: [235, 122], ribs: [282, 128], humerus: [302, 136], spine: [235, 176], radius: [328, 210], ulna: [316, 214], pelvis: [280, 198], femur: [277, 270], patella: [267, 314], tibia: [267, 360], fibula: [280, 364] },
  },
  liver: {
    draw: Liver,
    anchors: { "right-lobe": [130, 130], "left-lobe": [370, 100], "falciform-ligament": [258, 140], gallbladder: [122, 318], "cystic-duct": [212, 291], "common-hepatic-duct": [238, 270], "common-bile-duct": [246, 380], "hepatic-artery": [420, 322], "portal-vein": [330, 385], "inferior-vena-cava": [204, 372] },
  },
  pancreas: {
    draw: Pancreas,
    anchors: { head: [190, 226], body: [320, 130], tail: [430, 70], "pancreatic-duct": [224, 164], "common-bile-duct": [196, 30], ampulla: [106, 214], duodenum: [130, 70], acini: [362, 262], islet: [370, 325] },
  },
  stomach: {
    draw: Stomach,
    anchors: { esophagus: [225, 32], "cardiac-sphincter": [204, 86], fundus: [336, 78], body: [346, 220], rugae: [302, 308], "lesser-curvature": [196, 206], "greater-curvature": [454, 238], "pyloric-antrum": [130, 292], "pyloric-sphincter": [60, 275], duodenum: [30, 370], "muscle-layer": [250, 398] },
  },
  "small-intestine-villus": {
    draw: Villus,
    anchors: { "microvilli": [348, 240], "absorptive-cell": [331, 225], "goblet-cell": [331, 183], capillaries: [240, 62], lacteal: [240, 200], arteriole: [172, 372], venule: [308, 372], "lymph-vessel": [240, 372], crypt: [365, 362], "muscle-layer": [420, 409] },
  },
  skin: {
    draw: Skin,
    anchors: { hair: [186, 30], pore: [340, 62], epidermis: [440, 85], dermis: [440, 170], hypodermis: [230, 322], follicle: [128, 150], "sebaceous-gland": [172, 146], "arrector-pili": [205, 145], "sweat-gland": [332, 300], "sweat-duct": [347, 200], "blood-vessels": [200, 355], nerve: [383, 240], "touch-receptor": [376, 112], "pressure-receptor": [92, 364] },
  },
  nephron: {
    draw: Nephron,
    anchors: { "bowman-capsule": [60, 62], glomerulus: [92, 102], afferent: [50, 180], efferent: [114, 145], pct: [220, 42], descending: [247, 300], ascending: [293, 300], dct: [370, 50], collecting: [438, 300], capillaries: [333, 290], cortex: [215, 192], medulla: [120, 340] },
  },
  "long-bone": {
    draw: LongBone,
    anchors: { "articular-cartilage": [235, 18], "epiphyseal-line": [235, 95], "spongy-bone": [290, 58], "compact-bone": [264, 262], "medullary-cavity": [222, 232], periosteum: [273, 160], "blood-vessel": [325, 200], "proximal-epiphysis": [382, 52], diaphysis: [382, 229], "distal-epiphysis": [382, 393] },
  },
  "knee-joint": {
    draw: Knee,
    anchors: { femur: [205, 70], tibia: [210, 380], patella: [386, 165], "quadriceps-tendon": [380, 40], "patellar-ligament": [370, 268], cartilage: [160, 224], meniscus: [310, 254], "cruciate-ligaments": [207, 245], "synovial-fluid": [340, 120], capsule: [58, 214] },
  },
  "vertebral-column": {
    draw: VertebralColumn,
    anchors: { cervical: spineAt(3), thoracic: spineAt(9), lumbar: spineAt(21), sacrum: [268, 376], coccyx: [282, 412], disc: [spineAt(20)[0], spineAt(20)[1] + 9], "vertebral-body": spineAt(16), "spinous-process": [spineAt(12)[0] + 34, spineAt(12)[1] + 6] },
  },
  "muscle-structure": {
    draw: MuscleStructure,
    anchors: { bone: [32, 70], tendon: [74, 72], epimysium: [200, 18], muscle: [230, 72], fascicle: [230, 180], "muscle-fibre": [200, 268], nucleus: [316, 246], myofibril: [420, 257], sarcomere: [240, 303], "z-line": [408, 350], actin: [100, 368], myosin: [240, 351] },
  },
  "upper-airway": {
    draw: UpperAirway,
    anchors: { nostril: [48, 174], "nasal-cavity": [150, 96], conchae: [180, 134], "hard-palate": [140, 193], "soft-palate": [250, 200], "oral-cavity": [150, 214], tongue: [170, 270], tonsil: [264, 236], pharynx: [326, 200], epiglottis: [304, 318], larynx: [282, 356], "vocal-cords": [266, 375], trachea: [286, 402], esophagus: [337, 395] },
  },
  "blood-cells": {
    draw: BloodCells,
    anchors: { "red-cell": [258, 72], "red-cell-side": [96, 350], neutrophil: [84, 76], nucleus: [110, 100], lymphocyte: [374, 108], platelet: [341, 176], plasma: [300, 400] },
  },
  "artery-vein-capillary": {
    draw: ArteryVeinCapillary,
    anchors: { "artery-outer": [120, 24], "artery-muscle": [120, 52], "artery-lining": [120, 77], "artery-lumen": [120, 118], "vein-outer": [356, 24], "vein-muscle": [356, 34], "vein-lining": [356, 43], "vein-lumen": [356, 118], "vein-valve": [344, 350], "capillary-wall": [100, 272], "capillary-red-cell": [148, 324] },
  },
  "female-reproductive": {
    draw: FemaleReproductive,
    anchors: { "fallopian-tube": [420, 66], fimbriae: [462, 150], ovary: [378, 200], follicle: [416, 188], "ovarian-ligament": [326, 165], myometrium: [302, 120], endometrium: [281, 140], "uterine-cavity": [240, 150], cervix: [254, 276], vagina: [240, 372] },
  },
  "male-reproductive": {
    draw: MaleReproductive,
    anchors: { bladder: [256, 100], "vas-deferens": [136, 140], "seminal-vesicle": [370, 170], prostate: [230, 222], "ejaculatory-duct": [300, 214], "bulbourethral-gland": [282, 272], urethra: [252, 180], "corpus-cavernosum": [120, 280], "corpus-spongiosum": [160, 292], glans: [78, 396], testis: [260, 352], epididymis: [316, 340], scrotum: [214, 372] },
  },
};
