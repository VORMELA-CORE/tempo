# Data collection

`implemented`, except browser domain, URL path, Git context and accounts, which are `planned`. Anything not listed here is not collected.

| Data | Default | Where | Control |
|---|---|---|---|
| Application identifier | On after onboarding | Device | Exclude, pause |
| Window title | Explicit choice at onboarding | Device | Off globally or per app |
| Idle duration (from the OS, not from input events) | On | Device | Threshold |
| Lock, sleep, pause | On | Device | |
| Browser domain | On only if the extension is installed | Device | Exclude domains |
| URL path | **Off** | Device | Opt-in per domain |
| Query strings, fragments, page content | **Never** | | |
| Private or incognito windows | **Never** (also not enabled in the extension) | | |
| Time entries, projects, notes | User creates | Device; server after joining a team | Edit, delete |
| Member name (teams) | Added by the manager | Server | Manager can remove the member |
| Activity level: seconds per minute with keyboard or mouse input | Chosen at onboarding; off on upgrade | Device; server for timer time | Settings, team policy |
| Screenshots of all screens (JPEG) | Chosen at onboarding, 1 per 10 min while a timer runs; off on upgrade | Device; server for timer time | Frequency, blur, delete |
| Application names, time entries, notes (teams) | On joining a team | Server, timer time only | Mark private, delete, leave |
| Which keys, typed text, pointer positions, screen video, audio, clipboard, camera, location | **Never** | | |

## Also sent to a team server (0.5.0)
The start and end of each of the member's days and their clock's offset from UTC, so the dashboard counts the same days; and a random identifier of the computer, so one code is not used on two.

## Default exclusions
Known password managers (application dropped) and private browser windows. The list is visible and editable. Title-based detection of private windows outside the extension is unreliable, so the product must not promise it.

## Telemetry
None. No analytics or crash reporting by default. A future opt-in report must be previewable and free of activity data.
