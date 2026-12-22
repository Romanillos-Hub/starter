-- Production rollback drill (2026-12-22): a table only the newer version
-- has. Removed from the template after the drill, with its bookkeeping row.
CREATE TABLE rollback_drill (id INTEGER PRIMARY KEY, note TEXT);
