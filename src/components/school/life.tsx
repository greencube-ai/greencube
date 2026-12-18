// School diagrams, group "life". See BRIEF.md. All labels come from life.json.
type Pt = [number, number];
const seq = (n: number) => Array.from({ length: n }, (_, i) => i);
const rad = (d: number) => (d * Math.PI) / 180;
const polar = (cx: number, cy: number, r: number, deg: number): Pt => [cx + r * Math.cos(rad(deg)), cy + r * Math.sin(rad(deg))];
const rnd = (n: number) => Math.round(n * 10) / 10;

// A line with an outline: reads on cream and on dark.
function Tube({ d, w, fill, line }: { d: string; w: number; fill: string; line: string }) {
  const base = { d, fill: "none", strokeLinecap: "round", strokeLinejoin: "round" } as const;
  return (
    <g>
      <path {...base} stroke={line} strokeWidth={w + 2.4} />
      <path {...base} stroke={fill} strokeWidth={w} />
    </g>
  );
}

/* ---------- Leaf, transverse section ---------- */
const LEAF_SPONGY: [number, number, number, number, number][] = [];
seq(4).forEach((row) => seq(12).forEach((col) => {
  const x = 30 + col * 39 + (row % 2) * 18 + 5 * Math.sin(col * 2.1 + row);
  const y = 215 + row * 38 + 5 * Math.sin(col * 1.3 + row * 2);
  const nearVein = Math.hypot(x - 340, y - 262) < 88;
  const nearPore = Math.hypot(x - 107, y - 335) < 44;
  if (x < 460 && !nearVein && !nearPore) LEAF_SPONGY.push([x, y, 18 + 3 * Math.sin(col + row), 14 + 3 * Math.cos(col * 2 + row), (col * 37 + row * 53) % 60 - 30]);
}));

function LeafSection() {
  const chl = { fill: "#3f8f3a", stroke: "#1f4f20", strokeWidth: 0.8 };
  return (
    <g>
      <rect x={15} y={70} width={460} height={282} fill="#eef3d6" stroke="#4f7a3a" strokeWidth={2} />
      {/* Palisade: tall cells side by side, chloroplasts along their walls */}
      {seq(13).map((i) => (
        <g key={i}>
          <rect x={16 + i * 35.3} y={73} width={34} height={122} rx={12} fill="#9dcb75" stroke="#3f7030" strokeWidth={1.6} />
          {seq(6).map((j) => (
            <g key={j}>
              <ellipse cx={24 + i * 35.3} cy={88 + j * 18.5} rx={4.5} ry={6.5} {...chl} />
              <ellipse cx={42 + i * 35.3} cy={88 + j * 18.5} rx={4.5} ry={6.5} {...chl} />
            </g>
          ))}
        </g>
      ))}
      {/* Spongy cells: round, loose, air between them */}
      {LEAF_SPONGY.map(([x, y, rx, ry, a], i) => (
        <g key={i} transform={`rotate(${a} ${x} ${y})`}>
          <ellipse cx={x} cy={y} rx={rx} ry={ry} fill="#bcdc95" stroke="#3f7030" strokeWidth={1.5} />
          <ellipse cx={x - 8} cy={y - 4} rx={3.6} ry={2.8} {...chl} />
          <ellipse cx={x + 8} cy={y + 4} rx={3.6} ry={2.8} {...chl} />
        </g>
      ))}
      {/* The vein: sheath around xylem (upper side) and phloem (lower side) */}
      <ellipse cx={340} cy={262} rx={70} ry={66} fill="#f3ecd2" stroke="#7a6a3a" strokeWidth={1.5} />
      {seq(18).map((i) => { const [x, y] = polar(340, 262, 1, i * 20); return <ellipse key={i} cx={340 + (x - 340) * 68} cy={262 + (y - 262) * 64} rx={11.5} ry={11.5} fill="#e4dfa8" stroke="#7a6a3a" strokeWidth={1.5} />; })}
      {[[312, 226, 11], [340, 222, 13], [368, 226, 11], [325, 250, 10], [355, 250, 10]].map(([x, y, r], i) => (
        <circle key={i} cx={x} cy={y} r={r} fill="#bcd2f0" stroke="#3f5f96" strokeWidth={3} />
      ))}
      {seq(11).map((i) => { const row = i < 5 ? 0 : i < 9 ? 1 : 2; const start = [0, 5, 9][row]; const count = [5, 4, 2][row]; return <circle key={i} cx={340 + (i - start - (count - 1) / 2) * 17} cy={276 + row * 15} r={7.5} fill="#f0b7a6" stroke="#a3503f" strokeWidth={1.3} />; })}
      {/* Upper surface */}
      <rect x={15} y={24} width={460} height={11} rx={3} fill="#f4e59a" stroke="#8d7a2f" strokeWidth={1.6} />
      {seq(10).map((i) => <rect key={i} x={15 + i * 46} y={35} width={46} height={36} rx={5} fill="#e2f0d2" stroke="#4f7a3a" strokeWidth={1.6} />)}
      {/* Lower surface, with one stoma: two guard cells around a pore */}
      {seq(10).filter((i) => i < 1 || i > 2).map((i) => <rect key={i} x={15 + i * 46} y={350} width={46} height={36} rx={5} fill="#e2f0d2" stroke="#4f7a3a" strokeWidth={1.6} />)}
      <path d="M15,386 H98 V397 H15 Z M116,386 H475 V397 H116 Z" fill="#f4e59a" stroke="#8d7a2f" strokeWidth={1.6} />
      <rect x={98} y={345} width={18} height={56} fill="#eef3d6" />
      {[80, 134].map((x) => (
        <g key={x}>
          <ellipse cx={x} cy={366} rx={18.5} ry={20} fill="#a9d37f" stroke="#2f5f28" strokeWidth={2.2} />
          <ellipse cx={x - 8} cy={358} rx={4} ry={3} {...chl} />
          <ellipse cx={x + 8} cy={374} rx={4} ry={3} {...chl} />
        </g>
      ))}
    </g>
  );
}

/* ---------- Root tip, lengthwise ---------- */
function RootTip() {
  const out = "M150,12 L150,305 C150,365 195,416 225,416 C255,416 300,365 300,305 L300,12 Z";
  const rows: number[] = [];
  for (let y = 12; y < 170; y += 30) rows.push(y);
  for (let y = 170, h = 32; y < 300; y += h, h = Math.max(13, h - 3)) rows.push(y);
  const cortex = [162, 180, 198, 234, 252, 270];
  return (
    <g>
      <defs><clipPath id="gc-root-body"><path d={out} /></clipPath></defs>
      {/* Root hairs: long outgrowths of single epidermal cells, only in the mature zone */}
      {seq(8).map((i) => {
        const y = 22 + i * 19;
        const left = 104 - (i % 3) * 22;
        const right = 340 + (i % 3) * 14;
        return (
          <g key={i}>
            <Tube d={`M152,${y} C130,${y - 7} ${left + 22},${y + 9} ${left - 12},${y + 3}`} w={3} fill="#f7ecd0" line="#8a6a3a" />
            <Tube d={`M298,${y + 8} C320,${y + 1} ${right - 22},${y + 17} ${right + 12},${y + 10}`} w={3} fill="#f7ecd0" line="#8a6a3a" />
          </g>
        );
      })}
      <path d={out} fill="#f5e7c3" />
      <g clipPath="url(#gc-root-body)">
        {/* Epidermis: one layer of cells on the outside */}
        {[150, 288].map((x) => rows.map((y, i) => <rect key={`${x}${y}`} x={x} y={y} width={12} height={(rows[i + 1] ?? 305) - y} fill="#e9c98a" stroke="#8a6a3a" strokeWidth={1.1} />))}
        {/* Cortex cells: long in the upper zones, shorter toward the tip */}
        {cortex.map((x) => rows.map((y, i) => <rect key={`${x}${y}`} x={x} y={y} width={18} height={(rows[i + 1] ?? 305) - y} fill="#f6eccd" stroke="#a88d55" strokeWidth={1} />))}
        {/* Vascular tissue: xylem in the middle, phloem at each side; it fades out above the meristem */}
        <path d="M216,12 V270 L225,294 L234,270 V12 Z" fill="#c9a0d8" stroke="#6d4a86" strokeWidth={1.5} />
        {rows.filter((y) => y < 250).map((y) => <path key={y} d={`M216,${y} H234 M216,${y + 8} H234`} stroke="#6d4a86" strokeWidth={1} />)}
        <path d="M216,12 V262 L207,262 C206,240 200,230 198,220 V12 Z M234,12 V262 L243,262 C244,240 250,230 252,220 V12 Z" fill="#8cc08c" stroke="#3f7a4a" strokeWidth={1.5} />
        {/* Meristem: tiny, tightly packed, dividing cells */}
        <rect x={140} y={300} width={170} height={56} fill="#e8a79a" />
        {seq(5).map((r) => seq(16).map((c) => <rect key={`${r}-${c}`} x={148 + c * 10 + (r % 2) * 5} y={300 + r * 11} width={10} height={11} fill="#efbcae" stroke="#a3503f" strokeWidth={0.9} />))}
        {/* Root cap: a dome of loose protective cells over the tip */}
        <path d="M145,350 C190,362 260,362 305,350 V420 H145 Z" fill="#d6a67a" stroke="#7a4f2a" strokeWidth={2} />
        {seq(4).map((r) => seq(8).map((c) => <ellipse key={`${r}c${c}`} cx={165 + c * 20 + (r % 2) * 10} cy={364 + r * 14} rx={10} ry={7} fill="#e2bb92" stroke="#7a4f2a" strokeWidth={1} />))}
      </g>
      <path d={out} fill="none" stroke="#6b4e22" strokeWidth={3} />
      {/* The three zones, as bars at the side */}
      {[[12, 170, "#b7d49a", "#4f7a3a"], [174, 298, "#efd584", "#8d7a2f"], [302, 354, "#e8a79a", "#a3503f"]].map(([a, b, f, s], i) => (
        <path key={i} d={`M405,${a} H425 V${b} H405`} fill={f as string} stroke={s as string} strokeWidth={2.4} strokeLinejoin="round" />
      ))}
    </g>
  );
}

