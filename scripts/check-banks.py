#!/usr/bin/env python3
"""Run the autonomous Rust test suites, keeping fresh logs outside the archives."""

import json
import os
from pathlib import Path
import subprocess
import sys

ROOT = Path(__file__).resolve().parent.parent
OUTPUT = ROOT / "target/layout-validation/banks"


def main():
    OUTPUT.mkdir(parents=True, exist_ok=True)
    results = []
    manifests = sorted((ROOT / "tests").glob("*/*/Cargo.toml"))
    for manifest in manifests:
        name = manifest.parent.name
        log = OUTPUT / f"{name}.log"
        command = ["cargo", "test", "--offline", "--locked", "--manifest-path",
                   str(manifest.relative_to(ROOT)), "-j2", "--quiet"]
        if name == "ordres-banc":
            # Its documented replay uses wrapping unsigned arithmetic in release.
            command.append("--release")
        environment = dict(os.environ, CARGO_TARGET_DIR=str(ROOT / "target" / name))
        print(f"Vérification : {name}", flush=True)
        with log.open("w") as stream:
            result = subprocess.run(command, cwd=ROOT, env=environment,
                                    stdout=stream, stderr=subprocess.STDOUT, check=False)
        results.append({"manifest": str(manifest.relative_to(ROOT)), "command": command,
                        "exit_code": result.returncode, "log": str(log.relative_to(ROOT))})
        print(f"  {'OK' if result.returncode == 0 else 'ÉCHEC'} — {log.relative_to(ROOT)}", flush=True)
        (OUTPUT / "results.json").write_text(json.dumps(results, indent=2) + "\n")
    return int(any(result["exit_code"] for result in results))


if __name__ == "__main__":
    sys.exit(main())
