# #174 — modèle d'admission exécutable, isolement et relance (livrable 2, v6.2)

**Conception écrite, sans code de production ni nouvel essai.** Auteur :
Backend Opus. v1 : affectation `asg-0mwr1gf0w-5de91934`. v2 : affectation
`asg-0mwr23uyo-100e2bcf`, 22 novembre 2026. Relecture attendue : Architecte.

Ce document répond au livrable 2 du
[plan de profil et d'admission](2026-11-16-profil-et-admission-facade-v7.md)
et aux huit points du § 6 de la revue de l'essai c729
(`~/tmp/moli-v7-147b/revue-essai-c729-20261121/AVIS.md`, SHA-256
`661cf863…`). Il reprend les décisions acquises du
[cadrage](2026-11-16-budget-et-isolement-source-v7.md), de son
[annexe v2](2026-11-16-isolement-source-v7-annexe-v2.md) et de la
[finalisation des résultats natifs v3](2026-11-16-resultats-natifs-facade-v7.md).

**Ce qui change en v2.** La relecture de la v1
(`~/tmp/moli-v7-147b/revue-conception-admission-20261122/AVIS.md`,
SHA-256 `82804775…`) est intégrée :

- les cinq classes transitoires T1–T5 (§ 1.2) ;
- R10 avancé à l'entrée de `stage` (§ 2) ;
- le rapprochement des 61 visites opaques de E2, nouvelle mesure M10 (§ 8) ;
- la correction des producteurs de `CommandError` (§ 7) ;
- deux décisions d'Architecte appliquées telles quelles : la frontière du
  compte façade (§ 0, § 1.3, § 9) et la règle de coupure indéterminée (§ 6.4) ;
- la liste de mesures révisée (§ 8).

La v1 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-20261122/`).

**v2.1** (affectation `asg-0mwr2d8zl-2588d92e`) : trois corrections de
l'avis `~/tmp/moli-v7-147b/revue-conception-admission-v2-20261122/AVIS.md`
(SHA-256 `74027e0d…`), sans autre changement : T1 réservé exactement à chaque
appel (C1, § 1.2), R13 en tête de boucle avec les frais fixes de la source
(C2, § 2), H21 classé E à condition qu'aucune macro `tracing` ne reste sur le
chemin réservé (C3, § 1.1 et § 8.2). La v2 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v2-20261122/`).

**v3** (affectation `asg-0mwr3tu7t-45f8df10`), aux conditions des avis
`revue-mesures-facade-20261122/AVIS.md` (`c849dc04…`, § 3 à § 5) et
`revue-t2-r10-20261122/AVIS.md` (`f956ef33…`) :

- les compléments P1–P4 de l'avis `8b383d39…` (§ 2, § 3.2, § 1.1) ;
- les constantes mesurées par M1–M4 (§ 1.6) ;
- R10 **E** à 3 496 octets, T2 **L** sous l'hypothèse ACL, et la borne
  analytique des échappements (§ 1.2) ;
- l'état « verrouillée : collecte non prouvée » et les résultats de M8bis
  (§ 6) ;
- la cible musl (§ 0) ;
- le calcul du minimum de la façade pour la charge de référence, en deux
  variantes, avec les leviers chiffrés à part (§ 9).

Le § 7 reste neutre. La v2.1 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v21-20261122/`).

**v4** (affectation `asg-0mwr50xmm-10cbe0a6`) : version documentaire, aux
conditions de l'avis `revue-minimum-v3-20261122/AVIS.md` (`c64a67c4…`), sans
nouvelle mesure. Elle apporte cinq changements :

- **M1** : les files et T1 deviennent provisoires. Une borne tirée de la
  charge est écrite (§ 9.1).
- **M2** : N5 compte aussi la croissance des feuilles `BTreeMap`. L'option
  « charge par conteneur » est évaluée (§ 1.5, § 9.3).
- **D1** : les décisions de l'avis M8bis
  (`revue-m8bis-20261122/AVIS.md`, `ba3787db…`) sont reprises (§ 6.3).
- Les compteurs P3 sont nommés dans N2 et N3 (§ 1.5).
- La part ferme est recalculée (§ 9.3).

Le § 7 reste neutre. La v3 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v3-20261122/`).

**v5** (affectation `asg-0mwr68im4-633f94d6`) intègre, sans nouvelle exécution :
- **la mesure sur les objets Demo réels**
  (`~/tmp/moli-v7-147b/mesures-objets-demo-20261122/`, `SHA256SUMS`
  `1a2aa5f4…`), acceptée par l'avis `revue-mesures-objets-demo-20261122/AVIS.md`
  (`1844f73e…`). Plus aucun terme provisoire tiré de E2 ;
- R10 en **E** à la charge de référence, avec une réservation R4 imbriquée en général ;
- la borne de cadence resserrée, où `behaviour()` est recopiée (§ 9.3) ;
- les deux lectures D et G, avec leur usage (§ 9.4) ;
- les reports décidés pour la v5 (avis `405d4630…`) :
  - N5 par conteneur ;
  - l'hypothèse « un pas près » ;
  - la correspondance P3 corrigée ;
- les leviers, recalculés dans les deux lectures ;
- les options pour le propriétaire (§ 9.7).

Le § 7 reste neutre. La v4 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v4-20261122/`).

**v6** (affectation `asg-0mwrea14m-26893691`) intègre, sans nouvelle exécution :
- **les décisions du propriétaire du 22 novembre** (étape 4) :
  1. objectif de consommation (lecture D) : « adapte au mieux sans perdre fonction et
     vitesse ». 1 Mio est l'objectif des **petites installations**. La maison de référence
     (vingt Demo) relève du **palier supérieur**, dont la valeur sera fixée plus tard sur
     mesure. Les leviers qui coûtent une fonction ou de la vitesse sont refusés (§ 9.6) ;
  2. plafond : **option A**, le plafond sûr de la lecture G resserrée (§ 9.7) ;
  3. `CommandError` au-delà de la place réservée : « faire au mieux sans perte de vitesse
     ni de fonctionnalités, en essayant d'optimiser la mémoire ». Le § 7 propose le
     mécanisme, à relire par l'Architecte ;
  4. relance : paliers 1 et 3 financés, hors #147, par les tickets #177 et #178 ;
     palier 2 non financé (§ 6.3) ;
- **les corrections du scellement Rust** (avis `ae5d2473…`) : le banc
  `~/tmp/moli-v7-147b/scellement-rust-v5-20261122/` (`SHA256SUMS`
  `486a549a…`) remplace les scripts `jq` comme source scellée. Cache G **248 488**, G
  **2 047 450** (actuel) et **1 772 034** (allégé) (§ 9.3, § 9.5). Le levier 2b en
  lecture G en découle (§ 9.6).

La v5 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v5-20261122/`).

**v6.1** (même affectation, version documentaire) intègre les retours de l'avis
`~/tmp/moli-v7-147b/revue-v6-20261122/AVIS.md` (`c1e37e13…`) :
- **B1** : le résultat est envoyé d'abord, le journal est écrit ensuite (§ 7.3, point 4) ;
- **B2** : forme des tranches, avec champ `&str` simple, coupe sur la longueur échappée,
  niveau `warn` (§ 7.3, point 6) ;
- **B3** : rédaction de toutes les variantes porteuses, avec ses tests (§ 7.3, point 3) ;
- **B4** : le ticket #179 devient une dépendance de **clôture** de #174 (§ 7.4, § 10) ;
- **P1 à P7** :
  - P1, P3, P4 et P5 au § 7.3 ;
  - P2 au § 7.3 : `NativeIssue` et `CommandResponse::tracked` remplacent le champ
    `pub(crate)` ;
  - P6 au § 9.6 ;
  - P7 aux § 7.4 et § 10 ;
- **M7** : les quatre conditions d'admission des événements de tranche (§ 7.4) ;
- **levier 3** : les deux précisions de l'avis (§ 9.6).

