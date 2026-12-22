#!/usr/bin/env python3
"""Offline tests of script/migrations.py, on throwaway git repositories.

Run: python3 -I script/test_migrations.py
"""

import contextlib
import importlib.util
import io
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
spec = importlib.util.spec_from_file_location("migrations", HERE / "migrations.py")
m = importlib.util.module_from_spec(spec)
sys.modules["migrations"] = m
spec.loader.exec_module(m)


class Judge(unittest.TestCase):
    def blocks(self, sql: str) -> bool:
        return m.judge(sql).blocks

    def test_additive_changes_are_safe(self):
        for sql in [
            "CREATE TABLE a (id BLOB PRIMARY KEY, name TEXT NOT NULL);",
            "ALTER TABLE a ADD COLUMN note TEXT;",
            "ALTER TABLE a ADD COLUMN n INTEGER NOT NULL DEFAULT 0;",
            "CREATE INDEX a_name ON a (name);",
            "DROP INDEX a_name; CREATE INDEX a_name ON a (name, id);",
            "ALTER TABLE a ALTER COLUMN n DROP NOT NULL;",
            "ALTER TABLE a DROP CONSTRAINT a_check;",
            "UPDATE a SET name = 'drop table rename';",
            "-- we no longer DROP TABLE here\nCREATE TABLE b (id INTEGER);",
        ]:
            with self.subTest(sql=sql):
                self.assertFalse(self.blocks(sql))

    def test_what_the_previous_version_cannot_live_with_blocks(self):
        for sql in [
            "DROP TABLE a;",
            "ALTER TABLE a DROP COLUMN note;",
            "ALTER TABLE a DROP note;",
            "ALTER TABLE a RENAME TO b;",
            "ALTER TABLE a RENAME COLUMN note TO body;",
            "ALTER TABLE a ALTER COLUMN n TYPE BIGINT;",
            "ALTER TABLE a ALTER COLUMN n SET NOT NULL;",
            "ALTER TABLE a ADD CONSTRAINT positive CHECK (n > 0);",
            "ALTER TABLE a ADD COLUMN owner BLOB NOT NULL;",
        ]:
            with self.subTest(sql=sql):
                self.assertTrue(self.blocks(sql))

    def test_a_marker_decides(self):
        self.assertTrue(self.blocks("-- rollback: blocks\nALTER TABLE a ADD COLUMN b TEXT;"))
        rebuilt = "-- rollback: safe (same columns, a new check)\nALTER TABLE a2 RENAME TO a;"
        self.assertFalse(self.blocks(rebuilt))

    def test_a_wrong_marker_is_an_error(self):
        self.assertIsNotNone(m.judge("-- rollback: maybe\nDROP TABLE a;").error)
        self.assertIsNotNone(m.judge("-- rollback: safe\n-- rollback: blocks\n").error)


class Repo:
    """A project with git history and deploy tags, as `just ship` leaves it."""

    def __init__(self, root: Path):
        self.root = root
        self.git("init", "-q", "-b", "main")
        self.git("config", "user.email", "test@example.invalid")
        self.git("config", "user.name", "test")
        self.shipped = 0
        self.write("script/migrations.py", "# the runners skip newer versions\n")

    def git(self, *args: str) -> str:
        return subprocess.run(["git", *args], cwd=self.root, check=True, capture_output=True, text=True).stdout

    def write(self, rel: str, text: str) -> None:
        path = self.root / rel
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text)

    def commit(self, migrations: dict[str, str] = {}, message: str = "change") -> str:
        for name, sql in migrations.items():
            self.write(f"db/migration/sqlite/{name}", sql)
        self.git("add", "-A")
        self.git("commit", "-q", "--allow-empty", "-m", message)
        return self.git("rev-parse", "--short=12", "HEAD").strip()

    def ship(self, tag: str, env: str = "production") -> None:
        self.shipped += 1
        self.git("tag", f"deploy/{env}/20261222-{self.shipped:06d}", tag)

    def plan(self, to: str | None = None) -> tuple[int, str, str]:
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            code = m.rollback_plan(self.root, "production", to)
        return code, out.getvalue().strip(), err.getvalue()


