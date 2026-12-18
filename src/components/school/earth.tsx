// Earth science and sky diagrams. Page background stands for space: anchors sit on mid-tone fills.
const rad = (d: number) => (d * Math.PI) / 180;
const polar = (cx: number, cy: number, r: number, a: number): [number, number] => [cx + r * Math.cos(rad(a)), cy + r * Math.sin(rad(a))];
const rnd = (i: number) => { const s = Math.sin(i * 12.9898) * 43758.5453; return s - Math.floor(s); };

// A pie slice from angle a0 to a1 (degrees, clockwise from +x as the screen sees it).
function sector(cx: number, cy: number, r: number, a0: number, a1: number) {
  const [x0, y0] = polar(cx, cy, r, a0); const [x1, y1] = polar(cx, cy, r, a1);
  return `M${cx},${cy} L${x0},${y0} A${r},${r} 0 ${a1 - a0 > 180 ? 1 : 0} 1 ${x1},${y1} Z`;
}
// A block arrow as polygon points.
function arrowPts(x1: number, y1: number, x2: number, y2: number, w = 10, head = 20, hw = 24) {
  const l = Math.hypot(x2 - x1, y2 - y1); const ux = (x2 - x1) / l, uy = (y2 - y1) / l; const nx = -uy, ny = ux;
  const bx = x2 - ux * head, by = y2 - uy * head;
  const p = (x: number, y: number) => `${x.toFixed(1)},${y.toFixed(1)}`;
  return [p(x1 + nx * w / 2, y1 + ny * w / 2), p(bx + nx * w / 2, by + ny * w / 2), p(bx + nx * hw / 2, by + ny * hw / 2), p(x2, y2), p(bx - nx * hw / 2, by - ny * hw / 2), p(bx - nx * w / 2, by - ny * w / 2), p(x1 - nx * w / 2, y1 - ny * w / 2)].join(" ");
}
const BlockArrow = ({ a, fill, stroke, w, head, hw }: { a: [number, number, number, number]; fill: string; stroke: string; w?: number; head?: number; hw?: number }) => (
  <polygon points={arrowPts(a[0], a[1], a[2], a[3], w, head, hw)} fill={fill} stroke={stroke} strokeWidth={1.4} strokeLinejoin="round" />
);

const EL = { cx: 235, cy: 215 };
function EarthLayers() {
  const { cx, cy } = EL; const a0 = -95, a1 = 15;
  const land = "#8fb56a";
  return (
    <g>
      <defs><clipPath id="gc-earth-layers-globe"><circle cx={cx} cy={cy} r={200} /></clipPath></defs>
      <circle cx={cx} cy={cy} r={200} fill="#6fa8d8" />
      <g clipPath="url(#gc-earth-layers-globe)" fill={land} stroke="#567a3c" strokeWidth={1.5}>
        <path d="M60,120 C90,70 150,50 190,62 C205,90 180,120 150,128 C160,160 130,190 100,178 C80,190 60,160 60,120 Z" />
        <path d="M100,240 C140,225 190,240 195,280 C205,320 175,370 150,395 C125,380 120,340 105,310 C90,290 85,260 100,240 Z" />
        <path d="M270,310 C310,295 370,300 395,330 C380,370 330,400 290,395 C270,370 255,335 270,310 Z" />
      </g>
      <path d={sector(cx, cy, 200, a0, a1)} fill="#8a6a4a" stroke="#4f3a26" strokeWidth={2} />
      <path d={sector(cx, cy, 190, a0, a1)} fill="#e0a860" stroke="#7d5a2a" strokeWidth={1.5} />
      <path d={sector(cx, cy, 178, a0, a1)} fill="#d9774a" stroke="#7d3f20" strokeWidth={1.5} />
      <path d={sector(cx, cy, 109, a0, a1)} fill="#f0b43c" stroke="#8f6412" strokeWidth={1.5} />
      <path d={sector(cx, cy, 38, a0, a1)} fill="#f7e27a" stroke="#8f7a12" strokeWidth={1.5} />
      <circle cx={cx} cy={cy} r={200} fill="none" stroke="#2f5f8a" strokeWidth={3} />
    </g>
  );
}

function Volcano() {
  const cone = "M30,306 C110,290 180,190 215,88 L232,100 L258,100 L275,88 C310,190 380,290 460,306 Z";
  const layer = ["#a79a8a", "#8c6f5c"];
  return (
    <g>
      <defs><clipPath id="gc-volcano-cone"><path d={cone} /></clipPath></defs>
      {/* Ash cloud and its column */}
      <path d="M232,96 C228,80 226,70 222,58 L268,58 C264,70 262,80 258,96 Z" fill="#8d8d8d" stroke="#4f4f4f" strokeWidth={1.5} />
      <path d="M120,50 C112,28 150,14 176,24 C196,8 236,8 256,20 C282,8 330,12 342,30 C372,28 382,56 356,66 C340,80 300,74 284,66 C262,78 222,78 204,68 C176,80 132,74 120,50 Z" fill="#9b9b9b" stroke="#4f4f4f" strokeWidth={2} />
      {/* The cone in layers of ash and lava, each parallel to the slope */}
      <path d={cone} fill={layer[0]} stroke="#4d3e33" strokeWidth={2.5} />
      <g clipPath="url(#gc-volcano-cone)">
        {[1, 2, 3, 4, 5, 6, 7, 8].map((k) => <path key={k} d="M0,330 C110,290 180,190 215,88 L245,70 L275,88 C310,190 380,290 490,330 L490,560 L0,560 Z" transform={`translate(0,${k * 24})`} fill={layer[k % 2]} stroke="#4d3e33" strokeWidth={0.8} />)}
      </g>
      <path d={cone.replace(" Z", "")} fill="none" stroke="#4d3e33" strokeWidth={2.5} />
      {/* Secondary cone on the flank */}
      <path d="M322,186 C340,180 352,172 358,158 L364,165 L373,165 L379,158 C388,200 412,255 442,296 L442,300 L400,290 L335,220 Z" fill="#a79a8a" stroke="#4d3e33" strokeWidth={2} />
      {/* Crust below ground, in beds */}
      <rect x={10} y={303} width={470} height={117} rx={4} fill="#c4a97e" stroke="#6b5636" strokeWidth={2} />
      <path d="M10,345 C120,338 370,352 480,344 L480,386 C370,394 120,380 10,388 Z" fill="#b39468" stroke="#6b5636" strokeWidth={1.2} />
      {/* Magma: chamber, vents, dyke and sill */}
      <g fill="#e2572b" stroke="#8e2b12" strokeWidth={2} strokeLinejoin="round">
        <path d="M152,342 C136,322 122,300 112,272 L120,270 C132,296 148,316 166,334 Z" />
        <path d="M345,341 C380,338 430,340 468,345 C430,351 380,352 345,352 Z" />
        <path d="M250,268 C285,235 330,195 362,165 L372,165 C342,205 296,245 260,282 Z" />
        <path d="M234,100 L256,100 C254,170 256,260 262,340 L228,340 C234,260 236,170 234,100 Z" />
        <ellipse cx={245} cy={366} rx={122} ry={42} />
      </g>
      <ellipse cx={245} cy={93} rx={25} ry={7} fill="#5f4436" stroke="#33241c" strokeWidth={1.5} />
      {/* Lava running down the left flank */}
      <path d="M216,92 C184,190 114,288 62,300" fill="none" stroke="#8e2b12" strokeWidth={13} strokeLinecap="round" />
      <path d="M216,92 C184,190 114,288 62,300" fill="none" stroke="#ef8a36" strokeWidth={9} strokeLinecap="round" />
    </g>
  );
}

