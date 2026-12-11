/**
 * Publisher details for the About screen. Keep in step with the Flatpak metainfo
 * (`flatpak/*.metainfo.xml`: developer, urls, update_contact; and `LICENSE`).
 */
export const about = {
  appName: "Airglow FM",
  publisher: "TRI Media",
  copyrightYear: "2026",
  website: "https://www.trimedia.rs/",
  supportEmail: "info@trimedia.rs",
  /** Shown under the publisher, in muted text; hidden if empty. */
  developer: "Nikola Josipović",
  /** Version from package.json (vite.config.ts `define`), the one source for every build. */
  version: __APP_VERSION__,
  /** Copyright holders of the app's own code (LICENSE is the MPL 2.0 text). */
  copyrightHolders: "Nikola Josipović and TRI Media",
  /** The license's short name, the same in every language. */
  license: "MPL 2.0",
  radioBrowser: "https://www.radio-browser.info",
} as const;

/** "trimedia.rs" from "https://www.trimedia.rs/". */
export function linkLabel(url: string): string {
  return url.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");
}