/* ---------- Stem, transverse section ---------- */
function StemSection() {
  const c: Pt = [245, 215];
  return (
    <g>
      <circle cx={c[0]} cy={c[1]} r={201} fill="#7fb35f" stroke="#35601f" strokeWidth={3} />
      {seq(90).map((i) => { const a = polar(c[0], c[1], 188, i * 4); const b = polar(c[0], c[1], 200, i * 4); return <path key={i} d={`M${rnd(a[0])},${rnd(a[1])} L${rnd(b[0])},${rnd(b[1])}`} stroke="#35601f" strokeWidth={1} />; })}
      <circle cx={c[0]} cy={c[1]} r={188} fill="#cfe3a8" stroke="#35601f" strokeWidth={1.6} />
      {seq(46).map((i) => { const p = polar(c[0], c[1], 174 - (i % 2) * 2, i * 7.83); return <circle key={i} cx={p[0]} cy={p[1]} r={7.5} fill="#dcebbd" stroke="#6f9650" strokeWidth={1} />; })}
      {/* Pith and pith rays: the same soft tissue, reaching out between the bundles */}
      <circle cx={c[0]} cy={c[1]} r={160} fill="#f5efd2" stroke="#8d8a5a" strokeWidth={1.5} />
      {seq(6).map((ring) => seq(ring === 0 ? 1 : ring * 6).map((i) => { const p = polar(c[0], c[1], ring * 13, (i * 360) / Math.max(1, ring * 6) + ring * 9); return <circle key={`${ring}-${i}`} cx={p[0]} cy={p[1]} r={6.2} fill="#faf6e2" stroke="#c4bb8a" strokeWidth={0.9} />; }))}
      {/* Eight bundles in a ring: phloem outside, cambium, xylem inside */}
      {seq(8).map((i) => (
        <g key={i} transform={`translate(${c[0]} ${c[1]}) rotate(${i * 45})`}>
          <path d="M72,-15 Q78,0 72,15 L122,33 Q130,0 122,-33 Z" fill="#dd9685" stroke="#8c3f30" strokeWidth={1.8} />
          {[[88, -6], [88, 7], [104, -15], [103, 1], [104, 16], [116, -8], [116, 9]].map(([x, y], k) => <circle key={k} cx={x} cy={y} r={5} fill="#f8e2d8" stroke="#8c3f30" strokeWidth={1.4} />)}
          <path d="M122,-33 Q130,0 122,33 L128,36 Q137,0 128,-36 Z" fill="#f2d95e" stroke="#8d7a2f" strokeWidth={1.3} />
          <path d="M128,-36 Q137,0 128,36 L148,40 Q168,0 148,-40 Z" fill="#8ab8db" stroke="#2f5f8c" strokeWidth={1.8} />
        </g>
      ))}
    </g>
  );
}

/* ---------- Germinating bean, one seed half opened ---------- */
function Seed() {
  const bean = "M72,112 C72,48 150,14 240,14 C330,14 418,48 418,112 C418,172 372,200 320,190 C292,184 270,168 245,168 C220,168 198,184 170,190 C118,200 72,172 72,112 Z";
  return (
    <g>
      <path d={bean} fill="#a8683f" stroke="#5f3517" strokeWidth={3} />
      <path d="M90,112 C90,62 158,30 240,30 C322,30 400,62 400,112 C400,160 364,180 322,172 C296,166 272,150 245,150 C218,150 194,166 168,172 C126,180 90,160 90,112 Z" fill="#f3e3a6" stroke="#9a8238" strokeWidth={2} />
      <path d="M284,175 C292,172 306,180 312,186" fill="none" stroke="#3a2010" strokeWidth={8} strokeLinecap="round" />
      {/* Lateral roots and hairs behind the main root */}
      {[[232, -1, 130, 70], [250, 1, 150, 74], [272, -1, 165, 90], [292, 1, 125, 70]].map(([y, s, dx, dy], i) => (
        <Tube key={i} d={`M245,${y} C${245 + s * dx * 0.3},${y + dy * 0.08} ${245 + s * dx * 0.7},${y + dy * 0.3} ${245 + s * dx},${y + dy}`} w={6.5} fill="#efe6c4" line="#8a7a4a" />
      ))}
      {seq(9).map((i) => {
        const y = 326 + i * 7;
        const s = i % 2 ? 1 : -1;
        return <Tube key={i} d={`M${245 + s * 8},${y} q${s * 14},-3 ${s * (24 + (i % 3) * 8)},3`} w={1.8} fill="#f7f0d8" line="#8a7a4a" />;
      })}
      {/* Main root grows straight down from the seed */}
      <path d="M232,212 C232,300 235,380 240,408 Q245,417 250,408 C255,380 258,300 258,212 Z" fill="#efe6c4" stroke="#8a7a4a" strokeWidth={2} />
      {/* Hypocotyl: pale green, joins the cotyledon to the root */}
      <path d="M232,120 C226,110 232,96 245,96 C258,96 264,110 258,120 C262,150 259,190 258,214 H232 C231,190 228,150 232,120 Z" fill="#c6dc8c" stroke="#5a7a2a" strokeWidth={2} />
      {/* Plumule: the first true leaves, still folded */}
      <path d="M245,104 C244,94 238,84 230,74" fill="none" stroke="#3f7030" strokeWidth={7} strokeLinecap="round" />
      <path d="M232,78 C200,80 170,66 158,44 C192,38 226,50 232,78 Z" fill="#7fb35f" stroke="#35601f" strokeWidth={2} />
      <path d="M230,76 C232,60 250,40 282,38 C282,62 262,80 230,76 Z" fill="#94c370" stroke="#35601f" strokeWidth={2} />
    </g>
  );
}

/* ---------- Chloroplast ---------- */
function Chloroplast() {
  const c: Pt = [245, 215];
  const grana: [number, number, number][] = [[105, 180, 5], [175, 275, 6], [245, 165, 6], [315, 265, 6], [385, 190, 5]];
  const lam = ["M105,195 C130,235 150,250 175,270", "M175,270 C200,230 220,195 245,170", "M245,170 C270,205 290,245 315,262", "M315,262 C340,235 365,215 385,195", "M105,180 C150,150 200,145 245,150", "M175,300 C220,322 270,320 315,290", "M245,150 C300,140 350,160 385,180"];
  return (
    <g>
      <ellipse cx={c[0]} cy={c[1]} rx={228} ry={160} fill="#a9cf85" stroke="#2f5f28" strokeWidth={2} />
      <ellipse cx={c[0]} cy={c[1]} rx={217} ry={149} fill="#f0f6dc" stroke="#2f5f28" strokeWidth={1.2} />
      <ellipse cx={c[0]} cy={c[1]} rx={210} ry={142} fill="#7fb35f" stroke="#2f5f28" strokeWidth={1.6} />
      <ellipse cx={c[0]} cy={c[1]} rx={199} ry={131} fill="#dcebb0" stroke="#2f5f28" strokeWidth={1.6} />
      {lam.map((d, i) => <Tube key={i} d={d} w={5.5} fill="#57a04a" line="#1f4f20" />)}
      {grana.map(([x, y, n], i) => seq(n).map((k) => (
        <rect key={`${i}-${k}`} x={x - 34} y={y + (k - (n - 1) / 2) * 13 - 6} width={68} height={12} rx={6} fill="#4d9a44" stroke="#1f4f20" strokeWidth={1.6} />
      )))}
      {/* Starch grain, ribosomes and the plastid's own ring of DNA, loose in the stroma */}
      <ellipse cx={245} cy={285} rx={34} ry={20} fill="#fbf7e6" stroke="#8d8a5a" strokeWidth={2} />
      <path d="M72,262 c-14,-20 22,-30 34,-12 c10,16 -22,32 -34,12 Z" fill="none" stroke="#b5476a" strokeWidth={3.2} />
      {[[340, 120], [355, 130], [325, 110], [120, 118], [136, 128], [430, 250], [416, 262], [400, 280], [245, 110], [262, 100]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={3.8} fill="#6a5acd" stroke="#2f2780" strokeWidth={1} />)}
    </g>
  );
}

/* ---------- Tree trunk, cross section ---------- */
const trunkR = (r: number, deg: number) => r * (1 + 0.024 * Math.sin(rad(deg * 3 + 40)) + 0.014 * Math.sin(rad(deg * 5 + 110)));
const trunkP = (r: number, deg: number) => polar(245, 215, trunkR(r, deg), deg);
const trunkPath = (r: number, rough = 0) => "M" + seq(120).map((i) => {
  const a = i * 3;
  const [x, y] = polar(245, 215, trunkR(r, a) + rough * Math.sin(rad(a * 17)) + rough * 0.6 * Math.sin(rad(a * 31)), a);
  return `${rnd(x)},${rnd(y)}`;
}).join(" L") + " Z";

function TreeTrunk() {
  const ringEdges = [172, 158, 143, 128, 113, 98, 84, 70, 56, 42, 28, 16];
  return (
    <g>
      <path d={trunkPath(199, 2.2)} fill="#6e4a30" stroke="#38220f" strokeWidth={2.5} />
      <path d={trunkPath(184)} fill="#c49a6c" stroke="#38220f" strokeWidth={1.4} />
      <path d={trunkPath(177)} fill="#a8d07a" stroke="#38220f" strokeWidth={1.2} />
      {ringEdges.map((r) => {
        const heart = r <= 113;
        return (
          <g key={r}>
            <path d={trunkPath(r)} fill={heart ? "#7d4f2c" : "#c28f55"} stroke={heart ? "#4a2c14" : "#7a5228"} strokeWidth={0.8} />
            <path d={trunkPath(r - 4)} fill={heart ? "#b07a48" : "#ecd3a0"} />
          </g>
        );
      })}
      {/* Rays run straight out from the centre to the bark */}
      {seq(24).map((i) => {
        const a = i * 15 + 4;
        const [x1, y1] = trunkP(i % 2 ? 18 : 60, a);
        const [x2, y2] = trunkP(173, a);
        return <path key={i} d={`M${rnd(x1)},${rnd(y1)} L${rnd(x2)},${rnd(y2)}`} stroke="#f6ecd2" strokeWidth={2} />;
      })}
      <path d={trunkPath(9)} fill="#4a2c14" stroke="#2a180a" strokeWidth={1.2} />
    </g>
  );
}

