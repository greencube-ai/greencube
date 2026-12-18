// School diagrams, group "core": the redrawn drawings. Plain SVG; the labels are the app's.
type Anchors = Record<string, [number, number]>;
const INK = "#5a4632";

// Several tubes as one shape: all outlines first, then all fills, so joins stay open.
function Tubes({ items, f, o = INK, cap = "butt", sw = 2 }: { items: [string, number][]; f: string; o?: string; cap?: "round" | "butt"; sw?: number }) {
  return (
    <g fill="none" strokeLinecap={cap} strokeLinejoin="round">
      {items.map(([d, w], i) => <path key={"o" + i} d={d} stroke={o} strokeWidth={w + sw} />)}
      {items.map(([d, w], i) => <path key={"f" + i} d={d} stroke={f} strokeWidth={w} />)}
    </g>
  );
}

// A smooth line through points.
function smooth(p: number[][], closed = false) {
  const n = p.length, at = (i: number) => (closed ? p[(i + n) % n] : p[Math.max(0, Math.min(n - 1, i))]);
  let d = `M${p[0][0]},${p[0][1]}`;
  for (let i = 0; i < (closed ? n : n - 1); i++) {
    const a = at(i - 1), b = at(i), c = at(i + 1), e = at(i + 2);
    d += ` C${(b[0] + (c[0] - a[0]) / 6).toFixed(1)},${(b[1] + (c[1] - a[1]) / 6).toFixed(1)} ${(c[0] - (e[0] - b[0]) / 6).toFixed(1)},${(c[1] - (e[1] - b[1]) / 6).toFixed(1)} ${c[0]},${c[1]}`;
  }
  return d + (closed ? " Z" : "");
}

// A lumpy outline: arcs between points, bulging outward when listed clockwise.
function scallop(pts: number[][], r: number) {
  return `M${pts[0][0]},${pts[0][1]} ` + pts.slice(1).concat([pts[0]]).map((p) => `A${r},${r} 0 0 1 ${p[0]},${p[1]}`).join(" ") + " Z";
}

function Heart() {
  const BL = "#7fa0d8", BO = "#2f4a78", RD = "#d9655c", RO = "#7a2822", CREAM = "#f6edd3", LINE = "#f6edd3";
  return (
    <g>
      {/* Behind everything: the right pulmonary artery passes behind the aorta and the superior vena cava. */}
      <Tubes f={BL} o={BO} items={[["M70,118 L14,92", 13], ["M70,118 L14,140", 13], ["M300,118 L66,118", 26]]} />
      <Tubes f={RD} o={RO} items={[["M112,170 L14,164", 13], ["M112,204 L14,214", 13]]} />
      {/* The arch and its three branches; the descending part goes behind the left atrium. */}
      <Tubes f={RD} o={RO} items={[["M304,62 L296,12", 13], ["M332,56 L332,12", 13], ["M360,66 L374,12", 13], ["M328,58 C362,58 382,82 382,138", 40]]} />
      <path d="M120,140 C92,150 72,190 78,232 C80,258 84,272 90,286 L127,298 C155,352 225,392 330,411 C350,418 368,414 378,400 C412,365 434,320 438,280 C440,250 427,228 407,222 C418,195 416,160 400,140 C360,128 310,132 275,140 L200,140 Z" fill="#e8ab96" stroke="#74352a" strokeWidth={2.6} strokeLinejoin="round" />
      {/* Right side, one space: both venae cavae, right atrium, tricuspid opening, right ventricle. */}
      <path d="M134,12 L134,146 C106,156 88,192 90,230 C91,248 94,258 94,270 L94,408 L126,408 L126,276 L141,272 L141,288 C150,332 212,382 292,392 C298,372 282,320 270,290 C264,272 254,250 246,222 L206,222 C204,240 198,262 190,272 C196,235 192,180 176,146 L176,12 Z" fill={BL} stroke={BO} strokeWidth={2.2} strokeLinejoin="round" />
      {/* Left side, one space: pulmonary veins, left atrium, mitral opening, left ventricle. */}
      <path d="M312,150 C340,140 372,142 392,150 L472,146 L472,162 L398,166 L398,192 L472,198 L472,214 L396,212 C394,224 388,230 384,238 C392,262 396,300 386,335 C378,362 362,386 350,386 C336,384 320,345 306,300 C300,282 288,268 276,255 L258,232 L298,232 L318,238 C310,222 304,180 312,150 Z" fill={RD} stroke={RO} strokeWidth={2.2} strokeLinejoin="round" />
      {/* Papillary muscles and the cords that hold the valves. */}
      <path d="M172,338 Q184,322 196,354 Z M319,345 Q333,322 342,362 Z M388,332 Q368,318 372,360 Z" fill="#e8ab96" stroke="#74352a" strokeWidth={1.6} />
      <path d="M160,312 L184,330 M172,312 L184,330 M342,280 L333,330 M356,280 L372,326" fill="none" stroke={LINE} strokeWidth={1.2} />
      <path d="M141,272 Q143,295 160,312 Q164,290 165,272 Z M190,272 Q188,295 172,312 Q168,290 166,272 Z M318,238 Q322,262 342,280 Q347,258 348,238 Z M384,238 Q378,262 356,280 Q351,258 350,238 Z" fill={CREAM} stroke="#7d6a45" strokeWidth={1.4} strokeLinejoin="round" />
      {/* The aorta leaves the left ventricle and rises behind the pulmonary trunk. */}
      <Tubes f={RD} o={RO} items={[["M278,232 L278,100 C278,70 300,58 328,58", 40]]} />
      <rect x={259} y={227} width={38} height={8} fill={RD} />
      {/* The pulmonary trunk leaves the right ventricle, crosses in front of the aorta and divides. */}
      <Tubes f={BL} o={BO} items={[["M425,112 L474,90", 13], ["M425,112 L474,132", 13], ["M226,222 C228,180 250,150 305,122", 40], ["M290,128 C340,115 380,112 428,112", 26]]} />
      <rect x={207} y={217} width={38} height={8} fill={BL} />
      {/* Semilunar valves at the two exits. */}
      <path d="M259,206 Q265,226 278,216 Q291,226 297,206 Q290,214 278,206 Q266,214 259,206 Z" fill={CREAM} stroke="#7d6a45" strokeWidth={1.2} />
      <path d="M207,203 Q213,223 226,213 Q239,223 245,203 Q238,211 226,203 Q214,211 207,203 Z" fill={CREAM} stroke="#7d6a45" strokeWidth={1.2} />
    </g>
  );
}

function Brain() {
  const OUT = "#6b4f45";
  const cerebrum = scallop([[172,206],[138,214],[100,206],[66,192],[40,164],[28,128],[36,92],[60,60],[96,36],[140,23],[190,16],[240,15],[290,21],[336,34],[380,56],[420,88],[450,124],[468,164],[467,204],[446,238],[416,262],[384,279],[350,293],[310,304],[265,310],[220,306],[180,293],[148,271],[132,246],[140,226],[172,217]], 34);
  // Central, lateral and parieto-occipital landmarks; then the sulci of each lobe.
  const main = [
    [[262,16],[248,52],[256,86],[234,122],[238,150],[222,181]],
    [[166,212],[222,183],[284,166],[318,136],[330,112]],
    [[386,58],[398,76],[394,98]],
  ];
  const folds = [
    // frontal
    [[226,24],[212,58],[220,92],[198,128],[202,160]], [[214,62],[176,52],[140,66],[100,62],[68,82]], [[204,124],[166,112],[128,126],[88,120],[50,134]],
    [[186,84],[160,92],[134,88],[108,98],[82,92]], [[172,32],[146,38],[116,36]], [[183,201],[160,172],[170,150]], [[176,205],[136,186],[110,166]], [[98,186],[74,160],[60,162]], [[150,160],[120,146],[92,150]], [[70,110],[92,104],[110,112]], [[60,140],[76,146]], [[240,36],[232,70]],
    // parietal
    [[292,22],[278,56],[286,92],[266,126],[268,158]], [[282,84],[316,88],[350,104],[384,118],[402,146]], [[320,40],[332,62],[362,70]], [[296,132],[316,108],[346,120],[352,146]], [[372,136],[386,160],[376,180]], [[302,60],[318,70]],
    // temporal
    [[162,240],[210,226],[262,216],[310,196],[346,166],[366,148]], [[172,278],[226,264],[282,262],[332,246],[376,226]], [[212,248],[252,242],[290,236]], [[232,292],[280,288],[322,274]], [[320,222],[346,206],[368,196]], [[190,256],[172,262]], [[300,282],[345,268],[372,252]], [[198,296],[216,284]],
    // occipital
    [[418,104],[436,140],[424,168]], [[408,192],[440,190],[458,172]], [[402,238],[426,226],[450,212]], [[406,150],[420,170],[404,178]], [[430,240],[446,232]], [[440,110],[452,140]],
  ];
  return (
    <g>
      <defs>
        <clipPath id="gc-brain-cerebrum"><path d={cerebrum} /></clipPath>
        <clipPath id="gc-brain-cerebellum"><path d="M322,272 C360,246 432,250 458,282 C472,312 448,350 404,362 C370,370 336,352 328,330 C322,312 318,292 322,272 Z" /></clipPath>
      </defs>
      {/* Spinal cord, brainstem, cerebellum, then the cerebrum over them. */}
      <path d="M292,376 L324,376 C326,392 330,406 336,420 L308,420 C304,406 298,392 292,376 Z" fill="#f3e3b6" stroke={OUT} strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M262,285 L340,285 C344,320 334,352 326,380 L290,380 C284,362 258,352 252,328 C248,312 254,298 262,285 Z" fill="#e0c29a" stroke={OUT} strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M254,334 C272,342 290,340 306,330" fill="none" stroke={OUT} strokeWidth={1.4} strokeOpacity={0.7} />
      <path d="M322,272 C360,246 432,250 458,282 C472,312 448,350 404,362 C370,370 336,352 328,330 C322,312 318,292 322,272 Z" fill="#c9b6dd" stroke={OUT} strokeWidth={2.4} />
      <g clipPath="url(#gc-brain-cerebellum)" fill="none" stroke="#6d4f8f" strokeWidth={1.2}>
        {Array.from({ length: 11 }, (_, i) => <path key={i} d={`M${316 + i * 2},${268 + i * 9} C${356 + i * 2},${250 + i * 10} ${430 - i * 2},${258 + i * 10} ${470 - i * 3},${292 + i * 6}`} />)}
      </g>
      <g clipPath="url(#gc-brain-cerebrum)">
        <rect x={10} y={5} width={470} height={320} fill="#f2c4b4" />
        <path d="M262,5 L262,16 L248,52 L256,86 L234,122 L238,150 L222,183 L284,166 L318,136 L330,112 L400,180 L384,350 L120,350 L120,216 L166,214 L222,183 L238,150 L234,122 L256,86 L248,52 L262,16 Z" fill="#f4dfa6" />
        <path d="M262,0 L262,16 L248,52 L256,86 L234,122 L238,150 L222,183 L284,166 L318,136 L330,112 L400,180 L410,110 L386,58 L360,0 Z" fill="#cfe0b4" />
        <path d="M360,0 L386,58 L410,110 L400,180 L384,290 L480,300 L480,0 Z" fill="#bcd5ea" />
        <path d={cerebrum} fill="none" stroke="#000" strokeOpacity={0.1} strokeWidth={14} />
        {folds.map((f, i) => <path key={"s" + i} d={smooth(f)} fill="none" stroke="#000" strokeOpacity={0.13} strokeWidth={8} strokeLinecap="round" />)}
        {folds.map((f, i) => <path key={i} d={smooth(f)} fill="none" stroke={OUT} strokeWidth={2} strokeLinecap="round" />)}
        {main.map((f, i) => <path key={"m" + i} d={smooth(f)} fill="none" stroke="#000" strokeOpacity={0.18} strokeWidth={10} strokeLinecap="round" />)}
        {main.map((f, i) => <path key={"n" + i} d={smooth(f)} fill="none" stroke={OUT} strokeWidth={3.4} strokeLinecap="round" />)}
      </g>
      <path d={cerebrum} fill="none" stroke={OUT} strokeWidth={3} strokeLinejoin="round" />
    </g>
  );
}

