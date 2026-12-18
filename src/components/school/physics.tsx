// Mechanics and everyday physics figures. Forces in balance are drawn the same length; a slope's
// forces are its weight's components, computed from the angle, never eyeballed.
type Pt = [number, number];
const INK = "#4a4238";
const AXIS = "#8c8878";
const RED = "#cf4a43";
const BLUE = "#3b83c4";
const GREEN = "#3f9a55";
const ORANGE = "#d9622b";
const VIOLET = "#8a5fd0";
const METAL = { fill: "#c9ced6", line: "#5d6675" };
const WOOD = { fill: "#d8ae72", line: "#7a5426" };

const rad = (d: number) => (d * Math.PI) / 180;
const add = (a: Pt, b: Pt, k = 1): Pt => [a[0] + b[0] * k, a[1] + b[1] * k];

function head(tip: Pt, from: Pt, size: number, color: string) {
  const l = Math.hypot(tip[0] - from[0], tip[1] - from[1]) || 1;
  const ux = (tip[0] - from[0]) / l, uy = (tip[1] - from[1]) / l;
  const bx = tip[0] - ux * size, by = tip[1] - uy * size;
  const w = size * 0.55;
  return <polygon points={`${tip[0]},${tip[1]} ${bx - uy * w},${by + ux * w} ${bx + uy * w},${by - ux * w}`} fill={color} />;
}
function Arrow({ a, b, color, w = 6, size = 18, dash }: { a: Pt; b: Pt; color: string; w?: number; size?: number; dash?: string }) {
  const l = Math.hypot(b[0] - a[0], b[1] - a[1]) || 1;
  const e: Pt = [b[0] - ((b[0] - a[0]) / l) * size * 0.8, b[1] - ((b[1] - a[1]) / l) * size * 0.8];
  return (
    <g>
      <line x1={a[0]} y1={a[1]} x2={e[0]} y2={e[1]} stroke={color} strokeWidth={w} strokeDasharray={dash} />
      {head(b, a, size, color)}
    </g>
  );
}
function Ground({ y, x0 = 10, x1 = 470 }: { y: number; x0?: number; x1?: number }) {
  return (
    <g>
      <line x1={x0} y1={y} x2={x1} y2={y} stroke={INK} strokeWidth={3} />
      {Array.from({ length: Math.floor((x1 - x0) / 18) }, (_, i) => (
        <line key={i} x1={x0 + 8 + i * 18} y1={y} x2={x0 + i * 18} y2={y + 10} stroke={INK} strokeWidth={1.4} />
      ))}
    </g>
  );
}
function Ceiling({ y, x0 = 20, x1 = 460 }: { y: number; x0?: number; x1?: number }) {
  return (
    <g>
      <rect x={x0} y={y - 12} width={x1 - x0} height={12} fill="#b9a98c" stroke={INK} strokeWidth={2} />
      {Array.from({ length: Math.floor((x1 - x0) / 18) }, (_, i) => (
        <line key={i} x1={x0 + 4 + i * 18} y1={y - 12} x2={x0 + 14 + i * 18} y2={y - 2} stroke={INK} strokeWidth={1.2} strokeOpacity={0.6} />
      ))}
    </g>
  );
}
function Wheel({ c, r }: { c: Pt; r: number }) {
  return (
    <g>
      <circle cx={c[0]} cy={c[1]} r={r} fill={METAL.fill} stroke={METAL.line} strokeWidth={3} />
      <circle cx={c[0]} cy={c[1]} r={r - 7} fill="none" stroke={METAL.line} strokeWidth={1.5} />
      <circle cx={c[0]} cy={c[1]} r={5} fill={METAL.line} />
    </g>
  );
}
function Weight({ x, y, w = 60, h = 50 }: { x: number; y: number; w?: number; h?: number }) {
  // A load hanging from a hook at (x, y).
  return (
    <g>
      <line x1={x} y1={y} x2={x} y2={y + 14} stroke={INK} strokeWidth={2.5} />
      <path d={`M${x - w / 2 + 6},${y + 14} H${x + w / 2 - 6} L${x + w / 2},${y + 14 + h} H${x - w / 2} Z`} fill="#9aa4b4" stroke="#465266" strokeWidth={3} strokeLinejoin="round" />
    </g>
  );
}
const ROPE = { stroke: "#9b7b4a", width: 4 };

/* ---------- Pulleys: a fixed pulley turns the pull around; a movable one halves it ---------- */
const PL = { top: 40, a: [120, 100] as Pt, r: 38, fixedB: [368, 100] as Pt, moveB: [300, 250] as Pt, rb: 34 };
function Pulleys() {
  const [ax, ay] = PL.a;
  const [fx, fy] = PL.fixedB;
  const [mx, my] = PL.moveB;
  const r = PL.r, rb = PL.rb;
  return (
    <g>
      <Ceiling y={PL.top} />
      {/* A: one fixed pulley */}
      <line x1={ax} y1={PL.top} x2={ax} y2={ay} stroke={INK} strokeWidth={4} />
      <path d={`M${ax - r},${300} V${ay} A${r},${r} 0 0 1 ${ax + r},${ay} V${262}`} fill="none" stroke={ROPE.stroke} strokeWidth={ROPE.width} />
      <Wheel c={PL.a} r={r} />
      <Weight x={ax - r} y={300} />
      <Arrow a={[ax + r, 268]} b={[ax + r, 350]} color={RED} />
      {/* B: a movable pulley holds the load on two ropes */}
      <line x1={fx} y1={PL.top} x2={fx} y2={fy} stroke={INK} strokeWidth={4} />
      <path d={`M${mx - rb},${PL.top} V${my} A${rb},${rb} 0 0 0 ${mx + rb},${my} V${fy} A${rb},${rb} 0 0 1 ${fx + rb},${fy} V${232}`} fill="none" stroke={ROPE.stroke} strokeWidth={ROPE.width} />
      <Wheel c={PL.fixedB} r={rb} />
      <Wheel c={PL.moveB} r={rb} />
      <Weight x={mx} y={my + rb - 4} w={64} h={56} />
      <Arrow a={[fx + rb, 238]} b={[fx + rb, 290]} color={RED} />
      <circle cx={mx - rb} cy={PL.top + 2} r={4} fill={INK} />
    </g>
  );
}

