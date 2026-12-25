// Fictional sample data for screenshots. Never part of a production build.
import type { AppState, Segment, Timeline } from "./api";

const day = new Date().setHours(0, 0, 0, 0);
const query = new URLSearchParams(location.search);
const onboarding = query.has("onboarding");

const state: AppState = {
  settings: {
    record_titles: true, idle_minutes: 5, retention_days: 90, paused: false, onboarded: !onboarding, theme: "system",
    activity_levels: true, screenshots_per_slot: 1, screenshots_always: false, blur_screenshots: false,
    notify_screenshots: true, remind_timer: true, daily_goal_hours: 8, weekly_limit_hours: 40,
  },
  projects: [
    { id: 1, name: "Atlas", client: "Example Freight", colour: 1, billable: true, archived: false },
    { id: 2, name: "Harbour", client: "Sample Rentals", colour: 2, billable: true, archived: false },
    { id: 3, name: "Internal", client: "", colour: 3, billable: false, archived: false },
  ],
  rules: [{ id: 1, field: "title", pattern: "atlas", project_id: 1 }],
  exclusions: ["1password", "bitwarden", "incognito", "inprivate", "keepass"].map((pattern, id) => ({ id, pattern })),
  running: query.has("running") ? { id: 1, project_id: 1, end_ms: null, note: "", start_ms: Date.now() - 4_365_000 } : null,
  autostart: true,
  error: null,
  undo: null,
  away: null,
  limitation: null,
  screenshot_limitation: null,
  splits_input: true,
  team: null,
  data_path: "C:\\Users\\you\\AppData\\Local\\com.vormelacore.tempo\\tempo.db",
  version: "0.5.0",
};

/** Sample data repeats on working days up to today, so the week views have something to show. */
function workdays(from: number, to: number) {
  const days: { start: number; keep: number }[] = [];
  for (const d = new Date(from); d.getTime() < to && d.getTime() <= day; d.setDate(d.getDate() + 1)) {
    if (d.getDay() % 6 !== 0) days.push({ start: d.getTime(), keep: d.getTime() === day ? rows.length : rows.length - (d.getDay() % 3) });
  }
  return days;
}

type Row = [number, number, number, number, Segment["kind"], string | null, string | null, number | null, Segment["certainty"]];
const rows: Row[] = [
  [9, 2, 10, 25, "active", "Code.exe", "timeline.rs - atlas", 1, "rule"],
  [10, 25, 10, 34, "active", "msedge.exe", "Documentation", null, "none"],
  [10, 34, 11, 40, "active", "WindowsTerminal.exe", "atlas: cargo test", 1, "rule"],
  [11, 40, 12, 5, "active", "ms-teams.exe", "Weekly planning", 3, "confirmed"],
  [12, 5, 13, 0, "idle", null, null, null, "none"],
  [13, 0, 14, 20, "active", "Figma.exe", "Booking flow", 2, "confirmed"],
  [14, 20, 14, 45, "active", "chrome.exe", "Issues - booking", null, "none"],
  [15, 0, 16, 10, "active", "Code.exe", "sync.rs - atlas", 1, "rule"],
  [16, 10, 16, 40, "active", "slack.exe", "Team chat", null, "none"],
];

function timeline(from: number, to: number): Timeline {
  const segments: Segment[] = workdays(from, to)
    .flatMap(({ start, keep }, d) =>
      rows.slice(0, keep).map(([h1, m1, h2, m2, kind, app, title, project_id, certainty], i) => ({
        observation_id: d * 100 + i + 1, entry_id: kind === "active" ? d * 100 + i + 1 : null,
        start_ms: start + (h1 * 60 + m1) * 60_000, end_ms: start + (h2 * 60 + m2) * 60_000, kind, app, title, project_id, certainty,
      })),
    )
    .filter((s) => s.start_ms >= from && s.start_ms < to);
  const summary: Timeline["summary"] = { active_ms: 0, assigned_ms: 0, by_project: [], by_app: [], sessions: [] };
  for (const s of segments.filter((x) => x.kind === "active")) {
    const ms = s.end_ms - s.start_ms;
    summary.active_ms += ms;
    const app = summary.by_app.find((t) => t.key === s.app);
    if (app) app.ms += ms;
    else summary.by_app.push({ key: s.app!, ms });
    if (s.project_id === null) continue;
    summary.assigned_ms += ms;
    const project = summary.by_project.find((t) => t.key === s.project_id);
    if (project) project.ms += ms;
    else summary.by_project.push({ key: s.project_id, ms });
    if (ms >= 25 * 60_000) summary.sessions.push({ project_id: s.project_id, start_ms: s.start_ms, end_ms: s.end_ms });
  }
  summary.by_app.sort((a, b) => b.ms - a.ms);
  summary.by_project.sort((a, b) => b.ms - a.ms);
  return { segments, summary };
}

const picture = (label: string) =>
  `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="480" height="270"><rect width="480" height="270" fill="#888"/><rect x="24" y="24" width="432" height="30" fill="#aaa"/><text x="240" y="160" font-size="22" text-anchor="middle">${label}</text></svg>`)}`;

export function mock(command: string, args: Record<string, unknown>): unknown {
  if (command === "app_state") return structuredClone(state);
  if (command === "timeline") return timeline(args.from as number, args.to as number);
  const { from, to } = args as { from: number; to: number };
  const starts = workdays(from, to)
    .flatMap(({ start }) => Array.from({ length: 30 }, (_, i) => start + 9 * 3_600_000 + i * 600_000))
    .filter((t) => t >= from && t < to);
  if (command === "activity") return starts.map((start_ms, i) => ({ start_ms, tracked: 600, active: 180 + ((i * 97) % 380), keyboard: 90 + ((i * 53) % 200), mouse: 120 + ((i * 71) % 250) }));
  if (command === "screenshots") return starts.slice(0, 7).map((t, i) => ({ id: i + 1, taken_ms: t + 240_000, from_ms: t, to_ms: t + 600_000, app: "Code.exe" }));
  if (command === "screenshot_image") return picture(`Sample screenshot ${args.id}`);
  return undefined;
}
