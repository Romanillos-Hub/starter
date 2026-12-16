-- The list is read a page at a time, by position: (updated_at, id) < (?, ?).
-- With the id in the index a page is one range read, however many rows share
-- a timestamp (an import); without it, every page sorts all of them.
DROP INDEX files_owner_updated;
DROP INDEX files_updated;
CREATE INDEX files_owner_updated ON files (owner_id, updated_at DESC, id DESC);
CREATE INDEX files_updated ON files (updated_at DESC, id DESC);
