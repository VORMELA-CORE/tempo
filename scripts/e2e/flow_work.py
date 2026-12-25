"""Projects, rules, Today, the timeline, the timer and reports, against a known day."""

import datetime
import time

import seed
from harness import MINUTE

ROW = "//div[@role='option']"


def row(text):
    return f"{ROW}[contains(.,'{text}')]"


def project_id(app, name):
    return app.one("select id from project where name=?", name)


def projects(app):
    seed.day(app)
    app.go("Projects")
    app.button("Add project")
    app.check("a project needs a name", app.one("select count(*) from project") == 0)
    for name, client in (("Atlas", "Example Freight"), ("Harbour", "")):
        app.type("//input[@aria-label='Project name']", name)
        app.type("//input[@aria-label='Client']", client or " ")
        if name == "Atlas":
            app.click("//button[@aria-label='Colour 3']")
            app.click("//label[contains(.,'Billable')]/input")
        app.button("Add project")
        app.wait(lambda: project_id(app, name), name)
    app.check("projects are saved with client, colour and billable",
              app.query("select client, colour, billable from project where name='Atlas'") == [("Example Freight", 3, 1)])
    app.button("Edit", "//tr[contains(.,'Harbour')]")
    app.type("//input[@aria-label='Project name']", "Harbour North")
    app.button("Save")
    app.eventually("a project can be renamed", lambda: project_id(app, "Harbour North"))
    app.button("Archive", "//tr[contains(.,'Harbour North')]")
    app.eventually("a project can be archived", lambda: app.one("select archived from project where name='Harbour North'") == 1)
    app.button("Restore", "//tr[contains(.,'Harbour North')]")
    app.eventually("an archived project can be restored", lambda: app.one("select archived from project where name='Harbour North'") == 0)

    app.type("//input[@aria-label='Text to match']", "code")
    app.choose("//form[.//input[@aria-label='Text to match']]/select[2]", "Atlas")
    app.button("Add rule")
    app.eventually("a rule is added", lambda: app.one("select count(*) from rule") == 1)
    app.eventually("the rule counts matching time for the project",
                   lambda: "50m" in app.text("table") or "51m" in app.text("table"))
    app.shot("projects")
    app.button("Remove")
    app.eventually("a rule can be removed", lambda: app.one("select count(*) from rule") == 0)


def applications(app):
    app.go("Applications")
    app.wait(lambda: "Code" in app.text("main"), "applications")
    code = "//div[@class='bars']/div[span[1][normalize-space(.)='Code']]"
    for name in ("Atlas", "Harbour North"):
        app.choose(f"{code}//select", name)
        time.sleep(1)
    winner = app.query("select project_id from rule where pattern='Code.exe' order by id")
    app.check("choosing another project replaces the rule", winner == [(project_id(app, "Harbour North"),)], winner)
    app.choose("//select[@aria-label='Period']", "This week")
    app.check("the week view lists applications", "Figma" in app.text("main"))
    app.shot("applications")
    app.button("Exclude", code)
    app.eventually("Exclude adds an exclusion", lambda: app.one("select count(*) from exclusion where pattern='code.exe'") == 1)
    app.query("delete from exclusion where pattern='code.exe'")
    app.query("delete from rule")


def today(app):
    seed.day(app)
    atlas = app.one("insert into project (name, colour) values ('Atlas', 1) returning id")
    app.query("insert into project (name, colour) values ('Harbour', 2)")
    seed.paused_reload(app, "Today")
    app.shot("today")
    app.check("active time adds up", "2h 16m" in app.text(".stats"), app.text(".stats"))
    app.choose("(//div[@class='review']//select)[1]", "Atlas")
    app.eventually("assigning from Today saves a correction",
                   lambda: app.one("select count(*) from mark where project_id=?", atlas) >= 1)
    app.button("Open timeline")
    app.check("Open timeline opens the timeline", app.text("h1") == "Timeline")
    app.go("Today")
    app.click("//button[@aria-label='Previous day']")
    app.eventually("yesterday is empty", lambda: "Nothing recorded for this day" in app.text())
    app.button("Back to today")
    app.check("Back to today returns", "Today," in app.text("main"))


