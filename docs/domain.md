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
| edit | editar | Change a note's title, its text or both | notes |
| delete | borrar | Remove a note for good | notes |
| Actor | persona que actúa | Whoever makes the request: their user id and role | notes |
| admin | administradora | Role that may see and change every note | identity, notes |
| member | persona usuaria | Role of everyone else; also what an unknown role counts as | identity, notes |
| User | persona usuaria | An account that can sign in | identity |
| File | archivo | Bytes one person uploaded, with a name, a type decided from the bytes, and a size | files |
| upload | subir | Create a file | files |
| replace | sustituir | Put new bytes (and their name) in place of a file's, keeping its id | files |
| link | enlace | A signed address that lets the browser view or download one file for five minutes | files |

## Contexts

- **identity** (copied from the hub-backend skill): accounts, roles, sign-in
  and sign-out (`/oauth/token`, `/oauth/revoke`), `GET /api/me`, and the
  first admin from `BOOTSTRAP_ADMIN_*`. A user's id is `user_...`. Other contexts never import it: they
  read the user id (`sub`) and role names from the access token.
- **notes**: the example. Knows the roles `admin` and `member`; any other
  role name grants nothing.
- **files**: the second example, for uploads. Same roles and access rule as
  notes. Holds the facts in the database and the bytes in file storage
  (`app::storage`, implemented in `adapter::storage`: S3-compatible, or `./data/files`).

## Aggregates

### Note (notes)

- Id: `note_...` (every id is a prefix and a shortuuid; stored as a UUID).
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

### StoredFile (files)

- Id: `file_...`; each stored version of its bytes is a `blob_...`.
- Commands: `UploadFile` (client-chosen id), `ReplaceFile`, `DeleteFile`,
  and `RemoveBlob` (from the policy below).
- Rules (`features/files.feature`):
  - at most `UPLOAD_MAX_BYTES` (10 MiB by default), never empty;
  - the type is decided from the bytes (PNG, JPEG, GIF, WebP, PDF, plain
    text, otherwise `application/octet-stream`); only those five can be
    viewed in the browser, everything else is only downloaded;
  - the name keeps its last path segment, 1 to 255 characters, no control
    characters; it never becomes part of a storage key
    (`files/<file id>/<blob id>`);
  - the bytes are stored first and the row committed after; if the commit
    fails, the bytes are deleted. A replace writes a new blob.
- Events: `FileUploaded`, `FileReplaced` (with the old blob), `FileDeleted`
  (wire names `files.FileUploaded`...).
- Access: as notes; to anyone else, `file-not-found` (404).
- Links: `GET /api/files/{id}/links` signs, for the caller, a download link
  and (for viewable types) a view link, valid five minutes; using one checks
  access again, as the person it was signed for.

## Policies

- `FileReplaced`, `FileDeleted` → delete the bytes no row points at any more
  (`files.remove_unused_content`, idempotent).

- `NoteWritten`, `NoteEdited`, `NoteDeleted` → log one `info` line per event
  (`notes.log_note_activity`). It exists so the outbox path runs from the
  first day; replace it with a real policy or delete it.

## Read models

- `visible_to(actor, page)` (query `list_notes`): the actor's notes, or every
  note for an admin, most recently updated first (ties: newest id first),
  a page at a time (`common::paginate`). Filtered in SQL. A note edited while
  someone is paging moves to the top: it is never repeated, but if it had not
  been reached it is only seen when the list is read again.
- `by_id(id, actor)` (query `get_note`): one note, `NotFound` unless
  `may_access`.
- Files: `list_files` and `get_file` the same way over `FileReadModel`;
  `get_file_content` adds the bytes from storage.