L'avis confirme les corrections Rust et le levier 2b (57 096, G avec leviers 1 302 106).
La v6 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v6-20261122/`).

**v6.2** (même affectation) intègre l'avis
`~/tmp/moli-v7-147b/revue-v61-20261122/AVIS.md` (`30fe76ea…`), et rien
d'autre :
- **R1** : l'identifiant du marqueur et des tranches est le nonce du fil, de taille fixe,
  jamais un identifiant du client (§ 7.3, point 2) ;
- **N1** : cible littérale dédiée, et directive `RUST_LOG=error,<cible>=warn` à écrire dans
  l'amendement et dans `api.md` (§ 7.3, point 6 c) ;
- **N2** : le corollaire de P1 pour M7 (§ 7.4) ;
- **N3** : la formulation de P6 (§ 9.6) ;
- **N4** : les ancrages du § 7.4 face à #179.

La v6.1 reste scellée hors dépôt
(`~/tmp/moli-v7-147b/conception-admission-v61-20261122/`).

Ce document ne fixe **aucune valeur** : ni maximum d'installation, ni plafond
local, ni défaut, ni marge, ni réserve de détail. Aucune borne, capacité,
rétention, délai ou K n'est modifié. Les ancrages `fichier:ligne` désignent
l'arbre partagé du candidat #147 (HEAD `2ba8961` plus les 184 chemins de la
passation du 21 novembre).

**Reste ouvert :**
- la valeur du palier supérieur (maison de référence), à fixer sur mesure, avec la
  réserve de détail r du § 7 ;
- la relecture du delta v6.1 par l'Architecte ;
- **#179** (journal du core sur stderr), dépendance de **clôture** de #174, pas de son
  implémentation (§ 7.4).

Le reste du modèle n'en dépend pas.

## 0. Règles de lecture et de mesure

- **Règle de mesure (AVIS du 21/11, § 6, décision 2)** : aucune durée produit
  ne se lit sur un build instrumenté. Collecte, arrêt, relance 1-2-4 s après
  collecte effective et latences viennent de binaires sans instrumentation, en
  exécutions identifiées (plan de profil § 1). Les builds instrumentés servent
  à l'attribution des allocations, jamais à une durée.
- Un **majorant** prend l'une des trois formes suivantes, et jamais le coût zéro :
  - **E**, exact par construction : taille calculée depuis une représentation
    contrôlée (type à taille fixe, capacité explicite, arithmétique `u64`
    vérifiée) ;
  - **L**, lié à sa bibliothèque : formule dépendant d'un layout privé
    (`std`, `tokio`, `serde_json`) pour une version et une cible données, à
    valider par exécution avant usage ;
  - **B**, bloquant : aucun majorant possible dans la représentation actuelle ;
    la classe doit changer de représentation ou rester refusée.
- Un pic observé, `JSON.len`, `size_of` d'un handle ou une moyenne par source
  ne sont pas des majorants.
- **Marque provisoire (v3).** Un terme du minimum (§ 9) est **provisoire**
  quand sa valeur vient d'une lecture du profil E2 sous la charge de référence,
  ou d'une représentation proposée mais non mesurée. La forme E ou L de sa
  formule est alors citée à côté. Ce n'est pas une troisième forme de
  majorant : c'est un terme en attente d'évaluation par sa formule.
- **Cible (décision (c) de l'avis `c849dc04…`).** Les constantes viennent de
  `aarch64-unknown-linux-musl`, la seule cible de l'image et la cible du
  produit. Les layouts Rust et `Layout::size()` ne dépendent pas de la libc :
  16 types sur 16 sont égaux à la référence `-Zprint-type-sizes` sur la même
  cible. Le surcoût de l'allocateur musl (taille utilisable, fragmentation)
  relève du budget physique du produit (#175), pas du compte de la façade.
- **Frontière du compte façade (décision d'Architecte, AVIS du 22/11 § 3).**
  Critère : ce qui subsisterait si ces sources étaient des modules MQTT V7
  natifs relève du socle (#175) ; ce qui disparaîtrait avec la façade relève
  du compte façade.
  - Compte façade : H1–H19, H21, T1–T5, N1–N5.
  - Socle (#175) : K1–K4 et H20, réservés une fois à leur **majorant de
    configuration** dans le compte d'installation du produit, selon la règle
    du compte unique (§ 5). Ils sont bornés par la configuration ou par des
    bornes d'objets : aucune source ne peut les faire croître par son
    comportement, l'isolement n'y perd donc rien.
  - Les autres détenteurs du socle V7 (§ 1.4) relèvent aussi de #175. Ils ne
    sont pas gratuits ; la liste évite un trou entre les deux comptes.

## 1. Inventaire des détenteurs et classes à financer

Portée : **S** = propre à une source ; **C** = commune à la façade.
Borne actuelle : celle du code, en objets ou en octets ; « aucune » signifie
qu'aucune constante ne limite la classe.

### 1.1 Détenteurs de la façade (`engine/moli-runtime/src/mqtt/legacy/`)

| # | Classe | Détenteur et producteur | Portée | Borne actuelle | Majorant en octets |
| --- | --- | --- | --- | --- | --- |
| H1 | Inventaire natif côté Ingress | `Ingress.devices` (`mod.rs:78`), `Ingress::upsert` (`mod.rs:308`, `device.clone()` l. 322) | S | `MAX_DEVICES` = 1 024 appareils (`wire.rs:10`) ; aucune borne de points ni de textes par appareil | **L** : parcours de `Device` (capacités réelles de chaque `String`/`Vec`, `Arc<str>` des clés) + nœuds `BTreeMap<DeviceId, Device>` |
| H2 | Inventaire en transit | `Event::Upsert(Device)` dans l'Inbox (`mod.rs:89`, `mod.rs:324`) | S | 16 384 événements (`QUEUE`, `mod.rs:27`) | **L** : même parcours que H1, copie distincte |
| H3 | Inventaire côté Source | `Source.devices` (`source.rs:19`), `Source::flush` (`source.rs:139-147`) | S | idem H1 | **L** : même parcours ; le Move depuis H2 transfère la charge, le remplacement libère l'ancienne version à son drop |
| H4 | Correspondances de clés | `Ingress.keys` / `Keys{native, wire}` (`keys.rs:7-10`), `Keys::encode` (`keys.rs:14`) via `Ingress::point` (`mod.rs:465`), `Source::description` (`source.rs:48`), `Ingress::stage` (`mod.rs:524`) | S | **aucune** ; jamais purgées (historique voulu) | **L** : 2 `String` par sens et par clé (capacité réelle ; chaîne encodée ≤ 4 + 60 octets si échappée) + nœuds des deux `BTreeMap` ; nombre cumulé sur la vie du plan, réservé à chaque insertion |
| H5 | Événements d'état en file | `Event::State{key, value, schema}` (`mod.rs:91-100`), `Ingress::state`/`restore`/`availability` (`mod.rs:339`, `:394`, `:454`) → `Ingress::enqueue` (`mod.rs:224`) → `Inbox::push` (`gate.rs:9`) | S | 16 384 événements | **L** : `String` de la clé + `PointSpec` cloné + `Value` (`Text(Arc<str>)` partagé avec le producteur, voir § 3) + élément `Event` dans le backing |
| H6 | Backing de l'Inbox | `VecDeque<Event>` (`gate.rs:6`) | S | 16 384 éléments | **E** (M2) : 64 (`Arc<Inbox>`) + capacité × 200 ; croissance max(4, puissance de 2 suivante) ; la capacité conservée reste chargée quand la file se vide (M2 : `Inbox::close` sur 64 libère 0). Au plafond `QUEUE`, 3 276 864 octets pour une source : la borne effective de la file devient le budget, plus `QUEUE` (avis `c849dc04…` § 4) |
| H7 | Cache de rejeu | `Source.cache: BTreeMap<PointId, Cached>` (`source.rs:20`), `Source::publish_event` (`source.rs:211`, insertion l. 283) | S | un élément par point lisible (≤ `MAX_POINTS`) | **L** : `PointId` + `Value` + `PointSpec` + nœud |
| H8 | Disponibilités | `Source.availability` (`source.rs:21`) | S | ≤ appareils | **L** : `DeviceId` + nœud |
| H9 | Trames sortantes | `Source.outgoing: VecDeque<Frame>` (`source.rs:27`) : `declare` (`:110`), `publish_event` (`:211`), `status` (`:309`), `replay` (`:329`), `resync` (`:359`), battement `seen()` (`actor.rs:79`) | S | **aucune** borne en objets | **L** par trame (chaînes `module`/`generation` clonées, `PointId`, `Value`, `bytes` d'un `Describe` ≤ 2 048) + backing ; **la classe exige une borne de réservation**, faute de borne en objets |
| H10 | Construction de la description | `Source::description` (`source.rs:48-108`) : clone de tous les appareils (l. 49), `serde_json::to_vec` (l. 87), chunks `to_vec` (l. 105) | S, temporaire | `MAX_COLD` = 65 536 vérifié **après** sérialisation (l. 98) | **B en l'état** : le `Vec` grandit au-delà de 65 536 avant le contrôle si les textes l'exigent. Levé par un écrivain plafonné à `MAX_COLD` qui refuse avant croissance (même limite, autre représentation) ; ensuite **L** : appareils clonés + T3 + ≤ 65 536 + 32 chunks coexistants |
| H11 | Rejeu et resync | `Source::replay` (`source.rs:330`, `self.cache.clone()` ; l. 353 `availability.clone()`) | S, temporaire | aucune hors taille du cache | **L** par construction **si** la copie intégrale est réservée avant le clone (taille connue à cet instant) ; mieux : parcours sans clone (allègement privé validé, non appliqué) |
| H12 | Commande préparée | `Ingress.staged` (`mod.rs:80`), `Ingress::stage` (`mod.rs:524-585`) : `split` (l. 530), `native_key.to_owned` (l. 541), `command_device` (`mod.rs:497`, deux copies de `Device` l. 506 et 511), `CommandRequest` (valeur, métadonnées, `Arc<Device>`, `native_key`, `PointId`), deux `oneshot`, `Arc<NativeIssue>`, fermeture `CommandPermit` | S | 1 commande (`ensure!(staged.is_empty())`, l. 574) | **E** (R10, § 1.6) : 3 496 pour l'appareil simple, dont la feuille `<String,Staged>` (2 744) et le bloc `Arc<AtomicBool>` de `NativeIssue::default()` (24) ; en général, constante + copie de l'appareil commandé + longueurs de l'identifiant et des clés |
| H13 | Canal natif | `mpsc::channel(64)` (`mod.rs:151`) | S | 64 commandes | **E** (M4) : 6 944 octets par source avant tout ordre (`Chan` 512 + `Block` de 32 × `CommandRequest`, 6 432) ; `CommandRequest` en vol déjà chargé par H12, transféré |
| H14 | Travail natif acquis | `JoinSet<Frame>` (`actor.rs:14`, `work.spawn` l. 53) | C (tâche taguée par source) | indirect : une capacité par module (`module_send_register`, `module_commands.rs:69`) | **E** (M4) : 312 octets par tâche (cellule 256 + `ListEntry` 56) + `Frame::Result` produite ; captures dans la cellule. La base du `JoinSet` (première allocation) n'est pas mesurée : terme non chiffré au § 9 |
| H15 | Résultat exact natif | `answer`/`exact` oneshot (`mod.rs:549-550`), `exact.send` (`actor.rs:56`), réception `reply_collected` (`endpoint.rs:151`) | S | 1 par commande | **E** avec le mécanisme du § 7 (v6) : blocs `oneshot` dans R10, texte retenu de capacité ≤ r, réservé à R10 ; **B** jusqu'à son implémentation |
| H16 | Résultat MQTT en file | `Event::Result(Box<Frame>)` (`mod.rs:88`), `Source::complete` (`source.rs:120`) | S | file Inbox | **E** : `Box<Frame::Result>` à champs bornés (statut statique, chaînes `module`/`generation`/`id` de longueur connue) ; **L** pour l'enveloppe d'allocation |
| H17 | Resyncs différés | `deferred` (`actor.rs:15`, push l. 67) | C | 64 demandes (`actor.rs:66`) | **L** : 2 `String` par entrée (identifiants bornés par le protocole) + backing |
| H18 | Contrôles partagés | `Arc<Notify>` (`mod.rs:73`), `Arc<AtomicBool>` `failed` (`mod.rs:81`), `metadata_revision`, `Schema` (`gate.rs`), `CancellationToken` | C et S | constants | **E** (M4) : `Arc<Notify>` 48, `Arc<AtomicU64>` 24, `Arc<AtomicBool>` 24, `CancellationToken` 112, jeton enfant 144 |
| H19 | Encodage et remise | `Frame::encode` (`actor.rs:153`, `admit`) puis `Publisher` : `topic.to_owned()` + `body.to_vec()` (`moli-courtier/src/lib.rs:213`) | S, temporaire | trame ≤ `MAX_PACKET` = 4 096 (`lib.rs:21`) | **L** : ≤ 4 096 + sujet, deux copies coexistantes au plus pendant la remise |
| H21 | Journalisation | macros `tracing` de la façade : `mod.rs:239` (`debug!`), `mod.rs:265` (`warn!`), `source.rs:137`, `source.rs:207` (P3) | temporaire | aucune | **E à une condition** (v2.1, C3 ; P3) : **aucune macro `tracing` sur le chemin réservé**, même avec un code statique, car le subscriber installé peut allouer pour n'importe quel événement. Les **quatre** sites sortent du chemin réservé. Sur ce chemin restent les compteurs `u64` fixes `facade_wait_replaced` et `facade_schema_failed`, ainsi que les compteurs et le dernier événement de N3. Le journal est émis hors du chemin, par un lecteur, à la charge du socle. Tant que la condition n'est pas tenue, H21 n'est pas **E** |

H20 (client MQTT du lien façade, `moli-modules/src/link.rs:28-30`) passe au
socle (§ 1.3).

### 1.2 Classes transitoires (ajoutées en v2)

| # | Classe | Code | Portée | Borne actuelle | Majorant et réservation |
| --- | --- | --- | --- | --- | --- |
| T1 | `Vec<Event>` créés par `Inbox::inventory` et `Inbox::take`, croissance par `push` sous verrou | `gate.rs:24-55`, `:56-69` | S, temporaire | ≤ `QUEUE` éléments | **Réservation exacte à chaque appel, pas d'enveloppe** (v2.1, C1). Une enveloppe au pire cas est écartée : `Event::State` porte au moins `key: String`, `source_ms` et `contact` en ligne (`mod.rs:91-100`), donc `size_of::<Event>()` ≥ 40 et l'enveloppe vaudrait au moins 16 384 × 40 = 655 360 octets par source. Forme retenue : sous le verrou de l'Inbox, compter d'abord les n événements à déplacer sans allouer ; réserver n × `size_of::<Event>()` ; allouer `Vec::with_capacity(n)`, sans croissance par `push` ; libérer la réservation au drop du `Vec`, les événements déplacés gardant leur charge (N5). Refus : incident local, rien n'est déplacé. Ordre des verrous : le verrou de l'Inbox peut être tenu en prenant `BudgetBook`, jamais l'inverse (`BudgetBook` est une feuille, P1, § 3.2). Seuls les appels qui **déplacent** des événements réservent T1 (`source.rs:135`, `:194`) ; les chemins de pure libération ne réservent jamais (P4, § 2). **E** (M2) : n × 200, une seule allocation, aucune croissance |
| T2 | Décodage des trames `cmd`/`control` entrantes et `PointId` temporaire de comparaison | `actor.rs:39`, `:47` | C, temporaire | paquet ≤ 4 096 octets avant serde (`wire.rs:191-192`) ; contrôle `Command` ≤ 1 024 **après** serde (`wire.rs:195-197`) | **L validé sous hypothèse ACL** (avis `f956ef33…`) : seul le Hub publie sur `cmd`/`control` et il encode toujours `Command` ≤ 1 024 (`wire.rs:186-187`). Le pire cas retenu est donc `Command` 1 024, pas `Observe` 4 096. Pic ≤ tampon de l'étiquette interne + octets retenus + plus grand transitoire (`String` d'un `Arc<str>` en conversion ou erreur `serde_json` d'un essai raté de `Value`) : **3 282** octets pour la commande la plus longue admise, 2 322 mesurés (mandat T2/R10). Une trame arbitraire sur ces sujets dépasserait la borne, à environ 32 octets par octet. **Échappements**, L analytique sans nouvelle mesure : message ≤ 6 octets par octet (DEL → `\u{7f}`), + L par `Content::String` possédé, + 2 × max L pour le tampon `scratch` ; prudemment + 3 × corps + 10 × L, soit **16 594** octets au plus pour `Command` 1 024 (L ≤ 1 024). Une trame à la fois dans l'acteur ; enveloppe réservée à la base (R14) |
| T3 | `Health` (map appareils → cadence) et clés recodées dans les appareils clonés de la description | `source.rs:57-84` | S, temporaire | ≤ appareils | **L** : `BTreeMap<DeviceId, Cadence>` + une `String` encodée par point ; ajouté à la formule de H10 et réservé avec elle (R6) |
| T4 | Base de l'acteur (`schedule`, intervalles, `deferred`) et captures du futur de travail (`kind.clone()`, `module`, `generation`, `id`) | `actor.rs:14-22`, `:50-58` | C (base) et S (captures) | fixe, plus ≤ 1 commande par source | **L** : base réservée une fois (R14) ; captures réservées avec la commande (R10) |
| T5 | Publication des résultats pendant `collect` : `encode` et sujet | `actor.rs:118-124` | S, temporaire | ≤ résultats en vol | **L** : ≤ 4 096 + sujet par résultat, préfinancé par R10 avec la `Frame::Result` qu'il publie |

### 1.3 Socle (#175) : à leur majorant de configuration

Ces classes sortent du compte façade par la décision de frontière (§ 0). Elles
restent réservées une fois dans le compte d'installation du produit.

| # | Classe | Détenteur | Borne actuelle | Majorant de configuration |
| --- | --- | --- | --- | --- |
| K1 | Journaux des filtres `cmd`/`control` de chaque module | `CommitLog` par filtre (`vendor/rumqttd/src/router/logs.rs:49-58`, `segments/mod.rs:138` `append`, `:146` `apply_retention`) | `max_segment_size` 16 384 octets, `max_segment_count` 2 (`moli-courtier/src/lib.rs:115`) ; dépassement possible du dernier paquet | 2 filtres × 3 segments × (16 384 + 4 096) = **122 880 octets** de corps par module, soit 2 457 600 octets pour vingt modules ; + propriétés non comptées par `size()` et `Vec<PublishData>` (croissance progressive depuis #176), à majorer dans #175 |
| K2 | Journaux des filtres Hub recevant `in`/`res` | `CommitLog` des filtres du Hub | même configuration | même formule, par filtre |
| K3 | Tables sujet ↔ filtres | `publish_filters`, `filter_indexes` (`logs.rs:60-63`, insertion `matches` l. 139) | aucune dans le routeur ; bornée en pratique par les ACL (`moli/v1/{famille}/{id}`) | une entrée par sujet autorisé, ensemble fini par module |
| K4 | Tampons de lien dans le routeur | `Incoming.buffer` ≤ 64 paquets (`link/local.rs:206`), `Outgoing.data_buffer` ≤ 200 notifications (`router/mod.rs:31`) | objets | bornes objets × (4 096 + sujet) |
| H20 | Client MQTT d'un lien | `AsyncClient::new(.., 64)`, `set_max_packet_size(4096, 4096)`, `pending` < 64 (`moli-modules/src/link.rs:28-30`, `~67`) | 64 requêtes, 64 messages | 64 × (4 096 + sujet) par file |

Mesures correspondantes : M5 et M6, transférées à #175 (§ 8).

### 1.4 Autres détenteurs du socle hors compte façade (pour mémoire)

`Owner.parts`/`installed_parts`/`description`/`identities`/`waiting` (8 trames)
et `generations` (129) (`mqtt/mod.rs:118-190`, `ingest.rs`), `Model.states`,
`module_stamps` (sans nettoyage à `module_install`, à vérifier), `pending` (64)
et `routes` (64), journal (500 entrées), `Gateway.sessions` (32), `owned_output`
et `owned_waiting` (16 384). Ils existent pour tout module MQTT : leur profil
relève de #175 et ne doit pas disparaître entre les deux comptes.

### 1.5 Nouveaux contrôles introduits par ce modèle

| # | Classe | Portée | Majorant |
| --- | --- | --- | --- |
| N1 | `BudgetBook` commun : maximum, consommé global, table des comptes locaux | C | **E** : table à taille fixe (au plus 32 sources, `mqtt/mod.rs:198`), compteurs `u64` |
| N2 | Contrôle stable par source : fence session/génération, état du cycle local, compteur local, slot de notification, compteur `u64` `facade_wait_replaced` (P3, ancien `source.rs:137`) | S | **E** pour la représentation à taille fixe ; **L** pour le `Mutex`/`Arc` qui l'héberge |
| N3 | Cellule d'incident préfinancée (§ 3.4), avec le compteur `u64` `facade_schema_failed` (P3, anciens `mod.rs:239`, `mod.rs:265`, `source.rs:207`) à côté des compteurs et du dernier événement d'incident | S | **E** : taille fixe, sans `String` (proposition annexe F : 64 octets) |
| N4 | Table du master par source et messages privés master↔core (§ 6.4) | C | **E** : enregistrements fixes, messages de 96 octets sérialisés explicitement (annexe F) ; tampons OS et lignes `bounded_line` ≤ 4 096 (`supervise.rs:30-45`) en **L** |
| N5 | Charges RAII (`Charge`) | S | **Par conteneur (v5, avis `405d4630…`)** : une charge par conteneur de source (deux tables d'appareils, clés, cache, disponibilités, Inbox, sortie, `staged`), mise à jour par arithmétique, plus une charge par bloc pour les `Arc` partagés qui peuvent survivre à leur conteneur (`Arc<Device>` capturé par une commande). **Six conditions** : conteneur encapsulé ; tailles données par les fonctions de coût ; transferts infaillibles sans contrôle à l'intérieur d'une source ; charge par bloc pour les `Arc` partagés ; charge par objet pour ce qui sort des conteneurs ; invariant « somme des conteneurs = agrégat du compte » testé. **L de conception** : 8 × 20 × 16 = **2 560** (actuel), **4 352** avec 112 `Arc<Device>` (allégé). Aucune croissance de nœud ; la forme « par élément » de la v4 est abandonnée |

Aucune classe n'a reçu le coût zéro. Les classes **B** sont H10 (dans sa
représentation actuelle) et H15 jusqu'à l'implémentation du § 7 (v6), qui la rend **E**. H9 et H4
sont **L** mais sans borne en objets : leur seule borne sera la réservation
elle-même, avec refus honnête.

### 1.6 Constantes mesurées (v3)

Sources :
- mesures M1–M4 : `~/tmp/moli-v7-147b/mesures-facade-20261122/`,
  `RAPPORT.md` `124e4e1d…`, `SHA256SUMS` `f246f5e4…` ;
- mandat T2/R10 : `~/tmp/moli-v7-147b/mesures-t2-r10-20261122/`,
  `RAPPORT.md` `75d59d8e…`, `SHA256SUMS` `fdab2088…`.

Toutes les mesures sont faites sur la cible musl, avec une exécution unique et
deux mesures par fixture. Les identités de layout sont prouvées par
`-Zprint-type-sizes` sur le candidat non modifié.

| Objet | Constante | Forme |
| --- | --- | --- |
| Layouts privés | `Event` 200, `Staged` 224, `Ingress` 448, `Inbox` 48, `Schema` 264, `Keys` 48, `Source` 288, `Spec` 128, `Cached` 152 | **E** (16/16 égaux à la référence) |
| Layouts publics | `Device` 160, `PointSpec` 112, `Value` 24, `DeviceId` 16, `Frame` 128, `Cadence` 24, `CommandRequest` 200 ; `Content` 32 (`moli-modules`), `ErrorImpl` 40 (`serde_json` 1.0.151) | **E** |
| Blocs `Arc` | `ArcInner<T>` = arrondi(16 + taille) ; `Arc<str>` = ⌈(16 + len)/8⌉ × 8 | **E** |
| Croissance `Vec`/`VecDeque` (M2) | capacité = max(4, puissance de 2 suivante) ; capacité conservée après vidage | **E** |
| Feuilles / nœuds internes `BTreeMap` (M1) | `<String,String>` 544/640 ; `<DeviceId,Device>` 1 952/2 048 ; `<DeviceId,(bool,u64)>` 368/464 ; `<DeviceId,Cadence>` 456/552 ; `<DeviceId,Keys>` 720/816 ; `<String,Source>` 3 448/3 544 ; `<InstanceId,Arc<Ingress>>` 280/376 ; `<PointId,Cached>` 1 864/1 960 ; `<String,Staged>` 2 744/2 840 | **E** jusqu'à 12 clés ; au-delà **L** : (1 + ⌊(n − 1)/5⌋) × nœud interne |
| Parcours (M3) | `Device` simple 240 (copie 112), riche 1 152 (copie 528) ; `Event::State` = longueur de clé + copie de `PointSpec` ; `Keys::encode` = 4 × len + 2 feuilles (clé de fil), 2 × len + 2 × 64 + 2 feuilles (clé échappée) | **E** |
| `Frame::encode` (M3) | ≤ max(128, 2 × longueur encodée) | **L** |
| tokio (M4) | `mpsc(64)` 6 944 ; `oneshot` 96 ; `JoinSet::spawn` 312 ; `interval` 112 ; `CancellationToken` 112, enfant 144 | **E** |
| R13 | frais fixes d'une source, un appareil, identifiant de 6 octets : **11 804**, dont les deux premières feuilles `entries` (280) et `sources` (3 448) | **E** |
| R10 | `Ingress::stage`, appareil simple, identifiant de commande de 5 octets : **3 496** | **E** définitif (avis `f956ef33…`) |
| R10 réel | `Ingress::stage` sur l'appareil le plus lourd de chaque source Demo, clés déjà correspondues : **96 896** pour vingt sources (mesure objets Demo, § 9) | **E** à la charge de référence |
| Base du `JoinSet` | `JoinSet::<Frame>::new()` : un `Arc<Mutex<ListsInner>>` | **E** : **72** |
| T2, échappements | commande de 1 023 octets, texte DEL, `\"`, U+0001 : retenu 402, pic 3 007 ≤ 7 463 | retenu **E**, pic **L** analytique validé |
| T2 | pic de `Frame::decode` : 3 282 (`Command` 1 024) ; 16 594 avec échappements | **L** (hypothèse ACL) ; **L** analytique |

