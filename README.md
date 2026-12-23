# Starter

[![Licence](docs/badges/licence.svg)](LICENSE)
[![Rust](docs/badges/rust.svg)](rust-toolchain.toml)
![Rust coverage](docs/badges/coverage-rust.svg)
![Web coverage](docs/badges/coverage-web.svg)

The template every RomanillosHub project starts from. State: **beta**. Its
tests pass and it runs on bunny.net.

A Rust server (identity with login and sign-out, an example "notes" entity,
an example "files" feature for uploads with signed download links, and
organizations whose members sign up for activities, for a product with
tenants and roles,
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
| `api/openapi/` | the HTTP contract, one file per resource; `component/` holds what they share (security, parameters, ids, errors) | hub-backend |
| `crates/` | one crate per layer: `common`, `domain`, `app`, `adapter`, `port`, and `service` (the binary) | hub-backend |
| `crates/domain/src/` | one module per entity: `note.rs` (the entity) + `note/factory.rs`, `note/update.rs`, a file per value object, events, errors, repository | hub-backend |
| `crates/app/src/` | `command/` and `query/` (one file per operation, named as the API names it: `get_note.rs`, `list_notes.rs`...), `io/` (what they return), outbound ports (`storage.rs`, `password_hasher.rs`...); tests in `tests/it/`, one per operation, over the memory adapters | hub-backend |
| `crates/adapter/src/` | outputs grouped by entity or capability, one file per implementation: `note/note_sqlite_repository.rs`, `identity/`, `mailer/`, `storage/`, `token_signer_ed25519.rs`... | hub-backend |
| `crates/port/src/` | inputs: `http/<entity>/<operation>.rs` (`http/note/write_note.rs`...), `event/`, `site/` | hub-backend |
| `crates/service/src/` | the composition root: config, `db.rs` (the `DATABASE_URL` rule), adapters, app, units | hub-backend |
| `db/migration/` | SQLite and Postgres migrations | hub-backend |
| `features/`, `docs/domain.md` | acceptance criteria, domain model | hub-backend |
| `web/` | the app | hub-frontend |
| `site/` | the public site's content and templates (`--kind site`) | hub-backend |
| `brand/` | copy of the hub brand | hub-brand |
| `docker/Dockerfile`, `deploy/` | image, `just ship`, targets, `bunny.toml` (desired bunny.net state), backups | hub-devops |
| `compose.yaml`, `dev/`, `docker/dev_*.Dockerfile`, `compose.prod.yaml` | local environments | hub-starter |
| `script/` | feature, toolchain and coverage checks, test services, `bunny-apply.py` | hub-devops |
| `.githooks/`, `deny.toml`, `rustfmt.toml` | pre-push gate, dependency policy, formatting | hub-devops |
| `docs/badges/` | the README badges (rewritten by `just coverage`) | hub-devops |

Every setting is an environment variable, listed in `.env.example`.

No file or folder inside a crate is named `helper`, `util(s)`, `shared`,
`misc`, `tool`, `common`, `wire` or `types` (the `common` crate itself is
the one exception): each is named after what it holds, one file per
concept, `<entity>_<tech>_<role>.rs` when that is what it takes, and the
type inside is the file name in CamelCase.

## Contributing

See `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md` and `SECURITY.md`. There is no
hosted CI: `just check && just test` is it, and `just ship` runs both.
`just rollback` goes back to the version shipped before, keeping every row
written since; it refuses across a migration that version cannot run on
(marked `-- rollback: blocks`, which `just check` asks for).
`just infra-plan` and `just infra-apply` bring the bunny.net account in line
with `deploy/bunny.toml`, and fill in what the project's files lack and bunny
knows (database token, storage keys, address) or a machine can make (metrics
token, signing key); settings that differ on what is already there are
changed only with `just infra-apply production --fix-drift`.

## License

MIT, see `LICENSE`. A project made from this template chooses its own
license; `new-project.sh` does not copy this one. The RomanillosHub name and
the marks in `brand/` identify the hub: a project with its own brand replaces
them.
