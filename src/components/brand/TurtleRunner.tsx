// The turtle running along a progress line (design 02, approved 2026-11-08):
// leaning in, legs and flipper going, speed lines behind, feet on the line.
// It runs, it never hops. Used by setup's download and the update card.

const INK = "#3A3936";
const SKIN = "#AFCB7C";

export default function TurtleRunner({ width = 66, running = true }: { width?: number; running?: boolean }) {
  return (
    <svg
      width={width}
      viewBox="-30 -22 174 136"
      aria-hidden="true"
      className={running ? "gc-runner gc-runner-go" : "gc-runner"}
      style={{ overflow: "visible" }}
    >
      <g stroke={INK} strokeWidth="2.4" strokeLinecap="round">
        <path className="gc-runner-sp" d="M-4,58 h-16" />
        <path className="gc-runner-sp" d="M0,72 h-22" />
        <path className="gc-runner-sp" d="M-6,86 h-14" />
      </g>
      <g className="gc-runner-body">
        <g transform="rotate(6 62 99)" stroke={INK} strokeWidth="2.3">
          <ellipse className="gc-runner-legA" cx="40" cy="91" rx="12" ry="8" fill={SKIN} />
          <g transform="rotate(15 40 64)">
            <ellipse cx="40" cy="64" rx="15" ry="27" fill="#6F8B52" />
            <ellipse cx="42" cy="64" rx="10" ry="20" fill="#8EA674" strokeWidth="1.8" />
          </g>
          <ellipse cx="68" cy="69" rx="24" ry="22" fill={SKIN} />
          <ellipse cx="74" cy="73" rx="13" ry="15" fill="#F4ECD6" strokeWidth="1.8" />
          <ellipse className="gc-runner-legB" cx="80" cy="92" rx="12" ry="8" fill={SKIN} />
          <ellipse className="gc-runner-arm" cx="92" cy="66" rx="6.5" ry="11" fill={SKIN} />
          <ellipse cx="80" cy="37" rx="25" ry="25" fill={SKIN} />
          <circle cx="91" cy="34" r="3.4" fill={INK} stroke="none" />
          <circle cx="103.5" cy="33.5" r="2.5" fill={INK} stroke="none" />
          <circle cx="92.2" cy="32.8" r="1" fill="#fff" stroke="none" />
          <ellipse cx="95" cy="43" rx="4.5" ry="2.6" fill="#FA9F75" opacity=".55" stroke="none" />
          <path d="M92,47 q3,2.2 6,0" fill="none" strokeWidth="2" strokeLinecap="round" />
        </g>
      </g>
    </svg>
  );
}
