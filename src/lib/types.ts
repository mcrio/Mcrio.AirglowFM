/** Radio Browser station, as passed through by the Rust backend (API field names). Stations added by URL
 *  have the same shape, mostly empty (`lib/customStation.ts`). */
export interface Station {
  stationuuid: string;
  name: string;
  url: string;
  url_resolved: string;
  homepage: string;
  favicon: string;
  tags: string;
  country: string;
  countrycode: string;
  state: string;
  language: string;
  languagecodes: string;
  votes: number;
  codec: string;
  bitrate: number;
  hls: number;
  lastcheckok: number;
  lastchecktime_iso8601: string;
  clickcount: number;
  clicktrend: number;
}

/** Mirrors `audio::check::StreamCheck`: what a tested stream link turned out to be. */
export interface StreamCheck {
  name: string | null;
  codec: string;
  bitrateKbps: number | null;
}

/** Mirrors `favorites::FileDialogText`. */
export interface FileDialogText {
  title: string;
  /** Name of the file type in the dialog's filter. */
  fileType: string;
}

export interface Category {
  name: string;
  code?: string;
  iso_639?: string;
  stationcount: number;
}

export type SortOrder = "popular" | "trending" | "topVoted" | "name" | "random";

export interface SearchQuery {
  name?: string;
  tag?: string;
  countrycode?: string;
  language?: string;
  order?: SortOrder;
  codec?: string;
  bitrateMin?: number;
  hideBroken?: boolean;
  limit?: number;
  offset?: number;
}

export interface EqSettings {
  enabled: boolean;
  /** dB per band, -12..12: 60 Hz, 230 Hz, 910 Hz, 3.6 kHz, 14 kHz */
  gainsDb: [number, number, number, number, number];
}

export type PlayerState = "connecting" | "reconnecting" | "playing" | "stopped" | "error";

export type PlayerEvent =
  | {
      kind: "state";
      stationId: string;
      state: PlayerState;
      codec: string | null;
      bitrateKbps: number | null;
      message: string | null;
    }
  | { kind: "title"; stationId: string; title: string }
  /** 0 minutes: the sleep timer has just stopped the radio. `fading`: the music is fading out. */
  | { kind: "sleepTimer"; minutesLeft: number; fading: boolean };

/** Mirrors `tray::TrayInfo`: the tray menu's contents in the UI language. */
export interface TrayInfo {
  station: string | null;
  /** Song title or a state such as "Reconnecting…". */
  status: string | null;
  /** Playing or connecting: the menu offers Stop. */
  playing: boolean;
  labels: { play: string; stop: string; show: string; hide: string; quit: string };
}

/** Mirrors `media_controls::MediaInfo`: what the system media controls show, in the UI language. */
export interface MediaInfo {
  station: string | null;
  song: string | null;
  /** Shown under the station when there is no song: "Connecting…", "Live", ... */
  status: string | null;
  artUrl: string | null;
  /** "playing" covers connecting and reconnecting; "paused" is a picked station that isn't playing. */
  playback: "stopped" | "paused" | "playing";
}

/** A media key or system media control (`media://command`). */
export type MediaCommand = "play" | "pause" | "toggle" | "stop";
