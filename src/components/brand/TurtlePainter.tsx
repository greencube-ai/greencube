// The turtle at work on a picture (design 08, redrawn 2026-11-11 with Hector:
// "give it an apron with paint splashes, make the brush more brush-like").
// The runner's turtle, standing, in a beret and a splashed apron with a spare
// brush in the pocket, dabbing with a real brush (wooden handle, metal band,
// bristles with paint on the tip). Decorative only; the progress is in text.

const INK = "#3A3936";

export default function TurtlePainter({ width = 120 }: { width?: number }) {
  return (
    <svg width={width} viewBox="-16 -22 190 140" aria-hidden="true" className="block overflow-visible">
      <g stroke={INK} strokeWidth={2.3} strokeLinejoin="round">
        <ellipse cx="40" cy="91" rx="12" ry="8" fill="#AFCB7C" />
        <ellipse cx="80" cy="92" rx="12" ry="8" fill="#AFCB7C" />
        <g transform="rotate(15 40 64)">
          <ellipse cx="40" cy="64" rx="15" ry="27" fill="#6F8B52" />
          <ellipse cx="42" cy="64" rx="10" ry="20" fill="#8EA674" strokeWidth={1.8} />
        </g>
        <ellipse cx="68" cy="69" rx="24" ry="22" fill="#AFCB7C" />
        {/* Apron: the waist tie, the bib, the pocket with a spare brush. */}
        <path d="M59 76 L45 73" strokeWidth={2} />
        <path d="M45 73 l-4 -4 M45 73 l-5 2" strokeWidth={1.8} strokeLinecap="round" />
        <path d="M61 58 L87 58 L91 89 Q74 97 57 89 Z" fill="#FFFDF7" strokeWidth={2} />
        <path d="M70 79 h13 v8 q-6.5 2.5 -13 0 Z" fill="#F4ECD6" strokeWidth={1.6} />
        <path d="M74 79 L72 69" strokeWidth={2.2} stroke="#C99A62" />
        <path d="M72 69 L71.4 66" strokeWidth={2.6} stroke="#8EABE1" />
      </g>
      {/* Paint splashes on the apron, and one drip. */}
      <circle cx="66" cy="66" r="2.6" fill="#FA9F75" />
      <circle cx="69.5" cy="63.2" r="1.1" fill="#FA9F75" />
      <circle cx="83" cy="70" r="2.2" fill="#8EABE1" />
      <circle cx="85.6" cy="73.4" r="0.9" fill="#8EABE1" />
      <circle cx="63" cy="84" r="2" fill="#FAE289" />
      <path d="M78 62 c2 -1 4 1 3 3 c-1 2 -4 1 -3 -3z" fill="#E58FB0" />
      <path d="M66 68.6 q0.6 3 0 5" stroke="#FA9F75" strokeWidth={1.6} fill="none" strokeLinecap="round" />
      <g className="gc-brush">
        <ellipse cx="96" cy="56" rx="6.5" ry="12" fill="#AFCB7C" stroke={INK} strokeWidth={2.3} transform="rotate(-70 92 60)" />
        <g transform="translate(101 56) rotate(-38)" stroke={INK} strokeWidth={1.8} strokeLinejoin="round">
          <rect x="0" y="-2.2" width="22" height="4.4" rx="2" fill="#C99A62" />
          <rect x="21" y="-2.9" width="6" height="5.8" rx="0.8" fill="#C9CCD1" />
          <path d="M27 -2.9 C33 -4 37 -2.2 41 0 C37 2.2 33 4 27 2.9 Z" fill="#6B4A32" />
          <path d="M35 -2 C37.5 -1.2 39.5 -0.5 41 0 C39.5 0.5 37.5 1.2 35 2 Z" fill="#FA9F75" strokeWidth={1.2} />
        </g>
      </g>
      <g stroke={INK} strokeWidth={2.3}>
        <ellipse cx="80" cy="37" rx="25" ry="25" fill="#AFCB7C" />
        <path d="M58 19 q22 -18 44 0 q-22 5 -44 0 z" fill="#8EABE1" />
        <path d="M80 9 l1 -4" strokeWidth={2.2} strokeLinecap="round" />
      </g>
      <circle cx="91" cy="34" r="3.4" fill={INK} />
      <circle cx="103.5" cy="33.5" r="2.5" fill={INK} />
      <path d="M93,46 q4,3 8,0" fill="none" stroke={INK} strokeWidth={2} strokeLinecap="round" />
      <circle cx="99" cy="26" r="1.6" fill="#FA9F75" />
    </svg>
  );
}