Action ouverte, sans nouvelle mesure dans ce document : ajouter une fixture
d'échappement (DEL, `\"`, `\u0001`) au prochain banc ou aux séries A–F.

Option d'implémentation à étudier, non appliquée : contrôler dans l'acteur de
façade la taille attendue de la famille de trame **avant** `Frame::decode`.
T2 ne dépendrait plus alors de l'hypothèse ACL.

## 2. Points de réservation avant copie, allocation ou mutation de version

Chaque réservation précède la première allocation de l'opération. Un refus
laisse l'état antérieur intact : aucune mutation partielle, aucune version
publiée, aucun préfixe d'inventaire admis.

| # | Opération | Point de réservation (fichier, fonction) | Montant réservé | Effet du refus |
| --- | --- | --- | --- | --- |
| R1 | Nouvelle version d'un appareil | `Ingress::upsert` (`mod.rs:308`), avant `devices.insert(.., device.clone())` (l. 322) et `metadata_revision.fetch_add` (l. 321) | H1 (copie retenue) + H2 (événement) + nœud ; la version remplacée reste chargée jusqu'à son drop réel | aucune révision incrémentée, aucun événement ; incident local (§ 3.4) |
| R2 | Retrait d'un appareil | `Ingress::remove` (`mod.rs:325`), avant `enqueue(Event::Remove)` | élément d'événement + `DeviceId` | idem |
| R3 | Échantillon, restauration, disponibilité | `Ingress::state` (`mod.rs:339`), `restore` (`:394`), `availability` (`:454`) : **avant** `self.schema()` qui clone `PointSpec`, `key.into()` et `device.clone()` | H5 + croissance éventuelle de H6 si `len == capacity` (nouvelle capacité entière réservée avant `push_back`, ancienne libérée après réallocation) | événement non créé ; incident local au lieu de `fail()` global (§ 6.1) |
| R4 | Nouvelle correspondance de clé | `Keys::encode` (`keys.rs:14`), avant `to_owned`/`format!` et les deux `insert` (l. 34-35), sous le verrou `Ingress.keys` sans `await` | H4 pour la paire | la clé n'est pas créée ; l'appelant (`point`, `description`, `stage`) échoue sans mutation |
| R5 | Renouvellement de catalogue | `Source::flush` (`source.rs:152-163`), avant `nonce()` et `Frame::Replace` | nouvelle génération + trame + description complète (R6) | génération inchangée, ancien inventaire conservé |
| R6 | Description | `Source::description` (`source.rs:48`), avant le clone des appareils (l. 49) | H10 : appareils clonés + T3 (`Health`, clés recodées) + écrivain plafonné ≤ `MAX_COLD` + chunks coexistants | aucune trame `Describe` ; incident local |
| R7 | Trame d'observation et cache | `Source::publish_event` (`source.rs:211`), avant `point.clone()`/`value.clone()` (l. 243-282) et `cache.insert` (l. 283) | H9 (trame) + H7 (nouvel élément ; l'ancien `Cached` est libéré à son drop) | événement consommé non publié = perte visible du contrat v1 (Discontinuity), jamais une valeur rajeunie |
| R8 | Rejeu et resync | `Source::replay` (`source.rs:329`) et `resync` (`:359`), avant `self.cache.clone()` | copie temporaire (H11) + N trames (H9) + `Synced` | pas de rejeu ; la demande de resync échoue et suit le chemin de perte existant |
| R9 | Battement `Seen` | `actor.rs:79`, avant `outgoing.push_back(seen())` | une trame `Seen` | battement omis pour cette source ; l'absence de battement suit `health.rs:251-268` |
| R10 | Préparation d'une commande native | **entrée de `Ingress::stage`** (`mod.rs:524`), juste après `ensure!(self.running())` (l. 529), avant `split` (l. 530) et `native_key.to_owned` (l. 541) | H12 (**E** : 3 496 pour l'appareil simple ; en général, constante + copie de l'appareil commandé + longueurs de l'identifiant et des clés), **plus une réservation R4 imbriquée pour toute clé encore non correspondue** (`command_device`, `mod.rs:497-522`, fait correspondre toutes les clés non « code » de l'appareil ; nulle en régime normal, après la description) + cellule de tâche H14 (312) + `Frame::Result` H16 + publication en collecte T5 + réserve de résultat (§ 7) | `Err` avant toute allocation de l'opération : la commande n'est jamais remise au pilote ; réponse générique existante du refus de staging |
| R11 | Remise au courtier | `actor.rs:88` (`admit`), avant `Frame::encode` | H19 transitoire | pas de remise ; même traitement qu'un `Refused` actuel (`actor.rs:91-95`) |
| R12 | Resync différé | `actor.rs:67`, avant `push_back` | H17 | demande ignorée comme au-delà de la borne actuelle |
| R13 | Activation d'une source | dans `Facade::prepare`, **en tête du corps de boucle** de chaque source, après `spec.validate()` et le contrôle d'identité (`mod.rs:147-149`), avant `Arc::new(gate::Inbox::default())` (l. 150) (v2.1, C2) | **frais fixes de la source**, ceux que R15 invoque aussi : `Arc<Ingress>` et ses champs vides (l. 152, avec ses `Mutex`, son `Arc` de révision et son `Schema`), `Arc<Inbox>` vide (l. 150), premier bloc du canal natif H13 (`mpsc::channel(64)`, l. 151), parts propres à la source de H18 (révision, `Schema`), `Source` et sa génération (`Source::new`, l. 177), N2 et N3 ; **aussi (P2)** les nœuds des tables `entries` et `sources` et la copie `spec.clone()` (`mod.rs:170-181`) ; la part commune de H18 (`Arc<Notify>`, `failed`) reste en R14. **E** : 11 804 pour une source d'un appareil (§ 1.6) | source non activée ; plan refusé si l'activation initiale ne tient pas |
| R14 | Base de la façade | `Facade::prepare` (`mod.rs:140`), avant la boucle des sources | N1, H18, T2, base T4 (dont `deferred` H17 vide), base `JoinSet` ; puis R13 pour chaque source | plan refusé avant pilotes, diagnostic fondé sur les coûts établis, sans hausse ni démarrage partiel |
| R15 | Prévalidation d'une relance | même chemin que R13 pour une source, après autorisation du master (§ 6.4) | frais fixes de la source, sans l'inventaire futur | essai consommé, compté par le master |

Les réservations du socle (K1–K4, H20) se font une fois, dans le compte
d'installation du produit, à leur majorant de configuration (§ 1.3, § 5).

**Chemins de pure libération (P4).** Un chemin qui ne fait que libérer ne
réserve jamais :
- `stop_observations` (`mod.rs:214-218`) ;
- la baisse de niveau de schéma (`mod.rs:264`).

Il ne peut donc pas être refusé. Seuls les appels qui déplacent des
événements réservent T1 (`source.rs:135`, `:194`).

Le pilote construit lui-même les objets qu'il remet (`Device`, `Value`) avant
`DriverCtx` : ces allocations restent mesurées séparément, mais **leur
rétention par la façade est chargée** au point de réservation. `Value::Text`
est un `Arc<str>` (`moli-core/src/value.rs:16`) : son clonage partage le bloc ;
la première rétention par la façade charge le bloc entier, les clones suivants
ne créent ni charge ni crédit (§ 3.1).

## 3. Convention locale/commune et vérification atomique

### 3.1 Provenance

- Un objet propre à une source paie le compte local de cette source **et** le
  compte global. Il conserve cette provenance tant qu'il vit, y compris
  lorsqu'une ancienne session, l'endpoint ou un autre propriétaire le retient.
- Un objet commun indépendant d'une source (H17, H18, T2, base T4, N1, N4) paie
  le seul compte global.
- Le partage d'un backing existant ne crée ni charge ni crédit ; un nouveau
  handle, nœud ou bloc paie son propre coût. Si l'identité budgétaire d'un
  `Arc` reçu du pilote n'est pas établie, il est chargé à chaque rétention
  (surcompte conservateur annoncé, jamais déduplication par contenu).

### 3.2 Vérification atomique

Une réservation locale vérifie **dans la même section critique** :
`local_utilisé + coût ≤ local_max` et `global_utilisé + coût ≤ global_max`,
puis incrémente les deux. Une réservation commune ne vérifie que le global.
Arithmétique `u64` avec `checked_add`/`checked_sub` ; une erreur arithmétique
refuse la transaction sans arrondi.

Forme proposée : un `Mutex` court sur `BudgetBook` (N1), sans `await`, sans
allocation ni formatage sous verrou.

**Verrou feuille (P1).** Sous le verrou de `BudgetBook`, on ne prend aucun autre
verrou, on n'alloue pas, on ne formate rien et on ne notifie pas (`Notify`). La
mise à jour de N2, le remplissage de N3 et la notification ont lieu après la
libération du verrou. Un autre verrou (celui de l'Inbox, par exemple) peut être
tenu quand on prend `BudgetBook`, jamais l'inverse. Deux compteurs atomiques indépendants ne
suffisent pas : un refus global après un incrément local exposerait un état
intermédiaire. La somme des maxima locaux n'est jamais réservée d'avance.

### 3.3 Deux causes de refus distinctes

- `LocalCeiling` : la source dépasserait son maximum local.
- `CommonCeiling` : la source est sous son maximum local, mais le maximum
  d'installation manque.

Dans les deux cas, **la source demanderesse est isolée** ; aucun autre
détenteur n'est désigné, purgé ni choisi rétrospectivement. Le diagnostic
distingue les deux causes ; aucune équité ni capacité inutilisée n'est promise.

### 3.4 Cellule d'incident préfinancée

Réservée au compte global à l'activation (R13), une par source, à taille fixe,
sans `String` ni copie du payload refusé : cause (`LocalCeiling`/`CommonCeiling`),
poste (classe H ou T), coût requis, disponible local et global, session,
génération, numéro d'incident, phase. Elle se remplit **sans allocation** quand
le budget est plein. La notification locale (fence + `Notify` existant) est
elle aussi préfinancée. Le Hub consulte le même contrôle et ne dépend pas d'un
`Lost` QoS 0.

## 4. Libération à la dernière possession réelle

La charge est un objet RAII (`Charge`, N5) **porté par l'objet chargé** :
elle se déplace avec lui et ne se libère qu'à son drop effectif.

| Événement | Libère ? | Raison |
| --- | --- | --- |
| Move Inbox → `Source` (H2 → H3), `inventory`/`take` (`gate.rs:24`, `:56`) | Non | la charge suit l'objet ; seul le remplacement d'une ancienne version libère celle-ci à son drop ; le `Vec` temporaire T1 libère sa capacité à son drop |
| Retrait d'une trame de `outgoing` puis `Admitted` (`actor.rs:90`) | Non pour la rétention courtier | la trame façade libère H9 à son drop ; la rétention courtier relève du socle, réservée à son majorant de configuration |
| `Refused` d'un `res` (`actor.rs:91`) | Oui pour H9, seulement au drop de la trame | aucune autre libération implicite |
| Résultat prêt (`exact.send`, `actor.rs:56`) | Non | le résultat est encore possédé par le canal puis l'endpoint |
| Échéance, `Uncertain`, retrait du pending (`endpoint.rs:151-170`) | Non | le résultat tardif reste possédé par le collecteur jusqu'à son drop |
| `unstage` (`mod.rs:586`) | Oui pour le `Staged` détruit, non pour la commande déjà remise | seuls les objets réellement détruits libèrent |
| Isolement de la source | Non | inventaire, cache, correspondances et versions restent chargés (§ 6.2) |
| Fin de collecte d'un travail (`join_next`, `actor.rs:32` et `:119`) | Oui pour la cellule de tâche, au drop du `JoinHandle` interne | après récolte effective seulement ; T5 se libère après la publication |
| Destruction de la `Source` (`source.rs:392`) | Oui pour ses détenteurs propres | `Inbox::close` vide la file ; les objets encore tenus ailleurs gardent leur charge |
| Mort du processus core constatée par le master (`supervise.rs:177-204`) | Oui pour toutes les charges de ce processus | une déconnexion ou une échéance ne suffit pas |

## 5. Un seul compte d'installation à travers Master, Core et courtier

- **Le master porte le maximum du plan.** Il prend d'abord son débit fixe
  (N4), avant le bootstrap (`supervise.rs:63-134`), et le conserve quand le
  core est absent.
- **Le courtier ne crée pas de troisième budget.** Ses rétentions (K1–K4) et
  les clients de lien (H20) relèvent du socle : elles sont réservées une fois
  à leur majorant de configuration (`lib.rs:115`) dans le compte
  d'installation du produit, en topologie fusionnée comme en groupée ou
  isolée. Elles ne sont pas soustraites du maximum de la façade.
- **Le core reçoit un octroi** égal à son reste, transmis dans son bootstrap
  (≤ 65 536 octets, `supervise.rs:98`). Le `BudgetBook` du core (N1) ne peut
  réserver qu'à l'intérieur de cet octroi.
- **Reconstruction du core.** Aujourd'hui `restart` copie seulement
  `attempts` (`recovery.rs:67`). L'octroi de l'ancien core ne revient au
  master qu'après la mort constatée de son processus (`stop` attend la sortie
  réelle, `supervise.rs:177-204`). Le nouveau core reçoit un octroi neuf
  calculé sur ce reste : l'ancien et le nouveau core ne disposent jamais du
  même disponible. Une coupure du canal privé, une échéance ou un `READY`
  absent ne libèrent rien.
- Les charges résiduelles côté master ou courtier attribuées à une source
  restent comptées après la perte du core.

## 6. Frontières de l'isolement et protocole de relance

### 6.1 Ce qui change pour isoler une seule source

Aujourd'hui un incident de façade arrête tout le core :

- `Facade::prepare` donne à toutes les sources le même `stop` et le même
  `failed` (`mod.rs:142`, `:167-168`) ;
- `Ingress::enqueue` appelle `fail()` sur refus de l'Inbox (`mod.rs:247-249`),
  ce qui annule le jeton commun (`mod.rs:220-223`) ;
- une erreur de l'acteur termine `actor::run`, puis `watch` annule le parent
  core (`apps/server/moli-os/src/modules.rs:344-356`).

Le modèle remplace, pour la source fautive seulement, ce chemin par
l'incident local : fence de session fermée, admissions refusées, cellule
d'incident remplie. Le jeton parent du core, le `failed` commun et le lien
MQTT restent intacts. Les erreurs d'intégrité protocolaire (résultat ou paquet
étranger, enveloppe incohérente, `actor.rs:35`, `:41`, `:48`, `:75`) restent
globales : elles ne sont pas des refus budgétaires.