/* ---------- Mushroom ---------- */
function Mushroom() {
  return (
    <g>
      <rect x={12} y={352} width={466} height={66} rx={6} fill="#8a6a4a" stroke="#4a3420" strokeWidth={2} />
      {/* Mycelium: threads spreading through the soil */}
      {["M235,385 C190,385 150,400 90,392 C70,388 50,396 30,390", "M240,390 C200,400 170,398 130,410", "M250,388 C300,380 340,400 400,392 C430,388 450,396 470,390", "M252,392 C290,405 330,398 372,410", "M160,396 C140,380 110,376 80,372", "M340,394 C360,378 395,378 420,370"].map((d, i) => <Tube key={i} d={d} w={3.2} fill="#f3ecd8" line="#4a3420" />)}
      {/* Gills under the cap, seen from a little below */}
      <ellipse cx={245} cy={178} rx={212} ry={50} fill="#f4dcc8" stroke="#7a4f30" strokeWidth={2} />
      {seq(72).map((i) => { const a = i * 5; const [x, y] = polar(0, 0, 1, a); return <path key={i} d={`M${rnd(245 + x * 30)},${rnd(178 + y * 8)} L${rnd(245 + x * 210)},${rnd(178 + y * 49)}`} stroke="#a0704a" strokeWidth={1.1} />; })}
      {/* Spores falling from the gills */}
      {[[85, 240], [120, 262], [72, 288], [150, 245], [110, 310], [160, 298], [340, 245], [375, 268], [410, 240], [335, 296], [395, 312], [428, 285]].map(([x, y], i) => <ellipse key={i} cx={x} cy={y} rx={5} ry={3.6} fill="#7a4f8c" stroke="#3a2048" strokeWidth={1.1} />)}
      {/* Stem */}
      <path d="M218,180 C222,240 214,310 206,372 H284 C276,310 268,240 272,180 C262,188 228,188 218,180 Z" fill="#f6eedb" stroke="#7a6a4a" strokeWidth={2.4} />
      {/* Ring: remains of the veil that once covered the gills */}
      <path d="M216,232 C230,240 260,240 274,232 C288,246 296,262 300,274 C282,266 272,276 262,268 C252,278 238,278 228,268 C218,276 208,266 190,274 C194,262 202,246 216,232 Z" fill="#fbf4df" stroke="#7a6a4a" strokeWidth={2} />
      {/* Volva: the cup at the base */}
      <path d="M192,342 C210,352 280,352 298,342 C306,372 290,396 245,396 C200,396 184,372 192,342 Z" fill="#efe2bf" stroke="#7a6a4a" strokeWidth={2.4} />
      {/* Cap */}
      <path d="M33,178 C33,78 125,14 245,14 C365,14 457,78 457,178 A212,50 0 0 0 33,178 Z" fill="#c98553" stroke="#6b3d1e" strokeWidth={3} />
    </g>
  );
}

/* ---------- Virus, enveloped, cut open ---------- */
function Virus() {
  const c: Pt = [245, 215];
  const hex = seq(6).map((i) => polar(c[0], c[1], 112, i * 60 - 90));
  const hexPath = "M" + hex.map(([x, y]) => `${rnd(x)},${rnd(y)}`).join(" L") + " Z";
  return (
    <g>
      {seq(16).map((i) => (
        <g key={i} transform={`rotate(${i * 22.5 + 11} ${c[0]} ${c[1]})`}>
          <path d={`M238,60 L240,30 H250 L252,60 Z`} fill="#c9707a" stroke="#7a2f3a" strokeWidth={1.8} />
          <ellipse cx={245} cy={26} rx={14} ry={10} fill="#d9858e" stroke="#7a2f3a" strokeWidth={1.8} />
        </g>
      ))}
      <circle cx={c[0]} cy={c[1]} r={160} fill="#f2c96f" stroke="#8d6a1f" strokeWidth={1.4} />
      {seq(72).map((i) => { const a = polar(c[0], c[1], 166, i * 5); const b = polar(c[0], c[1], 150, i * 5 + 2.5); return <g key={i}><circle cx={a[0]} cy={a[1]} r={5} fill="#f8e29e" stroke="#8d6a1f" strokeWidth={1} /><circle cx={b[0]} cy={b[1]} r={4.4} fill="#f8e29e" stroke="#8d6a1f" strokeWidth={1} /></g>; })}
      <circle cx={c[0]} cy={c[1]} r={143} fill="#f6f1e0" stroke="#8d6a1f" strokeWidth={1.4} />
      {/* Capsid: a many-sided protein shell built from capsomeres */}
      <path d={hexPath} fill="#fbf7ea" stroke="#3f6f8f" strokeWidth={28} strokeLinejoin="round" />
      <path d={hexPath} fill="#fbf7ea" stroke="#8fc0dc" strokeWidth={25} strokeLinejoin="round" />
      {hex.map(([x, y], i) => {
        const [nx, ny] = hex[(i + 1) % 6];
        return seq(4).map((k) => <circle key={`${i}-${k}`} cx={x + ((nx - x) * k) / 4} cy={y + ((ny - y) * k) / 4} r={9.5} fill="#cfe6f2" stroke="#3f6f8f" strokeWidth={1.6} />);
      })}
      {/* The genetic material, coiled inside the capsid */}
      <Tube d="M205,160 C245,130 300,155 285,185 C270,215 195,180 180,215 C168,250 250,225 290,235 C320,245 290,285 245,272 C215,264 195,285 215,295" w={6} fill="#c7547a" line="#6f2342" />
    </g>
  );
}

/* ---------- DNA, right-handed double helix ---------- */
const DNA_A = 168;
const DNA_RISE = 38;
const dnaY = (k: number) => 22 + k * DNA_RISE;
const dnaX = (k: number, s: number) => 245 + s * DNA_A * Math.cos(rad(k * 36));
const BASE: Record<string, string> = { A: "#e58f7c", T: "#f2d26a", G: "#7fbd7f", C: "#83aee0" };
const DNA_SEQ = ["AT", "GC", "TA", "CG", "AT", "CG", "GC", "TA", "AT", "GC", "TA"];

function Dna() {
  const backbone = (front: boolean) => ["#5f5648", "#c9bfa8"].map((col, pass) => [-1, 1].map((s) => seq(100).map((i) => {
    const k = i / 10;
    if ((s * Math.sin(rad((k + 0.05) * 36)) > 0) !== front) return null;
    return <path key={`${pass}${s}-${i}`} d={`M${rnd(dnaX(k, s))},${rnd(dnaY(k))} L${rnd(dnaX(k + 0.1, s))},${rnd(dnaY(k + 0.1))}`} stroke={col} strokeWidth={pass ? 9 : 12} strokeLinecap="round" />;
  })));
  const beads = (front: boolean) => [-1, 1].map((s) => seq(21).map((i) => {
    const k = i / 2;
    if ((s * Math.sin(rad(k * 36)) > -0.01) !== front) return null;
    const x = dnaX(k, s);
    const y = dnaY(k);
    if (i % 2) return <circle key={`${s}-${i}`} cx={x} cy={y} r={8.5} fill="#d78ab3" stroke="#7a2f5f" strokeWidth={1.8} />;
    const pts = seq(5).map((p) => polar(x, y, 12.5, p * 72 - 90)).map(([a, b]) => `${rnd(a)},${rnd(b)}`).join(" ");
    return <polygon key={`${s}-${i}`} points={pts} fill="#f4dc9a" stroke="#8d6a1f" strokeWidth={1.8} />;
  }));
  return (
    <g>
      {backbone(false)}
      {DNA_SEQ.map((pair, k) => {
        const a = dnaX(k, -1);
        const b = dnaX(k, 1);
        const flip = a > b;
        const xL = flip ? b : a;
        const xR = flip ? a : b;
        const [l, r] = flip ? [pair[1], pair[0]] : [pair[0], pair[1]];
        const purineLeft = l === "A" || l === "G";
        const mid = xL + (xR - xL) * (purineLeft ? 0.54 : 0.46);
        const y = dnaY(k);
        const bonds = pair.includes("A") ? 2 : 3;
        return (
          <g key={k}>
            <rect x={mid - 8} y={y - 8} width={16} height={16} fill="#fbf7ea" stroke="#6a6a6a" strokeWidth={0.8} />
            {seq(bonds).map((b2) => <path key={b2} d={`M${mid - 7},${y + (b2 - (bonds - 1) / 2) * 4} H${mid + 7}`} stroke="#333" strokeWidth={1.3} />)}
            <rect x={xL} y={y - 10} width={mid - 7 - xL} height={20} fill={BASE[l]} stroke="#4a4a4a" strokeWidth={1.3} />
            <rect x={mid + 7} y={y - 10} width={xR - mid - 7} height={20} fill={BASE[r]} stroke="#4a4a4a" strokeWidth={1.3} />
            <text x={xR - xL < 140 ? mid - 14 : (xL + 12 + mid - 7) / 2} y={y + 5} fontSize={14} fontWeight="bold" textAnchor="middle" fill="#222">{l}</text>
            <text x={xR - xL < 140 ? mid + 14 : (mid + 7 + xR - 12) / 2} y={y + 5} fontSize={14} fontWeight="bold" textAnchor="middle" fill="#222">{r}</text>
          </g>
        );
      })}
      {beads(false)}
      {backbone(true)}
      {beads(true)}
      {/* The two strands run opposite ways */}
      <text x={46} y={27} fontSize={15} fill="currentColor">5′</text>
      <text x={428} y={27} fontSize={15} fill="currentColor">3′</text>
      <text x={46} y={407} fontSize={15} fill="currentColor">3′</text>
      <text x={428} y={407} fontSize={15} fill="currentColor">5′</text>
    </g>
  );
}

/* ---------- Chromosome, with the thread unwound ---------- */
function Chromosome() {
  const arm = (s: number) => (s < 0
    ? "M78,42 C84,90 104,120 112,154 C104,200 80,300 60,380"
    : "M194,42 C188,90 168,120 160,154 C168,200 192,300 212,380");
  const helix = (front: boolean) => ["#2f4a86", "#7f9fdc"].map((col, pass) => [-1, 1].map((s) => seq(44).map((i) => {
    const y = (n: number) => 26 + n * 4.4;
    const x = (n: number) => 425 + s * 30 * Math.sin(rad(n * 13));
    if ((s * Math.cos(rad((i + 0.5) * 13)) < 0) !== front) return null;
    return <path key={`${pass}${s}-${i}`} d={`M${rnd(x(i))},${rnd(y(i))} L${rnd(x(i + 1))},${rnd(y(i + 1))}`} stroke={col} strokeWidth={pass ? 5 : 7.4} strokeLinecap="round" />;
  })));
  const beads: Pt[] = [[285, 340], [345, 370], [403, 345], [436, 292]];
  return (
    <g>
      {/* The thread leaves a chromatid: DNA wound on histones, then bare double helix */}
      <Tube d="M208,290 C232,300 255,325 285,340 C305,350 322,368 345,370 C368,372 388,362 403,345 C420,330 432,312 436,292 C440,270 430,240 425,220" w={5} fill="#7f9fdc" line="#2f4a86" />
      {beads.map(([x, y], i) => (
        <g key={i}>
          <circle cx={x} cy={y} r={20} fill="#efc35f" stroke="#7a5a12" strokeWidth={2} />
          <path d={`M${x - 18},${y + 8} C${x - 6},${y - 14} ${x + 6},${y - 14} ${x + 18},${y - 8}`} fill="none" stroke="#2f4a86" strokeWidth={7} strokeLinecap="round" />
          <path d={`M${x - 18},${y + 8} C${x - 6},${y - 14} ${x + 6},${y - 14} ${x + 18},${y - 8}`} fill="none" stroke="#7f9fdc" strokeWidth={4.6} strokeLinecap="round" />
        </g>
      ))}
      {helix(false)}
      {seq(16).map((i) => {
        const y = 32 + i * 12;
        const w = 30 * Math.sin(rad((y - 26) / 4.4 * 13));
        return Math.abs(w) > 7 ? <path key={i} d={`M${rnd(425 - w)},${y} H${rnd(425 + w)}`} stroke="#d59a4a" strokeWidth={3.4} /> : null;
      })}
      {helix(true)}
      {/* Two sister chromatids held at the centromere; short arms up, long arms down */}
      {[-1, 1].map((s) => (
        <g key={s}>
          <path d={arm(s)} fill="none" stroke="#6a3f86" strokeWidth={50} strokeLinecap="round" />
          <path d={arm(s)} fill="none" stroke={s < 0 ? "#b98fd2" : "#c7a2dc"} strokeWidth={46} strokeLinecap="round" />
        </g>
      ))}
      {/* Telomeres: the caps at each end */}
      {[[78, 42, 12], [194, 42, -12], [60, 380, 14], [212, 380, -14]].map(([x, y, a], i) => (
        <path key={i} transform={`translate(${x} ${y}) rotate(${i < 2 ? -a * 0.8 : a * 0.8})`} d={i < 2 ? "M-24,0 A24,24 0 0 1 24,0 Z" : "M-24,0 A24,24 0 0 0 24,0 Z"} fill="#e77f6a" stroke="#6a3f86" strokeWidth={2} />
      ))}
      <ellipse cx={136} cy={154} rx={30} ry={20} fill="#5f7fb5" stroke="#26406f" strokeWidth={2.2} />
    </g>
  );
}

