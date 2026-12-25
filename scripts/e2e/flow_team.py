"""Screenshots, activity levels and the team server, with real screen capture on the virtual screen."""

import base64
import json
import sqlite3
import subprocess
import time
import urllib.error
import urllib.parse
import urllib.request
from pathlib import Path

FAKE_XPROP = """#!{python}
import json, sys
state = json.load(open({state!r}))
if "-root" in sys.argv:
    print("_NET_ACTIVE_WINDOW(WINDOW): window id # 0x1")
else:
    print('WM_CLASS(STRING) = "instance", "%s"' % state["app"])
    print('_NET_WM_NAME(UTF8_STRING) = "%s"' % state["title"])
"""

SERVER = "http://127.0.0.1:8790"
PASSWORD = "a-long-test-password"


def shots(app):
    return app.query("select taken_ms from screenshot order by taken_ms")


def pictures(app):
    folder = app.db_path.parent / "screens"
    return sorted(p.name for p in folder.glob("*.jpg")) if folder.exists() else []


def quiet_for(app, seconds=7):
    """True when no new screenshot appears for long enough that one would have been due twice."""
    time.sleep(2)
    before = len(shots(app))
    time.sleep(seconds)
    return len(shots(app)) == before


def monitoring(app):
    shim = app.root / "bin/xprop"
    shim.write_text(FAKE_XPROP.format(python=__import__("sys").executable, state=str(app.root / "desktop.json")))
    shim.chmod(0o755)
    app.desktop(app="editor", title="plan.md", idle_ms=0, locked=False)
    app.relaunch(XDG_SESSION_TYPE="x11", TEMPO_E2E_CAPTURE="1")

    app.go("Settings")
    if app.settings()["paused"]:
        app.button("Resume", "//header")
    app.choose("//label[contains(.,'Screenshots every ten minutes')]/select", "1")
    app.check("screenshot frequency is saved", app.settings()["screenshots_per_slot"] == 1)
    if not app.settings()["activity_levels"]:
        app.click("//label[contains(.,'keyboard and mouse activity')]/input")
    if app.has("//header//button[normalize-space(.)='Stop timer']"):
        app.button("Stop timer", "//header")
    app.check("no screenshot without a running timer", quiet_for(app))

    before = app.one("select coalesce(sum(active), 0) from activity")
    app.button("Start timer", "//header")
    app.eventually("a screenshot is taken while the timer runs", lambda: shots(app), 20)
    app.eventually("the picture and its thumbnail are written", lambda: len(pictures(app)) >= 2)
    full = next(p for p in (app.db_path.parent / "screens").glob("*.jpg") if not p.name.endswith("thumb.jpg"))
    data = full.read_bytes()
    app.check("the picture is a real JPEG of the screen", data[:3] == b"\xff\xd8\xff" and len(data) > 3000, len(data))
    app.eventually("seconds with input are counted as active",
                   lambda: app.one("select coalesce(sum(active), 0) from activity") > before + 3)

    app.desktop(app="KeePassXC", title="vault")
    app.check("no screenshot while an excluded application is in front", quiet_for(app))
    app.desktop(app="editor", title="plan.md", locked=True)
    app.check("no screenshot while the screen is locked", quiet_for(app))
    app.desktop(locked=False, idle_ms=20 * 60_000)
    app.check("no screenshot while away", quiet_for(app))
    app.desktop(idle_ms=0)
    app.button("Pause", "//header")
    app.check("no screenshot while paused", quiet_for(app))
    app.button("Resume", "//header")
    app.button("Stop timer", "//header")
    app.check("screenshots stop with the timer", quiet_for(app))

    app.go("Screenshots")
    app.eventually("the screenshots page shows the pictures",
                   lambda: app.js("return [...document.querySelectorAll('.shots img')].filter(i => i.naturalWidth > 0).length") > 0)
    app.shot("screenshots")
    count, files = len(shots(app)), len(pictures(app))
    app.click("(//button[contains(@class,'shot')])[1]")
    app.shot("screenshot-open")
    app.click("//div[@role='dialog']//button[starts-with(normalize-space(.),'Delete with')]")
    app.check("deleting asks first", len(shots(app)) == count)
    app.click("//div[@role='dialog']//button[starts-with(normalize-space(.),'Confirm')]")
    app.eventually("a deleted screenshot leaves the database and the disk",
                   lambda: len(shots(app)) == count - 1 and len(pictures(app)) == files - 2)

    app.go("Performance")
    app.eventually("performance shows an activity level", lambda: "Activity" in app.text(".stats") and "%" in app.text(".stats"))
    app.shot("performance")
    app.check("no errors in the window", app.js("return window.__errors.length") == 0, app.js("return window.__errors"))


