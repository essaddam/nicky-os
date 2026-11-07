#!/usr/bin/env python3
"""Contrôle les sources, la provenance, les liens et l’autonomie documentaire."""
from collections import Counter
from datetime import datetime, timezone
import hashlib
import json
from pathlib import Path
import re
import sys
from urllib.parse import unquote, urlsplit
import zipfile

from bs4 import BeautifulSoup

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
errors = []
warnings = []
checks = Counter()
layout = json.loads((ROOT / 'scripts/layout/moves.json').read_text())
layout_prefixes = sorted(layout, key=len, reverse=True)


def require(condition, message):
    if not condition:
        errors.append(message)


def digest(path):
    return hashlib.sha256(path.read_bytes()).hexdigest()


manifest = json.loads((HERE / 'migration-docs/corpus.json').read_text())
require(digest(HERE / manifest['archive']) == manifest['archive_sha256'], 'Archive originale modifiée')
with zipfile.ZipFile(HERE / manifest['archive']) as archive:
    require(len(archive.namelist()) == len(manifest['fichiers']), 'Nombre de sources archivées différent')
    for entry in manifest['fichiers']:
        checks['sources_couvertes'] += 1
        require(hashlib.sha256(archive.read(entry['source'])).hexdigest() == entry['sha256_original'], 'Archive : ' + entry['source'])
        target = HERE / entry['reprise']
        require(target.is_file(), 'Reprise absente : ' + entry['reprise'])
        if target.is_file():
            require(digest(target) == entry['sha256_reprise'], 'Pièce figée modifiée : ' + entry['reprise'])
        if entry.get('chapitre'):
            checks['contrats_repris'] += 1
            require((HERE / entry['chapitre']).is_file(), 'Chapitre absent : ' + entry['chapitre'])
        old = ROOT / 'docs/old' / entry['source'].removeprefix('docs/')
        if not old.is_file():
            old = ROOT / entry['source']
        if old.is_file():
            checks['originaux_intacts_verifies'] += 1
            require(digest(old) == entry['sha256_original'], 'Original modifié depuis la reprise : ' + entry['source'])

snapshots = json.loads((HERE / 'preuves/code/index.json').read_text())
raw_paths = set()
for entry in snapshots:
    path = HERE / entry['snapshot']
    raw_paths.add(path.resolve())
    checks['snapshots_code'] += 1
    require(path.is_file() and digest(path) == entry['sha256'], 'Code de preuve modifié : ' + entry['source'])
    require(Path(str(path) + '.html').is_file(), 'Vue de code absente : ' + entry['source'])

html_files = [p for p in HERE.rglob('*.html') if p.resolve() not in raw_paths]
ids = {}
for path in html_files:
    soup = BeautifulSoup(path.read_text(), 'html.parser')
    found = [n['id'] for n in soup.select('[id]')]
    ids[path.resolve()] = set(found) | {n['name'] for n in soup.select('a[name]')}
    duplicates = [k for k, v in Counter(found).items() if v > 1]
    archived = path.is_relative_to(HERE / 'preuves/documents')
    if duplicates:
        if archived:
            warnings.append({'fichier': str(path.relative_to(HERE)), 'ids_historiques_dupliques': duplicates})
        else:
            errors.append('Ancres dupliquées : ' + str(path.relative_to(HERE)) + ' : ' + ', '.join(duplicates[:8]))
    checks['html'] += 1
    if not archived and not path.is_relative_to(HERE / 'preuves/code'):
        require(soup.html and soup.html.get('lang') == 'fr', 'Langue HTML absente : ' + str(path.relative_to(HERE)))
        require(bool(soup.find('main', id='contenu')), 'Contenu principal absent : ' + str(path.relative_to(HERE)))
        for node in soup.select('script[src], link[rel="stylesheet"]'):
            url = node.get('src') or node.get('href')
            require(not urlsplit(url).scheme, 'Ressource de rendu distante : ' + str(path.relative_to(HERE)))

