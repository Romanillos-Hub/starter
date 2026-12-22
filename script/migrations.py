#!/usr/bin/env python3
"""Can the previous version run on today's database? Answers it per migration.

    script/migrations.py check                       every migration file is marked right
    script/migrations.py rollback-plan --env production [--to <tag>]
                                                     what a rollback would cross

A rollback does not undo migrations: the previous image runs on the database
as the newer version left it (the runners skip versions they do not know), so
nothing written since is lost. That only works across migrations the previous
version can live with: new tables, new nullable columns, new indexes. A
migration that drops, renames or tightens something it still uses breaks it.

So every migration that does one of those must say it in a comment line:

    -- rollback: blocks    the previous version cannot run on this
    -- rollback: safe      a false alarm (a table rebuilt with the same shape)

`check` fails on a migration that looks destructive and says neither (run by
`just check`). `rollback-plan` finds, in the deploy history (the git tags
`deploy/<env>/<time>` that `just ship` leaves), the version to go back to: the
last one shipped that came before the running one. Then it lists the migrations
the database has and that version does not. It prints the target tag on stdout
and the plan on stderr. Exit: 0 safe, 3 blocked, 1 error.

A blocked rollback is not offered at all: going back past such a migration
means restoring a backup and losing what was written since, a decision for a
person (hub-devops, backups).
Standard library only.
"""

from __future__ import annotations

import argparse
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
MIGRATIONS = "db/migration"
FILE = re.compile(r"^(\d+)_[^/]+\.sql$")
MARKER = re.compile(r"^\s*--\s*rollback\s*:\s*(\S+)", re.IGNORECASE | re.MULTILINE)

# What the previous version cannot live with. Each pattern is tried on one
# statement at a time, comments removed and upper-cased.
DESTRUCTIVE = [
    (re.compile(r"\bDROP\s+(TABLE|VIEW|MATERIALIZED\s+VIEW|TYPE|SCHEMA)\b"), "drops a table, view, type or schema"),
    (re.compile(r"\bALTER\s+TABLE\b.*\bDROP\s+(?!CONSTRAINT\b|NOT\s+NULL\b|DEFAULT\b)"), "drops a column"),
    (re.compile(r"\bRENAME\b"), "renames something"),
    (re.compile(r"\bALTER\s+COLUMN\s+\S+\s+(TYPE|SET\s+DATA\s+TYPE|SET\s+NOT\s+NULL|DROP\s+DEFAULT)\b"),
     "changes a column's type, or tightens it"),
    (re.compile(r"\bADD\s+(CONSTRAINT|CHECK|UNIQUE|FOREIGN\s+KEY|PRIMARY\s+KEY)\b"),
     "adds a constraint the previous version's writes may break"),
]
ADD_COLUMN = re.compile(r"\bADD\s+(COLUMN\s+)?(?!CONSTRAINT\b|CHECK\b|UNIQUE\b|FOREIGN\b|PRIMARY\b)(.*)")


@dataclass
class Verdict:
    marker: str | None  # "safe", "blocks", None
    reasons: list[str]  # what looks destructive
    error: str | None = None

    @property
    def blocks(self) -> bool:
        if self.marker is not None:
            return self.marker == "blocks"
        return bool(self.reasons)


def statements(sql: str) -> list[str]:
    sql = re.sub(r"/\*.*?\*/", " ", sql, flags=re.DOTALL)
    sql = re.sub(r"--[^\n]*", " ", sql)
    sql = re.sub(r"'(?:[^']|'')*'", "''", sql)  # string literals say nothing
    return [" ".join(s.split()).upper() for s in sql.split(";") if s.strip()]


def judge(sql: str) -> Verdict:
    markers = [m.lower() for m in MARKER.findall(sql)]
    error = None
    if any(m not in ("safe", "blocks") for m in markers):
        error = f"'-- rollback: {markers[0]}' must be 'safe' or 'blocks'"
    elif len(set(markers)) > 1:
        error = "more than one '-- rollback:' line, and they disagree"
    reasons: list[str] = []
    for statement in statements(sql):
        for pattern, reason in DESTRUCTIVE:
            if pattern.search(statement) and reason not in reasons:
                reasons.append(reason)
        if statement.startswith("ALTER TABLE"):
            added = ADD_COLUMN.search(statement)
            if added and "NOT NULL" in added.group(2) and "DEFAULT" not in added.group(2):
                reason = "adds a NOT NULL column with no default: the previous version's inserts fail"
                if reason not in reasons:
                    reasons.append(reason)
    return Verdict(markers[0] if markers and not error else None, reasons, error)


# --- check ------------------------------------------------------------------

def check(root: Path) -> int:
    problems = []
    files = sorted((root / MIGRATIONS).glob("*/*.sql"))
    for path in files:
        name = path.relative_to(root)
        if not FILE.match(path.name):
            problems.append(f"{name}: a migration is named <version>_<description>.sql")
            continue
        verdict = judge(path.read_text())
        if verdict.error:
            problems.append(f"{name}: {verdict.error}")
        elif verdict.reasons and verdict.marker is None:
            problems.append(
                f"{name}: {'; '.join(verdict.reasons)}. The previous version may not run on it, "
                "so a rollback could not cross it. Prefer expand and contract (add the new shape "
                "now, drop the old one in a later release); if it must stay, add the line "
                "'-- rollback: blocks', or '-- rollback: safe' if the previous version really "
                "runs on it (say why in the same comment)"
            )
    for p in problems:
        print(f"migrations: {p}", file=sys.stderr)
    if not problems:
        print(f"migrations: {len(files)} files, every one marked where it needs to be")
    return 1 if problems else 0


