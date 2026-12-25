import { useState } from "react";
import type { Project, Segment, Summary } from "./api";
import { blocks, type Block } from "./blocks";
import { appName, clock, duration, MINUTE } from "./format";

const RING = 150;
const SESSIONS = 131;
const HOUR = 60 * MINUTE;

/** Noon is at the top, so a working day travels left to right like the sun. */
const angle = (ms: number, day: number) => ((ms - day) / HOUR - 12) * 15;

const point = (radius: number, degrees: number) => {
  const rad = (degrees * Math.PI) / 180;
  return `${(radius * Math.sin(rad)).toFixed(2)} ${(-radius * Math.cos(rad)).toFixed(2)}`;
};

function arc(radius: number, from: number, to: number) {
  const sweep = Math.min(359.9, Math.max(0.5, to - from));
  return `M ${point(radius, from)} A ${radius} ${radius} 0 ${sweep > 180 ? 1 : 0} 1 ${point(radius, from + sweep)}`;
}

/** SVG cannot use CSS gradients, so textured fills are patterns with the same design. */
const paint = (project?: Project) => (!project ? "url(#tx-none)" : project.colour > 3 ? `url(#tx-${project.colour})` : `var(--t-p${project.colour})`);

function Textures() {
  return (
    <defs>
      <pattern id="tx-none" width="6" height="6" patternUnits="userSpaceOnUse" patternTransform="rotate(45)">
        <rect width="2.5" height="6" fill="var(--t-none)" />
      </pattern>
      <pattern id="tx-4" width="5" height="5" patternUnits="userSpaceOnUse">
        <rect width="3" height="5" fill="var(--t-p4)" />
      </pattern>
      <pattern id="tx-5" width="5" height="5" patternUnits="userSpaceOnUse">
        <circle cx="2.5" cy="2.5" r="2.2" fill="var(--t-p5)" />
      </pattern>
    </defs>
  );
}

/** Joins neighbours that would be drawn in the same colour. */
function arcs(segments: Segment[]) {
  const out: Block[] = [];
  for (const block of blocks(segments)) {
    const last = out[out.length - 1];
    const quiet = (b: Block) => b.kind === "idle" || b.kind === "locked";
    if (last && quiet(last) === quiet(block) && last.project_id === block.project_id && block.start_ms - last.end_ms < 2 * MINUTE) last.end_ms = block.end_ms;
    else out.push({ ...block });
  }
  return out;
}

type Props = {
  day: number;
  segments: Segment[];
  projects: Project[];
  sessions?: Summary["sessions"];
  total: string;
  caption: string;
  /** Set on today's dial: where the day has got to. */
  now?: { ms: number; paused: boolean };
};

export function Dial({ day, segments, projects, sessions = [], total, caption, now }: Props) {
  const [hover, setHover] = useState<Block | null>(null);
  const project = (id: number | null) => projects.find((p) => p.id === id);
  const quiet = (b: Block) => (b.kind === "idle" || b.kind === "locked") && b.project_id === null;

  return (
    <div className="dial">
      <svg viewBox="-205 -205 410 410" role="img" aria-label={`Your day as a 24 hour dial: ${total} ${caption}. The timeline lists every block.`}>
        <Textures />
        <g className="bands">
          {[104, 94, 83, 71].map((r, i) => (
            <circle key={r} r={r} strokeWidth={5 - i} opacity={0.14 - i * 0.025} />
          ))}
        </g>
        <circle className="track" r={RING} />
        {Array.from({ length: 24 }, (_, hour) => (
          <line key={hour} className={hour % 6 === 0 ? "tick major" : "tick"} transform={`rotate(${hour * 15})`} y1={-171} y2={hour % 6 === 0 ? -179 : -175} />
        ))}
        {[
          [0, -188, "12:00"],
          [195, 4, "18:00"],
          [0, 196, "00:00"],
          [-195, 4, "06:00"],
        ].map(([x, y, label]) => (
          <text key={label} x={x} y={y} textAnchor="middle">
            {label}
          </text>
        ))}
        {/* The sweep draws the day once, when the dial appears. */}
        <mask id="drawn" maskUnits="userSpaceOnUse" x="-205" y="-205" width="410" height="410">
          <circle className="sweep" r={RING} pathLength={1} transform="rotate(90)" />
        </mask>
        <g mask="url(#drawn)">
          {arcs(segments).map((b) => {
            const from = angle(b.start_ms, day);
            const to = angle(b.end_ms, day);
            return (
              <path
                key={b.start_ms}
                className={quiet(b) ? "arc away" : "arc"}
                d={arc(RING, from, to - (to - from > 2 ? 0.6 : 0))}
                stroke={quiet(b) ? undefined : paint(project(b.project_id))}
                onMouseEnter={() => setHover(b)}
                onMouseLeave={() => setHover(null)}
              />
            );
          })}
          {sessions.map((s) => (
            <path key={s.start_ms} className="session" d={arc(SESSIONS, angle(s.start_ms, day), angle(s.end_ms, day))} />
          ))}
        </g>
        {now && (
          <g className={now.paused ? "now paused" : "now"} transform={`rotate(${angle(now.ms, day)})`}>
            <line y1={-132} y2={-168} />
            <circle className="pulse" cy={-168} r={5} />
            <circle cy={-168} r={5} />
          </g>
        )}
      </svg>
      <div className="dial-center">
        <strong>{hover ? duration(hover.end_ms - hover.start_ms) : total}</strong>
        <span className="truncate">{hover ? (project(hover.project_id)?.name ?? (hover.app ? appName(hover.app) : quiet(hover) ? "Away" : "Unassigned")) : caption}</span>
        {hover && (
          <span className="time meta">
            {clock(hover.start_ms)} to {clock(hover.end_ms)}
          </span>
        )}
      </div>
    </div>
  );
}
