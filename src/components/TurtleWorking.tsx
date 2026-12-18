import { useEffect, useState, type ReactElement } from "react";

// The GreenCube turtle, busy, in place of a "Thinking… 12s" line (Hector,
// 2026-10-16). The same turtle as the website and the videos (120 x 104
// turtle units, facing right, sage shell, no cape), redrawn twelve times a
// second with a little wobble so the lines boil like coloured pencil. What it
// is doing says what GreenCube is doing: a book while it reads, a surfboard on
// the web, a pencil while it writes, and a sport while it thinks.
//
// A turtle that keeps moving is the proof of life the seconds counter used to
// be (a slow first load must never look frozen). The words stay, hidden, for
// screen readers; with reduced motion the turtle stands still.

export type TurtleScene = "read" | "web" | "write" | "build" | "sport";
type Sport = "run" | "skate" | "juggle" | "lift" | "dribble" | "football";
// Ball sports are the turtle's main sports now (Hector, 2026-11-08, replacing
// 10-16's run + skate): juggling, football and basketball fill three quarters
// of a long wait; running, skating and lifting take a turn each.
const SPORTS: Sport[] = [
  "juggle", "football", "dribble", "run",
  "juggle", "football", "dribble", "skate",
  "juggle", "football", "dribble", "lift",
];
// Each sport plays this long before the next (8 s changed too quickly).
const SPORT_SECONDS = 16;

const INK = "#3A3936";
const SAGE = "#8EA674";
const SAGE_DEEP = "#6F8B52";
const SAGE_LIGHT = "#AFCB7C";
const CREAM = "#F4ECD6";
const JASMINE = "#FAE289";
const TANGERINE = "#FA9F75";
const WISTERIA = "#8EABE1";

const FPS = 12;

function reducedMotion(): boolean {
  return typeof window !== "undefined" && !!window.matchMedia?.("(prefers-reduced-motion: reduce)").matches;
}

// Frame counter at 12 fps, paused while the window is hidden or with reduced
// motion. A tiny SVG re-rendered 12 times a second costs next to nothing beside
// the engine.
function useFrame(): number {
  const [frame, setFrame] = useState(0);
  useEffect(() => {
    if (reducedMotion()) return;
    const id = window.setInterval(() => {
      if (!document.hidden) setFrame((f) => f + 1);
    }, 1000 / FPS);
    return () => window.clearInterval(id);
  }, []);
  return frame;
}

// A pencil line never lands in the same place twice: a small, repeatable
// wobble per shape and per frame.
function wob(frame: number, k: number, amp = 0.7): number {
  const x = Math.sin(k * 12.9898 + frame * 78.233) * 43758.5453;
  return (x - Math.floor(x) - 0.5) * 2 * amp;
}

type Pose = {
  bob: number; // body up/down
  tilt: number; // lean, degrees around the feet
  legA: number; // front/back step of the back leg
  legB: number; // and of the front leg
  arm: number; // flipper angle, degrees (positive = raised)
  look: number; // pupils toward the front (-1..1)
  squash: number; // 1 = neutral
};

const REST: Pose = { bob: 0, tilt: 0, legA: 0, legB: 0, arm: 0, look: 0, squash: 1 };

function Turtle({ frame, pose }: { frame: number; pose: Pose }) {
  const w = (k: number, a?: number) => wob(frame, k, a);
  const e = (k: number, cx: number, cy: number, ww: number, hh: number, fill: string, sw = 2.3) => (
    <ellipse
      cx={cx + w(k)}
      cy={cy + w(k + 1)}
      rx={ww / 2 + w(k + 2, 0.5)}
      ry={hh / 2 + w(k + 3, 0.5)}
      fill={fill}
      stroke={INK}
      strokeWidth={sw}
    />
  );
  const sx = 1 / Math.sqrt(pose.squash);
  const blink = frame % 37 === 20 || frame % 37 === 21;
  return (
    <g transform={`translate(0 ${pose.bob}) translate(62 99) rotate(${pose.tilt}) scale(${sx} ${pose.squash}) translate(-62 -99)`}>
      {e(10, 40 + pose.legA, 91 - Math.max(0, pose.legA) * 0.6, 24, 16, SAGE_LIGHT)}
      {e(20, 80 + pose.legB, 92 - Math.max(0, pose.legB) * 0.6, 24, 16, SAGE_LIGHT)}
      <g transform="rotate(15 40 64)">
        {e(30, 40, 64, 30, 54, SAGE_DEEP)}
        {e(40, 42, 64, 20, 40, SAGE, 1.8)}
      </g>
      {e(50, 68, 69, 48, 44, SAGE_LIGHT)}
      {e(60, 74, 73, 26, 30, CREAM, 1.8)}
      <g transform={`rotate(${-pose.arm} 86 62)`}>{e(70, 92, 66, 13, 22, SAGE_LIGHT)}</g>
      {e(80, 80, 37, 50, 50, SAGE_LIGHT)}
      {blink ? (
        <>
          <path d="M86,34 h7" stroke={INK} strokeWidth={2.3} strokeLinecap="round" />
          <path d="M99,33.5 h5" stroke={INK} strokeWidth={2.3} strokeLinecap="round" />
        </>
      ) : (
        <>
          <circle cx={89 + pose.look * 2} cy={34} r={3.4} fill={INK} />
          <circle cx={101.5 + pose.look * 2} cy={33.5} r={2.5} fill={INK} />
          <circle cx={90.2 + pose.look * 2} cy={32.8} r={1} fill="#fff" />
        </>
      )}
      <ellipse cx={95} cy={43} rx={4.5} ry={2.6} fill={TANGERINE} opacity={0.55} />
      <path d="M92,47 q3,2.2 6,0" fill="none" stroke={INK} strokeWidth={2} strokeLinecap="round" />
    </g>
  );
}

