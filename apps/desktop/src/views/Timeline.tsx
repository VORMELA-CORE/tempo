import { useEffect, useMemo, useState, type CSSProperties, type FormEvent } from "react";
import { blocks, groupShort, type Block } from "../blocks";
import { useApp } from "../context";
import { addDays, appName, atTime, clock, duration, inputTime, MINUTE } from "../format";
import { Chip, colour, ConfirmButton, Empty, Panel, ProjectSelect, Ribbon } from "../ui";
import { DayNav } from "./DayNav";

const KINDS = { active: "", idle: "Away", locked: "Screen locked", unknown: "Unknown window", excluded: "Excluded", manual: "Added by you" };
const CERTAINTY = { confirmed: "Confirmed", entry: "Timer or entry", rule: "Rule", private: "Private", none: "" };
const keyOf = (b: Block) => `${b.start_ms}:${b.entry_id}`;

export function TimelineView() {
  const { state, run, day, useRange } = useApp();
  const data = useRange(day, addDays(day, 1));
  const [showShort, setShowShort] = useState(false);
  const [selected, setSelected] = useState<string[]>([]);
  const [cursor, setCursor] = useState(0);

  const all = useMemo(() => blocks(data?.segments ?? []), [data]);
  const rows = useMemo(() => (showShort ? all : groupShort(all)), [all, showShort]);
  const chosen = rows.filter((b) => selected.includes(keyOf(b)));
  const ids = chosen.flatMap((b) => b.ids);

  const mark = (project_id: number | null, isPrivate = false) => run("assign", { ids, project_id, private: isPrivate });
  const remove = async () => {
    await run("delete_blocks", { ranges: chosen.map((b) => [b.start_ms, b.end_ms]) });
    setSelected([]);
  };

  useEffect(() => setSelected([]), [day]);
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey || e.metaKey || /^(INPUT|SELECT|TEXTAREA)$/.test((e.target as HTMLElement).tagName)) return;
      const step = e.key === "j" || e.key === "ArrowDown" ? 1 : e.key === "k" || e.key === "ArrowUp" ? -1 : 0;
      if (step && rows.length) {
        e.preventDefault();
        const next = Math.min(rows.length - 1, Math.max(0, selected.length ? cursor + step : 0));
        setCursor(next);
        setSelected([keyOf(rows[next])]);
        document.getElementById(`row-${next}`)?.scrollIntoView({ block: "nearest" });
      } else if (e.key === "a" && ids.length) {
        e.preventDefault();
        document.getElementById("assign")?.focus();
      } else if (e.key === "p" && ids.length) {
        mark(null, true);
      } else if (e.key === "Escape") {
        setSelected([]);
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  });

  const pick = (index: number, extend: boolean, toggle: boolean) => {
    const key = keyOf(rows[index]);
    if (extend && selected.length) {
      const [a, b] = [Math.min(cursor, index), Math.max(cursor, index)];
      setSelected(rows.slice(a, b + 1).map(keyOf));
      return;
    }
    setCursor(index);
    setSelected(toggle ? (selected.includes(key) ? selected.filter((k) => k !== key) : [...selected, key]) : [key]);
  };

  return (
    <>
      <DayNav />
      {data && data.segments.length > 0 && (
        <Panel>
          <Ribbon segments={data.segments} projects={state.projects} />
        </Panel>
      )}
      <div className="split">
        <Panel
          title="Blocks"
          actions={
            <label className="meta row">
              <input type="checkbox" checked={showShort} onChange={(e) => setShowShort(e.target.checked)} />
              Show every switch
            </label>
          }
        >
          {rows.length === 0 && <Empty>Nothing recorded for this day.</Empty>}
          <div role="listbox" aria-multiselectable="true" aria-label="Activity blocks">
            {rows.map((b, i) => (
              <div
                id={`row-${i}`}
                key={keyOf(b)}
                role="option"
                tabIndex={0}
                aria-selected={selected.includes(keyOf(b))}
                className="block"
                style={{ "--spine": b.project_id ? colour(state.projects.find((p) => p.id === b.project_id)) : undefined } as CSSProperties}
                onClick={(e) => pick(i, e.shiftKey, e.ctrlKey || e.metaKey)}
                onKeyDown={(e) => e.key === "Enter" && pick(i, false, false)}
              >
                <span className="time">
                  {clock(b.start_ms)}–{clock(b.end_ms)}
                </span>
                <span className="time muted">{duration(b.end_ms - b.start_ms)}</span>
                <span className="truncate">
                  {b.app ? <b>{appName(b.app)}</b> : <span className="muted">{!b.app && b.titles.length > 0 && b.kind !== "manual" ? "Short switches" : KINDS[b.kind]}</span>} <span className="muted">{b.app ? b.titles[0] : b.titles.join(", ")}</span>
                </span>
                <span className="truncate">{b.project_id ? <Chip project={state.projects.find((p) => p.id === b.project_id)} /> : <span className="muted">—</span>}</span>
                <span>{b.certainty !== "none" && <span className="tag">{CERTAINTY[b.certainty]}</span>}</span>
              </div>
            ))}
          </div>
        </Panel>
        <div className="stack">
          <Panel title={chosen.length ? `${chosen.length} selected · ${duration(chosen.reduce((n, b) => n + b.end_ms - b.start_ms, 0))}` : "Correct a block"}>
            {!chosen.length && <p className="muted">Select a block. Shift selects a range. Keys: J and K move, A assigns, P marks private.</p>}
            {chosen.length === 1 && chosen[0].titles.length > 0 && (
              <ul className="titles">
                {chosen[0].titles.slice(0, 8).map((t) => (
                  <li key={t}>{t}</li>
                ))}
              </ul>
            )}
            {chosen.length > 0 && (
              <div className="stack">
                <ProjectSelect id="assign" projects={state.projects} value={null} onChange={(id) => id && mark(id)} />
                <div className="row">
                  <button className="btn" disabled={!ids.length} onClick={() => mark(null, true)}>
                    Mark private
                  </button>
                  <button className="btn" disabled={!ids.length} onClick={() => mark(null)}>
                    Clear my correction
                  </button>
                </div>
                {chosen.length === 1 && ids.length > 0 && chosen[0].end_ms - chosen[0].start_ms >= 2 * MINUTE && <AssignPart key={keyOf(chosen[0])} block={chosen[0]} />}
                {chosen.length === 1 && chosen[0].entry_id !== null && (
                  <button className="btn" onClick={() => run("delete_entry", { id: chosen[0].entry_id })}>
                    Remove this time entry
                  </button>
                )}
                <ConfirmButton onConfirm={remove} armedText="Confirm delete">
                  Delete from this computer
                </ConfirmButton>
              </div>
            )}
          </Panel>
          <AddEntry />
        </div>
      </div>
    </>
  );
}