/* ---------- Inclined plane: weight, its two components, the normal force and friction ---------- */
const IP = { angle: 30, base: [40, 380] as Pt, run: 400, t: 0.56, side: 54, W: 160 };
function InclinedPlane() {
  const a = rad(IP.angle);
  const top: Pt = [IP.base[0] + IP.run, IP.base[1] - IP.run * Math.tan(a)];
  const along: Pt = [Math.cos(a), -Math.sin(a)];
  const out: Pt = [-Math.sin(a), -Math.cos(a)];
  const len = IP.run / Math.cos(a);
  const p = add(IP.base, along, len * IP.t);
  const s = IP.side;
  const corners = [add(p, along, -s / 2), add(p, along, s / 2), add(add(p, along, s / 2), out, s), add(add(p, along, -s / 2), out, s)];
  const c = add(p, out, s / 2);
  const par = IP.W * Math.sin(a), perp = IP.W * Math.cos(a);
  return (
    <g>
      <Ground y={IP.base[1]} />
      <polygon points={`${IP.base[0]},${IP.base[1]} ${top[0]},${IP.base[1]} ${top[0]},${top[1]}`} fill={WOOD.fill} stroke={WOOD.line} strokeWidth={3} strokeLinejoin="round" />
      <path d={`M${IP.base[0] + 62},${IP.base[1]} A62,62 0 0 0 ${IP.base[0] + 62 * Math.cos(a)},${IP.base[1] - 62 * Math.sin(a)}`} fill="none" stroke={INK} strokeWidth={2} />
      <polygon points={corners.map((q) => q.join(",")).join(" ")} fill="#9aa4b4" stroke="#465266" strokeWidth={3} strokeLinejoin="round" />
      <Arrow a={c} b={add(c, along, -par)} color={AXIS} w={3} size={13} dash="6 5" />
      <Arrow a={c} b={add(c, out, -perp)} color={AXIS} w={3} size={13} dash="6 5" />
      <Arrow a={c} b={[c[0], c[1] + IP.W]} color={BLUE} />
      <Arrow a={c} b={add(c, out, perp)} color={GREEN} />
      <Arrow a={add(p, along, s / 2)} b={add(add(p, along, s / 2), along, par)} color={ORANGE} />
    </g>
  );
}
function inclinedAnchors() {
  const a = rad(IP.angle);
  const along: Pt = [Math.cos(a), -Math.sin(a)];
  const out: Pt = [-Math.sin(a), -Math.cos(a)];
  const len = IP.run / Math.cos(a);
  const p = add(IP.base, along, len * IP.t);
  const c = add(p, out, IP.side / 2);
  const par = IP.W * Math.sin(a), perp = IP.W * Math.cos(a);
  const r = (q: Pt): [number, number] => [Math.round(q[0]), Math.round(q[1])];
  return {
    slope: r(add(IP.base, along, len * 0.25)),
    block: r(add(c, along, -18)),
    weight: r([c[0], c[1] + IP.W * 0.75]),
    normal: r(add(c, out, perp * 0.8)),
    friction: r(add(add(p, along, IP.side / 2), along, par * 0.7)),
    "weight-along": r(add(c, along, -par * 0.75)),
    "weight-into": r(add(c, out, -perp * 0.7)),
    angle: r([IP.base[0] + 74, IP.base[1] - 14]),
  };
}

/* ---------- An aeroplane in level flight: lift = weight, thrust = drag ---------- */
const AP = { cy: 215, nose: 410, tail: 70, mid: 245 };
function PlaneForces() {
  const { cy, nose, tail, mid } = AP;
  const body = `M${tail + 10},${cy - 8} L${tail},${cy - 70} L${tail + 34},${cy - 70} L${tail + 86},${cy - 20} L${nose - 50},${cy - 20} Q${nose},${cy - 16} ${nose + 4},${cy + 4} Q${nose - 6},${cy + 20} ${nose - 60},${cy + 20} L${tail + 70},${cy + 20} Q${tail + 30},${cy + 14} ${tail + 10},${cy - 8} Z`;
  return (
    <g>
      <path d={`M${tail + 20},${cy - 12} L${tail - 8},${cy - 4} L${tail + 4},${cy + 4} L${tail + 40},${cy}`} fill="#d7dde6" stroke={METAL.line} strokeWidth={2.5} strokeLinejoin="round" />
      <path d={body} fill="#eef1f5" stroke={METAL.line} strokeWidth={3} strokeLinejoin="round" />
      <path d={`M${nose - 34},${cy - 17} Q${nose - 14},${cy - 15} ${nose - 4},${cy - 4} L${nose - 30},${cy - 4} Z`} fill="#8fb3d9" stroke={METAL.line} strokeWidth={2} />
      {Array.from({ length: 11 }, (_, i) => (
        <circle key={i} cx={tail + 110 + i * 19} cy={cy - 6} r={3.6} fill="#8fb3d9" stroke={METAL.line} strokeWidth={1} />
      ))}
      <path d={`M${mid - 40},${cy + 6} L${mid + 50},${cy + 6} L${mid + 10},${cy + 46} L${mid - 30},${cy + 46} Z`} fill="#d7dde6" stroke={METAL.line} strokeWidth={2.5} strokeLinejoin="round" />
      <rect x={mid - 8} y={cy + 30} width={52} height={20} rx={10} fill="#b8c0cc" stroke={METAL.line} strokeWidth={2.5} />
      <Arrow a={[mid, cy - 24]} b={[mid, cy - 150]} color={GREEN} w={8} size={24} />
      <Arrow a={[mid, cy + 52]} b={[mid, cy + 178]} color={BLUE} w={8} size={24} />
      <Arrow a={[nose + 6, cy + 2]} b={[nose + 66, cy + 2]} color={RED} w={8} size={24} />
      <Arrow a={[tail - 4, cy + 2]} b={[tail - 64, cy + 2]} color={ORANGE} w={8} size={24} />
    </g>
  );
}

