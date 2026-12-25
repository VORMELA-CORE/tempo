import { useEffect, useState } from "react";
import { call, type Slot } from "./api";
import { useApp } from "./context";

/** Ten-minute activity slots for a period, reloaded with everything else. */
export function useSlots(from: number, to: number): Slot[] {
  return useLoaded<Slot>("activity", from, to);
}

export function useLoaded<T>(command: string, from: number, to: number): T[] {
  const { version, notify } = useApp();
  const [data, setData] = useState<{ key: string; rows: T[] }>({ key: "", rows: [] });
  const key = `${from}-${to}`;
  useEffect(() => {
    let current = true;
    call<T[]>(command, { from, to })
      .then((rows) => current && setData({ key: `${from}-${to}`, rows }))
      .catch((e) => notify(String(e)));
    return () => {
      current = false;
    };
  }, [command, from, to, version, notify]);
  return data.key === key ? data.rows : [];
}

/** Share of counted seconds with input, or `null` when nothing was counted. */
export function percent(slots: Slot[], field: "active" | "keyboard" | "mouse" = "active"): number | null {
  const tracked = slots.reduce((n, s) => n + s.tracked, 0);
  return tracked ? Math.round((slots.reduce((n, s) => n + s[field], 0) / tracked) * 100) : null;
}

export const shown = (value: number | null) => (value === null ? "—" : `${value}%`);
