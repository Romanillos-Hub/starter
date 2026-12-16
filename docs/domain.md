# Domain

The starter's model. `notes`, `files`, `organizations` and `activities` are
stand-ins: when the project's first real stories arrive, model them here
(hub-backend skill, `references/modelling.md`) and rename, keep or delete each.
`notes` is the smallest complete example; `organizations` and `activities` are
the one for a product whose customers are groups of people.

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
| Organization | organización | A group of people that keeps its own things apart from everyone else's | organizations |
| Membership | miembro | One person's place in one organization, with a role there | organizations |
| manager | gestora | Member who may change the organization, its members and its activities. A role in one organization, not `admin` | organizations, activities |
| Member | miembro que actúa | Whoever makes the request, inside one organization: what `Actor` is for the installation | organizations, activities |
| Activity | actividad | Something an organization plans, at a time, with a number of places | activities |
| plan / publish / cancel | preparar / publicar / cancelar | Make a draft / let people sign up / call it off, with a reason, for good | activities |
| leader | responsable | The member to ask about an activity, or nobody | activities |
| SignUp | inscripción | One member's place in one activity | activities |
| participant | participante | The membership that signed up | activities |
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
- **organizations**: who belongs to what, and as what. It asks identity one
  thing through a port: who has this email.
- **activities**: what an organization plans and who signs up. It knows
  organizations by `Member` and by id, and hears from them through an event.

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

### Organization (organizations)

- Ids: `org_...`, and `mbr_...` for a membership.
- Commands: `RegisterOrganization`, `RenameOrganization`, `AddMember`,
  `PromoteMember`, `DemoteMember`, `RemoveMember` (also how one leaves).
- Rules (`features/organizations.feature`):
  - the name is required, at most 100 characters;
  - whoever registers it is its first manager;
  - a person is in an organization once (`already-a-member`);
  - there is always a manager (`last-manager`), also when two leave at once;
  - only people with an account can be added (`person-unknown`).
- Events: `OrganizationRegistered`, `OrganizationRenamed`, `MemberAdded`,
  `MemberRoleChanged`, `MemberRemoved` (wire names `organizations.*`).
- Access: `OrganizationRepository::member` turns an `Actor` and an
  organization into a `Member`, and everything that belongs to an
  organization is read and written with one. A stranger gets
  `organization-not-found` (404). A member who does not manage gets
  `managers-only` (403). An `admin` of the installation manages every
  organization from outside, without a membership.

### Activity (activities)

- Ids: `act_...`, and `sgn_...` for a sign-up.
- Commands: `PlanActivity`, `EditActivity`, `PublishActivity`,
  `CancelActivity`, `SignUp`, `CancelSignUp`, and `ReleaseMember` (from the
  policy below).
- States: draft → published → cancelled; a draft can be cancelled too.
  Cancelled is the end.
- Rules (`features/activities.feature`):
  - title of at most 120 characters; it ends after it starts, if it has an
    end; 1 to 10 000 places, never fewer than those taken;
  - the leader is a member of the same organization;
  - a draft is only seen by managers; to a member it is `activity-not-found`;
  - people sign up to a published activity that has not started and has a free
    place, once each (`already-signed-up`);
  - a `SignUp` is made and cancelled through its `Activity`, in the same
    transaction, so the last place is never taken twice;
  - cancelling needs a reason, of at most 500 characters.
- Events: `ActivityPlanned`, `ActivityEdited`, `ActivityPublished`,
  `ActivityCancelled`, `SignedUp`, `SignUpCancelled` (wire names
  `activities.*`).
- Access: through `Member`, as above. Only members sign up: an `admin` from
  outside gets `members-only` (403).

### Known gaps

- A manager who adds an email learns whether it has an account, and members
  see each other's emails. Invitations by email would close the first.
- Nobody creates accounts from the app yet, so the browser tests only have the
  administrator; two people are tested through the API (`port/tests/it`).
- An activity's page reads the first 200 sign-ups to find one's own. A manager
  with more than that may be offered to sign up again, and is refused.

## Policies

- `MemberRemoved` → cancel their sign-ups for what is still to come and take
  them off the activities they lead (`ReleaseMember`, idempotent).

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
- Organizations: `list_organizations` (the actor's; every one for an admin),
  `list_memberships`, `get_organization`, `get_membership`. Newest first.
- Activities: `list_activities` of one organization, by start or by title, in
  either direction, all or in one state. Titles are ordered without accents or
  capitals. `list_sign_ups`: mine everywhere, or those for one activity (every
  one for a manager, one's own otherwise).
- With a list comes, if asked for (`include`), who leads, who signed up or what
  for: one more query for the whole page, never one per row.
- Files: `list_files` and `get_file` the same way over `FileReadModel`;
  `get_file_content` adds the bytes from storage.
