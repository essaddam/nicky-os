# Rapport : ha multimaison

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

<a id="pont-local-qualifie"></a>

## Pannes qualifiées entre deux instances sur le Mac

**Quatre cas réussis sur deux processus autonomes et deux courtiers locaux :** fermeture TCP8s, silence3s avec les mêmes connexions, arrêt du seul flux B→A8s et silence120s. Les primaires restent actifs chez eux ; leurs copies convergent sans gel après retour du pont. Reprise longue par un instantané de chaque maison ; zéro commande physique. [Résultats, mesures mémoire/CPU et preuves de la campagne demandée](../../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local.html).

## Le scénario principal

| Serveur | Maison A | Maison B |
| --- | --- | --- |
| Dans A | Actif | Passif |
| Dans B | Passif | Actif |

L’interface affiche cette matrice, un sélecteur A/B et les copies, séquences, époques et mesures de chaque serveur. Le POC principal possède aussi son sélecteur de maison et un onglet **Continuité**. Les paramètres proposent aucune copie, un secours local, un secours cloud, local+cloud ou les secours croisés ; le JSON avancé autorise plusieurs dispositions.

Le service HA est un module expérimental séparé, exposé en loopback sur1416 puis sous `/ha/` par la passerelle1414. Son état rejoint le MQTT virtuel dans `moli-probe/ha/config` et `moli-probe/ha/state`. Le petit master reste séparé du code HA et du métier.

## Deux sources vérifiées, deux périmètres

Les deux HA ont été consultés en lecture seule. Les registres vivants déclaraient1859 et1537entités. Une connexion MQTT native a été authentifiée sur chacun, avec abonnement aux états HA pendant quatre secondes, sans PUBLISH ni commande physique.

| Source | Connexion | Messages | Retained | Messages vivants observés | Octets utiles |
| --- | --- | --- | --- | --- | --- |
| A | Acceptée | 7151 | 7122 | 29 | 913759 |
| B | Acceptée | 5589 | 5589 | 0 | 347462 |

Zéro message vivant pendant quatre secondes ne prouve ni panne ni absence de fraîcheur. Les identifiants et mots de passe sont restés sur chaque HA ; seuls des compteurs sont enregistrés.

Les essais de crash utilisent les **deux structures exportées puis anonymisées**, en passant par la vraie projection du pont. Leurs effectifs peuvent différer de l’inventaire vivant, notamment à cause de la date de capture, des entités désactivées et des canaux admissibles. Ils ne sont pas présentés comme une réplique vivante des HA.

| Rejeu | Entités du registre | Appareils projetés | Points | Instantané |
| --- | --- | --- | --- | --- |
| house-a | 1830 | 289 | 1606 | 2,00 Mio |
| house-b | 1524 | 200 | 1463 | 1,84 Mio |

## Ce qui a été testé

**Campagne initiale : dix scénarios de processus réussis,48tests Rust et7tests d’interface HA**, avec formatage et Clippy stricts. Une partie des tests Rust réutilise les contrats du broker existant. Les contrôles du POC principal, du proxy et des traductions sont documentés dans les preuves.

- Coupure WAN logique : A continue pour A et B pour B ; seules les copies croisées prennent du retard.

- Rétablissement : reprise par la file de deltas, ou instantané complet lorsque le retard dépasse seize deltas, ou lors du retour d’un processus sans copie.

- Arrêt de A puis de B : la maison voisine continue ; son serveur conserve les deux copies et peut être promu pour l’autre maison.

- Ancien actif : jeton périmé rejeté ; nouvelle incarnation et époque nécessaires au retour.

- Secours local automatique, cloud manuel, deux passifs et absence de passif.

- Pause de calcul de3,5secondes : les baux sains restent renouvelés. Cet essai échouait avec le coordinateur sur un seul thread ; il passe avec les tâches de réseau/bail séparées du calcul.

| Cas | Résultat | Nœuds dans la vue | Allocations vivantes des nœuds | Somme RSS observée des nœuds |
| --- | --- | --- | --- | --- |
| cross_initial | PASS | 2 | 28,99 Mio | 73,50 Mio |
| coordinator_compute_pause | PASS | 2 | 28,99 Mio | 67,48 Mio |
| wan_partition_independent_houses | PASS | 2 | 28,99 Mio | 48,27 Mio |
| wan_recovery_and_stale_candidate_refused | PASS | 2 | 28,99 Mio | 87,83 Mio |
| node_a_failure_cloud_only_takeover_and_fencing | PASS | 2 | 14,49 Mio | 44,98 Mio |
| node_b_failure_house_a_continues | PASS | 2 | 14,49 Mio | 45,39 Mio |
| none | PASS | 2 | 14,61 Mio | 62,77 Mio |
| local | PASS | 4 | 21,55 Mio | 87,88 Mio |
| cloud | PASS | 4 | 29,23 Mio | 108,59 Mio |
| local-cloud | PASS | 6 | 43,85 Mio | 137,58 Mio |

Mesures ponctuelles en debug, incluant copies JSON et ressources communes de chaque nœud ; nœud arrêté compté sans mémoire. Les étapes ne sont pas des fenêtres strictement comparables. La somme RSS n’est pas une somme de pages uniques et le coût des processus ps de mesure est exclu. Le coordinateur/générateur, le broker embarqué et le serveur1414 ne sont pas inclus dans ces colonnes.

