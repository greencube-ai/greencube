import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t, msg } from "../../i18n";
import { RELEASE_FEATURES } from "../../releaseScope";
import { readCodeMode, saveCodeMode, type CodeMode } from "../../lib/sections";
import { Card, Fine, Lead, PageTitle, Problem, Row, Seg, rawError } from "./ui";

// "What it makes": everything about cards, pages, slides, long replies, app
// size and thinking before code, on one page. It used to be spread over
// General, AI and a Code page that held a single switch.

type ArtifactPace = "only_when_asked" | "sometimes" | "often";
type CapabilityChoice = "auto" | "on" | "off";

interface CapabilityState {
  id: string;
  choice: CapabilityChoice;
  /** What Auto works out to on this machine. */
  auto_is_on: boolean;
  /** True when forcing this on here will cost real time. */
  slow_here: boolean;
  /** For a setting whose Auto is a number, that number here ("12 files"). */
  auto_note?: string | null;
}

interface Trouble {
  text: string;
  detail?: string;
}

const PACE_OPTIONS: { value: ArtifactPace; label: string }[] = [
  { value: "only_when_asked", label: msg("Only when I ask") },
  { value: "sometimes", label: msg("Sometimes") },
  { value: "often", label: msg("Often") },
];

const CHOICES: { value: CapabilityChoice; label: string }[] = [
  { value: "auto", label: msg("Auto") },
  { value: "on", label: msg("On") },
  { value: "off", label: msg("Off") },
];

// Off keeps every build small (8 files), On allows the most (48): for the
// person choosing, that is Small and Large.
const BUILD_CHOICES: { value: CapabilityChoice; label: string }[] = [
  { value: "auto", label: msg("Auto") },
  { value: "off", label: msg("Small") },
  { value: "on", label: msg("Large") },
];

const CHAT_CAPABILITIES: { id: string; label: string; sub: string }[] = [
  { id: "slide_decks", label: msg("Slide decks"), sub: "" },
  { id: "web_pages", label: msg("Web pages"), sub: "" },
  { id: "long_replies", label: msg("Finish long replies"), sub: msg("Keep writing when an answer is cut off.") },
];

const SAVE_FAILED = msg("Couldn't save that choice, so the old one stays. Try again.");

