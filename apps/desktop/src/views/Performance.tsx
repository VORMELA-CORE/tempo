import { useState } from "react";
import type { Segment } from "../api";
import { useApp } from "../context";
import { addDays, duration, startOfWeek } from "../format";
import { percent, shown, useSlots } from "../monitor";
import { Empty, Meter, Panel, Stat } from "../ui";

const HOUR = 3_600_000;
const length = (segments: Segment[]) => segments.reduce((n, s) => n + s.end_ms - s.start_ms, 0);

export function Performance() {
  const { state, useRange } = useApp();
  const [picked, setPicked] = useState<number | null>(null);
  const week = picked ?? startOfWeek(Date.now());
  const setWeek = (next: number) => setPicked(next === startOfWeek(Date.now()) ? null : next);
  const data = useRange(week, addDays(week, 7));
  const slots = useSlots(week, addDays(week, 7));
  const days = Array.from({ length: 7 }, (_, i) => addDays(week, i));
  const worked = (data?.segments ?? []).filter((s) => s.entry_id !== null);
  const rows = days.map((day) => {
    const end = addDays(day, 1);
    // Cut at midnight, so each row matches that day's screen.
    const segments = worked
      .filter((s) => s.start_ms < end && s.end_ms > day)
      .map((s) => ({ ...s, start_ms: Math.max(s.start_ms, day), end_ms: Math.min(s.end_ms, end) }));
    return {
      day,
      worked: length(segments),
      manual: length(segments.filter((s) => s.observation_id === null)),
      slots: slots.filter((s) => s.start_ms >= day && s.start_ms < end),
    };
  });
  const total = length(worked);
  const manual = length(worked.filter((s) => s.observation_id === null));
  const { daily_goal_hours: goal, weekly_limit_hours: limit, activity_levels: counting } = state.settings;
  const name = (day: number) => new Date(day).toLocaleDateString("en-GB", { weekday: "short", day: "numeric" });

  return (
    <>
      <div className="row">
        <button className="btn" aria-label="Previous week" onClick={() => setWeek(addDays(week, -7))}>
          ‹
        </button>
        <button className="btn" aria-label="Next week" disabled={week >= startOfWeek(Date.now())} onClick={() => setWeek(addDays(week, 7))}>
          ›
        </button>
        <strong>Week of {new Date(week).toLocaleDateString("en-GB", { day: "numeric", month: "long" })}</strong>
      </div>
      {!counting && <p className="meta">Activity levels are off. You can turn them on in Settings.</p>}
      <div className="stats">
        <Stat value={duration(total)} label="Timer and entries" />
        <Stat value={shown(percent(slots))} label="Activity" help="Share of counted seconds in which the keyboard or mouse was used" />
        {state.splits_input && <Stat value={shown(percent(slots, "keyboard"))} label="Keyboard" />}
        {state.splits_input && <Stat value={shown(percent(slots, "mouse"))} label="Mouse" />}
        <Stat value={total ? `${Math.round((manual / total) * 100)}%` : "—"} label="Added by hand" help="Time in entries with no recorded activity behind it" />
      </div>
      {limit > 0 && (
        <Panel title="Weekly limit">
          <div className="row">
            <Meter value={(total / (limit * HOUR)) * 100} />
            <span>
              {duration(total)} of {limit}h
            </span>
          </div>
        </Panel>
      )}
      <Panel title="Day by day">
        {total === 0 && slots.length === 0 ? (
          <Empty>Nothing to measure yet. Start a timer and work for a few minutes.</Empty>
        ) : (
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>Day</th>
                  <th className="n">Worked</th>
                  {goal > 0 && <th>Daily goal of {goal}h</th>}
                  <th>Activity</th>
                  <th className="n">By hand</th>
                </tr>
              </thead>
              <tbody>
                {rows.map((r) => {
                  const activity = percent(r.slots);
                  return (
                    <tr key={r.day}>
                      <td>{name(r.day)}</td>
                      <td className="n">{r.worked ? duration(r.worked) : "—"}</td>
                      {goal > 0 && (
                        <td>
                          <Meter value={(r.worked / (goal * HOUR)) * 100} />
                        </td>
                      )}
                      <td>
                        <span className="row">
                          <Meter value={activity ?? 0} />
                          {shown(activity)}
                        </span>
                      </td>
                      <td className="n">{r.manual ? duration(r.manual) : "—"}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
        <p className="meta">
          Activity shows how often the keyboard or mouse was used, not how good the work was. Reading, thinking and calls score low.
        </p>
      </Panel>
    </>
  );
}
