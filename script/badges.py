#!/usr/bin/env python3
"""Write the README badges as local SVG files in docs/badges/ (standard library only).

    badges.py --coverage <llvm-cov.json> <vitest coverage-summary.json>
        coverage-rust.svg and coverage-web.svg (rounded whole %), plus
        rust.svg (the version in rust-toolchain.toml) and licence.svg (from LICENSE)
    badges.py --fresh
        what `new-project.sh` runs: coverage shows "n/a" until the first
        `just coverage`; without a LICENSE the licence badge and its README
        line are removed (a project chooses its own licence)

Run from the project root. `just coverage` calls it; so does `just ship`.
"""

from __future__ import annotations

import json
import re
import sys
from pathlib import Path
from xml.sax.saxutils import escape

BADGES = Path("docs/badges")
GREY, RED, ORANGE, GREEN, BLUE = "#6b7280", "#b91c1c", "#b45309", "#15803d", "#1d4ed8"


def colour(pct: int) -> str:
    return GREEN if pct >= 80 else ORANGE if pct >= 60 else RED


def width(text: str) -> int:
    return 7 * len(text) + 12  # Verdana 11px is about 7px a glyph


def svg(label: str, value: str, fill: str) -> str:
    lw, vw = width(label), width(value)
    w = lw + vw
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="20" role="img" aria-label="{escape(label)}: {escape(value)}">'
        f"<title>{escape(label)}: {escape(value)}</title>"
        f'<clipPath id="r"><rect width="{w}" height="20" rx="3"/></clipPath>'
        f'<g clip-path="url(#r)"><rect width="{lw}" height="20" fill="#374151"/><rect x="{lw}" width="{vw}" height="20" fill="{fill}"/></g>'
        f'<g fill="#fff" text-anchor="middle" font-family="Verdana,DejaVu Sans,sans-serif" font-size="11">'
        f'<text x="{lw / 2}" y="14">{escape(label)}</text><text x="{lw + vw / 2}" y="14">{escape(value)}</text></g></svg>\n'
    )


def write(name: str, label: str, value: str, fill: str) -> None:
    BADGES.mkdir(parents=True, exist_ok=True)
    (BADGES / name).write_text(svg(label, value, fill))


def rust_percent(path: Path) -> int:
    return round(json.loads(path.read_text())["data"][0]["totals"]["lines"]["percent"])


def web_percent(path: Path) -> int:
    return round(json.loads(path.read_text())["total"]["lines"]["pct"])


def licence_name() -> str | None:
    f = Path("LICENSE")
    if not f.exists():
        return None
    head = f.read_text()[:400]
    for needle, name in (("MIT License", "MIT"), ("Apache License", "Apache-2.0"), ("GNU AFFERO", "AGPL-3.0"),
                         ("GNU GENERAL PUBLIC", "GPL-3.0"), ("Mozilla Public", "MPL-2.0")):
        if needle.lower() in head.lower():
            return name
    return "see LICENSE"


def rust_version() -> str:
    m = re.search(r'channel\s*=\s*"([^"]+)"', Path("rust-toolchain.toml").read_text())
    return m.group(1) if m else "stable"


def licence_and_rust() -> None:
    write("rust.svg", "rust", rust_version(), BLUE)
    name = licence_name()
    if name:
        write("licence.svg", "licence", name, BLUE)
    else:
        (BADGES / "licence.svg").unlink(missing_ok=True)
        readme = Path("README.md")
        if readme.exists():
            kept = [l for l in readme.read_text().splitlines(keepends=True) if "docs/badges/licence.svg" not in l]
            readme.write_text("".join(kept))


def main(argv: list[str]) -> int:
    if argv[:1] == ["--coverage"] and len(argv) == 3:
        rust, web = rust_percent(Path(argv[1])), web_percent(Path(argv[2]))
        write("coverage-rust.svg", "rust coverage", f"{rust}%", colour(rust))
        write("coverage-web.svg", "web coverage", f"{web}%", colour(web))
        licence_and_rust()
        print(f"badges: rust {rust}%, web {web}%")
        return 0
    if argv == ["--fresh"]:
        write("coverage-rust.svg", "rust coverage", "n/a", GREY)
        write("coverage-web.svg", "web coverage", "n/a", GREY)
        licence_and_rust()
        return 0
    print(__doc__, file=sys.stderr)
    return 2


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
