#!/usr/bin/env python3
"""Construit et contrôle l’édition V3 sans exécuter de banc métier."""
from pathlib import Path
import subprocess
import sys

root = Path(__file__).resolve().parents[2]
here = Path(__file__).resolve().parent
commands = [[sys.executable, str(here / 'construire.py')],
            [sys.executable, str(here / 'verifier.py')]]
if not (here / 'migration-docs/corpus.json').exists():
    commands[0].append('--importer')
else:
    commands[0].append('--sans-anciennes-docs')
for command in commands:
    result = subprocess.run(command, cwd=root, check=False)
    if result.returncode:
        raise SystemExit(result.returncode)
