import type { Project, Segment } from "./api";
import { counts } from "./blocks";
import { addDays, duration, overlap } from "./format";
import { colour } from "./ui";

const HOUR = 3_600_000;

/** Time worked each day, stacked by project. The timesheet below holds the same numbers as text. */
export function WeekChart({ days, segments, projects }: { days: number[]; segments: Segment[]; projects: Project[] }) {
  const worked = segments.filter(counts);
  const perDay = days.map((day) => {
    const next = addDays(day, 1);
    const sum = (id: number | null) => worked.filter((s) => s.project_id === id).reduce((n, s) => n + overlap(s, day, next), 0);
    const parts = [...projects.map((p) => ({ name: p.name, ms: sum(p.id), fill: colour(p) })), { name: "Unassigned", ms: sum(null), fill: colour() }];
    return { day, parts: parts.filter((p) => p.ms > 0), total: parts.reduce((n, p) => n + p.ms, 0) };
  });
  // Eight hours at least, so a short day does not look like a full one.
  const top = Math.max(8 * HOUR, ...perDay.map((d) => d.total));

  return (
    <div className="week" role="img" aria-label="Time worked on each day of the week">
      {perDay.map(({ day, parts, total }) => (
        <div key={day}>
          <div className="column">
            {parts.map((p) => (
              <span key={p.name} style={{ height: `${(p.ms / top) * 100}%`, background: p.fill }} title={`${p.name}: ${duration(p.ms)}`} />
            ))}
          </div>
          <b>{new Date(day).toLocaleDateString("en-GB", { weekday: "short" })}</b>
          <span className="time meta">{total ? duration(total) : "—"}</span>
        </div>
      ))}
    </div>
  );
}
