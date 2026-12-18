import type { CSSProperties } from "react";
import { CSS_FONTS, PAGE_H, PAGE_W, type SlideScene } from "../lib/slideScene";

// One slide on screen, drawn from the same scene the saved PowerPoint is built
// from (lib/slideScene.ts): same boxes, fonts, sizes and colours. Sizes are in
// points on a 10-inch page, so they scale with the width the slide is shown at.
const pt = (points: number) => `calc(${points} * 100cqw / ${PAGE_W * 72})`;
const across = (inches: number) => `${(inches / PAGE_W) * 100}%`;
const down = (inches: number) => `${(inches / PAGE_H) * 100}%`;

export default function SlideView({ scene, className = "" }: { scene: SlideScene; className?: string }) {
  return (
    <div
      className={`relative aspect-[16/9] w-full overflow-hidden ${className}`}
      style={{ background: `#${scene.background}`, containerType: "inline-size" } as CSSProperties}
    >
      {scene.items.map((item, at) => {
        const box: CSSProperties = {
          position: "absolute",
          left: across(item.x),
          top: down(item.y),
          width: across(item.w),
          height: down(item.h),
          transform: item.rotate ? `rotate(${item.rotate}deg)` : undefined,
        };
        if (item.kind !== "text") {
          return (
            <span
              key={at}
              aria-hidden="true"
              style={{
                ...box,
                background: item.fill ? `#${item.fill}` : "transparent",
                opacity: item.opacity ?? 1,
                borderRadius: item.kind === "ellipse" ? "50%" : item.radius ? pt(item.radius * 72) : 0,
                boxShadow: item.outline ? `inset 0 0 0 ${pt(item.outline.width)} #${item.outline.color}` : undefined,
              }}
            />
          );
        }
        const lines = item.lines.filter((line) => line.trim());
        return (
          <div
            key={at}
            style={{
              ...box,
              display: "flex",
              flexDirection: "column",
              justifyContent: item.valign === "middle" ? "center" : item.valign === "bottom" ? "flex-end" : "flex-start",
              fontFamily: CSS_FONTS[item.font] ?? item.font,
              fontSize: pt(item.size),
              fontWeight: item.bold ? 700 : 400,
              fontStyle: item.italic ? "italic" : "normal",
              color: `#${item.color}`,
              textAlign: item.align ?? "left",
              letterSpacing: item.spacing ? pt(item.spacing) : undefined,
              lineHeight: 1.2 * (item.lineSpacing ?? 1),
              overflowWrap: "break-word",
            }}
          >
            {lines.map((line, n) => (
              <div
                key={n}
                style={{
                  marginBottom: n < lines.length - 1 && item.gap ? pt(item.gap) : 0,
                  paddingLeft: item.bullet ? pt(item.size * 1.4) : 0,
                  textIndent: item.bullet ? `calc(-1 * ${pt(item.size * 1.4)})` : undefined,
                }}
              >
                {item.bullet && <span style={{ display: "inline-block", width: pt(item.size * 1.4), textIndent: 0 }}>{item.bullet}</span>}
                {line}
              </div>
            ))}
          </div>
        );
      })}
    </div>
  );
}
