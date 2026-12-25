import { useState, type FormEvent } from "react";
import { call, type Settings, type Team, type TeamPolicy } from "../api";
import { useApp } from "../context";
import { clock } from "../format";
import { Panel } from "../ui";

/** Screenshots, activity levels, goals and the team link. */
export function Monitoring({ save }: { save: (change: Partial<Settings>) => void }) {
  const { state } = useApp();
  const s = state.settings;
  const managed = state.team !== null;
  const check = (label: string, key: "activity_levels" | "screenshots_always" | "blur_screenshots" | "notify_screenshots" | "remind_timer", disabled = false) => (
    <label className="line">
      <span>{label}</span>
      <input type="checkbox" checked={s[key]} disabled={disabled} onChange={(e) => save({ [key]: e.target.checked })} />
    </label>
  );
  return (
    <>
      <Panel title="Screenshots and activity">
        {managed && <p className="meta">Your team chooses how often screenshots are taken and whether they are blurred.</p>}
        {state.screenshot_limitation && <p className="warn">{state.screenshot_limitation}</p>}
        <label className="line">
          <span>Screenshots every ten minutes</span>
          <select value={s.screenshots_per_slot} disabled={managed} onChange={(e) => save({ screenshots_per_slot: Number(e.target.value) })}>
            <option value={0}>None</option>
            <option value={1}>1</option>
            <option value={2}>2</option>
            <option value={3}>3</option>
          </select>
        </label>
        {check("Blur screenshots", "blur_screenshots", managed)}
        {check("Tell me when one is taken", "notify_screenshots")}
        {check("Take them without a running timer too", "screenshots_always")}
        {check("Measure keyboard and mouse activity", "activity_levels", managed)}
      </Panel>
      <Panel title="Goals and reminders">
        <Hours label="Daily goal in hours" value={s.daily_goal_hours} max={24} save={(daily_goal_hours) => save({ daily_goal_hours })} />
        <Hours label="Weekly limit in hours" value={s.weekly_limit_hours} max={168} save={(weekly_limit_hours) => save({ weekly_limit_hours })} />
        {check("Remind me when I work without a timer", "remind_timer")}
        <p className="meta">Zero means no goal or limit.</p>
      </Panel>
      <TeamPanel />
    </>
  );
}

function Hours({ label, value, max, save }: { label: string; value: number; max: number; save: (hours: number) => void }) {
  return (
    <label className="line">
      <span>{label}</span>
      <input type="number" min={0} max={max} value={value} onChange={(e) => save(Math.min(max, Math.max(0, Math.round(Number(e.target.value)))))} />
    </label>
  );
}

/** Whether activity older than the chosen retention is being kept for a team that has not had it. */
function held(retentionDays: number, team: Team | null) {
  if (!team || team.refused || !retentionDays) return false;
  return (team.last_sync_ms ?? team.since_ms) < Date.now() - retentionDays * 86_400_000;
}

function TeamPanel() {
  const { state, run, notify } = useApp();
  const [url, setUrl] = useState("");
  const [token, setToken] = useState("");
  const [busy, setBusy] = useState(false);
  const team = state.team;
  const [asked, setAsked] = useState<TeamPolicy | null>(null);
  const attempt = async (action: () => Promise<unknown>) => {
    setBusy(true);
    try {
      await action();
    } catch (e) {
      notify(String(e));
    }
    setBusy(false);
  };
  // First say what the team collects, then join only if the person agrees.
  const look = (e: FormEvent) => {
    e.preventDefault();
    attempt(async () => setAsked(await call<TeamPolicy>("preview_team", { url, token })));
  };
  const join = () =>
    attempt(async () => {
      if (await run("join_team", { url, token, per_slot: asked?.screenshots_per_slot, blur: asked?.blur })) setToken("");
      // Whether it worked or not, what was shown is no longer a basis for agreeing.
      setAsked(null);
    });
  return (
    <Panel title="Team">
      {team ? (
        <>
          <p>
            You are <b>{team.member}</b> in <b>{team.team}</b>.
          </p>
          <p className="meta">
            Sent to {team.url}: timer and entry times with project names and notes, the applications used during them, activity
            levels and screenshots. Never window titles, anything outside a timer, or blocks you mark private. Pausing stops
            the timer, and starting a timer resumes recording.
          </p>
          {held(state.settings.retention_days, team) && (
            <p className="warn">
              Recorded activity older than your retention setting is being kept until it has reached your team's server.
              Leave the team to have your setting apply again.
            </p>
          )}
          {team.error ? (
            <p className="warn">Not synchronised: {team.error}</p>
          ) : (
            <p className="meta">{team.last_sync_ms ? `Last sent at ${clock(team.last_sync_ms)}.` : "Nothing sent yet."}</p>
          )}
          <div className="row">
            <button className="btn" onClick={() => run("sync_team")}>
              Send now
            </button>
            <button className="btn danger" onClick={() => run("leave_team")}>
              Leave team
            </button>
          </div>
        </>
      ) : (
        <form className="stack" onSubmit={look}>
          <p className="muted">
            Joining sends the time you track from now on to your team's server. Ask your manager for the address and your
            code. You will see what the team collects before you join.
          </p>
          <div className="row">
            <input required type="url" aria-label="Team server address" placeholder="https://time.example.com" value={url} onChange={(e) => (setUrl(e.target.value), setAsked(null))} />
            <input required type="password" aria-label="Your code" placeholder="Your code" value={token} onChange={(e) => (setToken(e.target.value), setAsked(null))} />
            {!asked && (
              <button className="btn primary" disabled={busy}>
                {busy ? "Checking…" : "Continue"}
              </button>
            )}
          </div>
          {asked && (
            <div className="stack" role="group" aria-label="What this team collects">
              <p>
                <b>{asked.team}</b> would know you as <b>{asked.member}</b> and collect, for time you track from now on:
              </p>
              <ul>
                <li>Timer and entry times, with project names and notes</li>
                <li>The applications used while the timer runs</li>
                <li>Keyboard and mouse activity levels, never which keys</li>
                <li>
                  {asked.screenshots_per_slot
                    ? `${asked.screenshots_per_slot} screenshot${asked.screenshots_per_slot > 1 ? "s" : ""} every ten minutes while the timer runs, ${asked.blur ? "blurred" : "not blurred"}`
                    : "No screenshots at present"}
                </li>
              </ul>
              <p className="meta">Your managers can change the screenshot setting later. You are told when they do.</p>
              <div className="row">
                <button type="button" className="btn primary" disabled={busy} onClick={join}>
                  {busy ? "Joining…" : "Join team"}
                </button>
                <button type="button" className="btn" onClick={() => setAsked(null)}>
                  Cancel
                </button>
              </div>
            </div>
          )}
        </form>
      )}
    </Panel>
  );
}
