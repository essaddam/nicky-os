# Sources et suivi — netgear

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `https`.
- Package : `moli-netgear` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Connaissance du protocole pynetgear d9b34149b110cd91fbccc5fff7a285a1221af5dd (MIT) ; aucun code copié ; fixtures synthétiques sous la licence du dépôt, aucune capture privée

## Références consultables

- Documentation ou projet de référence : <https://github.com/MatMaul/pynetgear/tree/d9b34149b110cd91fbccc5fff7a285a1221af5dd> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