# --- rollback-plan ----------------------------------------------------------

def git(root: Path, *args: str) -> str:
    return subprocess.run(
        ["git", *args], cwd=root, check=True, capture_output=True, text=True
    ).stdout


def is_ancestor(root: Path, older: str, newer: str) -> bool:
    return subprocess.run(
        ["git", "merge-base", "--is-ancestor", older, newer], cwd=root, capture_output=True
    ).returncode == 0


def deploys(root: Path, env: str) -> list[str]:
    """Commits shipped to `env`, newest first (one per `just ship`)."""
    tags = git(root, "tag", "-l", f"deploy/{env}/*", "--sort=-refname").split()
    return [git(root, "rev-parse", f"{t}^{{commit}}").strip() for t in tags]


def migrations_at(root: Path, commit: str) -> dict[str, str]:
    """`<dir>/<file>` -> content, for every migration in `commit`."""
    out = {}
    listing = git(root, "ls-tree", "-r", "--name-only", commit, "--", f"{MIGRATIONS}/")
    for path in listing.split():
        rel = path[len(MIGRATIONS) + 1:]
        if FILE.match(Path(rel).name):
            out[rel] = git(root, "show", f"{commit}:{path}")
    return out


def short(root: Path, commit: str) -> str:
    return git(root, "rev-parse", "--short=12", commit).strip()


def rollback_plan(root: Path, env: str, to: str | None) -> int:
    def say(line: str = "") -> None:
        print(line, file=sys.stderr)

    history = deploys(root, env)
    if not history:
        say(f"rollback: no deploy history for {env} (git tags deploy/{env}/*): give the tag to go back to")
        return 1
    current = history[0]
    if to:
        try:
            target = git(root, "rev-parse", "--verify", f"{to}^{{commit}}").strip()
        except subprocess.CalledProcessError:
            say(f"rollback: {to} is not a commit in this repository")
            return 1
    else:
        # The last version shipped before the running one, by ancestry: going
        # back again after a rollback goes further back, never forward to the
        # release that was rolled back.
        older = [c for c in history[1:] if c != current and is_ancestor(root, c, current)]
        if not older:
            say(f"rollback: nothing older than {short(root, current)} was shipped to {env}")
            return 1
        target = older[0]
    if target == current:
        say(f"rollback: {short(root, target)} is what {env} runs already")
        return 1

    # Everything any version shipped to this env applied, that the target
    # does not have. (A version rolled back earlier left its migrations too.)
    known = migrations_at(root, target)
    applied: dict[str, str] = {}
    for commit in history:
        if commit != target and not is_ancestor(root, commit, target):
            for rel, sql in migrations_at(root, commit).items():
                applied.setdefault(rel, sql)
    crossing = sorted((rel, sql) for rel, sql in applied.items() if rel not in known)

    say(f"rollback {env}: {short(root, current)} -> {short(root, target)}")
    if not is_ancestor(root, target, current):
        say(f"  note: {short(root, target)} does not come before {short(root, current)} in git history")
    if not crossing:
        say("  no migration to cross: the database is the one it knew")
    blocked = []
    for rel, sql in crossing:
        verdict = judge(sql)
        if verdict.blocks:
            why = "marked '-- rollback: blocks'" if verdict.marker == "blocks" else "; ".join(verdict.reasons)
            say(f"  BLOCKS  {rel}: {why}")
            blocked.append(rel)
        else:
            note = " (marked safe)" if verdict.marker == "safe" else ""
            say(f"  safe    {rel}{note}")
    # Older builds stop at start on a database with versions they do not
    # know: the runners learnt to skip them in the same change as this script.
    if crossing and not git(root, "ls-tree", "--name-only", target, "--", "script/migrations.py").strip():
        say("")
        say(f"rollback: {short(root, target)} was built before rollbacks were possible: it "
            "refuses to start on a database a newer version migrated. Restore a backup, or fix forward.")
        return 3
    if blocked:
        say("")
        say(f"rollback: {short(root, target)} cannot run on this database. Going back past "
            "these migrations means restoring a backup taken before them, and losing what was "
            "written since: a decision for a person (hub-devops: backups). Or fix forward.")
        return 3
    print(short(root, target))
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = parser.add_subparsers(dest="command", required=True)
    sub.add_parser("check")
    plan = sub.add_parser("rollback-plan")
    plan.add_argument("--env", default="production")
    plan.add_argument("--to", default=None)
    parser.add_argument("--root", type=Path, default=ROOT, help=argparse.SUPPRESS)
    args = parser.parse_args()
    if args.command == "check":
        return check(args.root)
    return rollback_plan(args.root, args.env, args.to)


if __name__ == "__main__":
    sys.exit(main())