function Atmosphere() {
  const band = (t: number, b: number) => `M10,${t} Q245,${t - 14} 480,${t} L480,${b} Q245,${b - 14} 10,${b} Z`;
  const ticks: [number, string][] = [[400, "0"], [340, "12"], [255, "50"], [175, "85"], [75, "600"]];
  const edge = "#3f4f78";
  return (
    <g>
      <path d={band(22, 75)} fill="#9d94c6" stroke={edge} strokeWidth={1.5} />
      <path d={band(75, 175)} fill="#8d9bd3" stroke={edge} strokeWidth={1.5} />
      <path d={band(175, 255)} fill="#83abdc" stroke={edge} strokeWidth={1.5} />
      <path d={band(255, 340)} fill="#9cc6e6" stroke={edge} strokeWidth={1.5} />
      <path d={band(340, 400)} fill="#bfe0f0" stroke={edge} strokeWidth={1.5} />
      {/* Ozone: about 15 to 35 km, placed to scale inside the stratosphere */}
      <path d={band(289, 333)} fill="#eec277" stroke="#a87a2a" strokeWidth={1} />
      {/* Satellite, in the upper part */}
      <g transform="translate(300,45) rotate(-14)" stroke="#3c4257" strokeWidth={1.2}>
        <rect x={-30} y={-7} width={20} height={14} fill="#5f7fc0" /><rect x={10} y={-7} width={20} height={14} fill="#5f7fc0" />
        <rect x={-10} y={-10} width={20} height={20} rx={2} fill="#d9d9de" />
      </g>
      {/* Aurora curtains */}
      <defs><linearGradient id="gc-atmosphere-layers-aurora" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stopColor="#c6a6e8" /><stop offset="0.55" stopColor="#8fe3b4" /><stop offset="1" stopColor="#5fd08e" /></linearGradient></defs>
      <path d="M78,102 C100,78 122,128 150,106 C176,86 196,124 224,96 L230,152 C206,182 178,140 152,166 C126,190 106,146 84,168 Z" fill="url(#gc-atmosphere-layers-aurora)" stroke="#2f8f60" strokeWidth={1.3} />
      {[98, 118, 136, 166, 186, 206].map((x, i) => <path key={x} d={`M${x},${[94, 102, 112, 98, 104, 104][i]} L${x + 3},${[160, 170, 174, 156, 158, 164][i]}`} fill="none" stroke="#2f8f60" strokeOpacity={0.55} strokeWidth={1.2} />)}
      {/* Burning meteors */}
      {[[120, 198], [175, 222], [225, 192]].map(([x, y], i) => <g key={i}>
        <path d={`M${x - 26},${y - 16} L${x + 2},${y - 3} L${x - 2},${y + 3} Z`} fill="#f7c76a" stroke="#a86a1a" strokeWidth={0.8} />
        <circle cx={x} cy={y} r={5} fill="#e9792f" stroke="#8e3f12" strokeWidth={1.2} /></g>)}
      {/* Clouds */}
      {[[315, 374, 1], [395, 362, .8]].map(([x, y, s], i) => <path key={i} transform={`translate(${x},${y}) scale(${s})`} d="M-40,10 C-50,-4 -30,-14 -20,-8 C-14,-22 12,-22 18,-8 C32,-14 48,-2 40,10 Z" fill="#fafafa" stroke="#7a8799" strokeWidth={1.5} />)}
      {/* Ground and a mountain as high as Everest on this scale */}
      <path d="M72,396 L132,356 L150,370 L166,362 L214,392 Z" fill="#9a8b7a" stroke="#4f4438" strokeWidth={1.8} strokeLinejoin="round" />
      <path d="M118,365 L132,356 L146,367 L137,366 L130,372 L124,366 Z" fill="#f4f6f8" stroke="#6d7480" strokeWidth={0.8} />
      <path d="M10,400 Q245,386 480,400 L480,420 L10,420 Z" fill="#8fb56a" stroke="#567a3c" strokeWidth={2} />
      {/* Height scale: km, not linear */}
      {ticks.map(([y, t]) => <g key={t}><line x1={10} x2={20} y1={y - 1} y2={y - 1} stroke="#1c2540" strokeWidth={1.5} /><text x={23} y={y === 400 ? y + 12 : y + 12} fontSize={11} fill="#1c2540">{t}</text></g>)}
      <text x={18} y={38} fontSize={11} fill="#1c2540">km</text>
    </g>
  );
}

