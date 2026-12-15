-- The list is read a page at a time, by position: (updated_at, id) < (?, ?).
-- With the id in the index a page is one range read, however many rows share
-- a timestamp (an import); without it, every page sorts all of them.
DROP INDEX notes_owner_updated;
DROP INDEX notes_updated;
CREATE INDEX notes_owner_updated ON notes (owner_id, updated_at DESC, id DESC);
CREATE INDEX notes_updated ON notes (updated_at DESC, id DESC);