/* ---------- A car driving at a steady speed: driving force = resistance, weight = reaction ---------- */
const CR = { road: 352, back: 92, front: 388, wheels: [150, 326], r: 30 };
function CarForces() {
  const { road, back, front, r } = CR;
  const wy = road - r;
  const body = `M${back},${wy + 6} L${back},${wy - 34} Q${back + 4},${wy - 48} ${back + 30},${wy - 52} L${back + 70},${wy - 54} L${back + 112},${wy - 104} Q${back + 120},${wy - 110} ${back + 140},${wy - 110} L${back + 206},${wy - 110} Q${back + 222},${wy - 108} ${back + 232},${wy - 96} L${back + 262},${wy - 58} L${front - 14},${wy - 48} Q${front},${wy - 44} ${front},${wy - 24} L${front},${wy + 6} Z`;
  return (
    <g>
      <Ground y={road} />
      <path d={body} fill="#e8a33d" stroke="#8a5a14" strokeWidth={3} strokeLinejoin="round" />
      <path d={`M${back + 82},${wy - 56} L${back + 118},${wy - 98} L${back + 166},${wy - 98} L${back + 166},${wy - 56} Z M${back + 178},${wy - 56} L${back + 178},${wy - 98} L${back + 222},${wy - 98} L${back + 252},${wy - 56} Z`} fill="#bcd6ee" stroke="#8a5a14" strokeWidth={2} strokeLinejoin="round" />
      {CR.wheels.map((x) => (
        <g key={x}>
          <circle cx={x} cy={wy} r={r} fill="#3d3d3d" stroke="#222" strokeWidth={2} />
          <circle cx={x} cy={wy} r={r - 12} fill="#bfc4cb" />
        </g>
      ))}
      <Arrow a={[front + 4, wy - 26]} b={[front + 80, wy - 26]} color={RED} w={8} size={22} />
      <Arrow a={[back - 4, wy - 34]} b={[back - 80, wy - 34]} color={ORANGE} w={8} size={22} />
      <Arrow a={[(back + front) / 2, wy - 40]} b={[(back + front) / 2, road + 70]} color={BLUE} w={8} size={22} />
      {CR.wheels.map((x) => (
        <Arrow key={x} a={[x, road + 56]} b={[x, road + 4]} color={GREEN} w={5} size={15} />
      ))}
      <circle cx={(back + front) / 2} cy={wy - 40} r={5} fill={INK} />
    </g>
  );
}

/* ---------- Pendulum: the bob swings between two highest points through the lowest one ---------- */
const PD = { pivot: [240, 46] as Pt, L: 280, amp: 26, bob: 21 };
const pdAt = (deg: number): Pt => [PD.pivot[0] + PD.L * Math.sin(rad(deg)), PD.pivot[1] + PD.L * Math.cos(rad(deg))];
function Pendulum() {
  const [px, py] = PD.pivot;
  const left = pdAt(-PD.amp), right = pdAt(PD.amp), low = pdAt(0);
  const a = rad(PD.amp);
  return (
    <g>
      <Ceiling y={py} x0={150} x1={330} />
      <path d={`M${left[0]},${left[1]} A${PD.L},${PD.L} 0 0 0 ${right[0]},${right[1]}`} fill="none" stroke={AXIS} strokeWidth={2} strokeDasharray="3 6" />
      {[left, right].map((q, i) => (
        <g key={i} opacity={0.45}>
          <line x1={px} y1={py} x2={q[0]} y2={q[1]} stroke={INK} strokeWidth={2} strokeDasharray="6 5" />
          <circle cx={q[0]} cy={q[1]} r={PD.bob} fill="#e7b04a" stroke="#8a5a14" strokeWidth={2.5} />
        </g>
      ))}
      <line x1={px} y1={py} x2={low[0]} y2={low[1]} stroke={INK} strokeWidth={2.5} />
      <circle cx={low[0]} cy={low[1]} r={PD.bob} fill="#e7b04a" stroke="#8a5a14" strokeWidth={3} />
      <path d={`M${px},${py + 70} A70,70 0 0 0 ${px + 70 * Math.sin(a)},${py + 70 * Math.cos(a)}`} fill="none" stroke={VIOLET} strokeWidth={2.5} />
      <circle cx={px} cy={py} r={6} fill={INK} />
      <line x1={px - 36} y1={py} x2={px - 36} y2={low[1]} stroke={ORANGE} strokeWidth={2} />
      <line x1={px - 44} y1={py} x2={px - 28} y2={py} stroke={ORANGE} strokeWidth={2} />
      <line x1={px - 44} y1={low[1]} x2={px - 28} y2={low[1]} stroke={ORANGE} strokeWidth={2} />
    </g>
  );
}

