import { useCallback, useEffect, useState } from "react";
import { call, type AppState, type Timeline } from "./api";
import { AwayPrompt } from "./AwayPrompt";
import { AppContext, useApp } from "./context";
import { startOfDay } from "./format";
import { Icon, Mark } from "./icons";
import { Palette, type Command } from "./Palette";
import { ProjectSelect } from "./ui";
import { Apps } from "./views/Apps";
import { Onboarding } from "./views/Onboarding";
import { Performance } from "./views/Performance";
import { Privacy } from "./views/Privacy";
import { Projects } from "./views/Projects";
import { Reports } from "./views/Reports";
import { Screenshots } from "./views/Screenshots";
import { SettingsView } from "./views/Settings";
import { TimelineView } from "./views/Timeline";
import { Today } from "./views/Today";

const PAGES = { today: "Today", timeline: "Timeline", projects: "Projects", apps: "Applications", screenshots: "Screenshots", performance: "Performance", reports: "Reports", privacy: "Privacy", settings: "Settings" };
type Page = keyof typeof PAGES;

const pageFromHash = (): Page => (location.hash.slice(1) in PAGES ? (location.hash.slice(1) as Page) : "today");

/** Data for a period, reloaded after every change and every few seconds. */
function useRange(from: number, to: number): Timeline | null {
  const { version, notify } = useApp();
  const [data, setData] = useState<{ key: string; value: Timeline } | null>(null);
  const key = `${from}-${to}`;
  useEffect(() => {
    let current = true;
    call<Timeline>("timeline", { from, to })
      .then((value) => current && setData({ key: `${from}-${to}`, value }))
      .catch((e) => notify(String(e)));
    return () => {
      current = false;
    };
  }, [from, to, version, notify]);
  return data?.key === key ? data.value : null;
}