### 6.2 Frontières

| Frontière | État actuel | Comportement à l'isolement |
| --- | --- | --- |
| Jetons | un `CancellationToken` commun (`mod.rs:168`) | jeton enfant par session de source ; le fermer n'annule ni le parent ni les autres sources |
| Permis | fermeture `CommandPermit` vérifiant point, révision, `stop` commun et politique (`mod.rs:559-565`) ; côté Hub `ModuleAdmission` (`hub.rs:224-255`) | la fermeture capture la **fence de session** ; l'isolement la ferme immédiatement ; le permis Hub est révoqué par incrément de révision ; les anciens permis ne rouvrent jamais |
| Travaux acquis | `JoinSet` commun (`actor.rs:14`), `staged`, canal natif, `DriverShutdown` (`driver.rs:58-125`, `shutdown_collected` l. 558) | les travaux remis restent possédés et pollés ; leurs résultats sont récoltés sous l'identité pending d'origine ; la source passe en Collecte et ne reçoit **aucune** relance tant que la preuve de collecte par source manque (cadrage § B) |
| Correspondances | `Keys` jamais purgées (`keys.rs`) | conservées et chargées à travers isolement et relance ; aucune purge |
| Générations | nonce par `Source` (`source.rs:31`), catalogue < 129 (`source.rs:154`) ; côté Hub, 129 générations par `Owner` | une relance ouvre une session, un canal et une génération neufs ; les anciennes générations restent refusées ; chaque relance consomme une génération sur la borne existante de 129, sans hausse |

Les automatismes indépendants continuent ; ceux qui dépendent de la source
voient une indisponibilité, sans nouvelle occurrence ni valeur rajeunie. Le
superviseur des pilotes relance aujourd'hui sans limite (1 à 60 s, remis à
1 s après 60 s sains : `supervisor.rs:16-19`, `:70-71`, `:89`). Pour une source
isolée par budget, cette boucle est neutralisée : elle ne constitue pas une
seconde voie de reprise.

### 6.3 Cycle local

`Active → Admission fermée → Collecte → Attente → Essai → Active` ou retour en
`Collecte` ; après trois relances consommées : `Verrouillée`. Une collecte
inachevée reste en `Collecte`, sans essai ni faux `Stopped`.

**État « verrouillée : collecte non prouvée » (décision (b) de l'avis
`c849dc04…`).** La règle reste : **pas de relance sans preuve de collecte**.
Relancer pendant qu'une ancienne I/O détachée vit encore ferait coexister deux
sessions vers le même appareil, avec des ordres en double et des allocations
hors compte.

Une source dont le pilote ne fournit pas la preuve passe, après isolement, à
l'état visible « verrouillée : collecte non prouvée » :
- aucun numéro de relance n'est consommé ;
- elle y reste jusqu'à Stop ou jusqu'à une reprise globale du core, qui récolte
  le processus entier.

L'implémentation et les séries A–F traitent cet état explicitement.

**Portée réelle, d'après M8bis**
(`~/tmp/moli-v7-147b/m8bis-20261122/TABLEAU.md`, `76be0091…`) :

- **8 pilotes sur 37 n'ont aucun travail détaché** : alexa (référence, collecte
  déjà prouvée par `shutdown_collected`), demo, helpers, host, presence,
  roborock, wyoming, z2m. Pour les sept derniers, une preuve générique au
  niveau du runtime suffirait : futur du pilote récolté, ordres acquis réglés.
- **29 pilotes sont détachés, contrat à adopter**, dont 17 par les seules
  bibliothèques partagées. Huit sites partagés touchent 27 pilotes :
  - `moli-net/src/lib.rs:412`, `:752`, `:820`, `:1015`, `:1031` : tâche de
    connexion hyper sans garde. Une requête déjà prise par hyper part même
    après la fin de `run`.
  - `once.rs:136` : `AbortOnDrop` non joint.
  - `moli-androidtv` `remote_tracked.rs:32` et `cast_tracked.rs:197` :
    `ReaderTask`, abort au `Drop`.

  12 pilotes ont des sites propres : 39 sites, dont 7 déjà joints sur le chemin
  normal. Deux écritures de coffre sont fire-and-forget (androidtv
  `vault.rs:35`, cast `vault.rs:28`).
- Le travail du pool bloquant de tokio (B) est inerte mais non annulable :
  résolution DNS d'un nom d'hôte, `tokio::fs` en lecture, calcul
  `spawn_blocking`. alexa le porte aussi.

**Décisions de l'Architecte (avis `ba3787db…`), appliquées ici.**

- **B est accepté comme résidu inerte**, à quatre conditions :
  1. lecture ou calcul seulement ; une écriture ou un envoi bloquant n'est
     pas B, et doit être joint comme P, faute de quoi il compte comme D ;
  2. aucun effet sur l'appareil, aucun état partagé modifié, résultat jeté ;
  3. mémoire hors budget déclarée et bornée : copie du nom ou du chemin, plus
     le contenu lu. Elle est inscrite au modèle comme transitoire hors compte,
     avec sa borne de taille ;
  4. occupation du pool bornée : au plus un appel B en vol par opération, et
     au plus trois relances par source.

  La règle devient : **pas de relance sans preuve de collecte, au résidu B
  près.**
- **H et O : conduite en ligne, motif `owned_http`** (`owned_http.rs:318-320`).
  La `Connection` hyper est conduite dans le futur de l'appelant, sans tâche.
  `PinnedHttps` garde sa `Connection` et la conduit pendant chaque `send`.
  `stream` demande un type de flux qui conduit la connexion en même temps qu'il
  rend le corps. Une garde avec jointure est écartée : un `Drop` ne peut pas
  attendre, et la garde redevient un abandon sur annulation. Ce correctif
  supprime aussi le risque d'**ordre tardif** de H, indépendant de la relance.
- **R : même motif.** La lecture est conduite dans le futur de session, à la
  place d'une tâche.
- **D : `writes.wait()`.** Lors de l'adoption du contrat par androidtv et
  cast, `shutdown_collected` n'est appelé qu'après `writes.wait()`. On ne
  suppose pas que la relance réutilise la même instance.
- **Palier 0 dans #174.** Pour les 8 pilotes sans travail détaché, le runtime
  établit la collecte sans toucher à leur code :
  - futur `run` terminé ou lâché, observé par le runtime ;
  - ordres acquis réglés ;
  - classement tenu par une **liste blanche vérifiée en CI**. Le contrôle
    refuse dans ces pilotes, et dans les bibliothèques qu'ils appellent, tout
    `spawn`, `JoinSet`, `spawn_blocking` d'écriture et tout appel à une API H,
    O ou R.

  Sans ce contrôle, la preuve devient fausse au premier changement.
