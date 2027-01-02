/**
 * The Rust side reports errors as English sentences (`error.rs`, `audio/`), sometimes followed by a
 * technical detail after ": ". This turns the known ones into the UI language and keeps the detail
 * as it is. Keep the patterns in step with the Rust messages; unknown messages pass through.
 */
import { i18n } from "../i18n";
import type { MessageSchema } from "../i18n";

type ErrorKey = keyof MessageSchema["errors"];

const PATTERNS: [string, ErrorKey][] = [
  ["Radio Browser request failed", "radioBrowser"],
  ["Can't change the startup setting", "startup"],
  ["This station has no playable stream address", "noStreamAddress"],
  ["Can't connect to the station", "connect"],
  ["Can't read the playlist", "playlistRead"],
  ["This station's stream is encrypted", "encrypted"],
  ["The station's playlist has no stream address", "playlistEmpty"],
  ["The station's playlist points to too many other playlists", "playlistLoop"],
  ["No audio output device found", "noDevice"],
  ["Can't read the audio device's format", "deviceFormat"],
  ["Unsupported audio device format", "deviceUnsupported"],
  ["Can't start audio output", "outputStart"],
  ["Can't open audio output", "outputOpen"],
  ["Audio output is not responding", "outputStuck"],
  ["The station ended the stream", "ended"],
  ["Lost the connection to the station", "lost"],
  ["This link opens a web page", "webPage"],
  ["Unrecognised stream format", "unknownFormat"],
  ["The stream has no audio", "noAudio"],
  ["The stream's audio format is missing", "noAudioFormat"],
  ["Unsupported audio codec", "codec"],
  ["Stream error", "stream"],
  ["Can't save the favorites file", "favoritesSave"],
  ["Can't read the favorites file", "favoritesRead"],
  ["This is not an Airglow FM favorites file", "favoritesFormat"],
  ["This favorites file is from a newer version", "favoritesNewer"],
  ["Can't decode the stream", "decode"],
  ["Can't start decoding", "decodeStart"],
  ["Can't set up resampling", "resample"],
];

/** A backend error (or a thrown value) as a sentence in the UI language. */
export function errorText(e: unknown): string {
  const message = String(e).replace(/^Error: /, "");
  for (const [prefix, key] of PATTERNS) {
    if (!message.startsWith(prefix)) continue;
    const text = i18n.global.t(`errors.${key}`);
    const rest = message.slice(prefix.length);
    // "Can't connect to the station: timed out" keeps the detail; "…, which …" doesn't.
    const detail = rest.startsWith(": ") ? rest.slice(2).trim() : "";
    return detail ? `${text}: ${detail}` : text;
  }
  return message;
}
