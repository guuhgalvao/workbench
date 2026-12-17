import { useRef, type KeyboardEvent } from "react";

import { cn } from "../../lib/utils";

/** A segmented control (one choice of a few): a radio group, with the arrow
 * keys moving the choice. */
export function Segmented<V extends string>({
  label,
  options,
  value,
  onChange,
  disabled,
}: {
  label: string;
  options: { value: V; label: string; count?: number }[];
  value: V;
  onChange: (v: V) => void;
  disabled?: boolean;
}) {
  const refs = useRef<(HTMLButtonElement | null)[]>([]);
  const onKey = (e: KeyboardEvent, i: number) => {
    const rtl = getComputedStyle(e.currentTarget).direction === "rtl";
    let step =
      e.key === "ArrowRight" || e.key === "ArrowDown" ? 1 : e.key === "ArrowLeft" || e.key === "ArrowUp" ? -1 : 0;
    if (!step) return;
    if (rtl && (e.key === "ArrowLeft" || e.key === "ArrowRight")) step = -step;
    e.preventDefault();
    const n = options.length;
    const next = (i + step + n) % n;
    onChange(options[next].value);
    refs.current[next]?.focus();
  };
  return (
    <div
      role="radiogroup"
      aria-label={label}
      className="inline-flex rounded-control border border-control-stroke bg-control p-0.5"
    >
      {options.map((o, i) => {
        const on = o.value === value;
        return (
          <button
            key={o.value}
            ref={(el) => {
              refs.current[i] = el;
            }}
            type="button"
            role="radio"
            aria-checked={on}
            tabIndex={on ? 0 : -1}
            disabled={disabled}
            onClick={() => onChange(o.value)}
            onKeyDown={(e) => onKey(e, i)}
            className={cn(
              "segmented-option flex h-7 items-center gap-1.5 rounded-[3px] px-3 text-body transition-colors duration-150",
              on ? "bg-accent text-on-accent" : "text-fg-1 hover:bg-subtle-hover",
            )}
          >
            {o.label}
            {o.count !== undefined && <span className={cn("text-caption", on ? "" : "text-fg-2")}>{o.count}</span>}
          </button>
        );
      })}
    </div>
  );
}