type SceneOut = {
  pose: Pose;
  props: ReactElement;
  front?: boolean; // props drawn over the turtle (held in front)
  shift?: number; // the whole turtle moves sideways
};

// Each scene: the turtle's pose and the props around it, from the time in seconds.
function scene(name: Sport | Exclude<TurtleScene, "sport">, frame: number): SceneOut {
  const t = frame / FPS;
  const w = (k: number, a?: number) => wob(frame, k, a);
  const line = (k: number, d: string, color = INK, width = 2.2) => (
    <path d={d} fill="none" stroke={color} strokeWidth={width + w(k, 0.3)} strokeLinecap="round" strokeLinejoin="round" />
  );
  const step = Math.sin(t * Math.PI * 4);
  switch (name) {
    case "run": {
      const pose = { ...REST, bob: -Math.abs(step) * 4, tilt: 6, legA: step * 9, legB: -step * 9, arm: 20 + step * 25 };
      const props = (
        <>
          {line(1, `M${4 + w(2, 2)},70 h-10`)}
          {line(3, `M${8 + w(4, 2)},84 h-14`)}
          {line(5, `M${2 + w(6, 2)},56 h-8`)}
        </>
      );
      return { pose, props };
    }
    case "skate": {
      const glide = Math.sin(t * 1.6) * 6;
      const pose = { ...REST, bob: -2, tilt: Math.sin(t * 1.6) * 4, arm: 35 };
      // Board and wind lines glide with the turtle (the whole group shifts).
      const props = (
        <>
          {line(1, "M28,104 Q60,108 96,104", "#B88A5E", 5)}
          <circle cx={38 + w(2)} cy={109} r={4} fill={INK} />
          <circle cx={86 + w(3)} cy={109} r={4} fill={INK} />
          {line(4, `M${10 + w(5, 2)},88 h-12`)}
        </>
      );
      return { pose, props, shift: glide };
    }
    case "juggle": {
      const balls = [JASMINE, TANGERINE, WISTERIA].map((fill, i) => {
        const p = (t * 0.9 + i / 3) % 1;
        const x = 96 + Math.cos(p * Math.PI * 2) * 18;
        const y = 8 - Math.sin(p * Math.PI) * 18 + Math.max(0, Math.cos(p * Math.PI * 2)) * 6;
        return <circle key={i} cx={x + w(i)} cy={y + w(i + 3)} r={6} fill={fill} stroke={INK} strokeWidth={2} />;
      });
      const pose = { ...REST, arm: 40 + Math.sin(t * Math.PI * 3.6) * 20, look: 0.5 };
      return { pose, props: <>{balls}</> };
    }
    case "lift": {
      const up = (Math.sin(t * Math.PI * 1.2) + 1) / 2;
      const barY = 10 - up * 10;
      const pose = { ...REST, arm: 90, squash: 1 - (1 - up) * 0.06 };
      // Both flippers reach up and hold the bar.
      const flipper = (k: number, x0: number, y0: number, x1: number) => (
        <>
          {line(k, `M${x0},${y0} L${x1},${barY + 4}`, INK, 11)}
          {line(k + 1, `M${x0},${y0} L${x1},${barY + 4}`, SAGE_LIGHT, 7)}
        </>
      );
      const props = (
        <>
          {flipper(6, 58, 62, 58)}
          {flipper(8, 100, 60, 116)}
          {line(1, `M60,${barY} L124,${barY}`, INK, 4)}
          <rect x={56 + w(2)} y={barY - 10} width={8} height={20} rx={2} fill={WISTERIA} stroke={INK} strokeWidth={2} />
          <rect x={120 + w(3)} y={barY - 10} width={8} height={20} rx={2} fill={WISTERIA} stroke={INK} strokeWidth={2} />
          {up < 0.3 && <path d={`M108,${22 + w(4)} q-3,6 0,8 q3,-2 0,-8`} fill={WISTERIA} stroke={INK} strokeWidth={1.2} />}
        </>
      );
      return { pose, props };
    }
    case "dribble": {
      // 0 at the hand, 1 on the floor and back.
      const down = 1 - Math.abs(Math.cos(((t * 1.4) % 1) * Math.PI));
      const ballY = 72 + down * 28;
      const pose = { ...REST, arm: 10 - down * 25, look: 0.6, bob: -Math.abs(step) * 2 };
      const props = (
        <>
          <circle cx={114 + w(1)} cy={ballY} r={9} fill={TANGERINE} stroke={INK} strokeWidth={2.2} />
          {line(2, `M105,${ballY} h18`, INK, 1.4)}
          {line(3, `M114,${ballY - 9} v18`, INK, 1.4)}
        </>
      );
      return { pose, props };
    }
    case "football": {
      // Keepie-uppies: the ball rises off the front foot and falls back to it;
      // the foot flicks up as it lands, the flipper keeps the balance.
      const p = (t * 1.1) % 1;
      const height = 4 * p * (1 - p);
      const contact = Math.max(0, 1 - Math.min(p, 1 - p) * 6);
      // Out in front of the face (the head ends at x 105), the foot reaching it.
      const kick = 6 + contact * 22;
      const ballX = 118 + contact * 2;
      const ballY = 86 - height * 40;
      const spin = t * 400;
      const pose = { ...REST, legB: kick, arm: 25 + Math.sin(t * Math.PI * 2) * 15, look: 0.6, tilt: -contact * 3 };
      const props = (
        <g transform={`rotate(${spin} ${ballX} ${ballY})`}>
          <circle cx={ballX + w(1, 0.4)} cy={ballY} r={8} fill="#FFFDF7" stroke={INK} strokeWidth={2.2} />
          <path d={`M${ballX},${ballY - 3} l2.9,2.1 l-1.1,3.4 h-3.6 l-1.1,-3.4 Z`} fill={INK} />
          {line(2, `M${ballX},${ballY - 3} v-5 M${ballX + 2.9},${ballY - 0.9} l4.4,-1.5 M${ballX - 2.9},${ballY - 0.9} l-4.4,-1.5`, INK, 1.1)}
        </g>
      );
      return { pose, props, front: true };
    }
    case "web": {
      // On a laptop: typing fast, eyes on the screen, a globe turning and
      // search results appearing one after another.
      const pose = { ...REST, look: 0.9, arm: -6 + Math.sin(t * Math.PI * 9) * 7, bob: Math.sin(t * 2) * 0.6 };
      const globe = Math.sin(t * 2.5) * 5;
      const results = Math.floor((t * 1.5) % 4);
      const props = (
        <>
          <path d={`M98,${100 + w(1, 0.4)} L140,100 L136,93 L102,93 Z`} fill="#B9B4AA" stroke={INK} strokeWidth={2} strokeLinejoin="round" />
          <path d={`M102,93 L136,93 L142,${58 + w(2, 0.5)} L108,58 Z`} fill="#FFFDF7" stroke={INK} strokeWidth={2.2} strokeLinejoin="round" />
          <circle cx={116} cy={66} r={5} fill={WISTERIA} stroke={INK} strokeWidth={1.4} />
          <ellipse cx={116} cy={66} rx={Math.abs(globe)} ry={5} fill="none" stroke={INK} strokeWidth={0.9} />
          <path d="M111,66 h10" stroke={INK} strokeWidth={0.9} />
          {line(3, "M124,64 h12", INK, 1.6)}
          {[0, 1, 2].map((r) =>
            r < results ? <path key={r} d={`M${110 - r},${76 + r * 5} h${22 - r * 3}`} stroke={SAGE_DEEP} strokeWidth={2} strokeLinecap="round" /> : null,
          )}
        </>
      );
      return { pose, props, front: true };
    }
    case "read": {
      const flip = (t % 2.4) / 2.4;
      const pose = { ...REST, look: 0.8, arm: 15, bob: Math.sin(t * 2) * 0.8 };
      const pageX = 112 - Math.sin(flip * Math.PI) * 14;
      const props = (
        <>
          <path d={`M100,${52 + w(1)} L112,${58} L112,${82} L100,${76 + w(2)} Z`} fill="#FFFDF7" stroke={INK} strokeWidth={2} strokeLinejoin="round" />
          <path d={`M112,58 L124,${52 + w(3)} L124,${76 + w(4)} L112,82 Z`} fill="#FFFDF7" stroke={INK} strokeWidth={2} strokeLinejoin="round" />
          {flip > 0.7 && <path d={`M112,58 L${pageX},${54} L${pageX},${78} L112,82 Z`} fill={JASMINE} stroke={INK} strokeWidth={1.4} />}
          {line(5, "M103,62 l6,3 M103,67 l6,3 M115,63 l6,-3 M115,68 l6,-3", INK, 1)}
        </>
      );
      return { pose, props, front: true };
    }
    case "build": {
      // Making a card, a deck, a page: coloured blocks dropped onto a stack
      // one after another, the flipper reaching for each; then a fresh stack.
      const cycle = 5;
      const p = (t % cycle) / cycle;
      const placed = Math.min(4, Math.floor(p * 5));
      const drop = (p * 5) % 1;
      const colours = [JASMINE, TANGERINE, WISTERIA, SAGE_LIGHT];
      const block = (i: number, y: number, k: number) => (
        <rect key={i} x={104 + w(k, 0.4)} y={y} width={26} height={12} rx={2} fill={colours[i]} stroke={INK} strokeWidth={2} />
      );
      const pose = { ...REST, look: 0.8, arm: placed < 4 ? 70 - drop * 55 : 15, bob: Math.sin(t * 2) * 0.6 };
      const props = (
        <>
          {Array.from({ length: placed }, (_, i) => block(i, 88 - i * 12, i * 3))}
          {placed < 4 && block(placed, 88 - placed * 12 - (1 - drop) * 22, 20)}
        </>
      );
      return { pose, props, front: true };
    }
    case "write": {
      const s = (t * 0.8) % 1;
      const len = s * 30;
      const pose = { ...REST, look: 0.7, arm: 8 + Math.sin(t * Math.PI * 6) * 6 };
      const props = (
        <>
          <rect x={98 + w(1)} y={76} width={40} height={26} rx={2} fill="#FFFDF7" stroke={INK} strokeWidth={2} transform="rotate(-6 118 89)" />
          {line(2, `M104,${86} q${len / 4},-3 ${len / 2},0 t${len / 2},0`, INK, 1.4)}
          <g transform={`translate(${len * 0.9} ${Math.sin(t * Math.PI * 6) * 1.5}) rotate(35 104 84)`}>
            <rect x={100} y={56} width={7} height={28} fill={JASMINE} stroke={INK} strokeWidth={1.6} />
            <path d="M100,84 L103.5,92 L107,84 Z" fill="#E9CFA3" stroke={INK} strokeWidth={1.4} strokeLinejoin="round" />
          </g>
        </>
      );
      return { pose, props, front: true };
    }
  }
}

