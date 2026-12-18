// The turtle, standing still, in the mood a screen needs. One drawing for every
// first-run and message screen, so the turtle on the sign-in, the update and the
// warnings is the same animal (same shapes as TurtleWorking).

export type Mood = "wave" | "wait" | "cheer" | "sad" | "calm";

const INK = "#3A3936";
const SKIN = "#AFCB7C";

export default function TurtleMood({ mood, width = 150 }: { mood: Mood; width?: number }) {
  const arm =
    mood === "wave" ? (
      <g className="gc-turtle-wave">
        <ellipse cx="96" cy="50" rx="6.5" ry="13" fill={SKIN} transform="rotate(-150 92 60)" />
      </g>
    ) : mood === "cheer" ? (
      <>
        <ellipse cx="96" cy="44" rx="6.5" ry="13" fill={SKIN} transform="rotate(-170 92 60)" />
        <ellipse cx="50" cy="44" rx="6.5" ry="13" fill={SKIN} transform="rotate(160 54 60)" />
      </>
    ) : (
      <ellipse cx="92" cy="66" rx="6.5" ry="11" fill={SKIN} transform="rotate(-20 86 62)" />
    );
  // Waiting, the turtle looks up and to the side, towards the browser.
  const look = mood === "wait" ? { x: 2, y: -1 } : { x: 0, y: 0 };
  return (
    <svg width={width} viewBox="-16 -30 160 144" aria-hidden="true" style={{ overflow: "visible" }}>
      <g stroke={INK} strokeWidth="2.3">
        <ellipse cx="40" cy="91" rx="12" ry="8" fill={SKIN} />
        <ellipse cx="80" cy="92" rx="12" ry="8" fill={SKIN} />
        <g transform="rotate(15 40 64)">
          <ellipse cx="40" cy="64" rx="15" ry="27" fill="#6F8B52" />
          <ellipse cx="42" cy="64" rx="10" ry="20" fill="#8EA674" strokeWidth="1.8" />
        </g>
        <ellipse cx="68" cy="69" rx="24" ry="22" fill={SKIN} />
        <ellipse cx="74" cy="73" rx="13" ry="15" fill="#F4ECD6" strokeWidth="1.8" />
        {arm}
        <ellipse cx="80" cy="37" rx="25" ry="25" fill={SKIN} />
      </g>
      <g transform={`translate(${look.x} ${look.y})`}>
        <circle cx="89" cy="34" r="3.4" fill={INK} />
        <circle cx="101.5" cy="33.5" r="2.5" fill={INK} />
        <circle cx="90.2" cy="32.8" r="1" fill="#fff" />
      </g>
      <ellipse cx="95" cy="43" rx="4.5" ry="2.6" fill="#FA9F75" opacity=".55" />
      {mood === "cheer" ? (
        <path d="M90,45 q5,6 10,0 z" fill={INK} />
      ) : mood === "sad" ? (
        <path d="M92,49 q3,-2.2 6,0" fill="none" stroke={INK} strokeWidth="2" strokeLinecap="round" />
      ) : (
        <path d="M91,46 q4,3.5 8,0" fill="none" stroke={INK} strokeWidth="2" strokeLinecap="round" />
      )}
      {mood === "cheer" && (
        <g fill="#FAE289" stroke={INK} strokeWidth="1.2">
          <path d="M30 -6 l3 6 6 1 -5 4 1 6 -5 -3 -5 3 1 -6 -5 -4 6 -1z" />
          <path d="M118 0 l2 4 4 .6 -3 3 .7 4 -3.7 -2 -3.7 2 .7 -4 -3 -3 4 -.6z" />
        </g>
      )}
    </svg>
  );
}