/* ---------- Sperm cell ---------- */
function bez(segs: number[][], n = 28): Pt[] {
  const out: Pt[] = [];
  segs.forEach((s) => seq(n).forEach((i) => {
    const t = i / n;
    const u = 1 - t;
    const f = (a: number, b: number, c: number, d: number) => u * u * u * a + 3 * u * u * t * b + 3 * u * t * t * c + t * t * t * d;
    out.push([f(s[0], s[2], s[4], s[6]), f(s[1], s[3], s[5], s[7])]);
  }));
  return out;
}

function ribbon(pts: Pt[], width: (t: number) => number) {
  const side = (sign: number) => pts.map((p, i) => {
    const a = pts[Math.max(0, i - 1)];
    const b = pts[Math.min(pts.length - 1, i + 1)];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
    const w = width(i / (pts.length - 1)) * sign;
    return `${rnd(p[0] - ((b[1] - a[1]) / len) * w)},${rnd(p[1] + ((b[0] - a[0]) / len) * w)}`;
  });
  return "M" + side(1).join(" L") + " L" + side(-1).reverse().join(" L") + " Z";
}

function SpermCell() {
  const head = "M18,118 C18,72 68,48 124,56 C168,62 206,92 214,118 C206,144 168,174 124,180 C68,188 18,164 18,118 Z";
  const tail = bez([[345, 118, 410, 104, 478, 118, 468, 178], [468, 178, 460, 240, 350, 226, 250, 224], [250, 224, 130, 222, 40, 236, 60, 300], [60, 300, 78, 360, 210, 336, 300, 344], [300, 344, 380, 350, 440, 368, 472, 412]]);
  return (
    <g>
      <defs><clipPath id="gc-sperm-cell-head"><path d={head} /></clipPath></defs>
      <path d={ribbon(tail, (t) => 9 - 7 * t)} fill="#dcd2ea" stroke="#5a4a7a" strokeWidth={2} strokeLinejoin="round" />
      {/* Midpiece: packed with mitochondria wound around it */}
      <path d="M232,98 H345 L350,118 L345,138 H232 Z" fill="#f5e0b0" stroke="#7a5a22" strokeWidth={2.2} strokeLinejoin="round" />
      {seq(7).map((i) => <path key={i} d={`M${240 + i * 15},100 L${234 + i * 15},136`} stroke="#7a4018" strokeWidth={9.5} strokeLinecap="round" />)}
      {seq(7).map((i) => <path key={i} d={`M${240 + i * 15},100 L${234 + i * 15},136`} stroke="#d98a4a" strokeWidth={7} strokeLinecap="round" />)}
      {/* Neck with its centriole */}
      <path d="M208,102 H234 V134 H208 Z" fill="#f1ecd8" stroke="#7a6a4a" strokeWidth={2} />
      <rect x={214} y={110} width={14} height={16} rx={2} fill="#6a9bb5" stroke="#2f4f66" strokeWidth={1.6} />
      {/* Head: acrosome cap in front, nucleus behind it */}
      <path d={head} fill="#f1ecd8" />
      <g clipPath="url(#gc-sperm-cell-head)">
        <ellipse cx={72} cy={118} rx={72} ry={72} fill="#e8b8c8" stroke="#8c3f5a" strokeWidth={2} />
        <ellipse cx={122} cy={118} rx={72} ry={48} fill="#7a68b0" stroke="#3a2f6a" strokeWidth={2.4} />
      </g>
      <path d={head} fill="none" stroke="#4a3a2a" strokeWidth={3} />
    </g>
  );
}

/* ---------- Egg cell ---------- */
function EggCell() {
  const c: Pt = [245, 215];
  return (
    <g>
      {/* Corona radiata: follicle cells standing out like rays */}
      {seq(112).map((i) => {
        const outer = i % 2 === 1;
        return <ellipse key={i} cx={245 + (outer ? 190 : 168)} cy={215} rx={outer ? 15 : 14} ry={8.6} transform={`rotate(${i * (360 / 112)} ${c[0]} ${c[1]})`} fill={outer ? "#f2c9a0" : "#eebd90"} stroke="#9a6a3a" strokeWidth={1.3} />;
      })}
      {/* Zona pellucida: a thick clear coat */}
      <circle cx={c[0]} cy={c[1]} r={156} fill="#dbe9f4" stroke="#5f85a5" strokeWidth={2.2} />
      {/* Cell membrane and cytoplasm */}
      <circle cx={c[0]} cy={c[1]} r={118} fill="#f9e7c0" stroke="#a3503f" strokeWidth={6} />
      {/* Cortical granules, in a row just under the membrane */}
      {seq(36).map((i) => { const p = polar(c[0], c[1], 104, i * 10); return <circle key={i} cx={p[0]} cy={p[1]} r={4.4} fill="#d98f8f" stroke="#7a3a3a" strokeWidth={1} />; })}
      <circle cx={225} cy={200} r={54} fill="#b7a6dc" stroke="#4f3a86" strokeWidth={2.6} />
      <circle cx={214} cy={190} r={17} fill="#5f4a9a" stroke="#2f2060" strokeWidth={1.8} />
    </g>
  );
}

/* ---------- Bony fish ---------- */
function Fish() {
  const body = "M18,218 C55,170 130,128 218,128 C300,128 368,170 412,212 C368,252 300,306 218,306 C130,306 55,268 18,218 Z";
  const rays = (points: number[][]) => points.map(([a, b, c, d], i) => <path key={i} d={`M${a},${b} L${c},${d}`} stroke="#a0662a" strokeWidth={1.2} />);
  return (
    <g>
      <defs><clipPath id="gc-fish-body"><path d={body} /></clipPath></defs>
      {/* Tail */}
      <path d="M396,214 C420,190 445,140 476,104 C470,160 462,190 444,216 C462,240 470,272 476,330 C445,292 420,240 396,214 Z" fill="#e8b36e" stroke="#7a4f1a" strokeWidth={2.4} />
      {rays([[410, 208, 464, 124], [420, 208, 458, 158], [410, 222, 464, 310], [420, 222, 458, 276]])}
      {/* Dorsal fin */}
      <path d="M140,146 C160,100 195,68 240,66 C275,72 305,105 325,165 Z" fill="#e8b36e" stroke="#7a4f1a" strokeWidth={2.4} />
      {rays([[170, 134, 188, 96], [200, 130, 216, 78], [232, 130, 244, 72], [262, 134, 272, 88], [292, 144, 298, 112]])}
      {/* Anal fin and pelvic fin */}
      <path d="M278,292 C292,320 308,350 348,368 C352,330 352,296 340,262 Z" fill="#e8b36e" stroke="#7a4f1a" strokeWidth={2.4} />
      {rays([[295, 296, 322, 352], [312, 286, 336, 356], [328, 276, 345, 340]])}
      <path d="M170,296 C168,330 180,362 208,382 C222,358 232,330 230,300 Z" fill="#e8b36e" stroke="#7a4f1a" strokeWidth={2.4} />
      {rays([[185, 306, 192, 360], [200, 306, 204, 372], [216, 306, 214, 360]])}
      <path d={body} fill="#8fbcb0" />
      <g clipPath="url(#gc-fish-body)">
        <path d="M10,240 C90,268 250,272 420,220 V330 H10 Z" fill="#dcebdc" />
        {/* Scales, only behind the gill cover */}
        {seq(9).map((r) => seq(18).map((c) => {
          const x = 158 + c * 15 + (r % 2) * 7.5;
          const y = 118 + r * 22;
          return <path key={`${r}-${c}`} d={`M${x},${y - 11} A12,12 0 0 1 ${x},${y + 11}`} fill="none" stroke="#3f7468" strokeWidth={1} />;
        }))}
        {/* Gill cover */}
        <path d="M0,100 H120 C160,150 172,236 132,320 H0 Z" fill="#a8d0c4" stroke="#2f5f54" strokeWidth={2.4} />
      </g>
      <path d={body} fill="none" stroke="#2f5f54" strokeWidth={3} />
      {/* Lateral line */}
      <path d="M150,192 C210,176 310,192 408,212" fill="none" stroke="#fbf7ea" strokeWidth={4.4} />
      <path d="M150,192 C210,176 310,192 408,212" fill="none" stroke="#2f5f54" strokeWidth={1.8} strokeDasharray="5 4" />
      {/* Pectoral fin, on the flank just behind the gill cover */}
      <path d="M160,232 C182,220 212,228 232,252 C208,266 178,264 158,250 Z" fill="#f0c282" stroke="#7a4f1a" strokeWidth={2.2} />
      {rays([[168, 238, 214, 247], [168, 245, 208, 258]])}
      {/* Eye, nostril, mouth */}
      <circle cx={84} cy={192} r={20} fill="#fbf7ea" stroke="#2f5f54" strokeWidth={2.4} />
      <circle cx={80} cy={192} r={11} fill="#262626" />
      <circle cx={52} cy={200} r={4.5} fill="#262626" stroke="#fbf7ea" strokeWidth={1.4} />
      <path d="M18,219 L52,227 Q38,235 27,230 Z" fill="#6a2f2a" stroke="#2f5f54" strokeWidth={1.6} />
    </g>
  );
}

