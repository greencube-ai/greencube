import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { t, LANGUAGES, currentLanguage, loadLanguage } from "../../i18n";
import type { Memory } from "../../types";
import ConfirmDialog from "../ConfirmDialog";
import { Btn, Card, Lead, LinkBtn, PageTitle, Problem, Row, SubTitle, rawError } from "./ui";
import ThemePicker from "../../themes/ThemePicker";

// "You": who you are to GreenCube. Your name, the language of the buttons, and
// what it remembers about you (Memory merged in, approved 2026-11-08: "Memory"
// also meant the computer's RAM, so it is "What it remembers" here).

interface Trouble {
  text: string;
  detail?: string;
}

function shortDate(unixSeconds: number): string {
  if (!unixSeconds) return "";
  try {
    return new Date(unixSeconds * 1000).toLocaleDateString(currentLanguage(), { day: "numeric", month: "short" });
  } catch {
    return new Date(unixSeconds * 1000).toLocaleDateString();
  }
}

export default function YouPage({
  focusMemory = false,
  onLanguageChanged,
}: {
  focusMemory?: boolean;
  onLanguageChanged?: () => void;
}) {
  const memoryRef = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (focusMemory) memoryRef.current?.scrollIntoView({ block: "start" });
  }, [focusMemory]);

  return (
    <>
      <PageTitle>{t("You")}</PageTitle>
      <Lead>{t("Who you are to GreenCube: your name, your language, and what it remembers about you.")}</Lead>
      <Card>
        <NameRow />
        <LanguageRow onLanguageChanged={onLanguageChanged} />
      </Card>
      <ThemePicker />
      <div ref={memoryRef}>
        <Memories />
      </div>
    </>
  );
}

