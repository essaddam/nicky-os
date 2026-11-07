#!/usr/bin/env python3
"""Check package paths, embedded fixtures and preserved historical evidence."""

import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib

ROOT = Path(__file__).resolve().parent.parent
errors = []


def require(condition, message):
    if not condition:
        errors.append(message)


def read_json(relative):
    return json.loads((ROOT / relative).read_text())


def main():
    moves = read_json("scripts/layout/moves.json")
    for old, new in moves.items():
        require((ROOT / new).exists(), f"Destination absente : {old} → {new}")

    historical = read_json("tests/support/historical-files.json")
    frozen = {item["path"] for item in historical}
    for item in historical:
        path = ROOT / item["path"]
        require(path.is_file(), f"Preuve absente : {item['path']}")
        if path.is_file():
            require(hashlib.sha256(path.read_bytes()).hexdigest() == item["sha256"],
                    f"Preuve historique modifiée : {item['path']}")

    workspace = tomllib.loads((ROOT / "Cargo.toml").read_text())
    packages = [ROOT / member for member in workspace["workspace"]["members"]]
    banks = sorted((ROOT / "tests").glob("*/*/Cargo.toml"))
    manifests = [ROOT / "Cargo.toml", *(p / "Cargo.toml" for p in packages), *banks]
    for manifest in manifests:
        require(manifest.is_file(), f"Manifeste absent : {manifest.relative_to(ROOT)}")
        if not manifest.is_file():
            continue
        data = tomllib.loads(manifest.read_text())

        def check_paths(node):
            if isinstance(node, dict):
                if isinstance(node.get("path"), str):
                    path = manifest.parent / node["path"]
                    require(path.exists(), f"Chemin Cargo absent : {manifest.relative_to(ROOT)} → {node['path']}")
                for value in node.values():
                    check_paths(value)
            elif isinstance(node, list):
                for value in node:
                    check_paths(value)

        check_paths(data)

    includes = re.compile(r'(?:include_(?:str|bytes)!|include!)\(\s*"([^"\n]+)"|#\[path\s*=\s*"([^"\n]+)"')
    for package in packages + [p.parent for p in banks]:
        for folder in [package / "src", package / "tests"]:
            for path in folder.rglob("*.rs"):
                if path.relative_to(ROOT).as_posix() in frozen:
                    continue
                for match in includes.finditer(path.read_text()):
                    relative = match[1] or match[2]
                    require((path.parent / relative).is_file(),
                            f"Inclusion absente : {path.relative_to(ROOT)} → {relative}")

    registry = read_json("plugins/sources.json")["plugins"]
    plugins = sorted((ROOT / "plugins").glob("*/integration.toml"))
    require({p.parent.name for p in plugins} == {p["id"] for p in registry},
            "Le registre des sources ne couvre pas exactement le catalogue.")
    for manifest in plugins:
        require((manifest.parent / "SOURCES.md").is_file(), f"Sources absentes : {manifest.parent.name}")
        data = tomllib.loads(manifest.read_text())
        for fixture in data.get("fixture", []):
            require((manifest.parent / fixture["file"]).is_file(),
                    f"Fixture absente : {manifest.parent.name}/{fixture['file']}")

    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Structure : {len(packages)} packages, {len(banks)} bancs Cargo, "
          f"{len(plugins)} plugins et {len(historical)} preuves historiques vérifiés.")
    return 0


if __name__ == "__main__":
    sys.exit(main())