function Eye() {
  const c = [265, 215];
  const arc = (r: number, a: number) => { const t = (a * Math.PI) / 180; return `${(c[0] + r * Math.cos(t)).toFixed(1)},${(c[1] + r * Math.sin(t)).toFixed(1)}`; };
  // A wall layer round the back of the eye, from one front edge to the other.
  const wall = (r: number, a: number) => `M${arc(r, -a)} A${r},${r} 0 1 1 ${arc(r, a)}`;
  const half = (
    <g>
      {/* Ciliary muscle, the threads holding the lens, and the iris. */}
      <path d="M117,124 L135,102 L155,83 C154,105 154,122 148,136 C138,136 126,132 117,124 Z" fill="#c98a78" stroke="#7a4436" strokeWidth={1.6} strokeLinejoin="round" />
      <path d="M144,134 L148,162 M138,133 L142,166 M149,130 L155,160" fill="none" stroke="#7d6a45" strokeWidth={0.9} />
      <path d="M116,120 C118,140 118,165 116,187 L125,187 C126,165 128,142 130,128 Z" fill="#6e9a68" stroke="#37553a" strokeWidth={1.6} strokeLinejoin="round" />
    </g>
  );
  return (
    <g>
      <circle cx={c[0]} cy={c[1]} r={160} fill="#eef3e6" />
      <path d="M114,109 L114,321 L148,298 L154,270 L154,160 L148,132 Z M114,109 A120,120 0 0 0 114,321 Z" fill="#d6e9f3" />
      <Tubes f="#dfe5ee" o="#5f6a7a" items={[[wall(178.5, 148), 13]]} />
      <Tubes f="#a9543f" o="#5e2a1f" sw={1.2} items={[[wall(167, 130), 9]]} />
      <Tubes f="#e9b35a" o="#8a6420" sw={1.2} items={[[wall(158, 128), 9]]} />
      {/* The fovea: the small pit straight behind the lens. */}
      <path d="M418,198 Q429,215 418,232 Z" fill="#eef3e6" stroke="#8a6420" strokeWidth={1.1} />
      {/* The optic nerve leaves through all three layers, off to one side of the fovea. */}
      <g transform={`translate(${c[0]},${c[1]}) rotate(23)`}>
        <rect x={172} y={-22} width={54} height={44} fill="#dfe5ee" stroke="#5f6a7a" strokeWidth={1.6} />
        <rect x={153} y={-16} width={75} height={32} fill="#f2d36b" stroke="#8a6420" strokeWidth={1.4} />
        <path d="M155,-8 L228,-8 M155,0 L228,0 M155,8 L228,8" fill="none" stroke="#a9862c" strokeWidth={1} />
      </g>
      {/* The clear cornea at the front. */}
      <path d="M114,109 A120,120 0 0 0 114,321 L118,309 A107,107 0 0 1 118,121 Z" fill="#a9d3e8" stroke="#3f6f8c" strokeWidth={1.8} strokeLinejoin="round" />
      {half}
      <g transform="translate(0,430) scale(1,-1)">{half}</g>
      <rect x={116} y={187} width={9} height={56} fill="#8fb3c9" stroke="#4f7286" strokeWidth={1.2} />
      <path d="M154,160 C134,178 129,200 129,215 C129,230 134,252 154,270 C178,255 190,235 190,215 C190,195 178,175 154,160 Z" fill="#fbeeb8" stroke="#a6883a" strokeWidth={2} />
    </g>
  );
}

function Ear() {
  const OUT = "#6a4a36";
  const cx = 408, cy = 300, turns = 2.75;
  const coil = Array.from({ length: 111 }, (_, i) => { const t = i / 110, r = 62 - 50 * t, a = (-115 * Math.PI) / 180 - t * turns * 2 * Math.PI; return `${(cx + r * Math.cos(a)).toFixed(1)},${(cy + r * Math.sin(a)).toFixed(1)}`; });
  return (
    <g>
      <defs><clipPath id="gc-ear-clip"><rect x={10} y={10} width={470} height={410} /></clipPath></defs>
      {/* The bone of the skull around everything. */}
      <path d="M118,28 C200,16 320,34 478,20 L478,420 L190,420 C166,370 130,320 118,262 Z" fill="#ead9bc" stroke={OUT} strokeWidth={2.2} strokeLinejoin="round" />
      {/* Outer ear with its folds; the bowl leads into the canal. */}
      <path d="M112,70 C84,46 40,56 26,100 C13,142 22,190 36,226 C45,250 44,282 56,302 C68,320 92,314 98,290 C102,270 106,250 120,236 L120,180 C118,150 128,100 112,70 Z" fill="#f2bfa2" stroke={OUT} strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M100,86 C78,70 54,78 46,106 C38,136 44,178 58,212 C64,226 68,240 72,248 C74,232 66,216 62,196 C56,160 56,124 66,104 C74,90 88,84 100,86 Z" fill="#e2a485" stroke={OUT} strokeWidth={1.4} strokeLinejoin="round" />
      <path d="M120,176 C96,152 72,172 74,204 C76,228 100,246 120,236 Z" fill="#c9805f" stroke={OUT} strokeWidth={1.4} strokeLinejoin="round" />
      {/* Ear canal, ending at the slanted eardrum. */}
      <path d="M112,182 C150,174 205,178 262,186 L277,240 C220,242 150,240 112,232 Z" fill="#fbeee0" />
      <path d="M112,182 C150,174 205,178 262,186 M277,240 C220,242 150,240 112,232" fill="none" stroke={OUT} strokeWidth={2} />
      {/* Middle ear space and the Eustachian tube, one air space. */}
      <g clipPath="url(#gc-ear-clip)"><Tubes f="#d3e6f1" o="#4a6c82" items={[["M304,272 C312,320 335,372 396,430", 22]]} /></g>
      <path d="M268,148 C298,128 336,134 350,156 C357,180 354,225 346,250 C338,276 326,284 316,292 L292,292 C282,272 280,256 277,240 L262,186 C262,172 262,158 268,148 Z" fill="#d3e6f1" stroke="#4a6c82" strokeWidth={2} strokeLinejoin="round" />
      <rect x={294} y={282} width={22} height={12} fill="#d3e6f1" />
      <path d="M260,184 L279,242 L285,240 L266,182 Q263,181 260,184 Z" fill="#e0776c" stroke="#8a3a31" strokeWidth={1.4} strokeLinejoin="round" />
      {/* The nerve, behind the coil. */}
      <Tubes f="#f2d36b" o="#8a6420" items={[["M408,300 C425,270 445,240 478,232", 15], ["M392,210 C425,208 450,222 478,232", 10]]} />
      {/* Three semicircular canals, each with a swelling, over the vestibule. */}
      <Tubes f="#a7d8c8" o="#2f6b5a" items={[["M372,186 C345,140 340,72 385,52 C425,38 446,85 425,130 C418,150 408,165 402,186", 11], ["M414,204 C450,206 474,175 472,135 C470,100 440,92 425,112 C415,130 406,160 402,186", 11], ["M366,190 C342,152 362,116 394,126 C418,134 420,165 410,192", 11]]} />
      <ellipse cx={385} cy={205} rx={31} ry={28} fill="#a7d8c8" stroke="#2f6b5a" strokeWidth={2} />
      <ellipse cx={366} cy={172} rx={9} ry={12} fill="#a7d8c8" stroke="#2f6b5a" strokeWidth={1.4} transform="rotate(-24 366 172)" />
      <ellipse cx={436} cy={204} rx={11} ry={8} fill="#a7d8c8" stroke="#2f6b5a" strokeWidth={1.4} />
      {/* The cochlea coils from the vestibule. */}
      <Tubes f="#efb9c8" o="#8a3f5a" items={[[`M384,226 L${coil.join(" L")}`, 13]]} cap="round" />
      {/* Hammer on the eardrum, anvil, stirrup into the vestibule window. */}
      <path d="M272,226 C278,205 280,182 284,166 C276,156 282,142 294,142 C306,142 310,156 302,166 C296,172 292,178 290,186 C284,204 280,222 276,230 Z" fill="#f4e6c0" stroke={OUT} strokeWidth={1.6} strokeLinejoin="round" />
      <path d="M306,150 C320,142 336,150 334,164 C332,176 330,190 332,206 C328,210 324,208 324,204 C322,190 318,178 310,172 C304,166 302,156 306,150 Z" fill="#e6cc92" stroke={OUT} strokeWidth={1.6} strokeLinejoin="round" />
      <path fillRule="evenodd" d="M328,204 C336,196 344,190 354,190 L354,226 C344,226 336,220 328,212 Z M336,207 C342,202 346,199 350,198 L350,218 C346,217 342,214 336,209 Z" fill="#d9b070" stroke={OUT} strokeWidth={1.4} strokeLinejoin="round" />
    </g>
  );
}

