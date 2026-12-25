<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="design/logo/tempo-mark-on-dark.svg">
    <img src="design/logo/tempo-mark-on-light.svg" alt="Vormela Tempo logo: the letters V and T cut into a downward triangle" width="160">
  </picture>
</p>

<h1 align="center">Vormela Tempo</h1>

<p align="center">
  <b>Time tracking that shows where the day went, on a server your team runs itself.</b><br>
  A desktop app for Windows and Ubuntu with a self-hosted team dashboard. Made by <a href="https://vormelacore.com">Vormela Core</a>.
</p>

<p align="center">
  <b>In development.</b> Open source under AGPL-3.0. There is no packaged download yet.
</p>

<p align="center">
  <a href="#why-tempo">Why Tempo</a> ·
  <a href="#how-it-works">How it works</a> ·
  <a href="#a-look-inside">Screenshots</a> ·
  <a href="#features">Features</a> ·
  <a href="#privacy">Privacy</a> ·
  <a href="#where-it-runs">Platforms</a> ·
  <a href="#questions">Questions</a> ·
  <a href="#for-developers">Developers</a>
</p>

![The Today screen: a 24-hour dial of the workday, a running timer, active time and time per project](docs/assets/today-dark.png)

<p align="center"><sub>All screenshots show sample data.</sub></p>

## Why Tempo

Filling in a timesheet from memory is slow and usually wrong. Tempo draws your day as a timeline while you work, so you assign what already happened to projects and clients.

- **It remembers for you.** Applications, time away and screen lock build the timeline automatically.
- **You correct it.** Assign, split, mark private or delete, with undo.
- **Your team hosts the data.** The dashboard runs on your own server, not on ours.
- **Nothing is hidden.** The person being tracked sees what is recorded, and what a team would receive before joining it.

It works on its own, without an account or an internet connection. A team is optional.

## How it works

```mermaid
flowchart LR
  subgraph computer["Each person's computer"]
    record["Tempo records the day"] --> review["They review and correct it"]
  end
  subgraph yours["A server your team runs"]
    dashboard["Team dashboard"]
  end
  review -- "Timed work only" --> dashboard
```

1. **Install the app** and choose what is measured. Nothing is recorded before you press Start.
2. **Work as usual.** The timeline builds itself; start a timer for work that goes on a timesheet.
3. **Correct the day** and assign it to projects. Export it, or let it reach your team's dashboard.

A team member sees what the team collects before joining. Window titles are never sent as text.

## A look inside

### Correct the day

![The Timeline screen: blocks of work with times, application, window title and project](docs/assets/timeline.png)

### See the week

| Timesheet | Activity |
|---|---|
| ![The Reports screen: a weekly chart by project and a timesheet with CSV export](docs/assets/reports.png) | ![The Performance screen: weekly hours, activity percentages and a day-by-day table](docs/assets/performance.png) |

### Run a team

![The team dashboard: hours, activity, manual time and amount owed for each member](docs/assets/team-dashboard.png)

### Light or dark

![The Today screen in the light theme](docs/assets/today-light.png)

## Features

| | |
|---|---|
| **Automatic timeline** | Applications and window titles, idle and lock detection, a question about time away when you return |
| **Timers and timesheets** | Start and stop timer, time added by hand, projects, clients, assignment rules, weekly timesheet, CSV export |
| **Focus and goals** | Focus sessions, daily goal, weekly limit, a reminder to start the timer |
| **Screenshots, optional** | None to three every ten minutes, blur, a notice each time, and you can delete any with its time |
| **Activity levels, optional** | The share of time with keyboard or mouse input. No productivity score |
| **Team dashboard** | Time per member in their own time zone, activity, screenshots, hourly rates, timesheet CSV |
| **Offline** | Tracking carries on; a team member's time is sent when the server is reachable |
| **Self-hosting** | One server program with a built-in database, and one command to back it up |

It does not do invoicing, payments, leave, shift scheduling, approvals, location tracking, website tracking or mobile.

## Privacy

![The first-run screen: what Tempo records, what it never does, and the choices to make](docs/assets/first-run.png)

