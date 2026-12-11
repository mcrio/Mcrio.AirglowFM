import type { EqSettings } from "./types";

export type EqGains = EqSettings["gainsDb"];

export const EQ_MAX_DB = 12;
/** Band center frequencies in Hz, low to high (as in the Rust engine). */
export const EQ_BANDS_HZ = [60, 230, 910, 3600, 14000] as const;

/** "60 Hz", "3.6 kHz" ("3,6 kHz" in German and the like). */
export function formatHz(hz: number, locale: string): string {
  if (hz < 1000) return `${hz} Hz`;
  return `${(hz / 1000).toLocaleString(locale, { maximumFractionDigits: 1 })} kHz`;
}

export type EqPresetId = "flat" | "bassBoost" | "vocal" | "jazz" | "classical";

/** Presets from the design canvas (dB per band, low to high). Names are `equalizer.preset.<id>`. */
export const EQ_PRESETS: { id: EqPresetId; gainsDb: EqGains }[] = [
  { id: "flat", gainsDb: [0, 0, 0, 0, 0] },
  { id: "bassBoost", gainsDb: [7, 4, 0, 0, 0] },
  { id: "vocal", gainsDb: [-3, 0, 4, 3, -1] },
  { id: "jazz", gainsDb: [4, 2, -2, 2, 5] },
  { id: "classical", gainsDb: [5, 3, -1, 3, 4] },
];

export const DEFAULT_EQ: EqSettings = { enabled: true, gainsDb: [0, 0, 0, 0, 0] };

/** The preset these gains match exactly, or null for a custom curve. */
export function matchingPreset(gains: readonly number[]): EqPresetId | null {
  return EQ_PRESETS.find((p) => p.gainsDb.every((g, i) => g === gains[i]))?.id ?? null;
}

export function clampGain(db: number): number {
  if (!Number.isFinite(db)) return 0;
  return Math.max(-EQ_MAX_DB, Math.min(EQ_MAX_DB, Math.round(db)));
}

/** "+4 dB", "−2 dB" (true minus sign, as in the design), "0 dB". */
export function formatGain(db: number): string {
  return `${db > 0 ? "+" : db < 0 ? "−" : ""}${Math.abs(db)} dB`;
}

/** Accepts whatever was saved (possibly by an older version) and returns valid settings. */
export function normalizeEq(saved: unknown): EqSettings {
  const s = saved as Partial<EqSettings> | null | undefined;
  const gains = Array.isArray(s?.gainsDb) ? s.gainsDb : [];
  return {
    enabled: typeof s?.enabled === "boolean" ? s.enabled : DEFAULT_EQ.enabled,
    gainsDb: DEFAULT_EQ.gainsDb.map((_, i) => clampGain(Number(gains[i] ?? 0))) as EqGains,
  };
}
