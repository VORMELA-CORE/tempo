export const MINUTE = 60_000;

export function duration(ms: number): string {
  if (ms > 0 && ms < MINUTE) return `${Math.round(ms / 1000)}s`;
  const minutes = Math.round(ms / MINUTE);
  return minutes < 60 ? `${minutes}m` : `${Math.floor(minutes / 60)}h ${String(minutes % 60).padStart(2, "0")}m`;
}

export const clock = (ms: number) => new Date(ms).toLocaleTimeString([], { hour: "2-digit", minute: "2-digit" });

export const startOfDay = (ms: number) => new Date(ms).setHours(0, 0, 0, 0);

/** Calendar arithmetic, so days that are 23 or 25 hours long stay correct. */
export function addDays(ms: number, days: number): number {
  const date = new Date(ms);
  date.setDate(date.getDate() + days);
  return date.getTime();
}

export const startOfWeek = (ms: number) => addDays(startOfDay(ms), -((new Date(ms).getDay() + 6) % 7));

export const dayLabel = (ms: number) =>
  new Date(ms).toLocaleDateString("en-GB", { weekday: "long", day: "numeric", month: "long" });

/** How much of a span falls inside `[from, to)`. */
export const overlap = (s: { start_ms: number; end_ms: number }, from: number, to: number) =>
  Math.max(0, Math.min(s.end_ms, to) - Math.max(s.start_ms, from));

export const appName = (app: string) => app.replace(/\.exe$/i, "");

/** The value of a time input, "HH:MM" in local time. */
export const inputTime = (ms: number) => new Date(ms).toTimeString().slice(0, 5);

export const atTime = (day: number, value: string) => {
  const [h, m] = value.split(":").map(Number);
  return new Date(day).setHours(h, m, 0, 0);
};
