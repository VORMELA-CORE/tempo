# Deployment

Nothing is released or deployed. An unsigned Windows installer can be built (`implemented`). The team server is `implemented` and tested locally; it has not been deployed.

- **Desktop:** `.deb` first. Signed releases before auto-update. AppImage and Flatpak only after checking sandbox limits.
- **Server:** one program with a SQLite database and a folder of pictures. See below.
## Team server

The steps are for a Linux server with systemd. You need a domain name that points at it.

### 1. Build

There are no published binaries. On the server, or on a machine with the same or an older Linux release, install [Rust](https://rustup.rs) and a C compiler (`build-essential` on Ubuntu), then in a copy of this repository:

```sh
cargo build --release --locked -p tempo-server
```

### 2. Install

```sh
sudo useradd --system --home-dir /var/lib/tempo --shell /usr/sbin/nologin tempo
sudo install -m 755 target/release/tempo-server /usr/local/bin/
sudo install -m 600 /dev/null /etc/tempo-server.env
sudoedit /etc/tempo-server.env        # TEMPO_ADMIN_PASSWORD=a-long-password-of-your-own
sudo install -m 644 deploy/tempo-server.service /etc/systemd/system/
sudo systemctl daemon-reload
sudo systemctl enable --now tempo-server
curl -sI http://127.0.0.1:8787/ | head -1   # expect 401: it is running and asks for the password
```

### 3. Put HTTPS in front

The server speaks plain HTTP and listens only on the machine itself. Install [Caddy](https://caddyserver.com/docs/install), put your domain in `deploy/Caddyfile`, copy it to `/etc/caddy/Caddyfile` and run `sudo systemctl reload caddy`. Any other proxy works if it passes the original `Host` header. Plain HTTP is acceptable only on a private network, with `TEMPO_LISTEN=0.0.0.0:8787`; the desktop app refuses it for public addresses.

### 4. Set up the team

Open your address, sign in with any user name and the password, set the team name and screenshot settings, then add each member. Give each person their own code; it is shown once. In Tempo they open Settings, Team. A code works on one computer. To move someone to a new computer, open their page and choose "Allow a different computer".

### Settings

| Variable | Default | Meaning |
|---|---|---|
| `TEMPO_ADMIN_PASSWORD` | none, required, 12 characters or more | Dashboard password; the user name is ignored |
| `TEMPO_LISTEN` | `127.0.0.1:8787` | Address to listen on |
| `TEMPO_DATA` | `tempo-server-data` (`/var/lib/tempo` in the service file) | Database and pictures |
| `TEMPO_KEEP_DAYS` | `90` | 0 keeps data until removed |
| `TZ` | system | Used for "last sent" times and for members who have not yet sent from version 0.5.0 |

Days and clock times on the dashboard are each member's own.

There is no limit on sign-in attempts beyond a short delay, and one shared manager password with no record of who looked at what. Use a long random password and, if you can, restrict the dashboard to your own network or VPN in the proxy.

### Back up

This works while the server runs. It copies the database and the screenshots into an empty folder:

```sh
sudo install -d -m 700 -o tempo -g tempo /var/backups/tempo
sudo -u tempo TEMPO_DATA=/var/lib/tempo tempo-server backup /var/backups/tempo/$(date +%F)
```

The backup holds screenshots and names. Encrypt it before it leaves the machine, and delete old backups on the schedule you told your staff: data removed on the server stays in them.

### Restore

```sh
sudo systemctl stop tempo-server
sudo mv /var/lib/tempo /var/lib/tempo.broken
sudo install -d -m 700 -o tempo -g tempo /var/lib/tempo
sudo cp -a /var/backups/tempo/2026-01-31/. /var/lib/tempo/    # the backup you choose
sudo chown -R tempo:tempo /var/lib/tempo
sudo systemctl start tempo-server
```

Member codes keep working. Computers send the last fortnight again on their next send. Screenshots and deletions from before then stay as they were in the backup. Delete `/var/lib/tempo.broken` once you have checked the result.

### Upgrade

**From 0.4.1**, which has no `backup` command: stop the server and copy the whole data folder, for example `sudo systemctl stop tempo-server && sudo cp -a /var/lib/tempo /var/backups/tempo-0.4.1` (use your own data folder if you ran it by hand).

Back up, build the new version, `sudo install` it over the old one and `sudo systemctl restart tempo-server`. The database is upgraded on start. An older server refuses data written by a newer one, so to go back, restore the backup. Upgrade the server before the desktop apps: version 0.5.0 of the app works with a 0.4.1 server, but days and the one-computer rule need a 0.5.0 server.

### Remove

`sudo systemctl disable --now tempo-server`, then delete the binary, the service file, `/etc/tempo-server.env`, `/var/lib/tempo` and your backups. Deleting `/var/lib/tempo` destroys the team's data.