// A long bone between two points: a shaft of width w with knobs of half-width e.
function Bone({ x1, y1, x2, y2, w, e, f, o = "#7c6a4a", sw = 1.6 }: { x1: number; y1: number; x2: number; y2: number; w: number; e: number; f: string; o?: string; sw?: number }) {
  const L = Math.hypot(x2 - x1, y2 - y1), a = (Math.atan2(y2 - y1, x2 - x1) * 180) / Math.PI, h = w / 2;
  const d = `M0,${-e} C${-e},${-e} ${-e},${e} 0,${e} C${e * 1.4},${e} ${e * 1.2},${h} ${e * 2.6},${h} L${L - e * 2.6},${h} C${L - e * 1.2},${h} ${L - e * 1.4},${e} ${L},${e} C${L + e},${e} ${L + e},${-e} ${L},${-e} C${L - e * 1.4},${-e} ${L - e * 1.2},${-h} ${L - e * 2.6},${-h} L${e * 2.6},${-h} C${e * 1.2},${-h} ${e * 1.4},${-e} 0,${-e} Z`;
  return <path transform={`translate(${x1},${y1}) rotate(${a})`} d={d} fill={f} stroke={o} strokeWidth={sw} />;
}

// Points spaced evenly along a line through the given points.
function along(p: number[][], step: number) {
  const out: number[][] = [];
  let left = 0;
  for (let i = 0; i < p.length - 1; i++) {
    const L = Math.hypot(p[i + 1][0] - p[i][0], p[i + 1][1] - p[i][1]);
    let d = left;
    for (; d < L; d += step) out.push([p[i][0] + ((p[i + 1][0] - p[i][0]) * d) / L, p[i][1] + ((p[i + 1][1] - p[i][1]) * d) / L]);
    left = d - L;
  }
  return out;
}

// A smooth line through points, as many points, for sampling.
function smooth2(p: number[][]) {
  const out: number[][] = [];
  for (let i = 0; i < p.length - 1; i++) {
    const a = p[Math.max(0, i - 1)], b = p[i], c = p[i + 1], e = p[Math.min(p.length - 1, i + 2)];
    for (let k = 0; k < 8; k++) {
      const t = k / 8, t2 = t * t, t3 = t2 * t;
      out.push([0, 1].map((j) => 0.5 * (2 * b[j] + (c[j] - a[j]) * t + (2 * a[j] - 5 * b[j] + 4 * c[j] - e[j]) * t2 + (3 * b[j] - a[j] - 3 * c[j] + e[j]) * t3)));
    }
  }
  out.push(p[p.length - 1]);
  return out;
}

function Digestive() {
  const OUT = "#5a4632";
  // The large intestine: pouches along its length.
  const colon = along(smooth2([[120,398],[114,350],[114,310],[124,284],[172,304],[245,322],[320,316],[378,282],[400,250],[418,268],[418,305],[412,355],[392,392],[340,404],[292,396],[266,392]]), 13);
  // The coils: one long tube folded over itself, drawn piece by piece so each loop lies on the last.
  const fold = Array.from({ length: 300 }, (_, i) => { const t = i * 0.26; return [258 + 100 * Math.sin(0.37 * t + 1.2), 361 + 20 * Math.sin(t)]; });
  const pieces = Array.from({ length: 30 }, (_, i) => fold.slice(i * 10, i * 10 + 11).map((p) => p.map((v) => +v.toFixed(1))));
  return (
    <g>
      {/* The body in outline: head turned to show the inside of the mouth. */}
      <path d="M270,98 C288,84 298,64 294,42 C290,20 268,8 244,10 C222,12 208,26 206,42 L197,60 L205,63 L204,69 L199,73 L204,77 L204,86 C206,93 216,95 226,93 L228,110 C190,118 110,116 62,140 C50,190 56,240 58,270 C60,330 50,370 46,420 L444,420 C440,370 430,330 432,270 C434,240 440,190 428,140 C380,116 300,118 270,112 Z" fill="#f8e6d6" stroke={OUT} strokeWidth={2.2} strokeLinejoin="round" />
      {/* Mouth and throat, then the oesophagus. */}
      <path d="M204,70 L240,66 C252,66 256,76 254,92 L240,92 C240,86 232,82 222,82 C214,82 208,80 204,76 Z" fill="#d9786f" stroke="#7d3a33" strokeWidth={1.6} strokeLinejoin="round" />
      <path d="M210,76 C220,70 232,72 238,82 C228,80 218,80 210,76 Z" fill="#f0a9a0" stroke="#7d3a33" strokeWidth={1} />
      <Tubes f="#e8a79c" o="#7d3a33" items={[["M250,90 L250,132 C250,150 258,160 272,170", 13]]} />
      {/* Pancreas behind the stomach, its head inside the first curve of the small intestine. */}
      <path d={scallop([[205,262],[235,262],[270,262],[310,262],[345,258],[372,250],[386,262],[360,278],[320,288],[280,292],[245,298],[215,298],[200,282]], 18)} fill="#efcf8a" stroke="#8d6d2a" strokeWidth={1.8} />
      {/* Small intestine: the curve round the pancreas, then the coils. */}
      <Tubes f="#f0b7a6" o="#8a4a3a" items={[["M228,240 C196,238 180,258 185,285 C190,306 225,312 254,304", 15], ["M254,304 C300,316 340,322 352,345", 10], ["M170,372 L130,376", 10]]} cap="round" sw={1.8} />
      {pieces.map((p, i) => <Tubes key={i} f="#f0b7a6" o="#8a4a3a" items={[[smooth(p), 9]]} cap="round" sw={1.8} />)}
      {/* The stomach. */}
      <path d="M262,158 C272,136 300,120 332,128 C368,136 385,170 378,202 C370,238 325,262 280,256 C262,252 240,250 222,250 L222,230 C240,228 256,230 266,222 C280,210 272,185 262,158 Z" fill="#e88f86" stroke="#7d3a33" strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M284,176 C296,206 300,228 280,240 M308,150 C322,184 322,222 298,244 M336,146 C352,182 348,220 322,240" fill="none" stroke="#b9554c" strokeWidth={2} strokeLinecap="round" />
      {/* The gallbladder under the liver, then the liver over it. */}
      <path d="M168,216 C180,236 172,264 150,266 C132,266 128,246 140,226 Z" fill="#8fb35a" stroke="#4a6424" strokeWidth={1.8} />
      <path d="M86,172 C86,134 130,114 180,114 C212,114 240,128 254,150 C240,168 224,192 205,216 C168,240 118,238 98,218 C90,206 86,190 86,172 Z" fill="#b5654c" stroke="#5f2e1f" strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M196,116 C198,150 196,180 204,216" fill="none" stroke="#7e3f2c" strokeWidth={1.6} />
      {/* The large intestine: pouches, with the appendix at its start. */}
      <Tubes f="#d9b37c" o="#6d5128" items={[["M112,404 C108,412 100,414 94,412", 5]]} cap="round" sw={1.8} />
      <g>
        {colon.map(([x, y], i) => <circle key={"o" + i} cx={x} cy={y} r={14.5} fill="#6d5128" />)}
        {colon.map(([x, y], i) => <circle key={"f" + i} cx={x} cy={y} r={13} fill="#d9b37c" />)}
        {colon.filter((_, i) => i % 2).map(([x, y], i) => <circle key={"c" + i} cx={x} cy={y} r={13} fill="none" stroke="#a9834c" strokeWidth={1} />)}
      </g>
      {/* Rectum, straight down, ending at the anus. */}
      <Tubes f="#c98f6c" o="#6d3a22" items={[["M268,392 C254,392 246,394 246,408", 17]]} />
      <path d="M237,408 L255,408 L251,419 L241,419 Z" fill="#8a4a3a" stroke="#4f2614" strokeWidth={1.6} strokeLinejoin="round" />
    </g>
  );
}

