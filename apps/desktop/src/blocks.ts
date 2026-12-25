import type { Segment } from "./api";
import { appName } from "./format";

/** Neighbouring segments of the same thing, shown as one row. */
export type Block = Omit<Segment, "observation_id" | "title"> & {
  ids: number[];
  titles: string[];
};

export function blocks(segments: Segment[]): Block[] {
  const out: Block[] = [];
  for (const { observation_id, title, ...segment } of segments) {
    const last = out[out.length - 1];
    const same =
      last &&
      segment.start_ms - last.end_ms <= 2000 &&
      last.kind === segment.kind &&
      last.app === segment.app &&
      last.project_id === segment.project_id &&
      last.certainty === segment.certainty &&
      last.entry_id === segment.entry_id;
    const block = same ? last : { ...segment, ids: [], titles: [] };
    block.end_ms = segment.end_ms;
    if (observation_id !== null && !block.ids.includes(observation_id)) block.ids.push(observation_id);
    if (title && !block.titles.includes(title)) block.titles.push(title);
    if (!same) out.push(block);
  }
  return out;
}

const SHORT_MS = 60_000;

/** Folds runs of quick switching into one row, so that no recorded time disappears from view. */
export function groupShort(list: Block[]): Block[] {
  const out: Block[] = [];
  let run: Block[] = [];
  const flush = () => {
    if (run.length < 2) {
      out.push(...run);
    } else {
      const project = run.every((b) => b.project_id === run[0].project_id) ? run[0].project_id : null;
      out.push({
        ...run[0],
        app: null,
        end_ms: run[run.length - 1].end_ms,
        project_id: project,
        certainty: run.every((b) => b.certainty === run[0].certainty) ? run[0].certainty : "none",
        ids: run.flatMap((b) => b.ids),
        titles: [...new Set(run.flatMap((b) => (b.app ? [appName(b.app)] : [])))],
      });
    }
    run = [];
  };
  for (const block of list) {
    const last = run[run.length - 1];
    const short = block.end_ms - block.start_ms < SHORT_MS;
    // Time away is never folded together with time working.
    if (last && (!short || block.start_ms - last.end_ms > 2000 || block.entry_id !== last.entry_id || counts(block) !== counts(last))) flush();
    if (short) run.push(block);
    else out.push(block);
  }
  flush();
  return out;
}

export const counts = (b: { kind: string; entry_id: number | null }) =>
  b.entry_id !== null || (b.kind !== "idle" && b.kind !== "locked");
