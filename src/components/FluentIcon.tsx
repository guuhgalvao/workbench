import type React from "react";

import { cn } from "../lib/utils";

/** Segoe Fluent Icons code points used by the app (checked against the font). */
export const G = {
  code: "E943",
  settings: "E713",
  health: "E9D9",
  chevronDown: "E70D",
  folder: "E8B7",
  copy: "E8C8",
  edit: "E70F",
  terminal: "E756",
  check: "E73E",
  refresh: "E72C",
  globe: "E774",
  search: "E721",
  chevronRight: "E76C",
  language: "F2B7",
  color: "E790",
  server: "E968",
  network: "E8CE",
  library: "E8F1",
  power: "E7E8",
  file: "E8A5",
  info: "E946",
  plug: "EA86",
  download: "E896",
  dismiss: "E711",
  delete: "E74D",
  sync: "E895",
  apps: "E71D",
  package: "E7B8",
  mail: "E715",
  share: "E72D",
  sliders: "E9E9",
  devTools: "EC7A",
  add: "E710",
  play: "E768",
  stop: "E71A",
  undo: "E7A7",
  upload: "E898",
  lock: "E72E",
  disk: "EDA2",
  broom: "EA99",
  person: "E77B",
  up: "E74A",
  down: "E74B",
  view: "E890",
  hide: "ED1A",
  gripper: "E76F",
  more: "E712",
  // InfoBar badge: a filled circle with a small glyph on top.
  circle: "F136",
  badgeWarning: "F13C",
  badgeError: "F13D",
  badgeCheck: "F13E",
  badgeInfo: "F13F",
} as const;

export function FluentIcon({
  glyph,
  size = 16,
  className,
  style,
}: {
  glyph: string;
  size?: number;
  className?: string;
  style?: React.CSSProperties;
}) {
  return (
    <span
      aria-hidden
      className={cn("inline-block shrink-0 text-center leading-none", className)}
      style={{ fontFamily: "var(--font-icons)", fontSize: size, width: size, height: size, ...style }}
    >
      {String.fromCharCode(parseInt(glyph, 16))}
    </span>
  );
}