function Lungs() {
  const main: [string, number][] = [], twigs: [string, number][] = [];
  const grow = (x: number, y: number, a: number, len: number, w: number, depth: number) => {
    const t = (a * Math.PI) / 180, X = x + Math.cos(t) * len, Y = y + Math.sin(t) * len;
    (depth > 2 ? main : twigs).push([`M${x.toFixed(1)},${y.toFixed(1)} L${X.toFixed(1)},${Y.toFixed(1)}`, w]);
    if (depth > 0) { grow(X, Y, a - 27, len * 0.74, w * 0.72, depth - 1); grow(X, Y, a + 25, len * 0.68, w * 0.72, depth - 1); }
  };
  // Right lung (left of the page): three lobar branches. Left lung: two.
  grow(192, 214, -128, 44, 11, 3); grow(176, 240, 150, 42, 11, 3); grow(170, 248, 110, 50, 11, 3);
  grow(306, 218, -52, 48, 10, 3); grow(312, 226, 55, 52, 10, 3);
  return (
    <g>
      <path d="M150,78 C120,85 60,150 38,240 C28,290 22,340 22,400 C70,370 170,370 212,392 C222,350 214,300 200,240 C206,190 205,130 190,100 C180,85 165,76 150,78 Z" fill="#f0b5ab" stroke="#8a4a42" strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M330,78 C360,85 420,150 442,240 C452,290 458,340 458,400 C410,372 330,372 296,392 C284,372 292,348 304,335 C322,315 322,280 300,262 C286,250 278,245 280,240 C274,190 275,130 290,100 C300,85 315,76 330,78 Z" fill="#e8a6a6" stroke="#8a4a42" strokeWidth={2.4} strokeLinejoin="round" />
      {/* Fissures: two on the right make three lobes, one on the left makes two. */}
      <path d="M46,206 C90,250 140,300 186,368 M78,244 C120,232 170,222 202,218 M432,176 C400,240 350,300 302,368" fill="none" stroke="#8a4a42" strokeWidth={1.8} />
      <Tubes f="#d29a58" o="#6d4a22" items={twigs} cap="round" sw={1.4} />
      <Tubes f="#f1e4c4" o="#6d5a34" items={[["M240,172 L176,240", 22], ["M240,172 L312,226", 18], ...main]} cap="round" sw={1.8} />
      {[0, 1, 2, 3].map((i) => <path key={i} d={`M${216 - i * 12},${180 + i * 13} L${234 - i * 12},${196 + i * 13}`} stroke="#b89c62" strokeWidth={2.4} />)}
      {[0, 1, 2, 3].map((i) => <path key={"l" + i} d={`M${266 + i * 12},${176 + i * 9} L${254 + i * 12},${192 + i * 9}`} stroke="#b89c62" strokeWidth={2.4} />)}
      {/* The windpipe with its rings, and the voice box on top. */}
      <rect x={225} y={68} width={30} height={108} fill="#f1e4c4" />
      <path d="M225,68 L225,172 M255,68 L255,172" stroke="#6d5a34" strokeWidth={1.8} />
      {Array.from({ length: 8 }, (_, i) => <rect key={i} x={225} y={74 + i * 13} width={30} height={7} rx={2} fill="#ddc78f" stroke="#6d5a34" strokeWidth={1} />)}
      <path d="M214,20 L232,18 L240,28 L248,18 L266,20 C268,36 262,50 252,58 L228,58 C218,50 212,36 214,20 Z" fill="#c9b6dd" stroke="#55407a" strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M240,28 L240,46" stroke="#55407a" strokeWidth={1.2} />
      <path d="M226,58 L254,58 L256,70 L224,70 Z" fill="#b39fd0" stroke="#55407a" strokeWidth={1.6} strokeLinejoin="round" />
      {/* The diaphragm: a muscle dome under each lung, higher on the right side. */}
      <path d="M14,414 C40,380 60,345 125,342 C180,342 205,372 240,376 C275,376 300,350 360,350 C420,350 445,385 466,414 L450,420 C430,395 410,368 360,368 C305,368 280,396 240,396 C200,394 175,360 125,360 C70,360 55,395 30,420 Z" fill="#c9705f" stroke="#6d2f24" strokeWidth={2.2} strokeLinejoin="round" />
      {/* An air sac cluster, enlarged. */}
            <circle cx={395} cy={292} r={48} fill="#fdf3ea" stroke="#6d4a22" strokeWidth={2} />
      <Tubes f="#d29a58" o="#6d4a22" items={[["M360,262 L386,288", 7]]} cap="round" sw={1.4} />
      {[[388,296],[405,284],[372,308],[391,315],[408,303],[423,291],[410,322],[426,310]].map(([x, y], i) => (
        <g key={i}><circle cx={x} cy={y} r={11} fill="#ec9d92" stroke="#8a3a32" strokeWidth={1.4} /><circle cx={x} cy={y} r={6} fill="#fbdcd4" /></g>
      ))}
    </g>
  );
}

function Kidney() {
  const OUT = "#6b3a28";
  const shape = "M190,14 C270,8 322,62 318,130 C316,170 268,180 258,210 C250,236 270,252 290,270 C325,300 318,365 265,395 C215,420 130,408 90,345 C50,285 44,160 80,90 C105,42 145,18 190,14 Z";
  const pyr = [[245,62,228,142],[160,58,196,140],[92,128,170,166],[80,212,160,212],[94,296,170,256],[160,364,196,284],[245,366,228,284]];
  const Pyr = ([bx, by, ax, ay]: number[], i: number) => {
    const L = Math.hypot(ax - bx, ay - by), ux = (ax - bx) / L, uy = (ay - by) / L, nx = -uy * 31, ny = ux * 31;
    const A = [bx + nx, by + ny], B = [bx - nx, by - ny], out = [bx - ux * 14, by - uy * 14];
    return (
      <g key={i}>
        <path d={`M${A} Q${out} ${B} Q${bx + ux * L * 0.62 - nx * 0.28},${by + uy * L * 0.62 - ny * 0.28} ${ax},${ay} Q${bx + ux * L * 0.62 + nx * 0.28},${by + uy * L * 0.62 + ny * 0.28} ${A} Z`} fill="#c0604f" stroke="#6e2c22" strokeWidth={1.6} strokeLinejoin="round" />
        {[-0.6, -0.2, 0.2, 0.6].map((k) => <path key={k} d={`M${bx + nx * k},${by + ny * k} L${bx + ux * L * 0.8 + nx * k * 0.2},${by + uy * L * 0.8 + ny * k * 0.2}`} stroke="#8e3d30" strokeWidth={1.2} />)}
      </g>
    );
  };
  const columns = [[205,84],[122,110],[100,172],[100,252],[122,316],[205,342]];
  return (
    <g>
      {/* Ureter leaves the pelvis and runs down; artery and vein come in at the dent. */}
            <path d={shape} fill="#ecbe94" stroke={OUT} strokeWidth={3} strokeLinejoin="round" />
      <path d="M262,150 C220,120 170,150 165,210 C170,270 220,300 262,270 C270,250 250,236 258,210 C262,190 272,170 262,150 Z" fill="#f6e4c9" />
      {pyr.map(Pyr)}
      {/* An artery and a vein side by side in each column between the pyramids. */}
      <g fill="none" strokeLinecap="round">
        {columns.map(([x, y], i) => <path key={"r" + i} d={`M252,180 Q${(x + 215) / 2},${(y + 190) / 2 - 6} ${x},${y}`} stroke="#c8423a" strokeWidth={3} />)}
        {columns.map(([x, y], i) => <path key={"b" + i} d={`M252,206 Q${(x + 215) / 2 + 4},${(y + 215) / 2 + 6} ${x + 6},${y + 3}`} stroke="#4f74b4" strokeWidth={3} />)}
      </g>
      <Tubes f="#d9534a" o="#7a2822" items={[["M474,118 L252,178", 15]]} />
      <Tubes f="#6f93cf" o="#34507f" items={[["M474,164 L252,208", 19]]} />
      {/* Cups round the tip of each pyramid draining into the funnel-shaped pelvis. */}
      <Tubes f="#f9efc8" o="#8d7420" items={pyr.map(([, , ax, ay]) => [`M214,212 L${ax},${ay}`, 13] as [string, number])} cap="round" sw={1.6} />
      {pyr.map(([bx, by, ax, ay], i) => { const a = (Math.atan2(by - ay, bx - ax) * 180) / Math.PI; return <path key={i} transform={`translate(${ax},${ay}) rotate(${a})`} d="M6,-15 C-6,-15 -14,-8 -14,0 C-14,8 -6,15 6,15 C-2,8 -2,-8 6,-15 Z" fill="#f9efc8" stroke="#8d7420" strokeWidth={1.6} />; })}
      <Tubes f="#f2dc8c" o="#7d6620" items={[["M262,240 C290,246 318,258 335,282 C350,304 350,360 346,420", 16]]} />
      <path d="M196,192 C226,188 248,208 270,232 L270,250 C244,252 212,248 196,236 C186,224 186,204 196,192 Z" fill="#f9efc8" stroke="#8d7420" strokeWidth={1.8} strokeLinejoin="round" />
      {/* One nephron, enlarged: cortex on top, medulla below. */}
      <path d="M245,312 L245,340 L268,340 L268,312 Z" fill="none" stroke="#2c2c2c" strokeWidth={1.4} />
      <path d="M268,312 L368,228 M268,340 L368,416" fill="none" stroke="currentColor" strokeOpacity={0.6} strokeWidth={1} strokeDasharray="4 3" />
      <rect x={368} y={226} width={110} height={70} fill="#ecbe94" stroke={OUT} strokeWidth={1.8} />
      <rect x={368} y={296} width={110} height={122} fill="#d98a78" stroke={OUT} strokeWidth={1.8} />
      <Tubes f="#d9ee9a" o="#51691c" items={[[smooth([[398,258],[414,246],[428,262],[414,272],[400,282],[414,292],[414,330],[414,396],[424,404],[434,394],[434,330],[434,278],[444,266],[434,254],[446,242]]), 5], ["M446,242 L458,240 L458,416", 7]]} cap="round" sw={1.6} />
      <circle cx={392} cy={256} r={15} fill="#fbf3dc" stroke="#51691c" strokeWidth={1.8} />
      <path d="M370,250 L382,254 C386,248 396,248 398,254 C402,260 396,266 390,264 C386,268 380,262 382,258 L370,262" fill="none" stroke="#c8423a" strokeWidth={2.6} strokeLinejoin="round" />
    </g>
  );
}

