# Sources et suivi — huawei-lte

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `http`.
- Package : `moli-huawei-lte` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Connaissance du protocole huawei-lte-api f416c63d2a01d7e1d743a2d039ae2d1ff6b71df5 (LGPL-3.0), sans code tiers copié ; unités recoupées HA core cbbd58b4ca6b657168339661a638136ce4387a02 (Apache-2.0), fixtures intégralement synthétiques

## Références consultables

- Documentation ou projet de référence : <https://github.com/Salamek/huawei-lte-api/tree/f416c63d2a01d7e1d743a2d039ae2d1ff6b71df5> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/home-assistant/core/tree/cbbd58b4ca6b657168339661a638136ce4387a02/homeassistant/components/huawei_lte> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
