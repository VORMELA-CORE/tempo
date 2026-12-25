# Development setup

```bash
pnpm install
cargo test -p tempo-core -p tempo-platform      # fast, no GUI libraries
pnpm --dir apps/desktop tauri dev               # run the app
scripts/build-windows-from-linux.sh             # Windows installer
```
Linux builds of the app also need `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev` and `libxdo-dev`. A build tree takes several GB.

Screens with sample data in a browser: `VITE_MOCK=1 pnpm --dir apps/desktop dev`.

README pictures: with that running, `node scripts/brand/screenshots.mjs` writes `docs/assets/`; see its header for the team dashboard. Logo and icons: `python3 scripts/brand/make_logo.py`.

The main machine on 2026-12-14:

| Tool | Found |
|---|---|
| OS | Ubuntu 24.04.5, GNOME 46, Wayland, kernel 7.0.0-44 |
| Rust / Cargo | 1.97.0 |
| Node / pnpm | 24.21.0 / 10.13.0 |
| Python / uv | 3.14.8 / 0.11.33 |
| Docker | 29.9.2 |
| Tauri Linux libraries | `libwebkit2gtk-4.1-dev`, `libayatana-appindicator3-dev` present; full prerequisite list not checked |
| `sqlite3`, `psql` | Not installed (PostgreSQL will run in Docker) |
| Free disk | **7.4 GB (97% used)** |

`libxdo-dev` is not installed system-wide on this machine, and neither is a Windows cross-compiler; this session unpacked both into temporary storage.