| Data | Recorded on the computer | Sent to a team |
|---|---|---|
| Application in focus, and when | Yes | For timed work only |
| Window titles | If you choose (on by default) | **Never as text**, though a screenshot can show one |
| Away and screen lock | Yes | Not as such |
| Keyboard and mouse activity | Counts only, if you choose | For timed work only |
| Screenshots | If you choose (on by default) | Those taken during timed work |
| Timer times, project names, notes | Yes | Yes |
| Keys pressed, text typed, pointer positions | **Never** | Never |
| Sound, video, camera, clipboard, location | **Never** | Never |

A screenshot shows whatever is on screen. Exclusions stop an application or window title from being recorded at all, but an excluded window that is visible without being in focus can still appear in a screenshot.

Details: [what is collected](docs/05-privacy/DATA_COLLECTION.md) and [retention and deletion](docs/05-privacy/DATA_RETENTION.md).

**If you use Tempo on staff,** tell them in writing what is collected, record your lawful basis and check the law where each person works. There is a [notice template](docs/05-privacy/STAFF_NOTICE_TEMPLATE.md). Tempo does not make an organisation compliant.

## Where it runs

| | Windows 10 and 11 | Ubuntu 24.04 | Team server |
|---|---|---|---|
| Role | Primary desktop platform | Secondary desktop platform | Linux x64 |
| Screenshots | Yes | X11 sessions only | |
| Tested | Not yet on this version | Automated tests on a simulated desktop | Automated tests |

On GNOME Wayland, reading the focused window needs the "Focused Window D-Bus" extension. Full list: [supported platforms and known limitations](docs/SUPPORTED_PLATFORMS.md). macOS and mobile are not supported.

## Questions

**Can I use it now?**
There is no packaged release yet: you can build it from source. It is in development, has not had a working day of real use, has had no independent security review, and the installer is unsigned.

**Is it open source?**
Yes. It is licensed [AGPL-3.0-only](LICENSE). Outside contributions are not accepted yet.

**Does it record keystrokes?**
No. It counts the seconds in which the keyboard or mouse was used.

**Can my employer see my window titles?**
They are never sent as text. A screenshot shows whatever is on screen, titles included.

**Does it take screenshots without telling me?**
No. Before you join a team it tells you how many the team asks for, it tells you when that changes, and it can tell you each time one is taken.

---

## For developers

Needs Rust, Node.js and pnpm. Linux libraries and the Windows installer are covered in [development setup](docs/04-engineering/DEVELOPMENT_SETUP.md).

```sh
pnpm install
cargo test -p tempo-core -p tempo-platform   # core logic, no GUI libraries
pnpm --dir apps/desktop tauri dev            # run the desktop app
```

Try the team server on one computer:

```sh
cargo build --release --locked -p tempo-server
TEMPO_ADMIN_PASSWORD='choose a long one' TEMPO_DATA=./tempo-data ./target/release/tempo-server
```

Open the address it prints, sign in with any user name and that password, and add a member. For real use follow [deployment](docs/04-engineering/DEPLOYMENT.md): the server speaks plain HTTP, so never expose it without TLS.

| Folder | Contents |
|---|---|
| `crates/tempo-core` | Data model, timeline, activity, what a team receives (Rust, SQLite) |
| `crates/tempo-platform` | Windows and Linux desktop access |
| `apps/desktop` | Desktop app (Tauri, React, TypeScript) |
| `apps/server` | Team server and dashboard (Rust) |
| `deploy` | Service file and HTTPS proxy example |
| `design` | Logo, colour and type tokens |

| Read | For |
|---|---|
| [Data collected](docs/05-privacy/DATA_COLLECTION.md) · [Retention](docs/05-privacy/DATA_RETENTION.md) | Privacy |
| [Supported platforms](docs/SUPPORTED_PLATFORMS.md) | Known limitations |
| [Deployment](docs/04-engineering/DEPLOYMENT.md) · [Troubleshooting](docs/TROUBLESHOOTING.md) | Running it |
| [Changelog](CHANGELOG.md) | What changed |
| [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md) · [Third-party notices](THIRD_PARTY_NOTICES.md) | Legal and community |

---

Vormela Tempo is made by [Vormela Core](https://vormelacore.com). Vormela Core is a technology company that builds SaaS products, custom software and Frappe/ERPNext systems for growing businesses in the UK, Europe, the Gulf and the US. Write to [hello@vormelacore.com](mailto:hello@vormelacore.com).
