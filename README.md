# Starter

[![Licence](docs/badges/licence.svg)](LICENSE)
[![Rust](docs/badges/rust.svg)](rust-toolchain.toml)
![Rust coverage](docs/badges/coverage-rust.svg)
![Web coverage](docs/badges/coverage-web.svg)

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
just coverage     # cargo-llvm-cov + vitest, rewrites the badges above
just hooks        # once: every push runs just check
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
| `api/openapi/` | the HTTP contract, one file per resource and `shared/` | hub-backend |
| `crates/` | one crate per layer: `common`, `domain`, `app`, `adapter`, `port`, and `service` (the binary) | hub-backend |
| `crates/adapter/src/` | outputs grouped by entity or capability, one file per implementation: `note/note_sqlite_repository.rs`, `identity/`, `mailer/`, `storage/`, `token_signer.rs`... | hub-backend |
| `db/migration/` | SQLite and Postgres migrations | hub-backend |
| `features/`, `docs/domain.md` | acceptance criteria, domain model | hub-backend |
| `web/` | the app | hub-frontend |
| `site/` | the public site's content and templates (`--kind site`) | hub-backend |
| `brand/` | copy of the hub brand | hub-brand |
| `docker/Dockerfile`, `deploy/` | image, `just ship`, targets, `bunny.toml` (desired bunny.net state), backups | hub-devops |
| `compose.yaml`, `dev/`, `docker/dev_*.Dockerfile`, `compose.prod.yaml` | local environments | hub-starter |
| `scripts/` | feature, toolchain and coverage checks, test services, `bunny-apply.py` | hub-devops |
| `.githooks/`, `deny.toml`, `rustfmt.toml` | pre-push gate, dependency policy, formatting | hub-devops |
| `docs/badges/` | the README badges (rewritten by `just coverage`) | hub-devops |

Every setting is an environment variable, listed in `.env.example`.

## Contributing

See `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md` and `SECURITY.md`. There is no
hosted CI: `just check && just test` is it, and `just ship` runs both.
`just infra-plan` and `just infra-apply` bring the bunny.net account in line
with `deploy/bunny.toml`.

## License

MIT, see `LICENSE`. A project made from this template chooses its own
license; `new-project.sh` does not copy this one. The RomanillosHub name and
the marks in `brand/` identify the hub: a project with its own brand replaces
them.
