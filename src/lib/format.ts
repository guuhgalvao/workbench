// Numbers, sizes and dates in the language of the interface (phase 17), by
// the Intl of the WebView: nothing says "pt-BR" in the code any more.

import { getLanguage } from "./i18n";

const cache = new Map<string, Intl.NumberFormat | Intl.DateTimeFormat>();

function cached<T extends Intl.NumberFormat | Intl.DateTimeFormat>(
  kind: string,
  opts: object,
  make: (lang: string) => T,
): T {
  const lang = getLanguage();
  const key = `${kind}|${lang}|${JSON.stringify(opts)}`;
  let f = cache.get(key) as T | undefined;
  if (!f) {
    f = make(lang);
    cache.set(key, f);
  }
  return f;
}

/** 1234567 → "1.234.567" (pt-BR) or "1,234,567" (en). */
export function formatNumber(n: number, opts: Intl.NumberFormatOptions = {}): string {
  return cached("n", opts, (l) => new Intl.NumberFormat(l, opts)).format(n);
}

/** At most `digits` decimals: 1.25 → "1,3" (pt-BR), "1.3" (en). */
export function formatDecimal(n: number, digits = 1): string {
  return formatNumber(n, { maximumFractionDigits: digits });
}

/** "512 bytes", "12 KB", "3,4 MB", "1,2 GB" (1024-based, as Windows). */
export function formatBytes(bytes: number): string {
  if (bytes >= 1024 ** 3) return `${formatDecimal(bytes / 1024 ** 3)} GB`;
  if (bytes >= 1024 ** 2) return `${formatDecimal(bytes / 1024 ** 2)} MB`;
  if (bytes >= 1024) return `${Math.round(bytes / 1024)} KB`;
  return `${bytes} bytes`;
}

/** Up to MB, as the version and download screens always showed. */
export function formatSize(bytes: number): string {
  return bytes >= 1024 ** 3 ? `${formatDecimal(bytes / 1024 ** 2)} MB` : formatBytes(bytes);
}

type DateLike = Date | number | string;
const toDate = (d: DateLike) => (d instanceof Date ? d : new Date(d));

/** "03/12/2026 15:00" style: short date and time of the language. */
export function formatDateTime(d: DateLike): string {
  const o = { dateStyle: "short", timeStyle: "short" } as const;
  return cached("dt", o, (l) => new Intl.DateTimeFormat(l, o)).format(toDate(d));
}

/** The short date alone. */
export function formatDate(d: DateLike): string {
  const o = { dateStyle: "short" } as const;
  return cached("d", o, (l) => new Intl.DateTimeFormat(l, o)).format(toDate(d));
}

/** The short time alone: "14:05" (pt-BR), "2:05 PM" (en). */
export function formatTime(d: DateLike): string {
  const o = { timeStyle: "short" } as const;
  return cached("t", o, (l) => new Intl.DateTimeFormat(l, o)).format(toDate(d));
}