- **Les correctifs de `moli-net` et de `moli-androidtv` et les adoptions par
  pilote sont des tickets distincts**, hors de #147 et de #174. Ces
  bibliothèques comptent comme du code de protocole des pilotes.

| Palier | Pilotes | Contenu | Où (décision du 22/11) |
| --- | --- | --- | --- |
| 0 | 8 : alexa, demo, helpers, host, presence, roborock, wyoming, z2m | preuve générique et liste blanche en CI | #174, inchangé |
| 1 | + 16 : asuswrt, frigate, huawei-lte, hue, igd, ipp, klipper, landroid, netatmo, netgear, nuki, phones, reservations, sonos, tapo, telegram | `moli-net`, H + O, 6 sites | **financé**, #177, hors #147 |
| 2 | + 1 : philips (préalable pour androidtv et cast) | `moli-androidtv`, R, 2 sites | **non financé** |
| 3 | 12 : tuya 6, reolink 3, esphome 3, home-assistant 5, androidtv 7, cast 4, overkiz 2, voltalis 2, ariston 2, twinkly 2, samsung 2, bambu 1 | opt-in `shutdown_grace`, jointure avant `shutdown_collected` (motif alexa), `writes.wait()` pour D, paliers 1 et 2 si atteints | **financé**, #178, hors #147, dépend de #177 |

**Décision du propriétaire (22/11) : paliers 1 et 3 financés, palier 2 non financé.**
- Dans #174, le palier 0 est inchangé : 8 pilotes, preuve générique, liste blanche en CI.
- **La liste blanche s'élargira** à mesure que #177 puis #178 livrent. Un pilote n'y
  entre qu'avec sa preuve de collecte, et le contrôle CI reste celui du palier 0 : aucun
  `spawn`, `JoinSet`, `spawn_blocking` d'écriture ni appel à une API H, O ou R non conduite
  en ligne.
- **Conséquence du palier 2 non financé** : philips n'est pas couvert. androidtv et cast
  peuvent adopter leurs sites propres dans #178, mais leurs `ReaderTask` (R) restent
  détachées : leur collecte n'est donc pas prouvée. Une fois #177 et #178 livrés,
  **34 pilotes sur 37** sont couverts ; philips, androidtv et cast restent, après un
  isolement, « verrouillée : collecte non prouvée » jusqu'à Stop ou jusqu'à une reprise
  globale du core.

Aucune relance n'a lieu sans preuve, quel que soit le palier.

### 6.4 Protocole de relance

Politique confirmée par le propriétaire : **trois relances après le départ
initial, attentes minimales 1, 2 puis 4 s, comptées à partir de l'acceptation
par le master après collecte effective, compteur tenu par le master, jamais
remis à zéro**, y compris après un succès ou une reconstruction du core.

1. Le core prouve la collecte de la source (travaux, transports et résultats
   prêts récoltés) et demande l'armement par un message privé fixe.
2. Le master accepte l'armement : **cet instant monotone** fixe l'échéance
   minimale (1, 2 ou 4 s) du prochain numéro, une seule fois par numéro et par
   session. Une notification répétée ne réarme pas.
3. À l'échéance, si la source n'est ni arrêtée ni verrouillée et que le core
   est le même, le master **consomme** le numéro et délivre une autorisation
   unique de prévalidation.
4. Le core réserve (R15). Un refus compte comme l'essai consommé.
5. Succès : nouvelle session, nouveau canal, nouvelle génération ; aucun ordre
   ni événement rejoué ; correspondances conservées.
6. Après trois numéros consommés et un nouvel isolement : verrouillage stable.

Écarts avec le code actuel, à combler par l'implémentation :

- `recovery.rs:10-31` compte **par processus** (`Owned.attempts`) et démarre
  l'attente à la détection de la sortie, pas après une collecte acceptée. Le
  compteur par source est une table distincte du master (N4).
- Le master ne lit aujourd'hui que `MOLI_V7_READY` puis ignore stdout
  (`supervise.rs:103-121`) : un canal privé borné est à créer, messages fixes
  portant `master_epoch`, `core_epoch`, slot source, session, incident et
  numéro d'essai ; un doublon ne consomme pas deux fois.
- La table des coupures de l'annexe v2 (§ C) s'applique, avec la règle
  ci-dessous pour sa dernière ligne.

**Coupure indéterminée (décision d'Architecte, AVIS du 22/11 § 5).** Cas : un
incident local est fermé dans le core, mais le master ne le connaît pas encore
lorsque le core est perdu.

- Le master ne consomme **aucun** numéro pour un incident qu'il n'a pas
  observé, et ne remet aucun compteur à zéro.
- La source repart avec la reprise globale du core (#144), sous son compteur
  connu et sans nouveau INITIAL.
- Le master publie un événement « core perdu, incidents locaux non
  confirmés », visible et à code statique.
- Si l'incident se reproduit dans le nouveau core, il suit le cycle normal et
  consomme alors des numéros.
- La fuite est bornée : chaque reprise globale consomme une tentative du core
  (3 au plus, `recovery.rs:8`, `attempts` recopié l. 67 et jamais remis à
  zéro). Une source gagne donc au plus 3 relances non comptées sur toute la
  vie du plan. L'octroi neuf n'est donné qu'après la mort constatée de
  l'ancien processus (§ 5).

Cette règle ne déduit pas « source saine » d'une absence de message : la
source est rangée en état inconnu sans payer pour une panne globale. La ligne
« Incident local fermé dans le core mais pas encore connu du master » de la
table de l'annexe v2 renvoie à cette règle.

Stop annule une attente non partie et interdit toute nouvelle autorisation.
Une tentative déjà autorisée reste comptée.

## 7. Résultat exact de `CommandError` — décision du propriétaire et mécanisme (v6.1)

Neutre de la v1 à la v5. Le propriétaire a décidé le 22/11 (§ 7.2). Le § 7.3 décrit le
mécanisme, et le § 7.4 le justifie. L'Architecte l'a jugé juste (avis `c1e37e13…`), sous
les retours intégrés en v6.1, dont il relit le delta. La valeur de la réserve de détail r
n'est pas fixée ici.

### 7.1 Constat (inchangé sur le fond, périmètre précisé en v2)

`CommandError` (`hub.rs:137-165`) a trois variantes qui portent une `String` :
`Driver(String)`, `NeedsApproval{id, reason}` et `Invalid(NotAllowed(String))`.

- **En production, seul `Driver(String)` entre dans la rétention de la
  façade.** Il est construit par `CommandRequest::reply` (`driver.rs:454`) à
  partir du texte du pilote. L'inventaire `command-error-producers-v1` ne
  trouve aucune borne de capacité établie chez les 37 producteurs natifs.
- `NeedsApproval.reason` est construit côté Hub, par la garde, avant le pilote
  (`guard.rs:139`). `NotAllowed` vient du validateur central
  (`moli-core/src/spec.rs:429`, `:502`).
- Le type permet pourtant à un pilote de remettre n'importe quelle variante
  via `reply_result` (`driver.rs:459`). La frontière de réponse doit donc
  traiter **toute variante portant une `String`**, même si son périmètre
  pratique est étroit.

Trois exigences sont simultanément imposées :

1. **exactitude** : variante et texte conservés jusqu'à la finalisation
   (`reply_collected`, `endpoint.rs:151-173`) ;
2. **garde temporelle** : même un `Err` attend le verdict endpoint, aucune
   réponse native directe (finalisation v3) ;
3. **budget dur** : aucune rétention hors réservation.

Contre-exemple : budget restant r, le pilote remet une erreur de capacité
r + 1 avant le verdict. L'exactitude impose de la garder, la garde interdit de
la rendre tout de suite, le budget interdit de la retenir. La taille n'est pas
connue à R10 : aucune réserve préalable ne suffit. **Sous le contrat actuel, une
politique bornée sans troncature est impossible.** La relecture du 22/11
confirme la démonstration.

### 7.2 Décision du propriétaire (22/11)

> « faire au mieux sans perte de vitesse ni de fonctionnalités, en essayant d'optimiser la
> mémoire »

Sous le plafond A (§ 9.7), la décision impose quatre exigences :
1. **la commande n'est jamais refusée**, et aucune source n'est isolée à cause de la
   taille d'un texte d'erreur ;
2. **le plafond est tenu** : la façade ne retient rien hors réservation (B1) ;
3. **rien n'est perdu**, ni pour l'utilisateur ni pour le diagnostic ;
4. **la vitesse est inchangée** sur le chemin nominal, et la mémoire est au plus juste.

L'option « chaque pilote borne son erreur » (B de la v5 : API publique, au moins
14 pilotes) n'a **pas** été choisie. Les options C (céder l'admission) et D (céder le
plafond strict) contredisent les exigences 1 et 2. Reste la voie A de la v5 : une coupe
visible à la frontière de réponse, complétée ici pour l'exigence 3.

### 7.3 Mécanisme proposé : coupe visible, texte complet au journal du core (v6.1)

La v6.1 intègre les retours B1 à B3 et P1 à P5 de l'avis
`~/tmp/moli-v7-147b/revue-v6-20261122/AVIS.md` (`c1e37e13…`).

**Flux réel** (avis § 2.1). Le texte long naît dans la tâche du pilote, sur la requête
**interne** construite par `Ingress::stage` (`mod.rs:552-569`). Il suit ensuite ce chemin :
1. `reply_result` (`driver.rs:459`) ;
2. `answer` ;
3. tâche du `JoinSet` (`actor.rs:53-57`) ;
4. `exact.send` ;
5. `Frame::Result` publiée ;
6. réception de l'issue par l'endpoint (`endpoint.rs:188`) ;
7. `reply_collected`, qui lit le résultat exact (`endpoint.rs:163`) ;
8. `reply_result` de la requête **externe**, vers le Hub.

La requête interne est le seul point où le texte entre dans la rétention de la façade.
`reply`, `reply_delivery` et `reply_issue` aboutissent tous à `reply_result`.

1. **Réserve r à R10.** R10 réserve déjà une « réserve de résultat (§ 7) » (§ 2). Elle
   vaut r octets de texte, une par commande préparée. L'endpoint traite une commande à la
   fois (`endpoint.rs:21-35`), et `stage` n'admet qu'une commande préparée
   (`ensure!(staged.is_empty())`, `mod.rs:574`).
   - **Libération (P4).** Selon le § 4, r est libérée au drop du **dernier détenteur** du
     résultat, résultat tardif compris, et non à la finalisation.
   - Le terme 20 × r du § 9.5 suppose une commande en vol par source, ce qui est
     l'hypothèse de G. Avec un pilote en retard et le levier 3, une source en tient au
     plus deux, et chacune réserve son r à R10.
   - Au-delà du plafond, le refus est le refus honnête de R10. Il ne dépend pas de la
     taille du texte : l'exigence 1 tient.
   - **Contrainte sur r (P1), sans valeur.** r doit être au moins égale à la longueur du
     plus long marqueur (point 5). Elle doit aussi couvrir **tous** les textes du runtime
     qui atteignent une requête de la façade, **dans toutes les langues** :
     - les messages d'issue (`endpoint.rs:209-216`, `driver.rs:384-392`) ;
     - `pilotes.ordres.*` (`orders.rs:113-245`) ;
     - les raisons littérales de `reply_delivery` : « expired » (`driver.rs:952`,
       `orders.rs:121`), « driver stopped » (`driver.rs:528`, `supervisor.rs:97`) et
       « driver restarting » (`supervisor.rs:75`).

     **Un test énumère ces textes** et vérifie qu'aucun n'est coupé.
2. **Discriminant et état : `CommandResponse::tracked` et `NativeIssue` (P2).**
   - Le contrôle ne s'applique qu'aux réponses `CommandResponse::tracked`, que seul
     `stage` construit (`mod.rs:567`). `next_command` les reconnaît déjà par
     `reply.issue.is_some()` (`driver.rs:941`).
   - Aucun champ nouveau n'est ajouté à `CommandRequest`.
   - r et le bit « tronqué » sont portés par `NativeIssue` (`driver.rs:160-163`), déjà
     partagé avec `Staged`. La tâche du `JoinSet` lit ce bit et incrémente le compteur N3,
     sans `tracing`.
   - **Identifiant de commande (v6.2, R1).** L'identifiant du marqueur et des tranches est
     le nonce de commande du fil (`id`, 32 caractères hexadécimaux, `wire.rs:252-260`).
     `stage` le reçoit déjà (`endpoint.rs:78`, `mod.rs:524-528`) et le range dans
     `NativeIssue` sous une forme de taille fixe. Ce n'est **jamais** un identifiant fourni
     par le client (`metadata.correlation`, `metadata.request_id`, `driver.rs:19-24`), qui
     n'est pas borné par la façade.
     - Le plus long marqueur devient ainsi une constante : le plus long gabarit traduit,
       N sur 20 chiffres au plus et 32 caractères d'identifiant.
     - Le test d'énumération de P1 (point 1) l'inclut.
   - `NativeIssue` grossit, donc la constante de H12 (3 496) aussi. Elle est **remesurée à
     l'implémentation**, avec la mesure déjà prévue sur la façade implémentée.
   - Aucun type public, aucune signature, aucun pilote ne change.
3. **Variantes et rédaction (B3).** Toute variante porteuse d'une `String` est traitée :
   `Driver`, `NeedsApproval.reason` et `Invalid(NotAllowed)`. Cette dernière porte la
   valeur refusée elle-même (`spec.rs:428-429`).
   - Pour un point de commande privé, `redact_command_error`
     (`moli-core/src/privacy.rs:16`) s'applique au texte de **chaque** variante porteuse,
     **avant la coupe et avant les tranches**. La fonction du Hub, `private_command_error`
     (`hub.rs:325-330`), ne rédige que `Driver`, alors que le journal du core est une
     destination nouvelle.
   - Le prédicat `private_command_point` (`privacy.rs:9-13`) s'applique au point **natif**
     de la requête interne (`mod.rs:547`). `sign_in` est encodé à l'identique sur le fil
     (`keys.rs:17-18`) : la décision est donc la même que celle du Hub.
   - **Deux tests :**
     - un jeton de `sign_in`, remis dans chacune des trois variantes avec un texte plus
       long que r, n'apparaît ni dans le résultat ni dans aucune tranche ;
     - un test fige l'égalité des deux prédicats, sur le point natif et sur le point du
       Hub.
   - **Vitesse (P3).** La rédaction n'a lieu que dans le cas « longueur > r ». Le chemin
     nominal reste une seule comparaison, et le Hub rédige de toute façon ensuite.
   - La double rédaction (frontière, puis Hub) est sans danger : le remplacement par `[…]`
     est idempotent.
