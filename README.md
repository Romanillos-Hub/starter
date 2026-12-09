# Starter

The template every RomanillosHub project starts from. State: **beta**. It
works and its tests pass, but it has not been shipped to bunny.net yet.

A Rust server (identity with login and sign-out, an example "notes" entity,
an example "files" feature for uploads with signed download links,
health and metrics) with a React app embedded in it: a public front page,
login, and a private area with a sidebar, breadcrumb and user menu. One
container, SQLite with continuous backup, shipped with one command.

Don't build on this folder directly. Start a project with the `hub-starter`
skill, which copies it: `.claude/skills/hub-starter/scripts/new-project.sh <Name>`.

## Run it

```sh
just dev          # http://localhost:5173  (admin@starter.local / starter-dev-password)
just prod-local   # the production image:  http://localhost:8081
just check && just test
```

The template keeps three databases behind `db:` markers and runs libSQL
(a libsql-server container standing in for Bunny Database); a project made
with `new-project.sh --db sqlite|libsql|postgres` keeps only the one it chose.

`just dev` needs only Docker. The server restarts on every Rust change, and
the app updates in place on every frontend change. Emails land in Mailpit at
<http://localhost:8025>.

## Where things are

| Path | What | Conventions |
|---|---|---|
| `api/openapi/` | the HTTP contract | hub-backend |
| `crates/` | `kit`, `identity`, `notes` and `files` (examples), `server` | hub-backend |
| `migrations/` | SQLite and Postgres | hub-backend |
| `features/`, `docs/domain.md` | acceptance criteria, domain model | hub-backend |
| `web/` | the app | hub-frontend |
| `brand/` | copy of the hub brand | hub-brand |
| `Dockerfile`, `deploy/` | image, `just ship`, bunny target, backups | hub-devops |
| `compose.yaml`, `dev/`, `compose.prod.yaml` | local environments | hub-starter |

Every setting is an environment variable, listed in `.env.example`.

## License

MIT, see `LICENSE`. A project made from this template chooses its own
license; `new-project.sh` does not copy this one. The RomanillosHub name and
the marks in `brand/` identify the hub: a project with its own brand replaces
them.
