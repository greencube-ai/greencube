import type { WorkbenchAutomation } from "./types";

const MIN_INTERVAL_MINUTES = 5;
const MAX_INTERVAL_MINUTES = 10_080;
const DEFAULT_INTERVAL_MINUTES = 60;
const DEFAULT_HOUR = 9;
const WEEKDAYS = [
  "Sunday",
  "Monday",
  "Tuesday",
  "Wednesday",
  "Thursday",
  "Friday",
  "Saturday",
] as const;

function validTime(value: string): [number, number] {
  const [rawHour, rawMinute] = value.split(":").map(Number);
  const hour = Number.isFinite(rawHour) ? Math.min(23, Math.max(0, rawHour)) : DEFAULT_HOUR;
  const minute = Number.isFinite(rawMinute) ? Math.min(59, Math.max(0, rawMinute)) : 0;
  return [hour, minute];
}

function intervalMs(schedule: string): number {
  const parsed = Number(schedule);
  const minutes = Number.isFinite(parsed)
    ? Math.min(MAX_INTERVAL_MINUTES, Math.max(MIN_INTERVAL_MINUTES, parsed))
    : DEFAULT_INTERVAL_MINUTES;
  return minutes * 60_000;
}

function dailyCandidate(timestamp: number, schedule: string): Date {
  const [hour, minute] = validTime(schedule || "09:00");
  const candidate = new Date(timestamp);
  candidate.setHours(hour, minute, 0, 0);
  return candidate;
}

function weeklyCandidate(timestamp: number, schedule: string): Date {
  const [dayName = "Monday", time = "09:00"] = schedule.split("|");
  const parsedDay = WEEKDAYS.indexOf(dayName as (typeof WEEKDAYS)[number]);
  const desiredDay = parsedDay >= 0 ? parsedDay : 1;
  const candidate = dailyCandidate(timestamp, time);
  const daysBack = (candidate.getDay() - desiredDay + 7) % 7;
  candidate.setDate(candidate.getDate() - daysBack);
  return candidate;
}

/**
 * Returns the scheduled occurrence that should run now, or null when the
 * automation is caught up. Only one missed occurrence is returned so opening
 * GreenCube after a week away never floods the local queue with stale work.
 */
export function automationDueAt(
  automation: WorkbenchAutomation,
  timestamp = Date.now(),
): number | null {
  if (!automation.enabled || automation.trigger === "manual") return null;
  const lastAttempt = Math.max(
    automation.createdAt,
    automation.lastRunAt ?? 0,
    automation.scheduleCursorAt ?? 0,
  );

  if (automation.trigger === "once") {
    const scheduledAt = new Date(automation.schedule).getTime();
    if (!Number.isFinite(scheduledAt) || scheduledAt < automation.createdAt) return null;
    if (lastAttempt >= scheduledAt) return null;
    return scheduledAt <= timestamp ? scheduledAt : null;
  }

  if (automation.trigger === "interval") {
    const dueAt = lastAttempt + intervalMs(automation.schedule);
    return dueAt <= timestamp ? dueAt : null;
  }

  const candidate =
    automation.trigger === "daily"
      ? dailyCandidate(timestamp, automation.schedule)
      : weeklyCandidate(timestamp, automation.schedule);
  if (candidate.getTime() > timestamp) {
    candidate.setDate(candidate.getDate() - (automation.trigger === "daily" ? 1 : 7));
  }

  const scheduledAt = candidate.getTime();
  return scheduledAt >= automation.createdAt && lastAttempt < scheduledAt
    ? scheduledAt
    : null;
}

/**
 * The next occurrence shown in management UI. When a run is overdue, its
 * original due time is returned so the UI can honestly label it "Due now".
 */
export function nextAutomationRunAt(
  automation: WorkbenchAutomation,
  timestamp = Date.now(),
): number | null {
  if (!automation.enabled || automation.trigger === "manual") return null;

  const dueAt = automationDueAt(automation, timestamp);
  if (dueAt !== null) return dueAt;

  if (automation.trigger === "once") {
    const scheduledAt = new Date(automation.schedule).getTime();
    if (!Number.isFinite(scheduledAt) || scheduledAt < automation.createdAt) return null;
    const lastAttempt = Math.max(
      automation.lastRunAt ?? 0,
      automation.scheduleCursorAt ?? 0,
    );
    return lastAttempt >= scheduledAt
      ? null
      : scheduledAt;
  }

  if (automation.trigger === "interval") {
    return Math.max(
      automation.createdAt,
      automation.lastRunAt ?? 0,
      automation.scheduleCursorAt ?? 0,
    ) + intervalMs(automation.schedule);
  }

  const candidate =
    automation.trigger === "daily"
      ? dailyCandidate(timestamp, automation.schedule)
      : weeklyCandidate(timestamp, automation.schedule);
  if (candidate.getTime() <= timestamp || candidate.getTime() < automation.createdAt) {
    candidate.setDate(candidate.getDate() + (automation.trigger === "daily" ? 1 : 7));
  }
  return candidate.getTime();
}

export function isCatchUpRun(scheduledFor: number, timestamp = Date.now()): boolean {
  return timestamp - scheduledFor > 60_000;
}

export function formatAutomationSchedule(automation: WorkbenchAutomation): string {
  switch (automation.trigger) {
    case "manual":
      return "Manual only";
    case "once": {
      const scheduledAt = new Date(automation.schedule);
      return Number.isNaN(scheduledAt.getTime())
        ? "One time"
        : `Once · ${scheduledAt.toLocaleString(undefined, { dateStyle: "medium", timeStyle: "short" })}`;
    }
    case "daily":
      return `Daily at ${automation.schedule || "09:00"}`;
    case "weekly": {
      const [day = "Monday", time = "09:00"] = automation.schedule.split("|");
      return `${day}s at ${time}`;
    }
    case "interval":
      return `Every ${Math.min(MAX_INTERVAL_MINUTES, Math.max(MIN_INTERVAL_MINUTES, Number(automation.schedule) || DEFAULT_INTERVAL_MINUTES))} minutes`;
  }
}

export function formatNextAutomationRun(
  automation: WorkbenchAutomation,
  timestamp = Date.now(),
): string {
  if (!automation.enabled) {
    if (automation.trigger === "once") {
      if (automation.lastRunAt !== null) return "Finished";
      if (automation.scheduleCursorAt !== null) return "Skipped";
    }
    return "Paused";
  }
  if (automation.trigger === "once" && automation.lastRunAt !== null) return "In progress";
  if (automation.trigger === "manual") return "On demand";
  const next = nextAutomationRunAt(automation, timestamp);
  if (next === null) return "Not scheduled";
  if (next <= timestamp) return "Due now";
  return new Date(next).toLocaleString(undefined, {
    dateStyle: "medium",
    timeStyle: "short",
  });
}