const RC = { ign: [70, 178] as [number, number], sed: [245, 60] as [number, number], str: [420, 178] as [number, number], met: [352, 358] as [number, number], mag: [138, 358] as [number, number] };
// A shaft between two rocks: shortened at both ends, moved sideways by off.
function rcLine(a: [number, number], b: [number, number], off = 0, t0 = 60, t1 = 60): [number, number, number, number] {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]); const ux = (b[0] - a[0]) / l, uy = (b[1] - a[1]) / l; const nx = -uy * off, ny = ux * off;
  return [a[0] + ux * t0 + nx, a[1] + uy * t0 + ny, b[0] - ux * t1 + nx, b[1] - uy * t1 + ny];
}
function rcMid(a: [number, number], b: [number, number], off = 0, t = 0.42): [number, number] { const [x1, y1, x2, y2] = rcLine(a, b, off); return [Math.round(x1 + (x2 - x1) * t), Math.round(y1 + (y2 - y1) * t)]; }
const RCC = { w: ["#d0a557", "#7a5a1e"], c: ["#a5bd6a", "#55702a"], h: ["#e58a45", "#8e4a14"], m: ["#d8564a", "#8a2a22"], f: ["#6ea5da", "#2f5f8f"] };
function RockCycle() {
  const blob = "M-52,-8 C-54,-36 -24,-54 6,-50 C36,-52 56,-26 52,4 C54,32 30,52 2,50 C-28,54 -54,28 -52,-8 Z";
  const { ign, sed, str, met, mag } = RC;
  const arrows: [[number, number, number, number], string[]][] = [
    [rcLine(ign, sed), RCC.w], [rcLine(sed, str, -15), RCC.c], [rcLine(str, sed, -15), RCC.w], [rcLine(str, met), RCC.h],
    [rcLine(met, mag), RCC.m], [rcLine(mag, ign, -15), RCC.f], [rcLine(ign, mag, -15), RCC.m], [rcLine(ign, met), RCC.h], [rcLine(met, sed), RCC.w],
  ];
  return (
    <g>
      <defs>{Object.entries(RC).map(([k, p]) => <clipPath key={k} id={`gc-rock-cycle-${k}`}><path d={blob} transform={`translate(${p[0]},${p[1]})`} /></clipPath>)}</defs>
      {arrows.map(([a, c], i) => <BlockArrow key={i} a={a} fill={c[0]} stroke={c[1]} w={11} head={20} hw={25} />)}
      {/* Igneous: interlocked crystals */}
      <path d={blob} transform={`translate(${ign[0]},${ign[1]})`} fill="#c9b4b0" />
      <g clipPath="url(#gc-rock-cycle-ign)">{Array.from({ length: 70 }, (_, i) => <rect key={i} x={ign[0] - 54 + rnd(i) * 108} y={ign[1] - 54 + rnd(i + 90) * 108} width={3 + rnd(i + 7) * 7} height={3 + rnd(i + 8) * 5} transform={`rotate(${rnd(i + 3) * 90} ${ign[0]} ${ign[1]})`} fill={["#4e4a52", "#f0ece4", "#a97f76"][i % 3]} />)}</g>
      <path d={blob} transform={`translate(${ign[0]},${ign[1]})`} fill="none" stroke="#5c4a48" strokeWidth={2.4} />
      {/* Loose sediment: a heap of grains */}
      <path d="M-62,34 C-44,-2 -20,-30 2,-30 C26,-30 46,0 64,34 C30,44 -30,44 -62,34 Z" transform={`translate(${sed[0]},${sed[1]})`} fill="#dcc48c" stroke="#7d6636" strokeWidth={2.2} />
      {Array.from({ length: 46 }, (_, i) => { const u = rnd(i + 20), v = rnd(i + 60); const y = -24 + v * 58; const half = 8 + (y + 30) * 0.8; return <circle key={i} cx={sed[0] + (u - 0.5) * 2 * half} cy={sed[1] + y} r={1.5 + rnd(i) * 2.6} fill={["#a88a4e", "#c9a15e", "#8f7a5a", "#eedcac"][i % 4]} stroke="#6b5630" strokeWidth={0.5} />; })}
      {/* Sedimentary: flat beds */}
      <g clipPath="url(#gc-rock-cycle-str)">{[0, 1, 2, 3, 4, 5].map((i) => <rect key={i} x={str[0] - 56} y={str[1] - 56 + i * 19} width={112} height={19} fill={["#e0c48e", "#c9a26a", "#ecd9ae", "#b58f5c", "#dcbc82", "#c59e68"][i]} stroke="#7f6236" strokeWidth={0.8} />)}</g>
      <path d={blob} transform={`translate(${str[0]},${str[1]})`} fill="none" stroke="#6b5230" strokeWidth={2.4} />
      {/* Metamorphic: squeezed, wavy bands */}
      <g clipPath="url(#gc-rock-cycle-met)"><rect x={met[0] - 56} y={met[1] - 56} width={112} height={112} fill="#9fa7b6" />{[0, 1, 2, 3, 4, 5, 6].map((i) => <path key={i} d={`M${met[0] - 60},${met[1] - 48 + i * 16} q15,-14 30,0 t30,0 t30,0 t30,0`} fill="none" stroke={i % 2 ? "#4e5a6e" : "#e4e6ea"} strokeWidth={5} />)}</g>
      <path d={blob} transform={`translate(${met[0]},${met[1]})`} fill="none" stroke="#3f4858" strokeWidth={2.4} />
      {/* Magma: molten rock */}
      <path d={blob} transform={`translate(${mag[0]},${mag[1]})`} fill="#e2572b" stroke="#8e2b12" strokeWidth={2.4} />
      <path d="M-30,-18 C-12,-32 18,-26 30,-10 C40,8 20,20 8,12 C-6,4 -14,24 -28,14 C-40,6 -40,-8 -30,-18 Z" transform={`translate(${mag[0]},${mag[1]})`} fill="#f4a33b" stroke="#c0601a" strokeWidth={1} />
    </g>
  );
}

function PlateBoundaries() {
  const arrow = { fill: "#fbf7ea", stroke: "#3a3a3a", w: 7, head: 13, hw: 17 };
  const mantle = "#e9a56c"; const ocean = "#79b2de"; const oceanic = "#7d7d86"; const cont = "#b89568";
  return (
    <g>
      <defs>
        <clipPath id="gc-plate-boundaries-a"><rect x={10} y={10} width={470} height={115} rx={8} /></clipPath>
        <clipPath id="gc-plate-boundaries-b"><rect x={10} y={132} width={470} height={146} rx={8} /></clipPath>
      </defs>
      {/* Divergent: plates part, magma rises, a ridge forms */}
      <g clipPath="url(#gc-plate-boundaries-a)"><g transform="translate(0,-8)">
        <rect x={10} y={10} width={470} height={128} fill={ocean} />
        <rect x={10} y={88} width={470} height={50} fill={mantle} />
        <path d="M10,88 C120,86 195,74 238,48 L238,80 C190,104 110,116 10,118 Z" fill={oceanic} stroke="#3c3c44" strokeWidth={1.8} />
        <path d="M480,88 C370,86 295,74 252,48 L252,80 C300,104 380,116 480,118 Z" fill={oceanic} stroke="#3c3c44" strokeWidth={1.8} />
        <path d="M239,56 L251,56 C252,80 262,110 285,140 L205,140 C228,110 238,80 239,56 Z" fill="#e2572b" stroke="#8e2b12" strokeWidth={1.6} />
      </g></g>
      <rect x={10} y={10} width={470} height={115} rx={8} fill="none" stroke="#3f4a5a" strokeWidth={2} />
      <BlockArrow a={[135, 92, 55, 95]} {...arrow} /><BlockArrow a={[355, 92, 435, 95]} {...arrow} />
      {/* Convergent: an ocean plate sinks under a continent */}
      <g clipPath="url(#gc-plate-boundaries-b)">
        <rect x={10} y={132} width={470} height={146} fill={mantle} />
        <rect x={10} y={132} width={470} height={44} fill="#d5e8f2" />
        <rect x={10} y={176} width={290} height={40} fill={ocean} stroke="#3c6d96" strokeWidth={1} />
        <path d="M10,196 L215,200 C240,202 250,212 260,218 C300,238 340,262 382,290 L340,290 C300,264 262,246 226,226 L10,224 Z" fill={oceanic} stroke="#3c3c44" strokeWidth={1.8} />
        <path d="M258,216 C264,205 272,190 286,174 L480,168 L480,248 L332,248 C312,238 284,228 258,216 Z" fill={cont} stroke="#5f4a2a" strokeWidth={1.8} />
        <path d="M392,150 L406,150 C406,200 410,240 424,262 C428,274 412,284 396,282 C378,280 370,270 382,258 C392,240 392,200 392,160 Z" fill="#e2572b" stroke="#8e2b12" strokeWidth={1.5} />
        <path d="M335,172 C356,162 378,150 390,140 L408,140 C420,150 444,162 465,170 Z" fill="#a08c78" stroke="#4d3e33" strokeWidth={1.8} />
        <path d="M393,141 L405,141 L407,174 L391,174 Z" fill="#e2572b" stroke="#8e2b12" strokeWidth={1.2} />
      </g>
      <rect x={10} y={132} width={470} height={146} rx={8} fill="none" stroke="#3f4a5a" strokeWidth={2} />
      <BlockArrow a={[70, 210, 160, 211]} {...arrow} /><BlockArrow a={[290, 245, 335, 272]} {...arrow} /><BlockArrow a={[470, 222, 420, 222]} {...arrow} />
      {/* Transform: two blocks slide past each other, seen from above */}
      <path d="M20,400 L64,325 L250,325 L206,400 Z" fill="#a9c47f" stroke="#4f6a35" strokeWidth={2} />
      <path d="M20,400 L206,400 L206,420 L20,420 Z" fill={cont} stroke="#5f4a2a" strokeWidth={2} />
      <path d="M206,400 L219,377.5 L219,397.5 L206,420 Z" fill="#8a6e48" stroke="#5f4a2a" strokeWidth={1.5} />
      <path d="M219,377.5 L263,302.5 L470,302.5 L426,377.5 Z" fill="#bdd293" stroke="#4f6a35" strokeWidth={2} />
      <path d="M219,377.5 L426,377.5 L426,397.5 L219,397.5 Z" fill="#c8a678" stroke="#5f4a2a" strokeWidth={2} />
      <path d="M426,377.5 L470,302.5 L470,322.5 L426,397.5 Z" fill="#a08660" stroke="#5f4a2a" strokeWidth={1.5} />
      <path d="M206,400 L263,302.5" fill="none" stroke="#b22a1e" strokeWidth={3.5} />
      <BlockArrow a={[148, 338, 118, 390]} {...arrow} /><BlockArrow a={[318, 368, 348, 316]} {...arrow} />
    </g>
  );
}

