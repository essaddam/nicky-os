# Registre des reçus et des identifiants de preuve

Les identifiants d’origine sont conservés. Les repères P01…, M01… ou ceux des campagnes doivent toujours être accompagnés de leur fichier. Une ligne de registre donne accès au reçu complet ; elle ne remplace ni son protocole ni ses restrictions.

<a id="preuve-a30fc78d980f"></a>

## proposition/analyse/orientations-v4/affirmations.json

[Reçu complet](<../preuves/documents/proposition/analyse/orientations-v4/affirmations.json>) · SHA-256 original `d6129c6ebe9109190ec1b02c964086afad4228ae074d26d622b30062ef833149`

### `M01`

Alias sans copie de valeur

**status** : À conserver

**assessment** : Correspond à la demande et au banc V3 : source96 et lien32. Cela ne supprime pas index, identité ou notifications.

**evidence** : V3, 17 tests et 150 essais

### `M02`

Un résultat calculé a sa propre valeur

**status** : À conserver

**assessment** : Une ligne96 par résultat distinct ; ses vues peuvent ensuite partager ce résultat.

**evidence** : V3 et computed_hub.rs

### `M03`

Un indice coûte4 o, un pointeur8 o

**status** : Vrai sous conditions

**assessment** : u32=4, pointeur64bits=8. La paire appareil:u32/position:u16 occupe8 o avec padding ; le lien complet V3 coûte32 o.

**evidence** : Nouveau test de layout

### `M04`

Exemple de16 f64 par appareil

**status** : Illustratif seulement

**assessment** : Le chat pose une hypothèse pour expliquer l’indexation ; ne pas en faire un schéma universel. Bool/Int/Text/Null et composites restent nécessaires.

**evidence** : moli-core Value/Kind et inventaireHA

### `M05`

Les indices permettent O(1) sans allocation à la lecture

**status** : Confirmé sur chemin ciblé

**assessment** : Un accès déjà résolu ne parcourt pas le graphe ; chargement, validation, index et invalidation gardent leur propre coût.

**evidence** : Banc V3 et Vec Rust

### `M06`

Zéro HashMap au runtime

**status** : À reformuler

**assessment** : Éviter le hachage sur les lectures fréquentes est pertinent. Configuration, recherche externe et reconstructions peuvent garder un annuaire.

**evidence** : V3 : cache handle, index global encore présent

### `M07`

Les liens sont résolus définitivement

**status** : À corriger

**assessment** : Retrait, nouvelle unité, nouveau schéma, redémarrage et réemploi de slot exigent révalidation/époque.

**evidence** : V3 : tests de génération ; calculs existants

### `M08`

CSR compact pour un graphe surtout consulté

**status** : Pertinent sous ce profil

**assessment** : Le chat nuance déjà le choix selon les modifications. Les reconstructions gardent un coût ; un gain de cache n’est pas une loi universelle.

**evidence** : Dimensions vérifiées ; choix selon profil

### `M09`

Somme et moyenne incrémentales

**status** : Utile sous conditions

**assessment** : L’idée est valable, mais il faut traiter invalidité, retraits, unités et dérive flottante. Min/max ne se maintiennent pas par une simple différence.

**evidence** : Contre-exemples V4 ; AggregateOp actuel

### `M10`

Un cycle de50 ms est décidé

**status** : Non validé

**assessment** : L’utilisateur demande d’éviter les tempêtes ;50 ms est un exemple de l’assistant, sans budget de latence accepté.

**evidence** : Distinction des auteurs M7/M8

### `M11`

Dédupliquer la publication de l’état calculé

**status** : Piste pertinente à borner

**assessment** : Le chat vise les résultats calculés ; cela ne remplace pas le traitement des renouvellements de fraîcheur, qualité, disponibilité et occurrences.

**evidence** : docs calculs et durees

### `M12`

Échéances de calcul même sans nouveau message

**status** : À expliciter

**assessment** : Une échéance peut changer la moyenne sans nouvelle mesure ; les délais sont des entrées du moteur. Ce n’est pas une affirmation fausse attribuée au chat.

