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

Le [contrat D13](stockage-archive.md) organise une cible de stockage différente. Les mesures de Turso ou de Parquet sont des preuves de leurs bancs ; elles ne constituent pas, seules, la preuve d’un raccordement complet à `serve`.

## Pont HA et migration

[`moli-home-assistant`](../../../plugins/home-assistant/src/lib.rs) traduit catalogue, états et commandes ; [`moli-migration`](../../../modules/migration/moli-migration/src/lib.rs) conserve les correspondances et les phases durables. Les [routes HA](../../../modules/api/moli-api/src/home_assistant.rs) exigent les preuves de session prévues pour les mutations.

Ce jalon est qualifié en simulation. Le compagnon n’émet pas une preuve de quiescence sur la simple intention de couper HA : sans observateur fiable, la bascule reste fermée. Voir [migration HA](../domaines/migration-ha.md).

## Ce qui reste une cible

Le courtier central comme unique transport des valeurs, les fiches compactes généralisées, les droits nominatifs complets, la réplication du moteur et la migration des workflows ne sont pas déduits de la présence de prototypes sous `tests/experiments/`. La [synthèse](../synthese.md) situe les jalons et le [registre des preuves](../tests/registre.md) fournit leur portée.
