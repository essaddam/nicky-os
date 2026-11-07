# Sources et suivi — smlight

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `http`.
- Package : `moli-profile` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

API publique SMLIGHT, pysmlight épinglé ; contrat synthétique, aucun code ni capture privée copiés

## Références consultables

- Adresse citée dans le contrat : <https://smlight.tech/support/manuals/books/slzb-os/page/slzb-os-api-endpoints> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/smlight-workspace/pysmlight/tree/85142c6b80123819d31a388b210532fff09458eb> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/home-assistant/core/blob/cbbd58b4ca6b657168339661a638136ce4387a02/homeassistant/components/smlight/sensor.py> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
