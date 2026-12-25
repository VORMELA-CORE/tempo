"""A known working day, written straight into the database while recording is paused."""

import time

from harness import MINUTE


def now_ms():
    return int(time.time() * 1000)


def clear(app):
    for table in ("mark", "observation", "entry", "rule", "project"):
        app.query(f"delete from {table}")
    app.query("delete from setting where key='away_answered'")


def span(app, start, end, kind="active", name=None, title=None):
    """`start` and `end` are minutes before now."""
    now = now_ms()
    app.query("insert into observation (kind, start_ms, end_ms, app, title) values (?,?,?,?,?)",
              kind, now - start * MINUTE, now - end * MINUTE, name, title)


def day(app):
    clear(app)
    span(app, 170, 120, name="Code.exe", title="timeline.rs")
    span(app, 120, 100, name="msedge.exe", title="Documentation")
    span(app, 100, 60, name="Figma.exe", title="Booking flow")
    span(app, 60, 45, "idle")
    span(app, 45, 20, name="slack.exe", title="Team chat")
    # Quick switching, which the timeline folds into one row.
    for i, name in enumerate(("Code.exe", "chrome.exe", "slack.exe")):
        span(app, 20 - i * 0.3, 19.7 - i * 0.3, name=name)


def paused_reload(app, page):
    """Shows freshly seeded data at once instead of waiting for the five second refresh."""
    app.go("Privacy")
    app.go(page)
    time.sleep(5.5)
