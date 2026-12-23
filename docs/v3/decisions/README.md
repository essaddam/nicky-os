# Décisions, filiation et statut

Une décision explicite du propriétaire, un arbitrage éditorial, une recommandation et un résultat de test ont des autorités différentes. La V3 conserve cette attribution. « Retenu dans une étude » ne signifie pas « validé pour production ».

## Registre transversal

| Repère V3 | Choix et raison | Statut de réalisation | Contrat ou preuve |
| --- | --- | --- | --- |
| D-V3-01 | Moteur déterministe ; l’IA crée, explique et propose. Les commandes restent sous contrôle du Hub | Invariant du produit ; les démarches plus riches restent une cible | [Cœur](../reference/coeur.md), [assistant](../reference/moli.md) |
| D-V3-02 | Identité stable distincte du nom, de la pièce, de l’adresse et de la place mémoire | Identités métier présentes ; références compactes étendues prototypées | [Mémoire](../architecture/memoire-temps.md), [cycle équipement](../architecture/cycle-equipements.md) |
| D-V3-03 | Hub propriétaire de la valeur officielle, courtier comme transport ; seul le Hub autorise les commandes | Bus local livré ; courtier central cible V7 | [MQTT](../architecture/mqtt-modules.md), [existant](../architecture/existant.md) |
| D-V3-04 | Accès fréquent par référence résolue, avec génération et incarnation ; pas de copie de valeur pour un simple alias | Bancs de mémoire, alias et catalogue | [Études](../etudes/README.md), [reproduction](../tests/reproduction.md) |
| D-V3-05 | Deux horloges : monotone pour les durées, murale pour calendrier et transport entre machines | Contrat de mémoire v2 et banc ; ne pas le déclarer généralisé | [Mémoire et temps](../architecture/memoire-temps.md) |
| D-V3-06 | Cause initiale conservée ; une condition après attente lit le présent ; une étape franchie ne se rejoue pas | Choix utilisateur du 23 octobre, prototype du moteur | [Automatismes](../domaines/automatismes.md), [temps](../architecture/memoire-temps.md) |
| D-V3-07 | Alias, valeur calculée et action sont distincts ; une action momentanée n’est pas un état permanent | Conception et bancs ; raccords selon pilote | [Entités, valeurs et actions](../etudes/consolidation-entites-valeurs-actions-v1.md) |
| D-V3-08 | Code enum séparé des nombres et de son libellé ; référence et version de catalogue obligatoires | Types livrés et chemins MQTT ciblés | [Énumérations](../architecture/enumerations.md), [cœur](../reference/coeur.md) |
| D-V3-09 | Commande bornée, permis vivant et issue honnête ; pas de rejeu aveugle après une émission ambiguë | Permis et garde livrés ; catalogue d’ordres étendu en cible | [Pilotes](../reference/pilotes.md), [ordres](../architecture/ordres-droits.md) |
| D-V3-10 | Trois identités proposées : principal de connexion, personne avec sa preuve, mandat d’automatisme | Analyse ordres v3 non validée globalement ; choix particuliers attribués dans le contrat | [Ordres et droits](../architecture/ordres-droits.md) |
| D-V3-11 | Répliquer les sorties de l’actif avec leurs instants, pas recalculer le présent à partir de ses entrées | Contrat HA v2 et POC autonome | [Réplication](../architecture/replication.md), [preuves locales](../tests/continuite.md) |
| D-V3-12 | Pas de journal disque de réplication du présent ; suffixe RAM, pair et instantané. Le journal durable d’export historique reste distinct | Choix du 23 octobre et contrats de consolidation ; portage à qualifier | [Réplication](../architecture/replication.md), [stockage](../architecture/stockage-archive.md) |
| D-V3-13 | Secours distant : copie, alerte et reprise cloud sur geste humain, jamais prise de contrôle spontanée des radios | Choix rapporté, POC ; pas de qualification WAN réelle | [Continuité](../domaines/continuite.md), [pannes](../tests/continuite.md) |
| D-V3-14 | D13 : récent sur Turso, archive Rust en Parquet, contrat réseau borné ; DuckDB optionnel hors cœur | Décision d’architecture, bancs ; récent Turso raccordé en choix explicite et en option de construction, SQLite par défaut ; migration, lecture unifiée et bascule non faites | [Stockage](../architecture/stockage-archive.md), [D13](../tests/stockage-d13.md), [limites](../reference/historique-energie.md#limites-du-récent-turso) |
| D-V3-15 | Retrait distinct d’une panne ; réemploi de place avec nouvelle génération sans réattribuer le numéro complet | Proposition et bancs de nettoyage | [Cycle des équipements](../architecture/cycle-equipements.md) |
| D-V3-16 | Profils et modes expliqués par une pile bornée de raisons ; préserver le geste humain | Proposition consolidée | [Modes](../architecture/modes.md), [domaine](../domaines/modes.md) |
| D-V3-17 | Les mesures de mémoire précisent allocations, RSS, processus, build et périmètre ; pas d’addition trompeuse des microbancs | Méthode appliquée aux reçus et rapports | [Performance](../tests/performance.md) |
| D-V3-18 | Migration HA : un seul écrivain et une génération croissante ; quiescence prouvée avant ouverture native | Premier lot simulé livré, observateur réel absent | [Migration HA](../domaines/migration-ha.md) |
| D-V3-19 | Contrat MQTT V7 v1 : un sujet par module `moli/v1/<famille>/<id>`, QoS 0, aucun retenu ; pertes détectées par un rang par module, des témoins et l'époque du Hub, puis resynchronisation ; état servi au seul demandeur ; `evt/`, `avail/`, `sys/` ajoutés, `control/` normatif. Décision du propriétaire du 13 novembre 2026 sur le fond | Contrat décidé ; code V7 non compilé, écarts E1–E16 attribués à #144–#148 | [Contrat MQTT v1](contrat-mqtt-v7-v1.md), [MQTT](../architecture/mqtt-modules.md) |

## Ordre des documents de conception

Les familles remplacées explicitement sont : isolation/runtime V1→V7 ; stockage V1→V3 ; mémoire V1→V2 ; haute disponibilité V1→V2 ; ordres V1→V3. Les études ultérieures de catalogue, d’alias, de schémas mémoire, d’actions et les essais du POC ajoutent leurs propres résultats. Un nouveau banc ne remplace une décision précédente que lorsqu’un texte l’indique ; son numéro de version ne suffit pas.

La consolidation du 24 octobre ajoute des arbitrages communs. Ceux-ci sont identifiés comme arbitrages de revue dans les chapitres de domaine et restent consultables dans les pièces de provenance. Les décisions V3 ci-dessus sont des repères de lecture, pas de nouvelles approbations du propriétaire. D-V3-19 fait exception : son fond est une décision explicite du propriétaire, et ses règles de détail sont des arbitrages de conception attribués dans la page de la décision.

Les [alternatives écartées](ecartes.md) conservent le motif et le périmètre. Les [questions ouvertes](a-trancher.md) indiquent ce qui empêche de conclure ou de livrer.