/* ---------- Insect, from above ---------- */
function InsectHalf() {
  const leg = (d: string) => <Tube d={d} w={6} fill="#a8703f" line="#4a2c14" />;
  return (
    <g>
      {leg("M270,104 L320,70 L352,30 L378,16")}
      {leg("M276,136 L350,178 L412,262 L450,310")}
      {leg("M272,160 L314,250 L340,340 L366,412")}
      {/* Forewing joins the middle thorax segment, hindwing the last */}
      <path d="M276,118 C340,74 420,62 472,78 C462,122 380,150 276,134 Z" fill="#c7dff0" fillOpacity={0.8} stroke="#3f5f7a" strokeWidth={2.2} />
      <path d="M276,126 C340,110 420,90 468,86 M340,136 C380,122 420,112 452,110" fill="none" stroke="#3f5f7a" strokeWidth={1.2} />
      <path d="M276,142 C350,134 438,152 468,196 C440,246 345,240 274,158 Z" fill="#dcebf6" fillOpacity={0.8} stroke="#3f5f7a" strokeWidth={2.2} />
      <path d="M278,150 C350,158 420,172 462,198 M300,172 C350,190 400,206 440,222" fill="none" stroke="#3f5f7a" strokeWidth={1.2} />
      {/* Antenna */}
      <Tube d="M256,44 C272,28 300,20 340,14" w={3} fill="#a8703f" line="#4a2c14" />
    </g>
  );
}

function Insect() {
  return (
    <g>
      <InsectHalf />
      <g transform="translate(490 0) scale(-1 1)"><InsectHalf /></g>
      {/* Abdomen, in rings */}
      <path d="M212,170 C198,240 214,350 245,408 C276,350 292,240 278,170 Z" fill="#d6a668" stroke="#4a2c14" strokeWidth={2.6} />
      {seq(8).map((i) => { const y = 192 + i * 25; const w = i < 4 ? 35 : 35 - (i - 3) * 6.2; return <path key={i} d={`M${245 - w},${y - 4} Q245,${y + 8} ${245 + w},${y - 4}`} fill="none" stroke="#4a2c14" strokeWidth={1.6} />; })}
      {/* Thorax, three segments */}
      <path d="M216,90 C205,110 203,150 214,172 C230,178 260,178 276,172 C287,150 285,110 274,90 C260,84 230,84 216,90 Z" fill="#b98a4f" stroke="#4a2c14" strokeWidth={2.6} />
      <path d="M208,114 Q245,126 282,114 M207,146 Q245,160 283,146" fill="none" stroke="#4a2c14" strokeWidth={1.6} />
      {/* Head and compound eyes */}
      <ellipse cx={245} cy={62} rx={36} ry={28} fill="#c99a5a" stroke="#4a2c14" strokeWidth={2.6} />
      <ellipse cx={213} cy={62} rx={13} ry={18} fill="#6a3f30" stroke="#2a160f" strokeWidth={1.8} />
      <ellipse cx={277} cy={62} rx={13} ry={18} fill="#6a3f30" stroke="#2a160f" strokeWidth={1.8} />
    </g>
  );
}

/* ---------- Frog ---------- */
function Frog() {
  return (
    <g>
      {/* Far limbs, seen behind the body */}
      <path d="M116,290 C108,325 100,350 88,382 L116,386 C128,360 140,335 150,305 Z" fill="#6f9a4f" stroke="#2f5020" strokeWidth={2.2} />
      {[[58, 406], [78, 412], [102, 414], [124, 410]].map(([x, y], i) => <Tube key={i} d={`M102,384 L${x},${y}`} w={6} fill="#6f9a4f" line="#2f5020" />)}
      {/* Body and head */}
      <path d="M22,222 C28,190 62,160 104,146 C120,110 182,108 196,146 C260,120 372,150 428,240 C452,290 430,342 368,356 L176,356 C130,350 108,320 98,282 C66,276 26,260 22,222 Z" fill="#8fbf5f" stroke="#2f5020" strokeWidth={3} />
      {/* Pale underside */}
      <path d="M26,240 C50,262 80,276 100,284 C110,320 132,350 176,355 L235,355 C210,320 180,290 165,262 C120,262 70,258 26,240 Z" fill="#e8ecc0" />
      {/* Spots on the back */}
      {[[270, 150, 15, 9], [326, 178, 18, 11], [378, 222, 13, 9], [292, 214, 10, 7]].map(([x, y, a, b], i) => <ellipse key={i} cx={x} cy={y} rx={a} ry={b} fill="#5f8f3f" stroke="#2f5020" strokeWidth={1.2} />)}
      <path d="M24,226 C60,250 120,256 176,240" fill="none" stroke="#2a3f18" strokeWidth={3.6} strokeLinecap="round" />
      {/* Eye: big, with a level pupil. Eardrum behind it. Nostril near the snout */}
      <circle cx={148} cy={146} r={32} fill="#e4b84a" stroke="#2f5020" strokeWidth={3} />
      <ellipse cx={146} cy={146} rx={21} ry={12} fill="#1f1f1f" />
      <circle cx={208} cy={198} r={23} fill="#b78f5a" stroke="#5a4020" strokeWidth={2.6} />
      <circle cx={62} cy={186} r={5} fill="#1f1f1f" stroke="#2f5020" />
      {/* Near front leg, four fingers */}
      <path d="M170,270 C205,270 222,300 212,330 L192,388 L160,384 L172,330 C166,312 160,290 170,270 Z" fill="#7fb04f" stroke="#2f5020" strokeWidth={2.4} />
      {[[-70, 412, 120], [-34, 416, 145], [6, 418, 172], [40, 412, 205]].map(([, y, x], i) => <Tube key={i} d={`M178,386 L${x},${y}`} w={8} fill="#7fb04f" line="#2f5020" />)}
      {/* Back leg folded: thigh, shin, then a long webbed foot */}
      <path d="M402,258 C440,285 440,345 380,362 C340,372 290,352 262,330 C248,312 262,284 290,284 C335,284 378,250 402,258 Z" fill="#7fb04f" stroke="#2f5020" strokeWidth={2.6} />
      <path d="M270,326 C310,340 380,352 440,388 C450,400 438,410 420,404 C370,390 300,376 256,352 C248,340 256,328 270,326 Z" fill="#8fbf5f" stroke="#2f5020" strokeWidth={2.6} />
      <path d="M430,402 L330,372 L232,362 L226,377 L222,391 L226,404 L238,417 L340,416 L430,410 Z" fill="#dcebb4" stroke="#2f5020" strokeWidth={2} strokeLinejoin="round" />
      {[[232, 362], [226, 377], [222, 391], [226, 404], [238, 417]].map(([x, y], i) => <Tube key={i} d={`M430,405 L${x},${y}`} w={3.6} fill="#6f9a4f" line="#2f5020" />)}
    </g>
  );
}

/* ---------- Bird ---------- */
function Bird() {
  const body = "M70,112 C70,62 112,28 158,30 C204,32 232,72 246,108 C296,132 350,190 392,250 C356,308 292,350 212,350 C132,350 84,288 84,222 C84,184 92,166 100,152 C84,142 70,130 70,112 Z";
  return (
    <g>
      <defs><clipPath id="gc-bird-body"><path d={body} /></clipPath></defs>
      {/* Tail feathers */}
      {[[346, 300, 438, 402, 462, 384], [354, 280, 462, 372, 476, 346], [362, 258, 474, 330, 478, 304]].map(([a, b, c, d, e, f], i) => (
        <path key={i} d={`M${a - 8},${b + 6} L${c},${d} Q${(c + e) / 2 + 6},${(d + f) / 2 + 8} ${e},${f} L${a + 18},${b - 24} Z`} fill={["#7a5a40", "#8a6a4a", "#9a7a58"][i]} stroke="#3a2614" strokeWidth={2} strokeLinejoin="round" />
      ))}
      {/* Legs and feet, three toes forward and one back */}
      {[[272, "#b08a5a"], [196, "#c79a68"]].map(([x, c]) => {
        const lx = x as number;
        return (
          <g key={lx}>
            <Tube d={`M${lx},340 L${lx - 4},398`} w={7} fill={c as string} line="#4a3018" />
            {[[-46, 408], [-34, 416], [-14, 416], [26, 412]].map(([dx, y], i) => (
              <g key={i}>
                <Tube d={`M${lx - 4},398 L${lx - 4 + dx},${y}`} w={5} fill={c as string} line="#4a3018" />
                <path d={`M${lx - 4 + dx},${y - 3} l${dx < 0 ? -12 : 12},4 l${dx < 0 ? 12 : -12},2 Z`} fill="#3a2614" stroke="#3a2614" />
              </g>
            ))}
          </g>
        );
      })}
      {/* Beak: upper and lower halves */}
      <path d="M74,92 L14,110 L76,112 Z" fill="#e8b04a" stroke="#6a4a12" strokeWidth={2.2} strokeLinejoin="round" />
      <path d="M76,112 L20,112 L80,132 Z" fill="#d89a3a" stroke="#6a4a12" strokeWidth={2.2} strokeLinejoin="round" />
      <path d={body} fill="#a98a68" />
      <g clipPath="url(#gc-bird-body)">
        {/* Colour patches: pale belly, warm breast, pale throat, dark crown */}
        <ellipse cx={205} cy={320} rx={120} ry={70} fill="#f3ead2" />
        <path d="M60,160 C100,130 165,150 180,210 C188,250 150,280 80,270 Z" fill="#e39a6a" />
        <path d="M60,118 C90,128 130,132 148,150 C130,172 90,172 60,160 Z" fill="#f6efdc" />
        <path d="M60,74 C90,10 200,0 250,100 C200,62 130,50 60,74 Z" fill="#5f4530" />
      </g>
      <path d={body} fill="none" stroke="#3a2614" strokeWidth={3} />
      {/* Wing: rows of small coverts, then long flight feathers */}
      <path d="M176,160 C232,128 312,190 402,312 C340,318 232,306 186,252 C164,222 158,184 176,160 Z" fill="#8a6a4a" stroke="#3a2614" strokeWidth={2.4} />
      {[[196, 250, 396, 310], [210, 232, 384, 288], [228, 218, 366, 262]].map(([a, b, c, d], i) => <path key={i} d={`M${a},${b} Q${(a + c) / 2},${(b + d) / 2 + 26} ${c},${d}`} fill="none" stroke="#2f1f10" strokeWidth={1.8} />)}
      {seq(3).map((r) => seq(6 - r).map((c) => <path key={`${r}-${c}`} d={`M${186 + c * 22 + r * 14},${176 + r * 22 + c * 5} q10,16 20,4`} fill="none" stroke="#f0e2c8" strokeWidth={1.6} />))}
      {/* Eye and nostril */}
      <circle cx={118} cy={92} r={13} fill="#1f1610" stroke="#f6efdc" strokeWidth={2.4} />
      <ellipse cx={62} cy={100} rx={5} ry={3} fill="#3a2614" />
    </g>
  );
}

