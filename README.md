# kutup-home

> **Status:** the dashboard was folded into
> [kutup-home-accounts](https://github.com/kutupbt/kutup-home-accounts) (`src/dashboard.rs`), where
> it is shown after Kutup sign-in and filtered by the viewer's groups. This repository is kept as
> the standalone version, without sign-in.

A small self-hosted start page for a home lab: your services as cards, each with a live up/down
dot, latency, 24 h uptime and an hourly history bar. Results are stored in SQLite.

- **Static frontend** (`web/`): React 18 + strict TypeScript + Vite, with Kutup's UI kit
  (IBM Plex, design tokens, Radix components, AppShell). Light/Dark/System, works on phones.
- **API backend** (`src/`): Rust, axum + tokio + sqlx (SQLite) + reqwest. Checks every service on
  an interval (HTTP: `< 500` = up, redirects count as up; or TCP connect) and keeps the history.
  Can also serve the built frontend (`static_dir`).
- **Read-only:** no login, no secrets, no actions. Put it behind your reverse proxy / VPN.
- "Optional" machines (often off on purpose) show grey instead of red.
- Keyboard: `/` search, `Enter` opens the first match, `Esc` clears.

## Layout

```
src/         Rust API (main, config, checker, db, web)
migrations/  SQLite schema (embedded)
web/         static frontend (pnpm)
deploy/      systemd unit
```

## Development

```sh
cp config.example.toml config.toml        # listen 127.0.0.1:18080, db ./kutup-home.db, no static_dir
cargo run -- config.toml
cd web && pnpm install && pnpm dev        # http://localhost:5173, /api proxied to :18080
```

Checks: `cargo test`, `cargo clippy --all-targets`, `pnpm -C web typecheck`.

## Build

```sh
pnpm -C web install --frozen-lockfile && pnpm -C web build          # web/dist
cargo build --release --target x86_64-unknown-linux-musl            # static binary
```

## Deploy (Debian / systemd)

```sh
install -m 755 kutup-home /usr/local/bin/kutup-home
install -d /usr/local/share/kutup-home && cp -r web/dist /usr/local/share/kutup-home/web
install -d /etc/kutup-home && install -m 644 config.toml /etc/kutup-home/config.toml
install -m 644 deploy/kutup-home.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable --now kutup-home
```

## API

| Path | |
|---|---|
| `/api/services` | configured groups and service cards |
| `/api/status` | live state, latency, 24 h uptime and hourly history per checked service |
| `/healthz` | `ok` |

## Config

See [`config.example.toml`](config.example.toml).

## License

**AGPL-3.0-only** — Copyright (c) 2026 Alperen Albayrak. See [LICENSE](LICENSE).

The Kutup name and logo are not granted by the AGPL; see [TRADEMARK.md](https://github.com/kutupbt/kutup/blob/main/TRADEMARK.md) in the main repository.
