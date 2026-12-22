"""Future validation: persistent bytes are invariants; auxiliary bytes are diagnostics."""
import hashlib
from pathlib import Path


def fingerprint(path):
    path = Path(path)
    if not path.exists():
        return None
    digest = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            digest.update(chunk)
    return {"bytes": path.stat().st_size, "sha256": digest.hexdigest()}


def snapshot(paths):
    return {str(path): fingerprint(path) for path in paths}


def auxiliary(paths, output, phase):
    """Preserve small SHM bytes BEFORE future reads, never reconstruct old bytes."""
    result = snapshot(paths)
    for index, path in enumerate(paths):
        metadata = result[str(path)]
        if metadata is not None and metadata["bytes"] <= 1024 * 1024:
            target = Path(output) / f"auxiliary-{phase}-{index}.bin"
            target.write_bytes(Path(path).read_bytes())
            result[str(path)]["snapshot"] = str(target)
    return result
