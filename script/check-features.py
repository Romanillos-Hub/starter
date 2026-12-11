#!/usr/bin/env python3
"""Check features/*.feature against the tests that cover them.

Rules (hub-backend references/features.md):
  - every file is kebab-case and holds exactly one Feature;
  - a Feature name never contains an issue or ticket ID (#12, GH-12, ABC-12);
  - scenario names are unique within a file;
  - every scenario is covered by at least one test that carries the comment
        // scenario: <file-stem> / <scenario name>
    (or with # for shell/Python), and every such comment names a real scenario.

Usage: check-features.py [project-root]   (default: current directory)
Exits 1 and lists the problems if any rule fails; prints nothing and exits 0
when there is no features/ folder.
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

# Gherkin keywords that open a Feature or a Scenario, per language. Add a
# language here when a project needs it (official list: gherkin-languages.json).
KEYWORDS = {
    "en": {
        "feature": ["Feature", "Business Need", "Ability"],
        "scenario": ["Scenario Outline", "Scenario Template", "Scenario", "Example"],
    },
    "es": {
        "feature": ["Característica", "Necesidad del negocio", "Requisito"],
        "scenario": ["Esquema del escenario", "Escenario", "Ejemplo"],
    },
}

ISSUE_ID = re.compile(r"#\d+|\bGH-\d+\b|\b[A-Z][A-Z0-9]+-\d+\b")
KEBAB = re.compile(r"^[a-z0-9]+(-[a-z0-9]+)*$")
LANGUAGE = re.compile(r"^\s*#\s*language:\s*([A-Za-z-]+)\s*$")
REFERENCE = re.compile(r"(?://|#)\s*scenario:\s*([a-z0-9-]+)\s*/\s*(.+?)\s*$")

TEST_DIRS = ["crates", "tests", "web/e2e", "web/src"]
TEST_SUFFIXES = {".rs", ".ts", ".tsx", ".js", ".mjs", ".py", ".sh"}
SKIP_DIRS = {"target", "node_modules", "dist", ".git"}


def parse_feature(path: Path) -> tuple[list[str], list[str], list[str]]:
    """Return (feature names, scenario names, problems) for one file."""
    lines = path.read_text(encoding="utf-8").splitlines()
    lang = "en"
    for line in lines:
        if not line.strip():
            continue
        m = LANGUAGE.match(line)
        if m:
            lang = m.group(1)
        break
    problems: list[str] = []
    if lang not in KEYWORDS:
        return [], [], [f"{path}: language '{lang}' is not in check-features.py KEYWORDS"]
    kw = KEYWORDS[lang]

    def opened_by(text: str, words: list[str]) -> str | None:
        for word in words:  # longest forms are listed first
            if text.startswith(word + ":"):
                return text[len(word) + 1 :].strip()
        return None

    features, scenarios = [], []
    for line in lines:
        text = line.strip()
        if text.startswith("#"):
            continue
        name = opened_by(text, kw["feature"])
        if name is not None:
            features.append(name)
            continue
        name = opened_by(text, kw["scenario"])
        if name is not None:
            scenarios.append(name)
    return features, scenarios, problems


def find_references(root: Path) -> list[tuple[Path, int, str, str]]:
    refs = []
    for d in TEST_DIRS:
        base = root / d
        if not base.is_dir():
            continue
        for path in base.rglob("*"):
            if any(part in SKIP_DIRS for part in path.relative_to(root).parts):
                continue
            if not path.is_file() or path.suffix not in TEST_SUFFIXES:
                continue
            try:
                text = path.read_text(encoding="utf-8")
            except UnicodeDecodeError:
                continue
            for n, line in enumerate(text.splitlines(), 1):
                m = REFERENCE.search(line)
                if m:
                    refs.append((path, n, m.group(1), m.group(2)))
    return refs


def main() -> int:
    root = Path(sys.argv[1] if len(sys.argv) > 1 else ".").resolve()
    features_dir = root / "features"
    if not features_dir.is_dir():
        return 0

    problems: list[str] = []
    scenarios_by_stem: dict[str, list[str]] = {}
    for path in sorted(features_dir.rglob("*.feature")):
        rel = path.relative_to(root)
        stem = path.stem
        if not KEBAB.match(stem):
            problems.append(f"{rel}: file name must be kebab-case")
        if stem in scenarios_by_stem:
            problems.append(f"{rel}: another feature file is also called '{stem}'")
        features, scenarios, parse_problems = parse_feature(path)
        problems += parse_problems
        if parse_problems:
            continue
        if len(features) != 1:
            problems.append(f"{rel}: needs exactly one Feature, found {len(features)}")
        for name in features:
            if ISSUE_ID.search(name):
                problems.append(f"{rel}: Feature name contains an issue ID: '{name}'")
        seen = set()
        for name in scenarios:
            if name in seen:
                problems.append(f"{rel}: scenario name repeated: '{name}'")
            seen.add(name)
        if not scenarios:
            problems.append(f"{rel}: has no scenarios")
        scenarios_by_stem[stem] = scenarios

    covered: set[tuple[str, str]] = set()
    for path, n, stem, name in find_references(root):
        rel = path.relative_to(root)
        if stem not in scenarios_by_stem:
            problems.append(f"{rel}:{n}: no features/{stem}.feature")
        elif name not in scenarios_by_stem[stem]:
            problems.append(f"{rel}:{n}: features/{stem}.feature has no scenario '{name}'")
        else:
            covered.add((stem, name))

    for stem, scenarios in scenarios_by_stem.items():
        for name in scenarios:
            if (stem, name) not in covered:
                problems.append(f"features/{stem}.feature: no test covers '{name}'")

    for p in problems:
        print(f"check-features: {p}")
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
