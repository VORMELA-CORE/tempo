import { useState } from "react";
import type { Away } from "./api";
import { useApp } from "./context";
import { clock, duration } from "./format";
import { ProjectSelect } from "./ui";

/** Asks what should happen to time the user spent away from the computer. */
export function AwayPrompt({ away }: { away: Away }) {
  const { state, run } = useApp();
  const [project, setProject] = useState<number | null>(null);
  const answer = (choice: "keep" | "add" | "remove" | "stop") =>
    run("answer_away", { end_ms: away.end_ms, answer: choice, project_id: choice === "add" ? project : null });
  const period = `${clock(away.start_ms)} to ${clock(away.end_ms)} (${duration(away.end_ms - away.start_ms)})`;

  return (
    <section className="away" aria-label="Time away">
      {away.timer ? (
        <>
          <p>
            Your timer kept running while you were away from <b>{period}</b>.
          </p>
          <div className="row">
            <button className="btn primary" onClick={() => answer("remove")}>
              Remove that time
            </button>
            <button className="btn" onClick={() => answer("stop")}>
              Stop timer at {clock(away.start_ms)}
            </button>
            <button className="btn" onClick={() => answer("keep")}>
              Keep it
            </button>
          </div>
        </>
      ) : (
        <>
          <p>
            You were away from <b>{period}</b>. Count it as work?
          </p>
          <div className="row">
            <ProjectSelect projects={state.projects} value={project} onChange={setProject} placeholder="No project" />
            <button className="btn primary" onClick={() => answer("add")}>
              Add this time
            </button>
            <button className="btn" onClick={() => answer("keep")}>
              Leave as away
            </button>
          </div>
        </>
      )}
    </section>
  );
}