function Arm() {
  const BONE = "#f3e8cc", BO = "#7c6a4a", O = "#6b2f28", TEN = "#f8f2e0";
  const fibres = (l: number[][][], c: string) => <g fill="none" stroke={c} strokeWidth={1.2} strokeLinecap="round">{l.map((p, i) => <path key={i} d={smooth(p)} />)}</g>;
  return (
    <g transform="translate(0,25)">
      {/* The arm's outline, shoulder to fingers, seen from the side with the elbow bent. */}
      <path d={smooth([[40,2],[110,-10],[165,25],[208,90],[244,170],[238,236],[262,232],[320,244],[385,254],[415,243],[448,250],[476,264],[474,282],[452,279],[452,300],[432,322],[400,328],[350,344],[290,374],[215,384],[150,358],[100,332],[45,282],[22,200],[32,100]], true)} fill="#f9e4d2" stroke="#7d5237" strokeWidth={2.2} />
      <path d="M452,279 C430,278 416,276 404,272 M447,262 C430,258 416,258 404,262" fill="none" stroke="#7d5237" strokeWidth={1.4} strokeLinecap="round" />
      {/* Shoulder blade and the bones of the arm. */}
      <path d="M46,16 L108,4 C130,8 128,38 116,54 L78,122 C60,92 48,52 46,16 Z" fill={BONE} stroke={BO} strokeWidth={1.8} strokeLinejoin="round" />
      <Bone x1={125} y1={70} x2={148} y2={292} w={22} e={21} f={BONE} />
      <Bone x1={178} y1={316} x2={392} y2={282} w={11} e={10} f={BONE} />
      <Bone x1={132} y1={326} x2={394} y2={298} w={11} e={11} f={BONE} />
      <path d="M408,252 C416,232 432,224 448,228 C457,232 453,240 443,240 C433,242 428,248 424,252 Z" fill="#f9e4d2" stroke="#7d5237" strokeWidth={1.8} strokeLinejoin="round" />
      {/* Triceps behind the humerus; its tendon reaches the point of the elbow. */}
      <path d="M96,300 L132,318 L124,332 L88,314 Z" fill={TEN} stroke={BO} strokeWidth={1.4} strokeLinejoin="round" />
      <path d="M88,85 C50,128 28,195 44,250 C54,284 76,304 102,314 C114,300 110,260 112,225 C114,180 106,115 88,85 Z" fill="#c9738a" stroke={O} strokeWidth={2.2} strokeLinejoin="round" />
      {fibres([[[78,125],[58,190],[74,270]],[[90,130],[78,200],[88,285]],[[100,160],[94,220],[100,295]]], "#8f4358")}
      {/* Brachialis, deep to the biceps, from the humerus to the ulna. */}
      <path d="M150,178 C178,205 197,250 194,298 C190,314 180,322 168,322 C158,300 150,240 150,178 Z" fill="#eaae7c" stroke={O} strokeWidth={2} strokeLinejoin="round" />
      {fibres([[[158,215],[164,265],[170,312]]], "#b67c48")}
      {/* Forearm: flexors on the palm side, extensors on the back, tendons running on to the hand. */}
      <Tubes f={TEN} o={BO} sw={1.4} items={[["M336,262 L428,256", 3.6], ["M340,270 L430,264", 3.6], ["M338,278 L426,272", 3.6], ["M330,318 L424,304", 3.6], ["M322,330 L420,314", 3.6]]} cap="round" />
      <path d="M158,292 C190,246 262,238 310,254 C328,260 342,268 350,276 C330,286 280,292 215,302 C190,306 172,304 158,292 Z" fill="#d7a862" stroke={O} strokeWidth={2.2} strokeLinejoin="round" />
      {fibres([[[190,276],[255,262],[335,272]],[[205,292],[265,282],[330,279]]], "#a07a3a")}
      <path d="M150,330 C200,326 280,322 342,308 C350,318 344,332 332,340 C300,362 255,374 215,370 C185,366 165,352 150,330 Z" fill="#b896cc" stroke={O} strokeWidth={2.2} strokeLinejoin="round" />
      {fibres([[[185,348],[250,356],[325,332]],[[210,362],[265,362],[325,342]]], "#7d5a94")}
      {/* Biceps, tied by tendons to the shoulder blade above and the radius below. */}
      <path d="M152,50 L176,96 L166,102 L142,58 Z M178,286 L200,322 L190,328 L170,292 Z" fill={TEN} stroke={BO} strokeWidth={1.4} strokeLinejoin="round" />
      <path d="M168,85 C205,112 238,170 226,232 C218,262 198,278 190,296 L176,292 C176,262 160,220 156,180 C153,140 160,105 168,85 Z" fill="#e0746a" stroke={O} strokeWidth={2.4} strokeLinejoin="round" />
      {fibres([[[174,115],[192,180],[188,275]],[[186,125],[214,184],[200,262]],[[167,150],[172,205],[182,275]]], "#a94a42")}
      {/* The deltoid caps the shoulder and ends halfway down the humerus. */}
      <path d="M72,38 C98,16 150,22 168,58 C176,85 164,125 142,168 C120,150 84,105 72,72 C68,60 66,48 72,38 Z" fill="#d98a6e" stroke={O} strokeWidth={2.4} strokeLinejoin="round" />
      {fibres([[[88,50],[104,100],[136,155]],[[114,38],[122,100],[140,155]],[[142,44],[148,100],[143,155]]], "#a35a42")}
    </g>
  );
}

// The axon's centre line, by fraction of its length.
const AXON = (() => {
  const pts = Array.from({ length: 201 }, (_, i) => { const t = i / 200, u = 1 - t, f = (a: number, b: number, c: number, d: number) => u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d; return [f(130, 400, 90, 372), f(122, 60, 340, 300)]; });
  const len = [0];
  for (let i = 1; i < pts.length; i++) len.push(len[i - 1] + Math.hypot(pts[i][0] - pts[i - 1][0], pts[i][1] - pts[i - 1][1]));
  return { pts, len };
})();
function axonAt(f: number): [number, number] {
  const want = f * AXON.len[200];
  let i = 0;
  while (i < 199 && AXON.len[i + 1] < want) i++;
  const k = (want - AXON.len[i]) / (AXON.len[i + 1] - AXON.len[i] || 1);
  return [+(AXON.pts[i][0] + (AXON.pts[i + 1][0] - AXON.pts[i][0]) * k).toFixed(1), +(AXON.pts[i][1] + (AXON.pts[i + 1][1] - AXON.pts[i][1]) * k).toFixed(1)];
}
const SHEATH = [0, 1, 2, 3, 4, 5].map((i) => 0.17 + i * 0.128);

function Neuron() {
  const CELL = "#c9b6dd", CO = "#55407a";
  const run = (a: number, b: number) => smooth(Array.from({ length: 9 }, (_, i) => axonAt(a + ((b - a) * i) / 8)));
  const den: [string, number][] = [];
  const grow = (x: number, y: number, a: number, len: number, w: number, depth: number) => {
    const t = (a * Math.PI) / 180, X = x + Math.cos(t) * len, Y = y + Math.sin(t) * len;
    den.push([`M${x.toFixed(1)},${y.toFixed(1)} L${X.toFixed(1)},${Y.toFixed(1)}`, w]);
    if (depth > 0) { grow(X, Y, a - 26, len * 0.72, w * 0.68, depth - 1); grow(X, Y, a + 24, len * 0.66, w * 0.68, depth - 1); }
  };
  [-160, -115, -70, -25, 70, 118, 165].forEach((a) => { const t = (a * Math.PI) / 180; grow(112 + Math.cos(t) * 28, 110 + Math.sin(t) * 28, a, 32, 8, 3); });
  const ends = [[452,246],[472,298],[458,352],[414,388],[352,404],[304,392]];
  return (
    <g>
      {/* The axon runs inside the sheath, showing bare at each gap. */}
      <Tubes f="#efb36a" o="#7a4a1c" items={[[run(0, 1), 8], ...ends.map(([x, y]) => [`M372,300 Q${(372 + x) / 2 + 10},${(300 + y) / 2 - 8} ${x},${y}`, 4.5] as [string, number])]} cap="round" />
      {SHEATH.map((a, i) => <Tubes key={i} f="#f8e6a6" o="#8a6e20" items={[[run(a, a + 0.058), 26]]} cap="round" />)}
      <Tubes f={CELL} o={CO} items={den} cap="round" sw={2} />
      <path d={smooth([[112,70],[136,78],[152,108],[146,140],[116,152],[86,142],[72,108],[86,78]], true)} fill={CELL} stroke={CO} strokeWidth={2} />
      <circle cx={112} cy={110} r={21} fill="#8d70b5" stroke={CO} strokeWidth={2} />
      <circle cx={106} cy={106} r={6} fill="#5f4686" />
      {ends.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={10} fill="#e0705f" stroke="#7a2822" strokeWidth={2} />)}
    </g>
  );
}

