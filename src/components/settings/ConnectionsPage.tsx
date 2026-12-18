import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t, currentLanguage } from "../../i18n";
import AppPasswordSteps from "../AppPasswordSteps";
import { Btn, Card, Fine, Lead, PageTitle, Problem, Row, SubTitle, rawError } from "./ui";

// "Connections" (agent block, 17 Nov): the things GreenCube can reach for you, in one place.
// Each one says what it can do; nothing is read until you ask in the chat, and anything that
// sends, moves or deletes shows a card first. Only what works today is listed here.

interface Inbox {
  label: string;
  email: string;
}

const LABELS = ["School", "Personal", "Work"];

export default function ConnectionsPage() {
  const [inboxes, setInboxes] = useState<Inbox[] | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [adding, setAdding] = useState(false);
  const [email, setEmail] = useState("");
  const [password, setPassword] = useState("");
  const [label, setLabel] = useState("");
  const [busy, setBusy] = useState(false);
  const [addProblem, setAddProblem] = useState<string | null>(null);
  // Google's sign-in is offered when this app has a Google client built in (as the chat's
  // "Continue with Google" card is).
  const [googleAvailable, setGoogleAvailable] = useState(false);
  useEffect(() => {
    invoke<boolean>("mail_google_available").then(setGoogleAvailable).catch(() => setGoogleAvailable(false));
  }, []);

  const refresh = useCallback(async () => {
    try {
      setInboxes(await invoke<Inbox[]>("mail_accounts"));
      setProblem(null);
    } catch (error) {
      setProblem(rawError(error));
    }
  }, []);

  useEffect(() => {
    void refresh();
  }, [refresh]);

  async function add() {
    setBusy(true);
    setAddProblem(null);
    try {
      await invoke<string>("mail_connect", { email, appPassword: password, label: label || null });
      setAdding(false);
      setEmail("");
      setPassword("");
      setLabel("");
      await refresh();
    } catch (error) {
      setAddProblem(rawError(error));
    } finally {
      setBusy(false);
    }
  }

  async function remove(address: string) {
    try {
      await invoke("mail_disconnect", { email: address });
      await refresh();
    } catch (error) {
      setProblem(rawError(error));
    }
  }

  const input = "w-full rounded-[10px] border border-[var(--border)] bg-transparent px-3 py-2 text-[13.5px] text-ink outline-none focus:border-[var(--border-selected)]";

  return (
    <>
      <PageTitle>{t("Connections")}</PageTitle>
      <Lead>{t("What GreenCube can reach for you. It reads them only when you ask in the chat, and shows you a card before anything is sent, moved or deleted.")}</Lead>

      {problem && (
        <Problem detail={problem} action={<Btn onClick={() => void refresh()}>{t("Try again")}</Btn>}>
          {t("Couldn't read your connections. Nothing changed.")}
        </Problem>
      )}

      <SubTitle>{t("Email")}</SubTitle>
      <Card>
        {inboxes === null && !problem && <Fine>{t("Reading…")}</Fine>}
        {inboxes !== null && inboxes.length === 0 && (
          <Row label={t("No inbox connected")} sub={t("Connect one and ask things like \"what's new in my email?\" or \"archive the newsletters\".")} />
        )}
        {inboxes?.map((inbox) => (
          <Row key={inbox.email} label={inbox.label} sub={inbox.email}>
            <Btn kind="red" onClick={() => void remove(inbox.email)}>
              {t("Disconnect")}
            </Btn>
          </Row>
        ))}
        <Row
          label={inboxes && inboxes.length > 0 ? t("Add another inbox") : t("Connect an inbox")}
          sub={t("School, personal or work. With several, say which one in the chat (\"check my school email\"), or GreenCube asks.")}
          below={
            adding ? (
              <div className="mt-3 grid gap-2">
                <input className={input} type="email" placeholder="you@gmail.com" value={email} onChange={(e) => setEmail(e.target.value)} autoComplete="email" />
                <input className={input} type="password" placeholder={t("App password")} value={password} onChange={(e) => setPassword(e.target.value)} autoComplete="off" />
                <select className={input} value={label} onChange={(e) => setLabel(e.target.value)} aria-label={t("Which inbox this is")}>
                  <option value="">{t("Name: automatic")}</option>
                  {LABELS.map((name) => (
                    <option key={name} value={name}>
                      {t(name)}
                    </option>
                  ))}
                </select>
                <AppPasswordSteps domain={email.split("@")[1]?.toLowerCase() ?? ""} spanish={currentLanguage().startsWith("es")} />
                {addProblem && <Fine className="text-[#B33A3A]">{addProblem}</Fine>}
                <div className="flex gap-2">
                  <Btn kind="main" disabled={busy || !email.includes("@") || password.trim().length < 8} onClick={() => void add()}>
                    {busy ? t("Checking…") : t("Connect")}
                  </Btn>
                  <Btn disabled={busy} onClick={() => setAdding(false)}>
                    {t("Not now")}
                  </Btn>
                </div>
              </div>
            ) : null
          }
        >
          {!adding && <Btn onClick={() => setAdding(true)}>{t("Add")}</Btn>}
        </Row>
      </Card>
      <Fine>{t("Gmail, iCloud, Yahoo and others, with an app password. The password is sealed for your Windows user and never leaves this PC.")}</Fine>

      {googleAvailable && (
        <>
          <SubTitle>{t("Google")}</SubTitle>
          <GoogleAccountCard />
        </>
      )}

      <SubTitle>{t("Calendar bookings")}</SubTitle>
      <BookingsCard input={input} />

      <SubTitle>{t("Works with nothing to connect")}</SubTitle>
      <FoundOnThisPc />
      <Card>
        <Row label={t("Music & media")} sub={t("\"Play some lofi\", \"skip this song\", \"pausa la música\", \"sube el volumen\": opens it in Spotify and works the media keys of any player.")} />
      </Card>

      <SubTitle>{t("Your files")}</SubTitle>
      <Card>
        <Row label={t("Files and folders on this PC")} sub={t("Find your files by name (\"find my history project\") and tidy a folder (\"tidy my Downloads\"), always with a card and Undo.")} />
      </Card>

      <SubTitle>{t("For developers: your own MCP servers")}</SubTitle>
      <McpCard input={input} />
    </>
  );
}