/* ---------- Projectile: y = x tan a - g x^2 / (2 v^2 cos^2 a), drawn from the formula ---------- */
const PJ = { x0: 40, ground: 362, range: 400, angle: 55 };
function pjY(x: number) {
  const k = Math.tan(rad(PJ.angle)) / PJ.range;
  return PJ.ground - (x * Math.tan(rad(PJ.angle)) - k * x * x);
}
const PJ_TOP: Pt = [PJ.x0 + PJ.range / 2, pjY(PJ.range / 2)];
function Projectile() {
  const pts = Array.from({ length: 81 }, (_, i) => {
    const x = (PJ.range * i) / 80;
    return `${PJ.x0 + x},${pjY(x)}`;
  });
  const a = rad(PJ.angle);
  const v = 110;
  const start: Pt = [PJ.x0, PJ.ground];
  const tip: Pt = [PJ.x0 + v * Math.cos(a), PJ.ground - v * Math.sin(a)];
  const mid: Pt = [PJ.x0 + PJ.range * 0.78, pjY(PJ.range * 0.78)];
  return (
    <g>
      <Ground y={PJ.ground + 10} />
      <polyline points={pts.join(" ")} fill="none" stroke={INK} strokeWidth={2.5} strokeDasharray="8 6" />
      <Arrow a={start} b={[tip[0], PJ.ground]} color={AXIS} w={3} size={12} dash="5 5" />
      <Arrow a={start} b={[PJ.x0, tip[1]]} color={AXIS} w={3} size={12} dash="5 5" />
      <Arrow a={start} b={tip} color={RED} w={5} size={16} />
      <path d={`M${PJ.x0 + 40},${PJ.ground} A40,40 0 0 0 ${PJ.x0 + 40 * Math.cos(a)},${PJ.ground - 40 * Math.sin(a)}`} fill="none" stroke={VIOLET} strokeWidth={2.5} />
      <Arrow a={PJ_TOP} b={[PJ_TOP[0] + 64, PJ_TOP[1]]} color={RED} w={5} size={16} />
      <line x1={PJ_TOP[0]} y1={PJ_TOP[1] + 12} x2={PJ_TOP[0]} y2={PJ.ground + 10} stroke={GREEN} strokeWidth={2} />
      {head([PJ_TOP[0], PJ_TOP[1] + 12], [PJ_TOP[0], PJ.ground], 11, GREEN)}
      {head([PJ_TOP[0], PJ.ground + 10], [PJ_TOP[0], PJ_TOP[1]], 11, GREEN)}
      <circle cx={PJ_TOP[0]} cy={PJ_TOP[1]} r={9} fill="#e7b04a" stroke="#8a5a14" strokeWidth={2} />
      <circle cx={mid[0]} cy={mid[1]} r={9} fill="#e7b04a" stroke="#8a5a14" strokeWidth={2} />
      <Arrow a={[mid[0], mid[1] + 11]} b={[mid[0], mid[1] + 60]} color={BLUE} w={4} size={13} />
      <line x1={PJ.x0} y1={PJ.ground + 36} x2={PJ.x0 + PJ.range} y2={PJ.ground + 36} stroke={ORANGE} strokeWidth={2} />
      {head([PJ.x0, PJ.ground + 36], [PJ.x0 + 40, PJ.ground + 36], 11, ORANGE)}
      {head([PJ.x0 + PJ.range, PJ.ground + 36], [PJ.x0 + PJ.range - 40, PJ.ground + 36], 11, ORANGE)}
      <circle cx={PJ.x0} cy={PJ.ground} r={9} fill="#e7b04a" stroke="#8a5a14" strokeWidth={2} />
    </g>
  );
}

/* ---------- Refraction, air to glass: sin i = 1.5 sin r ---------- */
const RF = { o: [245, 210] as Pt, i: 50, n: 1.5 };
const rfR = (Math.asin(Math.sin(rad(RF.i)) / RF.n) * 180) / Math.PI;
function Refraction() {
  const [ox, oy] = RF.o;
  const i = rad(RF.i), r = rad(rfR);
  const from: Pt = [ox - 200 * Math.sin(i), oy - 200 * Math.cos(i)];
  const to: Pt = [ox + 210 * Math.sin(r), oy + 210 * Math.cos(r)];
  const back: Pt = [ox + 170 * Math.sin(i), oy - 170 * Math.cos(i)];
  return (
    <g>
      <rect x={15} y={oy} width={460} height={205} fill="#cfe6f2" />
      <line x1={15} y1={oy} x2={475} y2={oy} stroke={INK} strokeWidth={2.5} />
      <line x1={ox} y1={20} x2={ox} y2={410} stroke={AXIS} strokeWidth={2} strokeDasharray="8 6" />
      <line x1={from[0]} y1={from[1]} x2={ox} y2={oy} stroke={RED} strokeWidth={4} />
      {head(add(from, [ox - from[0], oy - from[1]], 0.55), from, 15, RED)}
      <line x1={ox} y1={oy} x2={to[0]} y2={to[1]} stroke={RED} strokeWidth={4} />
      {head(add(RF.o, [to[0] - ox, to[1] - oy], 0.55), RF.o, 15, RED)}
      <line x1={ox} y1={oy} x2={back[0]} y2={back[1]} stroke={RED} strokeWidth={2} strokeOpacity={0.4} />
      {head(add(RF.o, [back[0] - ox, back[1] - oy], 0.6), RF.o, 11, "#e7a9a5")}
      <path d={`M${ox},${oy - 62} A62,62 0 0 0 ${ox - 62 * Math.sin(i)},${oy - 62 * Math.cos(i)}`} fill="none" stroke={VIOLET} strokeWidth={2.5} />
      <path d={`M${ox},${oy + 62} A62,62 0 0 0 ${ox + 62 * Math.sin(r)},${oy + 62 * Math.cos(r)}`} fill="none" stroke={GREEN} strokeWidth={2.5} />
    </g>
  );
}

