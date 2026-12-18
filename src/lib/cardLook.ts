// A card's own look. Picking one changes this card and becomes where new cards
// of its kind start; the next card can be switched again without touching this
// one (Hector, 2026-10-27: "this card and remembered but u can easily switch it").
// Kept by the card's kind and title: a card is re-read from its message on every
// render and carries no id, and the title is there from its first words, while
// the rest is still arriving.

import { useEffect, useRef, useState } from "react";
import { listen } from "@tauri-apps/api/event";

export interface CardLook {
  theme?: string;
  style?: string;
}

function keyFor(kind: string, title: string): string {
  const source = `${kind}\u0000${title.trim().toLowerCase()}`;
  let hash = 5381;
  for (let i = 0; i < source.length; i++) {
    hash = ((hash << 5) + hash + source.charCodeAt(i)) | 0;
  }
  return `greencube.look.${kind}.${(hash >>> 0).toString(36)}`;
}

function savedLook(key: string): CardLook {
  try {
    const raw = localStorage.getItem(key);
    return raw ? (JSON.parse(raw) as CardLook) : {};
  } catch {
    return {};
  }
}

function saveLook(key: string, look: CardLook) {
  try {
    localStorage.setItem(key, JSON.stringify(look));
  } catch {
    // Private window or blocked storage: the pick lasts until the app closes.
  }
}

/** The look a card shows: its own, else where its kind starts. While a choice
 *  is hovered in the style panel the card shows that instead. */
export function useCardLook({
  kind,
  title,
  startTheme,
  startStyle,
  rememberTheme,
  rememberStyle,
}: {
  kind: string;
  title: string;
  startTheme: () => string;
  startStyle?: () => string;
  rememberTheme: (id: string) => void;
  rememberStyle?: (id: string) => void;
}) {
  const key = keyFor(kind, title);
  const [look, setLook] = useState<CardLook>(() => {
    const own = savedLook(key);
    return { theme: own.theme ?? startTheme(), style: own.style ?? startStyle?.() };
  });
  const [trying, setTrying] = useState<CardLook | null>(null);
  // Asked in the chat to open the style panel ("cambia el diseño"): a count, so each ask opens it.
  const [openAsked, setOpenAsked] = useState(0);
  const pick = (change: CardLook) => {
    setLook((before) => {
      const next = { ...before, ...change };
      saveLook(key, next);
      return next;
    });
    setTrying(null);
    if (change.theme) rememberTheme(change.theme);
    if (change.style && rememberStyle) rememberStyle(change.style);
  };
  const pickRef = useRef(pick);
  pickRef.current = pick;
  // A look asked for in the chat ("tema gótico", "darker", "estilo pizarra"): the app
  // picks it (card_look.rs) and this card, the one with that title, switches at once.
  const hasStyle = Boolean(rememberStyle);
  useEffect(() => {
    const off = listen<{ kind: string; title?: string; theme?: string | null; style?: string | null; open?: boolean }>("card-look", ({ payload }) => {
      if (payload.kind !== kind || (payload.title ?? "").trim().toLowerCase() !== title.trim().toLowerCase()) return;
      const change: CardLook = {};
      if (payload.theme) change.theme = payload.theme;
      if (payload.style && hasStyle) change.style = payload.style;
      if (change.theme || change.style) pickRef.current(change);
      if (payload.open) setOpenAsked((n) => n + 1);
    });
    return () => {
      void off.then((unlisten) => unlisten());
    };
  }, [kind, title, hasStyle]);
  const shown = { ...look, ...(trying ?? {}) };
  return {
    themeId: look.theme as string,
    styleId: look.style,
    shownThemeId: shown.theme as string,
    shownStyleId: shown.style,
    pickTheme: (id: string) => pick({ theme: id }),
    pickStyle: (id: string) => pick({ style: id }),
    tryTheme: (id: string) => setTrying({ theme: id }),
    tryStyle: (id: string) => setTrying({ style: id }),
    stopTrying: () => setTrying(null),
    openAsked,
  };
}
