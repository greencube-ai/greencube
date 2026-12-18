import { useEffect, useState, type ReactNode } from "react";
import { invoke } from "@tauri-apps/api/core";
import { getVersion } from "@tauri-apps/api/app";
import { t, tr } from "../../i18n";
import TurtleMood from "../brand/TurtleMood";
import Present from "./Present";
import { hasSeenTour } from "../OnboardingTour";
import { WATER_ML_PER_ANSWER, WaterBadge, countedTheOldWay, levelFor, rememberLevel, useWaterSaved } from "../home/WaterGame";

// The big update's welcome back (design 11, approved 2026-11-09): everyone who
// already used GreenCube walks through the new first run once, with nothing to
// download: a welcome, a note from Hector, their real water as the new game,
// then the 3-step tour and the new home. "Skip, take me to my chats" is always
// there and nothing is lost by skipping. Once per install, not per version.

const DONE_KEY = "greencube.welcomeBack.2026-11";
// The What's new card reads this; the walk replaces it for this version.
const WHATS_NEW_SEEN_KEY = "greencube.whatsNew.lastSeenVersion";

function doneAlready(): boolean {
  try {
    return localStorage.getItem(DONE_KEY) === "1";
  } catch {
    return true;
  }
}

function markDone(): void {
  try {
    localStorage.setItem(DONE_KEY, "1");
  } catch {
    /* storage unavailable: it may show once more */
  }
  void getVersion()
    .then((version) => {
      try {
        localStorage.setItem(WHATS_NEW_SEEN_KEY, version);
      } catch {
        /* nothing to do */
      }
    })
    .catch(() => {});
}

/** Should the welcome back show on this launch? A fresh install never sees it
 *  (it gets the real first run), and is marked so it never does later. */
export async function welcomeBackDue(): Promise<boolean> {
  if (doneAlready()) return false;
  const usedBefore = await hasSeenTour();
  if (!usedBefore) {
    markDone();
    return false;
  }
  return true;
}

type Step = "hello" | "note" | "water" | "next";

