#!/usr/bin/env python3
"""Explicit, bounded legacy repair. Default is read-only; no backup of raw input."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import stat
import tempfile
from urllib.parse import parse_qsl, unquote_plus

NAMES = ("journal.jsonl", "journal.jsonl.1")
MAX_BYTES = 16 * 1024 * 1024
MAX_LINES = 100_000
PRIVATE_PARAMETERS = {"openid.oa2.authorization_code", "code", "access_token",
                      "refresh_token", "id_token", "code_verifier", "state"}


class RepairError(Exception):
    def __init__(self, kind, applied=None):
        super().__init__(kind)
        self.kind = kind
        self.applied = list(applied or [])


def unique_object(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise RepairError("duplicate_json_key")
        result[key] = value
    return result


def invalid_constant(_value):
    raise RepairError("non_finite_json")


def finite_float(value):
    number = float(value)
    if not math.isfinite(number):
        raise RepairError("non_finite_json")
    return number


def trim_encoded_component(value):
    # Keep the token's percent spelling when stripping encoded whitespace.
    whitespace = {"%09", "%0a", "%0b", "%0c", "%0d", "%20"}
    start, end = 0, len(value)
    while start < end:
        if value[start].isspace() or value[start] == "+":
            start += 1
        elif value[start:start + 3].lower() in whitespace:
            start += 3
        else:
            break
    while start < end:
        if value[end - 1].isspace() or value[end - 1] == "+":
            end -= 1
        elif value[max(start, end - 3):end].lower() in whitespace:
            end -= 3
        else:
            break
    return value[start:end]


def fragments(value):
    # The driver trims pasted input before extracting a code. Keep both forms
    # private without changing the value that is sent to the driver.
    result = {value, value.strip()}
    try:
        for section in value.replace("#", "?").split("?")[1:]:
            # parse_qsl enforces a hard parameter bound and validates no host.
            for key, decoded in parse_qsl(section, max_num_fields=64):
                if key in PRIVATE_PARAMETERS and decoded:
                    result.add(decoded)
                    result.add(decoded.strip())
            for parameter in section.split("&"):
                key, separator, raw = parameter.partition("=")
                if separator and unquote_plus(key) in PRIVATE_PARAMETERS and raw:
                    result.add(raw)
                    result.add(raw.strip())
                    result.add(trim_encoded_component(raw))
    except ValueError as error:
        raise RepairError("too_many_parameters") from error
    return sorted((part for part in result if part), key=len, reverse=True)


def plan(path):
    try:
        metadata = path.lstat()
    except FileNotFoundError:
        return None
    if not stat.S_ISREG(metadata.st_mode) or metadata.st_nlink != 1:
        raise RepairError("not_a_single_regular_file")
    if metadata.st_size > MAX_BYTES:
        raise RepairError("file_size_limit")
    flags = os.O_RDONLY | getattr(os, "O_NOFOLLOW", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        opened = os.fstat(stream.fileno())
        if (opened.st_dev, opened.st_ino) != (metadata.st_dev, metadata.st_ino):
            raise RepairError("file_changed")
        original = stream.read(MAX_BYTES + 1)
    if len(original) > MAX_BYTES:
        raise RepairError("file_size_limit")
    lines = original.splitlines()
    if len(lines) > MAX_LINES:
        raise RepairError("line_count_limit")
    output = []
    changed = 0
    try:
        for line in lines:
            row = json.loads(line, object_pairs_hook=unique_object,
                             parse_constant=invalid_constant, parse_float=finite_float)
            if not isinstance(row, dict):
                raise RepairError("invalid_journal_entry")
            action = row.get("action", {})
            if not isinstance(action, dict):
                raise RepairError("invalid_journal_action")
            point = action.get("point", "")
            if action.get("kind") in {"command", "approval"} and isinstance(point, str) and point.partition("/")[2] == "sign_in":
                value = action.get("value")
                if value is not None:
                    if isinstance(value, str):
                        outcome = row.get("outcome", {})
                        if isinstance(outcome, dict) and isinstance(outcome.get("error"), str):
                            for secret in fragments(value):
                                outcome["error"] = outcome["error"].replace(secret, "[…]")
                    action["value"] = None
                    changed += 1
            output.append(json.dumps(row, ensure_ascii=False, separators=(",", ":"), allow_nan=False))
    except (ValueError, UnicodeError, RecursionError) as error:
        raise RepairError("invalid_json") from error
    updated = (("\n".join(output) + "\n").encode() if lines else b"") if changed else original
    if len(updated) > MAX_BYTES:
        raise RepairError("output_size_limit")
    return {"path": path, "original": original, "updated": updated,
            "sha256": hashlib.sha256(original).hexdigest(), "metadata": metadata,
            "redacted_rows": changed}


def same_file(item):
    current = item["path"].lstat()
    before = item["metadata"]
    if not stat.S_ISREG(current.st_mode) or current.st_nlink != 1:
        raise RepairError("file_changed")
    if (current.st_dev, current.st_ino, current.st_mtime_ns, current.st_size) != (
            before.st_dev, before.st_ino, before.st_mtime_ns, before.st_size):
        raise RepairError("file_changed")


def replace(item):
    path = item["path"]
    temporary = None
    committed = False
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".journal-private-", delete=False) as stream:
            temporary = Path(stream.name)
            if os.name == "posix":
                os.fchmod(stream.fileno(), 0o600)
            stream.write(item["updated"])
            stream.flush()
            os.fsync(stream.fileno())
        same_file(item)
        os.replace(temporary, path)
        committed = True
        temporary = None
        if os.name == "posix":
            descriptor = os.open(path.parent, os.O_RDONLY | getattr(os, "O_DIRECTORY", 0))
            try:
                os.fsync(descriptor)
            finally:
                os.close(descriptor)
    except OSError as error:
        if committed:
            raise RepairError("replacement_durability_failed", [path.name]) from error
        raise
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)


def repair(directory, apply=False, instance_stopped=False):
    if apply and not instance_stopped:
        raise RepairError("explicit_stopped_instance_required")
    backup_manifest = (Path(directory) / "manifest.json").exists()
    if apply and backup_manifest:
        raise RepairError("backup_manifest_requires_separate_review")
    try:
        plans = [item for name in NAMES if (item := plan(Path(directory) / name)) is not None]
        for item in plans:
            same_file(item)
    except OSError as error:
        raise RepairError("read_failed") from error
    changed = [item for item in plans if item["redacted_rows"]]
    report = {"status": "dry_run", "would_change": len(changed), "applied": [], "backup_manifest_present": backup_manifest,
              "files": [{"name": item["path"].name, "redacted_rows": item["redacted_rows"],
                         "before_sha256": item["sha256"],
                         "after_sha256": hashlib.sha256(item["updated"]).hexdigest()} for item in plans]}
    if apply:
        for item in changed:
            try:
                replace(item)
            except (OSError, RepairError) as error:
                applied = report["applied"] + (error.applied if isinstance(error, RepairError) else [])
                raise RepairError("replacement_failed", applied) from error
            report["applied"].append(item["path"].name)
        report["status"] = "applied"
    return report


def main():
    parser = argparse.ArgumentParser(description="Journal Alexa ancien : diagnostic borné, sans écriture par défaut.")
    parser.add_argument("directory", type=Path, help="Dossier explicitement choisi ; seuls les deux journaux sont examinés.")
    parser.add_argument("--apply", action="store_true", help="Appliquer après relecture du diagnostic.")
    parser.add_argument("--instance-stopped", action="store_true", help="Confirmer l’arrêt préalable de l’instance et de ses écrivains.")
    args = parser.parse_args()
    try:
        report = repair(args.directory, args.apply, args.instance_stopped)
    except RepairError as error:
        print(json.dumps({"status": "failed", "error": error.kind, "applied": error.applied}))
        return 2
    print(json.dumps(report, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