/* ---------- Spider, from above ---------- */
function SpiderHalf() {
  const legs = ["M282,92 L338,38 L402,42 L468,14", "M294,112 L362,82 L424,112 L476,92", "M294,142 L366,148 L424,198 L474,216", "M280,168 L352,226 L396,320 L442,412"];
  return (
    <g>
      {legs.map((d, i) => (
        <g key={i}>
          <Tube d={d} w={7.5} fill="#8a6246" line="#2f1c10" />
          {d.split(" L").slice(1, -1).map((p, k) => { const [x, y] = p.split(",").map(Number); return <circle key={k} cx={x} cy={y} r={5.4} fill="#6f4a30" stroke="#2f1c10" strokeWidth={1.2} />; })}
        </g>
      ))}
      {/* Pedipalp: a short leg-like feeler beside the jaws */}
      <Tube d="M262,74 L286,48 L292,18" w={6} fill="#a07a5a" line="#2f1c10" />
      {/* Chelicera with its fang */}
      <path d="M251,36 C248,30 256,22 263,16 C262,26 262,34 258,40 Z" fill="#d9c2a0" stroke="#2f1c10" strokeWidth={1.4} />
      <ellipse cx={258} cy={56} rx={12} ry={21} fill="#b08a68" stroke="#2f1c10" strokeWidth={2} />
    </g>
  );
}

function Spider() {
  return (
    <g>
      <SpiderHalf />
      <g transform="translate(490 0) scale(-1 1)"><SpiderHalf /></g>
      {/* Spinnerets at the rear of the abdomen */}
      {[-13, 0, 13].map((dx) => <ellipse key={dx} cx={245 + dx} cy={396} rx={6} ry={14} fill="#c79a78" stroke="#2f1c10" strokeWidth={1.6} />)}
      {/* Abdomen: soft, no legs on it; pedicel: the thin waist */}
      <ellipse cx={245} cy={292} rx={80} ry={98} fill="#a87850" stroke="#2f1c10" strokeWidth={2.8} />
      <rect x={236} y={180} width={18} height={24} rx={6} fill="#6f4a30" stroke="#2f1c10" strokeWidth={2} />
      {/* Cephalothorax: head and chest in one piece, carries all the legs */}
      <ellipse cx={245} cy={126} rx={54} ry={62} fill="#8f6848" stroke="#2f1c10" strokeWidth={2.8} />
      {/* Eight eyes in two rows */}
      {[[219, 94], [235, 86], [255, 86], [271, 94], [226, 108], [238, 102], [252, 102], [264, 108]].map(([x, y], i) => <circle key={i} cx={x} cy={y} r={i < 4 ? 6.4 : 4.6} fill="#1a120c" stroke="#f0e2c8" strokeWidth={1.2} />)}
    </g>
  );
}

/* ---------- Earthworm, seen from the side ---------- */
const WORM_N = 120;
const WORM = (() => {
  // Straight runs joined by wide half circles, so the rings do not pinch at the bends.
  const raw: Pt[] = [
    ...seq(40).map((i): Pt => [45, 345 - (i / 40) * 210]),
    ...seq(120).map((i): Pt => polar(145, 135, 100, 180 + (i / 120) * 180)),
    ...seq(40).map((i): Pt => [245, 135 + (i / 40) * 160]),
    ...seq(120).map((i): Pt => polar(345, 295, 100, 180 - (i / 120) * 180)),
    ...seq(41).map((i): Pt => [445, 295 - (i / 40) * 205]),
  ];
  const lens = [0];
  raw.slice(1).forEach((p, i) => lens.push(lens[i] + Math.hypot(p[0] - raw[i][0], p[1] - raw[i][1])));
  const total = lens[lens.length - 1];
  return seq(WORM_N + 1).map((k) => {
    const at = (k / WORM_N) * total;
    let j = lens.findIndex((l) => l >= at);
    if (j < 1) j = 1;
    const a = raw[j - 1];
    const b = raw[j];
    const len = Math.hypot(b[0] - a[0], b[1] - a[1]);
    const tx = (b[0] - a[0]) / len;
    const ty = (b[1] - a[1]) / len;
    const s = k / WORM_N;
    const hw = 11 + 12 * Math.min(1, s * 7) - 5 * Math.max(0, (s - 0.8) * 5) * 0.9;
    const clit = k >= 31 && k <= 37 ? 3 : 0;
    return { x: b[0], y: b[1], tx, ty, hw: hw + clit };
  });
})();
const wormSide = (k: number, off: number): Pt => [WORM[k].x - WORM[k].ty * off, WORM[k].y + WORM[k].tx * off];

function Earthworm() {
  const head = WORM[0];
  const tail = WORM[WORM_N];
  const ang = (Math.atan2(head.ty, head.tx) * 180) / Math.PI;
  const tailAng = (Math.atan2(tail.ty, tail.tx) * 180) / Math.PI;
  return (
    <g>
      {/* Setae: tiny bristles on the underside of each segment */}
      {seq(WORM_N - 4).map((i) => {
        const k = i + 3;
        const a = wormSide(k, WORM[k].hw - 1);
        const b = wormSide(k, WORM[k].hw + 7);
        const c = wormSide(k + 1, WORM[k + 1].hw - 1);
        const m: Pt = [(a[0] + c[0]) / 2, (a[1] + c[1]) / 2];
        return <path key={k} d={`M${rnd(a[0])},${rnd(a[1])} L${rnd(b[0])},${rnd(b[1])} L${rnd(m[0])},${rnd(m[1])} Z`} fill="#e6c9b0" stroke="#5a2f2a" strokeWidth={0.9} />;
      })}
      <ellipse cx={tail.x + tail.tx * 3} cy={tail.y + tail.ty * 3} rx={7} ry={tail.hw - 1} transform={`rotate(${tailAng} ${tail.x + tail.tx * 3} ${tail.y + tail.ty * 3})`} fill="#c9847a" stroke="#5a2f2a" strokeWidth={1.8} />
      {/* Prostomium: the lobe over the mouth */}
      <ellipse cx={head.x - head.tx * 9} cy={head.y - head.ty * 9} rx={15} ry={10} transform={`rotate(${ang} ${head.x - head.tx * 9} ${head.y - head.ty * 9})`} fill="#e3a79a" stroke="#5a2f2a" strokeWidth={1.8} />
      {/* The ringed body; the saddle covers segments 32 to 37 */}
      {seq(WORM_N).map((k) => {
        const a = wormSide(k, -WORM[k].hw);
        const b = wormSide(k, WORM[k].hw);
        const c = wormSide(k + 1, WORM[k + 1].hw);
        const d = wormSide(k + 1, -WORM[k + 1].hw);
        const clit = k >= 31 && k <= 36;
        return <path key={k} d={`M${rnd(a[0])},${rnd(a[1])} L${rnd(b[0])},${rnd(b[1])} L${rnd(c[0])},${rnd(c[1])} L${rnd(d[0])},${rnd(d[1])} Z`} fill={clit ? "#f0cf9e" : k % 2 ? "#cf8f84" : "#d99d90"} stroke={clit ? "#a0733a" : "#5a2f2a"} strokeWidth={clit ? 0.8 : 1} />;
      })}
      {/* Mouth under the lobe; anus at the far end */}
      <ellipse cx={wormSide(0, 12)[0] - head.tx * 3} cy={wormSide(0, 12)[1] - head.ty * 3} rx={5.5} ry={3.6} fill="#4a1f1a" stroke="#2a100c" />
      <ellipse cx={tail.x + tail.tx * 8} cy={tail.y + tail.ty * 8} rx={2.6} ry={6} transform={`rotate(${tailAng} ${tail.x + tail.tx * 8} ${tail.y + tail.ty * 8})`} fill="#4a1f1a" stroke="#2a100c" />
    </g>
  );
}

/* ---------- Mitosis, the stages in order ---------- */
// Six cells, numbered as the key lists them: the same cell going through
// interphase, prophase, metaphase, anaphase, telophase and cytokinesis.
const MIT_X = [82, 245, 408];
const MIT_Y = [112, 318];
const CELL_FILL = "#f6e6cc";
const CELL_LINE = "#8a6a3c";
const CHROM = "#b98fd2";
const CHROM_LINE = "#5e3c80";
const SPINDLE = "#7a9cc6";

// Two sister chromatids held at the centromere: a ")(" shape.
function Pair({ x, y, a = 0 }: { x: number; y: number; a?: number }) {
  const d = "M-5,-10 C-1,-3 -1,3 -5,10 M5,-10 C1,-3 1,3 5,10";
  return (
    <g transform={`translate(${x} ${y}) rotate(${a})`}>
      <path d={d} fill="none" stroke={CHROM_LINE} strokeWidth={7.4} strokeLinecap="round" />
      <path d={d} fill="none" stroke={CHROM} strokeWidth={4.6} strokeLinecap="round" />
      <circle r={2.6} fill="#5f7fb5" />
    </g>
  );
}

// One chromatid on its way to a pole: a "V" pointing at it.
function Chromatid({ x, y, toLeft }: { x: number; y: number; toLeft: boolean }) {
  const d = toLeft ? "M8,-9 C0,-3 0,3 8,9" : "M-8,-9 C0,-3 0,3 -8,9";
  return (
    <g transform={`translate(${x} ${y})`}>
      <path d={d} fill="none" stroke={CHROM_LINE} strokeWidth={6.4} strokeLinecap="round" />
      <path d={d} fill="none" stroke={CHROM} strokeWidth={3.8} strokeLinecap="round" />
    </g>
  );
}

function Centrosome({ x, y }: { x: number; y: number }) {
  return (
    <g>
      {seq(8).map((i) => {
        const [ex, ey] = polar(x, y, 11, i * 45);
        return <path key={i} d={`M${x},${y} L${rnd(ex)},${rnd(ey)}`} stroke={SPINDLE} strokeWidth={1.4} />;
      })}
      <circle cx={x} cy={y} r={4} fill="#e8a24a" stroke="#8a5a14" strokeWidth={1.2} />
    </g>
  );
}

function Chromatin({ x, y, r }: { x: number; y: number; r: number }) {
  const lines = [
    `M${x - r * 0.6},${y - r * 0.2} c${r * 0.2},${-r * 0.4} ${r * 0.4},${r * 0.3} ${r * 0.6},${-r * 0.1} s${r * 0.3},${r * 0.4} ${r * 0.5},${r * 0.1}`,
    `M${x - r * 0.5},${y + r * 0.3} c${r * 0.2},${-r * 0.3} ${r * 0.5},${r * 0.2} ${r * 0.7},${-r * 0.1} s${r * 0.2},${r * 0.3} ${r * 0.4},${-r * 0.1}`,
    `M${x - r * 0.2},${y - r * 0.55} c${r * 0.2},${r * 0.2} ${r * 0.3},${-r * 0.1} ${r * 0.5},${r * 0.1}`,
  ];
  return <g>{lines.map((d, i) => <path key={i} d={d} fill="none" stroke={CHROM_LINE} strokeWidth={1.6} strokeLinecap="round" />)}</g>;
}