class RollbackPlan(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.repo = Repo(Path(self.tmp.name))
        self.v1 = self.repo.commit({"0001_a.sql": "CREATE TABLE a (id INTEGER);"})
        self.repo.ship(self.v1)

    def tearDown(self):
        self.tmp.cleanup()

    def test_goes_back_over_an_additive_migration(self):
        v2 = self.repo.commit({"0002_b.sql": "CREATE TABLE b (id INTEGER);"})
        self.repo.ship(v2)
        code, target, err = self.repo.plan()
        self.assertEqual((code, target), (0, self.v1), err)
        self.assertIn("safe    sqlite/0002_b.sql", err)

    def test_refuses_over_a_migration_that_blocks(self):
        v2 = self.repo.commit({"0002_drop.sql": "-- rollback: blocks\nDROP TABLE a;"})
        self.repo.ship(v2)
        code, target, err = self.repo.plan()
        self.assertEqual((code, target), (3, ""))
        self.assertIn("BLOCKS  sqlite/0002_drop.sql", err)
        self.assertIn("restoring a backup", err)

    def test_a_second_rollback_goes_further_back_not_forward(self):
        v2 = self.repo.commit({"0002_b.sql": "CREATE TABLE b (id INTEGER);"})
        self.repo.ship(v2)
        v3 = self.repo.commit({"0003_c.sql": "CREATE TABLE c (id INTEGER);"})
        self.repo.ship(v3)
        self.repo.ship(v2)  # the first rollback
        code, target, err = self.repo.plan()
        self.assertEqual((code, target), (0, self.v1), err)
        # The database still has what v3 applied: the plan crosses it too.
        self.assertIn("sqlite/0003_c.sql", err)

    def test_counts_what_a_rolled_back_release_left_behind(self):
        v2 = self.repo.commit()
        self.repo.ship(v2)
        v3 = self.repo.commit({"0002_drop.sql": "-- rollback: blocks\nDROP TABLE a;"})
        self.repo.ship(v3)
        # Shipped by hand past the check, then rolled back to v2:
        self.repo.ship(v2)
        code, _, err = self.repo.plan()
        self.assertEqual(code, 3, err)

    def test_a_version_from_before_rollbacks_is_refused(self):
        self.repo.git("rm", "-q", "script/migrations.py")
        old = self.repo.commit(message="before")
        self.repo.ship(old)
        self.repo.write("script/migrations.py", "#\n")
        new = self.repo.commit({"0002_b.sql": "CREATE TABLE b (id INTEGER);"})
        self.repo.ship(new)
        code, _, err = self.repo.plan()
        self.assertEqual(code, 3)
        self.assertIn("built before rollbacks were possible", err)

    def test_nothing_to_go_back_to(self):
        code, _, err = self.repo.plan()
        self.assertEqual(code, 1)
        self.assertIn("nothing older", err)

    def test_an_explicit_tag(self):
        v2 = self.repo.commit({"0002_b.sql": "CREATE TABLE b (id INTEGER);"})
        self.repo.ship(v2)
        v3 = self.repo.commit({"0003_c.sql": "CREATE TABLE c (id INTEGER);"})
        self.repo.ship(v3)
        code, target, err = self.repo.plan(to=self.v1)
        self.assertEqual((code, target), (0, self.v1), err)
        self.assertIn("sqlite/0002_b.sql", err)
        self.assertIn("sqlite/0003_c.sql", err)


class Check(unittest.TestCase):
    def run_check(self, files: dict[str, str]) -> tuple[int, str]:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            for name, sql in files.items():
                path = root / "db/migration/sqlite" / name
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(sql)
            err = io.StringIO()
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(err):
                return m.check(root), err.getvalue()

    def test_an_unmarked_destructive_migration_fails(self):
        code, err = self.run_check({"0002_drop.sql": "DROP TABLE a;"})
        self.assertEqual(code, 1)
        self.assertIn("expand and contract", err)

    def test_marked_or_additive_migrations_pass(self):
        code, err = self.run_check({
            "0001_a.sql": "CREATE TABLE a (id INTEGER);",
            "0002_drop.sql": "-- rollback: blocks\nDROP TABLE a;",
        })
        self.assertEqual(code, 0, err)

    def test_a_badly_named_file_fails(self):
        code, _ = self.run_check({"add_a.sql": "CREATE TABLE a (id INTEGER);"})
        self.assertEqual(code, 1)


if __name__ == "__main__":
    unittest.main(verbosity=1)