def timeline(app):
    seed.day(app)
    atlas = app.one("insert into project (name, colour) values ('Atlas', 1) returning id")
    seed.paused_reload(app, "Timeline")
    app.shot("timeline")
    app.check("quick switches are folded into one row", app.has(row("Short switches")))
    app.click("//label[contains(.,'Show every switch')]/input")
    app.check("every switch can be shown", not app.has(row("Short switches")) and app.has(row("chrome")))
    app.click("//label[contains(.,'Show every switch')]/input")

    app.click(row("Documentation"))
    app.choose("//select[@id='assign']", "Atlas")
    app.eventually("a block can be assigned", lambda: app.query("select 1 from mark where project_id=?", atlas))
    app.eventually("an Undo button is offered", lambda: app.has("//div[@role='status']/button[.='Undo']"))
    app.button("Undo", "//div[@role='status']")
    app.eventually("Undo takes the assignment back", lambda: app.one("select count(*) from mark") == 0)

    app.click(row("Documentation"))
    app.button("Mark private")
    app.eventually("a block can be marked private", lambda: app.one("select count(*) from mark where private=1") == 1)
    app.button("Clear my correction")
    app.eventually("a correction can be cleared", lambda: app.one("select count(*) from mark") == 0)

    before = app.query("select id, start_ms, end_ms, app, title from observation order by id")
    app.click(row("Documentation"))
    app.button("Delete from this computer")
    app.check("delete asks before acting", app.query("select count(*) from observation")[0][0] == len(before))
    app.button("Confirm delete")
    app.eventually("a block can be deleted", lambda: not app.query("select 1 from observation where app='msedge.exe'"))
    app.js("document.activeElement.blur()")
    app.key("z", ctrl=True)
    app.eventually("Ctrl Z restores a deleted block",
                   lambda: app.query("select id, start_ms, end_ms, app, title from observation order by id") == before)

    app.click(row("Documentation"))
    app.js("const r=[...document.querySelectorAll('[role=option]')].find(e=>e.innerText.includes('Figma'));"
           "r.dispatchEvent(new MouseEvent('click', {bubbles:true, shiftKey:true}))")
    time.sleep(0.5)
    app.check("Shift selects a range", "2 selected" in app.text("main"))
    app.button("Delete from this computer")
    app.button("Confirm delete")
    app.eventually("several blocks delete together", lambda: app.one("select count(*) from observation") == len(before) - 2)
    app.button("Undo", "//div[@role='status']")
    app.eventually("one Undo brings them all back", lambda: app.one("select count(*) from observation") == len(before))

    app.wait(lambda: app.has(row("Figma")), "Figma row")
    app.click(row("Figma"))
    app.click("//summary[.='Assign only part of this block']")
    start = app.one("select start_ms from observation where app='Figma.exe'")
    half = time.strftime("%H:%M", time.localtime((start + 20 * MINUTE) / 1000))
    app.choose("//details//label[contains(.,'To')]/input", half)
    app.choose("//details//select", "Atlas")
    app.eventually("part of a block can be assigned",
                   lambda: app.query("select (m.project_id is not null) from observation o left join mark m on m.observation_id=o.id where o.app='Figma.exe' order by o.start_ms") == [(1,), (0,)])
    app.shot("timeline-part")
    app.button("Undo", "//div[@role='status']")
    app.eventually("Undo joins the block again", lambda: app.one("select count(*) from observation where app='Figma.exe'") == 1)

    app.choose("//form//label[contains(.,'From')]/input", "00:10")
    app.choose("//form//label[contains(.,'To')]/input", "00:40")
    app.type("//input[@aria-label='Note']", "client call")
    app.button("Add entry")
    app.eventually("time can be added by hand", lambda: app.one("select note from entry") == "client call")
    app.wait(lambda: app.has(row("Added by you")), "manual row")
    app.click(row("Added by you"))
    app.button("Remove this time entry")
    app.eventually("a time entry can be removed", lambda: app.one("select count(*) from entry") == 0)
    app.button("Undo", "//div[@role='status']")
    app.eventually("Undo restores the entry", lambda: app.one("select count(*) from entry") == 1)

    app.js("document.activeElement.blur()")
    app.key("Escape")
    app.key("j")
    app.check("J selects a block", "1 selected" in app.text("main"))
    app.key("j")
    app.key("k")
    app.key("j")
    app.key("p")
    app.eventually("P marks the selected block private", lambda: app.one("select count(*) from mark where private=1") >= 1)
    app.key("Escape")
    app.check("Escape clears the selection", "selected" not in app.text("main"))