4. **Ordre dans `reply_result`, tâche du pilote : le résultat d'abord, le journal ensuite
   (B1).**
   - **capacité ≤ r** : le texte part **à l'identique**, sans copie ni allocation ;
   - **longueur ≤ r < capacité** : `shrink_to_fit`, même contenu, puis envoi ;
   - **longueur > r** :
     1. rédiger le texte, si le point est privé (point 3) ;
     2. construire le texte retenu : une `String` neuve, de capacité ≤ r, formée du
        préfixe coupé sur une frontière UTF-8 et du marqueur (point 5). Le bit
        « tronqué » est posé dans `NativeIssue` ;
     3. **envoyer** le résultat dans `answer` ;
     4. relâcher le verrou de `CommandResponse` ;
     5. journaliser les tranches (point 6) à partir du texte complet rédigé, que la tâche
        du pilote possède encore localement ;
     6. libérer ce texte.

   Le verdict n'attend ainsi aucune entrée-sortie : une journalisation longue ne peut plus
   changer une erreur exacte en « incertain » (`endpoint.rs:161-172`, `:188-189`). La
   façade ne voit toujours jamais le texte long.

   Restent exacts : la variante, l'`id` d'approbation, le statut, l'issue, la classe HTTP
   et la garde temporelle.
5. **Marqueur (P5).** Il est traduit, par exemple « détail tronqué : texte de N octets,
   complet au journal (commande `<id>`) ».
   - **N est la taille totale du texte, mesurée après rédaction**, dans le marqueur comme
     dans les événements de tranche. Sinon, N révélerait la longueur d'un secret.
   - Le marqueur ne contient que N et l'identifiant de commande.
6. **Tranches au journal du core (B2).**
   - **a. Champ.** Le texte est enregistré comme **champ `&str` simple**, ni `%` ni
     `message`. `DefaultVisitor::record_str` le formate alors en `Debug`
     (`tracing-subscriber` 0.3.23, `format/mod.rs:1264-1273`) : sauts de ligne et
     caractères de contrôle sont échappés.
     - En `%`, le texte serait recopié brut, ESC compris : l'assainissement ANSI ne
       s'applique qu'à `message` et aux erreurs (`format/mod.rs:1316-1339`).
     - Un pilote pourrait alors forger des lignes de journal.
   - **b. Coupe sur la longueur échappée.** La coupe d'une tranche porte sur sa longueur
     **échappée**, à au plus r octets, et non sur sa longueur brute.
     - L'échappement `Debug` d'un octet de contrôle vaut jusqu'à 6 octets (`\u{1f}`).
     - Une ligne de journal fait donc au plus r + 2 + C octets, où C est le surcoût fixe
       de la ligne : horodatage, niveau, champs.
   - **c. Niveau et cible.** Le niveau est `warn`, avec le code statique
     `facade_detail_truncated`. Chaque événement porte le module, l'identifiant de
     commande (point 2), le rang de la tranche, le nombre de tranches et N.
     - **Cible (v6.2, N1)** : un nom littéral dédié (`target: "…"`), distinct du chemin de
       module. Ainsi, une directive ne réactive pas d'autres événements de `driver.rs`.
     - Le filtre par défaut est `info,rumqttc=warn,rmcp=warn` (`main.rs:242-244`). La
       documentation d'exploitation pose la même valeur
       (`docs/v3/exploitation/operations.md:116`, `docs/v3/reference/api.md:944`), et
       aucun fichier de déploiement du dépôt ne pose de filtre plus strict. `warn` passe
       donc partout.
     - Un filtre plus strict, posé explicitement par l'exploitant (`RUST_LOG=error`),
       écarte les tranches, comme tous les avertissements du core. Ce n'est pas une
       contradiction avec la décision 3 : la partie visible par l'utilisateur reste exacte
       sous tout filtre (avis `30fe76ea…` § 3).
     - **L'amendement, et la ligne `RUST_LOG` de `api.md` à l'implémentation, écrivent la
       directive qui garde les tranches sous un filtre strict :
       `RUST_LOG=error,<cible>=warn`.**
     - Sont écartés : monter les tranches au niveau `error`, qui classerait mal une
       dégradation définie, et forcer une directive dans le code (`add_directive`), qui
       passerait outre le choix de l'exploitant.
7. **Visibilité.**
   - Le marqueur figure dans le résultat lui-même, donc dans `CommandResponse` et dans le
     journal d'activité du Hub.
   - Le compteur `u64` `facade_detail_truncated` de N3 est incrémenté par la tâche du
     `JoinSet` (point 2).
   - La coupe n'isole pas la source et ne compte pas comme un incident : c'est la
     dégradation définie, pas un dépassement de budget.
8. **Textes à amender** : la finalisation des résultats natifs v3, et une mention dans la
   décision du contrat V1, avec le filtre de niveau (6 c). L'auteur rédige l'amendement,
   l'Architecte le relit.

**Effet sur le modèle.** H15 devient **E** :
- les blocs `oneshot` sont déjà comptés dans R10 ;
- le texte retenu tient dans r, réservé à R10.

À la charge de référence, le mécanisme coûte :
- 20 × r dans les commandes en vol ;
- 20 × 8 = 160 octets dans N3 (**L de conception**) ;
- le surcoût de `NativeIssue` dans H12, à remesurer (point 2).

Ces termes sont portés à part au § 9.5.

**Mémoire du journal (socle, hors du compte de la façade, à inscrire au profil #175).**
`buf.clear()` garde la capacité du tampon de formatage (`fmt_layer.rs:1018-1066`). La
rétention vaut donc, **par thread**, le plus grand événement jamais formaté sur ce thread.
- Avec 6 b, la part due à la façade est ≤ r + 2 + C par thread.
- Les threads concernés sont les `worker_threads` de la configuration
  (`main.rs:457-458`) et les threads bloquants vivants, dont le tampon est libéré à leur
  fin.

### 7.4 Pourquoi ce choix, et conditions (relu par l'Architecte, avis `c1e37e13…`)

- **Fonction.** Aucune commande n'est refusée, aucune source n'est isolée pour la taille
  d'un texte. L'utilisateur garde :
  - la variante, l'`id` d'approbation, le statut et l'issue ;
  - le début du texte ;
  - N et l'adresse du texte complet.

  Le diagnostic garde le texte entier, rédigé comme le reste, **à condition que #179 soit
  livré** (ci-dessous).
- **Vitesse.**
  - Le chemin nominal ne fait qu'une comparaison de capacité.
  - Le débordement coûte O(N) dans la tâche du pilote fautif, **après** l'envoi du
    résultat (B1). Il ne touche ni le verdict, ni l'acteur de façade, ni les autres
    sources.
  - **Séries A à F (P7)** : une fixture de texte long vérifie que la latence des autres
    sources ne bouge pas.
- **Mémoire.**
  - r n'est tenue que par une commande en vol (point 1).
  - Le texte long ne transite que dans la mémoire du pilote qui l'a produit.
  - Le journal ne garde au plus que r + 2 + C octets par thread (6 b).
- **Voies écartées :**
  - **garder le texte entier quand il tient dans la marge libre de la source** : la marge
    G − D garantit qu'aucune source n'est coupée par sa cadence (décision 2) ;
  - **une réserve « assez grande », sans coupe** : aucune taille préalable ne suffit
    (§ 7.1) ;
  - **le texte entier dans le journal d'activité du Hub** : l'entrée n'y est écrite
    qu'après le verdict, donc à travers la rétention de la façade. Une entrée de plus par
    commande changerait le contrat du journal ;
  - **un magasin de débordement en mémoire** : ce serait une nouvelle capacité, hors des
    garde-fous ;
  - **chaque pilote borne son erreur** : non choisi par le propriétaire.
- **Règle M7** (aucune macro `tracing` sur le chemin réservé, § 8.2). Pendant que le
  pilote travaille, la réservation R10, r comprise, est tenue : la justification de la v6
  (« avant toute réservation ») était donc inexacte. La raison d'être de M7 est qu'un
  subscriber a une mémoire liée à sa configuration, qui ne peut pas entrer dans une borne
  stable de la façade. **Les événements de tranche sont admis à quatre conditions :**
  1. ils sont émis dans `driver.rs`, dans la tâche du pilote, hors de l'acteur ;
  2. ils sont émis sans aucun verrou de la façade ni du `BudgetBook` ;
  3. ils sont émis **après** l'envoi du résultat (B1) ;
  4. leur mémoire est imputée au journal du socle.

  Le compteur N3 s'incrémente sans `tracing`, dans la tâche du `JoinSet`.

  **Corollaire de P1 (v6.2, N2).** La frontière ne s'exécute pas toujours dans la tâche du
  pilote. L'acteur l'appelle aussi pour `reply_issue(NotSent)` et `Busy`
  (`actor.rs:51-52`), et, avec le levier 3, pour la réponse « expired » à l'occupant
  remplacé. Ces appels ne portent que des textes du runtime, que P1 garde dans le cas
  « capacité ≤ r » : ils n'émettent **aucune tranche dans l'acteur**. Le test d'énumération
  de P1 protège donc aussi M7.

**Dépendance de clôture : ticket #179, « Journal du core perdu sous le master : passer
`tracing` sur stderr » (B4).**

Constat, confirmé par l'avis (§ 3) :
- `main.rs:240-246` : `tracing_subscriber::fmt()` sans `with_writer`, donc écriture sur
  stdout ;
- `supervise.rs:74-75` : stdout du core est `piped`, stderr est `inherit` ;
- `supervise.rs:120` : après `MOLI_V7_READY`, une tâche lit et jette chaque ligne ;
- en V7, le core tourne sous le master (`MOLI_V7_READY` n'est émis qu'avec
  `config.modules`, `main.rs:579`). **Tout le journal du core y est perdu**, dont
  `facade_wait_replaced`, `facade_schema_failed` et `stale order dropped`.

**Aggravant.** `bounded_line` refuse toute ligne de 4 096 octets ou plus
(`supervise.rs:45`).
- Après la disponibilité, une seule ligne trop longue arrête la vidange. Le tube est alors
  fermé : chaque écriture suivante du core échoue (EPIPE), et `tracing` imprime une erreur
  sur stderr pour chaque événement (`fmt_layer.rs:1050-1054`).
- Avant la disponibilité, une telle ligne fait échouer le démarrage.

**Classement.** C'est un défaut du socle : il resterait entier avec des modules natifs. Mais
l'exigence 3 du § 7.2 (« rien n'est perdu pour le diagnostic ») n'est tenue qu'avec lui.
**#179 bloque la clôture de #174, pas son implémentation.**
- #174 ne peut être déclaré terminé, ni son palier opérationnel, tant que #179 n'est pas
  livré.
- Les deux avancent en parallèle.

**Forme recommandée** (le choix reste au ticket) : journal du core sur stderr
(`.with_writer(std::io::stderr)`), et stdout réservé au protocole (`MOLI_V7_READY`).
- stderr est déjà hérité.
- Le journal n'a plus de borne de 4 096 octets, la vidange ne risque plus de s'arrêter, et
  une ligne longue ne fait plus échouer le démarrage.
- Le ticket doit vérifier que les lecteurs de stdout ne lisent que des lignes de
  protocole :
  - le master, `supervise.rs:102-120` ;
  - les tests : `tests/integration/modules/support/mod.rs:170-195` (stdout du master,
    `MOLI_V7_CHILD`) et `native_only.rs:58-59` (deux flux réunis).
- Si le ticket choisit plutôt de relayer stdout par le master, la borne de 4 096 octets
  demeure. Il faut alors r + 2 + C < 4 096, ce que la coupe 6 b permet de vérifier.

Tant que #179 n'est pas livré, le marqueur, N et le compteur N3 restent exacts, mais la
suite du texte n'est pas conservée sous le master.

**Ancrages (v6.2, N4).** #179 modifie `main.rs` et `supervise.rs` en parallèle. Les ancrages
de ce paragraphe désignent l'arbre candidat (HEAD `2ba8961` plus la passation), selon la
convention du document. Une fois #179 livré, ce paragraphe devient historique, et
l'amendement le dira.

## 8. Mesures dont le modèle a réellement besoin (révisées en v2)

Cette liste pilote seule la suite de la campagne de profil. Tout ce qui n'y
figure pas n'est pas requis par le modèle.

**État en v3.**
- **Faites** :
  - M1–M4 (§ 1.6), avec R10 et T2 reconfirmés par le mandat ciblé ;
  - M8, puis M8bis (§ 6.3) ;
  - M10 : les 61 visites opaques de E2 sont toutes rattachées à une classe.
- **Restent ouverts** :
  - la base du `JoinSet` de l'acteur, non mesurée ;
  - la fixture d'échappement de T2 (§ 1.6) ;
  - l'évaluation des fonctions de coût sur l'inventaire des vingt Demo, pour
    remplacer les lectures E2 marquées provisoires au § 9.

**État en v5.** La mesure sur les objets Demo réels a réglé ces trois points (§ 9.1). Il ne
reste aucun terme provisoire. Les comptes d'événements par pas restent à confirmer aux
séries A–F (§ 9.3).

### 8.1 Pour le compte façade