Dans l’état croisé initial, chaque nœud conserve deux documents de maison : environ14,5Mio d’allocations vivantes par nœud sur cette représentation. Le cas sans copie conserve environ7,7 et6,9Mio, chacun pour sa propre maison. Ces chiffres illustrent le prix du doublage ; ils ne sont pas les coûts du layout compact du cœur ni une prévision de RSS de production.

## Règles de reprise

Un bail et une époque sont propres à chaque maison. La promotion exige une copie non vide, la bonne époque, la bonne séquence et la même empreinte. Une pause de réponse n’est pas une preuve de mort : le fencing du banc est l’arrêt et la récolte d’un processus qu’il détient. Sans témoin, cette preuve est indispensable.

Les copies reprennent les sorties et leurs horodatages ; aucun journal de réplication n’est écrit sur disque. File RAM :256deltas/1Mio maximum. Instantanés :8Mio par maison, application atomique après contrôleSHA-256 ; morceaux de2048octets, messagesMQTT≤4096octets. La file de reçus d’effets est bornée sans éviction silencieuse et survit à une promotion dans la session de test.

Une reprise distante conserve la lecture de toute la maison mais reçoit seulement la portée cloud, sur geste humain. Les radios et le réseau local ne deviennent pas disponibles parce qu’un rôle change. Les workflows et effets du banc sont factices : **zéro ordre physique**.

<a id="perte-connexion-tcp"></a>

## Ajout : perte de connexion TCP entre les copies

Cette campagne coupe un vrai relais TCP de réplication en loopback, puis laisse les sockets ouvertes en bloquant tous les octets dans les deux sens. Le contrôle des maisons primaires et le témoin central du banc restent accessibles. Aucun flag d’isolation logique d’Engine n’est utilisé.

| Défaut | Résultat | Durée totale | Progression locale | Octets après stabilisation | Flux TCP pendant défaut | Reconnexion | Retour copies identiques |
| --- | --- | --- | --- | --- | --- | --- | --- |
| TCP fermé | PASS | 6.19 s | 6 pas par maison | 0 | 0 | 215 ms | 2616 ms |
| TCP ouvert, silencieux | PASS | 6.45 s | 7 pas par maison | 0 | 2 | 324 ms | 3052 ms |

Dans les deux cas, A reste actif pour A et B pour B ; chaque primaire avance et ses effets factices sont admis. Les copies croisées restent au rang et à l’empreinte précédents. Les demandes de mutation distante expirent et leur promotion est refusée. Une connexion TCP encore ouverte ne prouve donc pas la fraîcheur de la copie.

Au retour, une nouvelle génération de connexion MQTT est exigée pour chaque nœud. Les deux copies rejoignent le rang courant avec la même empreinte. Un compteur indépendant des documents, conservé pendant les instantanés et vérifié après récupération, confirme qu’aucune sonde ayant expiré n’a été appliquée brièvement puis masquée.

Le mode de transport antérieur est aussi vérifié par un test de compatibilité. La suite de cette campagne locale comptait59tests Rust, dont les contrats de broker réutilisés. Pour sortir du silence TCP, le relais ferme volontairement les anciennes sockets et jette leurs octets en attente. La variante autonome à deux courtiers a ensuite qualifié un silence bref avec reprise sur les mêmes connexions ; voir la campagne locale ci-dessus. Les durées sont celles de ce banc local en debug, pas des RTO entre deux sites réels.

[Résultats TCP](../../preuves/documents/proposition/analyse/v6/ha-multimaison-tcp.json) · [Protocole et critères](../../preuves/documents/proposition/analyse/v6/ha-multimaison-tcp-protocole.md) · [Preuves courantes](../../preuves/documents/proposition/analyse/v6/ha-multimaison-tcp-preuves.json) · [Rapport avant cet ajout](../../preuves/documents/proposition/analyse/v6/ha-multimaison-avant-test-tcp.html).

<a id="qualification-wan"></a>

## Contrôle interhôtes antérieur

**Constat historique, hors du périmètre local précisé ensuite.** Sur le réseau réel, le Mac obtient des échos des deux hôtes, mais les connexions directes A → B et B → A expirent sur le port du banc. Le transfert des fichiers échoue aussi. Le mode autonome est préparé et ses contrôles locaux passent ; les pertes temporaires et prolongées entre maisons restent non prouvées. [Mesures, essais prévus, limites et accès nécessaires](../../preuves/documents/proposition/analyse/v6/ha-multimaison-wan.html).

## Ce qui reste à qualifier

Ce sont de vrais processus locaux et un vrai transport MQTT de test, avec un témoin central dans le coordinateur. Ils ne prouvent pas le consensus distribué ni la survie à la perte de ce coordinateur. Le déploiement sur plusieurs machines, le VPN/TLS, les horloges indépendantes, le stockage de reprise, le coffre, la garde et les exécuteurs de production restent distincts. Aucun HA n’a été arrêté pour simuler une panne.

L’interface de simulation expose les deux maisons et les contrôles du banc. Les canaux physiques vivants continuent à relever de la passerelle existante. La réception réelle par WebSocket authentifié a confirmé les deux maisons et leurs dix-sept pièces respectives ; les effectifs publiés et ceux des structures brutes sont distingués dans les preuves, sans revendiquer une parité physique exhaustive. [Configuration, protocole et reproduction](../../../../tests/experiments/ha-multihome-poc/README.md).
