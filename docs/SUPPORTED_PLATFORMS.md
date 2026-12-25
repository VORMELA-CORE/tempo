# Supported platforms and known limitations

"Tested" means this version was run there. Nothing has had a real working day of use yet.

## Desktop

| | Windows 10 and 11 (x64) | Ubuntu 24.04, GNOME Wayland | Ubuntu 24.04, X11 |
|---|---|---|---|
| State of 0.5.0 | **Unverified.** 0.4.1 passed an install and recording check in CI on Windows Server | Unverified on a real session | End-to-end tests, on a virtual X server with a simulated desktop |
| Focused application and title | Yes | Needs the "Focused Window D-Bus" extension | Yes |
| Idle and lock | Yes | Yes | GNOME only; other desktops are told it is missing |
| Keyboard and mouse shown separately | Yes | No, one activity figure | No, one activity figure |
| Screenshots | Yes | **No** | Needs `x11-apps` |
| Tray icon | Yes | Needs the AppIndicator extension | Depends on the desktop |
| Start at sign-in | Yes | Yes | Yes |

Other Linux distributions, ARM computers, macOS and mobile are not supported. The `.deb` is built on Ubuntu 22.04 in CI.

## Server

Linux x64 with systemd. SQLite is built in. Built and tested on Ubuntu 24.04.

## Installing, updating and removing the desktop app

- **Install:** Windows `Tempo_<version>_x64-setup.exe` (per user, no administrator rights). Ubuntu `sudo apt install ./Tempo_<version>_amd64.deb`.
- **Update:** quit Tempo from the tray, then run the newer installer. There are no automatic updates. Data is kept and upgraded on start.
- **Remove:** turn off "Start Tempo when I sign in", quit, then uninstall from Windows Settings or `sudo apt remove tempo`. Activity data stays on the computer: delete `%LOCALAPPDATA%\com.vormelacore.tempo` or `~/.local/share/com.vormelacore.tempo` yourself, after "Delete everything" if you prefer.

## Known limitations

- A computer that is switched off or asleep with a timer running keeps the timer going. Tempo asks about the absence on return; until you answer, a team sees that time, marked as added by hand.
- Only the most recent unanswered absence is asked about.
- Changes and deletions reach the team server for the last 14 days. Older data stays there until the server's retention ends or a manager removes the member.
- An excluded window that is visible but not in focus can appear in a screenshot.
- A screenshot can show window titles and anything else on screen.
- One computer per team member.
- On the two days a year when clocks change, dashboard clock times for the hours before the change can be an hour out. Durations are not affected.
- Leaving a team restores your own screenshot and activity choices only if you joined with 0.5.0 or later.
- In a team, activity is kept past your retention setting until it has been sent.
- A member cannot see on the server what it holds about them; their own export shows what their computer holds.
- One shared manager password, no audit log, no limit on sign-in attempts beyond a short delay.
- Neither the database nor screenshots are encrypted by Tempo; use disk encryption.
- Mouse jigglers and similar are not detected. Activity levels do not measure the quality of work.
- The installer is not signed.