**evidence** : Test V4 de péremption ; moteur courant

### `T01`

20 o de charge → WS22/26 et MQTT28/29

**status** : Confirmé dans ce cas

**assessment** : TopicUTF-8 de4 o, PUBLISH QoS0, sans propriétésMQTT5, compression, TCP/IP/TLS ni handshake.

**evidence** : RFC6455 et OASIS ; calcul automatique

### `T02`

Le JSON de l’exemple fait64 o

**status** : Confirmé dans ce cas

**assessment** : Comptage exact UTF-8 du littéral fourni ; ni tous les états domotiques ni un budget universel.

**evidence** : Calcul automatique :64 octets

### `T03`

WebSocket consomme14/64 Kio par connexion

**status** : Propre à une bibliothèque

**assessment** : Ces chiffres concernent Python websockets asyncio selon compression. Ce ne sont pas les coûts du serveur Rust.

**evidence** : Documentation primaire websockets

### `T04`

Classement CPU/RAM des transports

**status** : Ne pas extrapoler

**assessment** : Le chat donne plusieurs limites de portée. Connexions, fan-out, TLS et files exigent un banc de cette implémentation.

**evidence** : Banc complet non fourni dans les chats

### `T05`

Gros historiques possibles, avec bornes

**status** : Confirmé comme possibilité

**assessment** : Pas d’interdiction générale ; mémoire et quotas restent à gérer. HTTP progressif ou pages restent des choix d’interface.

**evidence** : OASIS/RFC ; D13 conserve archive séparée

### `T06`

Blocs de16–64 Kio

**status** : Suggestion, pas norme

**assessment** : Le chat les propose comme réglage. Leur valeur doit être mesurée, pas présentée comme une limite du protocole.

**evidence** : Spécifications et contrat archive Moli

### `T07`

QoS2 ne remplace pas l’idempotence applicative

**status** : Distinction correcte

**assessment** : Le chat le précise déjà : la livraison protocolaire ne forme pas une transaction appareil/brokers. Reçus et issues inconnues restent nécessaires.

**evidence** : OASIS et contrats de commandes Moli

### `T08`

Retained est un dernier message par topic

**status** : Limite à conserver

**assessment** : Ni journal complet ni instantané multi-points atomique. Ne pas interpréter un ancien ordre retenu comme une nouvelle intention.

**evidence** : OASIS MQTT

### `T09`

Pont MQTT distinct d’un cluster HA

**status** : Distinction correcte

**assessment** : Un pont transporte ; autorité unique, fencing et reprise de sessions/ordres exigent des garanties séparées.

**evidence** : API rumqttd et analyses HA du dépôt

### `T10`

Pont fiable, sans rejeu : objectif à préciser

**status** : Ambiguïté ouverte

**assessment** : L’utilisateur n’affirme pas qu’absence de rejeu signifie absence de pertes. Distinguer doublons, reprise d’état et commandes volontairement non rejouables.

**evidence** : Contrats hub/ordres et archiveD13

### `T11`

HA peut envoyer initial puis deltas

**status** : Confirmé pour cette API

**assessment** : subscribe_entities envoie les changements compacts ; subscribe_events et une autre application n’ont pas forcément ce format.

**evidence** : Documentation officielle HA et RFC

### `T12`

MQTT ne fixe pas un modèle domotique commun

**status** : Distinction correcte

**assessment** : Le chat distingue les conventions. Les payloads applicatifs doivent être adaptés au catalogue canonique.

**evidence** : OASIS payload agnostique ; profils/pilotes Moli

### `T13`

Convertisseurs avant publication

**status** : Contrat à préciser

**assessment** : Piste utile : préserver type, unité, identité, dates et contrôle de la cible réelle. Ce n’est pas une simple substitution de noms.

**evidence** : PointSpec, hub et V3

### `R01`

Plusieurs réseaux Zigbee peuvent coexister

**status** : Confirmé

**assessment** : Le chat répond correctement. Chaque appareil rejoint un réseau ; deux coordinateurs et un bridge ne créent pas un secours transparent.

