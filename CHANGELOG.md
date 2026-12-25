# Changelog

Format: [Keep a Changelog](https://keepachangelog.com/en/1.1.0/).

## Unreleased

### 0.5.0 (not released)
- Fixed: team days follow each member's time zone; time over midnight is split; overlapping entries count once; long offline spells are sent in full; short retention no longer removes server history; a block of activity is no longer lost at the start of the send window; away time is not written over a pause; a paused recording says a running timer is still counting; missing idle detection on Linux is reported; the first send after an upgrade no longer covers days a retention setting had already purged.
- Added: what a team collects is shown before joining; own choices are restored on leaving; notice when team settings change; one computer per member code; `tempo-server backup`; service file, proxy example, third-party notices, troubleshooting, platform and staff-notice documents.

### Changed
- Version 0.4.1: new logo (V and T mark) on the app, tray, installer icon, first-run screen and team dashboard; every clock time and duration set in JetBrains Mono; rewritten README with screenshots.

### Fixed
- The "Start recording" button stays in view on screens shorter than the first-run page.

### Added
- Version 0.4.0: screenshots while a timer runs (0 to 3 every ten minutes, blur, notice, delete with its time), keyboard and mouse activity levels, a Performance page, daily goal, weekly limit, a reminder to start the timer, and a self-hosted team server with a manager dashboard, hourly rates and a timesheet CSV.

### Changed
- Version 0.3.0: new interface. The day is drawn as a 24-hour dial with noon at the top, with focus sessions on an inner line and a live marker showing recording state. New navigation rail, timer capsule, switches, week chart and motion, all respecting reduced motion.

### Added
- Version 0.2.0: undo for corrections and deletions, assigning part of a block, prompts for time away (including a timer left running), and an end-to-end test.
- Version 0.1.0 desktop app (Windows first, Linux secondary): automatic timeline, idle and lock handling, corrections, projects and rules, timer and manual entries, weekly timesheet with CSV export, exclusions, pause, delete, tray, command palette, onboarding.
- Windows installer built by cross-compilation, and a CI workflow for Windows and Ubuntu (first run 2026-12-14).

### Fixed
- Deleting today's data no longer moves a running timer into the future.
- A new rule for the same text now replaces the old one.
- A window left open overnight moves on to the new day.
- The Applications page and header no longer overflow at small window sizes.
