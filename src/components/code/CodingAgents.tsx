import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { open } from "@tauri-apps/plugin-dialog";
import { ArrowLeft, Check, Copy, Download, FolderOpen, Plug, SquareTerminal } from "lucide-react";
import ProjectTerminal from "../workbench/ProjectTerminal";
import TurtleWorking from "../TurtleWorking";
import { t } from "../../i18n";
import { CODING_OPEN_EVENT, folderName, readCoding, saveCoding, takePendingOpen, MAX_RECENT, type CodingStored as Stored } from "../../lib/codingFolders";

// Code is the person's own coding agent (OpenCode, Pi, or any other they
// bring) running on the model GreenCube runs on this PC. GreenCube makes the
// model run well; the agent does the coding. Pick one, GreenCube adds itself
// to that agent's settings, and the terminal opens with the agent running.

interface AgentInfo {
  id: string;
  name: string;
  blurb: string;
  installed: boolean;
  can_install: boolean;
  needs: string;
}

// The model GreenCube recommends for coding agents on this PC (coding_agents.rs
// coding_pick): offered where agents run the model it was measured against.
interface CodingPick {
  id: string;
  name: string;
  installed: boolean;
  size_bytes: number;
  in_use: boolean;
}

interface ServerInfo {
  running: boolean;
  port: number;
  base_url: string;
  model: string;
}

interface AgentSetup {
  lines: string[];
  env: Record<string, string>;
  note: string | null;
  server: ServerInfo;
  window: number;
  model: string | null;
}

type View =
  | { kind: "pick" }
  | { kind: "setting-up"; agent: AgentInfo }
  | { kind: "error"; agent: AgentInfo | null; message: string }
  | { kind: "terminal"; agent: AgentInfo | null; setup: AgentSetup | null; session: number }
  | { kind: "other"; server: ServerInfo | null };

const serif = { fontFamily: "var(--serif)", fontWeight: 400, letterSpacing: "-0.01em" } as const;

