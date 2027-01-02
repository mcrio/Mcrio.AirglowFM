import { i18n } from "../i18n";
import { isCustom } from "./customStation";
import type { Station } from "./types";

/** Up to three initials for the logo fallback tile, e.g. "Radio Paradise" → "RP". */
export function initials(name: string): string {
  const words = name
    .replace(/[^\p{L}\p{N}\s]/gu, " ")
    .split(/\s+/)
    .filter(Boolean);
  if (words.length === 0) return "♪";
  if (words.length === 1) return words[0].slice(0, 3).toUpperCase();
  return words
    .slice(0, 2)
    .map((w) => w[0])
    .join("")
    .toUpperCase();
}

const TILE_GRADIENTS = [
  ["#7c3aed", "#14b8a6"],
  ["#f97316", "#db2777"],
  ["#22c55e", "#0e7490"],
  ["#6366f1", "#a21caf"],
  ["#eab308", "#c2410c"],
  ["#0ea5e9", "#7c3aed"],
];

/** Stable gradient per station, so a station's tile color never changes. */
export function tileGradient(seed: string): string {
  let h = 0;
  for (const c of seed) h = (h * 31 + c.charCodeAt(0)) >>> 0;
  const [a, b] = TILE_GRADIENTS[h % TILE_GRADIENTS.length];
  return `linear-gradient(135deg, ${a}, ${b})`;
}

/** "US · eclectic" style subtitle. */
export function stationMeta(s: Station): string {
  if (isCustom(s)) return i18n.global.t("customStation.addedByYou");
  const place = s.countrycode || s.country;
  const tags = s.tags
    .split(",")
    .map((t) => t.trim())
    .filter(Boolean)
    .slice(0, 2)
    .join(", ");
  return [place, tags].filter(Boolean).join(" · ");
}

/** The directory's codec for display: it lists some HLS stations as "UNKNOWN" or with video, "AAC,H.264". */
export function listedCodec(codec: string): string | null {
  const audio = codec.split(",")[0].trim();
  return audio && audio.toUpperCase() !== "UNKNOWN" ? audio : null;
}

export function formatLabel(codec: string | null | undefined, kbps: number | null | undefined): string {
  return [codec, kbps ? i18n.global.t("common.kbps", { n: kbps }) : null].filter(Boolean).join(" ");
}
