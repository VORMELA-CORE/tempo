import { useState } from "react";
import type { Project, Segment } from "../api";
import { useApp } from "../context";
import { Dial } from "../Dial";
import { Mark } from "../icons";

export function Onboarding() {
  const { state, run } = useApp();
  const [titles, setTitles] = useState(true);
  const [autostart, setAutostart] = useState(true);
  const [activity, setActivity] = useState(true);
  const [screens, setScreens] = useState(true);
  const start = async () => {
    // Sign-in start is a convenience: if it cannot be set, recording still begins.
    if (autostart) await run("set_autostart", { enabled: true });
    await run("save_settings", {
      settings: {
        ...state.settings,
        record_titles: titles,
        activity_levels: activity,
        screenshots_per_slot: screens ? 1 : 0,
        remind_timer: true,
        onboarded: true,
      },
    });
  };
  return (
    <main className="onboarding">
      <div className="stack">
      <b className="wordmark">
        <Mark height={32} />
        Tempo
      </b>
      <h1>Understand your work</h1>
      <p>Tempo keeps a private timeline of your day on this computer, so you do not have to remember it. Nothing is recorded until you press Start.</p>
      <div className="cols">
        <section className="panel">
          <h2>What it records</h2>
          <ul>
            <li>Which application is in focus, and when</li>
            <li>When you are away or the screen is locked</li>
            <li>Window titles, if you choose</li>
            <li>How often the keyboard and mouse are used, if you choose</li>
            <li>Screenshots while a timer runs, if you choose</li>
          </ul>
        </section>
        <section className="panel">
          <h2>What it never does</h2>
          <ul>
            <li>Record which keys you press or what you type</li>
            <li>Record sound, video, your camera or clipboard</li>
            <li>Send anything anywhere unless you join a team</li>
          </ul>
        </section>
      </div>
      <label className="choice">
        <input type="checkbox" checked={titles} onChange={(e) => setTitles(e.target.checked)} />
        <span>
          <b>Record window titles</b>
          <span className="meta">Titles make the timeline far more useful, and can contain document names and subjects. They stay on this computer.</span>
        </span>
      </label>
      <label className="choice">
        <input type="checkbox" checked={activity} onChange={(e) => setActivity(e.target.checked)} />
        <span>
          <b>Measure activity</b>
          <span className="meta">The share of time in which the keyboard or mouse was used. Which keys is never recorded.</span>
        </span>
      </label>
      <label className="choice">
        <input type="checkbox" checked={screens} onChange={(e) => setScreens(e.target.checked)} />
        <span>
          <b>Take screenshots while a timer runs</b>
          <span className="meta">One every ten minutes, of all your screens. You are told each time, and can delete any of them.</span>
        </span>
      </label>
      <label className="choice">
        <input type="checkbox" checked={autostart} onChange={(e) => setAutostart(e.target.checked)} />
        <span>
          <b>Start Tempo when I sign in</b>
          <span className="meta">It runs in the tray, where you can pause it at any time.</span>
        </span>
      </label>
      <div className="start">
        <button className="btn primary" onClick={start}>
          Start recording
        </button>
      </div>
      </div>
      <figure>
        <Dial day={0} segments={EXAMPLE} projects={EXAMPLE_PROJECTS} total="6h 10m" caption="an example day" />
        <figcaption className="meta">An example. Your own day is drawn here as you work.</figcaption>
      </figure>
    </main>
  );
}

const EXAMPLE_PROJECTS: Project[] = [1, 2, 3].map((id) => ({ id, name: ["Design", "Build", "Planning"][id - 1], client: "", colour: id, billable: false, archived: false }));

// Hours of a made-up day, used only to show what the dial looks like.
const EXAMPLE: Segment[] = (
  [
    [8.5, 10.4, 2],
    [10.6, 11.2, 3],
    [11.3, 12.6, 1],
    [13.4, 15.8, 2],
    [16.0, 16.6, null],
    [16.7, 17.8, 1],
  ] as const
).map(([from, to, project_id], i) => ({
  observation_id: i,
  entry_id: null,
  start_ms: from * 3_600_000,
  end_ms: to * 3_600_000,
  kind: "active",
  app: null,
  title: null,
  project_id,
  certainty: "none",
}));