function Mitochondrion() {
  const L = 53, R = 437, T = 93, B = 337, r = 122;
  const tops: [number, number][] = [[108, 186], [185, 246], [262, 172], [345, 246]], bots: [number, number][] = [[148, 256], [226, 190], [306, 268], [388, 186]];
  const hw = 8;
  const edge = (x: number, top: boolean) => { const c = x < L + r ? L + r : x > R - r ? R - r : x, dy = Math.sqrt(Math.max(0, r * r - (x - c) * (x - c))); return top ? T + r - dy : B - r + dy; };
  let d = `M${L},${T + r}`;
  let x = L + 0.5;
  for (const [f, tip] of tops) { for (; x < f - hw; x += 3) d += ` L${x},${edge(x, true).toFixed(1)}`; d += ` L${f - hw},${tip - hw} A${hw},${hw} 0 0 0 ${f + hw},${tip - hw} L${f + hw},${edge(f + hw, true).toFixed(1)}`; x = f + hw + 3; }
  for (; x < R; x += 3) d += ` L${x},${edge(x, true).toFixed(1)}`;
  d += ` L${R},${T + r} L${R},${B - r}`;
  x = R - 0.5;
  for (const [f, tip] of bots.slice().reverse()) { for (; x > f + hw; x -= 3) d += ` L${x},${edge(x, false).toFixed(1)}`; d += ` L${f + hw},${tip + hw} A${hw},${hw} 0 0 0 ${f - hw},${tip + hw} L${f - hw},${edge(f - hw, false).toFixed(1)}`; x = f - hw - 3; }
  for (; x > L; x -= 3) d += ` L${x},${edge(x, false).toFixed(1)}`;
  d += " Z";
  const rib = [[80,200],[75,250],[130,285],[190,300],[150,150],[230,130],[300,120],[310,180],[350,300],[400,140],[265,290],[85,160],[420,190]];
  const loop = (cx: number, cy: number, k: number) => smooth(Array.from({ length: 12 }, (_, i) => { const a = (i / 12) * Math.PI * 2, w = 1 + 0.25 * Math.sin(a * 3 + k); return [cx + 25 * k * w * Math.cos(a), cy + 18 * k * w * Math.sin(a)]; }), true);
  return (
    <g>
      <rect x={15} y={55} width={460} height={320} rx={155} fill="#e98f76" stroke="#7a3322" strokeWidth={2.4} />
      <rect x={27} y={67} width={436} height={296} rx={143} fill="#fbe7cf" stroke="#7a3322" strokeWidth={1.6} />
      <path d={d} fill="#f4cf8a" stroke="#7a3322" strokeWidth={10} strokeLinejoin="round" />
      <path d={d} fill="none" stroke="#d9694f" strokeWidth={7} strokeLinejoin="round" />
      <Tubes f="#c8456a" o="#6b1f3a" sw={1.4} items={[[loop(268, 220, 1), 3.4], [loop(88, 222, 0.8), 3.4]]} />
      {rib.map(([cx, cy], i) => <circle key={i} cx={cx} cy={cy} r={4.2} fill="#7d68c0" stroke="#3a2c70" strokeWidth={1.1} />)}
    </g>
  );
}

function Flower() {
  const half = (
    <g>
      {/* A petal and a sepal; the other side is the mirror. */}
      <path d="M228,332 C180,322 70,272 30,172 C20,135 38,88 76,74 C110,62 132,110 150,170 C170,236 200,300 228,332 Z" fill="#ee9fb4" stroke="#8a3050" strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M78,96 C90,150 150,260 215,322 M50,130 C80,200 150,290 210,325" fill="none" stroke="#c9688a" strokeWidth={1.2} />
      <path d="M234,350 C190,356 112,352 62,322 C96,298 172,300 226,326 Z" fill="#8fbb62" stroke="#3f6420" strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M210,340 C170,338 120,328 90,322" fill="none" stroke="#5f8a38" strokeWidth={1.2} />
      {/* Two stamens each side: a thread and a head with its pollen sacs. */}
      <Tubes f="#f4f0c4" o="#7d6a2a" items={[["M226,326 C190,280 150,220 128,168", 5]]} cap="round" sw={1.6} />
      <Tubes f="#f4f0c4" o="#7d6a2a" items={[["M232,326 C210,270 190,200 178,140", 5]]} cap="round" sw={1.6} />
      <g transform="rotate(-22 124 150)"><ellipse cx={124} cy={150} rx={13} ry={25} fill="#eeb53a" stroke="#7d5a10" strokeWidth={2} /><path d="M124,126 L124,174" stroke="#7d5a10" strokeWidth={1.4} /></g>
      <g transform="rotate(-10 176 118)"><ellipse cx={176} cy={118} rx={13} ry={25} fill="#eeb53a" stroke="#7d5a10" strokeWidth={2} /><path d="M176,94 L176,142" stroke="#7d5a10" strokeWidth={1.4} /></g>
    </g>
  );
  return (
    <g>
      {/* Back petal seen behind the middle. */}
      <path d="M245,330 C176,252 170,90 245,18 C320,90 314,252 245,330 Z" fill="#f6bccb" stroke="#8a3050" strokeWidth={2.2} />
      <path d="M245,40 L245,300 M225,90 C218,160 225,240 240,300 M265,90 C272,160 265,240 250,300" fill="none" stroke="#d98aa4" strokeWidth={1.2} />
      {/* Stem widening into the receptacle. */}
      <path d="M232,352 C232,380 230,400 228,420 L262,420 C260,400 258,380 258,352 Z" fill="#7da856" stroke="#3f6420" strokeWidth={2.2} strokeLinejoin="round" />
      {half}
      <g transform="translate(490,0) scale(-1,1)">{half}</g>
      <path d="M204,322 C222,316 268,316 286,322 C286,340 268,358 258,360 L232,360 C222,358 204,340 204,322 Z" fill="#b9d078" stroke="#3f6420" strokeWidth={2.2} strokeLinejoin="round" />
      {/* The carpel: stigma, style and the hollow ovary with its ovules. */}
      <path d="M237,240 C239,190 239,140 238,104 L252,104 C251,140 251,190 253,240 Z" fill="#d3e29a" stroke="#4f6a1c" strokeWidth={2} strokeLinejoin="round" />
      <path d="M245,108 C228,112 216,100 222,88 C226,78 238,80 245,88 C252,80 264,78 268,88 C274,100 262,112 245,108 Z" fill="#e8d24a" stroke="#6d6210" strokeWidth={2} strokeLinejoin="round" />
      <path d="M245,232 C275,240 296,270 292,296 C288,316 268,328 245,328 C222,328 202,316 198,296 C194,270 215,240 245,232 Z" fill="#a9cc6e" stroke="#3f6420" strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M245,250 C264,256 278,276 274,294 C270,308 258,314 245,314 C232,314 220,308 216,294 C212,276 226,256 245,250 Z" fill="#eaf3cf" stroke="#3f6420" strokeWidth={1.6} />
      {[[229,272,216],[225,292,214],[261,272,274],[265,292,276]].map(([x, y, w], i) => (
        <g key={i}><path d={`M${x},${y} L${w},${y - 2}`} stroke="#3f6420" strokeWidth={1.8} /><ellipse cx={x} cy={y} rx={7} ry={5.5} fill="#f6efb8" stroke="#6d6210" strokeWidth={1.4} /></g>
      ))}
    </g>
  );
}

function Tooth() {
  const O = "#6a5230";
  const spots = [[60,240],[98,262],[50,300],[88,330],[120,370],[60,370],[105,225],[385,240],[350,262],[400,295],[362,320],[330,365],[395,355],[360,225],[227,300],[210,345],[244,352],[227,385]];
  return (
    <g>
      {/* Jawbone, spongy inside, with the nerve and vessels running through it. */}
      <path d="M26,186 L424,186 L424,420 L26,420 Z" fill="#e7d6ae" stroke={O} strokeWidth={2.2} strokeLinejoin="round" />
      {spots.map(([x, y], i) => <ellipse key={i} cx={x} cy={y} rx={10 + (i % 3) * 3} ry={7 + (i % 2) * 3} fill="#d3bd88" stroke="#a48c56" strokeWidth={1} />)}
      {/* Gum over the bone on each side of the neck of the tooth. */}
      <path d="M26,132 C60,112 104,112 124,146 L132,214 C100,208 60,208 26,214 Z" fill="#ec9aa6" stroke="#8a3a4a" strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M424,132 C390,112 350,112 330,146 L322,214 C354,208 394,208 424,214 Z" fill="#ec9aa6" stroke="#8a3a4a" strokeWidth={2.2} strokeLinejoin="round" />
      {/* Enamel cap, then dentine down both roots, then pulp and canals. */}
      <path d="M118,156 C104,115 104,60 126,38 C146,20 175,28 192,48 C205,60 218,72 227,76 C237,72 250,60 262,48 C279,28 308,20 328,38 C350,60 350,115 336,156 C300,172 154,172 118,156 Z" fill="#fbfaf2" stroke={O} strokeWidth={2.4} strokeLinejoin="round" />
      <path d="M129,158 C120,118 124,74 140,58 C155,46 172,52 186,68 C200,82 216,94 227,98 C238,94 254,82 268,68 C282,52 299,46 314,58 C330,74 334,118 325,158 C328,230 322,320 295,386 C284,396 272,386 268,360 C260,310 255,265 227,238 C199,265 194,310 186,360 C182,386 170,396 159,386 C132,320 126,230 129,158 Z" fill="#f4dc9c" stroke={O} strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M165,132 C158,100 172,88 186,104 C200,118 214,128 227,131 C240,128 254,118 268,104 C282,88 296,100 289,132 C289,165 284,195 276,212 C286,250 293,320 291,392 L281,392 C281,320 272,250 258,206 C250,194 240,188 227,188 C214,188 204,194 196,206 C182,250 173,320 173,392 L163,392 C161,320 168,250 178,212 C170,195 165,165 165,132 Z" fill="#ee8f86" stroke="#8a3a31" strokeWidth={2} strokeLinejoin="round" />
      {/* In the pulp: artery, vein and nerve, leaving through the tip of each root. */}
      <Tubes f="#d9403a" o="#6d1f1a" sw={1} items={[["M188,132 C184,190 176,300 167,396 L167,404", 2.2], ["M266,132 C272,190 284,300 286,396 L286,404", 2.2]]} />
      <Tubes f="#4f74b4" o="#22386a" sw={1} items={[["M198,145 C192,190 174,300 170,396 L170,409", 2.2], ["M256,145 C264,190 282,300 283,396 L283,409", 2.2]]} />
      <Tubes f="#f2d36b" o="#7d6620" sw={1} items={[["M214,158 C196,168 184,205 179,250 C174,300 170,350 168.5,396 L168.5,414", 1.8], ["M240,158 C258,168 270,205 275,250 C280,300 284,350 285.5,396 L285.5,414", 1.8]]} />
      <Tubes f="#d9403a" o="#6d1f1a" sw={1.2} items={[["M26,403 L424,403", 5.5]]} />
      <Tubes f="#4f74b4" o="#22386a" sw={1.2} items={[["M26,409.5 L424,409.5", 5.5]]} />
      <Tubes f="#f2d36b" o="#7d6620" sw={1.2} items={[["M26,415.5 L424,415.5", 4.5]]} />
      {/* What the words crown and root cover: above the gum, and in the bone. */}
      <path d="M436,28 L450,28 L450,150 L436,150 L441,89 Z" fill="#f5c98a" stroke={O} strokeWidth={1.8} strokeLinejoin="round" />
      <path d="M436,156 L450,156 L450,392 L436,392 L441,274 Z" fill="#c7b5e6" stroke={O} strokeWidth={1.8} strokeLinejoin="round" />
    </g>
  );
}

