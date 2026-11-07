# Sources et suivi — roborock

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `udp`.
- Package : `moli-roborock` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

aucun code repris : protocole miIO et commandes des aspirateurs d'après python-miio (GPL-3.0) et l'intégration xiaomi_miio de HA, lus pour leurs faits (en-tête, dérivation de clé, méthodes, tables d'états et d'erreurs), réécrits en Rust

## Références consultables

Aucun lien externe explicite n’était enregistré dans les sources de ce plugin. La provenance ci-dessus reste la référence ; l’URL officielle est à compléter avant une veille automatisée.

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