export default function CodingAgents({ visible = true }: { visible?: boolean }) {
  const [agents, setAgents] = useState<AgentInfo[]>([]);
  const [model, setModel] = useState<string | null>(null);
  const [chatModel, setChatModel] = useState<string | null>(null);
  const [pick, setPick] = useState<CodingPick | null>(null);
  const [pickProgress, setPickProgress] = useState<number | null>(null);
  const [pickError, setPickError] = useState<string | null>(null);
  const [stored, setStored] = useState<Stored>(readCoding);
  const [view, setView] = useState<View>({ kind: "pick" });
  const [copied, setCopied] = useState<string | null>(null);

  const refresh = useCallback(() => {
    invoke<{ agents: AgentInfo[]; model: string | null; chat_model: string | null; pick: CodingPick | null }>("coding_agents_list")
      .then((info) => {
        setAgents(info.agents);
        setModel(info.model);
        setChatModel(info.chat_model);
        setPick(info.pick);
      })
      .catch(() => {});
  }, []);
  // The tab stays mounted behind the others: read again each time it is shown, so a
  // model changed or downloaded in Settings meanwhile shows here.
  useEffect(() => {
    if (visible) refresh();
  }, [visible, refresh]);

  const chooseModel = useCallback(
    (id: string | null) => {
      setPickError(null);
      invoke("coding_model_choose", { id })
        .then(refresh)
        .catch((error) => setPickError(String(error).replace(/^Error:\s*/, "")));
    },
    [refresh],
  );

  // The recommended model downloads here, and agents switch to it once it is in.
  const pickId = pick?.id;
  useEffect(() => {
    if (!pickId) return;
    const stops = [
      listen<{ model_id: string; downloaded_bytes: number; total_bytes: number }>("download-progress", (event) => {
        if (event.payload.model_id === pickId && event.payload.total_bytes > 0) {
          setPickProgress(Math.round((event.payload.downloaded_bytes / event.payload.total_bytes) * 100));
        }
      }),
      listen<{ model_id: string }>("download-complete", (event) => {
        if (event.payload.model_id === pickId) {
          setPickProgress(null);
          chooseModel(pickId);
        }
      }),
      listen<{ model_id: string; error: string }>("download-error", (event) => {
        if (event.payload.model_id === pickId) {
          setPickProgress(null);
          setPickError(event.payload.error);
        }
      }),
    ];
    return () => stops.forEach((stop) => void stop.then((unlisten) => unlisten()));
  }, [pickId, chooseModel]);

  const takePick = () => {
    if (!pick) return;
    if (pick.installed) return chooseModel(pick.id);
    setPickError(null);
    setPickProgress(0);
    invoke("download_model", { modelId: pick.id }).catch((error) => {
      setPickProgress(null);
      setPickError(String(error));
    });
  };

  const remember = useCallback((change: Partial<Stored>) => {
    setStored((current) => {
      const next = { ...current, ...change };
      if (change.folder) next.recent = [change.folder, ...current.recent.filter((f) => f !== change.folder)].slice(0, MAX_RECENT);
      saveCoding(next);
      return next;
    });
  }, []);

  const chooseFolder = useCallback(async (): Promise<string | null> => {
    const picked = await open({ directory: true, multiple: false, title: t("Choose your project folder") }).catch(() => null);
    const folder = typeof picked === "string" ? picked : null;
    if (folder) remember({ folder });
    return folder;
  }, [remember]);

  const start = useCallback(
    async (agent: AgentInfo, folderNow?: string | null) => {
      const folder = folderNow ?? stored.folder ?? (await chooseFolder());
      if (!folder) return;
      if (!agent.installed && !agent.can_install) {
        setView({
          kind: "error",
          agent,
          message: t("{agent} installs with {needs}, which this PC does not have yet. Install {needs}, then pick {agent} again.", { agent: agent.name, needs: agent.needs }),
        });
        return;
      }
      remember({ agent: agent.id, folder });
      setView({ kind: "setting-up", agent });
      try {
        const setup = await invoke<AgentSetup>("coding_agent_setup", { id: agent.id });
        if (setup.model) setModel(setup.model);
        setView({ kind: "terminal", agent, setup, session: Date.now() });
      } catch (error) {
        setView({ kind: "error", agent, message: String(error).replace(/^Error:\s*/, "") });
      }
    },
    [stored.folder, chooseFolder, remember],
  );

  // The sidebar's folders: one opens with the last agent; "New project" starts
  // over. A request made before this screen loaded is taken once the agents are known.
  const [listed, setListed] = useState(false);
  useEffect(() => {
    if (agents.length > 0) setListed(true);
  }, [agents]);
  useEffect(() => {
    if (!listed) return;
    const take = () => {
      const request = takePendingOpen();
      if (!request) return;
      if (!request.folder) {
        remember({ folder: null });
        setView({ kind: "pick" });
        refresh();
        return;
      }
      remember({ folder: request.folder });
      const last = agents.find((agent) => agent.id === readCoding().agent);
      if (last) void start(last, request.folder);
      else setView({ kind: "pick" });
    };
    take();
    window.addEventListener(CODING_OPEN_EVENT, take);
    return () => window.removeEventListener(CODING_OPEN_EVENT, take);
  }, [listed, agents, refresh, remember, start]);

  const copy = (text: string) => {
    void navigator.clipboard?.writeText(text).then(() => {
      setCopied(text);
      window.setTimeout(() => setCopied(null), 1500);
    });
  };

  const modelName = model ?? t("your model");

  if (view.kind === "terminal" && stored.folder) {
    const { agent, setup, session } = view;
    return (
      <div className="flex h-full flex-col bg-cream">
        <div className="flex items-center gap-3 border-b border-[var(--border)] px-4 py-2.5">
          <SquareTerminal size={16} className="text-[var(--accent-ink)]" />
          <div className="min-w-0 flex-1 truncate text-[13px] text-ink">
            <span className="font-medium">{agent ? agent.name : t("Terminal")}</span>
            <span className="text-ink-soft">
              {" · "}
              {modelName}
              {" · "}
              {folderName(stored.folder)}
            </span>
          </div>
          <button type="button" onClick={() => setView({ kind: "pick" })} className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-2.5 py-1 text-[12px] text-ink-soft hover:text-ink">
            {t("Change agent")}
          </button>
          <button
            type="button"
            onClick={async () => {
              const folder = await chooseFolder();
              if (folder && agent) void start(agent, folder);
              else if (folder) setView({ kind: "terminal", agent: null, setup: null, session: Date.now() });
            }}
            className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-2.5 py-1 text-[12px] text-ink-soft hover:text-ink"
          >
            {t("Change folder")}
          </button>
        </div>
        {agent && (
          <div className="border-b border-[var(--border)] bg-[var(--accent-tint)] px-4 py-1.5 text-[12.5px] text-[var(--accent-ink)]">
            <span className="font-medium">{t("Have fun coding.")}</span>{" "}
            {setup?.note ? setup.note : t("{agent} runs on {model}, on this PC.", { agent: agent.name, model: modelName })}
          </div>
        )}
        <div className="min-h-0 flex-1">
          <ProjectTerminal key={`${session}-${stored.folder}`} folder={stored.folder} visible={visible} env={setup?.env} run={setup?.lines} />
        </div>
      </div>
    );
  }

  if (view.kind === "setting-up") {
    return (
      <div className="flex h-full flex-col items-center justify-center bg-cream px-6 text-center">
        <TurtleWorking scene="build" label={t("Setting up")} />
        <h2 className="mt-4 text-[24px] text-ink" style={serif}>
          {t("Setting you up in the terminal with {model}…", { model: modelName })}
        </h2>
        <p className="mt-1.5 text-[13.5px] text-ink-soft">
          {t("Loading the model and connecting {agent} to it.", { agent: view.agent.name })}
        </p>
      </div>
    );
  }

  if (view.kind === "error") {
    return (
      <div className="flex h-full flex-col items-center justify-center bg-cream px-6 text-center">
        <p className="max-w-[520px] text-[14px] leading-relaxed text-ink">{view.message}</p>
        <div className="mt-5 flex gap-2">
          <button type="button" onClick={() => { refresh(); setView({ kind: "pick" }); }} className="cursor-pointer rounded-lg border border-[var(--border)] bg-[var(--surface-card)] px-3 py-1.5 text-[13px] text-ink">
            {t("Back")}
          </button>
          {view.agent && (
            <button type="button" onClick={() => view.agent && void start(view.agent)} className="cursor-pointer rounded-lg border-0 bg-[var(--accent)] px-3 py-1.5 text-[13px] text-white">
              {t("Try again")}
            </button>
          )}
        </div>
      </div>
    );
  }

  if (view.kind === "other") {
    const server = view.server;
    const rows: Array<[string, string]> = server
      ? [
          [t("Server address"), server.base_url],
          [t("Model"), server.model],
          [t("API key"), "greencube"],
        ]
      : [];
    return (
      <div className="flex h-full flex-col items-center justify-center bg-cream px-6">
        <div className="w-full max-w-[560px]">
          <button type="button" onClick={() => setView({ kind: "pick" })} className="mb-4 flex cursor-pointer items-center gap-1 border-0 bg-transparent p-0 text-[13px] text-ink-soft hover:text-ink">
            <ArrowLeft size={14} /> {t("Back")}
          </button>
          <h2 className="text-[26px] text-ink" style={serif}>
            {t("Bring your own")}
          </h2>
          <p className="mt-1.5 text-[13.5px] leading-relaxed text-ink-soft">
            {t("Point any app that talks to an OpenAI-style server at GreenCube. It runs {model} on this PC, and only apps on this PC can reach it.", { model: modelName })}
          </p>
          <div className="mt-5 flex flex-col gap-2">
            {server ? (
              rows.map(([label, value]) => (
                <div key={label} className="flex items-center gap-3 rounded-xl border border-[var(--border)] bg-[var(--surface-card)] px-3.5 py-2.5">
                  <span className="w-[120px] shrink-0 text-[12.5px] text-ink-soft">{label}</span>
                  <code className="min-w-0 flex-1 truncate text-[13px] text-ink">{value}</code>
                  <button type="button" aria-label={t("Copy")} onClick={() => copy(value)} className="cursor-pointer border-0 bg-transparent p-1 text-ink-soft hover:text-ink">
                    {copied === value ? <Check size={14} /> : <Copy size={14} />}
                  </button>
                </div>
              ))
            ) : (
              <p className="text-[13px] text-ink-soft">{t("Starting…")}</p>
            )}
          </div>
          <button
            type="button"
            onClick={async () => {
              const folder = stored.folder ?? (await chooseFolder());
              if (folder) setView({ kind: "terminal", agent: null, setup: null, session: Date.now() });
            }}
            className="mt-5 flex cursor-pointer items-center gap-2 rounded-lg border-0 bg-[var(--accent)] px-3.5 py-2 text-[13px] text-white"
          >
            <SquareTerminal size={14} /> {t("Open a terminal")}
          </button>
        </div>
      </div>
    );
  }

  return (
    <div className="flex h-full flex-col items-center [justify-content:safe_center] overflow-y-auto bg-cream px-6 py-10">
      <div className="w-full max-w-[680px]">
        <h1 className="text-center text-[32px] text-ink" style={serif}>
          {t("Use your favourite coding agent with your model.")}
        </h1>
        <p className="mt-1.5 text-center text-[13.5px] text-ink-soft">
          {t("Which one is yours? GreenCube sets it up in the terminal and runs {model} for it, on this PC.", { model: modelName })}
        </p>

        {pick && !pick.in_use && (
          <div className="mt-6 flex items-center gap-3 rounded-xl border border-[var(--accent)] bg-[var(--accent-tint)] px-4 py-3 text-[13px] leading-5 text-[var(--accent-ink)]">
            <div className="min-w-0 flex-1">
              <span className="font-medium">{t("Recommended for coding agents: {model}.", { model: pick.name })}</span>{" "}
              {chatModel && t("Your chat keeps {model}.", { model: chatModel })}
              {pickProgress !== null && <div className="mt-0.5">{t("Downloading… {percent}%", { percent: pickProgress })}</div>}
              {pickError && <div className="mt-0.5 text-[var(--danger,#b4472b)]">{pickError}</div>}
            </div>
            {pickProgress === null && (
              <button
                type="button"
                onClick={takePick}
                className="inline-flex shrink-0 cursor-pointer items-center gap-1.5 rounded-lg border-0 bg-[var(--accent)] px-3 py-1.5 text-[12.5px] text-white"
              >
                {pick.installed ? (
                  t("Use it")
                ) : (
                  <>
                    <Download size={13} /> {t("Download, {size} GB", { size: (pick.size_bytes / 1_000_000_000).toFixed(1) })}
                  </>
                )}
              </button>
            )}
          </div>
        )}
        {pick?.in_use && chatModel && chatModel !== model && (
          <p className="mt-3 text-center text-[12.5px] text-ink-soft">
            {t("Agents run on {model}, recommended for coding. Your chat keeps {chat}.", { model: pick.name, chat: chatModel })}{" "}
            <button type="button" onClick={() => chooseModel(null)} className="cursor-pointer border-0 bg-transparent p-0 text-[12.5px] text-[var(--accent-ink)] underline">
              {t("Use {model} instead", { model: chatModel })}
            </button>
          </p>
        )}

        <div className="mt-8 grid grid-cols-1 gap-3 sm:grid-cols-3">
          {agents.map((agent) => (
            <button
              key={agent.id}
              type="button"
              onClick={() => void start(agent)}
              className="group flex cursor-pointer flex-col items-start rounded-[var(--radius-2xl)] border border-[var(--border)] bg-[var(--surface-card)] p-4 text-left shadow-[var(--shadow-xs)] transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--accent)] hover:shadow-[var(--shadow-md)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)] active:translate-y-0"
            >
              <span className="flex w-full items-baseline justify-between gap-2">
                <span className="text-[20px] text-ink" style={serif}>
                  {agent.name}
                </span>
                <span className={`text-[11.5px] ${agent.installed ? "text-[var(--accent-ink)]" : "text-ink-faint"}`}>
                  {agent.installed ? t("Installed") : agent.can_install ? t("Installs in the terminal") : t("Needs {needs}", { needs: agent.needs })}
                </span>
              </span>
              <span className="mt-1 text-[13px] leading-relaxed text-ink-soft">{t(agent.blurb)}</span>
            </button>
          ))}
          <button
            type="button"
            onClick={() => {
              setView({ kind: "other", server: null });
              invoke<ServerInfo>("model_server_start")
                .then((server) => setView({ kind: "other", server }))
                .catch((error) => setView({ kind: "error", agent: null, message: String(error).replace(/^Error:\s*/, "") }));
            }}
            className="group flex cursor-pointer flex-col items-start rounded-[var(--radius-2xl)] border border-dashed border-[var(--border)] bg-transparent p-4 text-left transition-all duration-base ease-spring hover:-translate-y-0.5 hover:border-[var(--accent)] focus-visible:outline focus-visible:outline-2 focus-visible:outline-[var(--accent)]"
          >
            <span className="flex items-center gap-2 text-[20px] text-ink" style={serif}>
              <Plug size={16} strokeWidth={1.9} /> {t("Bring your own")}
            </span>
            <span className="mt-1 text-[13px] leading-relaxed text-ink-soft">{t("Any coding tool that talks to an OpenAI-style server.")}</span>
          </button>
        </div>

        <div className="mt-6 flex items-center justify-center gap-2 text-[13px] text-ink-soft">
          <FolderOpen size={14} />
          {stored.folder ? (
            <>
              <span className="max-w-[360px] truncate" title={stored.folder}>
                {folderName(stored.folder)}
              </span>
              <button type="button" onClick={() => void chooseFolder()} className="cursor-pointer border-0 bg-transparent p-0 text-[13px] text-[var(--accent-ink)] underline">
                {t("Change")}
              </button>
            </>
          ) : (
            <span>{t("You pick the project folder next.")}</span>
          )}
        </div>
      </div>
    </div>
  );
}
