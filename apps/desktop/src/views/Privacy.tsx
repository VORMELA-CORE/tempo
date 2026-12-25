import { useState, type FormEvent } from "react";
import { useApp } from "../context";
import { addDays, startOfDay } from "../format";
import { ConfirmButton, Panel } from "../ui";

const isoDay = (ms: number) => new Date(ms).toLocaleDateString("en-CA");

export function Privacy() {
  const { state, run, notify } = useApp();
  const [pattern, setPattern] = useState("");
  const [from, setFrom] = useState(isoDay(Date.now()));
  const [to, setTo] = useState(isoDay(Date.now()));

  const exclude = async (e: FormEvent) => {
    e.preventDefault();
    if (await run("add_exclusion", { pattern })) setPattern("");
  };
  const deleteDays = () => {
    const start = startOfDay(new Date(`${from}T00:00`).getTime());
    const end = addDays(new Date(`${to}T00:00`).getTime(), 1);
    run("delete_range", { from: start, to: end }).then((ok) => ok && notify("Deleted"));
  };

  return (
    <>
      <div className="cols">
        <Panel title="Recorded on this computer">
          <ul>
            <li>The application in focus, and when</li>
            <li>Window titles: {state.settings.record_titles ? "on" : "off"}</li>
            <li>Idle time and screen lock, from the operating system</li>
            <li>Keyboard and mouse activity levels: {state.settings.activity_levels ? "on" : "off"}</li>
            <li>Screenshots: {state.settings.screenshots_per_slot ? `${state.settings.screenshots_per_slot} every ten minutes` : "off"}</li>
            <li>Your projects, rules, corrections and entries</li>
          </ul>
        </Panel>
        <Panel title="Never collected">
          <p className="muted">Which keys you press, what you type, where the pointer moves, screen video, sound, clipboard, camera or location.</p>
          <p className="muted">
            {state.team
              ? `You are in the team ${state.team.team}: tracked time, activity and screenshots are sent to ${state.team.url}.`
              : "You are not in a team, so nothing is sent anywhere."}
          </p>
          <p className="meta">Database: {state.data_path}. Screenshots are in the folder “screens” beside it. Neither is encrypted; use your disk's encryption.</p>
        </Panel>
      </div>
      <Panel title="Never record">
        <p className="muted">If the application in focus or its window title contains one of these, only an anonymous “Excluded” block is kept and no screenshot is taken. A matching window that is visible but not in focus can still appear in a screenshot. Private-window matching by title is best effort.</p>
        <form className="row" onSubmit={exclude}>
          <input required minLength={2} aria-label="Text to exclude" placeholder="for example: banking" value={pattern} onChange={(e) => setPattern(e.target.value)} />
          <button className="btn">Add exclusion</button>
        </form>
        <div className="row">
          {state.exclusions.map((x) => (
            <span className="tag" key={x.id}>
              {x.pattern}
              <button aria-label={`Remove ${x.pattern}`} onClick={() => run("delete_exclusion", { id: x.id })}>
                ×
              </button>
            </span>
          ))}
        </div>
      </Panel>
      <Panel title="Your data">
        <div className="row">
          <button className="btn" onClick={() => run("export", { format: "json" })}>
            Export everything (JSON)
          </button>
          <button className="btn" onClick={() => run("export", { format: "csv" })}>
            Export timeline (CSV)
          </button>
        </div>
        <div className="row">
          <label>
            From <input type="date" value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            To <input type="date" value={to} min={from} onChange={(e) => setTo(e.target.value)} />
          </label>
          <ConfirmButton disabled={!from || !to || to < from} onConfirm={deleteDays}>
            Delete these days
          </ConfirmButton>
        </div>
        <div className="row">
          <ConfirmButton onConfirm={() => run("delete_all").then((ok) => ok && notify("All activity, entries, projects and rules deleted"))}>Delete everything</ConfirmButton>
        </div>
        <p className="meta">Deletion cannot be undone. Copies in your own backups or exports are not affected. A team server drops what you delete from the last 14 days at the next send; older data stays there until your team removes it.</p>
      </Panel>
    </>
  );
}