function NameRow() {
  const [draft, setDraft] = useState("");
  const [saved, setSaved] = useState("");
  const [flash, setFlash] = useState(false);
  const [problem, setProblem] = useState<Trouble | null>(null);

  useEffect(() => {
    invoke<string>("get_user_display_name")
      .then((name) => {
        setDraft(name);
        setSaved(name);
      })
      .catch(() => {});
  }, []);

  async function save() {
    if (draft === saved) return;
    setProblem(null);
    try {
      await invoke("set_user_display_name", { name: draft });
      setSaved(draft);
      // The home greeting listens for this (the same event setup fires).
      window.dispatchEvent(new Event("gc-name-changed"));
      setFlash(true);
      setTimeout(() => setFlash(false), 1800);
    } catch (error) {
      setProblem({ text: t("Couldn't save your name. The old one stays. Try again."), detail: rawError(error) });
    }
  }

  return (
    <Row
      label={t("Your name")}
      sub={flash ? t("Saved") : t("Used to greet you. Empty means your computer's name.")}
      below={problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
    >
      <input
        type="text"
        value={draft}
        onChange={(event) => setDraft(event.target.value)}
        onBlur={() => void save()}
        onKeyDown={(event) => {
          if (event.key === "Enter") void save();
        }}
        placeholder={t("Your name")}
        maxLength={40}
        aria-label={t("Your name")}
        className="w-[200px] rounded-[10px] border border-[var(--border)] bg-white px-3 py-2 text-[14px] text-ink outline-none focus:border-[var(--border-selected)]"
      />
    </Row>
  );
}

// No reload: t() reads the loaded words on every draw, so loading the new
// language and drawing the app again is enough. App owns the redraw.
function LanguageRow({ onLanguageChanged }: { onLanguageChanged?: () => void }) {
  const [code, setCode] = useState(currentLanguage());
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<Trouble | null>(null);

  async function choose(next: string) {
    setBusy(true);
    setProblem(null);
    try {
      await loadLanguage(next);
      setCode(currentLanguage());
      onLanguageChanged?.();
    } catch (error) {
      setProblem({ text: t("Couldn't switch the language. Nothing changed. Try again."), detail: rawError(error) });
    } finally {
      setBusy(false);
    }
  }

  return (
    <Row
      label={t("Language")}
      sub={t("Buttons and menus. Answers always follow the language you write in.")}
      below={problem && <Problem detail={problem.detail}>{problem.text}</Problem>}
    >
      <select
        value={code}
        disabled={busy}
        onChange={(event) => void choose(event.target.value)}
        aria-label={t("Language")}
        className="w-[200px] cursor-pointer rounded-[10px] border border-[var(--border)] bg-white px-3 py-2 text-[13.5px] text-ink outline-none focus:border-[var(--border-selected)]"
      >
        {LANGUAGES.map((language) => (
          <option key={language.code} value={language.code} lang={language.code}>
            {language.name}
          </option>
        ))}
      </select>
    </Row>
  );
}

// A light list on the same commands the Memory screen uses (list_memories,
// add_memory, update_memory, delete_memory, clear_memories). The full-screen
// MemoryVaultTab scrolled inside this page and floated its own "+".
function Memories() {
  const [memories, setMemories] = useState<Memory[] | null>(null);
  const [search, setSearch] = useState("");
  const [adding, setAdding] = useState(false);
  const [newText, setNewText] = useState("");
  const [editingId, setEditingId] = useState<number | null>(null);
  const [editText, setEditText] = useState("");
  const [confirmDeleteId, setConfirmDeleteId] = useState<number | null>(null);
  const [confirmForget, setConfirmForget] = useState(false);
  const [problem, setProblem] = useState<Trouble | null>(null);

  function refresh() {
    invoke<Memory[]>("list_memories")
      .then(setMemories)
      .catch((error) => {
        setMemories((current) => current ?? []);
        setProblem({ text: t("Couldn't read what it remembers. Nothing was lost. Open Settings again to retry."), detail: rawError(error) });
      });
  }

  useEffect(() => {
    refresh();
    let stop: (() => void) | undefined;
    listen("memory-updated", () => refresh())
      .then((fn) => {
        stop = fn;
      })
      .catch(() => {});
    return () => stop?.();
  }, []);

  const shown = useMemo(() => {
    const needle = search.trim().toLowerCase();
    return (memories ?? [])
      .filter((m) => !needle || `${m.topic} ${m.content}`.toLowerCase().includes(needle))
      .sort((a, b) => (b.updated_at ?? 0) - (a.updated_at ?? 0));
  }, [memories, search]);

  const failedSave = (error: unknown) =>
    setProblem({ text: t("Couldn't save that. What it remembered before is unchanged. Try again."), detail: rawError(error) });

  async function add() {
    const text = newText.trim();
    if (!text) return;
    setProblem(null);
    try {
      await invoke("add_memory", { content: text });
      setNewText("");
      setAdding(false);
      refresh();
    } catch (error) {
      failedSave(error);
    }
  }

  async function saveEdit() {
    if (editingId === null) return;
    const text = editText.trim();
    if (!text) return;
    setProblem(null);
    try {
      await invoke("update_memory", { id: editingId, content: text });
      setEditingId(null);
      setEditText("");
      refresh();
    } catch (error) {
      failedSave(error);
    }
  }

  async function remove(id: number) {
    setProblem(null);
    try {
      await invoke("delete_memory", { id });
      setConfirmDeleteId(null);
      refresh();
    } catch (error) {
      failedSave(error);
    }
  }

  async function forgetAll() {
    setConfirmForget(false);
    setProblem(null);
    try {
      await invoke("clear_memories");
      setMemories([]);
    } catch (error) {
      setProblem({ text: t("Couldn't forget everything. Nothing was deleted. Try again."), detail: rawError(error) });
    }
  }

  const count = memories?.length ?? 0;

  return (
    <>
      <SubTitle>{t("What it remembers about you")}</SubTitle>
      <Lead className="!mb-3">{t("Things you asked GreenCube to remember. Only on this PC.")}</Lead>

      <div className="mb-3 flex gap-2">
        <input
          type="text"
          value={search}
          onChange={(event) => setSearch(event.target.value)}
          placeholder={t("Search…")}
          aria-label={t("Search memories")}
          className="min-w-0 flex-1 rounded-[10px] border border-[var(--border)] bg-white px-3 py-2 text-[14px] text-ink outline-none placeholder:text-ink-faint focus:border-[var(--border-selected)]"
        />
        <Btn kind="main" onClick={() => setAdding(true)}>
          {t("+ Add")}
        </Btn>
      </div>

      {adding && (
        <div className="mb-2 rounded-xl border border-[var(--border-selected)] bg-white p-2.5">
          <textarea
            autoFocus
            value={newText}
            onChange={(event) => setNewText(event.target.value)}
            onKeyDown={(event) => {
              if (event.key === "Enter" && !event.shiftKey) {
                event.preventDefault();
                void add();
              }
              if (event.key === "Escape") {
                event.stopPropagation();
                setAdding(false);
              }
            }}
            rows={2}
            placeholder={t("Something GreenCube should know about you")}
            className="w-full resize-none border-0 bg-transparent text-[13.5px] text-ink outline-none placeholder:text-ink-faint"
          />
          <div className="mt-1.5 flex justify-end gap-2">
            <Btn onClick={() => { setAdding(false); setNewText(""); }}>{t("Cancel")}</Btn>
            <Btn kind="main" onClick={() => void add()} disabled={!newText.trim()}>
              {t("Save")}
            </Btn>
          </div>
        </div>
      )}

      {memories !== null && count === 0 && !adding && (
        <div className="mb-2 rounded-xl border border-dashed border-[var(--border)] px-3 py-4 text-center text-[13px] text-ink-soft">
          {t("Nothing yet. Tell it in a chat (“remember that…”) or add something here.")}
        </div>
      )}
      {count > 0 && shown.length === 0 && (
        <div className="mb-2 px-1 py-3 text-[13px] text-ink-soft">{t("No matches for “{search}”.", { search: search.trim() })}</div>
      )}

      {shown.map((memory) =>
        editingId === memory.id ? (
          <div key={memory.id} className="mb-2 rounded-xl border border-[var(--border-selected)] bg-white p-2.5">
            <textarea
              autoFocus
              value={editText}
              onChange={(event) => setEditText(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter" && !event.shiftKey) {
                  event.preventDefault();
                  void saveEdit();
                }
                if (event.key === "Escape") {
                  event.stopPropagation();
                  setEditingId(null);
                }
              }}
              rows={2}
              className="w-full resize-none border-0 bg-transparent text-[13.5px] text-ink outline-none"
            />
            <div className="mt-1.5 flex justify-end gap-2">
              <Btn onClick={() => setEditingId(null)}>{t("Cancel")}</Btn>
              <Btn kind="main" onClick={() => void saveEdit()} disabled={!editText.trim()}>
                {t("Save")}
              </Btn>
            </div>
          </div>
        ) : (
          <div
            key={memory.id}
            className="mb-2 flex justify-between gap-2.5 rounded-xl border border-[var(--divider)] bg-white px-3 py-2.5 text-[13.5px] text-ink"
          >
            <span className="min-w-0 break-words">
              {memory.content.trim() || memory.topic.trim()}{" "}
              {memory.updated_at > 0 && <small className="text-[12px] text-ink-faint">· {shortDate(memory.updated_at)}</small>}
            </span>
            <span className="flex shrink-0 items-start gap-2 text-[12px] text-ink-faint">
              {confirmDeleteId === memory.id ? (
                <>
                  <button
                    type="button"
                    onClick={() => void remove(memory.id)}
                    className="cursor-pointer border-0 bg-transparent p-0 text-[12px] text-[#B33A3A]"
                  >
                    {t("Delete it")}
                  </button>
                  <LinkBtn onClick={() => setConfirmDeleteId(null)}>{t("Keep")}</LinkBtn>
                </>
              ) : (
                <>
                  <LinkBtn
                    onClick={() => {
                      setEditingId(memory.id);
                      setEditText(memory.content);
                      setConfirmDeleteId(null);
                    }}
                  >
                    {t("Edit")}
                  </LinkBtn>
                  <LinkBtn onClick={() => setConfirmDeleteId(memory.id)}>{t("Delete")}</LinkBtn>
                </>
              )}
            </span>
          </div>
        ),
      )}

      {problem && <Problem detail={problem.detail}>{problem.text}</Problem>}

      {count > 0 && (
        <Card className="mt-3.5">
          <Row label={t("Forget everything")} sub={t("Deletes all of the above. Your chats stay.")}>
            <Btn kind="red" onClick={() => setConfirmForget(true)}>
              {t("Forget all")}
            </Btn>
          </Row>
        </Card>
      )}

      <ConfirmDialog
        open={confirmForget}
        title={t("Forget everything?")}
        message={
          count === 1
            ? t("GreenCube forgets the 1 thing it remembers about you. Your chats stay. This can't be undone.")
            : t("GreenCube forgets all {count} things it remembers about you. Your chats stay. This can't be undone.", { count })
        }
        confirmLabel={t("Forget all")}
        cancelLabel={t("Cancel")}
        danger
        onConfirm={() => void forgetAll()}
        onCancel={() => setConfirmForget(false)}
      />
    </>
  );
}
