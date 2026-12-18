import { t } from "../i18n";

// How much a file changed: "+246" in green, "−124" in red.
//
// Shown after every build, in Vibecoder and in Developer, so a finished task
// says how much work it actually did instead of only naming the files it
// touched. Counted by the engine as lines added and lines removed against what
// was there before; a brand-new file is all additions.
//
// A zero side is left out rather than shown as "+0", which reads as a mistake.
export default function ChangeCount({
  added,
  removed,
  className = "",
}: {
  added: number;
  removed: number;
  className?: string;
}) {
  if (added <= 0 && removed <= 0) return null;
  return (
    <span
      className={`inline-flex items-center gap-1.5 font-mono text-[12.5px] font-semibold tabular-nums ${className}`}
      aria-label={t("{added} lines added, {removed} lines removed", { added, removed })}
    >
      {/* Green and red on purpose: this is the one place in GreenCube that
          borrows the convention every code tool uses, because it is read at a
          glance and nobody has to learn it. The palette's own "success" is a
          deep gold, which would read as a warning here. */}
      {added > 0 && <span style={{ color: "#2F7D4F" }}>+{added}</span>}
      {removed > 0 && <span style={{ color: "var(--danger)" }}>−{removed}</span>}
    </span>
  );
}
