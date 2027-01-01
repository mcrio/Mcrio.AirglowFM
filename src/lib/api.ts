/** Typed wrappers for the Rust commands in `src-tauri/src/commands.rs`. */
import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { writeText } from "@tauri-apps/plugin-clipboard-manager";
import { openUrl } from "@tauri-apps/plugin-opener";
import type {
  Category,
  EqSettings,
  FileDialogText,
  MediaCommand,
  MediaInfo,
  PlayerEvent,
  SearchQuery,
  Station,
  StreamCheck,
  TrayInfo,
} from "./types";

export const api = {
  playStation: (station: Pick<Station, "stationuuid" | "url" | "url_resolved">) =>
    invoke<void>("play_station", {
      stationuuid: station.stationuuid,
      url: station.url_resolved || station.url,
    }),
  /** Gets the first sound from a stream or playlist link without playing it; rejects if there is none. */
  checkStream: (url: string) => invoke<StreamCheck>("check_stream", { url }),
  stop: () => invoke<void>("stop"),
  /** Null turns the sleep timer off. `sleepTimer` player events report the minutes left. */
  setSleepTimer: (minutes: number | null) => invoke<void>("set_sleep_timer", { minutes }),
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setMuted: (muted: boolean) => invoke<void>("set_muted", { muted }),
  setNormalizeVolume: (on: boolean) => invoke<void>("set_normalize_volume", { on }),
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
  /** What the system media controls show (MPRIS, Windows media flyout, macOS Now Playing). */
  setMediaInfo: (info: MediaInfo) => invoke<void>("set_media_info", { info }),
  /** The "close to tray" setting the backend uses now (its platform default before the UI sets it). */
  closeToTray: () => invoke<boolean>("close_to_tray"),
  setCloseToTray: (on: boolean) => invoke<void>("set_close_to_tray", { on }),
  /** Turns the schedule's once-a-minute tick on or off (see `onScheduleTick`). */
  setScheduleClock: (on: boolean) => invoke<void>("set_schedule_clock", { on }),
  /** Whether the system opens the app at sign-in; null where it can't be asked (Flatpak). */
  startupEnabled: () => invoke<boolean | null>("startup_enabled"),
  /** `reason` is shown by desktops that ask the user first. */
  setStartupEnabled: (on: boolean, reason: string) => invoke<void>("set_startup_enabled", { on, reason }),
  /** True once if the system opened the app at sign-in. */
  takeStartupLaunch: () => invoke<boolean>("take_startup_launch"),
  /** Asks where to save the stations; false if the user cancelled. */
  exportFavorites: (stations: Station[], fileName: string, text: FileDialogText) =>
    invoke<boolean>("export_favorites", { stations, fileName, text }),
  /** Asks for a favorites file and returns its stations; null if the user cancelled. */
  importFavorites: (text: FileDialogText) => invoke<Station[] | null>("import_favorites", { text }),
};

/** A new minute started; sent only while the schedule clock is on. */
export function onScheduleTick(handler: () => void): Promise<UnlistenFn> {
  return listen("schedule://tick", () => handler());
}

/** Play/Stop picked in the tray menu. */
export function onTrayTogglePlay(handler: () => void): Promise<UnlistenFn> {
  return listen("tray://toggle-play", () => handler());
}

/** The system opened the app at sign-in while it was already running. */
export function onStartupLaunch(handler: () => void): Promise<UnlistenFn> {
  return listen("startup://play", () => handler());
}

/** A media key or the system media controls asked for play, pause, play/pause or stop. */
export function onMediaCommand(handler: (command: MediaCommand) => void): Promise<UnlistenFn> {
  return listen<MediaCommand>("media://command", (e) => handler(e.payload));
}

export function onPlayerEvent(handler: (e: PlayerEvent) => void): Promise<UnlistenFn> {
  return listen<PlayerEvent>("player://event", (e) => handler(e.payload));
}
