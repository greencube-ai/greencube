import { useEffect, useState } from "react";
import { t } from "../i18n";
import { ScenePicture } from "./ThemeBackdrop";
import { SCENE_THEMES, THEMES, THEME_EVENT, currentThemeId, rotationScene, setTheme, type ThemeId } from "./themes";

// The short theme pick for the first start and for "What's new" after the update
// (Hector, 19 Nov): "New each time" is already chosen; a favourite is one click.
// Plain Light/Dark and your own picture stay in Settings > You > Theme.

const INTRO_KEY = "gc-theme-intro-seen";

export function themeIntroSeen(): boolean {
  try {
    return localStorage.getItem(INTRO_KEY) === "1";
  } catch {
    return true; // no storage: never nag
  }
}

export function markThemeIntroSeen(): void {
  try {
    localStorage.setItem(INTRO_KEY, "1");
  } catch {
    // fine: it may show once more
  }
}

const CHOICES: ThemeId[] = [...SCENE_THEMES.map((theme) => theme.id), "paper", "dark"];

export default function ThemeChoice() {
  const [active, setActive] = useState<ThemeId>(currentThemeId);
  useEffect(() => {
    const sync = () => setActive(currentThemeId());
    window.addEventListener(THEME_EVENT, sync);
    return () => window.removeEventListener(THEME_EVENT, sync);
  }, []);

  return (
    <div className="grid grid-cols-3 gap-2.5">
      {CHOICES.map((id) => {
        const theme = THEMES.find((item) => item.id === id)!;
        const scene = id === "rotate" ? rotationScene().scene : theme.scene;
        return (
          <button
            key={id}
            type="button"
            className="gc-theme-tile"
            aria-pressed={active === id}
            onClick={() => setTheme(id)}
            style={scene ? undefined : { background: theme.swatch }}
            title={id === "rotate" ? t("A different picture each time you open GreenCube") : undefined}
          >
            {scene && <ScenePicture scene={scene} paused />}
            {id === "rotate" && <span className="gc-tile-badge" aria-hidden="true">↻</span>}
            <span>{id === "rotate" ? t("New each time") : t(theme.name)}</span>
          </button>
        );
      })}
    </div>
  );
}