export default function MakesPage() {
  const [pace, setPace] = useState<ArtifactPace | null>(null);
  const [caps, setCaps] = useState<CapabilityState[] | null>(null);
  const [thinking, setThinking] = useState<boolean | null>(null);
  const [problem, setProblem] = useState<Trouble | null>(null);
  const [loadProblem, setLoadProblem] = useState<string | null>(null);

  useEffect(() => {
    invoke<ArtifactPace>("get_artifact_pace").then(setPace).catch((error) => setLoadProblem(rawError(error)));
    invoke<CapabilityState[]>("get_capabilities").then(setCaps).catch((error) => setLoadProblem(rawError(error)));
    invoke<boolean>("get_code_thinking").then(setThinking).catch(() => setThinking(false));
  }, []);

  // Each control moves at once, saves behind it, and steps back with the
  // reason if the save fails, rather than showing a choice that was never kept.
  function choosePace(next: ArtifactPace) {
    const previous = pace;
    setPace(next);
    setProblem(null);
    invoke("set_artifact_pace", { pace: next }).catch((error) => {
      setPace(previous);
      setProblem({ text: t(SAVE_FAILED), detail: rawError(error) });
    });
  }

  function chooseCap(id: string, choice: CapabilityChoice) {
    const previous = caps;
    setCaps((current) => (current ?? []).map((cap) => (cap.id === id ? { ...cap, choice } : cap)));
    setProblem(null);
    invoke("set_capability", { id, choice }).catch((error) => {
      setCaps(previous);
      setProblem({ text: t(SAVE_FAILED), detail: rawError(error) });
    });
  }

  function chooseThinking(on: boolean) {
    const previous = thinking;
    setThinking(on);
    setProblem(null);
    invoke("set_code_thinking", { on }).catch((error) => {
      setThinking(previous);
      setProblem({ text: t(SAVE_FAILED), detail: rawError(error) });
    });
  }

  const cap = (id: string) => caps?.find((c) => c.id === id) ?? null;
  const autoSays = (c: CapabilityState) =>
    c.choice === "auto"
      ? c.auto_is_on
        ? t("Auto: on for this PC.")
        : t("Auto: off for this PC.")
      : c.choice === "on" && c.slow_here
        ? t("Your computer is slower than this usually needs. It will work — expect to wait minutes rather than seconds.")
        : "";

  const builds = cap("big_builds");
  const buildFiles = builds?.auto_note?.match(/\d+/)?.[0] ?? null;

  return (
    <>
      <PageTitle>{t("What it makes")}</PageTitle>
      <Lead>{t("Cards, slides and apps take longer than a reply. Choose how much it does on its own.")}</Lead>

      <Card>
        <Row label={t("Flashcards, quizzes and tables")} sub={t("Whether it makes them without being asked.")}>
          <Seg
            label={t("Flashcards, quizzes and tables")}
            options={PACE_OPTIONS.map((o) => ({ value: o.value, label: t(o.label) }))}
            value={pace}
            disabled={pace === null}
            onChange={choosePace}
          />
        </Row>
        {CHAT_CAPABILITIES.map((entry) => {
          const c = cap(entry.id);
          if (!c) return null;
          const note = autoSays(c);
          const sub = [entry.sub ? t(entry.sub) : "", note].filter(Boolean).join(" ");
          return (
            <Row key={entry.id} label={t(entry.label)} sub={sub || undefined}>
              <Seg
                label={t(entry.label)}
                options={CHOICES.map((o) => ({ value: o.value, label: t(o.label) }))}
                value={c.choice}
                onChange={(choice) => chooseCap(entry.id, choice)}
              />
            </Row>
          );
        })}
      </Card>

      <Card>
        <div className="mb-1 text-[14px] font-semibold text-ink">{t("In the Code tab")}</div>
        <div>
          <Row label={t("Plan before writing")} sub={t("Takes longer, helps with bigger apps. Only some engines can.")}>
            <Seg
              label={t("Plan before writing")}
              options={[
                { value: false, label: t("Quick") },
                { value: true, label: t("Think it through") },
              ]}
              value={thinking}
              disabled={thinking === null}
              onChange={chooseThinking}
            />
          </Row>
          {builds && (
            <Row
              label={t("Biggest app it builds")}
              sub={
                t("Bigger apps take much longer on this PC.") +
                (buildFiles ? " " + t("Auto picks {count} files here.", { count: buildFiles }) : "") +
                (builds.choice === "on" && builds.slow_here ? " " + t("Expect to wait a long time for big ones.") : "")
              }
            >
              <Seg
                label={t("Biggest app it builds")}
                options={BUILD_CHOICES.map((o) => ({ value: o.value, label: t(o.label) }))}
                value={builds.choice}
                onChange={(choice) => chooseCap("big_builds", choice)}
              />
            </Row>
          )}
          {RELEASE_FEATURES.workbenchAgents && RELEASE_FEATURES.developerCode && <CodeModeRow />}
        </div>
      </Card>

      {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
      {loadProblem && (
        <Problem detail={loadProblem}>{t("Couldn't read some of these settings. They still work as before. Open Settings again to retry.")}</Problem>
      )}

      <Fine className="mt-3">{t("“Auto” means GreenCube decides from what this PC can do quickly.")}</Fine>
    </>
  );
}

// Only in builds that ship Developer mode (RELEASE_FEATURES.developerCode).
function CodeModeRow() {
  const [mode, setMode] = useState<CodeMode | null>(readCodeMode);
  return (
    <Row
      label={t("How you code")}
      sub={
        mode === "developer"
          ? t("Your code, your editor, AI alongside.")
          : mode === "vibecoder"
            ? t("Describe it, GreenCube builds it.")
            : t("Not chosen yet. Code will ask the first time you open it.")
      }
    >
      <Seg
        label={t("How you code")}
        options={[
          { value: "vibecoder" as CodeMode, label: "Vibecoder" },
          { value: "developer" as CodeMode, label: "Developer" },
        ]}
        value={mode}
        onChange={(next) => {
          saveCodeMode(next);
          setMode(next);
        }}
      />
    </Row>
  );
}
