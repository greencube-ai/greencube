import { t } from "../i18n";

// Offline / Online, top right of the chat (design 05, approved 2026-11-08): a
// pill with the word and a real switch, so it reads as a setting you can flip
// rather than a status dot. One app-wide setting: chat and Code show the same
// switch, so flipping it in one is true in both.

export default function OnlineModeToggle({
  enabled,
  available,
  busy,
  onToggle,
}: {
  enabled: boolean;
  available: boolean;
  busy: boolean;
  onToggle: () => void;
}) {
  const active = available && enabled;
  const label = busy ? t("Updating…") : active ? t("Online") : t("Offline");
  // Greyed out used to come with no reason at all.
  const title = !available
    ? t("Online isn't available right now. GreenCube works offline as usual.")
    : active
      ? t("Online: GreenCube can look things up on the web. Turn it off to stay fully on this PC.")
      : t("Offline: everything stays on this PC. Turn it on for today's news, prices or weather.");

  return (
    <button
      type="button"
      role="switch"
      aria-checked={active}
      disabled={!available || busy}
      onClick={onToggle}
      title={title}
      className="inline-flex cursor-pointer items-center gap-2 rounded-full border border-[var(--border)] bg-[var(--surface-card)] py-[5px] pl-3 pr-2.5 text-[12.5px] text-ink-soft shadow-[var(--shadow-xs)] transition-colors hover:text-ink disabled:cursor-default disabled:opacity-60"
    >
      <span>{label}</span>
      <span
        aria-hidden="true"
        className="relative block h-[17px] w-[30px] rounded-full transition-colors"
        style={{ background: active ? "var(--m-sage)" : "var(--border)" }}
      >
        <span
          className="absolute top-[2px] block h-[13px] w-[13px] rounded-full bg-white shadow-[0_1px_2px_rgba(0,0,0,.2)] transition-[left] duration-200"
          style={{ left: active ? 15 : 2 }}
        />
      </span>
    </button>
  );
}
