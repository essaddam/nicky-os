# Sources et suivi — wyoming

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `tcp`.
- Package : `moli-wyoming` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Protocole Wyoming (OHF-Voice) : describe/info, asr/tts/wake ; codec moli-net partagé, aucun code fournisseur copié ; fixtures synthétiques, aucune capture réelle

## Références consultables

- Documentation ou projet de référence : <https://github.com/OHF-Voice/wyoming/blob/main/wyoming/info.py> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/OHF-Voice/wyoming/blob/main/wyoming/event.py> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
