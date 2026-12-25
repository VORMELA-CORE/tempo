"""First run, and what the collector stores for each thing the desktop can report."""

import time

from harness import MINUTE


def onboarding(app):
    app.shot("onboarding")
    app.check("first run shows the consent screen", "Nothing is recorded until you press Start" in app.text())
    time.sleep(3)
    app.check("nothing is stored before consent", app.one("select count(*) from observation") == 0)
    app.button("Start recording")
    app.eventually("Start recording turns recording on", lambda: app.settings().get("onboarded"))
    app.check("window titles choice is saved", app.settings()["record_titles"] is True)
    autostart = list(app.root.rglob("autostart/*.desktop"))
    app.check("start at sign-in is registered", autostart and "--hidden" in autostart[0].read_text(), autostart)
    app.eventually("the focused window is recorded with its title",
                   lambda: app.query("select 1 from observation where app='editor' and title='notes.txt'"))


def collector(app):
    app.desktop(app="browser", title="Docs")
    app.eventually("switching application starts a new span",
                   lambda: app.query("select 1 from observation where app='browser' and title='Docs'"))
    app.desktop(app="KeePassXC", title="vault secret-vault-name")
    app.eventually("an excluded application is stored as an anonymous block",
                   lambda: app.query("select 1 from observation where kind='excluded' and app is null and title is null"))
    app.desktop(app="browser", title="secret-bank - Private Browsing")
    time.sleep(2.5)
    app.check("excluded names never reach the database files",
              not app.on_disk("secret-vault-name") and not app.on_disk("secret-bank") and not app.on_disk("KeePassXC"))

    app.desktop(app="editor", title="plan.md")
    time.sleep(2)
    app.desktop(locked=True)
    app.eventually("a locked screen is recorded as locked", lambda: app.query("select 1 from observation where kind='locked'"))
    app.desktop(locked=False)

    app.go("Settings")
    app.choose("//label[contains(.,'Count me as away')]/select", "2 minutes")
    app.desktop(idle_ms=121_000)
    app.eventually("no input for the chosen time is recorded as away", lambda: app.query("select 1 from observation where kind='idle'"))
    overlap = app.one("select count(*) from observation a join observation b on a.id < b.id and a.start_ms < b.end_ms and b.start_ms < a.end_ms")
    app.check("recorded spans never overlap", overlap == 0, overlap)
    app.desktop(idle_ms=0)

    app.click("//label[contains(.,'Record window titles')]/input")
    app.desktop(app="mail", title="confidential-subject")
    app.eventually("with titles off the application is still recorded", lambda: app.query("select 1 from observation where app='mail'"))
    app.check("with titles off no title is stored", not app.on_disk("confidential-subject"))

    app.button("Pause", "//header")
    app.eventually("Pause is shown in the header", lambda: "Paused" in app.text("header"))
    last = app.one("select max(end_ms) from observation")
    app.desktop(app="paused-app", title="")
    time.sleep(3)
    app.check("nothing is recorded while paused",
              app.one("select max(end_ms) from observation") == last and not app.on_disk("paused-app"))
    app.button("Resume", "//header")
    app.eventually("Resume records again", lambda: app.query("select 1 from observation where app='paused-app'"))
    gap = app.one("select min(start_ms) from observation where app='paused-app'") - last
    app.check("the paused time is not filled in afterwards", gap >= 2500, gap)
    app.button("Pause", "//header")


def settings(app):
    app.go("Settings")
    app.choose("//label[contains(.,'Keep recorded activity')]/select", "30 days")
    app.check("retention is saved", app.settings()["retention_days"] == 30)
    app.click("//label[contains(.,'sign in')]/input")
    app.eventually("start at sign-in can be turned off", lambda: not list(app.root.rglob("autostart/*.desktop")))
    for theme, expected in (("Dark", "dark"), ("Light", "light")):
        app.choose("//label[normalize-space(span)='Theme']/select", theme)
        app.eventually(f"{theme.lower()} theme applies", lambda: app.js("return document.documentElement.dataset.theme") == expected)
        app.shot(f"settings-{expected}")
