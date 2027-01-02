import assert from "node:assert/strict";
import { test } from "node:test";
import { hasVideo, listedCodec } from "../src/lib/codec.ts";

test("only TV channels have video", () => {
  for (const tv of ["AAC,H.264", "AAC+,H.264", "H.265", "UNKNOWN,H.264", "MP3, hevc"]) assert.ok(hasVideo(tv), tv);
  for (const radio of ["MP3", "AAC", "AAC+", "OGG", "FLAC", "FLV", "UNKNOWN", ""]) assert.ok(!hasVideo(radio), radio);
});

test("shows the audio codec when there is one", () => {
  assert.equal(listedCodec("AAC+"), "AAC+");
  assert.equal(listedCodec("AAC,H.264"), "AAC");
  for (const nothing of ["UNKNOWN", "UNKNOWN,H.264", "H.264", ""]) assert.equal(listedCodec(nothing), null);
});
