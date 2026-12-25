"""Time-away prompts, export, deletion, restart behaviour and layout."""

import json
import subprocess
import time

import seed
from harness import MINUTE

PROMPT = "//section[@aria-label='Time away']"


def away_day(app, timer_from=None):
    seed.clear(app)
    seed.span(app, 90, 60, name="Code.exe")
    seed.span(app, 60, 10, "idle")
    seed.span(app, 10, 5, name="Code.exe")
    app.query("insert into project (name, colour) values ('Atlas', 1)")
    if timer_from:
        app.query("insert into entry (project_id, start_ms, note) select id, ?, '' from project", seed.now_ms() - timer_from * MINUTE)
    seed.paused_reload(app, "Today")


def lengths(app):
    return [(round((end - start) / MINUTE) if end else "running")
            for start, end in app.query("select start_ms, end_ms from entry order by start_ms")]


def away(app):
    away_day(app)
    app.check("time away is asked about", app.has(PROMPT) and "Count it as work" in app.text(".away"), app.text(".away"))
    app.shot("away")
    app.choose(f"{PROMPT}//select", "Atlas")
    app.button("Add this time", PROMPT)
    app.eventually("time away can be added to a project", lambda: lengths(app) == [50])
    app.eventually("the question goes once answered", lambda: not app.has(PROMPT))

    away_day(app)
    app.button("Leave as away", PROMPT)
    app.eventually("time away can be left as away", lambda: not app.has(PROMPT) and app.one("select count(*) from entry") == 0)

    for label, expected, name in (("Remove that time", [20, "running"], "removed from a running timer"),
                                  (None, [20], "used to stop the timer when you left"),
                                  ("Keep it", ["running"], "kept on the timer")):
        away_day(app, timer_from=80)
        app.shot("away-timer")
        if label:
            app.button(label, PROMPT)
        else:
            app.click(f"{PROMPT}//button[starts-with(.,'Stop timer at')]")
        app.eventually(f"time away can be {name}", lambda: lengths(app) == expected and not app.has(PROMPT))
        if label == "Remove that time":
            app.button("Undo", "//div[@role='status']")
            app.eventually("that removal can be undone", lambda: lengths(app) == ["running"])

    seed.clear(app)
    seed.span(app, 300, 200, name="Code.exe")
    app.query("insert into entry (start_ms, note) values (?, '')", seed.now_ms() - 250 * MINUTE)
    seed.span(app, 2, 1, name="Code.exe")
    seed.paused_reload(app, "Today")
    app.check("a timer left running while the computer was off is noticed", "timer kept running" in app.text(".away"))


