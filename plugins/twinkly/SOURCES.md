# Sources et suivi — twinkly

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `http`.
- Package : `moli-twinkly` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

XLED docs 6e88f64 (MIT), HA 2026.10.2 (Apache-2.0), ttls 1.11.1 (BSD-2-Clause) ; contrat réimplémenté, aucun code fournisseur embarqué

## Références consultables

- Documentation ou projet de référence : <https://github.com/xled/xled-docs/blob/6e88f64e382245a2aef3b9468f81c6707b2035b9/docs/rest_api.rst> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://github.com/home-assistant/core/blob/8d7fd8b68677c2585be36ec86043308f403875b8/homeassistant/components/twinkly/light.py> — relevé dans [README.md](README.md).
- Documentation ou projet de référence : <https://pypi.org/project/ttls/1.11.1/> — relevé dans [README.md](README.md).

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