function Mitosis() {
  const cell = (x: number, y: number, rx = 66, ry = 62) => <ellipse cx={x} cy={y} rx={rx} ry={ry} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />;
  const spindle = (x: number, y: number, half: number, ends: number[]) =>
    ends.map((ey, i) => (
      <g key={i}>
        <path d={`M${x - half},${y} Q${x - half / 2},${(y + ey) / 2} ${x},${ey}`} fill="none" stroke={SPINDLE} strokeWidth={1.3} />
        <path d={`M${x + half},${y} Q${x + half / 2},${(y + ey) / 2} ${x},${ey}`} fill="none" stroke={SPINDLE} strokeWidth={1.3} />
      </g>
    ));
  const badge = (n: number, x: number, y: number) => (
    <g key={n}>
      <circle cx={x} cy={y} r={11} fill="#3d5a80" />
      <text x={x} y={y + 4.5} textAnchor="middle" fontSize={13} fontWeight={700} fill="#ffffff">{n}</text>
    </g>
  );
  const arrow = (x1: number, y1: number, x2: number, y2: number, key: string) => (
    <path key={key} d={`M${x1},${y1} L${x2},${y2} M${x2 - 7},${y2 - 5} L${x2},${y2} L${x2 - 7},${y2 + 5}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" />
  );
  const [a, b, c] = MIT_X;
  const [top, bottom] = MIT_Y;
  const rows = [-18, -6, 6, 18];
  return (
    <g>
      {/* 1. Interphase: a whole nucleus, the DNA loose (chromatin), copied */}
      {cell(a, top)}
      <circle cx={a} cy={top} r={30} fill="#ecd0a8" stroke={CELL_LINE} strokeWidth={1.8} />
      <Chromatin x={a} y={top} r={26} />
      <circle cx={a + 10} cy={top - 10} r={6} fill="#c9a06a" />
      <Centrosome x={a + 40} y={top - 34} />

      {/* 2. Prophase: chromosomes condense, the nucleus breaks up, centrosomes part */}
      {cell(b, top)}
      <circle cx={b} cy={top} r={32} fill="none" stroke={CELL_LINE} strokeWidth={1.6} strokeDasharray="7 6" />
      <Pair x={b - 12} y={top - 10} a={20} />
      <Pair x={b + 12} y={top - 8} a={-25} />
      <Pair x={b - 8} y={top + 14} a={-10} />
      <Pair x={b + 14} y={top + 16} a={35} />
      <Centrosome x={b - 50} y={top - 22} />
      <Centrosome x={b + 50} y={top + 22} />

      {/* 3. Metaphase: chromosomes line up in the middle, held by the spindle */}
      {cell(c, top)}
      {spindle(c, top, 54, rows.map((r) => top + r))}
      <path d={`M${c},${top - 40} V${top + 40}`} stroke={CELL_LINE} strokeOpacity={0.35} strokeDasharray="3 4" />
      {rows.map((r, i) => <Pair key={i} x={c} y={top + r} />)}
      <Centrosome x={c - 54} y={top} />
      <Centrosome x={c + 54} y={top} />

      {/* 4. Anaphase: sister chromatids pulled to opposite poles */}
      {cell(a, bottom, 74, 56)}
      {spindle(a, bottom, 62, rows.map((r) => bottom + r * 0.8))}
      {rows.map((r, i) => <Chromatid key={`l${i}`} x={a - 26} y={bottom + r * 0.8} toLeft />)}
      {rows.map((r, i) => <Chromatid key={`r${i}`} x={a + 26} y={bottom + r * 0.8} toLeft={false} />)}
      <Centrosome x={a - 62} y={bottom} />
      <Centrosome x={a + 62} y={bottom} />

      {/* 5. Telophase: two nuclei form, the cell pinches in the middle */}
      <path d={`M${b},${bottom - 42} C${b - 30},${bottom - 64} ${b - 80},${bottom - 50} ${b - 80},${bottom} C${b - 80},${bottom + 50} ${b - 30},${bottom + 64} ${b},${bottom + 42} C${b + 30},${bottom + 64} ${b + 80},${bottom + 50} ${b + 80},${bottom} C${b + 80},${bottom - 50} ${b + 30},${bottom - 64} ${b},${bottom - 42} Z`} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />
      {[-1, 1].map((s) => (
        <g key={s}>
          <circle cx={b + s * 42} cy={bottom} r={20} fill="#ecd0a8" stroke={CELL_LINE} strokeWidth={1.6} strokeDasharray="6 4" />
          <Chromatin x={b + s * 42} y={bottom} r={17} />
        </g>
      ))}

      {/* 6. Cytokinesis: two daughter cells, each like the first */}
      {[-1, 1].map((s) => (
        <g key={s}>
          <ellipse cx={c + s * 40} cy={bottom} rx={36} ry={42} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />
          <circle cx={c + s * 40} cy={bottom} r={17} fill="#ecd0a8" stroke={CELL_LINE} strokeWidth={1.6} />
          <Chromatin x={c + s * 40} y={bottom} r={15} />
        </g>
      ))}

      {arrow(a + 72, top, b - 74, top, "a1")}
      {arrow(b + 72, top, c - 74, top, "a2")}
      <path d={`M${c},${top + 70} C${c},${top + 120} ${a},${top + 100} ${a},${bottom - 62}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeDasharray="5 5" />
      <path d={`M${a - 6},${bottom - 70} L${a},${bottom - 61} L${a + 6},${bottom - 70}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeLinecap="round" />
      {arrow(a + 80, bottom, b - 86, bottom, "a3")}
      {arrow(b + 86, bottom, c - 82, bottom, "a4")}

      {[[a - 60, top - 56], [b - 60, top - 56], [c - 60, top - 56], [a - 66, bottom - 56], [b - 66, bottom - 56], [c - 66, bottom - 56]].map(([x, y], i) => badge(i + 1, x, y))}
    </g>
  );
}

/* ---------- Meiosis, the stages in order ---------- */
// The same six-panel layout as mitosis. Chromosomes from the mother (purple) and
// the father (teal) pair up and swap pieces, so every one of the four cells ends
// different.
const MAT = { fill: "#b98fd2", line: "#5e3c80" };
const PAT = { fill: "#7fc4bf", line: "#2f6f6a" };

function PairC({ x, y, a = 0, c, swap }: { x: number; y: number; a?: number; c: { fill: string; line: string }; swap?: { fill: string; line: string } }) {
  const left = "M-5,-10 C-1,-3 -1,3 -5,10";
  const right = "M5,-10 C1,-3 1,3 5,10";
  const tip = "M5,4 C3,6 4,8 5,10";
  return (
    <g transform={`translate(${x} ${y}) rotate(${a})`}>
      {[left, right].map((d, i) => (
        <g key={i}>
          <path d={d} fill="none" stroke={c.line} strokeWidth={7.4} strokeLinecap="round" />
          <path d={d} fill="none" stroke={c.fill} strokeWidth={4.6} strokeLinecap="round" />
        </g>
      ))}
      {swap && <path d={tip} fill="none" stroke={swap.fill} strokeWidth={4.6} strokeLinecap="round" />}
      <circle r={2.6} fill="#5f7fb5" />
    </g>
  );
}

function OneC({ x, y, c, toLeft }: { x: number; y: number; c: { fill: string; line: string }; toLeft?: boolean }) {
  const d = toLeft === undefined ? "M0,-9 C2,-3 2,3 0,9" : toLeft ? "M8,-9 C0,-3 0,3 8,9" : "M-8,-9 C0,-3 0,3 -8,9";
  return (
    <g transform={`translate(${x} ${y})`}>
      <path d={d} fill="none" stroke={c.line} strokeWidth={6.4} strokeLinecap="round" />
      <path d={d} fill="none" stroke={c.fill} strokeWidth={3.8} strokeLinecap="round" />
    </g>
  );
}

function Meiosis() {
  const cell = (x: number, y: number, rx = 66, ry = 62) => <ellipse cx={x} cy={y} rx={rx} ry={ry} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />;
  const badge = (n: number, x: number, y: number) => (
    <g key={n}>
      <circle cx={x} cy={y} r={11} fill="#3d5a80" />
      <text x={x} y={y + 4.5} textAnchor="middle" fontSize={13} fontWeight={700} fill="#ffffff">{n}</text>
    </g>
  );
  const arrow = (x1: number, y1: number, x2: number, y2: number, key: string) => (
    <path key={key} d={`M${x1},${y1} L${x2},${y2} M${x2 - 7},${y2 - 5} L${x2},${y2} L${x2 - 7},${y2 + 5}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeLinecap="round" strokeLinejoin="round" />
  );
  const spindle = (x: number, y: number, half: number, ends: number[]) =>
    ends.map((ey, i) => (
      <g key={i}>
        <path d={`M${x - half},${y} Q${x - half / 2},${(y + ey) / 2} ${x},${ey}`} fill="none" stroke={SPINDLE} strokeWidth={1.3} />
        <path d={`M${x + half},${y} Q${x + half / 2},${(y + ey) / 2} ${x},${ey}`} fill="none" stroke={SPINDLE} strokeWidth={1.3} />
      </g>
    ));
  const [a, b, c] = MIT_X;
  const [top, bottom] = MIT_Y;
  return (
    <g>
      {/* 1. Prophase I: matching chromosomes pair up and swap pieces (crossing over) */}
      {cell(a, top)}
      <circle cx={a} cy={top} r={34} fill="none" stroke={CELL_LINE} strokeWidth={1.6} strokeDasharray="7 6" />
      <PairC x={a - 8} y={top - 10} a={10} c={MAT} swap={PAT} />
      <PairC x={a + 6} y={top - 8} a={10} c={PAT} swap={MAT} />
      <PairC x={a - 6} y={top + 16} a={-20} c={MAT} />
      <PairC x={a + 8} y={top + 18} a={-20} c={PAT} />

      {/* 2. Metaphase I: the pairs line up in the middle */}
      {cell(b, top)}
      {spindle(b, top, 54, [top - 12, top + 12])}
      <PairC x={b - 7} y={top - 12} c={MAT} swap={PAT} />
      <PairC x={b + 7} y={top - 12} c={PAT} swap={MAT} />
      <PairC x={b - 7} y={top + 12} c={PAT} />
      <PairC x={b + 7} y={top + 12} c={MAT} />
      <Centrosome x={b - 54} y={top} />
      <Centrosome x={b + 54} y={top} />

      {/* 3. Anaphase I: each pair is pulled apart, whole chromosomes to each side */}
      {cell(c, top, 74, 56)}
      {spindle(c, top, 62, [top - 12, top + 12])}
      <PairC x={c - 28} y={top - 12} c={MAT} swap={PAT} />
      <PairC x={c - 28} y={top + 12} c={PAT} />
      <PairC x={c + 28} y={top - 12} c={PAT} swap={MAT} />
      <PairC x={c + 28} y={top + 12} c={MAT} />
      <Centrosome x={c - 62} y={top} />
      <Centrosome x={c + 62} y={top} />

      {/* 4. Telophase I: two cells, each with half the chromosomes */}
      {[-1, 1].map((sgn) => (
        <g key={sgn}>
          <ellipse cx={a + sgn * 38} cy={bottom} rx={34} ry={44} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />
          <PairC x={a + sgn * 38} y={bottom - 11} c={sgn < 0 ? MAT : PAT} swap={sgn < 0 ? PAT : MAT} />
          <PairC x={a + sgn * 38} y={bottom + 13} c={sgn < 0 ? PAT : MAT} />
        </g>
      ))}

      {/* 5. Meiosis II: in each cell the sister chromatids are pulled apart */}
      {[-1, 1].map((sgn) => {
        const x = b + sgn * 40;
        return (
          <g key={sgn}>
            <ellipse cx={x} cy={bottom} rx={36} ry={44} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.4} />
            <OneC x={x - 12} y={bottom - 11} c={sgn < 0 ? MAT : PAT} toLeft />
            <OneC x={x + 12} y={bottom - 11} c={sgn < 0 ? PAT : MAT} toLeft={false} />
            <OneC x={x - 12} y={bottom + 13} c={sgn < 0 ? PAT : MAT} toLeft />
            <OneC x={x + 12} y={bottom + 13} c={sgn < 0 ? PAT : MAT} toLeft={false} />
          </g>
        );
      })}

      {/* 6. Four cells, each with half the chromosomes, all different */}
      {[[-1, -1], [1, -1], [-1, 1], [1, 1]].map(([sx, sy], i) => {
        const x = c + sx * 30;
        const y = bottom + sy * 30;
        const first = [MAT, PAT, PAT, MAT][i];
        const second = [PAT, MAT, PAT, MAT][i];
        return (
          <g key={i}>
            <circle cx={x} cy={y} r={26} fill={CELL_FILL} stroke={CELL_LINE} strokeWidth={2.2} />
            <OneC x={x - 6} y={y} c={first} />
            <OneC x={x + 6} y={y} c={second} />
          </g>
        );
      })}

      {arrow(a + 72, top, b - 74, top, "a1")}
      {arrow(b + 72, top, c - 82, top, "a2")}
      <path d={`M${c},${top + 64} C${c},${top + 120} ${a},${top + 100} ${a},${bottom - 50}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeDasharray="5 5" />
      <path d={`M${a - 6},${bottom - 58} L${a},${bottom - 49} L${a + 6},${bottom - 58}`} fill="none" stroke={CELL_LINE} strokeOpacity={0.7} strokeWidth={2} strokeLinecap="round" />
      {arrow(a + 78, bottom, b - 82, bottom, "a3")}
      {arrow(b + 82, bottom, c - 62, bottom, "a4")}

      {[[a - 60, top - 56], [b - 60, top - 56], [c - 66, top - 56], [a - 70, bottom - 52], [b - 72, bottom - 52], [c - 62, bottom - 62]].map(([x, y], i) => badge(i + 1, x, y))}
    </g>
  );
}

const wh = WORM[0];
const wt = WORM[WORM_N];

export const DRAWINGS: Record<string, { draw: () => JSX.Element; anchors: Record<string, [number, number]>; key?: string[] }> = {
  meiosis: {
    draw: Meiosis,
    anchors: { "prophase-1": [MIT_X[0], MIT_Y[0]], "metaphase-1": [MIT_X[1], MIT_Y[0]], "anaphase-1": [MIT_X[2], MIT_Y[0]], "telophase-1": [MIT_X[0], MIT_Y[1]], "meiosis-2": [MIT_X[1], MIT_Y[1]], result: [MIT_X[2], MIT_Y[1]] },
    key: ["prophase-1", "metaphase-1", "anaphase-1", "telophase-1", "meiosis-2", "result"],
  },
  mitosis: {
    draw: Mitosis,
    anchors: { interphase: [MIT_X[0], MIT_Y[0]], prophase: [MIT_X[1], MIT_Y[0]], metaphase: [MIT_X[2], MIT_Y[0]], anaphase: [MIT_X[0], MIT_Y[1]], telophase: [MIT_X[1], MIT_Y[1]], cytokinesis: [MIT_X[2], MIT_Y[1]] },
    key: ["interphase", "prophase", "metaphase", "anaphase", "telophase", "cytokinesis"],
  },
  "leaf-section": { draw: LeafSection, anchors: { cuticle: [400, 29], "upper-epidermis": [430, 53], palisade: [420, 150], chloroplast: [375, 106], spongy: [458, 288], "air-space": [107, 325], xylem: [340, 222], phloem: [340, 291], "bundle-sheath": [402, 285], "lower-epidermis": [420, 368], "guard-cell": [134, 366], stoma: [107, 368] } },
  root: { draw: RootTip, anchors: { "root-hair": [320, 35], epidermis: [294, 120], cortex: [270, 90], phloem: [244, 60], xylem: [225, 130], "maturation-zone": [415, 90], "elongation-zone": [415, 235], meristem: [415, 328], "root-cap": [255, 395] } },
  "stem-section": { draw: StemSection, anchors: { epidermis: polar(245, 215, 194, -22), cortex: polar(245, 215, 174, 22), phloem: polar(245, 215, 142, -45), cambium: polar(245, 215, 127, 0), xylem: polar(245, 215, 104, 45), "pith-ray": polar(245, 215, 120, 22.5), pith: [245, 215] } },
  seed: { draw: Seed, anchors: { "seed-coat": [408, 112], cotyledon: [340, 100], plumule: [195, 62], hilum: [298, 180], hypocotyl: [245, 170], radicle: [245, 300], "lateral-root": [320, 270], "root-hair": [272, 331] } },
  chloroplast: { draw: Chloroplast, anchors: { "outer-membrane": [245 + 222.5 * Math.cos(rad(-60)), 215 + 154.5 * Math.sin(rad(-60))], "inner-membrane": [245 + 204.5 * Math.cos(rad(-30)), 215 + 136.5 * Math.sin(rad(-30))], stroma: [100, 300], granum: [315, 265], thylakoid: [385, 164], lamella: [216, 210], "starch-grain": [245, 285], ribosome: [430, 250], dna: [72, 262] } },
  "tree-rings-trunk": { draw: TreeTrunk, anchors: { "outer-bark": trunkP(191, -40), "inner-bark": trunkP(180.5, -12), cambium: trunkP(174.5, 18), sapwood: trunkP(133, -52), heartwood: trunkP(62, 40), "annual-ring": trunkP(149, 40), ray: trunkP(150, 79), pith: [245, 215] } },
  mushroom: { draw: Mushroom, anchors: { cap: [355, 80], gills: [395, 192], ring: [262, 258], stem: [245, 310], volva: [245, 375], spore: [410, 240], mycelium: [400, 392], soil: [445, 408] } },
  virus: { draw: Virus, anchors: { spike: polar(245, 215, 189, -11.5), envelope: polar(245, 215, 158, 40), capsid: [342, 201], capsomere: [293.5, 299], "nucleic-acid": [285, 185] } },
  dna: { draw: Dna, anchors: { thymine: [362, 22], "hydrogen-bonds": [256, 60], sugar: [381, 174], cytosine: [362, 212], guanine: [345, 250], "base-pair": [256, 364], phosphate: [405, 383], adenine: [362, 402] } },
  chromosome: { draw: Chromosome, anchors: { chromatid: [74, 300], centromere: [136, 154], "short-arm": [178, 95], "long-arm": [192, 280], telomere: [196, 27], histone: [285, 352], dna: [425, 120] } },
  "sperm-cell": { draw: SpermCell, anchors: { acrosome: [38, 118], nucleus: [120, 118], head: [168, 160], centriole: [221, 118], midpiece: [341, 118], mitochondria: [267, 118], tail: [352, 225] } },
  "egg-cell": { draw: EggCell, anchors: { "corona-radiata": polar(245, 215, 190, (360 / 112) * -7), "zona-pellucida": polar(245, 215, 137, -30), "cell-membrane": polar(245, 215, 118, 5), cytoplasm: [305, 170], "cortical-granules": polar(245, 215, 104, 40), nucleus: [245, 222], nucleolus: [214, 190] } },
  fish: { draw: Fish, anchors: { mouth: [33, 226], nostril: [52, 200], eye: [80, 192], "gill-cover": [130, 180], "dorsal-fin": [255, 100], "lateral-line": [320, 193], scales: [300, 162], "pectoral-fin": [195, 243], "pelvic-fin": [204, 345], "anal-fin": [330, 320], "tail-fin": [450, 150] } },
  insect: { draw: Insect, anchors: { antenna: [320, 17], "compound-eye": [277, 62], head: [245, 58], thorax: [245, 130], abdomen: [245, 280], forewing: [400, 100], hindwing: [400, 180], foreleg: [336, 50], "middle-leg": [432, 287], "hind-leg": [328, 295] } },
  frog: { draw: Frog, anchors: { eye: [148, 146], nostril: [62, 186], mouth: [100, 248], eardrum: [208, 198], skin: [340, 230], "front-leg": [190, 320], "back-leg": [350, 320], "webbed-foot": [290, 398] } },
  bird: { draw: Bird, anchors: { beak: [40, 110], nostril: [62, 100], crown: [150, 52], eye: [118, 92], throat: [90, 140], breast: [120, 215], belly: [180, 325], back: [270, 135], wing: [300, 240], tail: [440, 350], leg: [270, 370], claw: [152, 417] } },
  spider: { draw: Spider, anchors: { eye: [271, 94], chelicera: [258, 56], fang: [259, 28], pedipalp: [286, 48], cephalothorax: [245, 145], leg: [424, 112], pedicel: [245, 192], abdomen: [245, 292], spinneret: [258, 398] } },
  earthworm: { draw: Earthworm, anchors: { prostomium: [wh.x - wh.tx * 9, wh.y - wh.ty * 9], mouth: [wormSide(0, 12)[0] - wh.tx * 3, wormSide(0, 12)[1] - wh.ty * 3], clitellum: [WORM[34].x, WORM[34].y], segments: [WORM[70].x, WORM[70].y], setae: wormSide(95, WORM[95].hw + 3), anus: [wt.x + wt.tx * 8, wt.y + wt.ty * 8] } },
};
