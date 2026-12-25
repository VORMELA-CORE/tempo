import { useState, type FormEvent } from "react";
import type { Project } from "../api";
import { useApp } from "../context";
import { addDays, duration, startOfWeek } from "../format";
import { Chip, Empty, Panel, ProjectSelect } from "../ui";

const BLANK: Project = { id: 0, name: "", client: "", colour: 1, billable: false, archived: false };

export function Projects() {
  const { state, run, useRange } = useApp();
  const week = startOfWeek(Date.now());
  const data = useRange(week, addDays(week, 7));
  const [draft, setDraft] = useState<Project>(BLANK);
  const [rule, setRule] = useState({ field: "app", pattern: "", project: null as number | null });

  const save = async (e: FormEvent) => {
    e.preventDefault();
    if (await run("save_project", { project: draft })) setDraft(BLANK);
  };
  const addRule = async (e: FormEvent) => {
    e.preventDefault();
    if (!rule.project) return;
    if (await run("add_rule", { field: rule.field, pattern: rule.pattern, project_id: rule.project })) setRule({ ...rule, pattern: "" });
  };
  const time = (id: number) => data?.summary.by_project.find((t) => t.key === id)?.ms ?? 0;

  return (
    <>
      <Panel title={draft.id ? "Edit project" : "New project"}>
        <form className="row" onSubmit={save}>
          <input required maxLength={80} aria-label="Project name" placeholder="Project name" value={draft.name} onChange={(e) => setDraft({ ...draft, name: e.target.value })} />
          <input aria-label="Client" placeholder="Client (optional)" value={draft.client} onChange={(e) => setDraft({ ...draft, client: e.target.value })} />
          <span className="row" role="radiogroup" aria-label="Colour">
            {[1, 2, 3, 4, 5].map((c) => (
              <button type="button" role="radio" aria-checked={draft.colour === c} aria-label={`Colour ${c}`} key={c} className="swatch" style={{ background: `var(--t-f${c})` }} onClick={() => setDraft({ ...draft, colour: c })} />
            ))}
          </span>
          <label className="row">
            <input type="checkbox" checked={draft.billable} onChange={(e) => setDraft({ ...draft, billable: e.target.checked })} /> Billable
          </label>
          <button className="btn primary">{draft.id ? "Save" : "Add project"}</button>
          {draft.id !== 0 && (
            <button type="button" className="btn" onClick={() => setDraft(BLANK)}>
              Cancel
            </button>
          )}
        </form>
      </Panel>
      <Panel title="This week">
        {state.projects.length === 0 ? (
          <Empty>Add your first project, then assign time to it from Today or the timeline.</Empty>
        ) : (
          <table>
            <thead>
              <tr>
                <th>Project</th>
                <th>Client</th>
                <th>Billable</th>
                <th className="n">This week</th>
                <th />
              </tr>
            </thead>
            <tbody>
              {state.projects.map((p) => (
                <tr key={p.id} className={p.archived ? "archived" : ""}>
                  <td>
                    <Chip project={p} />
                  </td>
                  <td>{p.client || "—"}</td>
                  <td>{p.billable ? "Yes" : "No"}</td>
                  <td className="n">{duration(time(p.id))}</td>
                  <td className="n">
                    <button className="btn" onClick={() => setDraft(p)}>
                      Edit
                    </button>{" "}
                    <button className="btn" onClick={() => run("save_project", { project: { ...p, archived: !p.archived } })}>
                      {p.archived ? "Restore" : "Archive"}
                    </button>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}
      </Panel>
      <Panel title="Automatic rules">
        <p className="muted">A rule assigns matching activity to a project, past and future. Your own corrections always win.</p>
        <form className="row" onSubmit={addRule}>
          <select aria-label="Match on" value={rule.field} onChange={(e) => setRule({ ...rule, field: e.target.value })}>
            <option value="app">Application contains</option>
            <option value="title">Window title contains</option>
          </select>
          <input required aria-label="Text to match" placeholder={rule.field === "app" ? "for example: figma" : "for example: atlas"} value={rule.pattern} onChange={(e) => setRule({ ...rule, pattern: e.target.value })} />
          <ProjectSelect projects={state.projects} value={rule.project} onChange={(project) => setRule({ ...rule, project })} />
          <button className="btn" disabled={!rule.project}>
            Add rule
          </button>
        </form>
        {rule.field === "title" && !state.settings.record_titles && <p className="warn">Window titles are not being recorded, so title rules will not match. Turn them on in Settings.</p>}
        {state.rules.map((r) => (
          <div className="line" key={r.id}>
            <span>
              {r.field === "app" ? "Application" : "Title"} contains “{r.pattern}”
            </span>
            <Chip project={state.projects.find((p) => p.id === r.project_id)} />
            <button className="btn" onClick={() => run("delete_rule", { id: r.id })}>
              Remove
            </button>
          </div>
        ))}
      </Panel>
    </>
  );
}