def timer(app):
    seed.clear(app)
    app.query("insert into project (name, colour) values ('Atlas', 1)")
    seed.paused_reload(app, "Timeline")
    app.choose("//header//select", "Atlas")
    app.button("Start timer")
    app.eventually("the header timer starts", lambda: app.one("select count(*) from entry where end_ms is null") == 1)
    app.button("Stop timer")
    app.eventually("the header timer stops", lambda: app.one("select count(*) from entry where end_ms is null") == 0)

    app.js("document.activeElement.blur()")
    app.key("k", ctrl=True)
    app.type("//input[@aria-label='Search commands']", "start atlas")
    app.key("Enter")
    app.eventually("the command palette starts a timer", lambda: app.one("select count(*) from entry where end_ms is null") == 1)
    app.key("k", ctrl=True)
    app.type("//input[@aria-label='Search commands']", "zzz")
    app.check("the palette says when nothing matches", "No matching command" in app.text())
    app.key("Escape")
    app.check("Escape closes the palette", not app.has("//div[@role='dialog']"))

    # The suite works with recording paused, so the timer just started is already in that state.
    app.eventually("a paused recording with a running timer says it is still counting",
                   lambda: "your timer is still counting" in app.text("main"))
    app.check("the timer does keep running", app.one("select count(*) from entry where end_ms is null") == 1)
    app.button("Resume", "//header")
    app.eventually("the warning goes once recording resumes", lambda: "still counting" not in app.text("main"))
    app.button("Pause", "//header")
    app.eventually("and returns on pausing", lambda: "your timer is still counting" in app.text("main"))
    app.button("Stop timer")


def reports(app):
    seed.day(app)
    atlas = app.one("insert into project (name, colour, billable) values ('Atlas', 1, 1) returning id")
    app.query("insert into rule (field, pattern, project_id) values ('app', 'figma', ?)", atlas)
    seed.paused_reload(app, "Reports")
    app.shot("reports")
    cells = app.text("table")
    app.check("the timesheet shows project time", "Atlas" in cells and "40m" in cells, cells)
    app.check("billable time is totalled", "40m\nBillable" in app.text(".stats"), app.text(".stats"))
    app.button("Export CSV")
    app.eventually("the timesheet exports CSV", lambda: list((app.root / "home").rglob("tempo-export-*.csv")))
    app.click("//button[@aria-label='Previous week']")
    app.eventually("an empty week says so", lambda: "No project time in this week" in app.text())
    app.click("//button[@aria-label='Next week']")

    # Two hours across midnight last week, so each of the two days must show one.
    start = datetime.datetime.combine(datetime.date.today(), datetime.time(23))
    start -= datetime.timedelta(days=start.weekday() + 6)
    started = int(start.timestamp() * 1000)
    app.query("insert into entry (project_id, start_ms, end_ms, note) values (?,?,?,'')", atlas, started, started + 120 * MINUTE)
    seed.paused_reload(app, "Reports")
    app.click("//button[@aria-label='Previous week']")
    split = lambda: app.js("return [...document.querySelectorAll('tbody tr td')].map(c => c.innerText.trim())")
    app.eventually("the timesheet splits time at midnight", lambda: split()[1:] == ["—", "1h 00m", "1h 00m", "—", "—", "—", "—", "2h 00m"])
    app.go("Performance")
    app.click("//button[@aria-label='Previous week']")
    worked = lambda: app.js("return [...document.querySelectorAll('tbody tr')].map(r => r.cells[1].innerText.trim())")
    app.eventually("performance splits time at midnight", lambda: worked()[1:3] == ["1h 00m", "1h 00m"])