for path in html_files:
    soup = BeautifulSoup(path.read_text(), 'html.parser')
    for node in soup.select('[href], [src]'):
        for attr in ['href', 'src']:
            url = node.get(attr)
            if not url:
                continue
            bits = urlsplit(url)
            if bits.scheme or bits.netloc or bits.path.startswith('/'):
                continue
            if bits.path:
                target = (path.parent / unquote(bits.path)).resolve()
            else:
                target = path.resolve()
            checks['liens_locaux'] += 1
            if not target.exists():
                if path.is_relative_to(HERE / 'preuves/documents'):
                    # Les pièces historiques sont immuables : leur URL d’époque
                    # reste cassée, mais la table permet de retrouver le code actuel.
                    resolved = None
                    if target.is_relative_to(ROOT):
                        previous = target.relative_to(ROOT).as_posix()
                        for prefix in layout_prefixes:
                            if previous == prefix or previous.startswith(prefix + '/'):
                                candidate = ROOT / (layout[prefix] + previous[len(prefix):])
                                if candidate.exists():
                                    resolved = candidate.relative_to(ROOT).as_posix()
                                break
                    checks['liens_historiques_deplaces' if resolved else 'liens_historiques_indisponibles'] += 1
                    warnings.append({'fichier': str(path.relative_to(HERE)), 'lien_historique': url,
                                     'destination_actuelle': resolved})
                    continue
                errors.append(f'Lien absent : {path.relative_to(HERE)} → {url}')
                continue
            if target.is_relative_to(ROOT / 'docs') and not target.is_relative_to(HERE):
                errors.append(f'Dépendance aux anciennes docs : {path.relative_to(HERE)} → {url}')
            if bits.fragment and target.suffix == '.html' and target in ids:
                checks['ancres_verifiees'] += 1
                fragment = unquote(bits.fragment)
                if fragment not in ids[target]:
                    errors.append(f'Ancre absente : {path.relative_to(HERE)} → {url}')

for path in HERE.rglob('*.md'):
    if path.resolve() in raw_paths:
        continue
    html_path = Path(str(path) + '.html') if path.is_relative_to(HERE / 'preuves/documents') else path.with_suffix('.html')
    require(html_path.is_file(), 'Équivalent HTML absent : ' + str(path.relative_to(HERE)))
    checks['markdown'] += 1

sections = json.loads((HERE / 'edition/sections.json').read_text())
all_ideas = {i['id'] for section in sections.values() for i in section.get('ideas', [])}
domain_text = '\n'.join(p.read_text() for p in (HERE / 'domaines').glob('*.md'))
for idea in all_ideas:
    require(f'id="{idea}"' in domain_text, 'Idée omise : ' + idea)
checks['idees_conservees'] = len(all_ideas)

registry = json.loads((HERE / 'tests/registre.json').read_text())
registry_md = (HERE / 'tests/registre.md').read_text()
for entry in registry:
    checks['recus_indexes'] += 1
    for ident in entry['identifiants_originaux']:
        require('`' + str(ident) + '`' in registry_md, 'Identifiant de preuve omis : ' + str(ident))
        checks['identifiants_preuve'] += 1

report = {'date_utc': datetime.now(timezone.utc).isoformat(), 'base': manifest['base'],
          'status': 'PASS' if not errors else 'FAIL', 'controles': dict(checks),
          'erreurs': errors, 'avertissements_historiques': warnings,
          'portee': 'Contrôle documentaire statique ; aucun banc métier ni appareil physique contacté.'}
(HERE / 'verification-resultats.json').write_text(json.dumps(report, ensure_ascii=False, indent=2) + '\n')
print(json.dumps({'status': report['status'], 'controles': dict(checks), 'erreurs': len(errors), 'avertissements_historiques': len(warnings)}, ensure_ascii=False))
for error in errors[:35]:
    print(error)
if len(errors) > 35:
    print(f'… {len(errors) - 35} autres, dans verification-resultats.json')
raise SystemExit(1 if errors else 0)
