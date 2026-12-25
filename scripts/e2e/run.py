#!/usr/bin/env python3
"""End-to-end test of the desktop app on Linux.

    pnpm --dir apps/desktop tauri build --debug --no-bundle
    cargo build -p tempo-server
    scripts/e2e/run.py target/debug/Tempo [screenshot folder]

Needs Xvfb, dbus-daemon, xwininfo, xwd, xprop and WebKitWebDriver (package webkit2gtk-driver).
"""

import shutil
import sys

from flow_privacy import away, layout, privacy, restart
from flow_recording import collector, onboarding, settings
from flow_team import monitoring, team
from flow_work import applications, projects, reports, timeline, timer, today
from harness import App

FLOWS = {
    "Onboarding": onboarding, "Collector": collector, "Settings": settings, "Projects": projects,
    "Applications": applications, "Today": today, "Timeline": timeline, "Timer and palette": timer,
    "Reports": reports, "Time away": away, "Privacy": privacy, "Layout": layout, "Restart": restart,
    "Monitoring": monitoring, "Team": team,
}


def main():
    binary = sys.argv[1] if len(sys.argv) > 1 else "target/debug/Tempo"
    driver = shutil.which("WebKitWebDriver")
    if not driver:
        sys.exit("WebKitWebDriver is not on PATH")
    app = App(binary, driver, sys.argv[2] if len(sys.argv) > 2 else "target/e2e")
    try:
        app.start()
        for name, flow in FLOWS.items():
            app.step(name, flow)
    finally:
        app.stop()
    failed = [name for name, passed in app.results if not passed]
    print(f"\n{len(app.results) - len(failed)} passed, {len(failed)} failed")
    for name in failed:
        print("  -", name)
    sys.exit(1 if failed else 0)


if __name__ == "__main__":
    main()