**evidence** : FAQ Zigbee2MQTT

### `R02`

Redondance de Border Routers Thread

**status** : Confirmé pour le routage

**assessment** : Ne pas étendre cette garantie à toutes les applications, données ou commandes.

**evidence** : Documentation primaire Silicon Labs

### `R03`

Les références produit garantissent autonomie/compatibilité

**status** : Non qualifié ici

**assessment** : Les achats et migrations se vérifient par modèle/firmware ; aucune recommandation d’achat n’est déduite de ce corpus.

**evidence** : Hors périmètre des preuves mémoire

### `D01`

Le résumé de l’export énumère des décisions approuvées

**status** : Non

**assessment** : Vérifier le rôle et le texte des messages : des suggestions sont résumées comme décisions, et le corpus est partiel.

**evidence** : 43 marqueurs lus,23 utilisateurs

### `D02`

Suggestion PostgreSQL/InfluxDB

**status** : Piste générique non adoptée

**assessment** : La suggestion ne remplace pas D13 Turso/Parquet ni les garanties de reprise déjà documentées.

**evidence** : docs ARCHITECTURE D13

### `O01`

Familles/maisons/étages/pièces/zones doivent rester

**status** : À préserver

**assessment** : Besoin d’organisation explicite. La hiérarchie exacte et ses règles d’accès ne sont pas déduites des réponses de ChatGPT.

**evidence** : Demande actuelle et modèle à valider

### `O02`

Plusieurs sens de zone existent déjà

**status** : À distinguer explicitement

**assessment** : Géozone people::Zone, pièce du plan, zone Hue et zone logique ne sont pas interchangeables et n’accordent aucun droit par leur seul nom.

**evidence** : people.rs, plan.rs, moli-hue/model.rs

<a id="preuve-bb4b5e278612"></a>

## proposition/analyse/orientations-v4/campagnes.json

[Reçu complet](<../preuves/documents/proposition/analyse/orientations-v4/campagnes.json>) · SHA-256 original `92537236512f3a8b38df0c43d80a0a3a4c42cb9131ea3a49e668d0ef5a31b929`

<a id="preuve-6ed8bb7bfcbd"></a>

## proposition/analyse/v6/bancs/resultats-historiques-2026-10-27.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/bancs/resultats-historiques-2026-10-27.json>) · SHA-256 original `7297ce736348eae0e9a659fcf01fbc4f25418cb7868572d478eb13d05270a8cf`

<a id="preuve-fbe893a7d80b"></a>

## proposition/analyse/v6/charge-resultats.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/charge-resultats.json>) · SHA-256 original `982ad3e10e63163a8f9c4b2aad848248a10fb5b5914d582e52d936e361028faf`

- `when_utc` : 2026-10-27T12:45:55.197625+00:00

- `physical_commands` : 0

<a id="preuve-b7b1b212015d"></a>

## proposition/analyse/v6/ha-multimaison-pont-local-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local-preuves.json>) · SHA-256 original `7580aafff5cc01b85b5a4afb7a5a0a1a9806bfd0650eca8ecc26dff15ac07820`

- `date_utc` : 2026-10-27T21:56:17.178830+00:00

- `status` : PASS

- `qualification` : two independent autonomous Rust instances and two MQTT brokers on the Mac; bridge fault simulation only

- `physical_commands` : 0

<a id="preuve-06eaf77106d2"></a>

## proposition/analyse/v6/ha-multimaison-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/ha-multimaison-preuves.json>) · SHA-256 original `dde54e05b1d80a854d0065f9e9122fcd557b8a927deb956b7d399dba905ebfbc`

- `date_utc` : 2026-10-27T19:39:09.657871+00:00

- `scope` : optional per-house active/passive process POC; local processes and MQTT; no deployment to HA hosts

- `base_commit` : 077aebb6ca558897e954555a0ad4cf05912a4b23

<a id="preuve-400ebda00f45"></a>

## proposition/analyse/v6/ha-multimaison-resultats.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/ha-multimaison-resultats.json>) · SHA-256 original `e89b02557d12e27b05677afb14f952a6f941b6856b6c23676a2338dddca1d0fe`

