#!/usr/bin/env node
// README pictures of the app with sample data, taken in headless Chrome. Needs Node 22+ and Chrome.
//
//   VITE_MOCK=1 pnpm --dir apps/desktop dev        (in another terminal)
//   node scripts/brand/screenshots.mjs
//
// With TEAM_URL and TEAM_PASSWORD set, it also pictures a running team dashboard.
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { fileURLToPath } from "node:url";

const out = fileURLToPath(new URL("../../docs/assets/", import.meta.url));
const app = process.env.APP_URL ?? "http://localhost:5173";
const port = 9333;
// A Friday afternoon, so the sample week is full.
const moment = "2026-12-11T16:52:00";

const profile = mkdtempSync(join(tmpdir(), "tempo-shots-"));
const chrome = spawn(process.env.CHROME ?? "google-chrome", ["--headless=new", `--remote-debugging-port=${port}`, `--user-data-dir=${profile}`, "--lang=en-GB", "--hide-scrollbars", "about:blank"], { stdio: "ignore" });
const wait = (ms) => new Promise((done) => setTimeout(done, ms));

async function connect() {
  for (let i = 0; i < 50; i++) {
    try {
      const targets = await (await fetch(`http://127.0.0.1:${port}/json`)).json();
      const page = targets.find((t) => t.type === "page");
      const socket = new WebSocket(page.webSocketDebuggerUrl);
      await new Promise((done, fail) => Object.assign(socket, { onopen: done, onerror: fail }));
      return socket;
    } catch {
      await wait(200);
    }
  }
  throw new Error("Chrome did not start");
}

const socket = await connect();
const pending = new Map();
let id = 0;
socket.onmessage = ({ data }) => {
  const message = JSON.parse(data);
  pending.get(message.id)?.(message);
};
const send = (method, params = {}) =>
  new Promise((done, fail) => {
    pending.set(++id, (m) => (m.error ? fail(new Error(`${method}: ${m.error.message}`)) : done(m.result)));
    socket.send(JSON.stringify({ id, method, params }));
  });

async function shot(name, url, { theme = "dark", width = 1280, height = 800 } = {}) {
  await send("Emulation.setDeviceMetricsOverride", { width, height, deviceScaleFactor: 1.5, mobile: false });
  await send("Emulation.setEmulatedMedia", { features: [{ name: "prefers-color-scheme", value: theme }] });
  await send("Page.navigate", { url: "about:blank" });
  await wait(100);
  await send("Page.navigate", { url });
  await wait(2500);
  const { data } = await send("Page.captureScreenshot", { format: "png" });
  writeFileSync(join(out, `${name}.png`), Buffer.from(data, "base64"));
  console.log(name);
}

try {
  mkdirSync(out, { recursive: true });
  await send("Page.enable");
  await send("Network.enable");
  await send("Emulation.setTimezoneOverride", { timezoneId: "Europe/London" });
  await send("Emulation.setLocaleOverride", { locale: "en-GB" });
  const { identifier } = await send("Page.addScriptToEvaluateOnNewDocument", {
    source: `{ const Real = Date, shift = new Real("${moment}").getTime() - Real.now();
      globalThis.Date = class extends Real { constructor(...a) { a.length ? super(...a) : super(Real.now() + shift); } static now() { return Real.now() + shift; } }; }`,
  });
  await shot("today-dark", `${app}/?running#today`);
  await shot("today-light", `${app}/?running#today`, { theme: "light" });
  await shot("timeline", `${app}/?running#timeline`);
  await shot("performance", `${app}/?running#performance`);
  await shot("reports", `${app}/?running#reports`, { theme: "light" });
  await shot("first-run", `${app}/?onboarding`, { height: 960 });
  if (process.env.TEAM_URL) {
    await send("Page.removeScriptToEvaluateOnNewDocument", { identifier });
    const login = Buffer.from(`manager:${process.env.TEAM_PASSWORD}`).toString("base64");
    await send("Network.setExtraHTTPHeaders", { headers: { Authorization: `Basic ${login}` } });
    await shot("team-dashboard", process.env.TEAM_URL, { height: 640 });
  }
} finally {
  socket.close();
  chrome.kill();
  await wait(500);
  rmSync(profile, { recursive: true, force: true });
}
