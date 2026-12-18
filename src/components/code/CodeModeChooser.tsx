import { Code2, Sparkles } from "lucide-react";
import type { CodeMode } from "../../lib/sections";
import { t, msg } from "../../i18n";

// Asked the first time someone opens Code — not at startup. Half of GreenCube's
// people only ever chat and read PDFs; asking them "vibecoder or developer?"
// before they have done anything would be a question about nothing. On Code it
// is the obvious question. The one line under each name is for everyone who has
// never heard the word "vibecoder".

const OPTIONS: Array<{
  mode: CodeMode;
  name: string;
  line: string;
  detail: string;
  icon: typeof Code2;
}> = [
  {
    mode: "vibecoder",
    name: "Vibecoder",
    line: msg("Describe it, GreenCube builds it."),
    detail: msg("One conversation. Watch it code, then open what it made."),
    icon: Sparkles,
  },
  {
    mode: "developer",
    name: "Developer",
    line: msg("Your code, your editor, AI alongside."),
    detail: msg("Files, editor, terminal, and changes you accept one by one."),
    icon: Code2,
  },
];

export default function CodeModeChooser({ onChoose }: { onChoose: (mode: CodeMode) => void }) {
  return (
    <div className="flex h-full flex-col items-center justify-center bg-cream px-6">
      <div className="w-full max-w-[640px]">
        <h1
          className="text-center text-[32px] text-ink"
          style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
        >
          {t("How do you want to code?")}
        </h1>
        <p className="mt-1.5 text-center text-[13.5px] text-ink-soft">
          {t("You can switch any time in Settings.")}
        </p>

        <div className="mt-8 grid grid-cols-1 gap-3 sm:grid-cols-2">
          {OPTIONS.map(({ mode, name, line, detail, icon: Icon }) => (
            <button
              key={mode}
              type="button"
              onClick={() => onChoose(mode)}
              className="group flex cursor-pointer flex-col items-start rounded-[var(--radius-2xl)] border border-[var(--border)] bg-[var(--surface-card)] p-5 text-left shadow-[var(--shadow-xs)] transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--accent)] hover:shadow-[var(--shadow-md)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] active:translate-y-0"
            >
              <span className="flex h-10 w-10 items-center justify-center rounded-xl bg-[var(--accent-tint)] text-[var(--accent-ink)] transition-colors duration-base group-hover:bg-[var(--accent-tint-strong)]">
                <Icon size={19} strokeWidth={1.9} />
              </span>
              <span
                className="mt-4 text-[22px] text-ink"
                style={{ fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" }}
              >
                {name}
              </span>
              <span className="mt-0.5 text-[14px] font-medium text-ink">{t(line)}</span>
              <span className="mt-2 text-[13px] leading-relaxed text-ink-soft">{t(detail)}</span>
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}
