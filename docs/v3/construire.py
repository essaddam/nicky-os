#!/usr/bin/env python3
"""Documentation V3 : import figé explicite, puis rendu MD → HTML autonome.

La construction ordinaire ne lit aucune ancienne documentation. L'import est
réservé à la constitution du corpus ; il refuse de remplacer un corpus existant.
Les sources originales exactes sont conservées dans une archive de provenance.
"""
from __future__ import annotations

import argparse
import copy
from datetime import datetime, timezone
import hashlib
import html
import json
import os
from pathlib import Path
import re
import subprocess
import sys
from urllib.parse import unquote, urlsplit, urlunsplit
import zipfile

from bs4 import BeautifulSoup, NavigableString
from markdown_it import MarkdownIt

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent
DOCS = ROOT / "docs"
SNAP = HERE / "preuves/documents"
MANIFEST = HERE / "migration-docs/corpus.json"
PAGES: dict[str, str] = {}
UNRESOLVED: list[dict] = []
LABELS = {"integre": "Documenté comme livré au 24 octobre", "partiel": "Raccordement partiel",
          "proposition": "Cible proposée", "arbitrage": "Arbitrage éditorial de la revue",
          "qualification": "Qualification restante", "historique": "Historique"}

COMPONENTS = {
    "installation": "exploitation/installation.md", "exploitation": "exploitation/operations.md",
    "api": "reference/api.md", "traduction": "reference/traduction.md",
}
SPECS = {
    "isolation-reactivite-runtime-v7.md": ("architecture/mqtt-modules.md", "MQTT et isolation des modules"),
    "memoire-v2.md": ("architecture/memoire-temps.md", "Mémoire compacte et moteur du temps"),
    "valeurs-appareils-stockage-v3.md": ("architecture/stockage-archive.md", "Stockage récent et archive"),
    "haute-disponibilite-v2.md": ("architecture/replication.md", "Réplication et haute disponibilité"),
    "ordres-appareils-v3.md": ("architecture/ordres-droits.md", "Ordres, droits et mandats"),
    "nettoyage-equipements.md": ("architecture/cycle-equipements.md", "Retrait et remplacement des équipements"),
    "critique-workflow.md": ("architecture/demarches.md", "Réflexes, démarches et produits"),
    "monitoring.md": ("architecture/monitoring.md", "Supervision et monitoring"),
    "redemarrage-a-chaud.md": ("architecture/reprise.md", "Redémarrage et reprise"),
    "modes.md": ("architecture/modes.md", "Modes, transitions et profils"),
    "enumerations-api-mqtt.md": ("architecture/enumerations.md", "Énumérations codées et conversion MQTT"),
    "declencheurs-techniques.md": ("architecture/declencheurs.md", "Déclencheurs techniques"),
    "pont-home-assistant-moli-v1.md": ("architecture/contrat-pont-ha.md", "Contrat de migration Home Assistant"),
}
SELECT_HTML = ["consolidation-entites-valeurs-actions-v1.html", "catalogue-memoire-v6.html",
               "catalogue-memoire-v6-KIMI.html", "numeriques-composites-actions-v1.html",
               "approfondissement-binary-v1.html", "deux-ha-memoire-v1.html", "lignes-memoire-v1.html"]


