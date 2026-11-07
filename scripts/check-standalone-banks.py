#!/usr/bin/env python3
"""Replay std-only test harnesses with their documented optimized profile."""

import json
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "target/layout-validation/standalone"


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    results = []
    sources = sorted((ROOT / "tests/benchmarks").glob("*/main.rs"))
    sources += sorted((ROOT / "tests/benchmarks/memoire-structure-v6").glob("*-banc/main.rs"))
    for source in sources:
        name = source.parent.name
        binary = OUTPUT / name
        command = ["rustc", "--edition=2024", "-O", "--test", str(source), "-o", str(binary)]
        log = OUTPUT / f"{name}.log"
        with log.open("w") as stream:
            compiled = subprocess.run(command, cwd=ROOT, stdout=stream,
                                      stderr=subprocess.STDOUT, check=False)
            code = compiled.returncode
            if code == 0:
                code = subprocess.run([str(binary)], cwd=source.parent, stdout=stream,
                                      stderr=subprocess.STDOUT, check=False).returncode
        results.append({"source": str(source.relative_to(ROOT)), "exit_code": code,
                        "log": str(log.relative_to(ROOT))})
        print(f"{name} : {'OK' if code == 0 else 'ÉCHEC'}", flush=True)
    (OUTPUT / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    return int(any(result["exit_code"] for result in results))


if __name__ == "__main__":
    sys.exit(main())
