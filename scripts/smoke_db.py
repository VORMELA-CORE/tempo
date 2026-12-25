"""Test helper for the Windows smoke test. Runs only against the CI machine's own database."""

import json
import sqlite3
import sys

command, path = sys.argv[1], sys.argv[2]
db = sqlite3.connect(path)

if command == "expect-empty":
    sys.exit(0 if db.execute("SELECT COUNT(*) FROM observation").fetchone()[0] == 0 else 1)

if command == "onboard":
    settings = {
        "record_titles": True,
        "idle_minutes": 120,
        "retention_days": 90,
        "paused": False,
        "onboarded": True,
        "theme": "system",
    }
    db.execute("INSERT OR REPLACE INTO setting (key, value) VALUES ('settings', ?)", [json.dumps(settings)])
    db.commit()
    sys.exit(0)

rows = db.execute("SELECT kind, app, (end_ms - start_ms) / 1000 FROM observation ORDER BY id").fetchall()
for kind, app, seconds in rows:
    print(f"{kind:8} {seconds:4}s {app or ''}")
sys.exit(0 if rows and sum(seconds for *_, seconds in rows) >= 5 else 1)
