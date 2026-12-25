import type { Settings } from "../api";
import { useApp } from "../context";
import { Panel } from "../ui";
import { Monitoring } from "./Monitoring";

export function SettingsView() {
  const { state, run } = useApp();
  const s = state.settings;
  const save = (change: Partial<Settings>) => run("save_settings", { settings: { ...s, ...change } });
  return (
    <>
      <Panel title="Recording">
        <label className="line">
          <span>Record window titles</span>
          <input type="checkbox" checked={s.record_titles} onChange={(e) => save({ record_titles: e.target.checked })} />
        </label>
        <label className="line">
          <span>Count me as away after</span>
          <select value={s.idle_minutes} onChange={(e) => save({ idle_minutes: Number(e.target.value) })}>
            {[2, 3, 5, 10, 15, 30].map((m) => (
              <option key={m} value={m}>
                {m} minutes
              </option>
            ))}
          </select>
        </label>
        <label className="line">
          <span>Keep recorded activity for</span>
          <select value={s.retention_days} onChange={(e) => save({ retention_days: Number(e.target.value) })}>
            <option value={7}>7 days</option>
            <option value={30}>30 days</option>
            <option value={90}>90 days</option>
            <option value={365}>1 year</option>
            <option value={0}>Until I delete it</option>
          </select>
        </label>
        <label className="line">
          <span>Start Tempo when I sign in</span>
          <input type="checkbox" checked={state.autostart} onChange={(e) => run("set_autostart", { enabled: e.target.checked })} />
        </label>
      </Panel>
      <Monitoring save={save} />
      <Panel title="Appearance">
        <label className="line">
          <span>Theme</span>
          <select value={s.theme} onChange={(e) => save({ theme: e.target.value })}>
            <option value="system">Follow system</option>
            <option value="dark">Dark</option>
            <option value="light">Light</option>
          </select>
        </label>
      </Panel>
      <p className="meta">
        Tempo {state.version} · open source under AGPL-3.0 · a Vormela Core product. Closing the window keeps recording; quit from the tray icon.
      </p>
    </>
  );
}