/* ---------- Total internal reflection: below, at and above the critical angle (glass, n = 1.5) ---------- */
const TIR = { y: 190, xs: [85, 245, 405], len: 120, n: 1.5 };
const CRIT = (Math.asin(1 / TIR.n) * 180) / Math.PI;
function TotalInternalReflection() {
  const angles = [CRIT - 14, CRIT, CRIT + 14];
  return (
    <g>
      <rect x={10} y={TIR.y} width={470} height={210} fill="#cfe6f2" />
      <line x1={10} y1={TIR.y} x2={480} y2={TIR.y} stroke={INK} strokeWidth={2.5} />
      {[165, 325].map((x) => (
        <line key={x} x1={x} y1={40} x2={x} y2={400} stroke={AXIS} strokeWidth={1} strokeOpacity={0.5} />
      ))}
      {TIR.xs.map((ox, k) => {
        const a = rad(angles[k]);
        const from: Pt = [ox - TIR.len * Math.sin(a), TIR.y + TIR.len * Math.cos(a)];
        const o: Pt = [ox, TIR.y];
        const refl: Pt = [ox + TIR.len * Math.sin(a), TIR.y + TIR.len * Math.cos(a)];
        const out = Math.asin(Math.min(1, TIR.n * Math.sin(a)));
        const outEnd: Pt = k === 1 ? [ox + 72, TIR.y - 2] : [ox + 110 * Math.sin(out), TIR.y - 110 * Math.cos(out)];
        return (
          <g key={k}>
            <line x1={ox} y1={TIR.y - 120} x2={ox} y2={TIR.y + 140} stroke={AXIS} strokeWidth={1.6} strokeDasharray="6 5" />
            <line x1={from[0]} y1={from[1]} x2={ox} y2={TIR.y} stroke={RED} strokeWidth={3.5} />
            {head(add(from, [ox - from[0], TIR.y - from[1]], 0.55), from, 13, RED)}
            {k < 2 && <line x1={ox} y1={TIR.y} x2={outEnd[0]} y2={outEnd[1]} stroke={RED} strokeWidth={3.5} />}
            {k < 2 && head(add(o, [outEnd[0] - ox, outEnd[1] - TIR.y], 0.75), o, 13, RED)}
            <line x1={ox} y1={TIR.y} x2={refl[0]} y2={refl[1]} stroke={RED} strokeWidth={k === 2 ? 3.5 : 1.6} strokeOpacity={k === 2 ? 1 : 0.4} />
            {k === 2 && head(add(o, [refl[0] - ox, refl[1] - TIR.y], 0.6), o, 13, RED)}
            <path d={`M${ox},${TIR.y + 46} A46,46 0 0 1 ${ox - 46 * Math.sin(a)},${TIR.y + 46 * Math.cos(a)}`} fill="none" stroke={VIOLET} strokeWidth={2.5} />
          </g>
        );
      })}
    </g>
  );
}

/* ---------- Sound: a longitudinal wave of air particles, with its pressure curve ---------- */
const SW = { x0: 70, x1: 470, top: 110, rows: 9, gap: 15, lam: 130, amp: 15, curve: 360 };
const SW_DOTS: Pt[] = (() => {
  const dots: Pt[] = [];
  for (let r = 0; r < SW.rows; r++) {
    for (let x = SW.x0 + 6; x < SW.x1; x += 9) {
      const jitter = ((x * 7 + r * 13) % 5) - 2;
      dots.push([x - SW.amp * Math.sin((2 * Math.PI * (x - SW.x0)) / SW.lam), SW.top + r * SW.gap + jitter]);
    }
  }
  return dots;
})();
// Shifted by -A sin(2 pi (x - x0) / lam), particles crowd at x - x0 = 0, lam, 2 lam (compressions).
const swCompression = (k: number) => SW.x0 + k * SW.lam;
function SoundWave() {
  const curve = Array.from({ length: 121 }, (_, i) => {
    const x = SW.x0 + ((SW.x1 - SW.x0) * i) / 120;
    return `${x},${SW.curve - 36 * Math.cos((2 * Math.PI * (x - SW.x0)) / SW.lam)}`;
  });
  const bottom = SW.top + (SW.rows - 1) * SW.gap;
  return (
    <g>
      <path d={`M18,${SW.top + 22} H40 L60,${SW.top - 6} V${bottom + 6} L40,${bottom - 22} H18 Z`} fill="#5d6675" stroke={INK} strokeWidth={2.5} strokeLinejoin="round" />
      {SW_DOTS.map(([x, y], i) => (
        <circle key={i} cx={x} cy={y} r={2.6} fill={BLUE} />
      ))}
      <line x1={swCompression(1)} y1={SW.top - 22} x2={swCompression(2)} y2={SW.top - 22} stroke={ORANGE} strokeWidth={2} />
      {head([swCompression(1), SW.top - 22], [swCompression(2), SW.top - 22], 11, ORANGE)}
      {head([swCompression(2), SW.top - 22], [swCompression(1), SW.top - 22], 11, ORANGE)}
      <Arrow a={[300, 268]} b={[420, 268]} color={RED} w={4} size={14} />
      <line x1={150} y1={268} x2={200} y2={268} stroke={GREEN} strokeWidth={2.5} />
      {head([150, 268], [200, 268], 10, GREEN)}
      {head([200, 268], [150, 268], 10, GREEN)}
      <line x1={SW.x0} y1={SW.curve} x2={SW.x1} y2={SW.curve} stroke={AXIS} strokeWidth={1.2} />
      <polyline points={curve.join(" ")} fill="none" stroke={VIOLET} strokeWidth={2.5} />
    </g>
  );
}