function RiverCourse() {
  const water = "#4f93d1"; const w2 = "#2d6aa6";
  const river = (d: string, w: number, key?: string) => <g key={key}><path d={d} fill="none" stroke={w2} strokeWidth={w + 2.4} strokeLinecap="round" strokeLinejoin="round" /><path d={d} fill="none" stroke={water} strokeWidth={w} strokeLinecap="round" strokeLinejoin="round" /></g>;
  return (
    <g>
      <defs><clipPath id="gc-river-course-map"><rect x={10} y={10} width={470} height={410} rx={8} /></clipPath></defs>
      <g clipPath="url(#gc-river-course-map)">
        <rect x={10} y={10} width={470} height={410} fill="#b4cf8c" />
        {/* Sea */}
        <path d="M205,425 C270,398 330,392 372,368 C420,345 470,320 485,280 L485,425 Z" fill="#6eaede" stroke="#2d6aa6" strokeWidth={2} />
        {/* Mountains */}
        <path d="M5,5 L395,5 C405,40 385,72 345,88 C318,100 290,96 262,112 C220,126 190,110 165,130 C130,150 70,132 5,150 Z" fill="#a8927a" stroke="#5f4e3c" strokeWidth={2} />
        {[[80, 22, 46, 86], [160, 18, 48, 74], [320, 16, 42, 70], [250, 28, 40, 66]].map(([x, y, w, h], i) => <g key={i}>
          <path d={`M${x - w},${y + h} L${x},${y} L${x + w},${y + h} Z`} fill="#94806a" stroke="#5f4e3c" strokeWidth={1.6} strokeLinejoin="round" />
          <path d={`M${x - w * 0.32},${y + h * 0.32} L${x},${y} L${x + w * 0.32},${y + h * 0.32} L${x + w * 0.1},${y + h * 0.25} L${x},${y + h * 0.36} L${x - w * 0.12},${y + h * 0.25} Z`} fill="#f4f6f8" stroke="#7c848c" strokeWidth={0.8} /></g>)}
        {/* Floodplain */}
        <path d="M150,225 C210,205 300,210 330,250 C350,280 360,310 345,335 C330,370 280,395 205,422 L118,422 C100,370 110,270 150,225 Z" fill="#d6e4a4" stroke="#8ea35a" strokeWidth={1.5} />
        {/* Delta: a fan of sediment pushing into the sea */}
        <path d="M322,318 C340,312 372,312 400,312 C430,320 462,332 470,346 C450,380 420,400 396,412 C360,420 322,412 300,398 C306,370 312,340 322,318 Z" fill="#e3d29a" stroke="#9a8444" strokeWidth={1.8} />
        {/* Tributary and upper river */}
        {river("M322,72 C312,105 272,130 248,150 C226,170 208,186 190,205", 4)}
        {river("M95,56 C112,74 82,92 104,110 C116,120 130,118 135,134", 4)}
        {/* Waterfall on a rock step */}
        <path d="M104,134 L168,134 L172,158 L100,158 Z" fill="#7d6a58" stroke="#463a2e" strokeWidth={1.8} strokeLinejoin="round" />
        <path d="M129,132 L141,132 L143,160 L127,160 Z" fill="#dff1fb" stroke={w2} strokeWidth={1.4} />
        {/* Middle course */}
        {river("M135,160 C140,184 172,186 190,205 C176,230 196,252 226,240", 7)}
        {/* Lower course with meanders */}
        {river("M226,240 C266,226 298,232 288,264 C280,290 236,270 226,294 C218,316 270,326 332,316", 11)}
        {/* Distributaries */}
        {river("M332,316 C338,350 345,380 342,412", 5)}{river("M332,316 C365,340 385,375 395,410", 6)}{river("M332,316 C380,322 425,335 462,350", 5)}
        {/* Oxbow lake: a cut-off bend */}
        <path d="M150,272 C128,284 130,324 160,330 C186,334 196,316 190,306" fill="none" stroke={w2} strokeWidth={10} strokeLinecap="round" />
        <path d="M150,272 C128,284 130,324 160,330 C186,334 196,316 190,306" fill="none" stroke={water} strokeWidth={7.6} strokeLinecap="round" />
        {/* Source spring */}
        <circle cx={95} cy={56} r={5} fill="#a9d8f4" stroke={w2} strokeWidth={1.6} />
      </g>
      <rect x={10} y={10} width={470} height={410} rx={8} fill="none" stroke="#4f5a48" strokeWidth={2} />
    </g>
  );
}

function SoilProfile() {
  const edge = (y: number, a: number) => `C130,${y - a} 210,${y + a} 300,${y} C350,${y - a} 410,${y + a} 460,${y}`;
  const rev = (y: number, a: number) => `C410,${y + a} 350,${y - a} 300,${y} C210,${y + a} 130,${y - a} 30,${y}`;
  const hz = (t: number, b: number, a: number) => `M30,${t} ${edge(t, a)} L460,${b} ${rev(b, a)} Z`;
  return (
    <g>
      <defs><clipPath id="gc-soil-profile-c"><path d={hz(262, 346, 8)} /></clipPath><clipPath id="gc-soil-profile-b"><path d={hz(172, 262, 7)} /></clipPath><clipPath id="gc-soil-profile-r"><path d={hz(346, 414, 7)} /></clipPath></defs>
      <path d={hz(346, 414, 7)} fill="#8f9299" stroke="#3f4248" strokeWidth={2.4} />
      <g clipPath="url(#gc-soil-profile-r)" fill="none" stroke="#50535a" strokeWidth={1.6}>
        <path d="M80,340 L100,380 L90,420 M180,340 L170,375 L195,420 M280,345 L300,385 L285,420 M390,340 L375,380 L400,420 M30,385 L100,380 L170,375 M300,385 L375,380 L460,388" />
      </g>
      <path d={hz(262, 346, 8)} fill="#cdb78f" stroke="#6f5c3a" strokeWidth={2} />
      <g clipPath="url(#gc-soil-profile-c)">{Array.from({ length: 34 }, (_, i) => <ellipse key={i} cx={36 + rnd(i + 5) * 418} cy={264 + ((i * 37) % 84)} rx={12 + rnd(i) * 15} ry={8 + rnd(i + 2) * 9} transform={`rotate(${rnd(i + 9) * 60 - 30} ${36 + rnd(i + 5) * 418} ${264 + ((i * 37) % 84)})`} fill="#979aa0" stroke="#4f525a" strokeWidth={1.4} />)}</g>
      <path d={hz(172, 262, 7)} fill="#b98d58" stroke="#694a22" strokeWidth={2} />
      <g clipPath="url(#gc-soil-profile-b)">{Array.from({ length: 28 }, (_, i) => <ellipse key={i} cx={36 + rnd(i + 40) * 418} cy={176 + ((i * 31) % 88)} rx={3 + rnd(i + 3) * 4} ry={2.4 + rnd(i + 6) * 2.4} fill="#90939a" stroke="#50535a" strokeWidth={0.8} />)}</g>
      <path d={hz(90, 172, 6)} fill="#8d6a45" stroke="#4d3620" strokeWidth={2} />
      <path d={hz(50, 90, 4)} fill="#6d5238" stroke="#3a2a1a" strokeWidth={2} />
      {/* Grass and its roots */}
      <g fill="none" stroke="#e8dcc0" strokeLinecap="round" strokeWidth={2.2}>
        {[75, 170, 265, 360, 430].map((x, i) => <path key={x} d={`M${x},52 C${x - 6},86 ${x + 12},108 ${x + 2},${130 + (i % 3) * 22} M${x + 1},72 C${x + 18},92 ${x + 26},112 ${x + 26},128 M${x},84 C${x - 18},104 ${x - 24},120 ${x - 22},140`} />)}
      </g>
      <g fill="#7eb35a" stroke="#3e6a24" strokeWidth={1}>
        {Array.from({ length: 58 }, (_, i) => { const x = 34 + i * 7.3; const h = 16 + rnd(i) * 18; const s = (rnd(i + 4) - 0.5) * 10; return <path key={i} d={`M${x - 3},54 Q${x + s * 0.3},${50 - h * 0.5} ${x + s},${50 - h} Q${x + s * 0.6},${50 - h * 0.4} ${x + 3},54 Z`} />; })}
      </g>
    </g>
  );
}

