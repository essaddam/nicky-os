# Maintenir et reconstruire la V3

## Source de référence

Les fichiers Markdown hors `preuves/` sont les sources éditables des chapitres. Leur HTML est généré. Corriger le Markdown puis reconstruire ; ne pas modifier seulement le HTML. Les fichiers JSON d’`edition/` conservent la provenance de la première consolidation ; la construction ordinaire ne régénère pas les chapitres Markdown à partir de ces JSON.

Les pièces sous `preuves/documents/`, les snapshots de code et l’archive originale sont figés. Une correction ultérieure est un nouveau constat daté dans un chapitre ou un nouveau reçu, jamais une réécriture d’un ancien résultat.

## Commandes

Depuis la racine du dépôt, avec Python et les dépendances documentaires :

```sh
python3 -m pip install -r docs/v3/requirements.txt
python3 docs/v3/construire.py
python3 docs/v3/verifier.py
```

L’entrée groupée `python3 docs/v3/valider.py` construit puis vérifie. Elle s’arrête sur un échec. La construction ne lit pas les anciennes docs et n’exécute aucun banc métier, service de maison ou commande physique.

Le drapeau `--importer` de `construire.py` a servi une seule fois à constituer le corpus. Il refuse un corpus déjà présent. Ne pas l’utiliser comme commande de mise à jour.

## Liens et preuves

Utiliser des liens relatifs vers une page V3 ou un fichier de code conservé hors des anciennes docs. Un lien vers un Markdown devient un lien HTML lors du rendu. Les liens bruts vers Rust/Python/JSON restent disponibles comme code ou données ; les citations avec lignes utilisent les vues de code sous `preuves/code/`.

Pour une nouvelle preuve, conserver : identifiant existant ou nouvel identifiant explicite, date UTC, commit ou empreinte, environnement, commande, entrées, assertions, résultat, échecs, exclusions et portée. Séparer les runs historiques des contrôles rejoués. Un snapshot privé absent ne devient pas public par un lien inventé.

## Révision de la couverture

Mettre à jour la [matrice](migration-docs/couverture.md) quand un chapitre absorbe un contrat. Les noms d’anciens fichiers dans les inventaires sont de la provenance ; ils ne sont pas une dépendance de construction. Avant retrait, vérifier les liens entrants de `AGENTS.md`, des README, scripts et outils extérieurs au dossier `docs/` : leur adaptation sort du périmètre de cette édition documentaire.

La correspondance des chemins après la restructuration se trouve dans [`scripts/layout/moves.json`](../../scripts/layout/moves.json) ; appliquer le préfixe le plus long. Les nouvelles sorties de banc vont dans `tests/results/analysis`. Les anciens modèles et les 531 fichiers de campagnes restent inchangés ; les générateurs les lisent par `scripts/layout/report_files.py`. Seize anciens raccourcis Dev Commands restent à adapter ; ils ne sont pas corrigés par cette documentation.
