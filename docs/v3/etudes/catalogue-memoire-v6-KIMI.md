# Une mémoire. Pas un deuxième moteur.

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

V6-KIMI · REVUE PRAGMATIQUE · 26 OCTOBRE 2026



La V6 sait mesurer des layouts. Cette version replace ces résultats dans Moli : messages MQTT, valeurs partagées, calculs, workflows et appareils virtuels. Elle garde les bonnes idées, écarte les doublons et fait de chaque optimisation une décision à prouver.

[Lire la décision](#verdict)
[Suivre un message MQTT](#mqtt)
[Voir les agrégats](#agregats)
[Vérifier les preuves](#qualification)

Décision courte

## Go incrémental. No-go global.

**Conserver** le Hub, les identités stables, la garde, les moteurs K1/K3 et D13.

**Optimiser d’abord** les copies de vues, les allocations de chemins chauds et les index de déclencheurs.

**Ne pas migrer** vers une `Bank` universelle de 7 régions et 18 layouts sans preuve sur le moteur intégré.

<a id="verdict"></a>

01Le choix KIMI

## La V6 devient une bibliothèque d’expériences, pas un plan de réécriture.

L’objectif n’est pas de gagner quelques nanosecondes sur une structure synthétique. Il est de rendre Moli plus simple à faire évoluer, rapide dans les vrais chemins et fidèle après une panne.

CONSERVER

### Une seule source

Le `PointId` stable et son état courant dans le Hub. Les vues lisent cette source, elles ne la dupliquent pas.

CORRIGER D’ABORD

### Copies et parcours

`Model::view` clone chaque état par appareil. `PointId::split` et `PointId::new` allouent. Les déclencheurs d’état parcourent les graphes actifs.

CONDITIONNER

### Handles et layouts

Indices compacts, CSR, `Row64`, `Row96` ou 128 alignés : seulement après mesure sur les vraies crates et la cible ARM64.

ÉCARTER

### Le modèle universel

Pas de second allocateur `u64`, de second moteur de calcul, de graphe général des zones, ou de persistance de la RAM `repr(C)`.

**La proposition la plus utile de V6 est déjà sa plus simple :** une valeur physique possède son état ; un alias ne possède qu’une référence ; un calcul possède un état dérivé ; un workflow possède une exécution. Ces quatre objets ne doivent pas être compressés dans une même sémantique de « ligne ».

### Le parcours en quatre flux, interactif

<a id="flow-panel"></a>

<a id="flow-title"></a>

### MQTT : transformer une fois, conserver typé

<a id="flow-text"></a>

Le paquet est décodé par l’adaptateur propriétaire, jamais par une règle générique du style « toute température divisée par dix ». Le hub reçoit des valeurs typées ; le JSON ne reste pas en mémoire permanente.

<a id="flow-rules"></a>

- Identité IEEE stable, nom de topic mutable.

- Bornes explicites : 4 Mio entrant, 256 Kio sortant dans le pilote actuel.

- Aucun état optimiste après une commande.

- L’état confirmé revient par observation.

<a id="revue"></a>

02Revue de V6

## Les preuves sont bonnes. Leur périmètre n’est pas celui du produit.

### Ce qu’il faut garder

- **Alias sans copie.** Les tests établissent courant, précédent et dates lus depuis la source.

- **Identifiants générationnels.** Un ancien handle ne doit jamais désigner un nouvel objet après réemploi.

- **Index et CSR.** Les mesures montrent l’intérêt d’accéder directement aux fiches et aux membres plutôt que de scanner.

- **Layouts réels.** Les 18 tailles et offsets sont vérifiés, sans `packed` ni transmutation.

- **Discipline des périmètres.** Calculé, mesuré, simulé et livré sont déjà distingués dans V6.

- **Coût des miroirs.** Le fanout confirme que recopier des lignes coûte du temps et de la mémoire.

### Ce qui bloque une migration globale

- **Trois types testés seulement** (`Null`, entier, composite), loin des timers, boutons, compteurs, plannings et scènes de Moli.

- **Identité durable non implémentée.** L’allocateur `u64`, la boot-epoch et la persistance restent à concevoir.

- **Cycle de vie incomplet.** Suppression d’une source, aliases restants, rechargement et concurrence ne forment pas encore un contrat produit.

- **Pools append-only.** La rétention des contenus variables n’est ni collectée ni bornée comme il le faudrait en production.

- **Coût global absent.** Index, textes, capacités libres, temporaires, fragmentation, historique et RSS complet ne sont pas dans les 2 624 octets de démonstration.

- **Architecture concurrente différente.** La sonde de faux partage multicœur ne représente pas le verrou d’écriture unique du Hub.

**Conclusion de revue :** V6 répond « comment ranger et indexer des structures Rust ? ». Elle ne répond pas encore « comment faire vivre MQTT, la garde, D13, les agrégats et les workflows dans Moli ? ». V6-KIMI répond à cette deuxième question sans jeter la première.

| Sujet | V6, prototype | V6-KIMI, proposition | Pourquoi |
| --- | --- | --- | --- |
| Identité | UUID installation + nouvel ID u64 | DeviceId / PointId persistants ; catalog.id unique ; handles internes dérivés | Les identifiants numériques existent déjà dans l’historique et D13. |
| Valeurs | Row96 pour tous les objets | Value typée et structures par responsabilité | Un lieu, une mesure, une action et une exécution n’ont pas les mêmes invariants. |
| Calculs | Calc48 et nouvel ordonnanceur | K1 pour le courant, K3 pour la durée, moli-rollup pour le temps | Trois contrats différents déjà testés, au lieu d’un quatrième moteur. |
| Graphes | Edge24 + CSR général | Index métier ciblés, CSR seulement si le profilage le justifie | La garde et les relations ne sont pas interchangeables. |
| Précédent | previous_payload sur chaque ligne | last propre aux transitions ; historique pour le passé ; précédent global seulement si un consommateur l’exige | Le besoin est réel pour from et les seuils, pas nécessairement pour chaque objet. |
| Persistance | Format explicite à écrire | D13 : Turso, journal immuable, archive ; caches dérivés | Aucune deuxième séquence ou vérité durable. |

<a id="modele"></a>

03Modèle cible

## Quatre mémoires, quatre propriétaires.

Plutôt que sept régions logiques, V6-KIMI distingue les objets par leur durée de vie, leur autorité et leur chemin de mutation. Cela évite qu’un cache devienne accidentellement une vérité métier.

A · CATALOGUE

### Définitions

`Arc<Device>`, `PointSpec`, labels, pilotes, plans et contrats. Partagés, remplacés par nouvelle description, jamais confondus avec une mesure.

Autorité : pilotes + configuration validée.

B · OBSERVATIONS

### État courant

`Value`, réception, disponibilité et métadonnées de fraîcheur. Une seule observation canonique par point, sans JSON persistant.

Autorité : le Hub sous son verrou court.

C · PROJECTIONS

### Calculs et exécutions

Index inverses, agrégats, durées, scènes et runs de workflows. Chacun garde ses propres bornes et sa sémantique.

Autorité : moteurs déterministes spécialisés.

D · DURABLE & TRANSPORT

### Preuves et messages

Turso, outbox, fichiers métier, archive Parquet, bus et buffers. Les données ont un propriétaire et une échéance explicites.

Autorité : D13 et les fichiers métier, jamais un dump mémoire.

**Définitions**Quel est ce point, qui le possède, quelles unités et quels droits ?

→

**Observation unique**Quelle est la dernière valeur réellement reçue ?

→

**Projections**Quelles vues, calculs et workflows en dérivent ?

Le durable entoure ce chemin : chaque écriture destinée à l’historique suit le contrat D13 ; les lectures et publications utilisent des instantanés cohérents, jamais des pointeurs de `Vec`.

### La règle d’or

**Une vue ne devient pas une nouvelle mesure parce qu’elle possède un nouvel identifiant.** Un alias résout la source. Un résultat calculé, lui, a une nouvelle valeur, une provenance et une fraîcheur propres. Une exécution de workflow reste hors des deux : c’est un enregistrement de travail, avec cause, état d’avancement, lignée et résultat.

<a id="mqtt"></a>

04MQTT → mémoire

## Le message est transformé au bord, puis oublié.

La bonne place de la conversion est l’adaptateur qui connaît l’appareil et son contrat. Le broker transporte ; le pilote comprend ; le Hub conserve. Une réplication MQTT, si elle existe un jour, préserve les messages natifs et ne refait pas leur canonisation.

**1 · PAQUET**`topic + payload + retain`Entrée hostile, taille limitée.

**2 · ROUTAGE**`catalog.by_name`Friendly name mutable ; IEEE reste l’identité.

**3 · CODEC**`entry.decode`Clés connues, enum, booléens, chemins composés.

**4 · HUB**`set_state`Valeur typée, état unique, fraîcheur renouvelée.

**5 · PROJECTIONS**`bus + index`Changement publié ; calculs et workflows ciblés.

### Ce qui reste en mémoire

- `Arc<Device>` et les spécifications partagées ;

- les valeurs `Value` typées, les textes en `Arc<str>` ;

- la disponibilité et les métadonnées nécessaires ;

- les index précompilés et les reçus réellement requis.

### Ce qui disparaît

- le buffer du paquet après décodage ;

- l’arbre `serde_json::Value` et les chaînes temporaires ;

- les champs inconnus ou sans contrat ;

- toute valeur demandée mais non encore confirmée par l’appareil.

### Le contrat actuel, vérifié

| Élément | Implémentation réelle | Conséquence KIMI |
| --- | --- | --- |
| Identité | DeviceId::new(instance, ieee) dans catalog.rs:104 | Ne jamais créer un appareil depuis son seul nom de topic. |
| Décodage | Entry::decode dans catalog.rs:145 | Conserver les codecs par contrat ; pas de conversion universelle. |
| Bornes | set_max_packet_size(4 MiB, 256 KiB) dans lib.rs:81 | Garder ces limites visibles et mesurer les pics de parsing. |
| Commande | Entry::encode puis QoS 1, retain = false dans lib.rs:243 | Validation et garde avant encodage ; jamais d’état forcé. |
| Retained sensible | Entrée keypad refusée si retenue dans keypad.rs:19 | Ne jamais rejouer une action ou un code à l’abonnement. |
| Luminosité | Domaine natif déclaré par chaque PointSpec (0..254 dans l’exemple étudié) | Pas de passage implicite à 0..100 ; conversion seulement par plan explicite et par appareil, pas dans le codec partagé. |

### Les types de messages n’ont pas la même durée de vie

| Message | État mémoire attendu | Republication / reconnexion | Interdit |
| --- | --- | --- | --- |
| Découverte bridge/devices | Catalogue remplacé après parsing valide ; appareils supprimés retirés. | Reconstruction des descriptions, pas invention d’état frais. | Identité dérivée du friendly name ou conservation d’un appareil supprimé. |
| État capteur | Observation courante unique ; réception renouvelée. | Le cache garde l’âge ; un retained n’est pas une mesure neuve. Exigence de révision : aujourd’hui le drapeau retain ne remonte pas jusqu’à record_state hors keypad — le faire remonter est un préalable avant tout pont. | Zéro ou vrai inventé en cas de champ absent ou de mauvaise unité. |
| Occurrence / bouton | Identité d’occurrence + journal, pas de booléen persistant. | Live-only, anti-doublon par requête ; jamais de rejeu d’un ancien appui. | Retained comme preuve d’une nouvelle intention. |
| Commande | Enveloppe limitée, échéance, journal, permis vivant. | Non retained ; échec ou délai sans exécution tardive. | Confondre try_publish réussi avec effet physique. |
| Disponibilité | Booléen séparé de la valeur et de la fraîcheur. | Hors ligne propage inconnu aux projections, pas false ou zéro. | Confondre appareil en ligne et mesure encore fraîche. |
| Historique | Pas de gros objet en mémoire ; requêtes bornées et pages. | REST + archive, SSE pour les deltas ; export découpé. | Un historique complet dans un seul message MQTT. |

### Commande : cinq vérités à ne pas fusionner

**Demande validée**Type, bornes, garde et permis.

→

**Acceptée localement**`try_publish` réussit la mise en file du pilote.

→

**Transport et observation**Broker, appareil et retour d’état sont distincts.

Une commande n’est donc pas « terminée » par un HTTP 200 ou un PUBACK : le journal décrit ce qui est réellement connu. L’état observé reste inchangé tant que l’appareil n’a pas répondu. Un ordre expiré, abandonné ou révoqué ne doit plus partir, et une réponse tardive ne le fait pas revivre.

**Choix de transport :** MQTT pour la télémétrie et les intégrations ; REST pour les commandes et lectures ; SSE pour l’état initial puis les deltas ; requêtes d’historique bornées et agrégées. Pas de MQTT navigateur direct contournant la garde, ni de WebSocket ajouté par habitude.

<a id="agregats"></a>

05Agrégats

## Recalculer peu de sources, plutôt que delta juste… sauf quand il est faux.

Le calcul incrémental `somme += nouvelle - ancienne` paraît séduisant. Il devient fragile dès qu’une source disparaît, change d’unité, expire, revient hors ligne, ou qu’un événement arrive en retard. Avec 32 sources au plus, le recalcul borné de K1 est une meilleure base de départ : simple, déterministe et déjà testé.

COURANT · K1

### Min / max / moyenne

Dernières valeurs utilisables, avec fraîcheur. `mean` est calculé avec mise à l’échelle et correction, pas avec une moyenne naïve qui déborde.

Résultat propre, horodatage source le plus ancien.

TEMPS · ROLLUP

### Moyenne pondérée

Les fenêtres utilisent les échantillons historiques et le temps pendant lequel chaque valeur est couverte. Une heure inconnue n’est pas une heure à zéro.

Autre algorithme, autres données, autre propriétaire.

DURÉE · K3

### Couverture explicite

Temps dans l’état, temps connu, temps inconnu, checkpoints persistants. Une interruption ne devient pas du temps observé.

Aucune substitution par `previous_payload`.

### Le pipeline d’un calcul courant

**1 · NORMALISER**`sources.sort + dédoublonner`Au plus 32 sources, définition validée.

**2 · FILTRER**`numeric + online + unité + fini`Ratios explicites uniquement.

**3 · VÉRIFIER LE TEMPS**`[observation, observation + max_age)`Égalité de fin = périmé.

**4 · CALCULER**`min | max | mean`Borné et reproductible.

**5 · PUBLIER**`Sample + source_ts`Null si aucune source valide ; jamais zéro.

### Anti-tempête sans polling obligatoire

- L’observation physique est écrite immédiatement.

- L’index inverse ne marque que les calculs concernés ; la file sale déduplique leurs identités.

- Le scheduler actif coalesce les vagues et applique l’ordre topologique, profondeur ≤ 16 et travail ≤ 8 192 lectures/arêtes.

- Le résultat n’est publié que s’il change ; la fraîcheur suit néanmoins les observations identiques.

Le « 50 ms » du corpus est donc une **option de réglage à mesurer**, pas une constante architecturale. Si une fenêtre est nécessaire pour une famille très bavarde, elle est bornée, configurable et ne retarde jamais les chemins critiques. Sans calcul configuré, aucune tâche périodique ne tourne.

### Et la somme ?

Ajouter `AggregateOp::Sum` est une petite extension du moteur existant, pas une raison de créer `Calc48`. La proposition est de réutiliser les mêmes entrées et de refuser tout débordement non fini.

- Recalculer les 32 valeurs au lieu d’appliquer des deltas non prouvés.

- Conserver les mêmes règles d’unité et de fraîcheur.

- Distinguer **somme de puissances instantanées (W)** et **énergie sur une période (Wh)** : la deuxième appartient à l’intégration temporelle et à `moli-energy`, pas à `Sum`.

- Ne passer à l’incrémental que si un banc prouve le besoin et couvre retraits, restaurations et corrections tardives. Le banc arithmétique de la sonde (debug) mesure le recalcul de 32 sources à ≈ 2 344 ns contre ≈ 19 ns pour le delta, sans allocation dans les deux cas : le gain existe, la preuve de sûreté reste à écrire.

**Le cache du résultat n’est pas une observation nouvelle.** Il est recalculé au démarrage, exclu du cache périodique et porte la plus ancienne date des sources réellement utilisées. Une modification de définition ne rétrodate pas sa publication ; `ts` et `source_ts` restent distincts.

<a id="workflows"></a>

06Workflows

## Le déclencheur se souvient. La condition relit le présent.

Les workflows n’ont pas besoin d’un état global « précédent » pour chaque objet. Ils ont besoin d’une mémoire de transition, d’une cause bornée et d’un accès cohérent à l’état courant au moment d’évaluer une condition.

| Moment | Donnée utilisée | Propriétaire actuel | Décision KIMI |
| --- | --- | --- | --- |
| Avant un changement | Dernière valeur vue | Automations::last | Conserver cette mémoire spécialisée ; ne pas ajouter une précédente universelle. |
| when_state.from | Valeur précédente + valeur reçue | on_state dans engine.rs:351 | Une première valeur n’est pas une transition. Les types sont comparés canoniquement. |
| Franchissement de seuil | was_in contre now_in | Idem | Ne pas recalculer un faux historique ; les valeurs Null restent non numériques. |
| Condition if ou wait_for | Valeur actuelle | hub.state dans run.rs:594 | Une attente ne fige pas une ancienne valeur. |
| Cause d’un run | why , occurrence et corrélation | Run dans run.rs:19 | Pas de copie complète du Hub ; conserver seulement la cause utile. |
| Action | Cible physique, garde, permis | hub.command_* | Annulation possible jusqu’à l’émission ; réponse et état observé séparés. |

### Deux files d’événements, deux contrats

**États ordinaires.** Le Hub n’émet pas de changement pour une valeur identique, mais une observation identique rafraîchit néanmoins les calculs et la fraîcheur. Une pulsation explicite est un autre contrat : elle peut produire un événement répété, en plus de son occurrence dédiée. Les workflows d’état utilisent `last` pour détecter les transitions.

**Occurrences.** Deux appuis identiques sont deux événements. La consommation est enregistrée avant les actions, en direct au plus une fois. Une ancienne occurrence ne doit pas activer une nouvelle version après une attente de persistance.

### L’optimisation réellement utile : indexer les déclencheurs d’état

`on_state` parcourt aujourd’hui chaque déclencheur de chaque automatisation active. Le bon remède n’est pas un graphe `Edge24` universel : c’est un index `PointId → déclencheurs actifs`, reconstruit avec la même discipline de versions que `occurrence_index`.

| Exigence | Contrat proposé |
| --- | --- |
| Version et activation | Chaque entrée conserve empreinte, activation et identité du déclencheur ; une ancienne définition ne reçoit pas un événement appartenant à une nouvelle activation. |
| File déjà consommée | Une mise à jour de l’index ne « relit » pas les valeurs et ne change pas last pour les événements déjà en attente. |
| Perte du bus | Lagged provoque la resynchronisation explicite et remember_all , sans inventer les occurrences manquées. |
| Mesure | Comparer travail par observation, latence de propagation et mémoire de l’index, avec 0, 1 et 400 automatismes, puis des points sans abonné. |

**La garde ne disparaît jamais dans une vue.** Un workflow validé agit comme `Origin::Automation`, avec la lignée et le permis correspondants. La cible physique est résolue avant chaque effet, et aucun verrou du modèle n’est conservé pendant une attente réseau, humaine ou de minuterie.

<a id="virtuels"></a>

07Appareils réels et virtuels

## « Virtuel » n’est pas un type unique. C’est une composition à expliciter.

Le corpus distingue déjà les pointeurs des valeurs calculées. Le code ajoute les composites comme les luminaires : ils possèdent des points dérivés et un traducteur de commandes. V6-KIMI conserve ces distinctions au lieu de réduire tous les virtuels à `Alias32`.

| Objet | État propre ? | Commande possible ? | Disponibilité / suppression | Exemple |
| --- | --- | --- | --- | --- |
| Appareil physique | Oui, observations du pilote | Oui, via propriétaire et garde | Disponibilité du pilote ; retrait retire état et index | Capteur IEEE Z2M, appareil HTTP |
| Alias / vue | Non : résolution de la source | Seulement par résolution vers la source physique | Suit explicitement la source ; source absente → indisponible, jamais zéro | Température d’une pièce exposée ailleurs |
| Calcul | Oui, valeur dérivée + provenance | Lecture seule en général | Exclusions/péremption ; recalcul au démarrage | Moyenne K1, durée K3 |
| Composite virtuel | Oui, projection des membres | Oui, traduite en ordres bornés vers les membres | Politique explicite ; liens inverses mis à jour | Luminaire lumieres:* |
| Action / binding | Non : occurrences et journal | Oui, avec identité d’occurrence et garde | Pas d’état « pressé » persistant | Bouton, « Identifier » |
| Exécution de workflow | Run, cause, étape, résultat | Effets via la garde et le permis | Annulation par lignée ; reprise limitée au contrat | Run d’un graphe validé |

### La résolution d’un alias, sans illusion de gratuité

```text
PointId de la vue
  → annuaire unique (et éventuellement handle + génération)
  → ViewSpec { source, policy, presentation }
  → observation canonique de la source
  → disponibilité et droits de la cible physique
```

- Aucune `Sample` nouvelle pour un alias ; aucune allocation de fiche d’état à la lecture.

- Les chaînes d’alias sont aplaties à la configuration ; les cycles sont refusés.

- Les calculs peuvent, eux, dépendre d’autres calculs via le DAG K1 borné à 16 niveaux.

- La suppression d’une source invalide la vue et les index. Aucun ancien handle ne désigne un remplaçant.

- La disponibilité d’un composite est une politique explicite (`any`, `all` ou règle métier), jamais une supposition.

### Zones : une sélection, pas une commande générique

Une pièce ou une zone ne devient pas automatiquement un appareil virtuel commandable. D12 impose déjà que « éteindre la pièce » vise les lampes et luminaires, jamais la télé, l’enceinte ou les prises. La sélection doit donc conserver sa sémantique et les pièces protégées de chaque cible.

**Une zone est un `SelectionSpec` borné** : membres explicites, types de points autorisés, déduplication des identités, expansion des pièces protégées et refus des cibles croisées. Le CSR peut accélérer son parcours ; il ne décide jamais quelles actions sont sûres.

<a id="identite"></a>

08Identités et annuaire

## Les noms restent l’identité. Les numéros restent des adresses logiques.

Le projet possède déjà deux représentations complémentaires : les identités stables `DeviceId`/`PointId` et les identifiants numériques de l’historique. D13 conserve ces derniers dans `catalog(id, point)`, avec les mêmes IDs au retour arrière. Il ne faut pas introduire un troisième système parallèle.

**PointId persistant**API, définitions, labels, historique, archive

↔

**catalog.id**Entier durable, écrit avant usage et conservé par D13

→

**Handle interne**Index + génération éventuelle, dérivé de l’annuaire

### Règles non négociables

- L’annuaire a **un seul propriétaire** et une écriture durable avant le premier usage.

- Un ID annulé par transaction ne doit pas être réattribué à un autre point ; l’implémentation actuelle le documente déjà dans `store.rs:352`.

- Au redémarrage, le nom reconstruit le handle ; le handle seul ne prouve rien.

- Un handle n’est jamais une identité publique, une adresse mémoire ou un pointeur de `Vec`.

- Un handle périmé est refusé après suppression/réemploi ; l’épuisement est une erreur, jamais un rebouclage.

### Si MQTT porte aussi un numéro

La décision antérieure V2 autorise le numéro **en plus du nom**, jamais à sa place. Le client qui ne connaît pas ce numéro redemande la méta ; il ne devine pas.

Cela ne justifie pas de faire transiter les numéros d’annuaire par les ponts d’intégration. Le pont de la section « Ponts MQTT réels mesurés » rejoue les messages natifs avec leur provenance ; les numéros restent une méta servie par l’API. Le contrat reste à versionner avec ses abonnés et son mécanisme de resynchronisation.

### Pourquoi ne pas utiliser seulement u64 ?

D13 réserve 19 bits au point dans la clé d’un relevé. Le mapping doit donc respecter cette borne et rester identique au rollback. Un nouvel ID `u64` indépendant ajouterait une conversion supplémentaire et un risque de divergence.

**Optimisation pragmatique :** avant de généraliser les handles, ajouter une lecture empruntée de `PointId` qui évite de reformer un `DeviceId` à chaque split, et réutiliser les identifiants déjà présents dans les descriptions. Le gain se mesure d’abord ; l’annuaire compact se déploie ensuite seulement là où il sert.

<a id="memoire"></a>

09Mesures et copies

## Le layout compte. Les copies du chemin comptent davantage.

### Mesures KIMI des types actuels, pas un budget RAM

Ces tailles ont été obtenues avec `size_of`/`align_of` sur macOS ARM64, Rust 1.91. Elles décrivent les conteneurs, pas le contenu des tas, les capacités ou la RSS. Elles empêchent une comparaison naïve entre `Sample` et `Row96`.

| Type actuel | Taille | Alignement | Lecture |
| --- | --- | --- | --- |
| DeviceId / PointId | 16 o | 8 o | Handle Arc<str> , pas les octets de la chaîne. |
| Value | 24 o | 8 o | Variant typée ; texte partagé séparément. |
| Sample | 32 o | 8 o | Valeur + un timestamp ; aucun précédent. |
| Option<Sample> | 32 o | 8 o | Niche du compilateur, pas une promesse portable. |
| PointSpec | 112 o | 8 o | Description et contraintes ; comparaison possible avec V6 seulement à périmètre égal. |
| Device | 160 o | 8 o | Description conteneur, hors points et chaînes. |
| Arc<Device> | 8 o | 8 o | Partage déjà présent ; le clone incrémente un compteur atomique. |

[La référence Rust](https://doc.rust-lang.org/reference/type-layout.html) rappelle que la taille inclut le padding et que le layout `Rust` ordinaire n’a pas de garantie portable. Les offsets V6 sont donc des preuves sur une cible, pas un format de fichier. `repr(C, align(N))` augmente aussi la taille au prochain multiple de `N`.

### Comparaison du moteur intégré existant, 496 appareils synthétiques

Le banc V5 lie les vraies crates et le vrai moteur d’automatismes. Les trois layouts sont des adaptateurs de rejeu, **pas trois implémentations du Hub**. Cela mesure le coût d’un adaptateur, pas la promesse d’une migration.

Disposition à comparer
      

CAPTURE V5 · COMPTAGE

<a id="layout-metrics"></a>

<a id="layout-bars"></a>

| Layout | Adaptateur vivant | Vivant final processus | Anonyme stable | Portée |
| --- | --- | --- | --- | --- |
| uniform96 | 218 240 o | 2 907 447 o | 3 522 560 o | Référence du banc, 3 rondes agrégées dans la capture. |
| compact64 | 170 624 o | 2 859 831 o | 3 477 504 o | −47 616 o sur l’adaptateur et le vivant final ; environ 1,64 % du final. |
| columns | 234 112 o | 2 923 317 o | 3 543 040 o | Plus coûteux ici que compact64 ; pas de classement universel. |

La différence entre uniform96 et compact64 est réelle, mais limitée par rapport au processus. Cela justifie la règle KIMI : **profiler les chemins et les propriétaires avant de changer chaque ligne**. Source : [capture intégrée V5](../../../tests/benchmarks/moteur-integre-banc/sorties/campagnes/20261025T140712Z/resultats.json).

### Trois chantiers qui précèdent Row96/128

01

### Vues sans copie profonde

`Model::view` clone `BTreeMap<Arc<str>, Sample>` pour chaque appareil (`hub.rs:2841`). Évaluer d’abord des vues empruntées pour la sérialisation synchrone et des instantanés `Arc` seulement quand la durée de vie l’exige.

`Arc::make_mut` est une option, pas une réponse automatique : un appareil muté pendant qu’un snapshot existe paierait une copie.

02

### Chemins sans allocations

`PointId::split` reconstruit un `DeviceId` ; `PointId::new` formate une nouvelle chaîne. Une vue `split_ref`, des recherches empruntées et des clés déjà internées réduisent le travail sans changer le contrat public.

Cibler d’abord `record_state`, `hub.state`, `rooms_of` et les boucles de calcul.

03

### Index au bon niveau

Indexer les déclencheurs `when_state`/`when_threshold` et réutiliser les index inverses K1/K3/luminaires avant toute généralisation CSR.

Un accès direct utile bat une nouvelle structure sophistiquée appliquée au mauvais problème.

### Concurrence : ne pas optimiser un problème inexistant

Le Hub utilise un `RwLock` de modèle, avec des mutations centralisées et des règles d’ordre documentées entre modèle et signaux. Les sondes V6 sur quatre écrivains et le faux partage sont utiles pour comprendre le cache, mais elles ne démontrent pas qu’il faut fragmenter le Hub ou ajouter des atomiques.

La règle reste : pas de réseau, de disque, d’attente humaine ou d’`await` sous le verrou du modèle ; préparer un instantané, libérer, puis calculer/sérialiser/transmettre. [Tokio documente aussi une politique équitable de préférence aux écrivains](https://github.com/tokio-rs/tokio/blob/master/tokio/src/sync/rwlock.rs), différente de l’implémentation dépendante de l’OS de `std::sync::RwLock` : changer de verrou n’est pas une optimisation neutre.

<a id="persistance"></a>

10Persistance et reprise

## La mémoire se reconstruit. Elle ne devient pas le format de sauvegarde.

| Objet | Vérité durable | Au redémarrage | À ne pas faire |
| --- | --- | --- | --- |
| Descriptions et labels | Configuration, labels.toml , définitions validées | Republication et reconstruction des index | Inférer l’identité depuis un nom ou une position. |
| Observations | Cache actuel + historique D13 | Âge original conservé ; jamais présenté comme frais | Restaurer une observation calculée comme si elle était mesurée. |
| Calculs K1 | Définitions validées | Recalcul depuis les sources ; exclusions si invalides | Restaurer directement leur valeur projetée. |
| Durées K3 | durations.json et checkpoints | Intervalle ouvert fermé au checkpoint ; nouvelle observation requise | Compter l’arrêt comme du temps connu. |
| Runs et occurrences | Fichiers métier versionnés et reçus | Interruption signalée, effets non rejoués aveuglément | Confondre reprise et seconde exécution. |
| Historique et archive | Turso récent, outbox, journal immuable, Parquet | Reprise par durable_upto / published_upto / generation | Recréer une séquence parallèle ou reconstruire depuis des tables mutables. |
| Handles internes | Non persistés ; seule l’annuaire catalog.id fait foi | Recréés depuis les identités stables | Sérialiser repr(C) , HashMap ou adresses. |

D13 est une architecture cible en cours de déploiement par lots, pas une affirmation que tous les chemins sont déjà migrés. Le service d’archive est distinct ; le récent, l’outbox et les lectures gardent leurs tickets et leurs preuves. Voir [ARCHITECTURE, D13](../decisions/historique-adr.md) et [Historique & énergie](../reference/historique-energie.md).

**Point critique de toute migration :** observation, publication du bus et admission dans l’outbox doivent conserver un ordre et une identité cohérents. La V6 ne couvre pas cette transaction. Elle doit être conçue avec D13, pas ajoutée après la `Bank`.

<a id="migration"></a>

11Migration par portes

## On avance par preuves réversibles. Pas par grande réécriture.

**PHASE 0 · BASE**

**Mesurer sans changer la sémantique.** Toolchain 1.99.1, tests complets, capture intégrée actuelle, copies de snapshots, allocations par observation et budget D13. Aucune optimisation acceptée sans scénario reproductible.

**PHASE 1 · FLUX**

**Petites modifications à faible risque.** `split_ref`/recherches empruntées, vues de lecture sans copie profonde, index des déclencheurs d’état. API, messages et comportement inchangés. Adopter seulement si le gain est répétable et les budgets restent verts.

**PHASE 2 · ANNUAIRE**

**Unifier les handles avec `catalog.id`.** Une seule source d’allocation, tests de non-réutilisation, restart, suppression et rechargement. Déployer dans les chemins chauds qui en bénéficient, pas comme nouvelle API publique.

**PHASE 3 · VUES**

**Formaliser `ViewSpec` seulement si le besoin produit est confirmé.** Alias aplatis, disponibilité explicite, suppression, garde et notifications. Les composites existants migrent au cas par cas ; aucune zone générique commandable.

**PHASE 4 · LAYOUTS**

**Comparer Row64/Row96/128 sur le vrai moteur.** Inclure toutes les charges, la reconstruction, la persistance, les pics et la cible ARM64. Le faux partage multicœur n’entre en discussion que si la concurrence réelle le démontre.

### Conditions d’arrêt

- Un gain limité à un microbenchmark, absent du chemin intégré : on documente et on s’arrête.

- Une nouvelle structure exige deux vérités durables, un second scheduler ou un second allocateur : on la refuse.

- Une régression > 20 %, un dépassement de budget ou une perte sémantique : on revient au jalon précédent.

- Un cas de suppression, d’unité, de reconnexion ou de reprise non défini : la phase ne se termine pas.

### Budgets inchangés

| Mesure | Plafond du projet | Preuve attendue |
| --- | --- | --- |
| Mémoire anonyme | ≤ 32 Mio | memory.stat du cgroup, stable et pic, pas size_of ou un total de zones. |
| CPU au repos | ≤ 0,5 % | Aucun client, régime stabilisé, aucune tâche inactive ajoutée. |
| API | p95 listes ≤ 25 ms ; santé ≤ 5 ms | Mesures de bout en bout, avec vues et persistance actives. |
| Démarrage | ≤ 2 s jusqu’à sain | Reconstruction et rechargement inclus. |
| Image | ≤ 40 Mo | Image réelle ARM64, symboles conservés. |

Voir [PERFORMANCE.md](../tests/budget-performance.md) et la [documentation cgroup v2](https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html) pour `memory.current`, `memory.peak` et `memory.stat`.

<a id="ponts"></a>

12Ponts MQTT mesurés sur deux brokers réels

## Plusieurs brokers personnels, un seul Hub qui garde la vérité.

Un équipement qui ne parle que MQTT sur son propre broker (Home Assistant, DarwinMQTT, un capteur autonome) ne doit pas devenir une exception : un **pont d’intégration** s’abonne à chaque broker externe, transforme chaque message une fois au bord, puis le rejoue dans le Hub de Moli avec une provenance explicite. Ce n’est pas une haute disponibilité : rien n’est répliqué, la garde et les sessions restent locales. Une sonde Rust réelle (`tests/experiments/mqtt-live-probe`) a vérifié ce chemin de bout en bout contre deux brokers Home Assistant réels, en lecture seule, sans publier aucun ordre, sans écrire aucun fichier et sans exporter aucun topic, nom ou valeur.

### Correction d’un chiffre : 68 n’était pas le nombre d’appareils

68

**entrées du catalogue Z2M d’un broker** — les appareils annoncés par `bridge/devices`, rien de plus. Ce n’est ni le total de la maison, ni le total des entités.

74

**groupes d’appareils distincts dans la découverte HA** du même broker (identités `dev.ids`/`cns`, jamais exportées) — jusqu’à 21 entités sur un seul appareil ; 27 sur le second broker.

692

**configurations d’entités HA**, pas 692 appareils : 319 capteurs, 76 selects, 70 métadonnées `device_automation` (des déclencheurs, pas des automatismes), 47 boutons…

96

**appareils sur le Hub partagé avec deux brokers distincts** = 68 + 26 importés sans collision + 2 agrégats synthétiques. La coexistence multi-ponts est prouvée, IDs clients uniques, aucune erreur de transport.

Le nombre total d’appareils d’une maison n’est pas mesurable depuis le seul MQTT : les automatismes internes de Home Assistant et les intégrations sans MQTT ne laissent aucune trace sur le broker. Aucun comptage MQTT ne sera présenté comme un inventaire de la maison.

### La découverte dominante : Home Assistant publie tout, par mqtt_statestream

L’audit élargi (`--all-topics`, souscription `#` explicite, pas le défaut) a répondu à la question « d’où viennent tous ces messages » : sur le broker principal, **7 310 des 8 002 messages de la famille `homeassistant` appartiennent à `mqtt_statestream`** — l’intégration que l’utilisateur avait activée (`base_topic: homeassistant/statestream`, attributs et horodatages inclus). Chaque entité HA incluse y est reflétée : `…/state` (821 messages) plus chaque attribut en topic retained individuel (6 489 messages), profondeur 5 quasi uniforme. Le second broker présente le même motif. Conséquence directe pour Moli : **un pont qui sait lire `homeassistant/statestream/#` atteint toutes les entités de HA**, y compris celles sans découverte MQTT (capteurs template, entrées, automatisations vues comme états), avec des payloads majoritairement scalaires (3 168 chaînes JSON, 2 065 textes libres, 1 147 nombres sur la fenêtre mesurée).

| Mesure (30 s, lecture seule) | Broker A | Broker B | Conséquence pour Moli |
| --- | --- | --- | --- |
| Messages / retained | 8 584 / 7 034 | 2 954 / 2 934 | Le broker est surtout un magasin retained : tout arrive d’un coup à l’abonnement. Un retained reçu n’est pas une mesure neuve. |
| Familles de topics | homeassistant 8 002 · zigbee2mqtt 371 · $SYS 167 · autres 44 | homeassistant 2 896 · zigbee2mqtt 55 · alarmo 3 | La configuration est un flux vivant, pas un import unique ; la famille alarmo n’existe que sur le broker B. |
| Groupes d’appareils / entités HA | 74 / 692 | 27 / 267 | Deux ordres de grandeur distincts : appareil, entité, topic. Ne jamais les confondre dans un comptage. |
| Topics d’état / partagés | 92 / 74 | 29 / 28 | 74 topics portent plusieurs points : un topic n’est jamais une identité de point. |
| Payload maximal observé | 511 238 o | 343 689 o | Confirme la borne entrante de 4 Mio ; les gros objets existent réellement. |
| Traitement (binaire debug) | p50 ≈ 241 µs/message, hub_apply p50 ≈ 6,9 µs | p50 ≈ 391 µs/message | Le chemin parse → decode → hub tient largement le débit observé ; aucune erreur de transport. |
| Agrégat K1 réel (≈20 sources °C) | 91 contrôles · 0 écart | 98 contrôles · 0 écart | Le moteur calculé actuel est vérifié à parité avec un recalcul naïf de référence, sur données réelles des deux brokers. |
| Abonnements acceptés / refusés | 2 / 0 | 2 / 0 | En audit, un wildcard suffit ; en production, le pont souscrit les préfixes configurés, jamais # par défaut. |

### Le pont proposé : bidirectionnel, borné, avec provenance

### Entrant (broker externe → Moli)

- Chaque broker externe est une `InstanceId` distincte : la provenance est structurelle ; en collision de nom, on ne fusionne jamais par topic ni par nom — l’identité reste `DeviceId(instance, identifiant natif)`.

- La découverte HA est consommée comme un catalogue vivant : tombstone = retrait, pas oubli ; `statestream` fournit les entités sans découverte.

- Textes libres (titres de musiques, applications, programmes) : bornes explicites de longueur, jamais transformés en énumérations ; les énumérations restent fermées (`enum_options` observées : 76).

- Un retained rejoué à l’abonnement est marqué comme tel : aujourd’hui `record_state` ne reçoit pas le drapeau `retain` hors keypad — le faire remonter est un préalable.

- `expire_after` et `force_update` sont absents des configurations observées, mais le pont doit les honorer : une mesure expirée devient inconnue, pas figée.

### Sortant (Moli → broker externe), sélectif

- Republication d’états choisis, jamais du bus entier ; anti-boucle : un message entrant par un pont ne repart jamais par ce pont.

- Une commande reçue d’un broker externe n’est jamais `Origin::Ui` : elle entre par le chemin de commande ordinaire, avec garde et permis.

- Codes, PIN et gabarits de commande d’alarme : jamais stockés, rejoués ni journalisés.

- Actions système d’un hôte (volume, veille, arrêt via DarwinMQTT/macOS) : mêmes règles qu’une commande physique, pièces protégées comprises ; pas d’état optimiste publié avant confirmation.

### Alarme : vérifiée, et à relire ainsi

Aucune configuration `alarm_control_panel` MQTT Discovery n’existe sur aucun des deux brokers ; la famille `alarmo` n’apparaît que sur le broker B (3 messages, contenus non exportés). Autrement dit : l’alarme bien configurée existe dans Home Assistant, mais ne publie son état que sur un seul des deux brokers — le pont doit donc traiter la présence d’un flux comme une donnée de configuration, pas comme une hypothèse. Si Alarmo est activé ailleurs, son contrat public impose le traitement le plus strict : état retained en lecture, événements non retained, commandes avec code jamais transportées par Moli.

### Différence observée entre les deux brokers

Les deux brokers de la passe 17 sont des Mosquitto de Home Assistant avec le même compte de test, mais ils ne se comportent pas pareil : sur le broker A, chaque publication du pont revient sur sa souscription (32 aller-retours sur 32) ; sur le broker B, **aucune** publication du pont n’est revenue (12 publiées, 0 écho, 0 commande auto-test reçue), sans aucune erreur de transport. L’hypothèse à vérifier est côté broker B (ACL ou configuration qui filtre les écrits du compte) ; la leçon pour Moli tient déjà : **le pont doit mesurer par broker si ses écrits reviennent**, et signaler un broker qui accepte les lectures mais pas les écrits, au lieu de croire que la publication a réussi.

### Les types de valeurs réellement stockés, mesurés

La sonde classe chaque point du catalogue Z2M réel selon le `Kind` Moli qu’il produit, et chaque valeur appliquée au Hub selon sa forme `Value`. C’est la réponse mesurée à « quels types doit stocker une box domotique » : quatre formes scalaires suffisent au chemin chaud, le reste est du contrat (bornes, énumérations fermées) porté par `PointSpec`, pas par de nouvelles structures.

| Kind du catalogue réel | Points | Rôle |
| --- | --- | --- |
| numeric (entier ou décimal, borné) | 333 | Mesures et réglages : Value::Int quand c’est entier, Value::Float sinon. |
| enum (valeurs fermées) | 124 | Listes HA select : ensemble fini connu à la configuration, jamais ouvert à l’exécution. |
| binary (booléen) | 113 | Contacts, présence, états on/off. |
| text (libre) | 11 | Le plus rare : à borner en longueur, jamais à énumérer (titres, applications, programmes). |

| Valeur appliquée au Hub | Occurrences (30 s) |
| --- | --- |
| int | 783 |
| text | 313 |
| bool | 301 |
| float | 170 |
| null (inconnu explicite) | 150 |

Côté payloads bruts (tous topics confondus) : 3 168 chaînes JSON, 2 065 textes libres, 1 147 nombres — la domination du texte vient de `statestream` et des attributs, pas des points Z2M. Les deux vues sont nécessaires : le `Kind` borne ce que Moli stocke ; la forme brute borne ce que le pont doit savoir lire.

**Correction de périmètre du POC — 26 octobre 2026.** L’arbre à 15 nœuds décrit ci-dessous était une partition synthétique par hachage ; il ne représentait ni les vraies pièces ni leurs étages. Le miroir initial ne couvrait que le catalogue Z2M et son affichage résumait incorrectement les appareils multicanaux. La projection corrigée lit le registre Home Assistant et statestream : identités natives stables, tous les canaux décrits avec leurs propres libellés/unités/valeurs, parent réel de chaque pièce, génériques conditionnels avec couverture connue/inconnue. Le mode `--virtual-tree` utilise désormais cette projection POC distincte de K1. Les temps de transformation, calcul/préparation et aller-retour MQTT, les volumes et le débit sont prévus en retained par pont. **La projection V3 est relue indépendamment sur le broker A ; l’accès du compte de test au préfixe virtuel du broker B reste à résoudre. Les anciennes mesures ne valident pas cette nouvelle chaîne.** Voir [le contrat actuel de la sonde](../../../tests/experiments/mqtt-live-probe/README.md).

### Contrat MQTT virtuel V3 : la hiérarchie est dans les données

La correction du POC remplace la partition synthétique par le registre réel. Une maison est identifiée par l’identité stable de son installation, les pièces portent leur vrai `parent`, et les appareils décrivent tous leurs canaux. La racine est `moli-probe/maison/<id>/` : `config` contient la description complète ; `canal/<id>/state` contient la valeur du seul canal modifié ; `noeud/<id>/state` les génériques ; `systeme/state` les compteurs et temps moyens. Les IDs sont indépendants des noms et de l’ordre des ponts. Les IDs locaux sont qualifiés par la maison. Le topic est une adresse canonique par ID ; le lien `parent` porte l’imbrication réelle, sans changer l’adresse lors d’un renommage ou déplacement. Plusieurs sources dans une même maison exigent un rattachement explicite, pas une déduction depuis le broker.

Une interface s’abonne au MQTT virtuel, reçoit le manifeste et les retained courants dans un ordre quelconque, résout les références, puis traite les seuls changements. **MQTT transporte les publications ; c’est la projection qui produit le différentiel.** Les noms, unités et paramètres acceptés ne sont plus répétés dans chaque état. Le manifeste repart à l’initialisation ou lors d’un changement de description. Les températures d’eau, consignes et diagnostics ne deviennent pas des températures ambiantes ; les couvertures connues/inconnues restent visibles.

| Information | Où elle vit | Quand elle est envoyée |
| --- | --- | --- |
| Noms, unités, parents, listes d’applications, contrats et bornes de commandes | Description froide, en mémoire ou fichier privé selon le propriétaire de la donnée | Instantané initial retained, puis modification réelle de description |
| Valeur typée, qualité et réception d’un canal | État actif et index de routage | Changement de valeur/qualité ; retained par canal |
| Moyennes, nombres d’ouvertures, éclairages et chauffages actifs | Calcul déterministe sur les canaux de la portée réelle | Résultat changé, avec couverture ; membres et unités dans le manifeste |
| Ordres humains | Paramètres bornés selon le contrat disponible | Sur intention explicite, jamais retained ni rejoués comme un état |

Dans le POC, un fichier temporaire privé 0600 sert de description froide ; les chaînes de noms sont libérées du modèle actif. Cela ne supprime ni les index, ni les unités utiles aux calculs, ni les temporaires de sérialisation, ni le cache de pages de l’OS. Un fichier sur tmpfs ne réduit pas la RAM totale. **Cette projection JSON ne constitue pas une implémentation Row64.** Le README décrit les bornes et la distinction entre mémoire allouée, pic et RSS.

**Ne pas déplacer le coût hors du tableau.** Le POC publie encore un manifeste retained dans Mosquitto. Libérer les noms du processus de projection ne prouve pas que la RAM totale baisse : le cache retained du broker, les temporaires et les pages de fichiers restent à mesurer. Pour le MQTT virtuel embarqué cible, la retenue doit être une vue de la donnée canonique, pas une seconde collection de payloads JSON.

| Propriétaire de description | Représentation cible | RAM permanente utile |
| --- | --- | --- |
| Pilote natif / modèle d’appareil connu | Descripteur partagé en données statiques du programme | Référence de modèle ; pas une copie des noms et contrats pour chaque appareil |
| Profil déclaratif, noms humains, hiérarchie | Fichier privé, versionné, indexé par IDs stables | Petit index et offsets utiles au routage ; description lue à froid |
| Catalogue dynamique d’applications | Catalogue borné sur disque, associé aux IDs natifs et à une révision | Handle de l’application courante et disponibilité ; liste complète hors état actif |
| Abonnement d’une interface | Parcours de l’instantané cohérent : manifeste froid puis valeurs actives ; ordre de livraison indépendant côté client | Tampon d’envoi borné. Le futur écrivain devra transmettre par blocs sans reconstruire tout le JSON en RAM |

La lecture/transmission par blocs et le fournisseur retained du broker embarqué restent une cible d’architecture. Le POC utilise encore `serde_json` et `rumqttc`, donc un document temporaire complet lors de l’envoi. La ligne de canal de cette projection JSON occupe 256 octets hors allocations ; elle n’est pas la Row64 de l’étude.

### Interactions retrouvées : éclairages groupés et réglages réels

Les luminaires d’une pièce partagent une tuile : clic simple pour basculer, clic droit ou appui prolongé pour la liste de chaque luminaire. Sur une lumière seule, le clic bascule et le clic droit ouvre les réglages. Les curseurs suivent les bornes déclarées, notamment l’échelle 254 de certaines sources. Les messages de commande sont non retained et le retour d’état confirme l’effet. Les tests navigateur utilisent un transport simulé : aucun appareil réel n’a été commandé.

Les actions du POC utilisent les commandes MQTT natives déclarées par les sources. Le futur routage par des topics de commande virtuels doit passer par le Hub et sa garde, avec une origine externe ; ce raccordement de production n’est pas livré par cette sonde. Une capacité absente reste indisponible.

### Apple TV : des scalaires courts, du texte borné et un catalogue froid

L’observation réelle trouve une Apple TV parmi 37 lecteurs médias : identifiant d’application de 16 octets, nom de 7 octets, titre de 21 octets, horodatage de position de 32 octets, et catalogue de 33 applications dont le nom le plus long fait 20 octets. Ce sont des longueurs observées sur un instantané, pas des maxima universels. La sonde publie les champs médias et garde le catalogue `source_list` dans la description. Les textes restent bornés à 4 Kio.

| Champ | Représentation cible à expérimenter | Coût de la valeur, hors ligne/index |
| --- | --- | --- |
| Lecture, pause, veille ; disponibilité | État fermé déclaré et bits de qualité | Petit code/bitset ; compter ensuite l’alignement et la ligne réelle |
| Application connue | Handle vers un catalogue mutable, identité = bundle ID natif ; nom en description froide | 2 ou 4 o pour le handle selon la borne choisie, plus catalogue/index/génération |
| Volume, durée, position | Nombre typé ; pas de réduction de précision sans budget explicite | 8 o pour un scalaire 64 bits ; l’actuel Value Rust occupe 24 o |
| Ancre de progression | Position + timestamp UTC normalisé ; l’interface extrapole pendant la lecture | Deux scalaires 64 bits, plus état/qualité ; éviter un message artificiel chaque seconde |
| Titre, artiste, album, identifiant inconnu | Inline court jusqu’à 16 o, puis annexe de texte bornée ; aucune énumération de texte libre | Capacité de texte ≠ taille du Value ; annexe et propriétaire à compter |
| Catalogue d’apps, icônes, commandes acceptées | Description froide sur disque, chargée/transmise à la demande ; images hors lignes de valeurs | Ne pas inclure silencieusement catalogue, fichiers et caches dans « zéro octet » |

Mesure de contrôle : `size_of<Value> = 24 o`, `size_of<Sample> = 32 o` dans la toolchain utilisée. Les handles de 2/4 octets et le texte inline sont une proposition de layout à mesurer, pas une économie déjà livrée. Un timestamp ISO de 32 caractères peut devenir un entier UTC de 8 octets dans le modèle canonique, sans imposer le même encodage sur le fil.

Home Assistant expose des contrôles de lecture et le lancement via `select_source` ; pyatv distingue la liste/l’ouverture d’apps via Companion et les capacités disponibles. Sa propriété d’application décrit celle qui joue un média, pas une preuve de l’app au premier plan. Un simple nom dans `source_list` ne crée donc ni un bundle ID ni un ordre de lancement fiable. Le catalogue, les capacités et l’inconnu doivent rester distincts. Aucun nouveau pilote Apple TV ni lancement d’application réel n’est revendiqué ici. Sources : [intégration Apple TV officielle](https://www.home-assistant.io/integrations/apple_tv/), [contrats pyatv](https://pyatv.dev/api/interface/), [adaptateur HA](https://github.com/home-assistant/core/blob/dev/homeassistant/components/apple_tv/media_player.py).

### Textes : la frontière mesurée, pas devinée

La question « peut-on borner les textes, et 8 octets suffisent-ils ? » a maintenant une réponse mesurée sur le réel. **Dans le Hub** (valeurs réellement appliquées) : 100 % des textes tiennent en 16 octets, ≈ 99 % en 8 (641 ≤ 8 o, 5 entre 9 et 16 o). **Sur le broker** (statestream + attributs) : la majorité fait 17–64 o (3 071), puis 9–16 o (1 216), ≤ 8 o (882), 65–256 o (86) — et **2 payloads dépassent 4 000 o** (cartes et attributs volumineux). Conclusion d’architecture : un petit texte inline (16 o couvre tout le chemin chaud observé) + une **mémoire annexe bornée** pour le long (titres de musiques, programmes, attributs), jamais illimitée : la borne haute utile observée est 4 Kio ; au-delà, c’est du contenu, pas de l’état. Les noms de chansons ou d’applications ne deviennent ni des énumérations ni des chaînes sans borne : `Text` court inline, long en annexe avec ticket d’âge.

### Arbre de virtuels republié : maison → étage → pièce → zone

Le mode `--virtual-tree` installe un arbre de virtuels calculés par le vrai moteur K1 sur les sources réelles, partition déterministe par hash stable du `PointId` (jamais par nom) : `maison` (toutes les sources), 2 `etage`, 4 `piece`, 8 `zone` — **15 nœuds mesurés, 2 624 contrôles de parité sans écart** en une minute. Chaque nœud est republié retained sur `moli-probe/maison/…` uniquement sur changement (13 publications, 13 retours, 0 perdu ; aller-retour p50 ≈ 10 ms en retained, avec un pic isolé à 4 s lié à la rafale retained de démarrage). Hub partagé : 84 appareils = 68 Z2M + 15 virtuels + 1 agrégat racine.

### Miroir intégral et agrégats métier

Le mode `--virtual-mirror` crée **un virtuel par appareil physique** : 64 topics `moli-probe/appareil/NNN/state` (numérotés, jamais nommés) republiant l’état décodé de leur source — 327 republications mesurées en une minute. Les agrégats « normaux » demandés sont ajoutés au-dessus de l’arbre : `reseau/linkquality-moyenne` et `reseau/linkquality-min` (la réponse « ping » du maillage Zigbee — le maillon le plus faible), `energie/batterie-min` et `energie/batterie-moyenne` — 19 virtuels au total, parité vérifiée sur chacun. **Limite honnête** : « nombre d’appareils en ligne » n’est pas exprimable en K1 aujourd’hui (Min/Max/Mean sur points numériques ; la disponibilité n’est pas un point) — c’est l’extension `Count`/`Sum` déjà identifiée, pas un contournement.

Les alias **non calculés** suivent le contrat inverse : détectés par capacité (`contact` → porte, `occupancy` → présence, `brightness` → lumière, `power`+`state` → prise, `position` → volet), 4 rôles trouvés sur le broker réel ; leur état est republié depuis la source, sans état propre. Le **chemin de commande retour** est prouvé par auto-test : la sonde publie `{"state":"ON"}` sur `alias/lumiere/set` et `alias/porte/set` — résultat mesuré : **2 reçues, 1 acceptée (lumière), 1 refusée (porte, virtuel en lecture seule)**, validation bornée en microsecondes, aucune exécution sur un appareil.

### Republication d’un virtuel, mesurée de bout en bout

Le drapeau `--republish moli-probe` fait republier l’agrégat K1 (la moyenne des températures réelles) sur le topic neutre `moli-probe/aggregate/state`, **uniquement quand sa valeur change** : événement Hub → publication QoS 1 non retained → lecture du retour sur la souscription. Sur la fenêtre de 30 s, l’agrégat n’a changé qu’une fois (les températures bougent peu) : **1 publication, 1 retour observé, 0 sans réponse, aller-retour ≈ 4,5 ms** dont le broker et le réseau local ; le traitement interne est négligeable (`hub_apply` p50 ≈ 6,4 µs). La chaîne « message entrant → mémoire → calcul → virtuel publié » est donc prouvée avec le vrai moteur, sur le vrai broker, sans fenêtre fixe ni polling.

**Règle de sortie confirmée par la mesure :** publier un virtuel seulement sur changement suffit — une publication en 30 s pour 1 717 valeurs entrantes. Aucune temporisation de 50 ms n’est nécessaire à ce débit ; la fenêtre configurable reste une option pour les familles bavardes, pas une constante.

### Interface web preuve de concept : la maison se construit toute seule

La page `docs/proposition/analyse/poc-interface-mqtt.html` se connecte au broker en **MQTT sur WebSocket** (port 1884 du broker, vérifié ouvert) et prouve le modèle « tout à l’ouverture, puis différentiels » : à la souscription `moli-probe/#`, le broker livre d’un coup le document `moli-probe/config` (retained) puis tous les états retained ; après, seuls les changements arrivent. **Mesuré dans un vrai navigateur** : 19 cartes d’arbre et 68 cartes d’appareils nommés, construites sans aucune ligne codée en dur ; valeurs réelles affichées ; zéro erreur console. Un mauvais mot de passe est refusé proprement (« Not authorized »), le transport et l’authentification sont donc prouvés dans les deux sens.

Chaque état retained porte désormais **son nom et son unité** (nœuds) ou une enveloppe nom + état (appareils), calculés une fois depuis la mémoire : un client peut reconstruire l’interface depuis les seuls états, la config restant le document de structure et de contrats. L’aspect suit les maquettes « tableaux de bord » du projet : cartes par pièce avec icône teintée, tuiles d’appareils (icône, nom, état concaténé), rangées d’actions (Ouvrir/Stop/Fermer, Allumer/Éteindre), chips d’ambiance, panneau de détail au clic. Vérifié en navigateur : 14 cartes de pièces/zones avec valeurs, 73 tuiles d’appareils nommés, dialogue de détail complet, commande publiée et journalisée.

Le document `config` (35 986 octets ici) porte : les nœuds avec noms lisibles, topics et unités ; chaque appareil avec son nom d’affichage, ses points (clé, genre, unité) et son alimentation ; chaque rôle avec son topic d’état, son topic de commande et son contrat borné. C’est lui qui permet de reconstruire une interface complète à la première ouverture — y compris les ordres disponibles, puisque le contrat de commande voyage avec. La règle tient : les noms vivent sur le broker de la maison pour les gens ; l’identité reste l’ID stable pour la machine ; le rapport et la sonde n’exportent aucun nom.

### Noms lisibles ou identités dans les topics ?

La tentation est connue : `maison/exterieur/meteo` se lit mieux que `maison/etage/0/state`. Les preuves du terrain tranchent autrement. Le renommage casse le fil : Zigbee2MQTT publie sous le nom lisible, et tout renommage laisse des retained fantômes et casse les abonnés ; Home Assistant statestream publie sous `entity_id`, jamais sous le nom d’affichage. Deux pièces peuvent porter le même nom ; les accents et espaces traversent mal l’outillage ; et un topic retained nommé est une carte permanente de la maison pour quiconque lit le broker. La réponse mesurée : **topics = identités stables, noms = document `config` retained** — la page POC reconstruit l’affichage lisible depuis la config (vérifié en navigateur : toutes les cartes nommées). Compromis acceptable si des topics lisibles sont voulus malgré tout : un slug figé à la création, jamais re-minté au renommage, avec tombstone sur l’ancien topic. Et la hiérarchie juste : `exterieur` est pair de `maison`, pas un étage.

**Lecture mémoire pour générer tout cela :** la config est assemblée une fois par catalogue (pas par message) depuis les structures déjà en mémoire ; les états repartent des événements du Hub, jamais d’un parcours complet. Le coût par différentiel reste celui mesuré : `hub_apply` p50 ≈ 4,5 µs, publication sur changement seulement.

**Différence à ne plus confondre :** ce pont d’intégration connecte des brokers personnels au Hub. La « haute disponibilité » (répliquer sessions, garde et effets vers un second Moli) reste un sujet séparé et non retenu — un pont ne réplique ni la garde, ni les effets, ni la reprise D13.

<a id="qualification"></a>

13Matrice de preuves

## Ce qui a été réellement vérifié pour cette version.

<a id="proof-grid"></a>

TEST KIMI · RUST

#### 24 / 24 structurels V6

Compilation et exécution directes : layouts, aliases, epochs, topologie, précédent, pool et refus.

`rustc --edition=2024 -D warnings --test …/main.rs`

TEST KIMI · AUDIT

#### Vérificateur V6 complet

18 layouts, 12 scénarios × 3 variantes, 23 sondes d’index, 1 296 + 3 024 échantillons, liens et confidentialité : statut `pass`.

`verifier.run()`

TEST KIMI · NAVIGATEUR

#### 12 parcours, 4 374 assertions

Simulation V6 rejouée dans Chromium : deux modes de notification, six scénarios, retour arrière, transitions et absence de débordement.

`window.runMemoryLessonChecks()`

TEST KIMI · CŒUR

#### 222 tests core + runtime

`cargo test -p moli-core -p moli-runtime` : tous réussis, garde, reprise, calculs, commandes et occurrences.

TEST KIMI · RÉFÉRENCE

#### 29 tests du banc mémoire

Soirée, calendrier, minuteries et 100 maisons identiques : tous réussis avec la toolchain disponible.

TEST KIMI · INTÉGRÉ

#### 496 appareils, 3 rondes

Vrai Hub + vraie automatisation sur transport factice : 1 488 observations, 1 506 états, 3 runs et 16 oracles réussis, aucun effet réseau.

MESURE KIMI · MICRO

#### 7 cas sémantiques + 54 échantillons

Banc V6 local : lookup indexé 32,34 ns ; fanout 64 canonique 67,54 ns contre miroir 247,97 ns ; CSR 94,93 ns contre scan 15 733,73 ns. macOS ARM64, 3 rondes ; aucune comparaison absolue avec Linux.

MESURE KIMI · TYPES

#### size_of réels du code

`Value` 24 o, `Sample` 32 o, `PointSpec` 112 o, `Device` 160 o. Pas de RSS inférée.

TEST KIMI · WORKSPACE

<a id="workspace-proof"></a>

#### 1 590 tests réussis ; anti-fuite global à trier

<a id="workspace-detail"></a>

Rust 1.99.1 sous Lima ARM64 : format, Clippy `-D warnings`, 1 590 tests et 44 paquets du catalogue validés. Build web et i18n réussis. Le `leak-check` global signale 52 occurrences dans des artefacts de worktrees ; le fichier V6-KIMI est propre.

SONDE RUST · BROKERS RÉELS

#### 14 passages, 2 brokers, miroir + arbre + commandes

`tests/experiments/mqtt-live-probe` contre deux brokers Home Assistant réels : Hub partagé de 96 appareils sans collision, miroir d’un virtuel par appareil physique (64 topics, 327 republications), arbre de 15 virtuels + 4 agrégats métier (linkquality, batterie) avec parité sans écart, chemin de commande retour prouvé (1 acceptée bornée, 1 refusée lecture seule). Tout est retained sous la racine neutre `moli-probe` ; aucun appareil commandé, aucun topic ou valeur exporté.

`--virtual-tree --virtual-mirror --self-test-commands`

SONDE RUST · HORS LIGNE

#### 32 tests + Clippy strict

Fixtures réelles re-jouées dans le Hub : retained réappliqués détectés, retraits de sources → indisponible explicite, course pré-catalogue bufferisée puis rejouée, payloads inconnus sans effet, préfixe de republication confiné à la racine neutre, contrat de commande borné (brightness ≤ 254, états ON/OFF, refus lecture seule et rôle inconnu), partition d’arbre déterministe et complète, agrégats extra bornés à 32 sources réelles, valeurs bornées (pas de NaN, textes ≤ 256 o), borne d’allocation vérifiée isolément. Banc arithmétique debug : recalcul 32 sources ≈ 2 344 ns, delta ≈ 19 ns, 0 octet.

POC WEB · MQTT/WEBSOCKET RÉEL

#### L’interface se construit de la config retained

`poc-interface-mqtt.html` connectée au broker par WebSocket (port 1884) : instantané retained (config + états) puis différentiels ; 19 cartes d’arbre et 68 cartes d’appareils nommés construites sans rien de codé en dur ; valeurs réelles affichées ; mauvais mot de passe refusé proprement ; zéro erreur console.

`ws://<courtier>:1884 + moli-probe/#`

CAPTURE EXISTANTE · V5

#### Moteur intégré comparé

uniform96, compact64 et columns comparés devant le vrai Hub ; limites explicites : adaptateurs, pas migration interne.

CAPTURE EXISTANTE · V6

#### Alignement contrôlé

336 groupes, 3 024 échantillons, 144 captures mémoire et 540 groupes de parité validés par le vérificateur.

LIMITE · NON REJOUÉ

#### Alignement Linux-only

L’édition locale du banc d’alignement échoue sur les appels Linux `sched_getcpu`/`sched_setaffinity` sous macOS. Les artefacts vérifiés sont utilisés, aucun succès de compilation n’est revendiqué.

LIMITE · ENVIRONNEMENT

#### Docker CLI absent, Lima utilisé

Le client Docker est absent du Mac. Le garde-fou complet a été exécuté dans une VM Lima ARM64 avec `nerdctl`. Le banc d’alignement reste non rejoué localement ; la qualification sur la cible réelle reste distincte.

LIMITE · PÉRIMÈTRE

#### Lecture réelle, aucune commande physique

Deux brokers réels ont été lus (abonnements seuls) ; aucun appareil n’a été commandé, aucune panne, reconnexion ou session persistante n’a été éprouvée. Les preuves portent sur le code, les fixtures, les flux réels en lecture et les artefacts publics.

### Tests exigés avant chaque phase

| Domaine | Cas qui doivent échouer si le contrat casse | Preuve complémentaire |
| --- | --- | --- |
| MQTT | JSON malformé, champ inconnu, mauvais type/unité, composite, friendly name changé, message retained, file pleine, réponse tardive | Octets et allocations en pic ; état final identique ; aucune commande physique. |
| Agrégats | Null, zéro, NaN/infini, unités incompatibles, source périmée/future, retrait, 32 sources, chaîne >16, dépassement de travail | Parité d’un recalcul naïf de référence, timestamps et absence de valeur. |
| Anti-tempête | Rafale continue sur une même source et sur plusieurs DAG, rafale sur point sans abonné, scheduler inactif | Nombre de calculs/publications, latence maximale et mémoire de files. |
| Workflows | Première valeur, from , seuil, wait_for , brouillon modifié pendant l’attente, Lagged , double occurrence | Version/activation et état courant corrects ; aucun effet tardif. |
| Alias / composite | Source supprimée/réinsérée, ancien handle, cycle, source hors ligne, membre dupliqué, cible protégée | Indisponibilité explicite ; aucun zéro inventé ; garde sur chaque cible physique. |
| Reprise | kill -9 pendant observation, outbox, checkpoint, validation et reconstruction | IDs stables, séquences contiguës, replay_floor , pas d’effet rejoué. |
| Performance | 0/1/400 automatismes, 77 appareils et formes ×10, listes fréquentes, démarrage, Lagged | Cgroup anonyme, RSS, p95, allocations, CPU au repos et image ARM64. |

<a id="corpus"></a>

14Lecture critique de l’export

## Les intentions sont retenues. Les réponses de l’assistant ne sont pas des faits.

L’archive fournie contient **5 conversations sur 6**, 43 messages balisés dont 23 utilisateur, pour 165 330 octets de Markdown. Une conversation triviale est exclue par l’export ; le début de la quatrième conversation manque. Le document d’index duplique les cinq fils : ils ne sont pas comptés deux fois. Aucun contenu privé n’est republié ici.

| Intention du corpus | Verdict KIMI | Justification code / tests |
| --- | --- | --- |
| Tableaux contigus et index u32 | ADOPTION CONDITIONNELLE | Utile sur les chemins chauds, mais l’identité reste le PointId ; catalog.id existe déjà. |
| Alias sans duplication et index inverse | ADOPTION | Cohérent avec V6 et les liens inverses de K1/luminaires. |
| Résultats calculés en cache | DÉJÀ PRÉSENT | K1 possède un état projeté ; recalcul borné, index inverse et reprise sans cache de valeur. |
| Moyenne incrémentale par delta | OPTION MESURÉE, NON ADOPTÉE | Banc arithmétique (debug, hors Hub) : recalcul de 32 sources ≈ 2 344 ns, delta ≈ 19 ns, 0 octet alloué dans les deux chemins. Le gain existe mais le delta reste conditionné à des tests de retraits, d’unités, de fraîcheur et de révisions tardives ; le recalcul borné reste le défaut prouvé à parité sur broker réel (91 contrôles, 0 écart). |
| Regroupement fixe autour de 50 ms | MESURÉ INUTILE ICI | Sur broker réel : 1 796 valeurs appliquées → 175 états changés en 30 s sans aucune fenêtre ; la file sale coalesce déjà à ce débit. La republication d’un virtuel sur changement n’a émis qu’une fois, aller-retour ≈ 4,5 ms. Une fenêtre configurable reste possible pour les familles bavardes, jamais un poll global. |
| Publication seulement sur changement | DÉJÀ PRÉSENT | Pour les états ordinaires, le bus suit ce contrat ; les rafraîchissements identiques restent visibles des calculs sans événement brut. Les pulsations explicites et leurs occurrences dédiées restent un contrat distinct. |
| Conversion dans des adaptateurs | ADOPTION | Z2M fait déjà Entry::decode / encode . Le broker ne doit pas comprendre chaque format. |
| Historique paginé plutôt que gros MQTT | ADOPTION | REST, SSE et archive D13 ; aucune raison de faire transiter un historique complet par un topic. |
| QoS 1 + identifiant + confirmation plutôt que « QoS 2 magique » | ADOPTION | Identités d’occurrence, journal et observation ; l’effet physique n’est jamais déduit du PUBACK. |
| Bridge = haute disponibilité complète | NON RETENU | Un pont ne réplique pas les sessions, la garde ou les effets. La reprise D13 et la réplication métier sont des sujets séparés. |
| Ponts MQTT d’intégration multi-brokers | ADOPTION BORNÉE | Mesuré sur deux brokers réels : deux clients distincts, un Hub partagé, 96 appareils sans collision, 0 erreur de transport. Provenance par InstanceId , anti-boucle, garde conservée, commandes externes jamais Origin::Ui . Voir la section Ponts. |
| Chaînage de virtuels | BORNÉ | Alias aplatis ; calculs uniquement via DAG K1, profondeur ≤16, cycles refusés. |
| MQTT direct depuis le navigateur | NON PRIORITAIRE | REST + SSE couvrent les besoins sans exposer le broker ni court-circuiter la garde. |

Les mentions de produits et versions présentes dans les conversations ne sont pas considérées comme vérifiées par l’archive. Elles n’entrent pas dans la décision sans documentation officielle ou preuve locale.

<a id="sources"></a>

15Sources et reproduction

## Une proposition qu’on peut contrôler.

### Code et décisions du projet

- [V6 original](../preuves/documents/proposition/analyse/catalogue-memoire-v6.html) — layouts, simulations, bancs et limites.

- [`engine/moli-runtime/src/hub.rs:512, 2073, 2385, 2836`](../../../engine/moli-runtime/src/hub.rs) — modèle, observations et copies de vues.

- [`engine/moli-core/src/id.rs:11`](../../../engine/moli-core/src/id.rs) — identités stables.

- [`plugins/z2m/src/catalog.rs:104, 145, 173`](../../../plugins/z2m/src/catalog.rs) — identité, décodage et encodage MQTT.

- [`plugins/z2m/src/lib.rs:81, 139, 238`](../../../plugins/z2m/src/lib.rs) — bornes, messages et commande.

- [`engine/moli-core/src/aggregate.rs:62`](../../../engine/moli-core/src/aggregate.rs) — agrégation bornée, unités, fraîcheur et moyenne.

- [`engine/moli-runtime/src/computed/mod.rs:22`](../../../engine/moli-runtime/src/computed/mod.rs) — index inverse et file sale.

- [`engine/moli-runtime/src/computed/engine.rs:108`](../../../engine/moli-runtime/src/computed/engine.rs) — propagation topologique et provenance.

- [`modules/automation/moli-automation/src/engine.rs:341, 351`](../../../modules/automation/moli-automation/src/engine.rs) — mémoire `last` et déclencheurs.

- [`modules/automation/moli-automation/src/run.rs:19, 594`](../../../modules/automation/moli-automation/src/run.rs) — runs et lecture courante.

- [`modules/lighting/moli-lights/src/lib.rs:388, 805`](../../../modules/lighting/moli-lights/src/lib.rs) — composite luminaire et index des membres.

- [`modules/history/moli-history/src/store.rs:352`](../../../modules/history/moli-history/src/store.rs) — IDs persistants et cache après commit.

- [`tests/benchmarks/storage-bench/src/schema.rs:24, 202`](../../../tests/benchmarks/storage-bench/src/schema.rs) — `catalog.id` et rollback identique.

- [`tests/experiments/mqtt-live-probe`](../../../tests/experiments/mqtt-live-probe/README.md) — sonde Rust de pont MQTT vers Hub, 33 tests, résultats des 15 passages réels et rejeu.

- [`poc-interface-mqtt.html`](../preuves/documents/proposition/analyse/poc-interface-mqtt.html) — interface web POC : maison auto-construite depuis `moli-probe/config` retained, puis différentiels, en MQTT sur WebSocket.

- [Points calculés K1](../reference/calculs.md), [durées K3](../reference/durees.md), [workflows](../reference/automatismes.md), [profils](../reference/profils.md).

- [Étude mémoire V2](../architecture/memoire-temps.md) — annuaire, numéros internes et décisions antérieures.

### Documentation externe

- [Rust Reference — Type layout](https://doc.rust-lang.org/reference/type-layout.html) : taille, alignement, `repr(C)` et absence de garantie du layout ordinaire.

- [Rust `Arc`](https://doc.rust-lang.org/std/sync/struct.Arc.html) : partage d’allocation et copie-on-write avec `make_mut`.

- [Tokio `RwLock`](https://github.com/tokio-rs/tokio/blob/master/tokio/src/sync/rwlock.rs) : équité et préférence aux écrivains.

- [Linux cgroup v2](https://www.kernel.org/doc/html/latest/admin-guide/cgroup-v2.html) : `memory.current`, `memory.peak`, `memory.stat`.

- [OASIS MQTT 5.0](https://docs.oasis-open.org/mqtt/mqtt/v5.0/os/mqtt-v5.0-os.html) : QoS, sessions, retained et expiration.

- [Rumqttc `try_publish`](https://docs.rs/rumqttc/0.25.1/rumqttc/struct.AsyncClient.html#method.try_publish) : envoi à l’EventLoop, pas confirmation du broker ou de l’appareil.

- [Rumqttc `Publish`](https://docs.rs/rumqttc/0.25.1/rumqttc/struct.Publish.html) : drapeaux `dup`/`retain`, QoS et payload — la preuve que le drapeau retained existe au bord et doit être transporté.

- [Home Assistant — MQTT Discovery](https://www.home-assistant.io/docs/mqtt/discovery/) : préfixe `homeassistant`, formes entité/appareil, tombstones, `unique_id`, `identifiers`/`connections`, modes de disponibilité.

- [Home Assistant — capteur MQTT](https://www.home-assistant.io/integrations/sensor.mqtt/) : `expire_after`, `force_update`, `json_attributes_topic`, états `unknown`/`None`.

- [Home Assistant — alarme MQTT](https://www.home-assistant.io/integrations/alarm_control_panel.mqtt/) : états et transitions, code local ou distant, gabarit de commande pouvant porter le code.

- [Home Assistant — mqtt_statestream](https://www.home-assistant.io/integrations/mqtt_statestream/) : republication retained de chaque entité et de chaque attribut — 7 310 des 8 002 messages `homeassistant` observés sur le broker réel.

- [Alarmo (`mqtt.py`)](https://github.com/nielsfaber/alarmo) : état retained, événements non retained, commandes avec code — jamais stockées ni rejouées par un pont Moli.

- [macos-mqtt](https://github.com/home-assistant-plugins/macos-mqtt) (base de DarwinMQTT) : LWT retained, commandes `/set`, capteurs système — et ses écarts à ne pas copier (pas de TLS, état optimiste, textes non bornés).

- [Zigbee2MQTT — topics et messages](https://www.zigbee2mqtt.io/guide/usage/mqtt_topics_and_messages.html) : états, commandes et confirmations.

### Commandes principales

```text
rustc --edition=2024 -D warnings --test \
  tests/benchmarks/memoire-structure-v6/main.rs -o /tmp/v6-tests && /tmp/v6-tests

cargo test -p moli-core -p moli-runtime
cargo test --release --offline --manifest-path tests/benchmarks/memoire-banc/Cargo.toml
cargo +1.99.1 test --workspace

cargo run --release --offline --manifest-path \
  tests/benchmarks/moteur-integre-banc/Cargo.toml -- \
  --devices 496 --rounds 3 --layout uniform96

RUSTUP_TOOLCHAIN=1.99.1 cargo test --offline \
  --manifest-path tests/experiments/mqtt-live-probe/Cargo.toml -- --test-threads=1

target/mqtt-live-probe/debug/mqtt-live-probe \
  --host <courtier-a> --host <courtier-b> \
  --seconds 30 --bridges 2 --all-topics   # mot de passe saisi masqué
```

Les sorties de microbenchmark macOS sont informatives et non comparables aux valeurs absolues Linux ARM64 publiées. Le rapport ne prétend pas rejouer les campagnes Docker, les appareils physiques ou la production.

### Décision finale

**La meilleure architecture pour le but de Moli n’est pas la plus compacte sur le papier : c’est celle qui garde une seule vérité par donnée et un seul propriétaire par décision.**
Commencer par les copies et les index ; partager les états ; recalculer les agrégats bornés ; conserver les causes de workflows ; unifier l’annuaire avant les handles ; ne qualifier les layouts que sur le moteur intégré. Et ouvrir les ponts MQTT d’intégration bornés — mesurés sur deux brokers réels — sans jamais en attendre une haute disponibilité. C’est la V6-KIMI proposée.
