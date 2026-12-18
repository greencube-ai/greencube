import type { ReactNode } from "react";
import { firstTryCards, type FirstTryKind } from "../../lib/firstTry";

// Three big cards under the box on the home screen, with a drawing of what each
// makes (design 05). Clicking one puts its prompt in the box; nothing is sent
// until they press Enter. Shown only until the first message.
export default function FirstTryCards({ onPick }: { onPick: (prompt: string) => void }) {
  return (
    <div className="mt-4 grid w-full max-w-[780px] grid-cols-3 gap-3.5 animate-fade-up">
      {firstTryCards().map((card) => (
        <button
          key={card.kind}
          type="button"
          onClick={() => onPick(card.prompt)}
          className="cursor-pointer overflow-hidden rounded-[20px] border border-[var(--border)] bg-[var(--surface-card)] p-0 text-left shadow-[var(--shadow-sm)] transition-spring hover:-translate-y-[3px] hover:shadow-[var(--shadow-md)]"
        >
          <div
            className="grid h-[118px] place-items-center overflow-hidden"
            style={{ background: `color-mix(in srgb, ${card.color} 22%, var(--surface-card))` }}
          >
            {ART[card.kind]}
          </div>
          <div className="px-3.5 pb-3.5 pt-3">
            <h4 className="m-0 text-[17px] leading-tight text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
              {card.title}
            </h4>
            <p className="mt-1.5 text-[12.5px] leading-snug text-ink-soft">“{card.prompt}”</p>
          </div>
        </button>
      ))}
    </div>
  );
}

// Drawings of what each card makes. Pictures, not text to read: the words on
// them are decoration and stay as drawn.
const ART: Record<FirstTryKind, ReactNode> = {
  deck: (
    <svg width="196" height="106" viewBox="0 0 196 106" aria-hidden="true">
      <rect x="46" y="20" width="120" height="72" rx="5" fill="#F3E3D8" stroke="#3A3936" strokeWidth="1.6" transform="rotate(4 106 56)" />
      <rect x="30" y="12" width="124" height="76" rx="5" fill="#1F1B16" stroke="#3A3936" strokeWidth="2" />
      <rect x="42" y="24" width="44" height="6" rx="3" fill="#FAE289" />
      <rect x="42" y="38" width="62" height="8" rx="4" fill="#FFFDF7" />
      <rect x="42" y="52" width="50" height="8" rx="4" fill="#FFFDF7" />
      <g transform="translate(112 54)">
        <rect x="0" y="6" width="34" height="20" rx="9" fill="#8EABE1" stroke="#FFFDF7" strokeWidth="1.6" />
        <path d="M8 16 h8 M12 12 v8" stroke="#1F1B16" strokeWidth="2.2" strokeLinecap="round" />
        <circle cx="25" cy="13" r="2.2" fill="#FA9F75" />
        <circle cx="28" cy="19" r="2.2" fill="#FAE289" />
      </g>
      <path d="M42 74 h40" stroke="#FA9F75" strokeWidth="3" strokeLinecap="round" />
    </svg>
  ),
  cards: (
    <svg width="196" height="106" viewBox="0 0 196 106" aria-hidden="true">
      <rect x="74" y="16" width="90" height="62" rx="7" fill="#FBEFC0" stroke="#3A3936" strokeWidth="1.6" transform="rotate(9 119 47)" />
      <rect x="34" y="18" width="96" height="66" rx="7" fill="#FFFDF7" stroke="#3A3936" strokeWidth="2" />
      <circle cx="62" cy="50" r="13" fill="#FAE289" stroke="#3A3936" strokeWidth="1.8" />
      <ellipse cx="62" cy="50" rx="23" ry="6" fill="none" stroke="#8A6B1C" strokeWidth="2" transform="rotate(-15 62 50)" />
      <rect x="90" y="38" width="30" height="7" rx="3.5" fill="#1F1B16" opacity=".8" />
      <path d="M90 56 h30 M90 63 h24" stroke="#BDB6A8" strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  ),
  drawing: (
    <svg width="196" height="106" viewBox="-20 0 196 106" stroke="#3A3936" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">
      <path d="M8 96 L70 40 L84 40 L150 96 Z" fill="#C9B79A" />
      <path d="M74 40 L76 96 M80 40 L80 96" stroke="#A8492A" strokeWidth="3" />
      <ellipse cx="78" cy="98" rx="30" ry="6" fill="#FA9F75" />
      <path d="M70 40 C66 30 58 28 52 22 C60 20 66 12 76 14 C82 6 94 8 96 16 C106 14 112 22 106 28 C100 34 90 32 84 40" fill="#E5DFD4" />
      <path d="M84 44 C92 52 96 60 104 64" stroke="#A8492A" strokeWidth="3" fill="none" />
    </svg>
  ),
};
