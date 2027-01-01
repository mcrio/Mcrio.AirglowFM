import { defineStore } from "pinia";
import { computed, ref, watch } from "vue";
import { api, onScheduleTick } from "../lib/api";
import { settingsFile } from "../lib/persist";
import {
  defaultSchedule,
  isOn,
  nextChange,
  normalizeSchedule,
  passedChange,
  type Schedule,
  type ScheduleDay,
} from "../lib/schedule";
import { usePlayerStore } from "./player";

/** The weekly schedule: starts the last station and stops it at the set times. Between those times
 *  the user is in charge, so a manual Stop holds until the next start. The backend's clock drives
 *  it, because webviews slow down the timers of hidden windows. */
export const useScheduleStore = defineStore("schedule", () => {
  const schedule = ref<Schedule>(defaultSchedule());
  /** When the schedule was last checked; start and stop times passed since then are due. */
  const checkedAt = ref(new Date());
  const next = computed(() => (schedule.value.enabled ? nextChange(schedule.value, checkedAt.value) : null));
  /** A station the schedule started, or that has played. If it drops and the player gives up, it is
   *  tried again every minute of the scheduled hours, since nobody may be there to press Play. */
  let keepPlaying: string | null = null;

  async function init() {
    const player = usePlayerStore();
    schedule.value = normalizeSchedule(await settingsFile.get("schedule"));
    watch(
      () => player.state,
      (state) => {
        if (state === "playing") keepPlaying = player.station?.stationuuid ?? null;
      },
    );
    await onScheduleTick(check);
    await api.setScheduleClock(schedule.value.enabled);
    // Opened during the scheduled hours: the start time has passed, so start now.
    checkedAt.value = new Date();
    if (schedule.value.enabled && isOn(schedule.value, checkedAt.value)) start();
  }

  /** False while the schedule is on and outside its hours: a launch at startup then stays silent. */
  function allowsStartup(): boolean {
    return !schedule.value.enabled || isOn(schedule.value, new Date());
  }

  function start() {
    const player = usePlayerStore();
    if (!player.station || player.isActive) return;
    keepPlaying = player.station.stationuuid;
    void player.play(player.station);
  }

  function check() {
    if (!schedule.value.enabled) return;
    const player = usePlayerStore();
    const now = new Date();
    const change = passedChange(schedule.value, checkedAt.value, now);
    checkedAt.value = now;
    if (change === true) start();
    else if (change === false) {
      if (player.isActive) void player.togglePlay();
    } else if (
      player.state === "error" &&
      player.station?.stationuuid === keepPlaying &&
      isOn(schedule.value, now)
    ) {
      start();
    }
  }

  function save(changed: Schedule) {
    schedule.value = changed;
    // Times that passed before this change are not due.
    checkedAt.value = new Date();
    void settingsFile.set("schedule", changed);
  }

  function setEnabled(enabled: boolean) {
    save({ ...schedule.value, enabled });
    void api.setScheduleClock(enabled);
  }

  function setDay(index: number, changes: Partial<ScheduleDay>) {
    save({ ...schedule.value, days: schedule.value.days.map((d, i) => (i === index ? { ...d, ...changes } : d)) });
  }

  /** Gives every day these times; which days are on stays as it is. */
  function setAllTimes({ start, stop }: Pick<ScheduleDay, "start" | "stop">) {
    save({ ...schedule.value, days: schedule.value.days.map((d) => ({ ...d, start, stop })) });
  }

  return { schedule, next, init, allowsStartup, setEnabled, setDay, setAllTimes };
});
