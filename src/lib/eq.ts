import type { EqSettings } from "./types";

export type EqGains = EqSettings["gainsDb"];

export const EQ_MAX_DB = 12;
export const EQ_BAND_LABELS = ["60 Hz", "230 Hz", "910 Hz", "3.6 kHz", "14 kHz"] as const;

/** Presets from the design canvas (dB per band, low to high). */
export const EQ_PRESETS: { name: string; gainsDb: EqGains }[] = [
  { name: "Flat", gainsDb: [0, 0, 0, 0, 0] },
  { name: "Bass boost", gainsDb: [7, 4, 0, 0, 0] },
  { name: "Vocal", gainsDb: [-3, 0, 4, 3, -1] },
  { name: "Jazz", gainsDb: [4, 2, -2, 2, 5] },
  { name: "Classical", gainsDb: [5, 3, -1, 3, 4] },
];

export const DEFAULT_EQ: EqSettings = { enabled: true, gainsDb: [0, 0, 0, 0, 0] };

/** Name of the preset these gains match exactly, or null for a custom curve. */
export function matchingPreset(gains: readonly number[]): string | null {
  return EQ_PRESETS.find((p) => p.gainsDb.every((g, i) => g === gains[i]))?.name ?? null;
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