function SolarSystem() {
  // Sizes are true to each other: Earth radius 8, so the Sun has radius 872 and shows as an edge.
  const P = { mercury: [52, 240, 3.06], venus: [72, 240, 7.6], earth: [96, 240, 8], mars: [120, 240, 4.26], jupiter: [240, 110, 89.7], saturn: [320, 318, 75.6], uranus: [390, 76, 32.1], neptune: [446, 160, 31.1] } as Record<string, number[]>;
  const [jx, jy, jr] = P.jupiter; const [sx, sy, sr] = P.saturn;
  const ring = "M-172,0 A172,36 0 1 1 172,0 A172,36 0 1 1 -172,0 Z M-112,0 A112,22 0 1 0 112,0 A112,22 0 1 0 -112,0 Z";
  return (
    <g>
      <defs>
        <clipPath id="gc-solar-system-sun"><rect x={10} y={10} width={470} height={410} /></clipPath>
        <clipPath id="gc-solar-system-j"><circle cx={jx} cy={jy} r={jr} /></clipPath>
        <clipPath id="gc-solar-system-front"><rect x={-200} y={0} width={400} height={60} /></clipPath>
      </defs>
      <circle cx={-845} cy={215} r={872} fill="#f4b73d" stroke="#b5701a" strokeWidth={2.5} clipPath="url(#gc-solar-system-sun)" />
      {/* Asteroid belt: a ring of small rocks between Mars and Jupiter */}
      {Array.from({ length: 34 }, (_, i) => <circle key={i} cx={134 + rnd(i) * 10 - Math.pow((i * 12 + 14 - 215) / 400, 2) * 30} cy={14 + i * 12} r={1.4 + rnd(i + 5) * 1.4} fill="#a09a8e" stroke="#5c574e" strokeWidth={0.6} />)}
      <circle cx={P.mercury[0]} cy={P.mercury[1]} r={P.mercury[2]} fill="#a7a29a" stroke="#5c5850" strokeWidth={1} />
      <circle cx={P.venus[0]} cy={P.venus[1]} r={P.venus[2]} fill="#e6c98a" stroke="#8c6f34" strokeWidth={1.2} />
      <circle cx={P.earth[0]} cy={P.earth[1]} r={P.earth[2]} fill="#5ea6dc" stroke="#2a5f8c" strokeWidth={1.2} />
      <path d={`M${P.earth[0] - 5},${P.earth[1] - 3} q3,-4 6,-1 q-1,4 -4,5 Z M${P.earth[0] + 1},${P.earth[1] + 2} q3,-1 5,1 q-1,3 -4,3 Z`} fill="#8fb56a" />
      <circle cx={P.mars[0]} cy={P.mars[1]} r={P.mars[2]} fill="#d0764a" stroke="#7d3c20" strokeWidth={1.2} />
      <circle cx={jx} cy={jy} r={jr} fill="#e4c9a0" />
      <g clipPath="url(#gc-solar-system-j)">
        {[-68, -44, -18, 12, 36, 62].map((d, i) => <path key={d} d={`M${jx - 95},${jy + d} Q${jx},${jy + d + 8} ${jx + 95},${jy + d}`} fill="none" stroke={["#b58d62", "#c9a075", "#a87850", "#b58a60", "#c9a678", "#a88358"][i]} strokeWidth={[8, 7, 13, 13, 7, 8][i]} />)}
        <ellipse cx={jx + 28} cy={jy + 30} rx={15} ry={9} fill="#c8603a" stroke="#8a3a1c" strokeWidth={1} />
      </g>
      <circle cx={jx} cy={jy} r={jr} fill="none" stroke="#7d5a34" strokeWidth={2} />
      <g transform={`translate(${sx},${sy}) rotate(-24)`}>
        <path d={ring} fillRule="evenodd" fill="#d6c6a0" stroke="#7d6c44" strokeWidth={1.2} />
        <circle r={sr} fill="#e8d6a4" stroke="#8c7846" strokeWidth={2} />
        {[-44, -18, 12, 40].map((d) => <path key={d} d={`M${-Math.sqrt(sr * sr - d * d)},${d} Q0,${d + 8} ${Math.sqrt(sr * sr - d * d)},${d}`} fill="none" stroke="#c4ad78" strokeWidth={6} />)}
        <g clipPath="url(#gc-solar-system-front)"><path d={ring} fillRule="evenodd" fill="#d6c6a0" stroke="#7d6c44" strokeWidth={1.2} /></g>
      </g>
      <circle cx={P.uranus[0]} cy={P.uranus[1]} r={P.uranus[2]} fill="#a8dde0" stroke="#4d8c90" strokeWidth={1.8} />
      <circle cx={P.neptune[0]} cy={P.neptune[1]} r={P.neptune[2]} fill="#6d8fdb" stroke="#2f4a96" strokeWidth={1.8} />
      {/* Order from the Sun */}
      {["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"].map((n, i) => {
        const [x, y, r] = P[n]; const big = r > 20; return <text key={n} x={big ? x : x} y={big ? y + r + 13 : y - r - 5} textAnchor="middle" fontSize={11} fill="currentColor">{i + 1}</text>;
      })}
    </g>
  );
}