- `date_utc` : 2026-10-27T19:24:10.722188+00:00

- `physical_commands` : 0

<a id="preuve-ae7ff3ccea35"></a>

## proposition/analyse/v6/ha-multimaison-tcp-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/ha-multimaison-tcp-preuves.json>) · SHA-256 original `d52df17cad91f43922fad1c136656677565dc66b14d960ce284b0298f447122e`

- `date_utc` : 2026-10-27T20:38:01.765824+00:00

- `scope` : real bidirectional loopback TCP relay faults between local Rust replica processes; local control and central witness remain reachable

- `physical_commands` : 0

- `base_commit` : 077aebb6ca558897e954555a0ad4cf05912a4b23

<a id="preuve-1d1d7f8fd3a3"></a>

## proposition/analyse/v6/ha-multimaison-wan-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/ha-multimaison-wan-preuves.json>) · SHA-256 original `4e37827a517f49ddf23321817c1ab5cfb136db13927646eba9c94e2aff8a0a84`

- `date_utc` : 2026-10-27T21:06:48.661126+00:00

- `qualification` : BLOCKED_NOT_PROVEN

- `physical_commands` : 0

<a id="preuve-41d359572eb3"></a>

## proposition/analyse/v6/heap-snapshot-recu.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/heap-snapshot-recu.json>) · SHA-256 original `10b90d76bc55fe6d65e590459b888b7e0222c9809bb75d9ffab0bdd1d8cce0c9`

- `status` : captured

- `physical_commands` : 0

<a id="preuve-043f6d4cb4b4"></a>

## proposition/analyse/v6/mesures.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/mesures.json>) · SHA-256 original `79877f9a2564b024bbb6d5bf4d4b168fecbe862aa0226816e41ca1aee2e5faae`

- `recorded_date` : 2026-10-27

- `scope` : POC de passerelle web et ponts MQTT ; aucune commande physique ; données publiques agrégées uniquement

<a id="preuve-4f2654022df9"></a>

## proposition/analyse/v6/modules-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/modules-preuves.json>) · SHA-256 original `a492ae2156b30242718eee212c4e352abea49f27bc63afc8e5fd15d9d1b758a1`

- `scope` : isolated standalone module and master prototype; fixtures only; no physical command or new production startup

<a id="preuve-9e15db8729b7"></a>

## proposition/analyse/v6/modules-resultats.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/modules-resultats.json>) · SHA-256 original `8b8e7785d8db06c572e46a8b19f97949dbcc90612e9659742b3edd0f0e42ed63`

- `physical_commands` : 0

<a id="preuve-98bba6f12356"></a>

## proposition/analyse/v6/pont-ha-moli-preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/pont-ha-moli-preuves.json>) · SHA-256 original `adaf9041f8939bd810d503562723c1a0ae5736c013c3d13459aea5694d0b0ab8`

- `date_utc` : 2026-10-28T01:41:48.155137+00:00

- `status` : PASS_SIMULATED_MILESTONE

- `physical_commands` : 0

- `base_commit` : 077aebb6ca558897e954555a0ad4cf05912a4b23

<a id="preuve-48d6226f0f2f"></a>

## proposition/analyse/v6/pont-ha-moli-tests.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/pont-ha-moli-tests.json>) · SHA-256 original `29b3cdb95ad5ee78a2c0d21db3a2d31ece7dbcbeee348928549e15c6919bd48c`

- `date_utc` : 2026-10-28T01:34:58.691775+00:00

- `scope` : synthetic bridge qualification; local MQTT and local HA framework; no real house

- `status` : PASS

- `physical_commands` : 0

<a id="preuve-da02f0ef7f06"></a>

## proposition/analyse/v6/preuves.json

[Reçu complet](<../preuves/documents/proposition/analyse/v6/preuves.json>) · SHA-256 original `33edb0c27f9bdbfcc1cfec34dc15f5cb31d17259c8f0fd9699ace7ba0eba9374`

- `date` : 2026-10-27

- `implementation_base` : a83589366f67d6b8273a10ad41658d688e498fda