/* ---------- Nuclear fission: a neutron splits uranium-235 into two nuclei, three neutrons and energy ---------- */
function Nucleus({ c, r, n, seed = 1 }: { c: Pt; r: number; n: number; seed?: number }) {
  const size = (r / Math.sqrt(n)) * 0.95;
  return (
    <g>
      {Array.from({ length: n }, (_, k) => {
        const rr = (r - size) * Math.sqrt((k + 0.5) / n);
        const a = k * 2.39996;
        const proton = (k * 7 + seed * 3) % 5 < 2;
        return <circle key={k} cx={c[0] + rr * Math.cos(a)} cy={c[1] + rr * Math.sin(a)} r={size} fill={proton ? "#e0736b" : "#a9b1bd"} stroke={proton ? "#9c3a33" : "#5d6675"} strokeWidth={1.2} />;
      })}
    </g>
  );
}
const FS = { n: [36, 215] as Pt, u: [150, 215] as Pt, kr: [345, 120] as Pt, ba: [345, 315] as Pt, burst: [262, 215] as Pt, out: [[440, 180], [450, 225], [436, 270]] as Pt[] };
function Fission() {
  const star = Array.from({ length: 16 }, (_, k) => {
    const rr = k % 2 ? 15 : 32;
    const a = (k * Math.PI) / 8;
    return `${FS.burst[0] + rr * Math.cos(a)},${FS.burst[1] + rr * Math.sin(a)}`;
  });
  return (
    <g>
      <circle cx={FS.n[0]} cy={FS.n[1]} r={9} fill="#a9b1bd" stroke="#5d6675" strokeWidth={1.5} />
      <Arrow a={[FS.n[0] + 12, FS.n[1]]} b={[FS.u[0] - 54, FS.u[1]]} color={INK} w={3} size={12} />
      <Nucleus c={FS.u} r={48} n={60} />
      <Arrow a={[FS.u[0] + 50, FS.u[1] - 26]} b={[FS.kr[0] - 42, FS.kr[1] + 22]} color={INK} w={3} size={12} />
      <Arrow a={[FS.u[0] + 50, FS.u[1] + 26]} b={[FS.ba[0] - 46, FS.ba[1] - 22]} color={INK} w={3} size={12} />
      <polygon points={star.join(" ")} fill="#f4d35e" stroke="#c9a227" strokeWidth={2} />
      <Nucleus c={FS.kr} r={33} n={30} seed={2} />
      <Nucleus c={FS.ba} r={39} n={42} seed={3} />
      {FS.out.map((q, i) => (
        <g key={i}>
          <Arrow a={[FS.burst[0] + 38, FS.burst[1] + (q[1] - FS.burst[1]) * 0.3]} b={[q[0] - 12, q[1]]} color={INK} w={2.5} size={11} />
          <circle cx={q[0]} cy={q[1]} r={9} fill="#a9b1bd" stroke="#5d6675" strokeWidth={1.5} />
        </g>
      ))}
    </g>
  );
}

/* ---------- Heat transfer: conduction along the handle, convection in the water, radiation from the pan ---------- */
function HeatTransfer() {
  // Convection: water rises over the flame in the middle and sinks at the sides.
  const loop = (side: 1 | -1) => `M${240 + 8 * side},300 V236 Q${240 + 8 * side},222 ${240 + 40 * side},222 Q${240 + 70 * side},222 ${240 + 70 * side},240 V292`;
  return (
    <g>
      <rect x={150} y={372} width={180} height={22} rx={4} fill="#5d6675" stroke={INK} strokeWidth={2} />
      {[180, 210, 240, 270, 300].map((x, i) => (
        <path key={x} d={`M${x - 11},370 Q${x - 13},${348 - (i % 2) * 8} ${x},${334 - (i % 2) * 8} Q${x + 13},${348 - (i % 2) * 8} ${x + 11},370 Z`} fill="#f29d38" stroke="#c4561d" strokeWidth={1.5} />
      ))}
      <path d="M140,180 L340,180 L334,322 Q332,330 322,330 L158,330 Q148,330 146,322 Z" fill="#c9ced6" stroke={METAL.line} strokeWidth={3} strokeLinejoin="round" />
      <path d="M151,206 L329,206 L325,318 L155,318 Z" fill="#8fc3e6" />
      <path d={loop(1)} fill="none" stroke={BLUE} strokeWidth={3} />
      <path d={loop(-1)} fill="none" stroke={BLUE} strokeWidth={3} />
      {head([248, 250], [248, 290], 12, BLUE)}
      {head([232, 250], [232, 290], 12, BLUE)}
      {head([310, 280], [310, 250], 12, BLUE)}
      {head([170, 280], [170, 250], 12, BLUE)}
      <defs>
        <linearGradient id="greencubeHandleHot" x1="0" x2="1">
          <stop offset="0" stopColor="#d9622b" />
          <stop offset="1" stopColor="#c9ced6" />
        </linearGradient>
      </defs>
      <rect x={340} y={192} width={125} height={16} rx={6} fill="url(#greencubeHandleHot)" stroke={METAL.line} strokeWidth={2.5} />
      <Arrow a={[352, 174]} b={[440, 174]} color={RED} w={3.5} size={13} />
      {[0, 1, 2].map((k) => {
        const y = 236 + k * 36;
        const d = Array.from({ length: 9 }, (_, i) => `${132 - i * 11},${y + (i % 2 ? -7 : 7)}`).join(" ");
        return (
          <g key={k}>
            <polyline points={d} fill="none" stroke={ORANGE} strokeWidth={2.5} strokeLinejoin="round" />
            {head([30, y], [44, y + 5], 11, ORANGE)}
          </g>
        );
      })}
    </g>
  );
}

