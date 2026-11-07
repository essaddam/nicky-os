# Organisation du dépôt

Le dépôt sépare les responsabilités tout en conservant les noms des packages
`moli-*`, les identifiants du catalogue et les contrats publics.

| Dossier | Responsabilité |
| --- | --- |
| `engine/` | Modèle commun et Hub : état, garde, commandes, supervision |
| `modules/` | API, automatismes, historique, énergie, alarme et autres services |
| `plugins/` | Un paquet par intégration : code, manifeste, profils, fixtures et sources |
| `apps/` | Exécutables et assemblage du serveur et de l’archive |
| `clients/` | Applications des utilisateurs, rangées par famille et plateforme |
| `agents/` | Compagnons système, dont l’agent de télémétrie Windows |
| `shared/` | Bibliothèques de protocole, réseau, audio et traductions communes |
| `tests/` | Bancs, prototypes, scénarios transversaux et index des preuves |
| `deploy/` | Images Docker et guide Compose ; point d’entrée `compose.yaml` à la racine |
| `examples/` | Configuration exemple et maison entièrement simulée |
| `assets/` | Ressources graphiques communes |
| `scripts/` | Construction, contrôles et correspondance des anciens chemins |
| `docs/` | Documentation de référence ; organisation conservée |

## Modules et exécution

Un dossier représente une responsabilité, pas un processus. Les modules peuvent
être assemblés, regroupés ou isolés sans dupliquer leur code. Le prototype des
[hôtes modulaires](tests/experiments/module-host-poc/README.md) démontre ces modes.
Le fonctionnement distribué reste une cible : ce rangement ne raccorde pas les
prototypes au serveur de production.

Le Hub conserve la garde et l’autorité d’écriture. Aucun client ni plugin ne reçoit
de nouveaux droits. Les dépendances Rust existantes sont conservées dans le
workspace racine ; les bancs autonomes conservent leurs propres workspaces.

## Plugins et références externes

Le [catalogue](plugins/README.md) et son [index des sources](plugins/sources.json)
donnent accès au `SOURCES.md` de chaque plugin. Les versions figées, la provenance
et les références absentes y restent explicites. Il n’y a pas de veille réseau
automatique.

Le nom du dossier est l’identifiant du catalogue. Par exemple, `plugins/klipper`
contient la crate `moli-moonraker`, tandis que `plugins/moonraker` conserve le profil
déclaratif distinct. Les bibliothèques communes à plusieurs plugins restent dans
`shared/rust/`.

## Clients et tests

La [carte des clients](clients/README.md) distingue l’existant des applications à
développer. Les tests unitaires et les tests propres à une crate restent avec leur
composant. Les [tests centraux](tests/README.md) regroupent les campagnes et les
interactions entre composants.

Les 531 fichiers de campagnes historiques déplacés sont contrôlés par empreinte
dans [historical-files.json](tests/support/historical-files.json). Un résultat
ancien n’est jamais présenté comme une validation du code courant.

## Retrouver un ancien chemin

La [table de déplacements](scripts/layout/moves.json) conserve les correspondances.
L’inventaire initial des références est conservé dans
[documentation-links.json](scripts/layout/documentation-links.json). La documentation
courante V3 a été actualisée ; ses [reçus de validation](docs/v3/VERIFICATION.md)
distinguent les liens courants des références historiques. Les sources figées
et leurs preuves restent intactes.

Le contrôle Linux de référence reste `sh scripts/check.sh`. Le contrôle natif de
cette organisation est `sh scripts/validate-layout.sh` ; sous macOS, il indique
les quatre tests de boucle locale réservés à Linux.