def privacy(app):
    seed.day(app)
    app.go("Privacy")
    app.shot("privacy")
    app.type("//input[@aria-label='Text to exclude']", "Banking")
    app.button("Add exclusion")
    app.eventually("an exclusion can be added", lambda: app.one("select count(*) from exclusion where pattern='banking'") == 1)
    app.click("//button[@aria-label='Remove banking']")
    app.eventually("an exclusion can be removed", lambda: app.one("select count(*) from exclusion where pattern='banking'") == 0)

    for old in (app.root / "home").rglob("tempo-export-*"):
        old.unlink()
    app.button("Export everything (JSON)")
    app.eventually("JSON export is written", lambda: list((app.root / "home").rglob("*.json")))
    exported = json.loads(list((app.root / "home").rglob("*.json"))[0].read_text())
    app.check("the export holds the recorded titles", "Booking flow" in json.dumps(exported))
    app.button("Export timeline (CSV)")
    app.eventually("CSV export is written", lambda: list((app.root / "home").rglob("*.csv")))

    app.query("insert into entry (start_ms, note) values (?, 'running')", seed.now_ms() - 30 * MINUTE)
    # The new timer changes what is on screen at the next refresh; let that happen before clicking.
    time.sleep(5.5)
    app.button("Delete these days")
    app.button("Confirm: this cannot be undone")
    app.eventually("deleting today removes its activity", lambda: app.one("select count(*) from observation") == 0)
    start = app.one("select start_ms from entry where end_ms is null")
    app.check("a running timer is not moved into the future", start is None or start <= seed.now_ms() + 1000,
              start and (start - seed.now_ms()) // MINUTE)
    app.check("permanent deletion offers no Undo", not app.has("//div[@role='status']/button[.='Undo']"))

    seed.day(app)
    app.query("insert into project (name, colour) values ('doomed-project', 1)")
    seed.paused_reload(app, "Timeline")
    app.click("//div[@role='option'][contains(.,'Documentation')]")
    app.button("Mark private")
    app.go("Privacy")
    app.button("Delete everything")
    app.check("delete everything asks first", app.one("select count(*) from observation") > 0)
    app.button("Confirm: this cannot be undone")
    app.eventually("delete everything empties the database",
                   lambda: all(app.one(f"select count(*) from {t}") == 0 for t in ("observation", "entry", "project", "rule", "mark")))
    app.check("no deleted text remains in the database files", not app.on_disk("Booking flow") and not app.on_disk("doomed-project"))
    app.check("delete everything cannot be undone", not app.has("//div[@role='status']/button[.='Undo']"))
    app.check("settings and exclusions survive", app.settings()["onboarded"] and app.one("select count(*) from exclusion") >= 6)


def layout(app):
    seed.day(app)
    app.query("insert into project (name, client, colour) values (?, ?, 1)", "A very long project name " * 3, "A very long client name " * 3)
    app.query("insert into observation (kind, start_ms, end_ms, app, title) values ('active', ?, ?, ?, ?)",
              seed.now_ms() - 200 * MINUTE, seed.now_ms() - 180 * MINUTE, "AnApplicationWithAnExtremelyLongExecutableName.exe", "unbroken" * 40)
    app.request("POST", f"/session/{app.session}/window/rect", {"width": 900, "height": 600})
    time.sleep(1)
    for theme in ("dark", "light"):
        app.query("update setting set value=json_set(value, '$.theme', ?) where key='settings'", theme)
        time.sleep(5.5)
        for page in ("Today", "Timeline", "Projects", "Applications", "Reports", "Privacy", "Settings"):
            app.go(page)
            time.sleep(0.5)
            app.shot(f"small-{theme}-{page.lower()}")
            over = app.js("const m=document.querySelector('main'); return Math.max(document.documentElement.scrollWidth - innerWidth, m.scrollWidth - m.clientWidth)")
            app.check(f"{page} fits the smallest window ({theme})", over <= 1, f"{over}px too wide")
            height = app.js("return document.querySelector('header').offsetHeight")
            app.check(f"{page} header stays on one line ({theme})", height < 90, f"{height}px tall")
            unnamed = app.js(
                "return [...document.querySelectorAll('button,input,select')].filter(e => !(e.getAttribute('aria-label') || e.innerText.trim()"
                " || e.title || e.placeholder || (e.labels && e.labels.length) || e.tagName === 'SELECT' && e.options[0])).map(e => e.outerHTML.slice(0, 80))")
            app.check(f"{page} controls all have names ({theme})", not unnamed, unnamed)
    app.query("insert into entry (project_id, start_ms) select id, ? from project limit 1", seed.now_ms() - 100 * MINUTE)
    time.sleep(5.5)
    for page in ("Applications", "Settings"):
        app.go(page)
        height = app.js("return document.querySelector('header').offsetHeight")
        app.check(f"{page} header stays on one line with a long project on the timer", height < 90, f"{height}px tall")
    app.query("delete from entry where end_ms is null")
    app.request("POST", f"/session/{app.session}/window/rect", {"width": 1180, "height": 760})


def restart(app):
    seed.clear(app)
    app.check("no script errors so far", app.js("return window.__errors") == [], app.js("return window.__errors"))
    app.go("Today")
    app.js("const real = Date.now; Date.now = () => real() + 86400000;")
    expected = time.strftime("%-d %B", time.localtime(time.time() + 86400))
    app.eventually("an app left open overnight moves on to the new day",
                   lambda: expected in app.text("main") and "Back to today" not in app.text("main"))
    app.js("location.reload()")
    time.sleep(2)
    app.close()
    app.open()
    app.check("pause and settings survive a restart", "Paused" in app.text("header") and app.settings()["retention_days"] == 30)

    app.button("Resume", "//header")
    app.desktop(app="after-close", title="")
    second = subprocess.Popen([app.binary], env=app.env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    try:
        app.check("a second copy hands over and exits", second.wait(8) == 0)
    except subprocess.TimeoutExpired:
        second.kill()
        app.check("a second copy hands over and exits", False, "still running")
    app.close_window()
    time.sleep(2)
    app.desktop(app="while-hidden", title="")
    app.eventually("closing the window keeps recording", lambda: app.query("select 1 from observation where app='while-hidden'"))

    report = app.root / "report.txt"
    subprocess.run([app.binary, "--self-test", str(report)], env=app.env, timeout=30, capture_output=True)
    app.check("self-test reads the desktop and stores a sample", report.exists() and report.read_text().startswith("ok:"),
              report.exists() and report.read_text())
