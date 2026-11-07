# Sources et suivi — tuya

Ce registre conserve les références du plugin pour suivre les API tierces. Les liens ci-dessous sont relevés dans le dépôt ; leur disponibilité en ligne n’a pas été vérifiée lors du rangement.

## Contrat utilisé

- Catalogue : [integration.toml](integration.toml).
- Transport : `tcp`.
- Package : `moli-tuya` ([Cargo.toml](Cargo.toml)).

## Provenance documentée

aucun code repris : trames vérifiées octet par octet contre la sortie d'implémentations existantes (localtuya, tinytuya), test d'interopérabilité ; import des clés par le compte Tuya déjà lié à HA

## Références consultables

Aucun lien externe explicite n’était enregistré dans les sources de ce plugin. La provenance ci-dessus reste la référence ; l’URL officielle est à compléter avant une veille automatisée.

## Points à surveiller

- Versions du protocole, routes, paramètres, unités et formes des réponses.
- Authentification, renouvellement des jetons, appairage et limites de fréquence.
- Notes de version et changements des projets cités ; distinguer une version figée de la version courante.
- Rejouer les fixtures et tests du plugin après une évolution confirmée ; conserver leurs données synthétiques.

Une référence à une API non officielle ou à un projet tiers ne constitue pas une garantie de compatibilité. Ce fichier documente le suivi ; il ne déclenche aucun appel réseau.