const MP = { cx: 265, cy: 215, orbit: 90, outer: 170 };
// The lit part of a disc: side +1 lit right, -1 lit left; k: 0 half, >0 crescent, <0 gibbous.
function litPath(x: number, y: number, r: number, side: number, k: number) {
  const s1 = side > 0 ? 1 : 0;
  const back = k === 0 ? `L${x},${y - r}` : `A${Math.abs(k) * r},${r} 0 0 ${(k > 0) === (side > 0) ? 0 : 1} ${x},${y - r}`;
  return `M${x},${y - r} A${r},${r} 0 0 ${s1} ${x},${y + r} ${back} Z`;
}
const PHASES: [string, number, number, number][] = [
  ["new", 180, 0, 0], ["waxing-crescent", 135, 1, 0.5], ["first-quarter", 90, 1, 0], ["waxing-gibbous", 45, 1, -0.5],
  ["full", 0, 0, 0], ["waning-gibbous", -45, -1, -0.5], ["last-quarter", -90, -1, 0], ["waning-crescent", -135, -1, 0.5],
];
function MoonPhases() {
  const { cx, cy, orbit, outer } = MP; const dark = "#6a7186", lit = "#f3edc9", lim = "#3f4558";
  return (
    <g>
      <defs><clipPath id="gc-moon-phases-c"><rect x={10} y={10} width={470} height={410} /></clipPath></defs>
      <circle cx={-600} cy={cy} r={635} fill="#f4b73d" stroke="#b5701a" strokeWidth={2.5} clipPath="url(#gc-moon-phases-c)" />
      {[60, 135, 295, 370].map((y) => <BlockArrow key={y} a={[Math.abs(y - 215) > 100 ? 26 : 38, y, y === 135 || y === 295 ? 92 : 118, y]} fill="#f6cf6e" stroke="#a8761c" w={5} head={12} hw={14} />)}
      <circle cx={cx} cy={cy} r={orbit} fill="none" stroke="#8e96aa" strokeWidth={4} />
      {PHASES.map(([n, a]) => { const [x0, y0] = polar(cx, cy, orbit + 19, a); const [x1, y1] = polar(cx, cy, outer - 25, a); return <line key={n} x1={x0} y1={y0} x2={x1} y2={y1} stroke="#8e96aa" strokeWidth={1.4} strokeDasharray="3 5" />; })}
      {/* Earth, sunward half lit */}
      <circle cx={cx} cy={cy} r={34} fill="#3f6a9c" stroke="#23405f" strokeWidth={2} />
      <path d={litPath(cx, cy, 34, -1, 0)} fill="#6db2e6" />
      <path d={`M${cx - 22},${cy - 18} q10,-8 16,-1 q2,10 -6,14 q-6,8 -12,2 Z M${cx - 14},${cy + 10} q8,-4 12,3 q0,8 -6,10 q-6,-3 -6,-13 Z`} fill="#8fb56a" stroke="#567a3c" strokeWidth={0.8} />
      <circle cx={cx} cy={cy} r={34} fill="none" stroke="#23405f" strokeWidth={2} />
      {/* The Moon in its orbit: always its sunward half lit */}
      {PHASES.map(([n, a]) => { const [x, y] = polar(cx, cy, orbit, a); return <g key={n}><circle cx={x} cy={y} r={15} fill={dark} stroke={lim} strokeWidth={1.6} /><path d={litPath(x, y, 15, -1, 0)} fill={lit} stroke={lim} strokeWidth={0.8} /></g>; })}
      {/* Direction of travel, counterclockwise seen from above the north */}
      {[22.5, 112.5, 202.5, -67.5].map((a) => { const [x, y] = polar(cx, cy, orbit, a); return <polygon key={a} points="-7,-7 7,0 -7,7" transform={`translate(${x},${y}) rotate(${a - 90})`} fill="#8e96aa" stroke={lim} strokeWidth={1} />; })}
      {/* How each phase looks from Earth, northern hemisphere */}
      {PHASES.map(([n, a, side, k]) => { const [x, y] = polar(cx, cy, outer, a); const full = n === "full"; return <g key={n}><circle cx={x} cy={y} r={22} fill={full ? lit : dark} stroke={lim} strokeWidth={1.8} />{side !== 0 && <path d={litPath(x, y, 22, side, k)} fill={lit} stroke={lim} strokeWidth={0.8} />}</g>; })}
    </g>
  );
}

const TILT = 23.4;
function SeasonEarth({ x, y, r, light }: { x: number; y: number; r: number; light: "right" | "left" | "far-near" | "far-away" }) {
  const bright = "#6db2e6", night = "#3f5f8e";
  const crescent = `M${-r},0 A${r},${r} 0 0 1 ${r},0 A${r},${r * 0.55} 0 0 0 ${-r},0 Z`;
  return (
    <g transform={`translate(${x},${y})`}>
      <circle r={r} fill={light === "far-near" ? bright : night} />
      {light === "right" && <path d={`M0,${-r} A${r},${r} 0 0 1 0,${r} Z`} fill={bright} />}
      {light === "left" && <path d={`M0,${-r} A${r},${r} 0 0 0 0,${r} Z`} fill={bright} />}
      {light === "far-near" && <path d={crescent} fill={night} />}
      {light === "far-away" && <path d={crescent} fill={bright} />}
      <circle r={r} fill="none" stroke="#23405f" strokeWidth={2} />
      <g transform={`rotate(${TILT})`}>
        <path d={`M${-r},0 A${r},${r * 0.28} 0 0 0 ${r},0`} fill="none" stroke="#fbf3cf" strokeWidth={2.4} />
        <line x1={0} x2={0} y1={-r - 16} y2={r + 16} stroke="#23405f" strokeWidth={4} />
        <line x1={0} x2={0} y1={-r - 15} y2={r + 15} stroke="#e7a93f" strokeWidth={2} />
      </g>
      <text x={(r + 26) * Math.sin(rad(TILT))} y={-(r + 26) * Math.cos(rad(TILT)) + 4} textAnchor="middle" fontSize={12} fill="currentColor">N</text>
      <text x={-(r + 26) * Math.sin(rad(TILT))} y={(r + 26) * Math.cos(rad(TILT)) + 4} textAnchor="middle" fontSize={12} fill="currentColor">S</text>
    </g>
  );
}
function Seasons() {
  const cx = 245, cy = 215, rx = 185, ry = 142, r = 34; const ray = { fill: "#f6cf6e", stroke: "#a8761c", w: 6, head: 13, hw: 15 };
  return (
    <g>
      <ellipse cx={cx} cy={cy} rx={rx} ry={ry} fill="none" stroke="#8e96aa" strokeWidth={4} />
      {[[-140, 1], [-40, 1], [40, 1], [140, 1]].map(([a]) => { const x = cx + rx * Math.cos(rad(a)), y = cy + ry * Math.sin(rad(a)); const tx = -rx * Math.sin(rad(a)), ty = ry * Math.cos(rad(a)); const dir = (Math.atan2(-ty, -tx) * 180) / Math.PI; return <polygon key={a} points="-8,-8 8,0 -8,8" transform={`translate(${x},${y}) rotate(${dir})`} fill="#8e96aa" stroke="#3f4558" strokeWidth={1} />; })}
      <circle cx={cx} cy={cy} r={58} fill="#f4b73d" stroke="#b5701a" strokeWidth={3} />
      <BlockArrow a={[cx - 62, cy, cx - 145, cy]} {...ray} /><BlockArrow a={[cx + 62, cy, cx + 145, cy]} {...ray} />
      <BlockArrow a={[cx, cy - 62, cx, cy - 102]} {...ray} /><BlockArrow a={[cx, cy + 62, cx, cy + 102]} {...ray} />
      <SeasonEarth x={cx - rx} y={cy} r={r} light="right" />
      <SeasonEarth x={cx + rx} y={cy} r={r} light="left" />
      <SeasonEarth x={cx} y={cy - ry} r={r} light="far-near" />
      <SeasonEarth x={cx} y={cy + ry} r={r} light="far-away" />
    </g>
  );
}

