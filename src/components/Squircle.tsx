import { useEffect, useRef, useState, type HTMLAttributes } from "react";
import { getSvgPath } from "figma-squircle";

// G2-continuous corners (Apple-style superellipse). The inner div carries a
// clip-path computed from the live element size; an optional outer wrapper
// carries the filter:drop-shadow so the shadow follows the squircle silhouette.
// (A single element with clip-path + filter would clip its own shadow because
// clip-path's reference area is the border-box.)

interface SquircleProps extends HTMLAttributes<HTMLDivElement> {
  cornerRadius: number;
  cornerSmoothing?: number;
  shadow?: string;
  outerClassName?: string;
}

export default function Squircle({
  cornerRadius,
  cornerSmoothing = 0.6,
  shadow,
  outerClassName,
  className,
  style,
  children,
  ...rest
}: SquircleProps) {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState<{ w: number; h: number } | null>(null);

  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([entry]) => {
      const { width, height } = entry.contentRect;
      const w = Math.round(width);
      const h = Math.round(height);
      setSize((prev) => (prev && prev.w === w && prev.h === h ? prev : { w, h }));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const clipPath = size
    ? `path("${getSvgPath({
        width: size.w,
        height: size.h,
        cornerRadius,
        cornerSmoothing,
      })}")`
    : undefined;

  const inner = (
    <div
      ref={ref}
      className={className}
      style={{
        clipPath,
        borderRadius: clipPath ? undefined : cornerRadius,
        ...style,
      }}
      {...rest}
    >
      {children}
    </div>
  );

  if (!shadow && !outerClassName) return inner;
  return (
    <div
      className={outerClassName}
      style={{
        display: "inline-block",
        maxWidth: "100%",
        ...(shadow ? { filter: shadow } : null),
      }}
    >
      {inner}
    </div>
  );
}
