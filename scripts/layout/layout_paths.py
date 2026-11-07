"""Resolve paths stored in historical campaigns without rewriting their records."""

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
MOVES = json.loads((ROOT / "scripts/layout/moves.json").read_text())
PREFIXES = sorted(MOVES, key=len, reverse=True)


def resolve(path: Path) -> Path:
    """Keep existing paths, then translate a recorded repository-relative path."""
    path = Path(path)
    try:
        relative = path.relative_to(ROOT).as_posix()
    except ValueError:
        return path
    if path.exists():
        return path
    for old in PREFIXES:
        if relative == old or relative.startswith(old + "/"):
            return ROOT / (MOVES[old] + relative[len(old):])
    if relative.startswith("docs/") and not relative.startswith(("docs/old/", "docs/v3/")):
        historical = ROOT / "docs/old" / relative.removeprefix("docs/")
        if historical.exists():
            return historical
    return path
