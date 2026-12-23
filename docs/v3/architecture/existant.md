# Architecture effectivement raccordée

Cette vue décrit la base `46465bf`. Elle évite d’attribuer au produit les propriétés d’un prototype autonome. Les références ci-dessous pointent vers le dépôt conservé après retrait des anciennes docs.

## Démarrage et responsabilités

[`moli-os`](../../../apps/server/moli-os/src/main.rs) assemble le Hub, les pilotes et les services. Le manifeste [`moli-os/Cargo.toml`](../../../apps/server/moli-os/Cargo.toml) montre les dépendances effectivement utilisées. [`moli-runtime`](../../../engine/moli-runtime/src/lib.rs) expose les commandes, permis, secrets, états et supervision.

```text
Dashboard / scripts / agents
             ↓
      moli-api : routes, appelant, sessions et bornes
             ↓
      Hub : modèle, garde, commandes et journal
        ↙             ↓                  ↘
  pilotes       bus broadcast        briques métier
        ↘             ↓                  ↙
          observations et états
```

## Présent et flux

Le [Hub](../../../engine/moli-runtime/src/hub.rs) conserve l’état vivant et crée son canal `broadcast`. `subscribe_with_position()` raccorde un consommateur à une position de flux. Cette position locale sert à ordonner une reprise de lecture ; elle ne suffit pas à constituer une réplication distribuée ou un consensus.

Les [contrats du cœur](../reference/coeur.md) détaillent identités, qualité, événements, garde, journal et persistance. Les [pilotes](../reference/pilotes.md) décrivent les obligations de chaque transport.

## Commandes et garde

Le Hub valide le point et la valeur, examine la garde puis route vers son pilote propriétaire. Le [permis de commande](../../../engine/moli-runtime/src/driver.rs) reste vivant jusqu’à l’émission. L’abandon d’un appel ne permet pas de rejouer ultérieurement l’ordre après reconnexion.

L’[autorité d’écriture](../../../engine/moli-runtime/src/write_authority.rs) installée par le Hub ajoute une génération et une fermeture aux appareils gérés par la migration. La garde humaine et cette propriété d’écriture sont deux contrôles complémentaires : l’un ne remplace pas l’autre.

## Stockage raccordé

Le démarrage utilise [`moli-history`](../../../modules/history/moli-history/src/lib.rs) et [`moli-energy`](../../../modules/energy/moli-energy/src/lib.rs). Les caches d’état, fichiers métier, journal et coffre possèdent leurs propres règles. Voir [historique et énergie](../reference/historique-energie.md) et [exploitation](../exploitation/operations.md).

Les deux modules ouvrent `history.db` et `energy.db` avec SQLite, sauf si la configuration choisit `[storage] hot_backend = "turso"` : ils partagent alors `moli.db` par [`moli-storage`](../../../modules/storage/moli-storage/src/lib.rs), qui tient aussi le journal d’export et le client de l’archive. Aucune installation ne bascule sans ce choix, rien n’est migré, et l’image livrée ne contient pas ce moteur.

Le [contrat D13](stockage-archive.md) organise une cible de stockage différente. Les mesures de Turso ou de Parquet sont des preuves de leurs bancs ; elles ne constituent pas, seules, la preuve d’un raccordement complet à `serve`.

## Pont HA et migration

[`moli-home-assistant`](../../../plugins/home-assistant/src/lib.rs) traduit catalogue, états et commandes ; [`moli-migration`](../../../modules/migration/moli-migration/src/lib.rs) conserve les correspondances et les phases durables. Les [routes HA](../../../modules/api/moli-api/src/home_assistant.rs) exigent les preuves de session prévues pour les mutations.

Ce jalon est qualifié en simulation. Le compagnon n’émet pas une preuve de quiescence sur la simple intention de couper HA : sans observateur fiable, la bascule reste fermée. Voir [migration HA](../domaines/migration-ha.md).

## Ce qui reste une cible

Le courtier central comme unique transport des valeurs, les fiches compactes généralisées, les droits nominatifs complets, la réplication du moteur et la migration des workflows ne sont pas déduits de la présence de prototypes sous `tests/experiments/`. La [synthèse](../synthese.md) situe les jalons et le [registre des preuves](../tests/registre.md) fournit leur portée.

## Préparation du premier raccord V7 synthétique — 9novembre2026

Le code de la première verticale #115 est préparé dans `moli-courtier`,
`moli-modules`, `moli-master` et `moli-module-host`, avec les bords Hub/API et
le démarrage optionnel de serve. Il réutilise les modèles Ariston sur fixtures,
sans construire un client fournisseur. Trois topologies et le master séparé
sont raccordés dans les sources ; aucune compilation ou exécution ne les qualifie
encore. Les graphes de dépendances restent à résoudre sous allocation.

Le [contrat local de la tranche](../../../engine/moli-modules/README.md) précise
les capacités, les bornes, l’issue non_envoye/simulation et les témoins T01–T15
préparés. Les familles réelles, le layout compact général, les stockages et les
preuves historiques conservent leurs portes respectives. Rien ici ne vaut
livraison globale V7, migration de famille, déploiement ou qualification physique.

### Première compilation et essais synthétiques — 13 novembre 2026

Le ticket #149 lève le conflit des workspaces imbriqués de la copie `rumqttd`,
résout le verrou Cargo et obtient la compilation des trois exécutables ainsi que
Clippy strict sur tout le workspace. Les essais de topologie exécutent les modes
merged, grouped et isolated, et la perte d'un hôte isolé, sans appareil réel.

Ces contrôles portent sur le candidat partagé, pas sur une livraison globale V7.
Le garde-fou complet, le témoin d'arrêt du vrai core en image et leur relecture
sont suivis dans #149 ; les réserves de contrat et les raccords suivants conservent
leurs tickets. Ni les budgets de production, ni une migration de famille, ni une
qualification physique ne sont déduits de cette première compilation.
