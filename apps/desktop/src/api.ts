import { invoke } from "@tauri-apps/api/core";

export type Settings = {
  record_titles: boolean;
  idle_minutes: number;
  retention_days: number;
  paused: boolean;
  onboarded: boolean;
  theme: string;
  activity_levels: boolean;
  screenshots_per_slot: number;
  screenshots_always: boolean;
  blur_screenshots: boolean;
  notify_screenshots: boolean;
  remind_timer: boolean;
  daily_goal_hours: number;
  weekly_limit_hours: number;
};
export type Slot = { start_ms: number; tracked: number; active: number; keyboard: number; mouse: number };
export type Screenshot = { id: number; taken_ms: number; from_ms: number; to_ms: number; app: string | null };
export type Team = {
  url: string;
  team: string;
  member: string;
  since_ms: number;
  last_sync_ms: number | null;
  error: string | null;
  refused: boolean;
};
/** What joining a team would mean. */
export type TeamPolicy = { team: string; member: string; screenshots_per_slot: number; blur: boolean };
export type Project = { id: number; name: string; client: string; colour: number; billable: boolean; archived: boolean };
export type Rule = { id: number; field: "app" | "title"; pattern: string; project_id: number };
export type Entry = { id: number; project_id: number | null; start_ms: number; end_ms: number | null; note: string };
export type Away = { start_ms: number; end_ms: number; timer: boolean };
export type AppState = {
  settings: Settings;
  projects: Project[];
  rules: Rule[];
  exclusions: { id: number; pattern: string }[];
  running: Entry | null;
  autostart: boolean;
  error: string | null;
  /** What can be undone right now, if anything. */
  undo: string | null;
  away: Away | null;
  limitation: string | null;
  screenshot_limitation: string | null;
  splits_input: boolean;
  team: Team | null;
  data_path: string;
  version: string;
};
export type Certainty = "confirmed" | "entry" | "rule" | "private" | "none";
export type Segment = {
  observation_id: number | null;
  entry_id: number | null;
  start_ms: number;
  end_ms: number;
  kind: "active" | "idle" | "locked" | "unknown" | "excluded" | "manual";
  app: string | null;
  title: string | null;
  project_id: number | null;
  certainty: Certainty;
};
export type Summary = {
  active_ms: number;
  assigned_ms: number;
  by_project: { key: number; ms: number }[];
  by_app: { key: string; ms: number }[];
  sessions: { project_id: number; start_ms: number; end_ms: number }[];
};
export type Timeline = { segments: Segment[]; summary: Summary };

export async function call<T = void>(command: string, args: Record<string, unknown> = {}): Promise<T> {
  // Sample data exists only in the screenshot build; production builds drop this branch.
  if (import.meta.env.VITE_MOCK) {
    const { mock } = await import("./mock");
    return mock(command, args) as T;
  }
  return invoke<T>(command, args);
}
