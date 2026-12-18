// The turtle asleep, with Zs drifting up (design 05, approved 2026-11-08): the
// first answer after GreenCube opens has to wake the engine first, the slowest
// wait there is, and it should look like waking up, not like being stuck.
// Just sleeping: no pillow, no surprised jump when the answer starts.

const INK = "#3A3936";
const SKIN = "#AFCB7C";

export default function TurtleSleeping({ width = 78 }: { width?: number }) {
  return (
    <span className="relative inline-block" style={{ width }}>
      <svg width={width} viewBox="-16 -22 160 136" aria-hidden="true">
        <g stroke={INK} strokeWidth="2.3">
          <ellipse cx="40" cy="91" rx="12" ry="8" fill={SKIN} />
          <ellipse cx="80" cy="92" rx="12" ry="8" fill={SKIN} />
          <g transform="rotate(15 40 64)">
            <ellipse cx="40" cy="64" rx="15" ry="27" fill="#6F8B52" />
            <ellipse cx="42" cy="64" rx="10" ry="20" fill="#8EA674" strokeWidth="1.8" />
          </g>
          <ellipse cx="68" cy="69" rx="24" ry="22" fill={SKIN} />
          <ellipse cx="74" cy="73" rx="13" ry="15" fill="#F4ECD6" strokeWidth="1.8" />
          <g transform="rotate(-20 86 62)">
            <ellipse cx="92" cy="66" rx="6.5" ry="11" fill={SKIN} />
          </g>
        </g>
        <g className="gc-sleep-head" transform="rotate(14 68 69)">
          <ellipse cx="80" cy="37" rx="25" ry="25" fill={SKIN} stroke={INK} strokeWidth="2.3" />
          <path d="M85,35 q4,3 8,0" fill="none" stroke={INK} strokeWidth="2.3" strokeLinecap="round" />
          <path d="M98,34 q3,2.5 6,0" fill="none" stroke={INK} strokeWidth="2.3" strokeLinecap="round" />
          <ellipse cx="95" cy="43" rx="4.5" ry="2.6" fill="#FA9F75" opacity=".55" />
          <path d="M92,47 q3,2.2 6,0" fill="none" stroke={INK} strokeWidth="2" strokeLinecap="round" />
        </g>
      </svg>
      <span className="gc-z" aria-hidden="true">z</span>
      <span className="gc-z gc-z-b" aria-hidden="true">z</span>
      <span className="gc-z gc-z-c" aria-hidden="true">z</span>
    </span>
  );
}