/* ---------- A simple DC electric motor ---------- */
function ElectricMotor() {
  const half = (d: string) => <path d={d} fill="#d6a23a" stroke="#8a5a14" strokeWidth={2} />;
  return (
    <g>
      <rect x={28} y={120} width={86} height={170} rx={6} fill="#e0736b" stroke="#9c3a33" strokeWidth={3} />
      <rect x={366} y={120} width={86} height={170} rx={6} fill="#7fa8d6" stroke="#2f5d8c" strokeWidth={3} />
      <text x={71} y={217} fontSize={34} fontWeight={700} textAnchor="middle" fill="#ffffff">N</text>
      <text x={409} y={217} fontSize={34} fontWeight={700} textAnchor="middle" fill="#ffffff">S</text>
      {[140, 205, 270].map((y) => (
        <g key={y}>
          <line x1={118} y1={y} x2={362} y2={y} stroke={AXIS} strokeWidth={1.3} strokeDasharray="6 6" />
          {head([352, y], [330, y], 9, AXIS)}
        </g>
      ))}
      <path d="M160,262 L160,176 L322,150 L322,236" fill="none" stroke="#b5651d" strokeWidth={6} strokeLinejoin="round" />
      <path d="M160,262 L228,292 M322,236 L252,292" fill="none" stroke="#b5651d" strokeWidth={5} />
      {half("M222,302 A18,18 0 0 1 238,284 L238,292 A10,10 0 0 0 230,302 Z")}
      {half("M242,284 A18,18 0 0 1 258,302 L250,302 A10,10 0 0 0 242,292 Z")}
      {half("M222,306 A18,18 0 0 0 238,320 L238,312 A10,10 0 0 1 230,306 Z")}
      {half("M242,320 A18,18 0 0 0 258,306 L250,306 A10,10 0 0 1 242,312 Z")}
      <rect x={200} y={297} width={20} height={14} fill="#555" />
      <rect x={260} y={297} width={20} height={14} fill="#555" />
      <path d="M200,304 H170 V380 H218 M280,304 H310 V380 H260" fill="none" stroke={INK} strokeWidth={2.5} />
      <line x1={218} y1={364} x2={218} y2={396} stroke={INK} strokeWidth={3} />
      <line x1={230} y1={372} x2={230} y2={388} stroke={INK} strokeWidth={6} />
      <line x1={248} y1={364} x2={248} y2={396} stroke={INK} strokeWidth={3} />
      <line x1={260} y1={372} x2={260} y2={388} stroke={INK} strokeWidth={6} />
      <Arrow a={[160, 212]} b={[160, 104]} color={GREEN} w={5} size={16} />
      <Arrow a={[322, 194]} b={[322, 300]} color={GREEN} w={5} size={16} />
      <path d="M196,100 Q240,72 284,92" fill="none" stroke={VIOLET} strokeWidth={3} />
      {head([288, 95], [266, 82], 13, VIOLET)}
    </g>
  );
}

/* ---------- Transformer: more turns on the secondary = higher voltage (step-up) ---------- */
const TF = { x0: 140, x1: 300, y0: 95, y1: 335, t: 42, prim: 5, sec: 10 };
function Transformer() {
  const { x0, x1, y0, y1, t } = TF;
  const turns = (x: number, n: number, color: string) =>
    Array.from({ length: n }, (_, i) => {
      const y = y0 + 40 + ((y1 - y0 - 80) * (i + 0.5)) / n;
      return <ellipse key={i} cx={x + t / 2} cy={y} rx={t / 2 + 10} ry={6} fill="none" stroke={color} strokeWidth={4} />;
    });
  const inner = { x: x0 + t + 16, y: y0 + t + 16, w: x1 - x0 - t - 32, h: y1 - y0 - 2 * t - 32 };
  return (
    <g>
      <path d={`M${x0},${y0} H${x1 + t} V${y1} H${x0} Z M${x0 + t},${y0 + t} V${y1 - t} H${x1} V${y0 + t} Z`} fill="#a9b1bd" fillRule="evenodd" stroke={METAL.line} strokeWidth={3} />
      <rect x={x0 + t / 2 - 2} y={y0 + t / 2 - 2} width={x1 - x0 + 4} height={y1 - y0 - t + 4} rx={14} fill="none" stroke={VIOLET} strokeWidth={2.5} strokeDasharray="8 6" />
      {head([(x0 + x1 + t) / 2 + 10, y0 + t / 2 - 2], [x0 + t, y0 + t / 2 - 2], 12, VIOLET)}
      {head([(x0 + x1 + t) / 2 - 10, y1 - t / 2 + 2], [x1, y1 - t / 2 + 2], 12, VIOLET)}
      {turns(x0, TF.prim, "#c4561d")}
      {turns(x1, TF.sec, "#2f7d4a")}
      <path d={`M${x0 - 10},${y0 + 52} H70 V181 M70,249 V${y1 - 52} H${x0 - 10}`} fill="none" stroke={INK} strokeWidth={2.5} />
      <circle cx={70} cy={215} r={34} fill="#fffaf0" stroke={INK} strokeWidth={2.5} />
      <path d="M48,215 Q59,195 70,215 T92,215" fill="none" stroke={INK} strokeWidth={2.5} />
      <path d={`M${x1 + t + 10},${y0 + 52} H420 V188 M420,242 V${y1 - 52} H${x1 + t + 10}`} fill="none" stroke={INK} strokeWidth={2.5} />
      <circle cx={420} cy={215} r={27} fill="#fff4c2" stroke={INK} strokeWidth={2.5} />
      <path d="M401,196 L439,234 M439,196 L401,234" stroke={INK} strokeWidth={2.5} />
      <rect x={inner.x} y={inner.y} width={inner.w} height={inner.h} fill="none" />
    </g>
  );
}