interface GoogleStatus {
  client_id_configured: boolean;
  signed_in: boolean;
  account_email: string | null;
}

// Signing in happens in the browser and takes a minute; look for it to land, then stop.
const GOOGLE_POLL_MS = 2_500;
const GOOGLE_WATCH_MS = 3 * 60 * 1_000;

/** Google sign-in for sending email and Calendar. The account shows here, and Disconnect
 *  also tells Google to forget the permission. */
function GoogleAccountCard() {
  const [status, setStatus] = useState<GoogleStatus | null>(null);
  const [waiting, setWaiting] = useState(false);
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const timer = useRef<number | null>(null);

  const read = useCallback(async () => {
    try {
      const next = await invoke<GoogleStatus>("get_google_workspace_status");
      setStatus(next);
      return next;
    } catch (error) {
      setProblem(rawError(error));
      return null;
    }
  }, []);

  const stopWaiting = useCallback(() => {
    if (timer.current !== null) {
      window.clearInterval(timer.current);
      timer.current = null;
    }
    setWaiting(false);
  }, []);

  useEffect(() => {
    void read();
    return stopWaiting;
  }, [read, stopWaiting]);

  async function connect() {
    setBusy(true);
    setProblem(null);
    try {
      await invoke("begin_google_workspace_oauth_connect");
      setWaiting(true);
      const startedAt = Date.now();
      timer.current = window.setInterval(() => {
        void read().then((next) => {
          if (next?.signed_in || Date.now() - startedAt > GOOGLE_WATCH_MS) stopWaiting();
        });
      }, GOOGLE_POLL_MS);
    } catch (error) {
      setProblem(rawError(error));
    } finally {
      setBusy(false);
    }
  }

  async function disconnect() {
    setBusy(true);
    setProblem(null);
    try {
      await invoke("disconnect_google_workspace");
      await read();
    } catch (error) {
      setProblem(rawError(error));
    } finally {
      setBusy(false);
    }
  }

  const connected = Boolean(status?.signed_in);
  const what = t("Send email from your Gmail and save documents and slides to your Google Drive. You see each email before it goes.");

  return (
    <Card>
      {status === null && !problem && <Fine>{t("Reading…")}</Fine>}
      {status !== null && (
        <Row
          label={connected ? status.account_email ?? t("Google account") : t("Google account")}
          sub={connected ? what : waiting ? t("Finish signing in in your browser. This updates by itself.") : what}
        >
          {connected ? (
            <Btn kind="red" disabled={busy} onClick={() => void disconnect()}>
              {t("Disconnect")}
            </Btn>
          ) : (
            <Btn kind="main" disabled={busy || waiting || !status.client_id_configured} onClick={() => void connect()}>
              {busy ? t("Opening…") : t("Connect Google")}
            </Btn>
          )}
        </Row>
      )}
      {problem && <Fine className="text-[#B33A3A]">{problem}</Fine>}
    </Card>
  );
}

