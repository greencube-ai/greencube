import { useEffect, useRef, useState } from "react";
import { t } from "../i18n";
import { Btn, Card, Lead, Problem, Row, Seg, SubTitle } from "../components/settings/ui";
import { ScenePicture } from "./ThemeBackdrop";
import { THEMES, THEME_EVENT, currentThemeId, loadWallpaper, motionOn, rotationScene, saveWallpaper, setMotion, setTheme, type ThemeId } from "./themes";

// Settings > You > Theme. Every look as a tile; the scenes are the real drawings.
// "New each time" (the default) is first and shows today's scene; your own picture
// is the last tile. Pictures are for the home screen; chats keep the plain look.

export default function ThemePicker() {
  const [active, setActive] = useState<ThemeId>(currentThemeId);
  const [wallpaper, setWallpaper] = useState(loadWallpaper);
  const [problem, setProblem] = useState<string | null>(null);
  const [motion, setMotionState] = useState(motionOn);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const sync = () => {
      setActive(currentThemeId());
      setMotionState(motionOn());
    };
    window.addEventListener(THEME_EVENT, sync);
    return () => window.removeEventListener(THEME_EVENT, sync);
  }, []);

  async function pickFile(file: File | undefined) {
    if (!file) return;
    setProblem(null);
    try {
      await saveWallpaper(file);
      setWallpaper(loadWallpaper());
      setTheme("wallpaper");
    } catch {
      setProblem(t("Couldn't use that picture. Try a JPG or PNG."));
    }
  }

  return (
    <>
      <SubTitle>{t("Theme")}</SubTitle>
      <Lead className="!mb-3">{t("A picture for your home screen, or a plain look. Chats stay plain so they're easy to read.")}</Lead>
      <Card>
        <div className="grid grid-cols-3 gap-3">
          {THEMES.map((theme) => {
            // "New each time" shows the scene it picked for today.
            const scene = theme.id === "rotate" ? rotationScene().scene : theme.scene;
            return (
              <button
                key={theme.id}
                type="button"
                className="gc-theme-tile"
                aria-pressed={active === theme.id}
                onClick={() => setTheme(theme.id)}
                style={scene ? undefined : { background: theme.swatch }}
                title={theme.id === "rotate" ? t("A different picture each time you open GreenCube") : undefined}
              >
                {scene && <ScenePicture scene={scene} paused />}
                {theme.id === "rotate" && <span className="gc-tile-badge" aria-hidden="true">↻</span>}
                <span>{t(theme.name)}</span>
              </button>
            );
          })}
          <button
            type="button"
            className="gc-theme-tile"
            aria-pressed={active === "wallpaper"}
            onClick={() => (wallpaper ? setTheme("wallpaper") : fileRef.current?.click())}
            style={wallpaper ? { background: `center / cover url(${wallpaper.url})` } : undefined}
          >
            {!wallpaper && <div className="flex h-full items-center justify-center text-[26px] text-ink-faint">+</div>}
            <span>{t("Your picture")}</span>
          </button>
        </div>
        <div className="mt-3 flex items-center gap-2">
          <Btn onClick={() => fileRef.current?.click()}>{wallpaper ? t("Change picture") : t("Choose a picture")}</Btn>
          <span className="text-[12.5px] text-ink-soft">{t("Stays on this PC. Text turns light or dark to suit the picture.")}</span>
        </div>
        {problem && <Problem>{problem}</Problem>}
        <div className="mt-4">
          <Row label={t("Moving pictures")} sub={t("Small movements in the picture. Off by default: they can slow some computers down.")}>
            <Seg
              label={t("Moving pictures")}
              options={[
                { value: false, label: t("Off") },
                { value: true, label: t("On") },
              ]}
              value={motion}
              onChange={(on) => setMotion(on)}
            />
          </Row>
        </div>
        <input
          ref={fileRef}
          type="file"
          accept="image/png,image/jpeg,image/webp"
          className="hidden"
          onChange={(event) => {
            void pickFile(event.target.files?.[0]);
            event.target.value = "";
          }}
        />
      </Card>
    </>
  );
}