| # | Mesure | Classes | Forme |
| --- | --- | --- | --- |
| M1 | Taille des nœuds `BTreeMap` pour les couples (clé, valeur) utilisés | H1, H3, H4, H7, H8, H12, T3 | test d'allocation par type, version `std` et cible figées ; pas une photo de scénario |
| M2 | Politique de croissance de `VecDeque`/`Vec` et capacité conservée | H6, H9, T1 | idem, aux bornes objets |
| M3 | Parcours exact de `Device`, `PointSpec`, `Frame`, `Event` et `Value` (capacités réelles, blocs `Arc<str>`, `size_of::<Event>()`, expansion du décodage de `Frame`) | H1–H3, H5, H7, H9, H12, T1, T2, T5 | fonction de coût validée contre l'allocateur sur des fixtures fixes |
| M4 | Blocs tokio : `mpsc(64)`, `oneshot`, cellule de tâche du futur de travail natif et ses captures, `CancellationToken` enfant, `Notify`, intervalles de l'acteur | H12–H14, H18, T4, N2 | idem, version tokio figée |
| M8 | Preuve de collecte par classe de pilote (opt-in de grâce, `DriverShutdown`) | § 6.2 | inventaire de code, pas une mesure mémoire |
| M10 | Rapprochement des 61 visites opaques du profil E2 avec les classes et leurs formules | H12–H14, H18, N2, T4 | inventaire sur le gel E2 (`freeze-memory-native-e2-20261116`, SHA-256 `170b245b…`), sans exécution ; chaque visite pointe vers une classe, sinon la couverture de l'inventaire n'est pas démontrée |

### 8.2 Reclassées