def server_get(path, password=PASSWORD, data=None):
    headers = {"Authorization": "Basic " + base64.b64encode(f"boss:{password}".encode()).decode()}
    if data is not None:
        headers["Origin"] = SERVER
        data = urllib.parse.urlencode(data).encode()
    with urllib.request.urlopen(urllib.request.Request(SERVER + path, data, headers), timeout=10) as reply:
        return reply.read().decode()


def team(app):
    binary = Path(app.binary).parent / "tempo-server"
    folder = app.root / "server"

    def serve(data, port, **environment):
        process = subprocess.Popen(
            [str(binary)],
            env={"TEMPO_ADMIN_PASSWORD": PASSWORD, "TEMPO_LISTEN": f"127.0.0.1:{port}", "TEMPO_DATA": str(data),
                 "PATH": "/usr/bin", **environment},
            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        app.processes.insert(0, process)
        return process

    server = serve(folder, 8790)

    def held(sql):
        with sqlite3.connect(folder / "team.db", timeout=10) as db:
            return db.execute(sql).fetchall()

    def up():
        try:
            return "Team settings" in server_get("/")
        except (OSError, urllib.error.URLError):
            return False

    app.wait(up, "the server to start")
    try:
        server_get("/", password="wrong")
        app.check("the dashboard refuses a wrong password", False)
    except urllib.error.HTTPError as error:
        app.check("the dashboard refuses a wrong password", error.code == 401, error.code)
    added = server_get("/members", data={"name": "Sample Member", "rate": "20"})
    token = added.split("<code>")[1].split("</code>")[0]

    earlier = app.one("select count(*) from entry")
    own_choice = 3
    app.go("Settings")
    app.choose("//label[contains(.,'Screenshots every ten minutes')]/select", str(own_choice))
    app.go("Settings")
    app.type("//input[@aria-label='Team server address']", SERVER)
    app.type("//input[@aria-label='Your code']", token)
    app.button("Continue")
    app.eventually("joining first says what the team collects", lambda: "every ten minutes while the timer runs" in app.text("main"))
    app.check("and nothing is joined until it is accepted", app.one("select count(*) from setting where key='team'") == 0)
    app.button("Join team")
    app.eventually("joining shows who and which team", lambda: "Sample Member" in app.text("main"))
    app.check("the team's screenshot setting is applied and locked",
              app.js("return document.evaluate(\"//label[contains(.,'Screenshots every ten minutes')]/select\", document, null, 9).singleNodeValue.disabled"))

    app.desktop(app="editor", title="private-title-never-shared")
    app.button("Start timer", "//header")
    known = len(shots(app))
    app.eventually("a screenshot is taken after joining", lambda: len(shots(app)) > known, 20)
    app.button("Stop timer", "//header")
    app.button("Send now")
    app.eventually("the server receives the timer entry", lambda: held("select 1 from entry"), 20)
    app.check("time from before joining is not sent", len(held("select 1 from entry")) == 1 and earlier >= 1,
              (len(held("select 1 from entry")), earlier))
    app.eventually("screenshots reach the server", lambda: list(folder.glob("shots/*/*.thumb.jpg")), 20)
    app.check("window titles never reach the server",
              not any(b"private-title-never-shared" in p.read_bytes() for p in folder.glob("team.db*")))
    page = server_get("/member/1")
    app.check("the manager sees the member's day", "Sample Member" in page and "/thumb" in page and "editor" in page)
    app.check("the timesheet export has an amount", "Sample Member" in server_get("/export.csv"))

    before = len(held("select 1 from shot"))
    # Delete the newest picture, which is one the server holds.
    newest = app.one("select id from screenshot order by taken_ms desc limit 1")
    newest_at = app.one(f"select taken_ms from screenshot where id={newest}")
    app.js("window.__TAURI_INTERNALS__.invoke('delete_screenshot', {id: arguments[0]})", newest)
    app.go("Settings")
    app.button("Send now")
    app.eventually("a deletion reaches the server",
                   lambda: not held(f"select 1 from shot where taken_ms={newest_at}") and len(held("select 1 from shot")) < before, 20)
    app.shot("team")
    app.button("Start timer", "//header")
    app.button("Pause", "//header")
    app.eventually("in a team, pausing stops the timer",
                   lambda: app.one("select count(*) from entry where end_ms is null") == 0)
    app.button("Start timer", "//header")
    app.eventually("and starting a timer resumes recording", lambda: app.settings()["paused"] is False)
    app.button("Stop timer", "//header")
    offline_and_restore(app, server, serve, binary, folder, held)
    app.go("Settings")
    app.button("Leave team")
    app.eventually("leaving removes the link", lambda: app.one("select count(*) from setting where key='team'") == 0)
    app.check("and puts back the member's own screenshot choice",
              app.settings()["screenshots_per_slot"] == own_choice, (app.settings()["screenshots_per_slot"], own_choice))
    app.check("no errors in the window", app.js("return window.__errors.length") == 0, app.js("return window.__errors"))


def offline_and_restore(app, server, serve, binary, folder, held):
    """Work with the server down, catch up with it in a far time zone, then back it up and restore it."""
    since = json.loads(app.one("select value from setting where key='team'"))["since_ms"]
    total = "select coalesce(sum(end_ms - start_ms), 0) from entry"

    def here():
        return app.one(total + " where start_ms >= ?", since)

    server.terminate()
    server.wait(5)
    app.desktop(app="editor", title="offline.md", idle_ms=0, locked=False)
    app.button("Start timer", "//header")
    time.sleep(3)
    app.desktop(app="browser", title="research")
    time.sleep(3)
    app.desktop(locked=True)
    time.sleep(3)
    app.desktop(locked=False, app="editor")
    time.sleep(3)
    app.button("Stop timer", "//header")
    app.go("Settings")
    app.button("Send now")
    app.eventually("an unreachable server is reported", lambda: "Not synchronised" in app.text("main"), 40)

    # Fourteen hours ahead of UTC, so any use of the server's zone would show.
    server = serve(folder, 8790, TZ="Pacific/Kiritimati")

    def reachable(port=8790):
        try:
            with urllib.request.urlopen(urllib.request.Request(
                    f"http://127.0.0.1:{port}/", headers={"Authorization": "Basic " + base64.b64encode(f"b:{PASSWORD}".encode()).decode()}), timeout=5):
                return True
        except OSError:
            return False

    app.wait(reachable, "the server to restart")
    app.button("Send now")
    app.eventually("time tracked offline arrives, and the totals agree to the millisecond",
                   lambda: held(total)[0][0] == here(), 30)
    app.check("sending again does not duplicate anything",
              (app.button("Send now"), time.sleep(3), held(total)[0][0] == here())[-1], (held(total)[0][0], here()))
    days = held("select offset_min from member_day")
    offset = time.localtime().tm_gmtoff // 60
    app.check("the server holds the member's own days, not its own", days and all(d == (offset,) for d in days), days[:2])

    copy = app.root / "backup"
    made = subprocess.run([str(binary), "backup", str(copy)], env={"TEMPO_DATA": str(folder), "PATH": "/usr/bin"},
                          capture_output=True, text=True, timeout=30)
    app.check("the running server can be backed up", made.returncode == 0, made.stderr)
    restored = serve(copy, 8791)
    app.wait(lambda: reachable(8791), "the restored server to start")
    with sqlite3.connect(copy / "team.db", timeout=10) as db:
        app.check("the restored copy holds the same time", db.execute(total).fetchone()[0] == here())
    pictures_held = sorted(p.name for p in folder.glob("shots/*/*.jpg"))
    app.check("and the same pictures", sorted(p.name for p in copy.glob("shots/*/*.jpg")) == pictures_held, len(pictures_held))
    restored.terminate()
    restored.wait(5)