def dump(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n")


def sha(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def slug(text: str) -> str:
    text = re.sub(r"<[^>]*>", "", html.unescape(text)).strip().lower()
    text = re.sub(r"[^\w\-\s]", "", text, flags=re.UNICODE)
    return re.sub(r"\s", "-", text)


def put(name: str, body: str) -> None:
    path = HERE / name
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(body.rstrip() + "\n")


def relative(target: Path, origin: Path) -> str:
    return Path(os.path.relpath(target, origin.parent)).as_posix()


def original(path: Path) -> Path:
    return SNAP / path.relative_to(DOCS)


def url_for(url: str, source: Path, dest: Path) -> str:
    """Rebase un lien documentaire ; conserve les fragments et URL externes."""
    bits = urlsplit(url)
    if bits.scheme or bits.netloc or not bits.path or bits.path.startswith("/"):
        return url
    target = (source.parent / unquote(bits.path)).resolve()
    if target.is_relative_to(HERE):
        return url
    if not target.exists():
        UNRESOLVED.append({"source": source.relative_to(ROOT).as_posix(), "lien": url,
                           "raison": "Cible absente dans le corpus initial ; aucune preuve inventée."})
        return ""
    if target.is_relative_to(DOCS):
        key = target.relative_to(DOCS).as_posix()
        if re.fullmatch(r'L\d+', bits.fragment):
            new = HERE / 'preuves/code/docs' / (key + '.html')
        else:
            new = HERE / PAGES[key] if key in PAGES else original(target)
    elif target.is_relative_to(ROOT):
        new = target
    else:
        UNRESOLVED.append({"source": source.relative_to(ROOT).as_posix(), "lien": url,
                           "raison": "Ressource extérieure au dépôt, exclue de la publication."})
        return ""
    return urlunsplit(("", "", relative(new, dest), bits.query, bits.fragment))


def rebase_md(body: str, source: Path, dest: Path) -> str:
    # Le parseur Markdown rend ensuite le contenu ; ce passage ne touche pas le code.
    chunks = re.split(r"(^```[^\n]*\n[\s\S]*?^```\s*$)", body, flags=re.M)
    for i in range(0, len(chunks), 2):
        def replace(match: re.Match) -> str:
            bang, label, url, title = match.groups()
            new = url_for(url.strip("<>"), source, dest)
            if not new:
                return f"{label} (référence historique indisponible : `{url}`)"
            return f'{bang}[{label}](<{new}>{title or ""})'
        chunks[i] = re.sub(r'(!?)\[([^\]]*)\]\((<?[^\s)]+>?)(\s+"[^"]*")?\)', replace, chunks[i])
        def attr(match: re.Match) -> str:
            key, quote, url = match.groups()
            new = url_for(html.unescape(url), source, dest)
            return f'{key}={quote}{html.escape(new, quote=True)}{quote}' if new else f'data-reference-absente={quote}{html.escape(url, quote=True)}{quote}'
        chunks[i] = re.sub(r'\b(href|src)=("|\')([^"\']*)\2', attr, chunks[i])
    return "".join(chunks)


def rebase_html(body: str, source: Path, dest: Path) -> str:
    soup = BeautifulSoup(body, "html.parser")
    for node in soup.select("[href], [src]"):
        for attr in ["href", "src"]:
            if node.has_attr(attr):
                url = node[attr]
                new = url_for(url, source, dest)
                if new:
                    node[attr] = new
                else:
                    del node[attr]
                    node["data-reference-absente"] = url
                    node["title"] = "Référence historique absente du corpus initial"
    if soup.body:
        bar = soup.new_tag("p", attrs={"class": "v3-provenance", "style": "position:relative;padding:12px 20px;margin:0;background:#fff5d6;color:#342b17;font:14px/1.5 sans-serif;z-index:1"})
        a = soup.new_tag("a", href=relative(HERE / "README.html", dest))
        a.string = "Documentation V3"
        bar.append(a)
        bar.append(" · Pièce historique conservée. Sa date et ses résultats ne valent pas qualification du produit actuel.")
        soup.body.insert(0, bar)
    return str(soup)


def html_to_md(body: str) -> str:
    """Extraction éditable des rapports HTML : texte, tableaux, code et figures."""
    soup = BeautifulSoup(body, "html.parser")
    main = soup.find("main") or soup.body or soup
    for tag in main.select("script, style, nav, aside, footer, button, input, select"):
        tag.decompose()
    for tag in main.select('[id]'):
        if tag.name != 'svg' and not tag.find_parent('svg'):
            tag.insert_before(NavigableString('\n\n<a id="' + html.escape(tag['id'], quote=True) + '"></a>\n\n'))
    def node(n) -> str:
        if isinstance(n, NavigableString):
            return str(n)
        name = n.name or ""
        text = "".join(node(c) for c in n.children)
        if re.fullmatch(r"h[1-6]", name):
            return "\n\n" + "#" * int(name[1]) + " " + n.get_text(" ", strip=True) + "\n\n"
        if name == "pre":
            return "\n\n```text\n" + n.get_text().rstrip() + "\n```\n\n"
        if name == "code" and n.parent.name != "pre":
            return "`" + n.get_text().replace("`", "") + "`"
        if name == "a" and n.get("href"):
            return "[" + text.strip() + "](" + n["href"] + ")"
        if name == "img" and n.get("src"):
            return "\n\n![" + n.get("alt", "Figure de l’étude") + "](" + n["src"] + ")\n\n"
        if name == "svg":
            return "\n\n" + str(n) + "\n\n"
        if name == "table":
            rows = [[c.get_text(" ", strip=True).replace("|", "\\|") for c in r.find_all(["td", "th"], recursive=False)] for r in n.find_all("tr")]
            rows = [r for r in rows if r]
            if not rows:
                return ""
            width = max(map(len, rows))
            lines = ["| " + " | ".join(r + [""] * (width - len(r))) + " |" for r in rows]
            lines.insert(1, "| " + " | ".join(["---"] * width) + " |")
            return "\n\n" + "\n".join(lines) + "\n\n"
        if name == "li":
            return "\n- " + text.strip() + "\n"
        if name in {"b", "strong"}:
            return "**" + text.strip() + "**"
        if name in {"p", "div", "section", "article", "ul", "ol", "details", "figure", "header", "summary"}:
            return "\n\n" + text.strip() + "\n\n"
        if name == "br":
            return "\n"
        return text
    anchor = f'<a id="{html.escape(main["id"], quote=True)}"></a>\n\n' if main.get('id') else ''
    return anchor + re.sub(r"\n{3,}", "\n\n", node(main)).strip() + "\n"


def citation(ref: dict, dest: Path) -> str:
    path = ref["path"]
    line = int(ref.get("line", 1))
    viewer = HERE / "preuves/code" / (path + ".html")
    note = ref.get("note", "")
    snapshot = HERE / 'preuves/code' / path
    if not snapshot.exists():
        return f'- `{path}:{line}` — référence historique absente ; {note}'
    if line > len(snapshot.read_text(errors='replace').splitlines()):
        return f'- [{path}](<{relative(viewer, dest)}>) — repère historique `{line}` hors du fichier courant ; {note}'
    return f'- [{path}:{line}](<{relative(viewer, dest)}#L{line}>) {note}'


def import_corpus() -> None:
    if MANIFEST.exists():
        raise SystemExit("Corpus déjà figé : l’import refuse son remplacement. Construire sans --importer.")
    files = [p for p in sorted(DOCS.rglob("*")) if p.is_file() and not p.is_relative_to(HERE)
             and p.name != ".DS_Store" and "__pycache__" not in p.parts]
    base = subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip()
    for p in files:
        key = p.relative_to(DOCS).as_posix()
        if key.startswith("components/") and p.suffix == ".md":
            PAGES[key] = COMPONENTS.get(p.stem, f"reference/{p.name}")
        if key == "PERFORMANCE.md":
            PAGES[key] = "tests/budget-performance.md"
        if key == "PRIVACY.md":
            PAGES[key] = "reference/confidentialite.md"
        if key == "ARCHITECTURE.md":
            PAGES[key] = "decisions/historique-adr.md"
        if key == "annexe-d13-stockage.md":
            PAGES[key] = "tests/stockage-d13.md"
        if key.startswith("proposition/") and p.name in SPECS:
            PAGES[key] = SPECS[p.name][0]
    entries = []
    archive = HERE / "preuves/sources-originales.zip"
    archive.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(archive, "w", zipfile.ZIP_DEFLATED) as z:
        for p in files:
            raw = p.read_bytes()
            key = p.relative_to(DOCS).as_posix()
            info = zipfile.ZipInfo("docs/" + key, (2026, 10, 28, 0, 0, 0))
            info.compress_type = zipfile.ZIP_DEFLATED
            z.writestr(info, raw)
            dest = original(p)
            dest.parent.mkdir(parents=True, exist_ok=True)
            if p.suffix == ".md":
                dest.write_text(rebase_md(raw.decode(), p, dest))
            elif p.suffix == ".html":
                dest.write_text(rebase_html(raw.decode(), p, dest))
            else:
                dest.write_bytes(raw)
            entries.append({"source": "docs/" + key, "sha256_original": sha(raw),
                            "reprise": dest.relative_to(HERE).as_posix(),
                            "sha256_reprise": sha(dest.read_bytes()),
                            "chapitre": PAGES.get(key), "role": "contrat repris" if key in PAGES else "pièce historique conservée"})
    # Les contrats détaillés constituent la référence V3 ; leurs anciennes copies
    # ne sont que des pièces de provenance. Aucun lien de lecture n’exige l’ancien docs/.
    for key, name in PAGES.items():
        source = DOCS / key
        dest = HERE / name
        body = source.read_text()
        title = re.search(r"^# (.+)$", body, re.M)
        title = title.group(1) if title else source.stem
        body = re.sub(r"^# .+\n", "", body, count=1)
        kind = "Spécification de cible ; l’existence de ce contrat ne prouve pas son intégration."
        if key.startswith("components/"):
            kind = "Référence fonctionnelle reprise et raccordée à la V3. Les limites de qualification sont conservées."
        if key in {"PERFORMANCE.md", "annexe-d13-stockage.md"}:
            kind = "Mesures et protocole datés ; respecter l’environnement et le périmètre annoncés."
        if key == "PRIVACY.md":
            kind = "Politique de confidentialité ; lire aussi les limites des intégrations et de l’assistant."
        link = relative(HERE / "synthese.md", dest)
        intro = f"# {title}\n\n> {kind}\n> État transversal et écarts : [synthèse V3]({link}).\n\n"
        body = rebase_md(body, source, dest)
        # L’ancienne annexe Architecture est une source datée, pas l’architecture livrée.
        intro += "Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.\n\n"
        put(name, intro + body)
    # Lire la consolidation existante, sans faire passer ses arbitrages pour des ADR approuvées.
    themes = json.loads((DOCS / "revue-complete/themes.json").read_text())["themes"]
    consolidation = json.loads((DOCS / "revue-complete/consolidation.json").read_text())
    sections = {}
    for path in sorted((DOCS / "revue-complete/donnees").glob("*.json")):
        for section in json.loads(path.read_text())["sections"]:
            sections[section["id"]] = section
    dump(HERE / "edition/sections.json", sections)
    dump(HERE / "edition/themes.json", themes)
    dump(HERE / "edition/consolidation.json", consolidation)
    refs = []
    for section in sections.values():
        for idea in section.get("ideas", []):
            refs.extend(idea.get("sources", []) + idea.get("verification", []))
    for source in files:
        if source.suffix == '.md':
            for url in re.findall(r'\]\(([^)\s]+#L\d+)\)', source.read_text()):
                target = (source.parent / urlsplit(url).path).resolve()
                if target.is_file() and target.is_relative_to(ROOT):
                    refs.append({'path': target.relative_to(ROOT).as_posix()})
    code_entries = []
    for path in sorted({r["path"] for r in refs}):
        source = ROOT / path
        if not source.is_file():
            continue
        target = HERE / "preuves/code" / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_bytes(source.read_bytes())
        code_entries.append({"source": path, "snapshot": target.relative_to(HERE).as_posix(),
                             "sha256": sha(source.read_bytes()), "base": base})
    dump(HERE / "preuves/code/index.json", code_entries)
    # Rapports HTML sans version Markdown : rendre leur contenu éditable.
    for name in SELECT_HTML:
        source = DOCS / "proposition/analyse" / name
        if source.exists():
            target = HERE / "etudes" / (source.stem + ".md")
            raw = rebase_html(source.read_text(), source, target)
            body = html_to_md(raw)
            put(str(target.relative_to(HERE)), "# Étude : " + source.stem.replace("-", " ") + "\n\n"
                "> Étude datée, conservée avec ses hypothèses et réserves. Les recommandations ne valent pas décision du propriétaire.\n\n" + body)
    # Les guides et rapports récents sont eux aussi lisibles en MD sans l’ancien arbre.
    for source in [DOCS / "proposition/migration-home-assistant.html", *sorted((DOCS / "proposition/analyse/v6").glob("*.html"))]:
        if "avant-" in source.stem:
            continue
        target = HERE / "tests/rapports" / (source.stem + ".md")
        body = html_to_md(rebase_html(source.read_text(), source, target))
        put(str(target.relative_to(HERE)), "# Rapport : " + source.stem.replace("-", " ") + "\n\n"
            "> Résultat daté repris. La date, l’environnement et les réserves du rapport font partie du résultat. Aucun banc n’est rejoué pour cette reprise documentaire.\n\n" + body)
    dump(MANIFEST, {"base": base, "date": datetime.now(timezone.utc).isoformat(),
                    "fichiers": entries, "archive": "preuves/sources-originales.zip", "archive_sha256": sha(archive.read_bytes())})
    dump(HERE / "migration-docs/liens-historiques-non-resolus.json", UNRESOLVED)
    dump(HERE / "edition/correspondances.json", PAGES)


def build_domains() -> None:
    sections = json.loads((HERE / "edition/sections.json").read_text())
    themes = json.loads((HERE / "edition/themes.json").read_text())
    consolidation = json.loads((HERE / "edition/consolidation.json").read_text())
    locations = {}
    for theme in themes:
        for section_id in theme['sections']:
            for idea in sections[section_id].get('ideas', []):
                locations[idea['id']] = theme['id'] + '.md#' + idea['id']
    merged = {old: new for new, olds in consolidation.get('merges', {}).items() for old in olds}
    covered = set()
    for theme in themes:
        name = f'domaines/{theme["id"]}.md'
        dest = HERE / name
        body = [f'# {theme["title"]}', theme["intro"],
                '> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).',
                '## Architecture', *theme.get("architecture", []), '## Fonctionnement', *theme.get("fonctionnement", []),
                '## Parcours', '\n'.join(f'{i}. {v}' for i, v in enumerate(theme.get("flux", []), 1)),
                '## Exemple', theme.get("exemple", {}).get("text", "")]
        for section_id in theme["sections"]:
            section = sections[section_id]
            covered.add(section_id)
            body.extend([f'## {section["title"]}', section.get("intro", "")])
            for raw in section.get("ideas", []):
                idea = copy.deepcopy(raw)
                idea.update(consolidation.get("ideas", {}).get(idea["id"], {}))
                idea['title'] = consolidation.get('choice_titles', {}).get(idea['id'], idea['title'])
                if idea['id'] in consolidation.get('hidden_choices', []):
                    idea.update(status='historique', summary='Option remplacée dans la consolidation. Sa formulation antérieure reste dans les pièces de provenance ; appliquer le [registre des décisions](../decisions/README.md) et le contrat actuel de ce domaine.', details=[], evolution='Les anciennes garanties ne doivent pas être appliquées en parallèle de la cible retenue.')
                if idea['id'] in merged:
                    new = merged[idea['id']]
                    idea.update(status='historique', summary=f'Contrat regroupé dans [{new}]({locations[new]}). Les formulations antérieures restent dans les pièces de provenance.', details=[], evolution='Un seul contrat consolidé fait référence pour ce mécanisme.')
                if idea['id'] in consolidation.get('choices', {}):
                    idea['summary'] = consolidation['choices'][idea['id']]
                    idea['details'] = []
                body.extend([f'<a id="{idea["id"]}"></a>', f'### {idea["title"]}',
                             f'**Repère `{idea["id"]}` · {LABELS.get(idea.get("status"), idea.get("status", "Proposition"))}.**',
                             idea.get("decision", ""), idea.get("summary", ""), *idea.get("details", [])])
                if idea.get("evolution"):
                    body.append('**Suite et conséquences.** ' + idea["evolution"])
                if idea.get("risks"):
                    body.extend(['**Limites.**', '\n'.join('- ' + x for x in idea["risks"])])
                for key, label in [("sources", "Fondements documentaires"), ("verification", "Repères de code")]:
                    if idea.get(key):
                        body.extend([f'**{label}** (repères transmis par la revue, à lire avec leur date)',
                                     '\n'.join(citation(r, dest) for r in idea[key])])
        put(name, '\n\n'.join(x for x in body if x))
    # Les sections hors onglets ne disparaissent pas de la couverture.
    remaining = [s for k, s in sections.items() if k not in covered]
    body = ['# Intégrations : contrats complémentaires', 'Compléments de la revue initiale non affectés à un onglet. Leur présence ne vaut pas qualification matérielle.']
    for section in remaining:
        body.append('## ' + section['title'])
        for idea in section.get('ideas', []):
            body.extend([f'<a id="{idea["id"]}"></a>', '### ' + idea['title'], idea.get('summary', ''), *idea.get('details', []),
                         '\n'.join(citation(r, HERE / 'domaines/complements.md') for r in idea.get('sources', []) + idea.get('verification', []))])
    put('domaines/complements.md', '\n\n'.join(body))


def rendered_path(md: Path) -> Path:
    return Path(str(md) + ".html") if md.is_relative_to(SNAP) else md.with_suffix(".html")


def build_indexes() -> None:
    manifest = json.loads(MANIFEST.read_text())
    rows = ['# Couverture du corpus initial',
            'Chaque ligne conserve la provenance et indique où lire le contenu ou la pièce reprise. Les octets originaux exacts sont dans l’archive ; le texte des pages principales et les liens sont maintenus dans la V3.',
            '| Source initiale | Destination | Traitement |', '| --- | --- | --- |']
    for item in manifest['fichiers']:
        archive = '../' + item['reprise']
        destination = ('[Chapitre](../' + item['chapitre'] + ') · ') if item.get('chapitre') else ''
        destination += '[Pièce conservée](<' + archive + '>)'
        rows.append(f'| `{item["source"]}` | {destination} | {item["role"]} |')
    rows.extend(['## Portée de la couverture',
                 'La conservation intégrale du corpus ne signifie pas que chaque phrase historique est encore normative. Les versions remplacées restent des preuves de filiation. Les contrats actifs, la cible et les réserves sont explicités par les chapitres de domaine et la synthèse. Les tests documentaires contrôlent aussi cette distinction de rôle.'])
    put('migration-docs/couverture.md', '\n\n'.join(rows[:2]) + '\n\n' + '\n'.join(rows[2:]))
    refs = ['# Référence fonctionnelle', 'Les pages ci-dessous conservent les contrats détaillés, exemples, formats et limites. La [synthèse](../synthese.md) distingue les briques livrées des cibles.', '| Page | Contrat |', '| --- | --- | --- |']
    for p in sorted((HERE / 'reference').glob('*.md')):
        if p.name == 'README.md':
            continue
        title = re.search(r'^# (.+)$', p.read_text(), re.M)
        label = title.group(1) if title else p.stem
        refs.append(f'| [{label}]({p.name}) | Référence et restrictions du domaine |')
    refs.append('\nInstaller et opérer : [installation](../exploitation/installation.md), [opérations](../exploitation/operations.md). Les contrats réseau et les choix transversaux sont dans [architecture](../architecture/README.md).')
    put('reference/README.md', '\n\n'.join(refs[:2]) + '\n\n' + '\n'.join(refs[2:]))
    studies = ['# Études de catalogue, mémoire, valeurs et actions',
               'Les études ci-dessous sont reprises en Markdown et HTML. Elles conservent leurs hypothèses et leurs qualifications ; leur numéro de version n’est pas une décision d’intégration.',
               'La consolidation doit distinguer valeur source, alias, résultat calculé et action ; les conversions d’unités ou d’échelle ne suppriment ni qualité, ni fraîcheur, ni invalidation. Un pointeur direct ou une case compacte ne résout pas à lui seul les changements de schéma et les retraits.',
               '## Dossiers']
    for p in sorted((HERE / 'etudes').glob('*.md')):
        if p.name != 'README.md':
            studies.append(f'- [{p.stem.replace("-", " ")}]({p.name})')
    studies.extend(['## Affirmations et campagnes',
                    '- [Audit des affirmations M01… et T01…](../preuves/documents/proposition/analyse/orientations-v4/affirmations.json) : auteur, portée, corrections et preuve de chaque affirmation.',
                    '- [Campagnes figées](../preuves/documents/proposition/analyse/orientations-v4/campagnes.json) : chemin des résultats et empreinte des sources.',
                    '- [Inventaire des types](../preuves/documents/proposition/analyse/inventaire-types-v1.json) et [inventaire des mesures](../preuves/documents/proposition/analyse/inventaire-ha-memoire-v1.json).',
                    '- [Codes de banc et reproduction](../tests/reproduction.md).',
                    '## Lectures antérieures',
                    'Les catalogues V2 à V5, les orientations et les documents de proposition antérieurs restent accessibles dans la [couverture](../migration-docs/couverture.md). Ils expliquent la succession des choix ; les chapitres principaux portent la lecture consolidée et les réserves récentes.'])
    put('etudes/README.md', '\n\n'.join(studies))
    registry = ['# Registre des reçus et des identifiants de preuve',
                'Les identifiants d’origine sont conservés. Les repères P01…, M01… ou ceux des campagnes doivent toujours être accompagnés de leur fichier. Une ligne de registre donne accès au reçu complet ; elle ne remplace ni son protocole ni ses restrictions.']
    registry_data = []
    for item in manifest['fichiers']:
        path = HERE / item['reprise']
        if path.suffix != '.json' or not re.search(r'preuve|test|resultat|mesure|campagne|controle|recu|affirmation', path.name):
            continue
        try:
            data = json.loads(path.read_text())
        except (ValueError, UnicodeError):
            continue
        record_id = 'preuve-' + sha(item['source'].encode())[:12]
        link = relative(path, HERE / 'tests/registre.md')
        registry.extend([f'<a id="{record_id}"></a>', '## ' + item['source'].removeprefix('docs/'),
                         f'[Reçu complet](<{link}>) · SHA-256 original `{item["sha256_original"]}`'])
        row = {'source': item['source'], 'reprise': item['reprise'], 'repere_v3': record_id, 'identifiants_originaux': []}
        if isinstance(data, dict):
            for key in ['date_utc', 'date', 'when_utc', 'recorded_date', 'scope', 'status', 'qualification', 'physical_commands', 'base_commit', 'implementation_base']:
                if key in data and not isinstance(data[key], (dict, list)):
                    registry.append(f'- `{key}` : {str(data[key]).replace(chr(10), " ")}')
            records = data.get('records', [])
        else:
            records = data if isinstance(data, list) else []
        for record in records:
            if not isinstance(record, dict) or 'id' not in record:
                continue
            row['identifiants_originaux'].append(record['id'])
            registry.extend([f'### `{record["id"]}`', str(record.get('claim') or record.get('scope') or record.get('category') or 'Lire le reçu complet pour la portée.')])
            for key in ['status', 'assessment', 'evidence', 'passed', 'ignored', 'command', 'commands']:
                if key in record:
                    val = record[key]
                    if key in ['command', 'commands']:
                        registry.append('```text\n' + ('\n'.join(val) if isinstance(val, list) else str(val)) + '\n```')
                    else:
                        registry.append(f'**{key}** : {val}')
        registry_data.append(row)
    put('tests/registre.md', '\n\n'.join(registry))
    dump(HERE / 'tests/registre.json', registry_data)


def render_all() -> None:
    md = MarkdownIt("commonmark", {"html": True}).enable("table").enable("strikethrough")
    pages = [p for p in sorted(HERE.rglob("*.md")) if not p.is_relative_to(HERE / 'preuves/code')]
    search = []
    for path in pages:
        body = path.read_text()
        dest = rendered_path(path)
        tokens = md.parse(body)
        counts: dict[str, int] = {}
        toc = []
        title = path.stem
        for i, token in enumerate(tokens):
            if token.type != "heading_open":
                continue
            label = tokens[i + 1].content
            base = slug(label)
            count = counts.get(base, 0)
            counts[base] = count + 1
            ident = base + (f'-{count}' if count else '')
            token.attrSet("id", ident)
            if token.tag == "h1" and title == path.stem:
                title = re.sub(r'[`*_]', '', label)
            if token.tag in {"h2", "h3"}:
                toc.append((token.tag, ident, re.sub(r'[`*_]', '', label)))
        content = md.renderer.render(tokens, md.options, {})
        soup = BeautifulSoup(content, "html.parser")
        for number, svg in enumerate(soup.find_all('svg')):
            ids = {node['id']: f'v3-svg-{number}-{node["id"]}' for node in svg.select('[id]')}
            for node in [svg, *svg.find_all(True)]:
                if node.get('id') in ids:
                    node['id'] = ids[node['id']]
                for attr, value in list(node.attrs.items()):
                    if isinstance(value, str):
                        for old, new in ids.items():
                            value = value.replace(f'url(#{old})', f'url(#{new})')
                            if attr in {'href', 'xlink:href'} and value == '#' + old:
                                value = '#' + new
                        node[attr] = value
        for anchor in soup.select("a[href]"):
            bits = urlsplit(anchor['href'])
            if bits.scheme or bits.netloc or not bits.path:
                continue
            target = (path.parent / unquote(bits.path)).resolve()
            if target.suffix == '.md' and target.is_relative_to(HERE) and target.exists():
                target = rendered_path(target)
                anchor['href'] = urlunsplit(('', '', relative(target, dest), bits.query, bits.fragment))
        home = relative(HERE / 'README.html', dest)
        css = relative(HERE / 'assets/lecture.css', dest)
        js = relative(HERE / 'assets/lecture.js', dest)
        source = relative(path, dest)
        def nav_link(name: str, label: str) -> str:
            return f'<a href="{html.escape(relative(HERE / name, dest))}">{label}</a>'
        nav = ''.join(nav_link(n, l) for n, l in [('README.html', 'Accueil'), ('synthese.html', 'État et cible'),
                    ('architecture/README.html', 'Architecture'), ('domaines/README.html', 'Domaines'),
                    ('decisions/README.html', 'Décisions'), ('tests/README.html', 'Tests et preuves'),
                    ('reference/README.html', 'Référence'), ('exploitation/README.html', 'Exploitation'),
                    ('migration-docs/README.html', 'Couverture')])
        outline = ''.join(f'<a class="{tag}" href="#{html.escape(ident)}">{html.escape(label)}</a>' for tag, ident, label in toc)
        document = f'''<!doctype html>
<html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta name="color-scheme" content="light dark"><title>{html.escape(title)} · Documentation V3</title><link rel="stylesheet" href="{css}"><script defer src="{js}"></script></head>
<body data-home="{home}"><a class="skip" href="#contenu">Aller au contenu</a>
<header class="masthead"><a class="brand" href="{home}">Sarah Home <span>Documentation V3</span></a><button id="menu" type="button" aria-controls="navigation" aria-expanded="false">Sommaire</button><a class="md-link" href="{source}">Lire en Markdown</a></header>
<div class="layout"><aside id="navigation"><form id="recherche" role="search"><label for="q">Chercher dans la V3</label><input id="q" name="q" type="search" placeholder="Un sujet, un contrat, une preuve…"><button type="submit">Rechercher</button></form><div id="resultats" aria-live="polite"></div><nav aria-label="Chapitres">{nav}</nav><details class="outline" open><summary>Dans cette page</summary>{outline}</details></aside>
<main id="contenu" tabindex="-1">{soup}<footer>Édition V3 · Sources et preuves datées · <a href="{source}">Source Markdown</a> · <a href="{home}">Accueil</a></footer></main></div></body></html>'''
        dest.write_text(document)
        if not path.is_relative_to(SNAP):
            plain = soup.get_text(' ', strip=True)
            search.append({'path': relative(dest, HERE / 'index.html'), 'title': title,
                           'text': plain[:200000]})
    (HERE / 'index.html').write_text((HERE / 'README.html').read_text())
    dump(HERE / 'assets/recherche.json', search)
    # Chargement local par script : la recherche fonctionne aussi sous file://.
    (HERE / 'assets/recherche.js').write_text('window.V3_INDEX=' + json.dumps(search, ensure_ascii=False) + ';\n')
    for entry in json.loads((HERE / 'preuves/code/index.json').read_text()):
        path = HERE / entry['snapshot']
        lines = path.read_text(errors='replace').splitlines()
        viewer = Path(str(path) + '.html')
        content = '\n'.join(f'<span id="L{i}" class="line"><a href="#L{i}">{i}</a> {html.escape(s)}</span>' for i, s in enumerate(lines, 1))
        viewer.write_text(f'<!doctype html><html lang="fr"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><title>Preuve : {html.escape(entry["source"])}</title><link rel="stylesheet" href="{relative(HERE / "assets/lecture.css", viewer)}"></head><body class="code-view"><p><a href="{relative(HERE / "tests/README.html", viewer)}">Tests et preuves</a> · <a href="{relative(path, viewer)}">Code brut</a></p><h1>{html.escape(entry["source"])}</h1><p>Instantané au commit <code>{entry["base"]}</code>. Les numéros cités par les études anciennes sont des repères historiques ; ils peuvent avoir changé. SHA-256 : <code>{entry["sha256"]}</code>.</p><pre>{content}</pre></body></html>')


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--importer', action='store_true')
    parser.add_argument('--sans-anciennes-docs', action='store_true')
    args = parser.parse_args()
    if args.sans_anciennes_docs:
        if args.importer:
            raise SystemExit('Import et reconstruction sans anciennes docs sont deux phases distinctes.')
        def guard(event, values):
            if event == 'open' and isinstance(values[0], (str, bytes, os.PathLike)):
                path = Path(os.fsdecode(values[0])).resolve()
                if path.is_relative_to(DOCS) and not path.is_relative_to(HERE):
                    raise RuntimeError('Dépendance à une ancienne documentation : ' + str(path.relative_to(ROOT)))
        sys.addaudithook(guard)
    if args.importer:
        import_corpus()
        build_domains()
    if not MANIFEST.exists():
        raise SystemExit('Corpus absent. Effectuer une fois --importer depuis le dépôt source.')
    build_indexes()
    render_all()
    print('V3 construite ; les anciennes documentations ne sont pas lues par le rendu ordinaire.')


if __name__ == '__main__':
    main()
