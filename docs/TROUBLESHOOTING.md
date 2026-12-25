# Troubleshooting

## Desktop

| What you see | Likely cause and what to do |
|---|---|
| Windows says it protected your PC | The installer is unsigned. **More info**, then **Run anyway**, only if you got the file from someone you trust |
| "Cannot save" at the top | The database cannot be written: check free disk space and the folder shown on the Privacy page |
| Nothing appears in the timeline | Recording is paused, or setup was not finished. The tray icon's tooltip says which |
| "Unknown window" all day on Ubuntu | On GNOME Wayland, install the "Focused Window D-Bus" extension, then log out and in |
| Away time counted as work on Ubuntu | The desktop does not report idle time. Tempo says so at the top of the window; idle and lock detection need GNOME |
| No screenshots on Ubuntu | Wayland does not allow them. Log in to an X11 session and install `x11-apps` |
| No tray icon on GNOME | GNOME hides tray icons without the "AppIndicator" extension. Open Tempo from the application menu |
| Check what Tempo can read | Run `Tempo --self-test report.txt` (`Tempo.exe` on Windows) and read the report |

## Team

| Message | What to do |
|---|---|
| Use an https address | Plain HTTP is accepted only for this computer or a private IP address |
| The team server does not accept this code | The code was mistyped, or the member was removed. A manager adds a new member |
| This code is in use on another computer | A manager opens the member's page and chooses **Allow a different computer** |
| The team server cannot be reached | Check the address in a browser. Tracked time is kept and sent once it is reachable |
| The team server answered with error 413 | A picture is larger than 8 MB, or the proxy has a lower limit |

## Server

| Problem | What to do |
|---|---|
| Will not start: set TEMPO_ADMIN_PASSWORD | Set a password of 12 characters or more in `/etc/tempo-server.env` |
| Will not start: written by a newer version | Run the newer version, or restore a backup made before the upgrade |
| Dashboard buttons say the form did not come from the dashboard | The proxy changes the `Host` header. Pass it through unchanged |
| Logs | `journalctl -u tempo-server` |
