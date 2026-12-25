import { useEffect, useState } from "react";
import { call, type Screenshot } from "../api";
import { useApp } from "../context";
import { addDays, appName, clock, duration } from "../format";
import { percent, shown, useLoaded, useSlots } from "../monitor";
import { ConfirmButton, Empty, Meter, Panel } from "../ui";
import { DayNav } from "./DayNav";

const SLOT = 600_000;

export function Screenshots() {
  const { state, run, day } = useApp();
  const end = addDays(day, 1);
  const shots = useLoaded<Screenshot>("screenshots", day, end);
  const slots = useSlots(day, end);
  const [open, setOpen] = useState<Screenshot | null>(null);
  const starts = [...new Set(shots.map((s) => s.taken_ms - (s.taken_ms % SLOT)))].reverse();

  return (
    <>
      <DayNav />
      {state.screenshot_limitation && <p className="warn">{state.screenshot_limitation}</p>}
      {state.settings.screenshots_per_slot === 0 && (
        <p className="meta">Screenshots are off. You can turn them on in Settings.</p>
      )}
      {shots.length === 0 && (
        <Empty>
          No screenshots for this day.
          {state.settings.screenshots_per_slot > 0 && !state.settings.screenshots_always && " They are taken while a timer is running."}
        </Empty>
      )}
      {starts.map((start) => {
        const activity = percent(slots.filter((s) => s.start_ms === start));
        return (
          <Panel
            key={start}
            title={`${clock(start)} – ${clock(start + SLOT)}`}
            actions={
              <span className="row">
                {activity !== null && <Meter value={activity} />}
                <span className="meta">{shown(activity)} activity</span>
              </span>
            }
          >
            <div className="shots">
              {shots
                .filter((s) => s.taken_ms - (s.taken_ms % SLOT) === start)
                .map((s) => (
                  <figure key={s.id}>
                    <button className="shot" onClick={() => setOpen(s)} aria-label={`Open the screenshot taken at ${clock(s.taken_ms)}`}>
                      <Picture shot={s} />
                    </button>
                    <figcaption className="meta truncate">
                      {clock(s.taken_ms)} {s.app ? appName(s.app) : ""}
                    </figcaption>
                  </figure>
                ))}
            </div>
          </Panel>
        );
      })}
      {open && (
        <div className="scrim viewer" role="dialog" aria-label="Screenshot" onClick={() => setOpen(null)} onKeyDown={(e) => e.key === "Escape" && setOpen(null)}>
          <div className="stack" onClick={(e) => e.stopPropagation()}>
            <Picture shot={open} full />
            <div className="row">
              <span className="meta">
                {clock(open.taken_ms)} {open.app ? appName(open.app) : ""}
              </span>
              <ConfirmButton
                armedText="Confirm: the time is deleted too"
                onConfirm={() => run("delete_screenshot", { id: open.id }).then((ok) => ok && setOpen(null))}
              >
                Delete with {duration(open.to_ms - open.from_ms)} of time
              </ConfirmButton>
              <button className="btn" autoFocus onClick={() => setOpen(null)}>
                Close
              </button>
            </div>
          </div>
        </div>
      )}
    </>
  );
}

function Picture({ shot, full = false }: { shot: Screenshot; full?: boolean }) {
  const [source, setSource] = useState("");
  const [missing, setMissing] = useState(false);
  useEffect(() => {
    let current = true;
    call<string>("screenshot_image", { id: shot.id, full }).then(
      (data) => current && setSource(data),
      () => current && setMissing(true),
    );
    return () => {
      current = false;
    };
  }, [shot.id, full]);
  if (missing) return <span className="meta">Picture not available</span>;
  return source ? <img src={source} alt={`The screen at ${clock(shot.taken_ms)}`} /> : <span className="meta">Loading…</span>;
}
