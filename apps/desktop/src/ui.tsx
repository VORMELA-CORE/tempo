import { useState, type ReactNode } from "react";
import type { Project, Segment } from "./api";
import { appName, clock, duration } from "./format";

/** A project's fill: a colour, or a colour with a texture. */
export const colour = (project?: Project) => (project ? `var(--t-f${project.colour})` : "var(--t-fnone)");

export function Panel({ title, actions, children }: { title?: string; actions?: ReactNode; children: ReactNode }) {
  return (
    <section className="panel">
      {(title || actions) && (
        <div className="panel-head">
          <h2>{title}</h2>
          {actions}
        </div>
      )}
      {children}
    </section>
  );
}

export function Stat({ value, label, help }: { value: ReactNode; label: string; help?: string }) {
  return (
    <div title={help}>
      <strong>{value}</strong>
      <span className="meta">{label}</span>
    </div>
  );
}

export function Chip({ project }: { project?: Project }) {
  if (!project) return <span className="muted">Unassigned</span>;
  return (
    <span className="chip">
      <span className="dot" style={{ background: colour(project) }} />
      {project.name}
    </span>
  );
}

export function ProjectSelect({
  projects,
  value,
  onChange,
  placeholder = "Assign to…",
  id,
}: {
  projects: Project[];
  value: number | null;
  onChange: (id: number | null) => void;
  placeholder?: string;
  id?: string;
}) {
  return (
    <select id={id} aria-label={placeholder} value={value ?? ""} onChange={(e) => onChange(e.target.value ? Number(e.target.value) : null)}>
      <option value="">{placeholder}</option>
      {projects
        .filter((p) => !p.archived || p.id === value)
        .map((p) => (
          <option key={p.id} value={p.id}>
            {p.name}
          </option>
        ))}
    </select>
  );
}

export function Bars({ rows }: { rows: { key: string; label: ReactNode; ms: number; colour: string; action?: ReactNode }[] }) {
  const max = Math.max(1, ...rows.map((r) => r.ms));
  return (
    <div className="bars">
      {rows.map((r) => (
        <div key={r.key}>
          <span className="truncate">{r.label}</span>
          <span className="bar">
            <span style={{ width: `${(r.ms / max) * 100}%`, background: r.colour }} />
          </span>
          <span className="time muted">{duration(r.ms)}</span>
          {r.action}
        </div>
      ))}
    </div>
  );
}

export function Ribbon({ segments, projects }: { segments: Segment[]; projects: Project[] }) {
  if (!segments.length) return null;
  const start = segments[0].start_ms;
  const span = segments[segments.length - 1].end_ms - start || 1;
  return (
    <>
      <div className="ribbon" role="img" aria-label="Your day at a glance. The timeline lists every block.">
        {segments.map((s) => {
          const project = projects.find((p) => p.id === s.project_id);
          const quiet = s.kind === "idle" || s.kind === "locked";
          return (
            <span
              key={`${s.start_ms}-${s.observation_id}-${s.entry_id}`}
              className={quiet && !project ? "idle" : !project ? "hatch" : ""}
              style={{
                left: `${((s.start_ms - start) / span) * 100}%`,
                width: `${((s.end_ms - s.start_ms) / span) * 100}%`,
                background: project ? colour(project) : undefined,
              }}
              title={`${clock(s.start_ms)}–${clock(s.end_ms)} ${project?.name ?? (s.app ? appName(s.app) : s.kind)}`}
            />
          );
        })}
      </div>
      <div className="ticks meta">
        <span>{clock(start)}</span>
        <span>{clock(start + span)}</span>
      </div>
    </>
  );
}

/** Destructive actions ask once more, in place. */
type ConfirmProps = { children: ReactNode; onConfirm: () => void; disabled?: boolean; armedText?: string };

export function ConfirmButton({ children, onConfirm, disabled, armedText = "Confirm: this cannot be undone" }: ConfirmProps) {
  const [armed, setArmed] = useState(false);
  return (
    <button
      className="btn danger"
      disabled={disabled}
      onBlur={() => setArmed(false)}
      onClick={() => {
        if (armed) onConfirm();
        setArmed(!armed);
      }}
    >
      {armed ? armedText : children}
    </button>
  );
}

/** A thin bar from 0 to 100. */
export function Meter({ value }: { value: number }) {
  const width = Math.min(100, Math.max(0, Math.round(value)));
  return (
    <span className="bar meter" role="img" aria-label={`${width} per cent`}>
      <span style={{ width: `${width}%` }} />
    </span>
  );
}

export function Empty({ children }: { children: ReactNode }) {
  return <p className="empty">{children}</p>;
}