function FoundOnThisPc() {
  const [apps, setApps] = useState<[string, string, boolean][]>([]);
  useEffect(() => {
    void invoke<[string, string, boolean][]>("pc_apps_found").then(setApps).catch(() => setApps([]));
  }, []);
  const found = apps.filter(([, , here]) => here);
  if (found.length === 0) return null;
  return (
    <Card>
      <Row label={t("Found on this PC")} sub={found.map(([, name]) => name).join(", ")} />
      <Row label={t("WhatsApp")} sub={t("\"Text Marcos on WhatsApp that I'm late\": WhatsApp opens with the message ready; you pick the chat and press Enter.")} />
    </Card>
  );
}

function BookingsCard({ input }: { input: string }) {
  const [connected, setConnected] = useState<string[]>([]);
  const [service, setService] = useState("calendly");
  const [key, setKey] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const refresh = useCallback(async () => {
    try {
      setConnected(await invoke<string[]>("bookings_connected"));
    } catch (error) {
      setProblem(rawError(error));
    }
  }, []);
  useEffect(() => {
    void refresh();
  }, [refresh]);
  const names: Record<string, string> = { calcom: "Cal.com", calendly: "Calendly" };
  async function connect() {
    setProblem(null);
    try {
      await invoke("bookings_connect", { service, key });
      setKey("");
      await refresh();
    } catch (error) {
      setProblem(rawError(error));
    }
  }
  async function disconnect(which: string) {
    try {
      await invoke("bookings_disconnect", { service: which });
      await refresh();
    } catch (error) {
      setProblem(rawError(error));
    }
  }
  return (
    <Card>
      {connected.map((which) => (
        <Row key={which} label={names[which] ?? which} sub={t("Ask \"who booked me this week?\" or \"send me my booking link\".")}>
          <Btn kind="red" onClick={() => void disconnect(which)}>
            {t("Disconnect")}
          </Btn>
        </Row>
      ))}
      <Row
        label={t("Connect Cal.com or Calendly")}
        sub={t("Calendly: Profile > Developer > Personal access tokens. Cal.com: Settings > Security > API keys. The key is sealed on this PC.")}
        below={
          <div className="mt-3 grid gap-2">
            <select className={input} value={service} onChange={(e) => setService(e.target.value)} aria-label={t("Service")}>
              <option value="calendly">Calendly</option>
              <option value="calcom">Cal.com</option>
            </select>
            <input className={input} type="password" placeholder={t("Key or token")} value={key} onChange={(e) => setKey(e.target.value)} autoComplete="off" />
            {problem && <Fine className="text-[#B33A3A]">{problem}</Fine>}
            <div className="flex gap-2">
              <Btn kind="main" disabled={key.trim().length < 10} onClick={() => void connect()}>
                {t("Connect")}
              </Btn>
            </div>
          </div>
        }
      />
    </Card>
  );
}

function McpCard({ input }: { input: string }) {
  const [text, setText] = useState("");
  const [names, setNames] = useState<string[]>([]);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    void (async () => {
      try {
        const [saved, found] = await invoke<[string, string[]]>("mcp_servers");
        setText(saved);
        setNames(found);
      } catch (error) {
        setNote(rawError(error));
      }
    })();
  }, []);
  async function save() {
    try {
      setNames(await invoke<string[]>("mcp_save", { text }));
      setNote(t("Saved."));
    } catch (error) {
      setNote(rawError(error));
    }
  }
  return (
    <Card>
      <Row
        label={names.length > 0 ? names.join(", ") : t("No servers yet")}
        sub={t("Paste the mcpServers config from a server's README (the standard format MCP apps such as Cursor use). GreenCube hasn't tested servers you add: results depend on the server and your engine, and anything that changes something asks you first.")}
        below={
          <div className="mt-3 grid gap-2">
            <textarea className={`${input} min-h-[110px] font-mono text-[12px]`} value={text} onChange={(e) => setText(e.target.value)} placeholder={'{"mcpServers": {"name": {"command": "npx", "args": ["-y", "..."]}}}'} spellCheck={false} />
            {note && <Fine>{note}</Fine>}
            <div className="flex gap-2">
              <Btn kind="main" onClick={() => void save()}>
                {t("Save")}
              </Btn>
            </div>
          </div>
        }
      />
    </Card>
  );
}
