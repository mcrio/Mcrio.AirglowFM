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
  /** "Developed by" credit; the row is hidden if this is empty. */
  developer: "Nikola Josipović",
  /** Version from package.json (vite.config.ts `define`), the one source for every build. */
  version: __APP_VERSION__,
  /** Copyright holders, as in LICENSE (MIT). */
  copyrightHolders: "Nikola Josipović and TRI Media",
  sourceCode: "https://github.com/mcrio/Mcrio.AirglowFM",
  radioBrowser: "https://www.radio-browser.info",
} as const;

/** "trimedia.rs" from "https://www.trimedia.rs/". */
export function linkLabel(url: string): string {
  return url.replace(/^https?:\/\/(www\.)?/i, "").replace(/\/$/, "");
}
