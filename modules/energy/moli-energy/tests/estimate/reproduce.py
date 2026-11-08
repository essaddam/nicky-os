"""Offline reproduction of the three public tables, never used at runtime."""
from pathlib import Path
import hashlib
import json
import re
import subprocess
import sys

REPO = Path(__file__).resolve().parents[5]
COMPONENT = REPO / "modules/energy/moli-energy"
MANIFEST = json.loads((COMPONENT / "powercalc-provenance.json").read_text())
FIXTURES = COMPONENT / "tests/fixtures/public-powercalc"


def digest(raw):
    return hashlib.sha256(raw).hexdigest()


def tables(source, name):
    body = source.split(f"const {name}: &[Profile] = &[", 1)[1].split("\n];", 1)[0]
    result = []
    for item in re.findall(r"Profile\s*\{(.*?)\n\s*\},", body, re.S):
        values = {}
        for key in ["models", "name", "standby", "white", "colour"]:
            pattern = (r"\[[^\]]*\]" if key in ["models", "white", "colour"]
                       else r'"(?:[^"\\]|\\.)*"' if key == "name" else r"[0-9.]+")
            match = re.search(r"\b" + key + r"\s*:\s*&?(" + pattern + r")", item, re.S)
            values[key] = json.loads(re.sub(r",\s*]", "]", match.group(1)))
        result.append(values)
    return result


def main():
    for item in MANIFEST["inputs"]:
        raw = (FIXTURES / item["path"]).read_bytes()
        assert len(raw) == item["fixture_bytes"], item["path"]
        assert digest(raw) == item["fixture_sha256"], item["path"]
        if item["fixture_transformation"] == "byte-exact public gzip LUT":
            assert digest(raw) == item["sha256"], item["path"]
            git_sha = hashlib.sha1(b"blob " + str(len(raw)).encode() + b"\0" + raw).hexdigest()
            assert git_sha == item["git_blob_sha"], item["path"]
    generator = REPO / MANIFEST["transformation"]["generator"]
    assert digest(generator.read_bytes()) == MANIFEST["transformation"]["generator_sha256"]
    generated = subprocess.run(
        [sys.executable, str(generator), str(FIXTURES), *[p["id"] for p in MANIFEST["profiles"]]],
        check=True, capture_output=True, timeout=30,
    ).stdout
    assert digest(generated) == MANIFEST["transformation"]["generated_raw_sha256"]
    source = (COMPONENT / "src/estimate.rs").read_text()
    start = source.index("pub(crate) const PROFILES:")
    end = source.index("\n];", start) + 3
    assert digest(source[start:end].encode()) == MANIFEST["legacy_profiles"]["table_literal_sha256"]
    expected = tables(generated.decode(), "PROFILES")
    actual = tables(source, "ADDED_PROFILES")
    assert len(actual) == 3 and actual == expected
    print("3 public profiles reproduced offline; 7 fixtures checked; legacy four table literals unchanged")


if __name__ == "__main__":
    main()
