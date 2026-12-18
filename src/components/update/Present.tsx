// The update, drawn as a present (design 11, approved 2026-11-09): wrapped while
// it's offered, shaking now and then while it downloads, and the lid popping off
// with sparkles when it's ready. Same pencil look as the turtle.

const INK = "#3A3936";

export default function Present({
  width = 96,
  open = false,
  shaking = false,
}: {
  width?: number;
  open?: boolean;
  shaking?: boolean;
}) {
  const lid = (
    <>
      <rect x="10" y="34" width="80" height="14" rx="2" fill="#FA9F75" />
      <rect x="44" y="34" width="12" height="14" fill="#8EABE1" />
      <path
        className={shaking ? "gc-gift-bow" : undefined}
        d="M50 34 C38 14 24 22 36 32 Z M50 34 C62 14 76 22 64 32 Z"
        fill="#8EABE1"
      />
    </>
  );
  return (
    <svg
      width={width}
      // The open box leaves room above for the lifted lid and the sparkles.
      viewBox={open ? "-8 -30 116 126" : "0 8 100 88"}
      aria-hidden="true"
      style={{ overflow: "visible" }}
    >
      <g className={shaking ? "gc-gift-shake" : undefined}>
        <g stroke={INK} strokeWidth="2.2" strokeLinejoin="round">
          {open && <rect x="10" y="44" width="80" height="6" rx="1" fill="#E9CF6E" />}
          <rect x="16" y="48" width="68" height="44" rx="2" fill="#FAE289" />
          <rect x="44" y="48" width="12" height="44" fill="#8EABE1" />
          {open ? <g className="gc-gift-lid">{lid}</g> : lid}
        </g>
        {open && <Sparkles />}
      </g>
    </svg>
  );
}

function Sparkles() {
  const colors = ["#FA9F75", "#8EABE1", "#8EA674", "#FAE289"];
  return (
    <g className="gc-gift-sparks">
      {Array.from({ length: 9 }, (_, i) => {
        const angle = ((-160 + i * 17.5) * Math.PI) / 180;
        const r = 22 + (i % 3) * 7;
        const x = 50 + Math.cos(angle) * r;
        const y = 40 + Math.sin(angle) * r;
        return (
          <path
            key={i}
            d={`M${x.toFixed(1)} ${y.toFixed(1)} l${(Math.cos(angle) * 7).toFixed(1)} ${(Math.sin(angle) * 7).toFixed(1)}`}
            stroke={colors[i % 4]}
            strokeWidth="3"
            strokeLinecap="round"
          />
        );
      })}
    </g>
  );
}