export function App() {
  const [state, setState] = useState<AppState | null>(null);
  const [version, setVersion] = useState(0);
  const [page, setPage] = useState<Page>(pageFromHash);
  // `null` follows the date, so a window left open overnight moves on to the new day.
  const [picked, setPicked] = useState<number | null>(null);
  const day = picked ?? startOfDay(Date.now());
  const setDay = useCallback((next: number) => setPicked(next === startOfDay(Date.now()) ? null : next), []);
  const [message, setMessage] = useState("");
  const [palette, setPalette] = useState(false);

  const notify = useCallback((text: string) => setMessage(text), []);
  const refresh = useCallback(async () => {
    try {
      setState(await call<AppState>("app_state"));
      setVersion((v) => v + 1);
    } catch (e) {
      setMessage(String(e));
    }
  }, []);
  const run = useCallback(
    async (command: string, args?: Record<string, unknown>) => {
      try {
        const result = await call<unknown>(command, args);
        if (command === "export") setMessage(`Saved to ${result}`);
        await refresh();
        return true;
      } catch (e) {
        setMessage(String(e));
        return false;
      }
    },
    [refresh],
  );

  useEffect(() => {
    refresh();
    const timer = setInterval(() => !document.hidden && refresh(), 5000);
    const onHash = () => setPage(pageFromHash());
    const onKey = (e: KeyboardEvent) => {
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "k") {
        e.preventDefault();
        setPalette((open) => !open);
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "z" && !/^(INPUT|TEXTAREA)$/.test((e.target as HTMLElement).tagName)) {
        e.preventDefault();
        // Nothing to undo is not worth a message.
        call("undo").then(refresh, () => {});
      }
    };
    addEventListener("hashchange", onHash);
    addEventListener("keydown", onKey);
    return () => {
      clearInterval(timer);
      removeEventListener("hashchange", onHash);
      removeEventListener("keydown", onKey);
    };
  }, [refresh]);

  useEffect(() => {
    if (!message) return;
    const timer = setTimeout(() => setMessage(""), 6000);
    return () => clearTimeout(timer);
  }, [message]);

  const theme = state?.settings.theme;
  useEffect(() => {
    const light = matchMedia("(prefers-color-scheme: light)");
    const apply = () => {
      document.documentElement.dataset.theme = theme === "light" || (theme !== "dark" && light.matches) ? "light" : "dark";
    };
    apply();
    light.addEventListener("change", apply);
    return () => light.removeEventListener("change", apply);
  }, [theme]);

  if (!state) return <p className="empty">{message || "Loading…"}</p>;
  const ctx = { state, run, version, day, setDay, notify, useRange };
  const go = (next: Page) => {
    location.hash = next;
  };
  const setPaused = (paused: boolean) => run("save_settings", { settings: { ...state.settings, paused } });
  const commands: Command[] = [
    ...(Object.keys(PAGES) as Page[]).map((p) => ({ name: `Go to ${PAGES[p]}`, run: () => go(p) })),
    { name: state.settings.paused ? "Resume recording" : "Pause recording", run: () => setPaused(!state.settings.paused) },
    ...(state.running ? [{ name: "Stop timer", run: () => run("stop_timer") }] : []),
    ...(state.undo ? [{ name: "Undo last change", run: () => run("undo") }] : []),
    ...state.projects.filter((p) => !p.archived).map((p) => ({ name: `Start timer: ${p.name}`, run: () => run("start_timer", { project_id: p.id, note: "" }) })),
    { name: "Export everything (JSON)", run: () => run("export", { format: "json" }) },
  ];

  return (
    <AppContext.Provider value={ctx}>
      {!state.settings.onboarded ? (
        <Onboarding />
      ) : (
        <div className="app">
          <nav aria-label="Sections">
            <b className="wordmark">
              <Mark />
              Tempo
            </b>
            <div className="nav-links">
              <span className="nav-glider" style={{ transform: `translateY(${Object.keys(PAGES).indexOf(page) * 40}px)` }} />
              {(Object.keys(PAGES) as Page[]).map((p) => (
                <a key={p} href={`#${p}`} aria-current={p === page ? "page" : undefined}>
                  <Icon name={p} />
                  {PAGES[p]}
                </a>
              ))}
            </div>
            <button className="btn palette-button" onClick={() => setPalette(true)}>
              Commands <kbd>Ctrl K</kbd>
            </button>
          </nav>
          <div className="content">
            <header>
              <h1>{PAGES[page]}</h1>
              <Timer />
              <span className={`pill ${state.settings.paused || state.error ? "warn" : "on"}`}>
                <span className="dot" />
                {state.error ? "Cannot save" : state.settings.paused ? "Paused" : (
                  <span>
                    Recording<span className="wide-only"> on this computer</span>
                  </span>
                )}
              </span>
              <button className="btn" onClick={() => setPaused(!state.settings.paused)}>
                {state.settings.paused ? "Resume" : "Pause"}
              </button>
            </header>
            <main className="page" key={page}>
              {state.error && <p className="warn">Activity is not being saved: {state.error}</p>}
              {state.limitation && <p className="warn">{state.limitation}</p>}
              {state.settings.paused && state.running && (
                <p className="warn">Recording is paused, but your timer is still counting. Stop the timer if you have stopped working.</p>
              )}
              {state.away && <AwayPrompt key={state.away.end_ms} away={state.away} />}
              {page === "today" && <Today openTimeline={() => go("timeline")} />}
              {page === "timeline" && <TimelineView />}
              {page === "projects" && <Projects />}
              {page === "apps" && <Apps />}
              {page === "screenshots" && <Screenshots />}
              {page === "performance" && <Performance />}
              {page === "reports" && <Reports />}
              {page === "privacy" && <Privacy />}
              {page === "settings" && <SettingsView />}
            </main>
          </div>
        </div>
      )}
      {palette && state.settings.onboarded && <Palette commands={commands} close={() => setPalette(false)} />}
      {(message || state.undo) && (
        <div className="toast" role="status">
          {message || state.undo}
          {!message && (
            <button className="btn" onClick={() => run("undo")}>
              Undo
            </button>
          )}
        </div>
      )}
    </AppContext.Provider>
  );
}

function Timer() {
  const { state, run } = useApp();
  const [project, setProject] = useState<number | null>(null);
  const [now, setNow] = useState(Date.now());
  const running = state.running;
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 1000);
    return () => clearInterval(timer);
  }, []);
  if (running) {
    const name = state.projects.find((p) => p.id === running.project_id)?.name ?? "No project";
    return (
      <span className="row capsule live">
        <span className="truncate running" title={name}>
          {name}
        </span>
        <span className="elapsed">{elapsed(now - running.start_ms)}</span>
        <button className="btn primary" onClick={() => run("stop_timer")}>
          Stop timer
        </button>
      </span>
    );
  }
  return (
    <span className="row capsule">
      <ProjectSelect projects={state.projects} value={project} onChange={setProject} placeholder="No project" />
      <button className="btn" onClick={() => run("start_timer", { project_id: project, note: "" })}>
        Start timer
      </button>
    </span>
  );
}

function elapsed(ms: number) {
  const seconds = Math.max(0, Math.floor(ms / 1000));
  const two = (n: number) => String(n).padStart(2, "0");
  return `${Math.floor(seconds / 3600)}:${two(Math.floor(seconds / 60) % 60)}:${two(seconds % 60)}`;
}