### `P01`

Deux entités température/humidité d’un appareil ; valeurs, unités, priorité de pièce de l’entité.

**status** : PASS

**passed** : 1

```text
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR=target/mqtt-live-probe cargo test --offline --manifest-path tools/mqtt-live-probe/Cargo.toml all_channels_keep_their_units_values_and_entity_room_override -- --test-threads=1
```

### `P02`

Vrai TCP MQTT local vers le Hub ; publications multicanaux, métriques et écho. Sources synthétiques, pas de maison commandée.

**status** : PASS

**passed** : 1

```text
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR=target/mqtt-live-probe cargo test --offline --manifest-path tools/mqtt-live-probe/Cargo.toml real_mqtt_loopback_replays_all_channels_and_publishes_metrics_with_echo -- --test-threads=1
```

### `P03`

Volet sans position inventée, portail avec ses seules options déclarées.

**status** : PASS

**passed** : 2

```text
RUSTUP_TOOLCHAIN=1.99.1 cargo test --offline -p moli-overkiz an_rts_ -j2
```

### `P04`

Payloads attendus par la box sur fixtures ; pas de livraison physique.

**status** : PASS

**passed** : 1

```text
RUSTUP_TOOLCHAIN=1.99.1 cargo test --offline -p moli-overkiz orders_are_what_the_box_expects -j2
```

### `P05`

Des tests du pool sont compilés dans plusieurs binaires ; exécutions non équivalentes à 144 contrats distincts. Pas de relance complète pour ce dossier documentaire.

**status** : RECORDED_PASS

**passed** : 144

**ignored** : 1

```text
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR=target/mqtt-live-probe cargo test --offline --manifest-path tools/mqtt-live-probe/Cargo.toml -j2
```

### `P06`

VM/statique : couleurs, brouillons, sorties séparées, cache PWA, offline, version exacte enum et code zéro. Client MQTT simulé ; aucune qualification physique.

**status** : RECORDED_PASS

**passed** : 17

```text
node --test tools/mqtt-live-probe/web-runtime/poc-controls.test.mjs
```

### `P07`

29 unitaires + 21 intégration. EnumCode, masque, schéma, allocations de validation ; Value 24 et Sample 32 sur cible mesurée.

**status** : RECORDED_PASS

**passed** : 50

```text
RUSTUP_TOOLCHAIN=1.99.1 cargo test --offline -p moli-core -j2
```

### `P08`

Runtime : trois tests enum ciblés et 28 tests d’intégration Hub, restauration/versions/observations.

**status** : RECORDED_PASS

**passed** : 31

### `P09`

Compatibilité ciblée : catégorie historique distincte, exclusion des codes des moyennes, comparaison native explicite. Pas de suite workspace complète.

**status** : RECORDED_PASS

**passed** : 82

### `P10`

Compilation et lints de tout le workspace ; ne remplace pas le garde-fou complet avant intégration.

**status** : RECORDED_PASS

```text
RUSTUP_TOOLCHAIN=1.99.1 cargo check --workspace --all-targets -j2
RUSTUP_TOOLCHAIN=1.99.1 cargo clippy --workspace --all-targets -j2 -- -D warnings
RUSTUP_TOOLCHAIN=1.99.1 cargo fmt --all -- --check
```

### `P11`

3770 clés FR/EN et zéro texte d’interface hors catalogue consignés au lot enums ; recontrôle des fichiers ajoutés au dossier dans P17.

**status** : RECORDED_PASS

```text
node scripts/i18n-check.mjs
sh scripts/leak-check.sh
```

### `P12`

20,008 s CPU/RSS local ; HA A fenêtre distincte 20 s ; 189 appareils multicanaux et formes de six titres retained. Aucun ordre physique. Pas de comparaison CPU à parité.

**status** : MEASURED

### `P13`

Snapshots privés déjà disponibles, sans réseau ni commande. 96 listes,418 choix,43 tables,8014 octets alloués demandés ;494 textes restants. Le contenu privé n’est pas joint.

**status** : MEASURED