// Tangents between a big light and a small body on the same horizontal line.
function tangents(sx: number, R: number, mx: number, r: number, cy: number) {
  const D = mx - sx; const a = Math.asin((R - r) / D), b = Math.asin((R + r) / D);
  const pt = (x: number, rad_: number, ang: number, sign: number): [number, number] => [x + rad_ * Math.sin(ang), cy + sign * rad_ * Math.cos(ang)];
  return {
    apex: mx + (r * D) / (R - r),
    outerSun: (sign: number) => pt(sx, R, a, sign), outerBody: (sign: number) => pt(mx, r, a, sign),
    innerSun: (sign: number) => pt(sx, R, b, sign), innerBody: (sign: number) => pt(mx, r, -b, -sign),
    slopeA: Math.tan(a), slopeB: Math.tan(b),
  };
}
const SUN = { fill: "#f4b73d", stroke: "#b5701a" };
function GlobeLand({ x, y, r, id }: { x: number; y: number; r: number; id: string }) {
  return (
    <g>
      <defs><clipPath id={id}><circle cx={x} cy={y} r={r} /></clipPath></defs>
      <circle cx={x} cy={y} r={r} fill="#6db2e6" />
      <g clipPath={`url(#${id})`}>
        <path d={`M${x - r * 0.8},${y - r * 0.6} q${r * 0.5},${-r * 0.5} ${r},${-r * 0.2} q${r * 0.1},${r * 0.5} ${-r * 0.4},${r * 0.6} q${-r * 0.5},${r * 0.3} ${-r * 0.6},${-r * 0.4} Z`} fill="#8fb56a" stroke="#567a3c" strokeWidth={1} />
        <path d={`M${x + r * 0.05},${y + r * 0.15} q${r * 0.5},${-r * 0.25} ${r * 0.7},${r * 0.15} q${-r * 0.05},${r * 0.45} ${-r * 0.4},${r * 0.6} q${-r * 0.4},${-r * 0.2} ${-r * 0.3},${-r * 0.75} Z`} fill="#8fb56a" stroke="#567a3c" strokeWidth={1} />
        <rect x={x} y={y - r} width={r} height={r * 2} fill="#27406b" fillOpacity={0.5} />
      </g>
      <circle cx={x} cy={y} r={r} fill="none" stroke="#23405f" strokeWidth={2.4} />
    </g>
  );
}

function SolarEclipse() {
  const cy = 215, S = -24, R = 84.6, M = 276, r = 16, E = 410, er = 70;
  const t = tangents(S, R, M, r, cy); const far = E - er + 16; const orb = E - M; const ang = 60;
  const up = (x: number) => t.innerBody(1)[1] - (x - t.innerBody(1)[0]) * t.slopeB; const dn = (x: number) => 2 * cy - up(x);
  const a1 = t.outerBody(-1), a2 = t.outerBody(1); const b1 = t.innerBody(-1), b2 = t.innerBody(1);
  const ray = { fill: "#f6cf6e", stroke: "#a8761c", w: 6, head: 14, hw: 16 };
  return (
    <g>
      <defs><clipPath id="gc-solar-eclipse-c"><rect x={10} y={10} width={470} height={410} /></clipPath><clipPath id="gc-solar-eclipse-e"><circle cx={E} cy={cy} r={er} /></clipPath></defs>
      <path d={`M${E - orb * Math.cos(rad(ang))},${cy - orb * Math.sin(rad(ang))} A${orb},${orb} 0 0 0 ${E - orb * Math.cos(rad(ang))},${cy + orb * Math.sin(rad(ang))}`} fill="none" stroke="#8e96aa" strokeWidth={3.5} />
      <circle cx={S} cy={cy} r={R} {...SUN} strokeWidth={3} clipPath="url(#gc-solar-eclipse-c)" />
      {/* Rays past the edge of the Moon */}
      <g stroke="#cf9328" strokeWidth={1.4} fill="none" clipPath="url(#gc-solar-eclipse-c)">
        <path d={`M${t.outerSun(-1)[0]},${t.outerSun(-1)[1]} L${a1[0]},${a1[1]} M${t.outerSun(1)[0]},${t.outerSun(1)[1]} L${a2[0]},${a2[1]}`} />
        <path d={`M${t.innerSun(-1)[0]},${t.innerSun(-1)[1]} L${b1[0]},${b1[1]} M${t.innerSun(1)[0]},${t.innerSun(1)[1]} L${b2[0]},${b2[1]}`} />
      </g>
      {/* Penumbra, then umbra */}
      <path d={`M${b2[0]},${b2[1]} L${far},${up(far)} L${far},${dn(far)} L${b1[0]},${b1[1]} Z`} fill="#a9aebd" stroke="#6a7186" strokeWidth={1.2} clipPath="url(#gc-solar-eclipse-c)" />
      <path d={`M${a1[0]},${a1[1]} L${t.apex},${cy} L${a2[0]},${a2[1]} Z`} fill="#5b6074" stroke="#2f3342" strokeWidth={1.2} />
      <BlockArrow a={[70, 215, 246, 215]} {...ray} />
      <BlockArrow a={[66, 160, 172, 176]} {...ray} /><BlockArrow a={[66, 270, 172, 254]} {...ray} />
      <circle cx={M} cy={cy} r={r} fill="#b7b9bf" stroke="#4f525a" strokeWidth={2} />
      <path d={`M${M},${cy - r} A${r},${r} 0 0 1 ${M},${cy + r} Z`} fill="#6a7186" />
      <circle cx={M} cy={cy} r={r} fill="none" stroke="#4f525a" strokeWidth={2} />
      <GlobeLand x={E} y={cy} r={er} id="gc-solar-eclipse-land" />
      {/* Where the shadows land on Earth's surface */}
      <g clipPath="url(#gc-solar-eclipse-e)">
        <ellipse cx={E - er + 12} cy={cy} rx={28} ry={cy - up(E - er)} fill="#c3c7d3" fillOpacity={0.85} stroke="#6a7186" strokeWidth={1.2} />
        <ellipse cx={E - er + 5} cy={cy} rx={7} ry={8} fill="#50556a" stroke="#23283a" strokeWidth={1.2} />
      </g>
      <circle cx={E} cy={cy} r={er} fill="none" stroke="#23405f" strokeWidth={2.4} />
    </g>
  );
}