// A small mitochondrion for inside a cell.
function MiniMito({ x, y, a, l = 74, w = 32 }: { x: number; y: number; a: number; l?: number; w?: number }) {
  const n = Math.floor(l / 12), h = w / 2 - 4;
  return (
    <g transform={`translate(${x},${y}) rotate(${a})`}>
      <rect x={-l / 2} y={-w / 2} width={l} height={w} rx={w / 2} fill="#ec9a7f" stroke="#7a3322" strokeWidth={1.8} />
      <rect x={-l / 2 + 4} y={-w / 2 + 4} width={l - 8} height={w - 8} rx={w / 2 - 4} fill="#f8d7a8" stroke="#a14a32" strokeWidth={1.2} />
      {Array.from({ length: n }, (_, i) => { const X = -l / 2 + 14 + i * ((l - 28) / Math.max(n - 1, 1)), up = i % 2 ? 1 : -1; return <path key={i} d={`M${X},${up * h} L${X},${-up * 1.5}`} stroke="#a14a32" strokeWidth={2.2} strokeLinecap="round" />; })}
    </g>
  );
}

// Golgi: a stack of flattened curved sacs with little sacs budding off.
function Golgi({ x, y, a, k = 1 }: { x: number; y: number; a: number; k?: number }) {
  return (
    <g transform={`translate(${x},${y}) rotate(${a}) scale(${k})`}>
      <Tubes f="#efb86e" o="#7d5218" cap="round" sw={1.8} items={[0, 1, 2, 3, 4].map((i) => [`M${-38 + i * 3},${-20 + i * 11} Q0,${-34 + i * 11} ${38 - i * 3},${-20 + i * 11}`, 7] as [string, number])} />
      {[[-48,-22],[47,-16],[-40,30],[40,32],[52,6]].map(([cx, cy], i) => <circle key={i} cx={cx} cy={cy} r={4.5} fill="#efb86e" stroke="#7d5218" strokeWidth={1.3} />)}
    </g>
  );
}

// Rough ER: wavy flat sacs following a curve round the nucleus, dotted with ribosomes.
function RoughER({ cx, cy, rs, a0, a1 }: { cx: number; cy: number; rs: number[]; a0: number; a1: number }) {
  const at = (r: number, a: number, off = 0) => { const t = (a * Math.PI) / 180, R = r + 3 * Math.sin(a * 0.35) + off; return [+(cx + R * Math.cos(t)).toFixed(1), +(cy + R * Math.sin(t)).toFixed(1)]; };
  const span = Array.from({ length: 13 }, (_, i) => a0 + ((a1 - a0) * i) / 12);
  const dots = Array.from({ length: Math.round((a1 - a0) / 7) }, (_, i) => a0 + 3 + i * 7);
  return (
    <g>
      <Tubes f="#d9c1e8" o="#5f4686" cap="round" sw={1.6} items={rs.map((r) => [smooth(span.map((a) => at(r, a))), 8] as [string, number])} />
      {rs.flatMap((r, j) => dots.flatMap((a, i) => [-1, 1].map((s) => { const [x, y] = at(r, a + (s > 0 ? 3 : 0), s * 6); return <circle key={j + "-" + i + "-" + s} cx={x} cy={y} r={1.7} fill="#4a3a78" />; })))}
    </g>
  );
}

function AnimalCell() {
  const pts = Array.from({ length: 16 }, (_, i) => { const a = (i / 16) * Math.PI * 2, w = 1 + 0.03 * Math.sin(a * 3) + 0.02 * Math.cos(a * 5); return [+(245 + 226 * w * Math.cos(a)).toFixed(1), +(215 + 194 * w * Math.sin(a)).toFixed(1)]; });
  const cell = smooth(pts, true);
  const free = [[120,120],[150,90],[300,50],[370,120],[440,240],[250,355],[300,375],[210,390],[110,295],[60,190],[85,200],[260,75],[420,150],[150,380],[385,290],[60,255]];
  return (
    <g>
      <path d={cell} fill="#fbe9c6" stroke="#6d4a22" strokeWidth={7} />
      <path d={cell} fill="none" stroke="#e8a85f" strokeWidth={4} />
      {free.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={2.8} fill="#4a3a78" />)}
      <RoughER cx={205} cy={205} rs={[86, 104, 122]} a0={-55} a1={70} />
      {/* The nucleus, its double envelope with pores, and the nucleolus. */}
      <circle cx={205} cy={205} r={74} fill="#c7b5e6" stroke="#4a3a78" strokeWidth={5} />
      <circle cx={205} cy={205} r={74} fill="none" stroke="#e6dcf5" strokeWidth={1.4} strokeDasharray="12 5" />
      {[[170,170],[250,175],[160,235],[240,250],[205,158],[190,262],[256,215],[148,200]].map(([x, y], i) => <path key={i} d={`M${x - 8},${y} q6,-6 12,0 q4,5 8,0`} fill="none" stroke="#8d70b5" strokeWidth={2} strokeLinecap="round" />)}
      <circle cx={208} cy={208} r={22} fill="#7d5ea8" stroke="#3a2c70" strokeWidth={2} />
      {/* Smooth ER: bare tubes, no dots. */}
      <Tubes f="#bfe0d0" o="#2f6b5a" cap="round" sw={1.6} items={[[smooth([[46,150],[70,128],[92,146],[112,124],[134,136],[122,110]]), 7], [smooth([[60,170],[84,172],[100,160],[122,172]]), 7], [smooth([[92,146],[84,172]]), 7], [smooth([[92,100],[112,124]]), 7]]} />
      <MiniMito x={345} y={82} a={-24} />
      <MiniMito x={432} y={205} a={84} l={70} w={30} />
      <MiniMito x={85} y={325} a={-58} l={70} w={30} />
      <MiniMito x={250} y={378} a={8} l={62} w={26} />
      <Golgi x={360} y={325} a={-28} k={0.95} />
      {[[305,335,15],[140,345,12]].map(([x, y, r], i) => <g key={i}><circle cx={x} cy={y} r={r} fill="#d96a7e" stroke="#7a2438" strokeWidth={2} />{[[-4,-3],[4,-1],[-1,4],[3,5]].map(([dx, dy], j) => <circle key={j} cx={x + dx} cy={y + dy} r={1.6} fill="#7a2438" />)}</g>)}
      <circle cx={75} cy={240} r={26} fill="#cfe6f2" stroke="#3f6f8c" strokeWidth={2.2} />
      {/* Centrosome: a pair of short barrels at right angles. */}
      <g transform="translate(205,72) scale(1.3)">
        <g transform="rotate(20)"><rect x={-25} y={-8} width={26} height={16} rx={2} fill="#9fce8a" stroke="#3f6420" strokeWidth={1.6} /><path d="M-19,-8 L-19,8 M-12,-8 L-12,8 M-5,-8 L-5,8" stroke="#3f6420" strokeWidth={1.2} /></g>
        <g transform="rotate(110)"><rect x={-5} y={-8} width={26} height={16} rx={2} fill="#9fce8a" stroke="#3f6420" strokeWidth={1.6} /><path d="M1,-8 L1,8 M8,-8 L8,8 M15,-8 L15,8" stroke="#3f6420" strokeWidth={1.2} /></g>
      </g>
    </g>
  );
}

function Chloroplast({ x, y, a, l = 92, w = 44 }: { x: number; y: number; a: number; l?: number; w?: number }) {
  const n = Math.floor((l - 20) / 18);
  return (
    <g transform={`translate(${x},${y}) rotate(${a})`}>
      <ellipse rx={l / 2} ry={w / 2} fill="#7fb35a" stroke="#2f5a1c" strokeWidth={2} />
      <ellipse rx={l / 2 - 4} ry={w / 2 - 4} fill="#cfe59a" stroke="#4a7a2a" strokeWidth={1} />
      {Array.from({ length: n }, (_, i) => { const X = -((n - 1) * 18) / 2 + i * 18; return <g key={i}>{[-9, -3, 3, 9].map((d) => <rect key={d} x={X - 6} y={d - 2.5} width={12} height={5} rx={1.6} fill="#4f9440" stroke="#2f5a1c" strokeWidth={0.7} />)}</g>; })}
    </g>
  );
}

