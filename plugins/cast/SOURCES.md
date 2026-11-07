# Sources et suivi — cast

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `tcp`.
- Package : `moli-cast` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Moli's Google Cast library; receiver volume protocol documented by PyChromecast; mDNS RFC 6762

## Références consultables

- Documentation ou projet de référence : <https://www.rfc-editor.org/rfc/rfc6762> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/home-assistant-libs/pychromecast/blob/master/pychromecast/controllers/receiver.py> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://developers.google.com/cast/docs/media/messages> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
