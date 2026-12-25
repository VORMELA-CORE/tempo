import { useState } from "react";
import { blocks, counts } from "../blocks";
import { useApp } from "../context";
import { WeekChart } from "../WeekChart";
import { addDays, duration, overlap, startOfWeek } from "../format";
import { Chip, Empty, Panel, Stat } from "../ui";

export function Reports() {
  const { state, run, useRange } = useApp();
  const [picked, setPicked] = useState<number | null>(null);
  const week = picked ?? startOfWeek(Date.now());
  const setWeek = (next: number) => setPicked(next === startOfWeek(Date.now()) ? null : next);
  const data = useRange(week, addDays(week, 7));
  const days = Array.from({ length: 7 }, (_, i) => addDays(week, i));
  const rows = blocks(data?.segments ?? []).filter((b) => counts(b) && b.project_id !== null);
  // Time over midnight is split, so each day's column matches that day's screen.
  const total = (project: number | null, day = week, days = day === week ? 7 : 1) =>
    rows.filter((b) => project === null || b.project_id === project).reduce((n, b) => n + overlap(b, day, addDays(day, days)), 0);
  const used = state.projects.filter((p) => total(p.id) > 0);
  const billable = used.filter((p) => p.billable).reduce((n, p) => n + total(p.id), 0);
  const cell = (ms: number) => (ms ? duration(ms) : "—");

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
      <div className="stats">
        <Stat value={duration(data?.summary.active_ms ?? 0)} label="Active time" />
        <Stat value={duration(total(null))} label="On projects" />
        <Stat value={duration(billable)} label="Billable" />
      </div>
      <Panel title="Your week">
        <WeekChart days={days} segments={data?.segments ?? []} projects={state.projects} />
      </Panel>
      <Panel title="Timesheet" actions={<button className="btn" onClick={() => run("export", { format: "csv" })}>Export CSV</button>}>
        {used.length === 0 ? (
          <Empty>No project time in this week.</Empty>
        ) : (
          <div className="scroll">
            <table>
              <thead>
                <tr>
                  <th>Project</th>
                  {days.map((d) => (
                    <th className="n" key={d}>
                      {new Date(d).toLocaleDateString("en-GB", { weekday: "short" })}
                    </th>
                  ))}
                  <th className="n">Total</th>
                </tr>
              </thead>
              <tbody>
                {used.map((p) => (
                  <tr key={p.id}>
                    <td>
                      <Chip project={p} />
                    </td>
                    {days.map((d) => (
                      <td className="n" key={d}>
                        {cell(total(p.id, d, 1))}
                      </td>
                    ))}
                    <td className="n">
                      <b>{cell(total(p.id))}</b>
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <p className="meta">Time over midnight counts on each day it falls in.</p>
      </Panel>
    </>
  );
}
