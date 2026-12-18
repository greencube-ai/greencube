import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { t, tr } from "../../i18n";
import { CHECK_FOR_UPDATE, UPDATE_CHECKED } from "../UpdateBanner";
import ConfirmDialog from "../ConfirmDialog";
import { Btn, Card, Fine, Lead, LinkBtn, PageTitle, Problem, Row, emailUs, rawError } from "./ui";

// "Help": a person to write to, the logs to send them, the tour, the version
// and updates, the licences, and deleting every chat. Short on purpose.

interface Trouble {
  text: string;
  detail?: string;
}

export default function HelpPage({
  appVersion,
  onOpenLicenses,
  onDeleteAllChats,
}: {
  appVersion: string;
  onOpenLicenses: () => void;
  onDeleteAllChats?: () => void;
}) {
  const [mailNote, setMailNote] = useState<string | null>(null);
  const [includeChat, setIncludeChat] = useState(false);
  const [savedTo, setSavedTo] = useState<string | null>(null);
  const [logsProblem, setLogsProblem] = useState<Trouble | null>(null);
  const [update, setUpdate] = useState<"idle" | "checking" | "latest" | "found" | "failed">("idle");
  // null = not counted (yet, or the count failed).
  const [chatCount, setChatCount] = useState<number | null>(null);
  const [confirmDelete, setConfirmDelete] = useState(false);
  const [deleting, setDeleting] = useState(false);
  const [deleteProblem, setDeleteProblem] = useState<Trouble | null>(null);

  useEffect(() => {
    const onChecked = (event: Event) => {
      const outcome = (event as CustomEvent<string>).detail;
      setUpdate(outcome === "latest" ? "latest" : outcome === "found" ? "found" : "failed");
    };
    window.addEventListener(UPDATE_CHECKED, onChecked);
    return () => window.removeEventListener(UPDATE_CHECKED, onChecked);
  }, []);

  // Nobody answers in a build without the updater: don't spin for ever.
  useEffect(() => {
    if (update !== "checking") return;
    const timer = setTimeout(() => setUpdate((now) => (now === "checking" ? "failed" : now)), 30000);
    return () => clearTimeout(timer);
  }, [update]);

  function countChats() {
    invoke<unknown[]>("list_conversations")
      .then((list) => setChatCount(Array.isArray(list) ? list.length : null))
      .catch(() => setChatCount(null));
  }
  useEffect(countChats, []);

  async function saveLogs() {
    setLogsProblem(null);
    setSavedTo(null);
    try {
      setSavedTo(await invoke<string>("save_logs_bundle", { includeLatestChat: includeChat }));
    } catch (error) {
      setLogsProblem({ text: t("Couldn't save the logs. Nothing was sent anywhere. Try again, or email us without them."), detail: rawError(error) });
    }
  }

  async function deleteAll() {
    setConfirmDelete(false);
    setDeleting(true);
    setDeleteProblem(null);
    try {
      await invoke("delete_all_conversations");
      onDeleteAllChats?.();
      setChatCount(0);
    } catch (error) {
      setDeleteProblem({ text: t("Couldn't delete the chats. They're all still here. Try again."), detail: rawError(error) });
    } finally {
      setDeleting(false);
    }
  }

  const deleteSentence =
    chatCount === null
      ? t("Removes every chat from this PC. This can't be undone.")
      : chatCount === 1
        ? t("Removes your 1 chat from this PC. This can't be undone.")
        : t("Removes all {count} chats from this PC. This can't be undone.", { count: chatCount });

  return (
    <>
      <PageTitle>{t("Help")}</PageTitle>
      <Lead>{t("We read every email.")}</Lead>

      <Card>
        <Row
          label={t("Something not working?")}
          sub={mailNote ?? t("Write to us, we usually answer within a day.")}
        >
          <Btn kind="main" onClick={() => void emailUs("GreenCube help").then(setMailNote)}>
            {t("support@greencube.app")}
          </Btn>
        </Row>
        <Row
          label={t("Send us your logs")}
          sub={t("What GreenCube did, not what you wrote (names of files you used can appear). Attach the file to your email.")}
          below={
            <>
              <label className="mt-2.5 flex cursor-pointer items-start gap-2 text-[12.5px] leading-snug text-ink-soft">
                <input
                  type="checkbox"
                  checked={includeChat}
                  onChange={(event) => setIncludeChat(event.target.checked)}
                  className="mt-[2px] accent-[var(--m-sage-deep)]"
                />
                <span>{t("Also add my latest chat, so you can see what I was doing. Its messages go in as they are.")}</span>
              </label>
              {savedTo && (
                <Fine className="mt-2">
                  {tr("Saved to {path}.", { path: <span className="break-all font-medium text-ink">{savedTo}</span> })}{" "}
                  <LinkBtn
                    onClick={() =>
                      void invoke("reveal_export_file", { path: savedTo }).catch((error) =>
                        setLogsProblem({ text: t("Couldn't open the folder. The file is saved. Try again."), detail: rawError(error) }),
                      )
                    }
                  >
                    {t("Show in folder")}
                  </LinkBtn>
                </Fine>
              )}
              <div className="mt-1.5">
                <LinkBtn
                  onClick={() => {
                    setLogsProblem(null);
                    void invoke("open_logs_folder").catch((error) =>
                      setLogsProblem({ text: t("Couldn't open the logs folder. Nothing changed. Try again."), detail: rawError(error) }),
                    );
                  }}
                >
                  {t("Open logs folder")}
                </LinkBtn>
              </div>
              {logsProblem && <Problem detail={logsProblem.detail}>{logsProblem.text}</Problem>}
            </>
          }
        >
          <Btn onClick={() => void saveLogs()}>{t("Save logs")}</Btn>
        </Row>
        <Row label={t("Show the tour again")}>
          <Btn onClick={() => window.dispatchEvent(new Event("gc-show-tour"))}>{t("Start tour")}</Btn>
        </Row>
      </Card>

      <Card>
        <Row
          label={appVersion ? t("GreenCube {version}", { version: appVersion }) : "GreenCube"}
          sub={
            update === "checking"
              ? t("Checking…")
              : update === "latest"
                ? t("You're up to date.")
                : update === "found"
                  ? t("A new version is ready to install.")
                  : update === "failed"
                    ? t("Couldn't check, try again")
                    : t("GreenCube checks for updates each time it opens.")
          }
        >
          <Btn
            disabled={update === "checking"}
            onClick={() => {
              setUpdate("checking");
              window.dispatchEvent(new Event(CHECK_FOR_UPDATE));
            }}
          >
            {t("Check for updates")}
          </Btn>
        </Row>
        <Row label={t("Licenses")} sub={t("The open models and fonts inside GreenCube.")}>
          <Btn onClick={onOpenLicenses}>{t("Open")}</Btn>
        </Row>
      </Card>
      {/* The brand's sign-off under "about" (Hector, 2026-11-10): quiet, never a headline. */}
      <p className="m-0 my-1 text-center text-[14px] italic text-ink-faint" style={{ fontFamily: "var(--serif)" }}>
        {t("You are infinite.")}
      </p>

      <Card>
        <Row
          label={t("Delete all chats")}
          sub={chatCount === 0 ? t("There are no chats on this PC.") : deleteSentence}
          below={deleteProblem && <Problem detail={deleteProblem.detail}>{deleteProblem.text}</Problem>}
        >
          <Btn kind="red" disabled={chatCount === 0 || deleting} onClick={() => setConfirmDelete(true)}>
            {deleting
              ? t("Deleting...")
              : chatCount && chatCount > 1
                ? t("Delete {count} chats…", { count: chatCount })
                : t("Delete all chats…")}
          </Btn>
        </Row>
      </Card>

      <ConfirmDialog
        open={confirmDelete}
        title={t("Delete all chats?")}
        message={deleteSentence}
        confirmLabel={t("Delete all chats")}
        cancelLabel={t("Cancel")}
        danger
        onConfirm={() => void deleteAll()}
        onCancel={() => setConfirmDelete(false)}
      />
    </>
  );
}
