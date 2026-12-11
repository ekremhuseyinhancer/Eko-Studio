// Boyut birimleri: arayüzde 1 KB = 1000 bayt, 1 MB = 1000 KB (SI). Kesin
// bayt sayısı her zaman yanında gösterilir.

export type SizeUnit = "KB" | "MB";

export const UNIT_BYTES: Record<SizeUnit, number> = { KB: 1000, MB: 1_000_000 };

export function toBytes(value: number, unit: SizeUnit): number {
  return Math.max(1, Math.floor(value * UNIT_BYTES[unit]));
}

export function formatBytes(b: number): string {
  if (b >= 1_000_000) return `${(b / 1_000_000).toLocaleString("tr-TR", { maximumFractionDigits: 2 })} MB`;
  if (b >= 1000) return `${(b / 1000).toLocaleString("tr-TR", { maximumFractionDigits: 1 })} KB`;
  return `${b.toLocaleString("tr-TR")} bayt`;
}

export function formatExact(b: number): string {
  return `${b.toLocaleString("tr-TR")} bayt`;
}

/** Küçülme yüzdesi (pozitif = küçüldü). */
export function reduction(original: number, result: number): number {
  if (original <= 0) return 0;
  return (1 - result / original) * 100;
}

export const isMac = typeof navigator !== "undefined" && /Mac|iPhone|iPad/.test(navigator.platform || navigator.userAgent);

export const modKey = isMac ? "⌘" : "Ctrl";

export function shortcutLabel(s: string): string {
  return isMac ? s.replace(/Ctrl\+/g, "⌘").replace(/Shift\+/g, "⇧").replace(/Alt\+/g, "⌥") : s;
}