```text
enum-audit <states-A.json> <states-B.json>
mqtt-live-probe --offline-enum-audit <states-A.json> <states-B.json>
```

### `P14`

Microbanc historique texte : source Value isolée, 5 × 50 000 opérations, allocations et timings séparés ; layout inline prototype et 17 vs 34 objets. Les nouvelles exécutions Cargo utilisent le vrai moli-core, distinctes des timings historiques.

**status** : MEASURED

### `P15`

Neuf covers, masque 11, position absente ; actions natives RTS disponibles, route HA du POC absente. Un statut closed n’est pas une preuve de retour physique.

**status** : VERIFIED_WITH_LIMITS

### `P16`

Chrome AgentsRoom : code zéro, versions arrivant après état, réordonnancement, largeur 390 px ; fixtures retirées. Tunnel public 503 Tunnel Disconnected, HTTP/WS locaux disponibles. Pas de test sur iPhone physique.

**status** : RECORDED_PASS

### `P17`

HTML local autonome vérifié dans Chrome AgentsRoom : ordinateur 1440 px et émulation mobile 390 px, navigation et absence de débordement. JSON et liens locaux contrôlés. Pas de test sur iPhone physique.

**status** : PASS

### `P18`

Parité SourceB, fraîcheur authentifiée AppleTV, commandesHAcover/heater/media, groupes métier MQTT et retours physiques. Aucun test physique autorisé/exécuté pour ce dossier.

**status** : NOT_PROVEN

### `P19`

Maximum mémoire release et charge soutenue, p95, CPUNode/Rust à corpus/client identiques, mémoire navigateur et HA B, pool texte livré.

**status** : NOT_PROVEN

### `P20`

Mini-package important le vrai Core. Contrôles courts avec et sans compteurs, textes/virtuels/disposition, Clippy -D warnings et rustfmt verts ; allocations fixture 9408/13624 reproduites. Rust 1.99.1, source synthétique, aucun accès maison. Commandes détaillées dans bancs/README.md.

**status** : PASS

```text
cargo run --release --manifest-path docs/proposition/analyse/v6/bancs/Cargo.toml -- verifier
cargo run --release --no-default-features --manifest-path docs/proposition/analyse/v6/bancs/Cargo.toml -- verifier
```

### `P21`

Préférence temperature_entity_id/humidity_entity_id constatée dans build_generics mais sans test dédié. Le test area_id vérifie seulement la pièce de l’entité. Plusieurs humidités agrégées ne sont pas un cas explicitement couvert.

**status** : NOT_PROVEN

<a id="preuve-ff9141ae6119"></a>

## proposition/migration-home-assistant-preuves.json

[Reçu complet](<../preuves/documents/proposition/migration-home-assistant-preuves.json>) · SHA-256 original `6d28c5eecc810003a463b335020841a62d8c738d445e3f90a00d4633ae9fa91c`

- `date_utc` : 2026-10-28T08:34:54.286217+00:00

- `scope` : Documentation explicative autonome ; aucune nouvelle qualification matérielle ni mesure de RAM.

- `status` : PASS

- `physical_commands` : 0

<a id="preuve-2a8a5c5a8ef0"></a>

## revue-complete/controle-construction.json

[Reçu complet](<../preuves/documents/revue-complete/controle-construction.json>) · SHA-256 original `481993b3992c916be728728d0240074ca534373d5123859fe953dd22d9c27cb4`

<a id="preuve-bb372198eba0"></a>

## revue-complete/controle-navigateur.json

[Reçu complet](<../preuves/documents/revue-complete/controle-navigateur.json>) · SHA-256 original `cbed3b86f6e98959cea0976499c7d18c3bba3e69acfd54790daa3bbc2fcac635`

- `date` : 2026-10-24T07:51:02.994Z

<a id="preuve-9da5a8dd8d79"></a>

## revue-complete/controle-statique.json

[Reçu complet](<../preuves/documents/revue-complete/controle-statique.json>) · SHA-256 original `fcaf74207e6cdd929a08fd888ba9d662b20f93c52bb2a66c393553e74ecd2ed0`
