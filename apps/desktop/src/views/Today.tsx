import { blocks, type Block } from "../blocks";
import { useApp } from "../context";
import { Dial } from "../Dial";
import { addDays, appName, clock, duration, MINUTE, startOfDay } from "../format";
import { Bars, Chip, colour, Empty, Panel, ProjectSelect, Stat } from "../ui";
import { DayNav } from "./DayNav";

export function Today({ openTimeline }: { openTimeline: () => void }) {
  const { state, run, day, useRange } = useApp();
  const data = useRange(day, addDays(day, 1));
  if (!data) return null;
  const { segments, summary } = data;
  const project = (id: number | null) => state.projects.find((p) => p.id === id);
  const review: Block[] = blocks(segments)
    .filter((b) => b.kind === "active" && b.certainty === "none" && b.end_ms - b.start_ms >= MINUTE)
    .sort((a, b) => b.end_ms - b.start_ms - (a.end_ms - a.start_ms))
    .slice(0, 6);
  const longest = Math.max(0, ...summary.sessions.map((s) => s.end_ms - s.start_ms));
  const unassigned = summary.active_ms - summary.assigned_ms;
  const isToday = day === startOfDay(Date.now());

  return (
    <>
      <DayNav />
      <div className="hero">
        <section className="stack dial-stage">
          <Dial
            day={day}
            segments={segments}
            projects={state.projects}
            sessions={summary.sessions}
            total={duration(summary.active_ms)}
            caption={isToday ? "active today" : "active"}
            now={isToday ? { ms: Date.now(), paused: state.settings.paused } : undefined}
          />
          {segments.length ? (
            <div className="legend">
              <span>
                <i className="dot" style={{ background: colour() }} /> Unassigned
              </span>
              <span>
                <i className="dot" style={{ color: "var(--t-signal)" }} /> Focus session (inner line)
              </span>
            </div>
          ) : (
            <Empty>Nothing recorded for this day. Activity appears here a few seconds after you start working.</Empty>
          )}
        </section>
        <div className="stack">
          <div className="stats">
            <Stat value={duration(summary.active_ms)} label="Active time" help="Not idle, locked or paused" />
            <Stat value={duration(summary.assigned_ms)} label="Assigned to a project" />
            <Stat value={summary.sessions.length} label="Focus sessions" help="25 minutes or more on one project, with breaks of 2 minutes at most" />
            <Stat value={duration(longest)} label="Longest session" />
          </div>
          <Panel title="Projects">
            <Bars
              rows={[
                ...summary.by_project.map((t) => ({ key: String(t.key), label: <Chip project={project(t.key)} />, ms: t.ms, colour: colour(project(t.key)) })),
                ...(unassigned >= MINUTE ? [{ key: "none", label: "Unassigned", ms: unassigned, colour: colour() }] : []),
              ]}
            />
            {summary.active_ms === 0 && <Empty>No time yet.</Empty>}
          </Panel>
        </div>
      </div>
      <Panel
        title="Needs a project"
        actions={
          <button className="btn" onClick={openTimeline}>
            Open timeline
          </button>
        }
      >
        {review.length === 0 && <Empty>Nothing to review.</Empty>}
        {review.map((b) => (
          <div className="review" key={b.ids.join()}>
            <span className="time">{clock(b.start_ms)}</span>
            <span className="truncate">
              {appName(b.app ?? "")}
              <br />
              <span className="meta">
                {duration(b.end_ms - b.start_ms)} {b.titles[0]}
              </span>
            </span>
            <ProjectSelect projects={state.projects} value={null} onChange={(id) => id && run("assign", { ids: b.ids, project_id: id, private: false })} />
          </div>
        ))}
      </Panel>
    </>
  );
}
