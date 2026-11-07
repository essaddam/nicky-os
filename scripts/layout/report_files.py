"""Separate new reports from the immutable documentary input they reuse."""

from pathlib import Path
import re
from urllib.parse import unquote, urlsplit

from layout_paths import ROOT, resolve

RESULTS = ROOT / "tests/results/analysis"
LEGACY = ROOT / "docs/old/proposition/analyse"


def source(path):
    path = resolve(Path(path))
    if not path.exists() and path.is_relative_to(RESULTS):
        historical = LEGACY / path.relative_to(RESULTS)
        if historical.exists():
            return historical
    return path


def write(path, content, *args, historical_directory=None, **kwargs):
    path = Path(path)
    if path.is_relative_to(RESULTS):
        path.parent.mkdir(parents=True, exist_ok=True)
        if path.suffix == ".html":
            import os
            old_parent = ROOT / "docs/proposition/analyse" / path.parent.relative_to(RESULTS)
            if historical_directory is not None:
                old_parent = ROOT / historical_directory

            def link(match):
                url = urlsplit(match[2])
                if not url.path or url.scheme or url.netloc or url.path.startswith("/"):
                    return match[0]
                old_target = Path(os.path.normpath(old_parent / unquote(url.path)))
                target = resolve(old_target)
                if old_target.is_relative_to(ROOT / "docs/proposition/analyse"):
                    current = RESULTS / old_target.relative_to(ROOT / "docs/proposition/analyse")
                    if current.exists():
                        target = current
                if not target.exists():
                    return match[0]
                relative = os.path.relpath(target, path.parent)
                if url.query:
                    relative += "?" + url.query
                if url.fragment:
                    relative += "#" + url.fragment
                return match[1] + relative + match[3]

            content = re.sub(r'((?:href|src)=["\x27])([^"\x27]+)(["\x27])', link, content)
    return path.write_text(content, *args, **kwargs)
