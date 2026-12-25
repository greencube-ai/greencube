import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { open } from "@tauri-apps/plugin-dialog";
import { t, tr } from "../../i18n";
import type { HardwareProfile, ModelStatus } from "../../types";
import { memoryNeededGb, runsOnThisPc } from "../../lib/modelFit";
import { byPopularity } from "../../lib/modelPopularity";
import ConfirmDialog from "../ConfirmDialog";
import TurtleMood from "../brand/TurtleMood";
import { Btn, Card, Chip, Fine, Lead, LinkBtn, PageTitle, Problem, Row, gb, rawError } from "./ui";

// "Engine": the AI that writes the answers. ONE setting. The picker in the chat
// box and this page call the same command (set_active_model, with the chat
// that is open) and read the same one (get_active_model), so they can never
// name two different engines. Before 2026-11-09 Settings kept a "Default
// engine" of its own that the picker silently overwrote, and "What's
// answering you" could name the wrong engine.

interface Trouble {
  text: string;
  detail?: string;
}

/** GreenCube's own engines folder on each system (models.rs models_dir).
 *  Anything else was found in another app's folder. */
function inOwnFolder(path: string): boolean {
  const p = path.replace(/\\/g, "/").toLowerCase();
  return p.startsWith("c:/models/") || p.includes("/.greencube/models/") || p.includes("/share/greencube/models/");
}

