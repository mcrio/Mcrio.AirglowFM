/** The weekly play schedule: pure date logic, no Vue or Tauri (tested by `npm test`). All times are
 *  local wall-clock times. */

export interface ScheduleDay {
  on: boolean;
  /** "HH:MM". */
  start: string;
  /** "HH:MM"; at or before `start` means the next day (a bar open from 18:00 to 02:00). */
  stop: string;
}

export interface Schedule {
  enabled: boolean;
  /** Monday first. */
  days: ScheduleDay[];
}

const DAY_MS = 86_400_000;
const TIME = /^([01]\d|2[0-3]):[0-5]\d$/;

/** Off, with office hours filled in so that turning it on is enough to try it. */
export function defaultSchedule(): Schedule {
  return {
    enabled: false,
    days: Array.from({ length: 7 }, (_, i) => ({ on: i < 5, start: "08:00", stop: "17:00" })),
  };
}

/** Saved settings may be missing, or edited by hand: anything invalid falls back to the default. */
export function normalizeSchedule(saved: unknown): Schedule {
  const result = defaultSchedule();
  const raw = saved as Partial<Schedule> | null | undefined;
  if (!raw || typeof raw !== "object" || !Array.isArray(raw.days) || raw.days.length !== 7) return result;
  result.enabled = raw.enabled === true;
  result.days = result.days.map((fallback, i) => {
    const day = raw.days![i] as Partial<ScheduleDay> | null;
    if (!day || !TIME.test(day.start ?? "") || !TIME.test(day.stop ?? "")) return fallback;
    return { on: day.on === true, start: day.start!, stop: day.stop! };
  });
  return result;
}

/** Reads what people type: "8", "8:30", "0830", "17.30", "5 pm". Null when it isn't a time. */
export function parseTime(text: string): string | null {
  const m = /^(\d{1,2})(?:[:.\s]?(\d{2}))?\s*(?:([ap])\.?m?\.?)?$/i.exec(text.trim());
  if (!m) return null;
  let hours = Number(m[1]);
  const minutes = Number(m[2] ?? 0);
  if (m[3]) {
    if (hours < 1 || hours > 12) return null;
    hours = (hours % 12) + (m[3].toLowerCase() === "p" ? 12 : 0);
  }
  if (hours === 24 && minutes === 0) hours = 0;
  return hours > 23 || minutes > 59 ? null : formatTime(hours * 60 + minutes);
}

/** Moves a time by some minutes, wrapping around midnight. */
export function shiftTime(time: string, minutes: number): string {
  return formatTime((((toMinutes(time) + minutes) % 1440) + 1440) % 1440);
}

export function stopsNextDay(day: ScheduleDay): boolean {
  return toMinutes(day.stop) <= toMinutes(day.start);
}

/** Whether the radio should be playing at `at`. */
export function isOn(schedule: Schedule, at: Date): boolean {
  const t = at.getTime();
  return periods(schedule, t, t).some((p) => p.start <= t && t < p.stop);
}

/** What a start or stop time passed after `from`, up to and including `to`, asks for: true to play,
 *  false to stop, null when none passed. After a long gap (the computer slept) only the state the
 *  schedule is in now counts. */
export function passedChange(schedule: Schedule, from: Date, to: Date): boolean | null {
  const since = Math.max(from.getTime(), to.getTime() - 8 * DAY_MS);
  return changes(schedule, since, to.getTime()).length ? isOn(schedule, to) : null;
}

/** The next start or stop after `now`; null when there is none. */
export function nextChange(schedule: Schedule, now: Date): { at: Date; on: boolean } | null {
  const [at] = changes(schedule, now.getTime(), now.getTime() + 8 * DAY_MS);
  return at === undefined ? null : { at: new Date(at), on: isOn(schedule, new Date(at)) };
}

/** Moments in (from, to] where the schedule turns on or off. Days that overlap or touch count as one
 *  period, so Friday's stop at 02:00 doesn't cut into a Saturday that starts at 01:00. */
function changes(schedule: Schedule, from: number, to: number): number[] {
  const moments = new Set(periods(schedule, from, to).flatMap((p) => [p.start, p.stop]));
  return [...moments]
    .filter((t) => t > from && t <= to && isOn(schedule, new Date(t)) !== isOn(schedule, new Date(t - 1)))
    .sort((a, b) => a - b);
}

/** The playing periods of every day from the day before `from` (it may run past midnight) to `to`. */
function periods(schedule: Schedule, from: number, to: number): { start: number; stop: number }[] {
  const result: { start: number; stop: number }[] = [];
  const first = new Date(from);
  for (let offset = -1; ; offset++) {
    // Built from calendar fields, not by adding 24 h, so it holds across daylight saving changes.
    const at = (dayOffset: number, minutes: number) =>
      new Date(first.getFullYear(), first.getMonth(), first.getDate() + dayOffset, 0, minutes);
    const midnight = at(offset, 0);
    if (midnight.getTime() > to) return result;
    const day = schedule.days[(midnight.getDay() + 6) % 7];
    if (!day.on) continue;
    result.push({
      start: at(offset, toMinutes(day.start)).getTime(),
      stop: at(offset + (stopsNextDay(day) ? 1 : 0), toMinutes(day.stop)).getTime(),
    });
  }
}

function toMinutes(time: string): number {
  const [hours, minutes] = time.split(":").map(Number);
  return hours * 60 + minutes;
}

function formatTime(minutes: number): string {
  return `${String(Math.floor(minutes / 60)).padStart(2, "0")}:${String(minutes % 60).padStart(2, "0")}`;
}
