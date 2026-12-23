# État du produit et cible retenue

La base V3 est le commit `46465bf` du 28 octobre 2026. Les études de conception ont leur propre date et leur propre base de code. Le statut d’une brique se déduit de sa réalisation et de ses preuves, pas du numéro le plus élevé dans le titre d’un document.

La restructuration du 28 octobre range désormais le code dans `engine/`, `modules/`, `plugins/`, `apps/`, `shared/`, `clients/`, `agents/`, `tests/`, `deploy/` et `examples/`. Les 60 noms de paquets Cargo sont conservés. Voir [organisation du dépôt](../../STRUCTURE.md), [clients](../../clients/README.md), [tests](../../tests/README.md), [plugins](../../plugins/README.md) et [sources des plugins](../../plugins/sources.json). `plugins/klipper` contient `moli-moonraker` ; `plugins/moonraker` est un profil distinct. Le client Expo commun est dans `clients/shared/mobile`, avec ses lanceurs iOS et Android ; les autres plateformes recensées sont des destinations à développer. Le déplacement des modules n’ajoute pas un fonctionnement distribué au serveur de production.

## Ce qui est présent dans le produit

Le binaire `moli-os` charge des pilotes, un Hub en mémoire, une API REST/SSE/MCP, le dashboard, l’assistant et les briques métier. Le Hub possède le modèle vivant, la garde, le journal et le routage des commandes. Son flux courant utilise toujours un bus Tokio `broadcast`. Le courtier MQTT central et le découpage complet des modules sont une cible étudiée et prototypée.

Le stockage branché au démarrage reste `moli-history` et `moli-energy`, sur SQLite par défaut. Depuis le 22 décembre 2026, `[storage] hot_backend = "turso"` les branche ensemble sur `moli.db` ; ce choix explicite demande un binaire [construit avec ce moteur](exploitation/operations.md#construire-limage), vaut pour une maison sans historique antérieur et garde des [limites](reference/historique-energie.md#limites-du-récent-turso). La présence d’un contrat D13, d’un service d’archive ou d’un banc Turso n’établit pas que tous les chemins de production ont basculé sur une base unique. Voir les [preuves d’architecture actuelle](architecture/existant.md) et le [contrat de stockage](architecture/stockage-archive.md).

Les sélections enum codées sont présentes dans le vocabulaire et certains chemins de conversion. Elles gardent une référence de catalogue et une version ; un code n’est pas une mesure numérique. Les anciens pilotes textuels restent compatibles. Voir [énumérations](architecture/enumerations.md) et [cœur](reference/coeur.md).

## Les jalons récents

| Domaine | Réalisation constatée | Portée de preuve | Limite principale |
| --- | --- | --- | --- |
| Pont HA↔Moli | Crates `moli-home-assistant` et `moli-migration`, garde par génération, routes API et compagnon HA | 487 tests Rust, 22 tests Python purs, 5 contrats avec Home Assistant 2026.10.4, consignés le 28 octobre | Neutralisation réelle du writer HA et transfert des automatismes non livrés |
| Haute disponibilité entre maisons | POC Rust autonome, actif chez soi et passif pour l’autre | Campagnes de processus et de pont local ; quatre défauts réseau locaux qualifiés le 27 octobre | Déploiement et panne WAN réelle non qualifiés |
| MQTT et passerelle web | POC Rust, descriptions RAM ou disque, canaux typés, états et interface | Tests, observations MQTT, bancs de charge et instantanés mémoire | Parité des workflows et raccordement de certaines actions incomplets |
| Modules | POC fusionné, par groupes ou isolé ; premier chemin audio muet | Mesures par processus et commandes simulées | Pas un lecteur audio physique de production |
| Mémoire, ordres, droits, temps | Bancs autonomes et spécifications détaillées | Layouts, scénarios, tests et mutations datés | Portage complet et budgets du produit intégré non démontrés |

Les [résultats bruts](tests/README.md) priment sur une formulation synthétique qui oublierait ces limites.

## La cible cohérente

Le Hub possède l’état officiel et autorise les ordres ; un courtier MQTT embarqué transporte les messages. Les modules traduisent les protocoles ; ils n’accordent pas d’autorité humaine. Les valeurs, les ordres et la progression des automatismes ont des responsabilités et des mémoires distinctes.

Les lectures fréquentes utilisent des références compactes résolues et contrôlées. Une référence de place n’est pas une identité durable. Retrait, remplacement et reprise doivent vérifier les générations et l’incarnation du registre. Les durées suivent le monotone ; calendrier et échanges entre machines ont une représentation murale explicite.

La continuité recopie les sorties de l’actif avec leurs instants d’origine. Le pont détecte les trous, reprend un suffixe ou un instantané. Une panne réseau n’autorise jamais deux écrivains. Le journal d’export historique et un éventuel journal de réplication du présent sont des objets différents : écarter le second n’écarte pas le premier.

Les réflexes restent déterministes. Les propositions de démarches asynchrones produisent des résultats bornés et sous mandat ; elles ne constituent pas une autorisation générale d’utiliser un LLM dans le chemin d’une commande.

## Ce que cette édition ne déclare pas prouvé

- Une reprise WAN sur deux hôtes réels après partition.
- La neutralisation automatique fiable d’une intégration HA réelle avant bascule.
- La réécriture et la migration des automatismes, scènes et scripts HA.
- Une position physique de volet RTS sans retour matériel.
- Le respect du budget du cœur intégré par addition de microbancs.
- Une limite mémoire système stricte à partir d’un watchdog RSS échantillonné.
- L’exécution de tous les scénarios de charge quand le rapport signale une parité incomplète.

## Ordre de poursuite

Fermer les contrats et limites ouverts, porter une tranche complète, tester sa révocation jusqu’à l’émission, qualifier la reprise et les sauvegardes, puis mesurer l’ensemble à périmètre fonctionnel explicite. Les [choix ouverts](decisions/a-trancher.md) restent attribués ; la V3 ne tranche pas une décision de produit à la place du propriétaire.
