import { createContext, useContext } from "react";
import type { AppState, Timeline } from "./api";

export type Ctx = {
  state: AppState;
  /** Runs a command, then refreshes. Errors are shown to the user. */
  run: (command: string, args?: Record<string, unknown>) => Promise<boolean>;
  /** Changes whenever data may have changed. */
  version: number;
  day: number;
  setDay: (day: number) => void;
  notify: (message: string) => void;
  useRange: (from: number, to: number) => Timeline | null;
};

export const AppContext = createContext<Ctx | null>(null);

export function useApp(): Ctx {
  const ctx = useContext(AppContext);
  if (!ctx) throw new Error("AppContext is missing");
  return ctx;
}