// `quiet`: the caller shows its own words (a card being built names itself),
// so the turtle adds no second status for screen readers.
export default function TurtleWorking({ scene: wanted, label, quiet = false }: { scene: TurtleScene; label: string; quiet?: boolean }) {
  const frame = useFrame();
  // A sport while it thinks: a random place in the line-up, then the next one
  // every SPORT_SECONDS on a long wait.
  const [firstSport] = useState(() => Math.floor(Math.random() * SPORTS.length));
  const sport = SPORTS[(firstSport + Math.floor(frame / (FPS * SPORT_SECONDS))) % SPORTS.length];
  const { pose, props, front, shift } = scene(wanted === "sport" ? sport : wanted, frame);
  return (
    <div className="flex items-center" role={quiet ? undefined : "status"} aria-live={quiet ? undefined : "polite"}>
      <svg width={78} height={50} viewBox="-16 -22 160 136" aria-hidden="true">
        <g transform={`translate(${shift ?? 0} 0)`}>
          {!front && props}
          <Turtle frame={frame} pose={pose} />
        </g>
        {front && props}
      </svg>
      {/* The words, for screen readers (and the test robot); the turtle says it on screen. */}
      {!quiet && <span className="gc-shimmer sr-only">{label}</span>}
    </div>
  );
}
