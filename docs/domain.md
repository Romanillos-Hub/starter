# Domain

The starter's model. `notes` is a stand-in context: when the project's first
real stories arrive, model them here (hub-backend skill,
`references/modelling.md`) and rename or delete `notes`.

## Language

| code name | users' word (es) | meaning | context |
|---|---|---|---|
| Note | nota | A title and a text that one person writes for themselves | notes |
| owner | quien la escribió | The person who wrote the note; the only one, besides admins, who can see it | notes |
| write | escribir | Create a note | notes |
| edit | editar | Replace a note's title and text | notes |
| delete | borrar | Remove a note for good | notes |
| Actor | persona que actúa | Whoever makes the request: their user id and role | notes |
| admin | administradora | Role that may see and change every note | identity, notes |
| member | persona usuaria | Role of everyone else; also what an unknown role counts as | identity, notes |
| User | persona usuaria | An account that can sign in | identity |

## Contexts

- **identity** (copied from the hub-backend skill): accounts, roles, sign-in
  and sign-out (`/oauth/token`, `/oauth/revoke`), `GET /api/me`, and the
  first admin from `BOOTSTRAP_ADMIN_*`. Other contexts never import it: they
  read the user id (`sub`) and role names from the access token.
- **notes**: the example. Knows the roles `admin` and `member`; any other
  role name grants nothing.

## Aggregates

### Note (notes)

- Commands: `WriteNote` (client-chosen id), `EditNote`, `DeleteNote`.
- Rules (`features/notes.feature`):
  - the title is required and has at most 120 characters, after trimming;
  - the text has at most 10 000 characters (may be empty);
  - an id is used once: writing it again is refused (`note-already-exists`);
  - editing without changing anything records nothing and keeps
    `updated_at`.
- Events: `NoteWritten`, `NoteEdited`, `NoteDeleted` (wire names
  `notes.NoteWritten`...), stored in the outbox in the same transaction as
  the change.
- Access (`can_access` / `may_access`): the owner or an `admin`. To anyone
  else the note does not exist: every operation answers `note-not-found`
  (404), never "forbidden", so ids cannot be probed. Known gap: writing a
  note with an id that another person already used answers
  `note-already-exists`, which reveals that the id exists. Ids are UUIDs
  chosen by clients, so guessing one is not practical.
- Deleting is final (no soft delete). The `NoteDeleted` event keeps the
  owner and who deleted it.

## Policies

- `NoteWritten`, `NoteEdited`, `NoteDeleted` → log one `info` line per event
  (`notes.log_note_activity`). It exists so the outbox path runs from the
  first day; replace it with a real policy or delete it.

## Read models

- `visible_to(actor)`: the actor's notes, or every note for an admin, most
  recently updated first (ties: newest id first). Filtered in SQL.
- `by_id(id, actor)`: one note, `NotFound` unless `may_access`.
