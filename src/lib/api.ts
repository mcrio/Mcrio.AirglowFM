/** Typed wrappers for the Rust commands in `src-tauri/src/commands.rs`. */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Category, EqSettings, PlayerEvent, SearchQuery, Station, TrayInfo } from "./types";

export const api = {
  playStation: (station: Pick<Station, "stationuuid" | "url" | "url_resolved">) =>
    invoke<void>("play_station", {
      stationuuid: station.stationuuid,
      url: station.url_resolved || station.url,
    }),
  stop: () => invoke<void>("stop"),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setMuted: (muted: boolean) => invoke<void>("set_muted", { muted }),
  setEqualizer: (settings: EqSettings) => invoke<void>("set_equalizer", { settings }),
  searchStations: (query: SearchQuery) =>
    invoke<Station[]>("search_stations", { query: { hideBroken: true, ...query } }),
  listCategories: (kind: "tags" | "countries" | "languages", limit?: number) =>
    invoke<Category[]>("list_categories", { kind, limit }),
  stationsByUuid: (uuids: string[]) => invoke<Station[]>("stations_by_uuid", { uuids }),
  voteStation: (stationuuid: string) =>
    invoke<{ ok: boolean; message: string }>("vote_station", { stationuuid }),
  /** Opens an http(s) link in the default browser. */
  openUrl: (url: string) => openUrl(url),
  copyText: (text: string) => writeText(text),
  /** The OS's preferred UI languages (BCP 47), most preferred first. */
  systemLocales: () => invoke<string[]>("system_locales"),
  setTrayInfo: (info: TrayInfo) => invoke<void>("set_tray_info", { info }),
  /** The "close to tray" setting the backend uses now (its platform default before the UI sets it). */
  closeToTray: () => invoke<boolean>("close_to_tray"),
  setCloseToTray: (on: boolean) => invoke<void>("set_close_to_tray", { on }),
};

/** Play/Stop picked in the tray menu. */
export function onTrayTogglePlay(handler: () => void): Promise<UnlistenFn> {
  return listen("tray://toggle-play", () => handler());
}

export function onPlayerEvent(handler: (e: PlayerEvent) => void): Promise<UnlistenFn> {
  return listen<PlayerEvent>("player://event", (e) => handler(e.payload));
}
