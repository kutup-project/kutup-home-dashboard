<div align="center">

<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/screenshots/dashboard-dark.png" />
  <img src="docs/screenshots/dashboard.png" alt="Kutup Home dashboard: service cards with uptime history" width="900" />
</picture>

# kutup-home

**A start page for a home lab: every service as a card with a live status dot, latency and 24-hour uptime history.**

![Rust](https://img.shields.io/badge/Rust-1.94-000000?logo=rust) ![React](https://img.shields.io/badge/React-18-61DAFB?logo=react) ![TypeScript](https://img.shields.io/badge/TypeScript-7-3178C6?logo=typescript) ![SQLite](https://img.shields.io/badge/SQLite-embedded-003B57?logo=sqlite) ![License](https://img.shields.io/badge/License-AGPL--3.0--only-green)

</div>

---

A small self-hosted start page for a home lab: your services as cards, each with a live up/down
dot, latency, 24 h uptime and an hourly history bar. Results are stored in SQLite.

It is part of **Kutup Home**, a set of self-hosted apps by the author of
[Kutup](https://github.com/kutup-project/kutup). Each app can be used alone, and so can this one: it
needs nothing from the others. The repository is called `kutup-home-dashboard`; the program, its
package and its paths are called `kutup-home`.

> **Status:** the dashboard was folded into
> [kutup-home-account](https://github.com/kutup-project/kutup-home-account) (`src/dashboard.rs`), where
> it is shown after Kutup sign-in and filtered by the viewer's groups. This repository is kept as
> the standalone version, without sign-in. It is kept working, but gets no new features.
> Version 0.1.0.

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
deploy/      systemd unit, image of the releases, compose example
scripts/     release build (build-dist.sh), generator for THIRD-PARTY-LICENSES
install.sh   installer for Linux with systemd
```

## Requirements

- Rust 1.94 or newer (`rust-version` in `Cargo.toml`; edition 2024; install it with rustup where
  the distribution's package is older) and a C compiler (SQLite is compiled in). For the static
  musl build also the target (`rustup target add x86_64-unknown-linux-musl`) and a musl C
  compiler (`musl-tools` on Debian).
- For the frontend: Node.js 20.19+ or 22.12+ (what Vite 8 asks for; built here with Node 22)
  and pnpm 9 or newer (`corepack enable` provides it).
- To run: Linux (other Unix systems are untested). Nothing else; the frontend is static files.

## Development

```sh
cp config.example.toml config.toml
# The example holds the values for the systemd deployment. For development change in config.toml:
#   listen = "127.0.0.1:18080"     (the port the Vite dev server proxies /api to)
#   db = "./kutup-home.db"
#   and remove the static_dir line (the dev server serves the frontend)
cargo run -- config.toml
cd web && pnpm install && pnpm dev        # http://localhost:5173, /api proxied to 127.0.0.1:18080
```

Checks: `cargo test`, `cargo clippy --all-targets`, `pnpm -C web typecheck`.

## Build

`scripts/build-dist.sh . dist` builds both parts in Docker (static, musl) and collects
everything an installation needs in `dist/`; the release workflow and `install.sh` use it.
Without it:

```sh
pnpm -C web install --frozen-lockfile && pnpm -C web build    # frontend: web/dist/
cargo build --release                                         # target/release/kutup-home
# or a static binary: target/x86_64-unknown-linux-musl/release/kutup-home
cargo build --release --target x86_64-unknown-linux-musl
```

## Deploy (Debian / systemd)

On Linux with systemd (x86-64 or ARM64), as root. The latest release, a static binary and the
frontend, checked against its SHA-256:

```sh
curl -fsSL https://raw.githubusercontent.com/kutup-project/kutup-home-dashboard/main/install.sh | sudo sh
```

Or from a clone, which builds the checked-out commit in Docker (nothing else is needed):

```sh
git clone https://github.com/kutup-project/kutup-home-dashboard
cd kutup-home-dashboard
sudo ./install.sh                 # sudo ./install.sh --release   installs the latest release instead
```

A first install puts the files in place and enables the service without starting it. Then:

```sh
"${EDITOR:-vi}" /etc/kutup-home/config.toml     # your groups and services
systemctl start kutup-home
curl -s localhost:8080/healthz            # ok
```

Running the installer again upgrades: it stops the service, backs up the database to
`/var/backups/kutup-home/`, replaces the program and the frontend, and starts the service
again. It never overwrites `config.toml` or the unit file; the shipped versions are kept in
`/usr/local/share/kutup-home/` for comparison. A specific release:
`... | sudo sh -s -- --release v0.1.0`.

By hand, after the build above, as root in the repository:

```sh
install -m 755 target/x86_64-unknown-linux-musl/release/kutup-home /usr/local/bin/kutup-home
install -d /usr/local/share/kutup-home && cp -r web/dist /usr/local/share/kutup-home/web
install -d /etc/kutup-home && install -m 644 config.example.toml /etc/kutup-home/config.toml
# edit /etc/kutup-home/config.toml: your groups and services
install -m 644 deploy/kutup-home.service /etc/systemd/system/
systemctl daemon-reload && systemctl enable --now kutup-home
curl -s localhost:8080/healthz            # ok
```

(Use `target/release/kutup-home` if you built without `--target`.) The unit runs the program as
a throwaway user (`DynamicUser`) with its database in `/var/lib/kutup-home`. There is no sign-in:
anyone who can reach the port sees the service names and addresses.

**Backup and upgrade:** the cards come from the config file, so that is the file to back up. The
database (`db`) holds only the check history of the last `retention_days` days; to keep it, copy
`kutup-home.db` while the service is stopped (or use `sqlite3 kutup-home.db ".backup copy.db"`
while it runs). Without it the dashboard starts with an empty history. To upgrade, run
`install.sh` again; by hand, build again, replace the binary and the `web` directory and
restart. Schema changes are applied at start.

### Docker

Images for linux/amd64 and linux/arm64 are published with each release:
`ghcr.io/kutup-project/kutup-home-dashboard:<version>` (and `:latest`). They are distroless and
run unprivileged; the configuration is mounted at `/etc/kutup-home/config.toml` and the
database lives in the volume `/var/lib/kutup-home`. The listen address and paths in
`config.example.toml` already fit the image. With
[`deploy/compose/compose.yaml`](deploy/compose/compose.yaml):

```sh
mkdir kutup-home && cd kutup-home
curl -fsSLO https://raw.githubusercontent.com/kutup-project/kutup-home-dashboard/main/deploy/compose/compose.yaml
curl -fsSL -o config.toml https://raw.githubusercontent.com/kutup-project/kutup-home-dashboard/main/config.example.toml
"${EDITOR:-vi}" config.toml        # your groups and services
docker compose up -d
```

`docker build -t kutup-home .` builds the same image from source.

## API

| Path | |
|---|---|
| `GET /api/services` | configured title, groups and service cards |
| `GET /api/status` | live state, latency, 24 h uptime and hourly history per checked service |
| `GET /healthz` | health check: answers `200` with the text `ok` while the program runs |

Everything else is served from `static_dir` (unknown paths get `index.html`), or answers 404
when `static_dir` is not set.

## Config

`kutup-home [CONFIG]`: the config file is the first argument, else `$KUTUP_HOME_CONFIG`, else
`/etc/kutup-home/config.toml`. `kutup-home --version` prints the version. Unknown keys are refused at start. A complete example:
[`config.example.toml`](config.example.toml).

| Key | Default | |
|---|---|---|
| `listen` | `"127.0.0.1:8080"` | address and port |
| `db` | `"/var/lib/kutup-home/kutup-home.db"` | SQLite file, created at start |
| `title` | `"Home"` | page title |
| `static_dir` | not set | directory of the built frontend (`web/dist`); not set = only `/api` and `/healthz` |
| `check_interval_secs` | `60` | time between check rounds, at least 10 |
| `check_timeout_secs` | `5` | per check; more than 0 and less than `check_interval_secs` |
| `retention_days` | `14` | check results older than this are deleted |
| `[[group]]` | none | a section of cards: `name` (required) and its `[[group.service]]` tables |

Keys of a `[[group.service]]`:

| Key | Default | |
|---|---|---|
| `name` | required | card title; must be unique, because the history is stored under a key made from it (renaming a service starts a new history) |
| `url` | not set | link opened by the card |
| `desc` | not set | second line of the card |
| `check` | `"http"` when `url` is set, else `"none"` | see below |
| `optional` | `false` | a machine that is often off on purpose: grey ("off") instead of red when down |
| `insecure` | `false` | accept an invalid or self-signed TLS certificate for the check |

Check types (`check`):

| Value | Meaning |
|---|---|
| `"http"` | `GET` the service's `url`; up when an answer arrives with a status below 500. Redirects are not followed, so a redirect to a login page counts as up. |
| a full `http://` or `https://` URL | the same, against that URL instead of `url` |
| `"tcp:host:port"` | up when a TCP connection can be opened |
| `"none"` | not checked: the card is only a link |

Environment: `KUTUP_HOME_CONFIG` (config path), `RUST_LOG` (log filter, default
`kutup_home=info,tower_http=warn`).

## Languages

The web interface ships English and Turkish and follows the browser until someone picks a
language in the language menu (the choice is kept per browser, in local storage and in the
`kutup-lang` cookie, the same key as the other Kutup Home apps). Adding a language:

1. `web/src/locales/<code>.ts`: a copy of `en.ts` translated, typed `Messages`; the compiler
   lists every text that is missing.
2. One line in `web/src/languages.ts` (code, name in the language itself, Intl locale).

The server writes no pages and no texts of its own except what a check found. `/api/status`
sends that with a stable `code` next to the English `detail`
(`{"detail": "HTTP 503", "code": "http_status", "params": {"status": 503}}`); the interface
shows `checks.<code>` from the locale files and falls back to the English text (results stored
before codes existed have none). `cargo test` fails when the server can report a code that
`en.ts` has no text for.

## Security

Please report vulnerabilities privately, see [SECURITY.md](SECURITY.md).

## Third-party licences

[`THIRD-PARTY-LICENSES`](THIRD-PARTY-LICENSES) lists the Rust crates compiled into the binary
and the frontend's production dependencies, with their licence texts; this includes the IBM Plex
fonts (SIL Open Font License 1.1) that the build copies to `web/dist/assets`. The file itself is
`web/public/THIRD-PARTY-LICENSES.txt` (the one in the repository root is a link to it), so every
frontend build contains it and the dashboard serves it as `/THIRD-PARTY-LICENSES.txt`. It is
generated; regenerate it whenever `Cargo.lock` or `web/pnpm-lock.yaml` changes:

```sh
cargo install --locked --features cli cargo-about    # once
pnpm -C web install --frozen-lockfile
node scripts/third-party-licenses.mjs
```

## License

**AGPL-3.0-only** — Copyright (c) 2026 Alperen Albayrak. See [LICENSE](LICENSE).

The Kutup names and the three-diamond mark are not granted by the AGPL; see [TRADEMARK.md](TRADEMARK.md).
