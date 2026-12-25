# Retention, export and deletion

Periods are defaults. The audit log, organisation settings and account deletion are not built.

| Data | Default retention | Configurable by |
|---|---|---|
| Observations | 90 days | User (7 days to indefinitely) |
| Entries on device | Until deleted | User |
| Team server data | 90 days (`TEMPO_KEEP_DAYS`) | Server operator |
| Server backups | Until the operator deletes them | Server operator |

Screenshots and activity counts follow the same device period as observations.

## Team server
Data is deleted after `TEMPO_KEEP_DAYS` (default 90). A computer that has been offline sends everything since its last send, and device retention does not remove what has not been sent, unless the server refuses the code or the member leaves; Settings says when data is being held. Server backups made with `tempo-server backup` keep deleted data until the operator deletes them. What a member deletes from the last 14 days is deleted on the server at the next send; older data stays until the period ends or a manager removes the member, which deletes everything held about them. A manager can delete a picture; this does not change the member's time. Screenshot deletion on the device has no undo, including when it happens as part of an undoable timeline deletion.

## Export
JSON (complete, documented schema) and CSV (timeline and entries). Available offline, without an account, in every edition.

## Deletion
- **Device:** by block, range, application, project or everything. Removes the rows, uses SQLite `secure_delete`, then checkpoints the WAL. Corrections and deletions made in the timeline can be undone for 30 seconds: a copy of what was there is held in memory only, never written to disk, and dropped on expiry, on quit and on any permanent deletion. Deleting days or everything from the Privacy page has no undo. Forensic recovery from SSDs or filesystem snapshots cannot be ruled out, and the UI must not claim otherwise.
- **Backups:** deleted data persists until the backup expires; say so in the UI.