export default function EnginePage({
  models,
  hardware,
  dlProgress,
  dlActive,
  downloadErrors,
  conversationId,
  onDownload,
  onModelsChanged,
}: {
  models: ModelStatus[];
  hardware: HardwareProfile | null;
  dlProgress: Record<string, number>;
  dlActive: Set<string>;
  downloadErrors: Record<string, string>;
  conversationId: string | null;
  onDownload: (modelId: string) => void;
  onModelsChanged: () => void;
}) {
  // undefined until read, null = "let GreenCube choose".
  const [chosenId, setChosenId] = useState<string | null | undefined>(undefined);
  const [problem, setProblem] = useState<Trouble | null>(null);
  const [removing, setRemoving] = useState<ModelStatus | null>(null);
  // Engines being deleted: it waits for an answer that is being written.
  const [leavingIds, setLeavingIds] = useState<ReadonlySet<string>>(new Set());
  const [replacingId, setReplacingId] = useState<string | null>(null);
  const [showMore, setShowMore] = useState(false);
  const [showFolders, setShowFolders] = useState(false);

  useEffect(() => {
    function read() {
      invoke<string | null>("get_active_model", { conversationId })
        .then((id) => setChosenId(id ?? null))
        .catch(() => setChosenId(null));
    }
    read();
    // The chat box's picker can change it while Settings is open.
    window.addEventListener("gc-model-changed", read);
    return () => window.removeEventListener("gc-model-changed", read);
  }, [conversationId]);

  const chat = models.filter((m) => !m.vision_action && !m.vision_captioner);
  const installed = chat.filter((m) => m.downloaded);
  const recommendedId = hardware?.recommended_model_id || models.find((m) => m.recommended)?.id || null;
  const recommended = chat.find((m) => m.id === recommendedId) ?? null;
  const chosen = chosenId ? chat.find((m) => m.id === chosenId) ?? null : null;
  // What actually answers: the choice when it is on this PC, otherwise what
  // automatic selection loads (the pick for this PC when it is here, then the
  // first engine that is).
  const answering =
    (chosen?.downloaded ? chosen : null) ?? (recommended?.downloaded ? recommended : null) ?? installed[0] ?? null;
  const choiceMissing = !!chosenId && !chosen?.downloaded;

  async function choose(id: string | null) {
    const previous = chosenId;
    setChosenId(id);
    setProblem(null);
    try {
      await invoke("set_active_model", { modelId: id, conversationId });
      window.dispatchEvent(new Event("gc-model-changed"));
    } catch (error) {
      setChosenId(previous);
      setProblem({ text: t("Couldn't switch engines. The one you had still answers. Try again."), detail: rawError(error) });
    }
  }

  async function upgradeAndReplace(newModel: ModelStatus, oldModel: ModelStatus) {
    setReplacingId(newModel.id);
    setProblem(null);
    try {
      await invoke("replace_model", { newModelId: newModel.id, oldModelId: oldModel.id });
      onModelsChanged();
      window.dispatchEvent(new Event("gc-model-changed"));
    } catch (error) {
      setProblem({
        text: t("Couldn't upgrade to {engine}. Your current engine was kept. Try again.", { engine: newModel.display_name }),
        detail: rawError(error),
      });
    } finally {
      setReplacingId(null);
    }
  }

  async function remove(model: ModelStatus) {
    setRemoving(null);
    setProblem(null);
    setLeavingIds((ids) => new Set(ids).add(model.id));
    try {
      await invoke("delete_model", { modelId: model.id });
      onModelsChanged();
      window.dispatchEvent(new Event("gc-model-changed"));
    } catch (error) {
      setProblem({
        text: t("Couldn't remove {engine}. Nothing was deleted. Try again.", { engine: model.display_name }),
        detail: rawError(error),
      });
    } finally {
      setLeavingIds((ids) => new Set([...ids].filter((id) => id !== model.id)));
    }
  }

  // The engine's eyes, for an engine that answers without them.
  const captioners = models.filter((m) => m.vision_captioner);
  const yours = [...installed, ...captioners.filter((m) => m.downloaded)];
  const hwRam = hardware?.total_ram_gb ?? 0;
  const fits = (m: ModelStatus) => runsOnThisPc(m, hardware, models);
  const notHere = [
    ...chat.filter((m) => !m.downloaded),
    // A separate picture reader only matters when the engine has no eyes.
    ...(answering && !answering.native_vision ? captioners.filter((m) => !m.downloaded) : []),
  ].sort(byPopularity);
  const runnable = notHere.filter(fits);
  const tooBig = notHere.filter((m) => !fits(m));

  const hasCard = !!hardware && hardware.gpu_acceleration_enabled && hardware.gpu_vram_gb > 0;
  const pickedFor = hardware
    ? hasCard
      ? t("Picked for your {ram} GB of memory and {vram} GB graphics card.", { ram: hardware.total_ram_gb, vram: hardware.gpu_vram_gb })
      : t("Picked for your {ram} GB of memory.", { ram: hardware.total_ram_gb })
    : "";

  return (
    <>
      <PageTitle>{t("Engine")}</PageTitle>
      <Lead>{t("The AI that writes your answers. It runs on this PC.")}</Lead>

      <Card>
        <div className="flex items-center gap-3.5">
          <div className="w-16 flex-none">
            <TurtleMood mood="calm" width={64} />
          </div>
          <div className="min-w-0 flex-1">
            {answering ? (
              <>
                <h3 className="m-0 text-[21px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
                  {tr("Answering you: {engine}", {
                    engine: <span className="text-[var(--m-sage-deep)]">{answering.display_name}</span>,
                  })}
                </h3>
                <div className="mt-1.5">
                  {answering.id === recommendedId && <Chip ok>{t("Best for this PC")}</Chip>}
                  <Chip>{gb(answering.size_bytes)}</Chip>
                  {answering.native_vision && !answering.vision_incomplete && <Chip>{t("Reads photos")}</Chip>}
                  {answering.coding_specialist && <Chip>{t("Made for code")}</Chip>}
                </div>
                <Fine className="mt-1.5">
                  {choiceMissing
                    ? t("The engine you chose isn't on this PC any more, so GreenCube picked this one.") + " "
                    : chosen && chosen.id !== recommendedId
                      ? t("You chose this one.") + " "
                      : answering.id === recommendedId
                        ? pickedFor + " "
                        : ""}
                  {t("The picker in the chat box changes this same setting.")}
                </Fine>
                {chosen && chosen.id !== recommendedId && recommended?.downloaded && (
                  <div className="mt-1.5">
                    <LinkBtn onClick={() => void choose(null)}>
                      {t("Let GreenCube choose ({engine})", { engine: recommended.display_name })}
                    </LinkBtn>
                  </div>
                )}
                {recommended && !recommended.downloaded && answering.id !== recommended.id && (
                  <Fine className="mt-1.5">
                    {t("The pick for this PC is {engine}. It isn't downloaded yet.", { engine: recommended.display_name })}{" "}
                    {!dlActive.has(recommended.id) && replacingId !== recommended.id && fits(recommended) && (
                      <>
                        <LinkBtn onClick={() => void upgradeAndReplace(recommended, answering)}>
                          {t("Upgrade & replace ({size})", { size: gb(recommended.size_bytes) })}
                        </LinkBtn>
                        {" · "}
                        <LinkBtn onClick={() => onDownload(recommended.id)}>
                          {t("Keep both")}
                        </LinkBtn>
                      </>
                    )}
                    {replacingId === recommended.id && <span>{t("Upgrading…")}</span>}
                  </Fine>
                )}
                {answering.upgrade_available && !dlActive.has(answering.id) && replacingId !== answering.id && (
                  <Fine className="mt-1.5">
                    {t("A faster, smarter update for {engine} is ready.", { engine: answering.display_name })}{" "}
                    <LinkBtn onClick={() => void upgradeAndReplace(answering, answering)}>
                      {t("Upgrade & replace ({size})", { size: gb(answering.size_bytes) })}
                    </LinkBtn>
                  </Fine>
                )}
                {replacingId === answering.id && <Progress pct={dlProgress[answering.id] ?? 0} />}
              </>
            ) : (
              <>
                <h3 className="m-0 text-[21px] text-ink" style={{ fontFamily: "var(--serif)", fontWeight: 400 }}>
                  {t("No engine on this PC yet")}
                </h3>
                <Fine className="mt-1.5">{t("GreenCube needs one to answer. It downloads once and then works offline.")}</Fine>
                {recommended && !dlActive.has(recommended.id) && (
                  <div className="mt-2.5">
                    <Btn kind="main" onClick={() => onDownload(recommended.id)}>
                      {t("Download {engine} ({size})", { engine: recommended.display_name, size: gb(recommended.size_bytes) })}
                    </Btn>
                  </div>
                )}
                {recommended && dlActive.has(recommended.id) && <Progress pct={dlProgress[recommended.id] ?? 0} />}
              </>
            )}
          </div>
        </div>
        {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
      </Card>

      {yours.length > 0 && (
        <Card>
          <div className="mb-2 text-[14px] font-semibold text-ink">{t("Your engines")}</div>
          <div>
          {yours.map((m) => {
            const inUse = m.id === answering?.id;
            const elsewhere = !inOwnFolder(m.path);
            const downloading = dlActive.has(m.id);
            const leaving = leavingIds.has(m.id);
            const parts = [
              inUse ? t("In use") : t(m.blurb),
              gb(m.size_bytes),
              elsewhere ? t("From another app's folder") : "",
            ].filter(Boolean);
            return (
              <div key={m.id} className="border-t border-[var(--divider)] py-2.5 text-[13.5px] first:border-t-0">
                <div className="flex items-center justify-between gap-3">
                  <div className="min-w-0 text-ink">
                    <span className="inline-flex items-center gap-1.5">
                      <span>{m.display_name}</span>
                      {m.id.startsWith("custom:") && <Chip>{t("Your model")}</Chip>}
                    </span>
                    <small className="block text-[12px] text-ink-faint">{parts.join(" · ")}</small>
                  </div>
                  <div className="flex shrink-0 items-center gap-2">
                    {m.upgrade_available && !downloading && !leaving && replacingId !== m.id && !elsewhere && (
                      <Btn kind="main" onClick={() => void upgradeAndReplace(m, m)}>
                        {t("Upgrade & replace")}
                      </Btn>
                    )}
                    {m.vision_incomplete && !downloading && !leaving && (
                      <Btn onClick={() => onDownload(m.id)}>
                        {m.mmproj_size_bytes > 0
                          ? t("Add image support ({size})", { size: gb(m.mmproj_size_bytes) })
                          : t("Add image support")}
                      </Btn>
                    )}
                    {inUse ? (
                      <Btn disabled>{t("In use")}</Btn>
                    ) : (
                      !m.vision_captioner && !leaving && <Btn onClick={() => void choose(m.id)}>{t("Use")}</Btn>
                    )}
                    {/* Never offered for a file another app keeps (LM Studio,
                        Ollama…): removing it would break that app. */}
                    {!inUse && !elsewhere && !downloading && (
                      <Btn kind="red" disabled={leaving} onClick={() => setRemoving(m)}>
                        {leaving ? t("Removing…") : t("Remove")}
                      </Btn>
                    )}
                  </div>
                </div>
                {downloading && <Progress pct={dlProgress[m.id] ?? 0} />}
                {downloadErrors[m.id] && !downloading && (
                  <DownloadProblem detail={downloadErrors[m.id]} onRetry={() => onDownload(m.id)} />
                )}
              </div>
            );
          })}
          </div>
        </Card>
      )}

      <Card>
        <Row
          label={t("More engines")}
          sub={t("Others that run on this PC, and ones that need a stronger one.")}
          below={
            showMore && (
              <div className="mt-3">
                {runnable.length > 0 && <GroupLabel>{t("Runs on this PC")}</GroupLabel>}
                <div>
                {runnable.map((m) => (
                  <div key={m.id} className="border-t border-[var(--divider)] py-2.5 text-[13.5px] first:border-t-0">
                    <div className="flex items-center justify-between gap-3">
                      <div className="min-w-0 text-ink">
                        {m.display_name}
                        <small className="block text-[12px] text-ink-faint">
                          {t(m.blurb)} · {gb(m.size_bytes)}
                        </small>
                      </div>
                      {!dlActive.has(m.id) && <Btn onClick={() => onDownload(m.id)}>{t("Download")}</Btn>}
                    </div>
                    {dlActive.has(m.id) && <Progress pct={dlProgress[m.id] ?? 0} />}
                    {downloadErrors[m.id] && !dlActive.has(m.id) && (
                      <DownloadProblem detail={downloadErrors[m.id]} onRetry={() => onDownload(m.id)} />
                    )}
                  </div>
                ))}
                </div>
                {tooBig.length > 0 && <GroupLabel>{t("Needs a stronger PC")}</GroupLabel>}
                <div>
                {tooBig.map((m) => (
                  <div key={m.id} className="border-t border-[var(--divider)] py-2.5 text-[13.5px] text-ink-soft first:border-t-0">
                    {m.display_name}
                    <small className="block text-[12px] text-ink-faint">
                      {t(m.blurb)} ·{" "}
                      {t("Needs about {ram} GB of memory. This PC has {have} GB.", { ram: memoryNeededGb(m), have: hwRam })}
                    </small>
                  </div>
                ))}
                </div>
                {runnable.length === 0 && tooBig.length === 0 && (
                  <Fine>{t("You have every engine GreenCube offers.")}</Fine>
                )}
              </div>
            )
          }
        >
          <Btn onClick={() => setShowMore((v) => !v)}>{showMore ? t("Hide") : t("Show")}</Btn>
        </Row>
        <Row
          label={t("Bring your own model")}
          sub={t("Drop any .gguf file in a folder, or use models from LM Studio, Ollama, Jan or GPT4All.")}
          below={showFolders && <EngineFolders models={chat} onFound={onModelsChanged} />}
        >
          <Btn onClick={() => setShowFolders((v) => !v)}>{showFolders ? t("Hide") : t("Add or scan")}</Btn>
        </Row>
      </Card>

      <ConfirmDialog
        open={removing !== null}
        title={removing ? t("Remove {engine}?", { engine: removing.display_name }) : ""}
        message={
          removing
            ? t("Frees {size} on this PC. You can download it again later.", {
                // The picture part only counts when it is on disk.
                size: gb(removing.size_bytes + (removing.native_vision && !removing.vision_incomplete ? removing.mmproj_size_bytes : 0)),
              })
            : ""
        }
        confirmLabel={t("Remove")}
        cancelLabel={t("Cancel")}
        danger
        onConfirm={() => {
          if (removing) void remove(removing);
        }}
        onCancel={() => setRemoving(null)}
      />
    </>
  );
}

function GroupLabel({ children }: { children: string }) {
  return <div className="mb-1 mt-2 text-[11.5px] font-semibold uppercase tracking-[.06em] text-ink-faint">{children}</div>;
}

function Progress({ pct }: { pct: number }) {
  return (
    <div className="mt-2">
      <div className="mb-1 flex justify-between text-[11.5px] text-ink-soft">
        <span>{t("Downloading...")}</span>
        <span>{pct}%</span>
      </div>
      <div className="h-1.5 w-full overflow-hidden rounded-full bg-[var(--surface-sunken)]">
        <div className="h-full rounded-full bg-[var(--m-sage)] transition-all duration-300" style={{ width: `${pct}%` }} />
      </div>
    </div>
  );
}

function DownloadProblem({ detail, onRetry }: { detail: string; onRetry: () => void }) {
  return (
    <Problem detail={detail} action={<Btn onClick={onRetry}>{t("Try again")}</Btn>}>
      {t("The download stopped. Nothing you had is lost.")}
    </Problem>
  );
}

// Engines someone already has (LM Studio, Ollama, Jan, a download) are found
// and used instead of being downloaded again.
function EngineFolders({ models, onFound }: { models: ModelStatus[]; onFound: () => void }) {
  const [folders, setFolders] = useState<string[]>([]);
  const [busy, setBusy] = useState(false);
  const [note, setNote] = useState<string | null>(null);
  const [problem, setProblem] = useState<Trouble | null>(null);
  const elsewhere = models.filter((m) => m.downloaded && !inOwnFolder(m.path));

  useEffect(() => {
    invoke<string[]>("get_model_folders").then(setFolders).catch(() => {});
  }, []);

  function searched(message: string) {
    setNote(message);
    onFound();
    window.dispatchEvent(new Event("gc-models-rescanned"));
    window.dispatchEvent(new Event("gc-model-changed"));
  }

  async function addFile() {
    setNote(null);
    setProblem(null);
    const picked = await open({
      directory: false,
      multiple: false,
      filters: [{ name: "GGUF model", extensions: ["gguf"] }],
    }).catch(() => null);
    if (typeof picked !== "string") return;
    const normalized = picked.replace(/\\/g, "/");
    const lastSlash = normalized.lastIndexOf("/");
    const folder = lastSlash > 0 ? picked.slice(0, lastSlash) : picked;
    setBusy(true);
    try {
      setFolders(await invoke<string[]>("add_model_folder", { path: folder }));
      searched(t("Added that .gguf file's folder. Your model is now ready in the list above."));
    } catch (error) {
      setProblem({ text: t("Couldn't add that .gguf file. Nothing changed. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  async function addFolder() {
    setNote(null);
    setProblem(null);
    const picked = await open({ directory: true, multiple: false }).catch(() => null);
    if (typeof picked !== "string") return;
    setBusy(true);
    try {
      setFolders(await invoke<string[]>("add_model_folder", { path: picked }));
      searched(t("Searched that folder. Any compatible .gguf models found are now in your list."));
    } catch (error) {
      setProblem({ text: t("Couldn't use that folder. Nothing changed. Try another one."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  async function removeFolder(path: string) {
    setProblem(null);
    try {
      setFolders(await invoke<string[]>("remove_model_folder", { path }));
      searched(t("Stopped looking there."));
    } catch (error) {
      setProblem({ text: t("Couldn't stop looking there. Nothing changed. Try again."), detail: rawError(error) });
    }
  }

  async function searchAgain() {
    setBusy(true);
    setProblem(null);
    try {
      await invoke("rescan_models");
      searched(t("Searched again."));
    } catch (error) {
      setProblem({ text: t("The search didn't finish. Nothing changed. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <div className="mt-3 rounded-xl bg-[var(--surface-sunken)] px-3.5 py-3">
      <div className="text-[12.5px] leading-snug text-ink-soft">
        {t("GreenCube also looks in your Downloads, Desktop and Documents, and in LM Studio, Ollama, Jan and GPT4All, so an engine you already have is used instead of downloaded again.")}
      </div>
      {elsewhere.length > 0 && (
        <div className="mt-2.5 text-[12.5px] leading-snug text-ink">
          {t("Found elsewhere on this computer:")}{" "}
          <span className="text-ink-soft">{elsewhere.map((m) => m.display_name).join(", ")}</span>
        </div>
      )}
      {folders.length > 0 && (
        <div className="mt-2.5 flex flex-col gap-1">
          {folders.map((folder) => (
            <div key={folder} className="flex items-center justify-between gap-2 rounded-lg bg-[var(--surface-card)] px-3 py-1.5">
              <span className="min-w-0 truncate text-[12px] text-ink" title={folder}>
                {folder}
              </span>
              <LinkBtn onClick={() => void removeFolder(folder)}>{t("Stop looking here")}</LinkBtn>
            </div>
          ))}
        </div>
      )}
      <div className="mt-2.5 flex flex-wrap gap-2">
        <Btn kind="main" onClick={() => void addFile()} disabled={busy}>
          {t("Choose a .gguf file…")}
        </Btn>
        <Btn onClick={() => void addFolder()} disabled={busy}>
          {t("Add a folder…")}
        </Btn>
        <Btn onClick={() => void searchAgain()} disabled={busy}>
          {busy ? t("Searching…") : t("Search again")}
        </Btn>
      </div>
      {note && <Fine className="mt-2">{note}</Fine>}
      {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
    </div>
  );
}