/** For a block that covers two different pieces of work. */
function AssignPart({ block }: { block: Block }) {
  const { state, run, day } = useApp();
  const [from, setFrom] = useState(() => inputTime(block.start_ms));
  const [to, setTo] = useState(() => inputTime(block.end_ms));
  // The inputs hold whole minutes, so an untouched end means the exact edge of the block.
  const instant = (value: string, edge: number) => (value === inputTime(edge) ? edge : atTime(day, value));
  const assign = (project_id: number) =>
    run("assign_part", { ids: block.ids, from: instant(from, block.start_ms), to: instant(to, block.end_ms), project_id });
  return (
    <details>
      <summary>Assign only part of this block</summary>
      <div className="stack">
        <div className="row">
          <label>
            From <input type="time" value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            To <input type="time" value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
        </div>
        <ProjectSelect projects={state.projects} value={null} onChange={(id) => id && assign(id)} />
      </div>
    </details>
  );
}

function AddEntry() {
  const { state, run, day, notify } = useApp();
  const [from, setFrom] = useState("09:00");
  const [to, setTo] = useState("09:30");
  const [project, setProject] = useState<number | null>(null);
  const [note, setNote] = useState("");
  const submit = async (e: FormEvent) => {
    e.preventDefault();
    if (await run("add_entry", { project_id: project, start: atTime(day, from), end: atTime(day, to), note })) {
      setNote("");
      notify("Time entry added");
    }
  };
  return (
    <Panel title="Add time by hand">
      <form className="stack" onSubmit={submit}>
        <div className="row">
          <label>
            From <input type="time" required value={from} onChange={(e) => setFrom(e.target.value)} />
          </label>
          <label>
            To <input type="time" required value={to} onChange={(e) => setTo(e.target.value)} />
          </label>
        </div>
        <ProjectSelect projects={state.projects} value={project} onChange={setProject} placeholder="No project" />
        <input aria-label="Note" placeholder="Note, for example: client call" value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="btn">Add entry</button>
      </form>
    </Panel>
  );
}