export default function WelcomeBack({ onTour, onSkip }: { onTour: () => void; onSkip: () => void }) {
  const [step, setStep] = useState<Step>("hello");
  const [name, setName] = useState("");
  const saved = useWaterSaved();
  const litres = saved?.litres ?? null;

  useEffect(() => {
    invoke<string>("get_user_display_name")
      .then((value) => setName(value?.trim() ?? ""))
      .catch(() => {});
  }, []);

  const level = litres !== null ? levelFor(litres) : -1;
  const steps: Step[] = level >= 0 ? ["hello", "note", "water", "next"] : ["hello", "note", "next"];
  const index = steps.indexOf(step);
  const forward = () => setStep(steps[Math.min(index + 1, steps.length - 1)]);

  function skip() {
    if (level >= 0) rememberLevel(level);
    markDone();
    onSkip();
  }

  function finish() {
    if (level >= 0) rememberLevel(level);
    markDone();
    onTour();
  }

  return (
    <div className="fixed inset-0 z-[85] flex flex-col items-center bg-cream px-10 py-[26px]">
      <div className="gc-grain" aria-hidden="true" />
      <div className="relative z-[1] flex w-full items-center justify-between text-[12.5px] text-ink-soft">
        <div className="flex gap-1.5" aria-hidden="true">
          {steps.map((s, i) => (
            <i key={s} className={"block h-1 w-[22px] rounded " + (i <= index ? "bg-[var(--m-sage)]" : "bg-[var(--border)]")} />
          ))}
        </div>
        <button type="button" onClick={skip} className="cursor-pointer border-0 bg-transparent p-0 text-[12.5px] text-ink-soft underline underline-offset-[3px]">
          {t("Skip, take me to my chats")}
        </button>
      </div>

      <div key={step} className="relative z-[1] flex max-w-[620px] flex-1 flex-col items-center justify-center text-center animate-fade-up">
        {step === "hello" && (
          <>
            <div className="flex items-end justify-center">
              <TurtleMood mood="cheer" width={150} />
              <div className="-ml-10">
                <Present width={120} open />
              </div>
            </div>
            <Title>
              {name
                ? tr("Welcome to the new GreenCube, {name}.", { name: <em className="text-[var(--m-sage-deep)]">{name}</em> })
                : t("Welcome to the new GreenCube.")}
            </Title>
            <Lede>{t("Same chats, same engine, lots of new things. Want a one-minute look around?")}</Lede>
            <Buttons>
              <Primary onClick={forward}>{t("Show me")}</Primary>
              <Secondary onClick={skip}>{t("Skip, take me to my chats")}</Secondary>
            </Buttons>
          </>
        )}

        {step === "note" && (
          <>
            <div
              className="max-w-[560px] rounded-[18px] border border-[var(--border)] bg-[var(--surface-card)] px-[26px] py-[22px] text-left text-[16.5px] leading-relaxed text-[#2b2925] shadow-[var(--shadow-sm)]"
              style={{ fontFamily: "var(--serif)" }}
            >
              {t("I wanted an AI I could own, so I built one. GreenCube runs on your PC: your chats stay on it, it works without internet, and there's no limit on how much you use it. You pay once, and it's yours.")}
              <br />
              <br />
              {t("You were here before this version existed, and a lot of what's new comes from people like you using it every day. Thank you.")}
              <div className="mt-3.5 text-[17px] font-medium text-ink-rich">
                Hector
                <span className="mt-px block text-[12.5px] font-normal text-ink-soft" style={{ fontFamily: "var(--sans)" }}>
                  {t("Co-founder of GreenCube")}
                </span>
              </div>
            </div>
            <Buttons>
              <Primary onClick={forward}>{t("Next")}</Primary>
            </Buttons>
          </>
        )}

        {step === "water" && litres !== null && level >= 0 && (
          <>
            <div className="text-[10.5px] font-semibold uppercase tracking-[.08em]" style={{ color: "#5E8FC0" }}>
              {t("New: your water grows")}
            </div>
            <Title small>{t("Here's what you've saved so far")}</Title>
            <div className="mt-4 w-full">
              <WaterBadge level={level} answers={saved?.answers ?? 0} onDone={forward} />
            </div>
            {countedTheOldWay() && (
              <p className="mt-3 text-center text-[12.5px] leading-snug text-ink-soft">
                {t("From now on we count only the data center's own water: about {ml} ml per answer. What you've saved so far stays yours.", { ml: WATER_ML_PER_ANSWER })}
              </p>
            )}
          </>
        )}

        {step === "next" && (
          <>
            <Title small>{t("Last thing: three quick tips")}</Title>
            <Lede>{t("Then you're back in your chats.")}</Lede>
            <Buttons>
              <Primary onClick={finish}>{t("Let's go")}</Primary>
            </Buttons>
          </>
        )}
      </div>
    </div>
  );
}

function Title({ children, small }: { children: ReactNode; small?: boolean }) {
  return (
    <h1
      className={"m-0 mb-2 mt-3 leading-[1.15] text-ink " + (small ? "text-[32px]" : "text-[38px]")}
      style={{ fontFamily: "var(--serif)", fontWeight: 400 }}
    >
      {children}
    </h1>
  );
}

function Lede({ children }: { children: ReactNode }) {
  return <p className="mx-auto max-w-[500px] text-[15px] leading-relaxed text-ink-soft">{children}</p>;
}

function Buttons({ children }: { children: ReactNode }) {
  return <div className="mt-[22px] flex justify-center gap-2">{children}</div>;
}

function Primary({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="cursor-pointer rounded-xl border-0 bg-ink-rich px-5 py-2.5 text-[14px] text-white">
      {children}
    </button>
  );
}

function Secondary({ children, onClick }: { children: ReactNode; onClick: () => void }) {
  return (
    <button type="button" onClick={onClick} className="cursor-pointer rounded-xl border border-[var(--border)] bg-transparent px-4 py-2.5 text-[13.5px] text-ink-soft">
      {children}
    </button>
  );
}
