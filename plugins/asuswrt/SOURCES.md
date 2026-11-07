# Sources et suivi — asuswrt

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `http`.
- Package : `moli-asuswrt` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Contrat AsusRouter a897f28e1e07229a16f3fb553035575fbf2b2328 (Apache-2.0), sans code tiers copié ; fixtures entièrement synthétiques

## Références consultables

- Documentation ou projet de référence : <https://github.com/Vaskivskyi/asusrouter/tree/a897f28e1e07229a16f3fb553035575fbf2b2328> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
