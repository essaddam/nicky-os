# Sources et suivi — netatmo

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `https`.
- Package : `moli-netatmo` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

Documentation publique OAuth et API météo Netatmo ; contrats écrits pour Moli, fixture entièrement synthétique

## Références consultables

- Adresse citée dans le contrat : <https://dev.netatmo.com/apidocumentation/oauth> — relevé dans [README.md](README.md).
- Adresse citée dans le contrat : <https://dev.netatmo.com/apidocumentation/weather> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/Netatmo/Netatmo-API-PHP/tree/9694823b9dee4effd25ce4b43a2431fb2447ab15> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/home-assistant/core/tree/2026.10.0/homeassistant/components/netatmo> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
