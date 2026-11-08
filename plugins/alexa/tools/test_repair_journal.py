"""Synthetic, offline checks for the explicit legacy-journal procedure."""
import json
import os
import stat
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import repair_journal as repair

MARKER = "fixture-private-legacy-marker"


def entry():
    return {"id": 1, "ts": 1, "origin": "ui", "duration_ms": 1,
            "action": {"kind": "command", "point": "fixture:account/sign_in",
                       "value": "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=" + MARKER.replace("-", "%2D")},
            "outcome": {"result": "err", "error": "fixture refused " + MARKER}}


def write(path):
    data = (json.dumps(entry()) + "\n").encode()
    path.write_bytes(data)
    return data


class RepairTests(unittest.TestCase):
    def test_trimmed_callback_tokens_are_removed_from_legacy_errors(self):
        for suffix in (" ", "\n", "\r\n", "\t", " \n\t", "%0A"):
            for encoded in (False, True):
                with self.subTest(suffix=repr(suffix), encoded=encoded), tempfile.TemporaryDirectory() as directory:
                    root = Path(directory)
                    row = entry()
                    token = MARKER.replace("-", "%2D") if encoded else MARKER
                    callback = "https://www.amazon.com/ap/maplanding?openid.oa2.authorization_code=" + token
                    row["action"]["value"] = " \t" + callback + suffix
                    row["outcome"]["error"] = "HTTP 401 refused " + MARKER + " " + callback
                    path = root / repair.NAMES[0]
                    original = (json.dumps(row) + "\n").encode()
                    path.write_bytes(original)
                    item = repair.plan(path)
                    self.assertEqual(path.read_bytes(), original)
                    public = item["updated"].decode()
                    self.assertNotIn(MARKER, public)
                    self.assertNotIn(token, public)
                    self.assertIn("HTTP 401 refused", public)
                    self.assertEqual(json.loads(public)["outcome"]["result"], "err")

    def test_non_finite_rotation_prevents_replacement_of_both_files(self):
        for number in ("1e400", "-1e400", "NaN", "Infinity", "-Infinity"):
            with self.subTest(number=number), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                write(root / repair.NAMES[0])
                invalid = json.dumps(entry()).replace('"id": 1', '"id": ' + number)
                (root / repair.NAMES[1]).write_text(invalid + "\n")
                before = {name: (root / name).read_bytes() for name in repair.NAMES}
                with mock.patch.object(repair, "replace") as replace:
                    with self.assertRaises(repair.RepairError):
                        repair.repair(root, apply=True, instance_stopped=True)
                    replace.assert_not_called()
                for name in repair.NAMES:
                    self.assertEqual((root / name).read_bytes(), before[name])
                self.assertEqual(sorted(p.name for p in root.iterdir()), sorted(repair.NAMES))

    def test_serializer_rejects_non_finite_values_even_if_parser_is_bypassed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = {name: write(root / name) for name in repair.NAMES}
            row = entry()
            row["extra"] = {"nested": [float("inf")]}
            with mock.patch.object(repair.json, "loads", return_value=row), mock.patch.object(repair, "replace") as replace:
                with self.assertRaises(repair.RepairError):
                    repair.repair(root, apply=True, instance_stopped=True)
                replace.assert_not_called()
            for name in repair.NAMES:
                self.assertEqual((root / name).read_bytes(), before[name])

    def test_dry_run_preserves_both_files_then_explicit_apply_redacts_without_hiding_failure(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = {name: write(root / name) for name in repair.NAMES}
            report = repair.repair(root)
            self.assertEqual(report["would_change"], 2)
            self.assertEqual(report["applied"], [])
            for name in repair.NAMES:
                self.assertEqual((root / name).read_bytes(), before[name])
            report = repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual(report["applied"], list(repair.NAMES))
            for name in repair.NAMES:
                data = (root / name).read_text()
                self.assertNotIn(MARKER, data)
                self.assertNotIn(MARKER.replace("-", "%2D"), data)
                row = json.loads(data)
                self.assertEqual(row["id"], 1)
                self.assertIsNone(row["action"]["value"])
                self.assertEqual(row["outcome"]["result"], "err")
                self.assertIn("fixture refused", row["outcome"]["error"])
                if os.name == "posix":
                    self.assertEqual((root / name).stat().st_mode & 0o777, 0o600)
            self.assertEqual(repair.repair(root)["would_change"], 0)

    def test_apply_requires_acknowledgement_and_invalid_rotation_changes_nothing(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = write(root / repair.NAMES[0])
            with self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True)
            (root / repair.NAMES[1]).write_text("{\n")
            with self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)

    def test_bounds_and_duplicate_keys_fail_before_any_write(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = write(root / repair.NAMES[0])
            with mock.patch.object(repair, "MAX_BYTES", 8), self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)

            (root / repair.NAMES[1]).write_text('{"id":1,"id":2}\n')
            with self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)

    def test_backup_manifest_is_not_silently_invalidated(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = write(root / repair.NAMES[0])
            (root / "manifest.json").write_text('{"files":{"journal.jsonl":1}}')
            self.assertTrue(repair.repair(root)["backup_manifest_present"])
            with self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)

    def test_failed_atomic_rename_preserves_original_and_removes_temporary(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = write(root / repair.NAMES[0])
            with mock.patch.object(repair.os, "replace", side_effect=OSError("fixture failure")):
                with self.assertRaises(repair.RepairError) as raised:
                    repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual(raised.exception.applied, [])
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)
            self.assertEqual(sorted(p.name for p in root.iterdir()), [repair.NAMES[0]])

    @unittest.skipUnless(os.name == "posix", "Unix symlink fixture")
    def test_symbolic_link_is_not_followed(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            before = write(root / repair.NAMES[0])
            (root / repair.NAMES[1]).symlink_to(root / repair.NAMES[0])
            with self.assertRaises(repair.RepairError):
                repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual((root / repair.NAMES[0]).read_bytes(), before)

    @unittest.skipUnless(os.name == "posix", "Unix directory sync fixture")
    def test_directory_sync_failure_reports_the_file_already_replaced(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            write(root / repair.NAMES[0])
            original_sync = os.fsync

            def sync(descriptor):
                if stat.S_ISDIR(os.fstat(descriptor).st_mode):
                    raise OSError("fixture directory sync failure")
                original_sync(descriptor)

            with mock.patch.object(repair.os, "fsync", side_effect=sync):
                with self.assertRaises(repair.RepairError) as raised:
                    repair.repair(root, apply=True, instance_stopped=True)
            self.assertEqual(raised.exception.applied, [repair.NAMES[0]])
            self.assertNotIn(MARKER, (root / repair.NAMES[0]).read_text())


if __name__ == "__main__":
    unittest.main()
