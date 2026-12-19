import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t } from "../../i18n";
import { WATER_LEVELS, WATER_ML_PER_ANSWER, WaterShelf, formatWater, levelFor, useLitresSaved } from "../home/WaterGame";
import { Btn, Card, Fine, Lead, PageTitle, Problem, Row, rawError } from "./ui";

// "Your computer": what GreenCube has to work with, and how fast it runs here,
// so a slow answer reads as a fact about this machine rather than a fault.
// Every number was measured on this computer or read from it; where nothing
// was measured, the page says so instead of inventing a figure.

interface MachineReport {
  total_ram_gb: number;
  gpu_vram_gb: number;
  gpu_count?: number;
  cpu_threads: number;
  engine_name: string;
  running_on: string;
  layers_on_card: number | null;
  layers_total: number | null;
  experts_in_memory: boolean;
  writing_tokens_per_sec: number | null;
  reading_tokens_per_sec: number | null;
  faster_on: string | null;
  measured_at_unix: number | null;
}

/** About 0.75 words per token; nobody thinks in tokens. */
function wordsPerSecond(tokensPerSec: number): string {
  const words = tokensPerSec * 0.75;
  return words >= 10 ? `${Math.round(words)}` : words.toFixed(1);
}

function whenMeasured(unixSeconds: number): string {
  const minutes = Math.floor((Date.now() / 1000 - unixSeconds) / 60);
  if (minutes < 2) return t("Measured just now.");
  if (minutes < 60) return t("Measured {count} minutes ago.", { count: minutes });
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return hours === 1 ? t("Measured 1 hour ago.") : t("Measured {count} hours ago.", { count: hours });
  const days = Math.floor(hours / 24);
  return days === 1 ? t("Measured 1 day ago.") : t("Measured {count} days ago.", { count: days });
}

export default function ComputerPage() {
  const [report, setReport] = useState<MachineReport | null>(null);
  const [readProblem, setReadProblem] = useState<string | null>(null);
  const [measuring, setMeasuring] = useState(false);
  const [testProblem, setTestProblem] = useState<string | null>(null);

  const refresh = useCallback(async () => {
    try {
      setReport(await invoke<MachineReport>("get_machine_report"));
      setReadProblem(null);
    } catch (error) {
      setReadProblem(rawError(error));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function measure() {
    setMeasuring(true);
    setTestProblem(null);
    try {
      await invoke("run_benchmark");
      await refresh();
    } catch (error) {
      setTestProblem(rawError(error));
    } finally {
      setMeasuring(false);
    }
  }

  const hasCard = !!report && report.gpu_vram_gb > 0;
  const split =
    report && report.layers_on_card !== null && report.layers_total !== null && report.layers_total > 0
      ? { onCard: report.layers_on_card, total: report.layers_total }
      : null;
  const onWhat = report?.faster_on
    ? report.faster_on === "processor"
      ? t("on the processor")
      : t("on the graphics card")
    : "";

  return (
    <>
      <PageTitle>{t("Your computer")}</PageTitle>
      <Lead>{t("What GreenCube has to work with, and how fast it runs here.")}</Lead>

      {!report && !readProblem && <Fine>{t("Reading this computer…")}</Fine>}
      {readProblem && (
        <Problem detail={readProblem} action={<Btn onClick={() => void refresh()}>{t("Try again")}</Btn>}>
          {t("Couldn't read this computer. Nothing changed.")}
        </Problem>
      )}

      {report && (
        <>
          <Card>
            <div className="grid grid-cols-3 gap-2.5 max-[560px]:grid-cols-1">
              <Stat tint="var(--m-sage)" amount={18} value={`${report.total_ram_gb} GB`} label={t("Memory (RAM)")} />
              <Stat
                tint="var(--m-jasmine)"
                amount={30}
                value={hasCard ? `${report.gpu_vram_gb} GB` : t("None")}
                label={
                  hasCard
                    ? (report.gpu_count ?? 1) > 1
                      ? t("{count} graphics cards", { count: report.gpu_count ?? 1 })
                      : t("Graphics card")
                    : t("Graphics card it can use")
                }
              />
              {/* Threads, not cores: that is what the system reports, and a
                  number that is not what it says it is would be a lie. */}
              <Stat tint="var(--m-wisteria)" amount={20} value={`${report.cpu_threads}`} label={t("Processor threads")} />
            </div>
          </Card>

          <Card>
            <Row
              label={t("Writes answers at")}
              sub={
                report.writing_tokens_per_sec && report.measured_at_unix
                  ? [
                      t("About {count} words a second", { count: wordsPerSecond(report.writing_tokens_per_sec) }) +
                        (onWhat ? `, ${onWhat}.` : "."),
                      whenMeasured(report.measured_at_unix),
                    ].join(" ")
                  : t("Not measured yet. The test takes about a minute and nothing leaves this PC.")
              }
              below={
                testProblem && (
                  <Problem detail={testProblem}>{t("The test didn't finish. Nothing changed. Try again in a moment.")}</Problem>
                )
              }
            >
              <Btn onClick={() => void measure()} disabled={measuring}>
                {measuring ? t("Measuring…") : report.measured_at_unix ? t("Measure again") : t("Measure now")}
              </Btn>
            </Row>
            {report.reading_tokens_per_sec ? (
              <Row
                label={t("Reads what you paste at")}
                sub={t("About {count} words a second.", { count: wordsPerSecond(report.reading_tokens_per_sec) })}
              />
            ) : null}
            {split && hasCard && split.onCard < split.total && (
              <Row
                label={t("Bigger than your graphics card")}
                sub={
                  report.experts_in_memory
                    ? t("This engine is bigger than your graphics card, so the parts it rarely needs sit in memory instead. That is why a model this size still answers quickly here.")
                    : t("This engine is bigger than your graphics card, so the rest of it runs on your processor. It still works — it is slower than one that fits.")
                }
              />
            )}
            {!hasCard && (
              <Row
                label={t("No graphics card in use")}
                sub={t("Without a graphics card everything runs on your processor. It works, and a machine with a card would run the same engine several times faster.")}
              />
            )}
          </Card>
        </>
      )}

      <WaterCard />
    </>
  );
}

function Stat({ tint, amount, value, label }: { tint: string; amount: number; value: string; label: string }) {
  return (
    <div className="rounded-[14px] px-3.5 py-3" style={{ background: `color-mix(in srgb, ${tint} ${amount}%, var(--surface-card))` }}>
      <b className="block text-[24px] font-normal text-ink" style={{ fontFamily: "var(--serif)" }}>
        {value}
      </b>
      <span className="text-[12px] text-ink-soft">{label}</span>
    </div>
  );
}

function WaterCard() {
  const litres = useLitresSaved();
  const [open, setOpen] = useState(false);
  if (litres === null) return null;
  const reached = levelFor(litres);
  const sub =
    litres <= 0
      ? t("Nothing yet. Every answer made on this PC saves about {ml} ml.", { ml: WATER_ML_PER_ANSWER })
      : reached >= 0
        ? t("About {amount} of data-center water: {thing}.", { amount: formatWater(litres), thing: WATER_LEVELS[reached].name() })
        : t("About {amount} of data-center water so far.", { amount: formatWater(litres) });
  return (
    <Card>
      <Row label={t("Water saved")} sub={sub} below={open && litres > 0 && <WaterShelf litres={litres} />}>
        {litres > 0 && <Btn onClick={() => setOpen((o) => !o)}>{open ? t("Hide") : t("See the shelf")}</Btn>}
      </Row>
    </Card>
  );
}
