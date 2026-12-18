import type { ReactNode } from "react";
import TurtleMood from "../brand/TurtleMood";

// Nothing here yet, in one voice everywhere (design 09): the turtle, a short
// title, one line on what will appear here, and the one thing to do next.
export default function EmptyState({
  title,
  body,
  action,
  compact = false,
}: {
  title: string;
  body: string;
  action?: ReactNode;
  compact?: boolean;
}) {
  return (
    <div className={"flex items-center justify-center " + (compact ? "py-6" : "h-full min-h-[300px]")}>
      <div className="max-w-[360px] text-center">
        <div className="mx-auto w-fit">
          <TurtleMood mood="calm" width={compact ? 54 : 70} />
        </div>
        <div className="mt-1 text-ink" style={{ fontFamily: "var(--serif)", fontSize: compact ? 17 : 22, lineHeight: 1.2 }}>
          {title}
        </div>
        <div className={"mt-1 leading-snug text-ink-soft " + (compact ? "text-[12.5px]" : "text-[13.5px]")}>{body}</div>
        {action && <div className="mt-3">{action}</div>}
      </div>
    </div>
  );
}