export const DRAWINGS = {
  pendulum: {
    draw: Pendulum,
    anchors: {
      pivot: PD.pivot, string: [PD.pivot[0], PD.pivot[1] + 150], bob: [pdAt(0)[0] + 14, pdAt(0)[1]], length: [PD.pivot[0] - 36, PD.pivot[1] + 200], amplitude: [PD.pivot[0] + 16, PD.pivot[1] + 74],
      "highest-point": [pdAt(PD.amp)[0] + 16, pdAt(PD.amp)[1] - 10], "lowest-point": [pdAt(0)[0], pdAt(0)[1] + PD.bob], path: [pdAt(-14)[0], pdAt(-14)[1]],
    } as Record<string, [number, number]>,
  },
  projectile: {
    draw: Projectile,
    anchors: {
      "launch-angle": [PJ.x0 + 44, PJ.ground - 22], velocity: [PJ.x0 + 50, PJ.ground - 74], "horizontal-part": [PJ.x0 + 40, PJ.ground], "vertical-part": [PJ.x0, PJ.ground - 60],
      path: [PJ.x0 + PJ.range * 0.25, Math.round(pjY(PJ.range * 0.25))], top: [PJ_TOP[0] + 40, PJ_TOP[1]], "max-height": [PJ_TOP[0], (PJ_TOP[1] + PJ.ground) / 2],
      gravity: [PJ.x0 + PJ.range * 0.78, Math.round(pjY(PJ.range * 0.78)) + 40], range: [PJ.x0 + PJ.range * 0.6, PJ.ground + 36],
    } as Record<string, [number, number]>,
  },
  refraction: {
    draw: Refraction,
    anchors: {
      "incident-ray": [RF.o[0] - 120 * Math.sin(rad(RF.i)), RF.o[1] - 120 * Math.cos(rad(RF.i))], normal: [RF.o[0], 40], "angle-of-incidence": [RF.o[0] - 26, RF.o[1] - 60],
      "refracted-ray": [RF.o[0] + 140 * Math.sin(rad(rfR)), RF.o[1] + 140 * Math.cos(rad(rfR))], "angle-of-refraction": [RF.o[0] + 16, RF.o[1] + 62],
      "reflected-ray": [RF.o[0] + 120 * Math.sin(rad(RF.i)), RF.o[1] - 120 * Math.cos(rad(RF.i))], air: [60, 60], glass: [60, 380], boundary: [420, RF.o[1]],
    } as Record<string, [number, number]>,
  },
  "total-internal-reflection": {
    draw: TotalInternalReflection,
    anchors: {
      "below-critical": [TIR.xs[0] + 40, TIR.y - 70], "at-critical": [TIR.xs[1] + 60, TIR.y - 2], "above-critical": [TIR.xs[2] + 60, TIR.y + 60], "critical-angle": [TIR.xs[1] - 14, TIR.y + 44],
      normal: [TIR.xs[0], TIR.y - 110], glass: [30, 380], air: [30, 60], "weak-reflection": [TIR.xs[0] + 50, TIR.y + 64],
    } as Record<string, [number, number]>,
  },
  "sound-wave": {
    draw: SoundWave,
    anchors: {
      source: [40, 170], compression: [swCompression(2), SW.top + 60], rarefaction: [swCompression(2) + SW.lam / 2, SW.top + 60], wavelength: [(swCompression(1) + swCompression(2)) / 2, SW.top - 22],
      direction: [380, 268], vibration: [175, 268], "pressure-curve": [swCompression(1), SW.curve - 36],
    } as Record<string, [number, number]>,
  },
  fission: {
    draw: Fission,
    anchors: {
      neutron: FS.n, "uranium-235": [FS.u[0], FS.u[1] - 30], krypton: [FS.kr[0] + 20, FS.kr[1]], barium: [FS.ba[0] + 24, FS.ba[1]], energy: [FS.burst[0], FS.burst[1] - 18], "new-neutrons": FS.out[1],
    } as Record<string, [number, number]>,
  },
  "heat-transfer": {
    draw: HeatTransfer,
    anchors: { conduction: [400, 200], convection: [170, 262], radiation: [80, 272], flame: [240, 352], pan: [160, 192], water: [300, 300] } as Record<string, [number, number]>,
  },
  "electric-motor": {
    draw: ElectricMotor,
    anchors: {
      "north-pole": [71, 150], "south-pole": [409, 150], field: [340, 205], coil: [240, 164], commutator: [240, 318], brush: [270, 304], battery: [239, 380], "force-up": [160, 140], "force-down": [322, 280], rotation: [240, 80],
    } as Record<string, [number, number]>,
  },
  transformer: {
    draw: Transformer,
    anchors: {
      core: [TF.x0 + 100, TF.y0 + 10], "primary-coil": [TF.x0 + TF.t + 8, 170], "secondary-coil": [TF.x1 + TF.t + 8, 260], "magnetic-field": [TF.x0 + TF.t / 2 - 2, 300], input: [70, 249], output: [420, 242],
    } as Record<string, [number, number]>,
  },
  pulleys: {
    draw: Pulleys,
    anchors: {
      support: [PL.a[0], PL.top + 20], "fixed-pulley": [PL.a[0] + 26, PL.a[1] - 26], axle: [PL.a[0], PL.a[1]], rope: [PL.a[0] - PL.r, 220], load: [PL.a[0] - PL.r, 340], "load-2": [PL.moveB[0], PL.moveB[1] + 80],
      effort: [PL.a[0] + PL.r, 320], "movable-pulley": [PL.moveB[0] + 24, PL.moveB[1] - 22], "rope-tied": [PL.moveB[0] - PL.rb, PL.top + 2], "two-ropes": [PL.moveB[0] - PL.rb, 180],
      "half-effort": [PL.fixedB[0] + PL.rb, 270],
    } as Record<string, [number, number]>,
  },
  "inclined-plane": { draw: InclinedPlane, anchors: inclinedAnchors() as Record<string, [number, number]> },
  "plane-forces": {
    draw: PlaneForces,
    anchors: {
      lift: [AP.mid, AP.cy - 110], weight: [AP.mid, AP.cy + 140], thrust: [AP.nose + 40, AP.cy + 2], drag: [AP.tail - 40, AP.cy + 2], wing: [AP.mid - 20, AP.cy + 40],
      engine: [AP.mid + 30, AP.cy + 40], fuselage: [AP.mid + 80, AP.cy + 10], "tail-fin": [AP.tail + 20, AP.cy - 50], cockpit: [AP.nose - 22, AP.cy - 10],
    } as Record<string, [number, number]>,
  },
  "car-forces": {
    draw: CarForces,
    anchors: {
      "driving-force": [CR.front + 50, CR.road - CR.r - 26], "air-resistance": [CR.back - 50, CR.road - CR.r - 34], weight: [(CR.back + CR.front) / 2, CR.road + 40],
      reaction: [CR.wheels[1], CR.road + 34], "centre-of-mass": [(CR.back + CR.front) / 2, CR.road - CR.r - 40], tyre: [CR.wheels[0] + 20, CR.road - 12],
    } as Record<string, [number, number]>,
  },
};
void VIOLET;