function LunarEclipse() {
  const cy = 215, S = -30, R = 89, E = 230, er = 60, Mx = 420, mr = 15;
  const t = tangents(S, R, E, er, cy); const far = 480;
  const a1 = t.outerBody(-1), a2 = t.outerBody(1); const b1 = t.innerBody(-1), b2 = t.innerBody(1);
  const upIn = (x: number) => b2[1] - (x - b2[0]) * t.slopeB; const dnIn = (x: number) => 2 * cy - upIn(x);
  const upOut = (x: number) => a1[1] + (x - a1[0]) * t.slopeA; const dnOut = (x: number) => 2 * cy - upOut(x);
  const orb = Mx - E; const ang = 58;
  const ray = { fill: "#f6cf6e", stroke: "#a8761c", w: 6, head: 14, hw: 16 };
  return (
    <g>
      <defs><clipPath id="gc-lunar-eclipse-c"><rect x={10} y={10} width={470} height={410} /></clipPath></defs>
      <path d={`M${b2[0]},${b2[1]} L${far},${upIn(far)} L${far},${dnIn(far)} L${b1[0]},${b1[1]} Z`} fill="#b9bdca" stroke="#6a7186" strokeWidth={1.2} clipPath="url(#gc-lunar-eclipse-c)" />
      <path d={`M${a1[0]},${a1[1]} L${far},${upOut(far)} L${far},${dnOut(far)} L${a2[0]},${a2[1]} Z`} fill="#6a6f84" stroke="#2f3342" strokeWidth={1.2} />
      <path d={`M${E + orb * Math.cos(rad(ang))},${cy - orb * Math.sin(rad(ang))} A${orb},${orb} 0 0 1 ${E + orb * Math.cos(rad(ang))},${cy + orb * Math.sin(rad(ang))}`} fill="none" stroke="#3f4558" strokeWidth={4.5} />
      <path d={`M${E + orb * Math.cos(rad(ang))},${cy - orb * Math.sin(rad(ang))} A${orb},${orb} 0 0 1 ${E + orb * Math.cos(rad(ang))},${cy + orb * Math.sin(rad(ang))}`} fill="none" stroke="#e3e5ec" strokeWidth={2} />
      <circle cx={S} cy={cy} r={R} {...SUN} strokeWidth={3} clipPath="url(#gc-lunar-eclipse-c)" />
      <BlockArrow a={[66, 160, 158, 170]} {...ray} /><BlockArrow a={[66, 215, 160, 215]} {...ray} /><BlockArrow a={[66, 270, 158, 260]} {...ray} />
      <GlobeLand x={E} y={cy} r={er} id="gc-lunar-eclipse-land" />
      <circle cx={Mx} cy={cy} r={mr} fill="#b5592f" stroke="#6e2f14" strokeWidth={2} />
    </g>
  );
}

// The Sun and the belt are labelled through the clear band between Jupiter (to y 200) and
// Saturn (from y 242); the planets are numbered in the drawing and listed as a key.
const planetAnchors = { sun: [18, 208], mercury: [52, 240], venus: [72, 240], earth: [96, 240], mars: [120, 240], "asteroid-belt": [140, 230], jupiter: [270, 80], saturn: [320, 318], uranus: [390, 76], neptune: [446, 160] } as Record<string, [number, number]>;
const moonAnchors: Record<string, [number, number]> = { sunlight: [70, 60], earth: [MP.cx, MP.cy], orbit: [MP.cx + 64, MP.cy + 64], "moon-in-orbit": [MP.cx - 6, MP.cy + 90] };
PHASES.forEach(([n, a, side, k]) => { const [x, y] = polar(MP.cx, MP.cy, MP.outer, a); moonAnchors[n] = [Math.round(x + side * (k === 0.5 ? 16 : 8)), Math.round(y)]; });
moonAnchors.orbit = polar(MP.cx, MP.cy, MP.orbit, 22.5 - 0.1 + 40).map(Math.round) as [number, number];

export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Record<string, [number, number]>; key?: string[] }> = {
  "earth-layers": { draw: EarthLayers, anchors: { crust: polar(EL.cx, EL.cy, 195, -75), "upper-mantle": polar(EL.cx, EL.cy, 184, -48), "lower-mantle": polar(EL.cx, EL.cy, 145, -18), "outer-core": polar(EL.cx, EL.cy, 75, -30), "inner-core": polar(EL.cx, EL.cy, 22, -40) } },
  volcano: { draw: Volcano, anchors: { "ash-cloud": [300, 45], crater: [245, 93], "lava-flow": [141, 228], "main-vent": [245, 165], "secondary-cone": [392, 225], "side-vent": [305, 228], layers: [195, 250], dyke: [132, 300], "magma-chamber": [245, 375], sill: [410, 346], crust: [80, 395] } },
  "atmosphere-layers": { draw: Atmosphere, anchors: { exosphere: [410, 50], satellite: [300, 45], thermosphere: [350, 120], aurora: [150, 135], mesosphere: [370, 210], meteors: [175, 222], stratosphere: [420, 267], "ozone-layer": [280, 304], troposphere: [440, 345], clouds: [315, 372], mountain: [145, 382], surface: [300, 405] } },
  "rock-cycle": { draw: RockCycle, anchors: { sediment: [245, 68], weathering: rcMid(RC.ign, RC.sed), compaction: rcMid(RC.sed, RC.str, -15), "sedimentary-rock": [420, 178], "heat-pressure": rcMid(RC.str, RC.met), "metamorphic-rock": [352, 358], melting: rcMid(RC.met, RC.mag), magma: [138, 358], cooling: rcMid(RC.mag, RC.ign, -15), "igneous-rock": [70, 178] } },
  "plate-boundaries": { draw: PlateBoundaries, anchors: { ocean: [100, 35], "divergent-boundary": [245, 50], "mid-ocean-ridge": [205, 72], "oceanic-plate": [395, 84], "rising-magma": [245, 108], asthenosphere: [130, 113], "plate-motion": [100, 93], trench: [254, 204], "convergent-boundary": [292, 232], "sinking-plate": [245, 222], "continental-plate": [345, 212], volcano: [430, 162], "transform-boundary": [235, 352] } },
  "river-course": { draw: RiverCourse, anchors: { mountains: [200, 70], source: [95, 56], "upper-course": [98, 92], waterfall: [135, 146], tributary: [268, 134], confluence: [190, 205], "middle-course": [183, 228], meander: [290, 250], "oxbow-lake": [134, 305], floodplain: [170, 380], "lower-course": [290, 322], delta: [370, 395], mouth: [395, 410], sea: [445, 395] } },
  "soil-profile": { draw: SoilProfile, anchors: { plants: [245, 36], "o-horizon": [320, 70], roots: [172, 98], "a-horizon": [320, 135], "b-horizon": [320, 215], "c-horizon": [320, 305], "r-horizon": [320, 395] } },
  "solar-system": { draw: SolarSystem, anchors: planetAnchors, key: ["mercury", "venus", "earth", "mars", "jupiter", "saturn", "uranus", "neptune"] },
  "moon-phases": { draw: MoonPhases, anchors: moonAnchors },
  seasons: { draw: Seasons, anchors: { sun: [245, 215], orbit: [245 + 185 * 0.766, 215 - 142 * 0.643], june: [72, 195], december: [445, 190], march: [228, 90], september: [228, 368], axis: [262, 33], equator: [426, 224], sunlight: [140, 215] } },
  "solar-eclipse": { draw: SolarEclipse, anchors: { sun: [30, 215], sunlight: [119, 168], moon: [270, 215], umbra: [310, 215], penumbra: [318, 192], "total-eclipse-zone": [345, 215], "partial-eclipse-zone": [352, 190], earth: [395, 262], orbit: [307, 129] } },
  "lunar-eclipse": { draw: LunarEclipse, anchors: { sun: [35, 215], sunlight: [110, 215], earth: [200, 250], umbra: [340, 215], penumbra: [360, 110], moon: [420, 215], orbit: [331, 54] } },
};
