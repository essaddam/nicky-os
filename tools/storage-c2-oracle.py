#!/usr/bin/env python3
"""Explicit future trace validation; no campaign selection or historical replay default."""
import argparse
import json
from pathlib import Path
import sqlite3

from storage_c2_oracle.errors import OracleError
from storage_c2_oracle.fingerprints import auxiliary, snapshot
from storage_c2_oracle.reference import Reference
from storage_c2_oracle.verify import verify


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--trace", type=Path, required=True)
    parser.add_argument("--fixture", type=Path, required=True)
    parser.add_argument("--backend", choices=["sqlite", "turso"], required=True)
    parser.add_argument("--expected-config", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    args = parser.parse_args()
    args.output.mkdir(parents=True, exist_ok=False)
    databases = [args.fixture / name for name in (["moli.db"] if args.backend == "turso" else ["history.db", "energy.db"])]
    persistent = [args.trace, args.expected_config] + databases + [Path(str(path) + "-wal") for path in databases]
    auxiliaries = [Path(str(path) + "-shm") for path in databases]
    before = snapshot(persistent)
    aux_before = auxiliary(auxiliaries, args.output, "before")
    reference = None
    result = {"state": "INCOMPLETE", "checked": 0, "scope": "synthetic history/energy bodies; no performance admission"}
    try:
        config = json.loads(args.expected_config.read_text())
        reference = Reference(args.fixture, args.backend)
        with args.trace.open() as trace:
            for line in trace:
                record = json.loads(line)
                if record.get("backend") != args.backend:
                    raise OracleError("trace backend does not match the selected fixture")
                verify(record, reference, config)
                result["checked"] += 1
        if result["checked"] == 0:
            raise OracleError("empty trace")
        result["state"] = "FUNCTIONAL_VALUES_AND_WINDOWS_VERIFIED"
    except (OracleError, ValueError, KeyError, TypeError, OSError, sqlite3.Error) as error:
        result["error"] = f"{type(error).__name__}: {error}"
    finally:
        if reference is not None:
            reference.close()
        after = snapshot(persistent)
        result.update(persistent_before=before, persistent_after=after,
                      auxiliary_before=aux_before, auxiliary_after=auxiliary(auxiliaries, args.output, "after"))
        result["persistent_unchanged"] = before == after
        if before != after:
            result["state"] = "INCOMPLETE"
            result["persistent_error"] = "database/WAL/trace/config bytes changed"
        (args.output / "result.json").write_text(json.dumps(result, indent=2) + "\n")
    print(json.dumps({key: result[key] for key in ["state", "checked", "persistent_unchanged"]}))
    return 0 if result["state"] == "FUNCTIONAL_VALUES_AND_WINDOWS_VERIFIED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
