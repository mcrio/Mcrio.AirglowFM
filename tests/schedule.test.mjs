// Run with `npm test` (Node 22.18+ strips the types from the imported file).
process.env.TZ = "Europe/Belgrade";
import assert from "node:assert/strict";
import { test } from "node:test";
import {
  defaultSchedule,
  isOn,
  nextChange,
  normalizeSchedule,
  parseTime,
  passedChange,
  shiftTime,
} from "../src/lib/schedule.ts";

// 2027-01-04 is a Monday.
const at = (day, time) => new Date(`2027-01-${String(day).padStart(2, "0")}T${time}:00`);
const office = { ...defaultSchedule(), enabled: true };
const only = (days) => ({
  enabled: true,
  days: office.days.map((d, i) => (days[i] ? { on: true, start: days[i][0], stop: days[i][1] } : { ...d, on: false })),
});

test("is off by default", () => {
  assert.equal(defaultSchedule().enabled, false);
  assert.equal(normalizeSchedule(undefined).enabled, false);
});

test("office hours", () => {
  assert.equal(isOn(office, at(4, "07:59")), false);
  assert.equal(isOn(office, at(4, "08:00")), true);
  assert.equal(isOn(office, at(4, "17:00")), false);
  assert.equal(isOn(office, at(9, "12:00")), false); // Saturday
  assert.equal(passedChange(office, at(4, "07:59"), at(4, "08:00")), true);
  assert.equal(passedChange(office, at(4, "08:00"), at(4, "08:01")), null);
  assert.equal(passedChange(office, at(4, "16:59"), at(4, "17:00")), false);
});

test("times missed during sleep apply on wake", () => {
  assert.equal(passedChange(office, at(4, "18:00"), at(5, "09:00")), true);
  // Awake in hours both times, but a stop and a start passed in between.
  assert.equal(passedChange(office, at(4, "16:00"), at(5, "09:00")), true);
  assert.equal(passedChange(office, at(4, "09:00"), at(4, "20:00")), false);
  assert.equal(passedChange(office, at(4, "18:00"), at(4, "23:00")), null);
  assert.equal(passedChange(office, new Date("2026-06-01T12:00"), at(4, "09:00")), true);
});

test("past midnight, overlapping and touching days", () => {
  const bar = only({ 4: ["18:00", "02:00"], 5: ["01:00", "03:00"] });
  assert.equal(isOn(bar, at(9, "00:30")), true);
  assert.equal(passedChange(bar, at(9, "01:59"), at(9, "02:00")), null);
  assert.equal(passedChange(bar, at(9, "02:59"), at(9, "03:00")), false);
  const sunday = only({ 6: ["20:00", "04:00"] });
  assert.equal(isOn(sunday, at(4, "03:00")), true);
  const nonstop = only(Array(7).fill(["00:00", "00:00"]));
  assert.equal(isOn(nonstop, at(6, "00:00")), true);
  assert.equal(nextChange(nonstop, at(6, "12:00")), null);
});

test("next change", () => {
  assert.deepEqual(nextChange(office, at(8, "17:00")), { at: at(11, "08:00"), on: true });
  assert.deepEqual(nextChange(office, at(8, "12:00")), { at: at(8, "17:00"), on: false });
  assert.equal(nextChange(only({}), at(8, "12:00")), null);
  // A single weekly day, asked right after it started and stopped.
  const monday = only({ 0: ["08:00", "09:00"] });
  assert.deepEqual(nextChange(monday, at(4, "09:00")), { at: at(11, "08:00"), on: true });
});

test("keeps wall-clock times across daylight saving changes", () => {
  const sunday = only({ 6: ["01:00", "08:00"] });
  for (const date of ["2027-03-28", "2027-10-31"]) {
    assert.equal(isOn(sunday, new Date(`${date}T07:59`)), true);
    assert.equal(isOn(sunday, new Date(`${date}T08:00`)), false);
  }
});

test("reads typed times", () => {
  const cases = { 8: "08:00", "8:30": "08:30", "0830": "08:30", 830: "08:30", "17.30": "17:30", "5 pm": "17:00" };
  Object.assign(cases, { "12am": "00:00", "12:15 PM": "12:15", "24:00": "00:00", " 7 ": "07:00" });
  for (const [text, time] of Object.entries(cases)) assert.equal(parseTime(text), time, text);
  for (const text of ["", "25", "8:75", "13pm", "0am", "abc", "24:30"]) assert.equal(parseTime(text), null, text);
  assert.equal(shiftTime("23:50", 15), "00:05");
  assert.equal(shiftTime("00:00", -15), "23:45");
});

test("repairs damaged settings", () => {
  const saved = structuredClone(office);
  saved.days[2] = { on: true, start: "99:00", stop: "10:00" };
  assert.deepEqual(normalizeSchedule(saved), office);
  assert.deepEqual(normalizeSchedule({ enabled: true, days: [] }), defaultSchedule());
});
