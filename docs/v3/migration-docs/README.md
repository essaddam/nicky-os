# Couverture et préparation du retrait des anciennes docs

La V3 possède ses propres pages, données, figures, pièces justificatives et outils de rendu. Son contenu reste lisible et reconstructible indépendamment des anciens dossiers documentaires, qui sont désormais conservés dans `docs/old/` pour permettre la comparaison.

## Ce qui est conservé

Les contrats détaillés de composants deviennent la référence V3. Les études retenues alimentent les chapitres d’architecture et les dossiers d’étude ; les idées transversales sont organisées par domaine. Les anciens rapports restent des pièces datées, accompagnées de leurs données et de leur filiation.

L’archive [sources-originales.zip](../preuves/sources-originales.zip) conserve les octets exacts du corpus initial. Le [manifest](corpus.json) contient pour chaque fichier le chemin de provenance, l’empreinte originale, la reprise et sa nouvelle empreinte. Les copies MD/HTML peuvent avoir des liens réorientés ; les fichiers de données et les codes ne sont pas réécrits pour changer leur résultat.

## Matrice de couverture

La [table de correspondance](couverture.md) donne une destination à chaque fichier. Une reprise de preuve n’est pas automatiquement une synthèse éditoriale : son rôle est indiqué. Les contrats repris dans les pages principales restent identifiables. Les versions remplacées sont conservées pour expliquer une évolution et ne servent pas de contrat concurrent.

## Conditions avant suppression

1. Tous les fichiers du corpus ont une destination et une justification de traitement.
2. Les pages principales couvrent architecture, interfaces, composants, exploitation, décisions, résultats et limites.
3. Les codes, fixtures, campagnes et preuves nécessaires sont conservés ou leur indisponibilité est explicitée.
4. La construction et les liens V3 passent sans accès aux anciens dossiers.
5. Les références extérieures à `docs/` ont été inventoriées et adaptées à leur nouvelle destination.
6. Les choix encore ouverts et les qualifications manquantes restent visibles.

## Références extérieures au périmètre

L’[inventaire initial](dependances-externes.json) recensait 253 références avant la restructuration. Un [nouveau relevé](dependances-externes-actuelles.json), hors preuves et bancs historiques, recense 22 occurrences textuelles dans 15 fichiers ; chacune doit être qualifiée, notamment les références historiques intentionnelles des générateurs. Ces fichiers sont hors du périmètre de la mise à jour documentaire. La suppression éventuelle des anciennes docs reste une étape distincte.

## Pourquoi conserver les pièces historiques dans la V3

Un résultat n’est pas reproductible à partir de son seul résumé. Les protocoles, données, diagrammes et sources figées restent des pièces d’audit. Leur conservation évite de perdre l’explication d’un choix écarté. Les pages principales présentent la lecture actuelle ; les pièces portent une indication explicite de leur statut historique.
