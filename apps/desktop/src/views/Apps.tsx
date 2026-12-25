import { useState } from "react";
import { useApp } from "../context";
import { addDays, appName, startOfDay, startOfWeek } from "../format";
import { Bars, Empty, Panel, ProjectSelect } from "../ui";

export function Apps() {
  const { state, run, useRange, notify } = useApp();
  const [range, setRange] = useState<"day" | "week">("day");
  const from = range === "day" ? startOfDay(Date.now()) : startOfWeek(Date.now());
  const data = useRange(from, addDays(from, range === "day" ? 1 : 7));

  return (
    <Panel
      title="Applications"
      actions={
        <select aria-label="Period" value={range} onChange={(e) => setRange(e.target.value as "day" | "week")}>
          <option value="day">Today</option>
          <option value="week">This week</option>
        </select>
      }
    >
      {!data?.summary.by_app.length && <Empty>No applications recorded in this period.</Empty>}
      <Bars
        rows={(data?.summary.by_app ?? []).map((t) => ({
          key: t.key,
          label: (
            <span className="app-name" data-initial={appName(t.key)[0]}>
              {appName(t.key)}
            </span>
          ),
          ms: t.ms,
          colour: "var(--t-accent)",
          action: (
            <span className="row">
              <ProjectSelect
                projects={state.projects}
                value={state.rules.find((r) => r.field === "app" && r.pattern === t.key)?.project_id ?? null}
                placeholder="Always assign to…"
                onChange={(id) => id && run("add_rule", { field: "app", pattern: t.key, project_id: id }).then((ok) => ok && notify("Rule added"))}
              />
              <button className="btn" title="Stop recording this application from now on" onClick={() => run("add_exclusion", { pattern: t.key }).then((ok) => ok && notify(`${appName(t.key)} will not be recorded`))}>
                Exclude
              </button>
            </span>
          ),
        }))}
      />
    </Panel>
  );
}
