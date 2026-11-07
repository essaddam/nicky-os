# Sarah Home : documentation V3

Cette édition réunit le fonctionnement documenté du produit, sa cible d’architecture, les décisions successives et les preuves disponibles. Elle se lit en Markdown ou en [HTML](index.html), sans devoir parcourir les anciennes versions.

**Base de reprise : `46465bf64b4cb7cb97f6379b701c57531f60412c`, 28 octobre 2026.** « Moli OS » reste présent dans les contrats historiques ; `moli-*` désigne les crates et les protocoles du code. La V3 est une édition documentaire, pas une troisième version du logiciel.

## Commencer par le bon parcours

| Besoin | Parcours |
| --- | --- |
| Comprendre ce qui existe et ce qui reste à livrer | [Synthèse et état](synthese.md), puis [architecture actuelle](architecture/existant.md) |
| Comprendre la conception choisie | [Architecture](architecture/README.md), [domaines](domaines/README.md), [décisions](decisions/README.md) |
| Installer ou exploiter | [Installation](exploitation/installation.md), [opérations](exploitation/operations.md), [diagnostic](exploitation/diagnostic.md) |
| Développer une intégration ou utiliser une API | [Référence](reference/README.md), [pilotes](reference/pilotes.md), [API](reference/api.md) |
| Préparer la migration depuis Home Assistant | [Migration HA](domaines/migration-ha.md), [contrat du pont](reference/home-assistant.md), [guide détaillé](tests/rapports/migration-home-assistant.md) |
| Comprendre la nouvelle organisation du dépôt | [Structure](../../STRUCTURE.md), [clients](../../clients/README.md), [tests](../../tests/README.md), [catalogue des plugins](../../plugins/README.md), [sources des plugins](../../plugins/sources.json) |
| Examiner un résultat ou retrouver son code de preuve | [Registre des preuves](tests/README.md), [bancs et reproduction](tests/reproduction.md), [codes et campagnes](tests/registre.md) |
| Savoir ce qui est retenu ou écarté | [Décisions](decisions/README.md), [alternatives](decisions/ecartes.md), [choix ouverts](decisions/a-trancher.md) |
| Vérifier que les anciens documents peuvent disparaître | [Couverture et retrait](migration-docs/README.md), [table de correspondance](migration-docs/couverture.md) |

## Organisation de la lecture

Les chapitres de domaine expliquent le mécanisme et ses usages. Les pages de référence conservent les contrats détaillés, exemples, bornes et commandes. Les spécifications de cible gardent leur statut de conception ; elles ne deviennent pas une description du code par leur présence dans la V3.

Les pièces justificatives et les instantanés de sources sont rangés dans `preuves/`. Ces pièces datées permettent d’auditer une affirmation ; elles n’imposent pas de lire plusieurs variantes contradictoires pour comprendre la cible. Le [registre des décisions](decisions/README.md) décrit leur filiation.

## Lire les statuts

Trois questions se lisent séparément :

1. **Choix** : validé explicitement, proposé, remplacé, écarté ou encore à trancher.
2. **Réalisation** : dans le produit, partiel, prototype autonome ou non implémenté.
3. **Preuve** : lecture de code, test unitaire, simulation, processus locaux, trafic observé ou qualification matérielle.

Un test vert de prototype ne rend pas une proposition livrée. Une interface accessible ne prouve pas qu’un appareil physique a obéi. Une observation de trafic ne vaut pas essai de panne WAN.

## Maintenir cette édition

Modifier les fichiers Markdown puis lancer la [construction et la vérification](MAINTENANCE.md). Le HTML est généré depuis ces mêmes pages. Les sources historiques exactes sont archivées et leurs empreintes sont conservées ; elles ne sont pas réécrites pour les faire correspondre aux conclusions nouvelles.

Les tests métier et les essais matériels ne sont pas relancés par la construction documentaire. Les résultats cités restent datés. Les contrôles effectués spécifiquement pour la V3 sont consignés dans [VERIFICATION.md](VERIFICATION.md).
