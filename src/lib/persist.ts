/**
 * Local persistence through tauri-plugin-store (JSON files in the app data folder).
 * - settings.json: theme, language, volume, mute, volume normalization, equalizer, Browse filters, last station,
 *                  weekly schedule, play on startup, recently used genres/countries/languages
 * - library.json:  favorites, recently played
 * - history.json:  song history
 */
import { LazyStore } from "@tauri-apps/plugin-store";

export const settingsFile = new LazyStore("settings.json", { defaults: {}, autoSave: 300 });
export const libraryFile = new LazyStore("library.json", { defaults: {}, autoSave: 300 });
export const historyFile = new LazyStore("history.json", { defaults: {}, autoSave: 300 });
