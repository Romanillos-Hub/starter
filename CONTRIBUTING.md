# Contributing

Thank you for helping. This is a small project; the rules are short.

## Run it

```sh
just dev            # the app with hot reload; needs only Docker
just hooks          # once: push runs `just check`
just check && just test
```

`just check && just test` is the definition of done. There is no hosted CI:
`just` is the CI, and `just ship` runs both before anything goes out.
`just test` needs Docker (Postgres, libSQL and an S3 server run in throwaway
containers). `just test-quick` runs only memory and SQLite.

## Start from a story

Work starts from an issue written as a user story, with its acceptance criteria
as Gherkin scenarios (use the "Story" issue template). The scenarios are
copied into `features/*.feature`, and every scenario has a test that points at
it with a `// scenario: <file> / <name>` comment; `just features` checks that.
For a bug, add a test that fails first.

## Layers

Each layer is a crate under `crates/`, so the dependency rule is enforced by
the compiler:

```
domain  <-  app  <-  adapter, port  <-  service
```

`common` holds what several layers share. `domain` has no I/O; `app` has the
commands and queries; `adapter` talks to databases and storage; `port` is the
HTTP surface and event handlers; `service` wires it all and is the only binary.
The HTTP contract lives in `api/openapi/` and comes first: change the spec,
then the code. Migrations are in `db/migration/`.

## Pull requests

- Small and focused, one story or one fix.
- `just check && just test` passes.
- User-visible text goes through the translations in `web/src/i18n/`.
- Be kind: see the [Code of Conduct](CODE_OF_CONDUCT.md).