function PlantCell() {
  const free = [[60,70],[120,62],[300,50],[300,380],[440,92],[60,250],[130,250],[56,380],[440,372],[195,386],[150,88],[405,50],[318,388]];
  return (
    <g>
      {/* Thick wall outside, thin membrane just inside it. */}
      <rect x={14} y={14} width={462} height={402} rx={26} fill="#9cc66e" stroke="#3f6420" strokeWidth={2.4} />
      <rect x={30} y={30} width={430} height={370} rx={16} fill="#fbe9c6" stroke="#6d4a22" strokeWidth={5} />
      <rect x={30} y={30} width={430} height={370} rx={16} fill="none" stroke="#e8a85f" strokeWidth={2.4} />
      {free.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={2.8} fill="#4a3a78" />)}
      {/* The central vacuole fills most of the cell and pushes the rest to the edges. */}
      <path d={smooth([[170,100],[290,92],[400,104],[420,190],[412,300],[320,342],[210,336],[160,290],[168,190]], true)} fill="#cfe6f2" stroke="#3f6f8c" strokeWidth={2.6} />
      <RoughER cx={92} cy={132} rs={[72, 90]} a0={50} a1={130} />
      <circle cx={92} cy={132} r={56} fill="#c7b5e6" stroke="#4a3a78" strokeWidth={4.5} />
      <circle cx={92} cy={132} r={56} fill="none" stroke="#e6dcf5" strokeWidth={1.2} strokeDasharray="10 4" />
      {[[62,110],[120,110],[64,160],[110,170]].map(([x, y], i) => <path key={i} d={`M${x - 8},${y} q6,-6 12,0 q4,5 8,0`} fill="none" stroke="#8d70b5" strokeWidth={2} strokeLinecap="round" />)}
      <circle cx={96} cy={136} r={17} fill="#7d5ea8" stroke="#3a2c70" strokeWidth={2} />
      <Chloroplast x={232} y={60} a={-3} />
      <Chloroplast x={358} y={62} a={5} />
      <Chloroplast x={436} y={215} a={90} l={86} w={38} />
      <Chloroplast x={252} y={372} a={3} />
      <Chloroplast x={378} y={362} a={-14} />
      <MiniMito x={130} y={370} a={-8} l={66} w={28} />
      <MiniMito x={438} y={320} a={88} l={56} w={24} />
      <Golgi x={92} y={300} a={0} k={0.92} />
    </g>
  );
}

// The tangled loop of DNA: one closed thread.
const dnaAt = (t: number): [number, number] => [+(288 + 68 * Math.sin(3 * t + 0.5) + 22 * Math.sin(7 * t)).toFixed(1), +(215 + 34 * Math.sin(4 * t) + 16 * Math.cos(9 * t + 1)).toFixed(1)];

function BacterialCell() {
  const pili: [number, number][] = [[235,-140],[235,-112],[260,-90],[320,-90],[345,-70],[345,-42],[235,140],[235,112],[260,90],[320,90],[345,70],[345,42]];
  const dna = smooth(Array.from({ length: 96 }, (_, i) => dnaAt((i / 96) * Math.PI * 2)), true);
  const rib = [[176,180],[172,222],[190,262],[230,278],[300,281],[350,279],[402,225],[408,200],[395,170],[345,150],[290,148],[235,150],[205,160],[184,240],[260,279],[325,280],[340,270]];
  return (
    <g>
      <rect x={122} y={102} width={336} height={226} rx={113} fill="#fbe7a8" stroke="#8a6e20" strokeWidth={2} />
      <rect x={142} y={122} width={296} height={186} rx={93} fill="#86b868" stroke="#2f5a1c" strokeWidth={2} />
      {/* The long whip and the short hairs start at the membrane and pass out through every layer. */}
      <Tubes f="#d29a58" o="#6d4a22" cap="round" items={[[smooth([[170,222],[108,250],[62,222],[42,262],[96,300],[78,345],[26,342],[28,394],[80,410]]), 5]]} />
      <Tubes f="#d29a58" o="#6d4a22" cap="round" sw={1.6} items={pili.map(([x, a]) => { const t = (a * Math.PI) / 180, c = Math.cos(t), n = Math.sin(t); return [`M${(x + 76 * c).toFixed(1)},${(215 + 76 * n).toFixed(1)} L${(x + 143 * c).toFixed(1)},${(215 + 143 * n).toFixed(1)}`, 3] as [string, number]; })} />
      <rect x={154} y={134} width={272} height={162} rx={81} fill="#ec9a7f" stroke="#7a3322" strokeWidth={1.8} />
      <rect x={161} y={141} width={258} height={148} rx={74} fill="#f7efd6" stroke="#7a3322" strokeWidth={1.4} />
      <Tubes f="#5f8fc9" o="#22386a" sw={1.4} items={[[dna, 3]]} />
      {[[196,186,15],[380,255,11]].map(([x, y, r], i) => <circle key={i} cx={x} cy={y} r={r} fill="none" stroke="#22386a" strokeWidth={5} />)}
      {[[196,186,15],[380,255,11]].map(([x, y, r], i) => <circle key={"p" + i} cx={x} cy={y} r={r} fill="none" stroke="#d9694f" strokeWidth={3} />)}
      {rib.map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3.2} fill="#4a3a78" />)}
    </g>
  );
}

// NEXT


export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Anchors }> = {
  heart: { draw: Heart, anchors: {
    "superior-vena-cava": [155, 60], aorta: [345, 62], "pulmonary-artery": [360, 113], "pulmonary-veins": [440, 205],
    "left-atrium": [350, 185], "right-atrium": [140, 210], mitral: [332, 255], tricuspid: [153, 285],
    "left-ventricle": [352, 320], "right-ventricle": [228, 325], septum: [292, 320], "inferior-vena-cava": [110, 370],
  } },
  brain: { draw: Brain, anchors: {
    parietal: [330, 80], frontal: [130, 140], occipital: [435, 182], temporal: [260, 250], cerebellum: [395, 322], brainstem: [292, 345], "spinal-cord": [316, 400],
  } },
  eye: { draw: Eye, anchors: {
    sclera: [354, 60], choroid: [383, 97], retina: [402, 136], ciliary: [138, 118], iris: [122, 155], vitreous: [290, 170],
    lens: [160, 215], pupil: [120, 215], fovea: [421, 215], aqueous: [90, 245], cornea: [63, 175], "optic-nerve": [458, 292],
  } },
  digestive: { draw: Digestive, anchors: {
    mouth: [230, 74], esophagus: [250, 112], stomach: [340, 190], liver: [140, 170], gallbladder: [152, 248], pancreas: [320, 275],
    "large-intestine": [414, 320], "small-intestine": [270, 360], rectum: [248, 400], anus: [246, 414],
  } },
  lungs: { draw: Lungs, anchors: {
    larynx: [228, 38], trachea: [240, 120], bronchus: [205, 208], "left-lung": [415, 195], bronchiole: [372, 150], "right-lung": [75, 300], alveoli: [405, 303], diaphragm: [360, 359],
  } },
  kidney: { draw: Kidney, anchors: {
    cortex: [205, 34], nephron: [414, 345], medulla: [238, 105], "renal-artery": [410, 135], "renal-pelvis": [228, 224], "renal-vein": [410, 176], ureter: [349, 350],
  } },
  arm: { draw: Arm, anchors: {
    deltoid: [120, 95], humerus: [138, 240], biceps: [200, 220], triceps: [75, 240], brachialis: [165, 290], flexors: [270, 295], tendon: [385, 292], extensors: [260, 370],
  } },
  neuron: { draw: Neuron, anchors: {
    dendrites: [160, 45], "axon-terminals": [417, 295], "cell-body": [138, 125], myelin: axonAt(SHEATH[1] + 0.03), nucleus: [120, 116], node: axonAt(SHEATH[2] + 0.093), axon: axonAt(0.09), synapse: [472, 298],
  } },
  mitochondrion: { draw: Mitochondrion, anchors: {
    outer: [469, 215], "intermembrane-space": [447, 250], inner: [437, 200], ribosomes: [350, 300], matrix: [415, 235], cristae: [353, 215], dna: [293, 220],
  } },
  flower: { draw: Flower, anchors: {
    stigma: [245, 94], anther: [366, 150], petal: [440, 170], style: [245, 170], filament: [326, 240], ovary: [245, 300], ovule: [265, 292], sepal: [390, 330], receptacle: [245, 345], stem: [245, 395],
  } },
  tooth: { draw: Tooth, anchors: {
    enamel: [339, 90], crown: [445, 89], dentine: [308, 250], pulp: [227, 160], gum: [385, 165], bone: [385, 290], root: [445, 274], vessels: [355, 403],
  } },
  "animal-cell": { draw: AnimalCell, anchors: {
    membrane: [470, 215], cytoplasm: [415, 110], nucleus: [165, 215], nucleolus: [208, 208], mitochondrion: [345, 82], "rough-er": [315, 180], "smooth-er": [92, 146], golgi: [360, 325], ribosome: [420, 150], lysosome: [305, 335], centrosome: [205, 72], vacuole: [75, 240],
  } },
  "plant-cell": { draw: PlantCell, anchors: {
    wall: [468, 110], membrane: [460, 170], cytoplasm: [440, 140], nucleus: [65, 135], nucleolus: [96, 136], vacuole: [290, 215], chloroplast: [358, 62], mitochondrion: [130, 370], "rough-er": [92, 222], golgi: [92, 300], ribosome: [440, 372],
  } },
  "bacterial-cell": { draw: BacterialCell, anchors: {
    capsule: [418, 142], wall: [429, 192], membrane: [420, 235], cytoplasm: [395, 195], nucleoid: dnaAt(0.6), plasmid: [391, 255], ribosome: [230, 278], pilus: [389, 95], flagellum: [62, 222],
  } },
  ear: { draw: Ear, anchors: {
    "semicircular-canals": [388, 50], "auditory-nerve": [458, 232], ossicles: [320, 160], eardrum: [270, 212], cochlea: [462, 300], canal: [190, 210], pinna: [52, 150], "eustachian-tube": [355, 382],
  } },
};
