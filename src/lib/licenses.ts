/** Shape of `src/generated/licenses.json`, written by `scripts/gen-licenses.mjs`. */
export interface LicensedPackage {
  name: string;
  version: string;
  kind: "rust" | "npm" | "native";
  /** SPDX expression as the package declares it. */
  license: string;
  repository: string;
  /** Keys into `texts`: the package's own license files, as published. */
  texts: string[];
}

export interface LicenseData {
  packages: LicensedPackage[];
  texts: Record<string, string>;
}

/** About 1 MB, so it loads only when the licenses list opens. */
export async function loadLicenses(): Promise<LicenseData> {
  const mod = await import("../generated/licenses.json");
  return mod.default as LicenseData;
}
