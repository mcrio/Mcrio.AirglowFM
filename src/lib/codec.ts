/** What the directory says about a station's codec. Pure; tested by `tests/codec.test.mjs`. */

const VIDEO = /^(h\.?26\d|hevc|avc|av1|vp\d|mpeg-?[24]|theora)/i;

/** TV channels are listed with both codecs, "AAC,H.264". Browse leaves them out: this is a radio, and
 *  their video would be downloaded along with the sound. */
export function hasVideo(codec: string): boolean {
  return codec.split(",").some((c) => VIDEO.test(c.trim()));
}

/** The audio codec for display. The directory has "UNKNOWN" where its check couldn't tell. */
export function listedCodec(codec: string): string | null {
  const audio = codec.split(",").map((c) => c.trim()).find((c) => c && !VIDEO.test(c));
  return audio && audio.toUpperCase() !== "UNKNOWN" ? audio : null;
}