- **M5** (enveloppe `rumqttd` aux bornes) et **M6** (client `rumqttc` aux
  bornes) passent au socle (#175). Elles restent nécessaires au budget du
  produit, plus au modèle de la façade.
- **M7 devient une règle de code** : aucune macro `tracing` sur le chemin
  réservé de la façade, même à code statique (v2.1, C3) ; seulement les
  compteurs et le dernier événement de la cellule d'incident, lus hors du
  chemin par le socle. Mesurer un subscriber `tracing` donnerait un chiffre lié
  à la configuration de journalisation, pas un majorant stable.
- **M9** (durées de collecte, d'arrêt et de relance) n'alimente pas le modèle
  mémoire. Elle sert à la validation de #147 et du protocole de relance, sur
  binaires sans instrumentation uniquement.

### 8.3 Conséquences pour la campagne

- **G2** (capture globale) n'est pas requise par le modèle : chaque classe a sa
  formule ou son statut bloquant. L'attribution aux bords typés se recadre sur
  M1–M4 par type, plus simples et reproductibles.
- **BeginAbsent** n'a pas à être qualifié pour le modèle : le cache et le rejeu
  se majorent par construction (H7, H11, réservation avant clone). Il reste
  une question fonctionnelle de #148.
- Le profil complet avant/après reste nécessaire au **choix des valeurs** par
  le propriétaire (plan § 3, étape 4), pas au modèle.

## 9. Minimum de la façade pour la charge de référence (v6)

Ce paragraphe ne propose **aucune valeur** de palier, de plafond, de défaut, de marge ou de
réserve. Le socle (#175) reste hors du compte (§ 0).

**Objectif (décision du propriétaire du 22/11)** : « adapte au mieux sans perdre fonction et
vitesse ». 1 Mio = 1 048 576 octets est l'objectif des **petites installations**. La maison
de référence (vingt Demo) relève du **palier supérieur**, dont la valeur sera fixée plus tard
sur mesure. L'écart à 1 Mio n'est donc plus, pour elle, qu'un repère.

### 9.1 Charge et sources

- **Charge** : vingt Demo de `examples/villa` (112 appareils, 771 points), en démarrage
  complet, puis cadence nominale (avis `c849dc04…` § 5). Pas de saturation, pas de rejeu.
  Une commande en vol par source.
- **Mesure** : `~/tmp/moli-v7-147b/mesures-objets-demo-20261122/` (rapport
  `7361217d…`, `SHA256SUMS` `1a2aa5f4…`). Une seule exécution sur les objets réels, rejoués
  par les types publics (décision A, `5369164e…`).
  - Équivalence par `Debug` : 20/20.
  - Fixtures : 21/21 identiques au gel E2.
  - Démarrage complet de chaque source : **E** pour 7 sources, **L** pour 13 (nœuds au-delà
    de 12 clés).
  - Comptes de trames et de capacités : 20/20.
  - Description : retenu **E**, pic **L**.
  - Base du `JoinSet` : **E**.
  - T2 avec échappements : **L** validé.
- **R10** : les 18 écarts de la mesure viennent de la fixture, qui n'avait pas fait
  correspondre les autres clés de l'appareil. Ce sont des doubles comptes de H4, vérifiés
  par 4 × Σ|k|. À la charge de référence, R10 est **E** : 96 896 octets pour vingt
  sources (avis `1844f73e…` § 2).
- **Calculs sur les fixtures rejouées**, scellés en v6 par le banc Rust
  `~/tmp/moli-v7-147b/scellement-rust-v5-20261122/` (`RAPPORT.md` `ccb7d124…`,
  `SHA256SUMS` `486a549a…`, une exécution, deux évaluations identiques). Ce banc remplace
  comme source scellée les scripts `jq` de la v5 :
  - variante allégée ;
  - blocs `Arc<str>` du pilote ;
  - borne de cadence ;
  - cache sous cadence.

  Pour l'inventaire et les clés, le calcul redonne exactement les totaux mesurés. Sur
  24 termes comparés à la v5, 21 sont égaux. Les 3 écarts ont une seule cause : la
  fixture `telephones` porte `"wifi": null` pour `pixel-thomas`, et `Demo::new` écarte les
  valeurs nulles (`lib.rs:164-174`). Le script `jq` comptait cette entrée, le banc non :
  **−48 octets** sur le cache G. **La valeur Rust est retenue** (avis `ae5d2473…`).

### 9.2 Hypothèse de cadence et comptes de file

**Hypothèse (avis `405d4630…`) : la façade suit la cadence à un pas près.**

Comptes, par source s :
- E_fichier = 2D + états acceptés ;
- F_fichier = C + 1 + entrées de cache + D.

Ces deux comptes sont **E** : ils sont égaux aux trames et aux capacités mesurées.

S_pas est le nombre de publications d'un pas, borné au § 9.3. On en tire :
- C_cmd = max_d(|p_d|) + 3, pour la commande en vol (`obey`, `apply`, `settle`) ;
- S_s = S_pas + C_cmd ;
- S'_s = S_s + 1, en comptant le battement `Seen` ;
- E_s = E_fichier + S_pas (le `step(0)` du démarrage) ;
- F_s = F_fichier + S_pas.

Bornes :
- Inbox ≤ 64 + 200 × max(4, p2(E_s + S_s)) ;
- sortie ≤ 128 × max(4, p2(F_s + S'_s)) ;
- T1 ≤ 200 × max_s max(4, p2(E_s + S_s)).

### 9.3 Borne de cadence resserrée (décision de l'Architecte, L analytique)

**S_pas = Σ_d (|points dont le comportement n'est pas `Still`|_d + |valeurs texte datées|_d)**

**Preuve dans `plugins/demo/src/sim.rs`** (SHA-256 `8f5f6c77…`) :

- **Une seule voie d'émission.** Toute publication passe par `World::set` (l. 370-376), qui
  ne publie que sur un changement. La simulation n'appelle jamais `set_availability` ni
  `pulse_state` : son seul site d'émission est l. 375.
- **Première boucle** (`updates`, l. 520-603). Un seul `match` par point :
  - `Still`, `Meter`, `Current`, `Layer` et `Remaining` rendent `None` (l. 526-530) ;
  - les autres comportements poussent au plus une fois (l. 600-602).
- **Seconde boucle** (`follow`, l. 616-653). Seuls `Meter` (l. 633), `Current` (l. 638),
  `Remaining` (l. 643) et `Layer` (l. 648) poussent, chacun au plus une fois. Tous les
  autres arrivent sur `_ => {}`.
- **Les deux ensembles sont disjoints.** Un point publie donc au plus une fois par pas, et
  un point `Still` jamais.
- **`today()`** (l. 489-511) publie au plus une fois par valeur texte au format daté. Les
  valeurs initiales sont les clés de `state` (l. 336-340). Les valeurs écrites ensuite sont
  des nombres, des booléens ou les littéraux `state` et `printing` de `apply`
  (l. 419-436) : aucune n'est datée.

**`behaviour()` recopiée mot pour mot** (`sim.rs:185-284`). Le compte est donc **E** pour les
comportements, et la borne reste **L** analytique :

```rust
fn is_switch(spec: &PointSpec) -> bool {
    matches!(spec.kind, Kind::Binary)
        && spec.access.write
        && (matches!(&*spec.key, "on" | "power" | "state" | "playing")
            || spec.key.starts_with("switch"))
}

fn readable_number(spec: &PointSpec) -> bool {
    spec.access.read && !spec.access.write && matches!(spec.kind, Kind::Numeric { .. })
}

/// The behaviour of one point, guessed from what it means.
fn behaviour(spec: &PointSpec, start: Option<&Value>, has_switch: bool) -> Behaviour {
    let key = spec.key.to_ascii_lowercase();
    let start_num = start.and_then(Value::as_f64);
    if spec.access.write {
        return Behaviour::Still;
    }
    if matches!(spec.kind, Kind::Binary) {
        return match (spec.semantic, key.as_str()) {
            (_, "daylight") => Behaviour::Daylight,
            (_, "home" | "online" | "connected" | "line" | "charging" | "printing" | "agent") => {
                Behaviour::Still
            }
            (Semantic::Occupancy, _) | (_, "motion") => Behaviour::Pulse { per_minute: 0.08 },
            (_, "person") => Behaviour::Pulse { per_minute: 0.03 },
            (_, "animal") => Behaviour::Pulse { per_minute: 0.015 },
            (_, "vehicle") => Behaviour::Pulse { per_minute: 0.01 },
            _ => Behaviour::Still,
        };
    }
    if !readable_number(spec) {
        return Behaviour::Still;
    }
    let Some(v) = start_num else {
        return Behaviour::Still;
    };
    if key.contains("target") || key.ends_with("_total") || key.contains("total_") {
        return Behaviour::Still;
    }
    match key.as_str() {
        "progress" => return Behaviour::Progress,
        "remaining" => return Behaviour::Remaining,
        "layer" => return Behaviour::Layer,
        "uptime" | "media_position" => return Behaviour::Counting,
        _ => {}
    }
    match (spec.semantic, spec.unit.as_ref()) {
        (Semantic::Power, _) => Behaviour::Power {
            base: if v > 1.0 { v } else { 8.0 },
            switched: has_switch,
        },
        (Semantic::ApparentPower, _) => Behaviour::Power {
            base: if v > 1.0 { v } else { 300.0 },
            switched: false,
        },
        (Semantic::Energy, Some(Unit::KiloWattHour)) => Behaviour::Meter { factor: 0.001 },
        (Semantic::Energy, _) => Behaviour::Meter { factor: 1.0 },
        (Semantic::Current, _) => Behaviour::Current,
        (Semantic::Voltage, Some(Unit::Volt)) if v > 100.0 => Behaviour::Drift {
            center: v,
            span: 4.0,
            step: 0.6,
        },
        (Semantic::Temperature, _) if key == "temperature" || key.ends_with("_temperature") => {
            if key.contains("nozzle") || key.contains("bed") || key.contains("tool") {
                Behaviour::Still
            } else if key == "temperature" {
                Behaviour::Room { center: v }
            } else {
                Behaviour::Drift {
                    center: v,
                    span: 1.5,
                    step: 0.08,
                }
            }
        }
        (Semantic::Humidity, _) => Behaviour::Drift {
            center: v,
            span: 5.0,
            step: 0.3,
        },
        (Semantic::Illuminance, _) => Behaviour::Sun { peak: v.max(300.0) },
        (Semantic::SignalStrength, _) => Behaviour::Drift {
            center: v,
            span: 4.0,
            step: 1.0,
        },
        _ => match key.as_str() {
            "cpu" | "ram" | "load" | "gpu_load" | "net_down" | "net_up" | "wind_speed"
            | "wind_gusts" | "aqi" | "pm2_5" | "pm10" | "no2" | "ozone" | "orp" | "co2" | "voc"
            | "pm25" => Behaviour::Drift {
                center: v,
                span: (v.abs() * 0.25).max(0.5),
                step: (v.abs() * 0.04).max(0.05),
            },
            _ => Behaviour::Still,
        },
    }
}
```

**Évaluation sur les fixtures rejouées.** Le banc Rust du § 9.1 applique cette fonction,
recopiée mot pour mot (`banc/src/comportement.rs`, recopie vérifiée par diff avant le
sceau), aux appareils réellement rejoués. Il remplace l'évaluateur `jq` de la v5 et
redonne les mêmes valeurs : 139 points publiants et 2 valeurs datées, d'où **S_pas = 141**
et **S_s = 449** au total des vingt sources.

| Source | S_pas | S_s | E_s | F_s | Inbox ≤ | Sortie ≤ |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| air | 5 | 14 | 13 | 14 | 6 464 | 4 096 |
| bambu | 3 | 21 | 19 | 21 | 12 864 | 8 192 |
| box | 1 | 10 | 9 | 10 | 6 464 | 4 096 |
| canon | 0 | 12 | 9 | 10 | 6 464 | 4 096 |
| circuits | 30 | 69 | 68 | 71 | 51 264 | 32 768 |
| daikin | 12 | 23 | 48 | 48 | 25 664 | 16 384 |
| frigate | 2 | 16 | 28 | 29 | 12 864 | 8 192 |
| hue | 0 | 10 | 187 | 163 | 51 264 | 32 768 |
| machines | 12 | 35 | 46 | 48 | 25 664 | 16 384 |
| meteo | 7 | 25 | 24 | 26 | 12 864 | 8 192 |
| piscine | 2 | 12 | 11 | 12 | 6 464 | 4 096 |
| presence | 0 | 4 | 6 | 6 | 3 264 | 2 048 |
| reolink | 7 | 16 | 20 | 20 | 12 864 | 8 192 |
| snapmaker | 3 | 43 | 15 | 18 | 12 864 | 8 192 |
| sonos | 0 | 12 | 26 | 26 | 12 864 | 8 192 |
| tele | 1 | 18 | 14 | 16 | 6 464 | 8 192 |
| telegram | 0 | 4 | 2 | 3 | 1 664 | 1 024 |
| telephones | 0 | 14 | 23 | 24 | 12 864 | 8 192 |
| tuya | 26 | 45 | 173 | 164 | 51 264 | 32 768 |
| z2m | 30 | 46 | 113 | 109 | 51 264 | 32 768 |
| **Total** | **141** | **449** | | | **383 680** | **248 832** |

- La borne de T1 vaut **51 200** (256 événements, hue et tuya).
- Le resserrement ne repose sur aucune probabilité : c'est toujours le pire cas garanti à un
  pas près. Il est à confirmer aux séries A–F par des comptes d'événements par pas.

### 9.4 Deux lectures du minimum, deux usages (avis `1844f73e…` § 3)

| Lecture | Ce qu'elle mesure | Sert à |
| --- | --- | --- |
| **D**, démarrage sans pas | la mémoire réellement occupée après un démarrage normal | l'**objectif de coût** : « adapte au mieux sans perdre fonction et vitesse » ; 1 Mio pour les petites installations (décision du 22/11) |
| **G**, resserrée : démarrage plus un pas, pire ordonnancement admis | le plafond sous lequel une source peut être isolée au démarrage par la seule cadence | le **choix du plafond**, c'est-à-dire du palier : option A retenue (§ 9.7) |

Le budget est un **maximum, pas une réserve** (décision du propriétaire du 16/11). Un plafond
fixé au niveau G ne consomme rien de plus en temps normal.

### 9.5 Minimum décomposé

| Classe | G actuel | G allégé | D actuel | D allégé | Forme |
| --- | ---: | ---: | ---: | ---: | --- |
| Fixe par source : R13 sur les specs réelles, 20 × (7 632 + 5\|id\| + arc_str(\|id\|)), plus tables `entries` et `sources` | 169 406 | 169 406 | 169 406 | 169 406 | **E** (153 726) + **L** (15 680) |
| Commun : `Notify`, `failed`, 2 intervalles, `schedule`, jeton parent, base `JoinSet` 72 | 1 078 | 1 078 | 1 078 | 1 078 | **E** |
| Schéma : liaison et niveau | 3 752 | 3 752 | 3 752 | 3 752 | **E** |
| Inventaire H1+H3 | 333 864 | 140 584 | 333 864 | 140 584 | **E**/**L** ; allégé en **L de conception** (un `Arc<Device>`, nœuds 280/376) |
| Clés H4 | 240 024 | 156 096 | 240 024 | 156 096 | **E**/**L** ; allégé en **L de conception** (`Arc<str>`, nœuds 368/464) |
| Cache H7 | 248 488 | 248 488 | 212 496 | 212 496 | G : **L** (489 entrées d'état ou de point publiant, plus 3 clés de commande par source ; banc Rust, v6) ; D : **E**/**L** (489 états) |
| Disponibilités H8 | 14 880 | 14 880 | 14 880 | 14 880 | **E** |
| Blocs `Arc<str>` du pilote, chargés au premier maintien (§ 3.1) | 72 040 | 72 040 | 72 040 | 72 040 | **L** |
| Files : Inbox (hors `Arc`) + sortie | 631 232 | 631 232 | 348 384 | 348 384 | G : **L analytique** (§ 9.3) ; D : **E** |
| Transitoires : T1, description 130 849, T2 16 594, H19 12 349, T5 568 | 211 560 | 211 560 | 211 560 | 211 560 | **L** (T1 vaut 51 200 dans les deux lectures) |
| Commandes en vol : R10 96 896 + H14 6 240 + H16 3 958 | 107 094 | 107 094 | 107 094 | 107 094 | **E** |
| Contrôles : N1 560, N2 4 160, N3 1 280, N4 5 472, N5 par conteneur | 14 032 | 15 824 | 14 032 | 15 824 | **L de conception** |
| **Total** | **2 047 450** | **1 772 034** | **1 728 610** | **1 453 194** | |
| Écart à 1 Mio, repère des petites installations | +998 874 | +723 458 | +680 034 | +404 618 | |
| § 7 (v6) : compteur N3 `facade_detail_truncated`, 20 × 8 | +160 | +160 | +160 | +160 | **L de conception** |
| § 7 (v6) : réserve de détail, une par source, dans R10 | + 20 × r | + 20 × r | + 20 × r | + 20 × r | paramètre, fixé avec le palier |
| **Total avec le § 7** | **2 047 610 + 20 r** | **1 772 194 + 20 r** | **1 728 770 + 20 r** | **1 453 354 + 20 r** | |

Corrections v6 (scellement Rust, avis `ae5d2473…`) : cache G 248 536 → **248 488**, G
2 047 498 → **2 047 450** et 1 772 082 → **1 772 034**. Les lectures D ne changent pas.

### 9.6 Leviers de représentation (L de conception, tri v6)

**Règle (décision du propriétaire du 22/11) : un levier n'est retenu que s'il ne coûte ni
fonction ni vitesse.** Les leviers retenus restent des options d'implémentation non
appliquées, à prouver sur prototype.

| Levier | D | G | Forme | Tri v6 |
| --- | ---: | ---: | --- | --- |
| Allègements de la variante allégée (`Arc<Device>`, clés `Arc<str>`) | dans le § 9.5 | dans le § 9.5 | **L de conception** | **retenus** : partage au lieu de copie, même contenu ; moins d'allocations |
| 2a. `Event` avec `Arc<PointSpec>` (≈ 96 octets) sur les Inbox et T1 | (1 084 + 256) × 104 = 139 360 | (1 912 + 256) × 104 = 225 472 | **L de conception** ; layout à prouver par `-Zprint-type-sizes` sur un prototype | **retenu** : un incrément atomique remplace la copie d'un `PointSpec` ; même contenu |
| 2b. `PointSpec` partagé dans `Cached` | 489 × 104 = 50 856 | 549 × 104 = **57 096** | **L de conception** | **retenu**, même motif |
| 3. Emplacement unique au lieu de `mpsc(64)` | 136 960 | 136 960 | **L de conception** (coût d'un emplacement pris égal à celui d'un `oneshot`, 96) | **retenu sous condition**, voir ci-dessous |
| 4. `staged` en emplacement unique | 50 400 | 50 400 | **L de conception** (+ 4 480 sans commande en vol) | **retenu** : `stage` n'admet déjà qu'une commande préparée (`ensure!(staged.is_empty())`, `mod.rs:574`) |
| 1. Rendre la capacité des files après un pic | sans effet sur le pic de démarrage | sans effet | réduit l'occupation nominale | **refusé** : chaque pic suivant repaierait réallocations et copies, donc de la vitesse |
| Fusion des états non présentés d'un même point dans l'Inbox (option C de la v5) | — | — | — | **refusé** : perte de fidélité, donc de fonction (contrat v1) ; sans objet sous l'option A |

**2b en lecture G (v6).** La v5 comptait 550 entrées (490 + 3 × 20), dont l'entrée nulle
`wifi` de `pixel-thomas`. Le banc Rust en compte 489 + 60 = **549**, d'où 57 096 au lieu de
57 200. Le rapport du scellement disait les leviers inchangés : il ne comparait pas 2b. Ce
report est arithmétique, sans exécution, et il est à vérifier à la relecture.

**Condition du levier 3** (vérifiée par l'avis `c1e37e13…` § 5).
- L'endpoint traite une commande à la fois (`endpoint.rs:21-35`). Il ne passe à la suivante
  que sur une issue, qui exige que le pilote ait pris la commande, ou à l'échéance
  (`endpoint.rs:188-189`).
- Une commande que le pilote n'a pas prise peut donc rester dans le canal après
  l'échéance. Avec `mpsc(64)`, la suivante attend derrière. Avec un emplacement unique,
  `try_send` rendrait `Busy` : ce serait un refus nouveau, donc une perte de fonction.
- Le levier n'est retenu que si l'emplacement **remplace** son occupant, selon **exactement
  le prédicat `command_wanted`** (`driver.rs:339-355` : échéance passée, demande quittée
  ou réponse fermée). C'est le même prédicat que `next_command` (`driver.rs:941-952`), qui
  aurait écarté cet occupant avec « expired ». L'occupant remplacé reçoit donc « expired »,
  comme aujourd'hui.
- Si l'occupant est encore voulu, ce qui ne devrait pas arriver, on retombe sur `Busy`,
  comme aujourd'hui quand le canal est plein (`actor.rs:52`).
- **Aucune trace dans l'acteur (M7).** La ligne observable `stale order dropped`
  (`driver.rs:951`) reste émise côté pilote : un compteur de remplacements, porté par
  l'emplacement, est lu par `next_command` à la prise suivante, qui émet la ligne.

Sans ces conditions, le levier est refusé.

Variante allégée avec les leviers retenus 2a, 2b, 3 (sous sa condition) et 4, en
illustration seulement :
- **D** = **1 075 618**, soit 27 042 au-dessus du repère de 1 Mio ;
- **G** = 1 772 034 − (225 472 + 57 096 + 136 960 + 50 400) = **1 302 106**.

Plus le § 7 : 160 octets et 20 × r dans chacune. Aucune de ces valeurs n'est proposée.

**Portée de l'illustration (P6).** Elle compte une économie de 104 octets par emplacement
pour 2a et 2b, mais pas le bloc partagé : `Device.points` est un `Vec<PointSpec>` en ligne
(`moli-core/src/model.rs:29`).
- Si le prototype crée un `Arc<PointSpec>` par point, il faut en déduire jusqu'à
  128 octets par point.
- La forme « `Arc<Device>`, déjà présent dans la variante allégée, plus un indice » ne crée
  aucun bloc et économise 96 octets par emplacement.

Les totaux avec leviers (1 075 618 et 1 302 106) sont donc **optimistes sur la part des
leviers 2a et 2b** : d'au plus 128 octets par point avec la forme `Arc<PointSpec>`, ou de
8 octets par emplacement avec la forme indice (v6.2, N3). Ce ne sont pas des minorants de
la mesure : les autres termes sont des majorants (L), et la mesure peut tomber en dessous.
C'est sans effet sur les décisions, puisque les valeurs se fixent sur mesure.

### 9.7 Plafond : décision du propriétaire (22/11)

| Option | Ce qu'elle fait | Conséquence | Décision |
| --- | --- | --- | --- |
| **A. Plafond au niveau G resserrée** | aucune source isolée par la seule cadence au démarrage | plafond de l'ordre de G, consommation normale de l'ordre de D | **retenue** |
| B. Plafond entre D et G | plafond plus bas | isolement possible au démarrage si la façade prend du retard ; une source qui échoue à chaque démarrage épuise ses trois relances, puis reste verrouillée | écartée |
| C. Faire baisser G par la représentation | 2a dans l'implémentation ; fusion des états à instruire | 2a ne change pas le contrat ; la fusion touche au contrat v1 | 2a **retenu** (§ 9.6) ; fusion **refusée** |

Le plafond de la maison de référence est donc fixé, plus tard et sur mesure, au niveau G
resserrée de la façade implémentée. Le présent calcul n'est qu'un majorant de conception.

### 9.8 Décisions

**Prises par l'Architecte et appliquées ici :**
- frontière du compte (§ 0) ;
- règle de coupure indéterminée (§ 6.4) ;
- avis `c849dc04…` (b) et (c) ;
- R10 et T2 (`f956ef33…`) ;
- M8bis (`ba3787db…`) ;
- files à un pas près et N5 par conteneur (`405d4630…`) ;
- option A du rejeu (`5369164e…`) ;
- borne resserrée et deux lectures (`1844f73e…`) ;
- scellement Rust, valeur Rust retenue (`ae5d2473…`).

**Prises par le propriétaire le 22/11 et appliquées ici :**
1. objectif de consommation : « adapte au mieux sans perdre fonction et vitesse » ; 1 Mio
   pour les petites installations ; maison de référence au palier supérieur, valeur à fixer
   sur mesure (§ 9, § 9.6) ;
2. plafond : option A (§ 9.7) ;
3. `CommandError` : « faire au mieux sans perte de vitesse ni de fonctionnalités, en
   essayant d'optimiser la mémoire » ; mécanisme proposé au § 7.3 ;
4. relance : paliers 1 et 3 financés (#177, #178), palier 2 non financé (§ 6.3).

**Ouvert :**
- relecture du delta v6.1 par l'Architecte ;
- **#179**, dépendance de clôture de #174 (§ 7.4) ;
- valeurs du palier supérieur et de r, sur mesure, avec H12 remesuré (§ 7.3, point 2).

## 10. Suite

1. Relecture du seul delta v6.1 par l'Architecte.
2. **#179, « Journal du core perdu sous le master : passer `tracing` sur stderr »** (socle
   ou master), en parallèle. C'est une **dépendance de clôture** de #174 : #174 ne peut
   être déclaré terminé, ni son palier opérationnel, avant sa livraison. Elle ne bloque pas
   l'implémentation (§ 7.4).
3. Séries A à F :
   - comptes d'événements par pas, pour confirmer S_pas ;
   - fixture d'échappement déjà validée ;
   - preuve de collecte du palier 0 ;
   - fixture de texte long : la latence des autres sources ne bouge pas (P7).
4. Implémentation, avec :
   - les tests du § 7.3 : rédaction des trois variantes avec un jeton de `sign_in`,
     égalité des prédicats natif et Hub, énumération des textes du runtime (P1) ;
   - validation sur target neuf ;
   - relecture indépendante ;
   - mesure sur la façade implémentée : H12 remesuré, puis r et le palier supérieur fixés.
5. #177 puis #178, hors #147 : la liste blanche du palier 0 s'élargit à chaque livraison.

M5 et M6 rejoignent le profil produit #175. Aucune de ces étapes n'est ouverte par ce
document.
