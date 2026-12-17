import { getT, type TextKey } from "../lib/i18n";
import { cn } from "../lib/utils";
import { G } from "./FluentIcon";

export type Status = "ok" | "warning" | "error" | "info";

const look: Record<Status, { color: string; glyph: string; label: TextKey }> = {
  ok: { color: "text-success", glyph: G.badgeCheck, label: "common.status.ok" },
  warning: { color: "text-caution", glyph: G.badgeWarning, label: "common.status.warning" },
  error: { color: "text-critical", glyph: G.badgeError, label: "common.status.error" },
  info: { color: "text-neutral-badge", glyph: G.badgeInfo, label: "common.status.info" },
};

/** The InfoBar badge of WinUI: a colored circle with a glyph. */
export function StatusIcon({
  status,
  size = 16,
  className,
}: {
  status: Status;
  size?: number;
  className?: string;
}) {
  const l = look[status];
  const font = { fontFamily: "var(--font-icons)", fontSize: size, lineHeight: 1 } as const;
  return (
    <span
      role="img"
      aria-label={getT()(l.label)}
      className={cn("status-icon relative inline-block shrink-0", className)}
      style={{ width: size, height: size }}
    >
      <span className={cn("status-circle absolute inset-0", l.color)} style={font} aria-hidden>
        {String.fromCharCode(parseInt(G.circle, 16))}
      </span>
      <span
        className="status-glyph absolute inset-0"
        style={{ ...font, color: "var(--dialog)" }}
        aria-hidden
      >
        {String.fromCharCode(parseInt(l.glyph, 16))}
      </span>
    </span>
  );
}
