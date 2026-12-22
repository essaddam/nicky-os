# D-V3-19 — Contrat MQTT V7 v1 : sujets, QoS, charges, rang et époque

> Décision d'architecture. Elle fige le contrat de transport du socle V7 avant tout portage de plugin.
> Elle amende la [V7](../architecture/mqtt-modules.md) (§ 6.2, § 7, § 10) et l'[analyse ordres v3](../architecture/ordres-droits.md) (§ 10.5, § 16).

| | |
| --- | --- |
| Date | 13 novembre 2026 |
| Décideur | Le propriétaire, sur le fond : « le contrat de sujets du code fait foi : un sujet par module, point dans la charge, QoS 0, pertes détectées par le rang puis resynchronisation » (ticket #143, question Q1 du rapport de validation). |
| Rédaction | Agent architecte, ticket #143. Les règles de détail sont des arbitrages de conception pris dans le cadre de cette décision : époque, rang par module, familles ajoutées, resynchronisation, canal d'état, encodage, grammaire des clés. |
| Statut | **Décidé pour le contrat.** Le code ne l'applique pas encore entièrement. Les écarts sont listés au § 12 et attribués aux tickets #144 à #148. |
| Base lue | Arbre de travail du 13 novembre 2026, non suivi par Git : `engine/moli-courtier/src/{lib,tcp}.rs`, `engine/moli-modules/src/{wire,host,link,context}.rs`, `engine/moli-runtime/src/mqtt/`, `modules/api/moli-api/src/mqtt.rs`, `clients/web/src/lib/mqtt-observer.js`. Ce code n'a jamais été compilé ni exécuté. |
| Source de l'analyse | `target/analyse-20261113/validation-conception-mqtt-v7.md`, § 1, § 3 et Q1 |
| Relecture | Première relecture statique par l'agent « Architecte Rust — intégration et relecture », le 13 novembre 2026 : six constats, intégrés dans cette révision (§ 15). |

## 1. Contexte

Quatre arbres de sujets coexistaient :

- la V7 du 22 octobre (§ 7), avec des sujets par appareil et par point et du QoS 1 ;
- l'analyse ordres v3 (§ 10.5), avec `ord/`, `meta/forme/` et `prive/` ;
- le POC du 27 octobre (`moli-probe/module/<id>/…`), avec des descriptions retenues ;
- le code préparé pour #115, avec un sujet par module et du QoS 0.

Un plugin porté avant le choix d'un arbre aurait été réécrit. Cette décision retient le contrat du code. Elle le complète là où il manque une famille : occurrences, disponibilité, état du système. Elle corrige aussi ce qui empêcherait un abonné de raisonner : l'absence d'époque, le rang ambigu pour une vue partielle, l'état republié à tous et la resynchronisation sans fin définie.

## 2. La décision en dix points

1. **Un sujet par module et par famille** : `moli/v1/<famille>/<id>`, exactement deux niveaux après le préfixe. Le point voyage dans la charge, jamais dans le sujet.
2. **Dix familles sur le courtier en v1.** Six sont codées : `in`, `val`, `meta`, `cmd`, `control`, `res`. La famille `req` est codée aussi, mais le ticket ne la citait pas. Trois sont ajoutées : `evt` (occurrences), `avail` (disponibilité) et `sys` (état du système). Un seul message d'amorçage, `moli/v1/session`, est émis par la passerelle des observateurs ; il ne passe pas par le courtier (§ 3.2).
3. **QoS 0 partout, aucun message retenu, sessions propres, pas de testament, pas de `DUP`.** Le courtier refuse le reste.
4. **La perte se détecte, elle ne se répare pas par la redélivrance.** Chaque module numérote ses trames (`sequence`). Le Hub numérote chaque flux de module (`rank`, un compteur par module) et son propre flux `sys/$hub`. Un témoin périodique porte le dernier numéro, pour que la perte du dernier message se voie aussi. Un trou déclenche une resynchronisation au protocole défini. Un ordre perdu se termine par son échéance, sans être renvoyé.
5. **Une époque du Hub** (`hub_epoch`) accompagne chaque message rangé. Un rang qui saute dans la même époque signale un trou. Une époque nouvelle signale un redémarrage.
6. **L'état d'un nouvel abonné lui est servi à lui seul**, par blocs cohérents, sur sa propre file `res/<session>`, avec le rang de chaque module auquel il correspond. Il n'est jamais republié sur les flux partagés.
7. **Les issues des modules et celles des observateurs se distinguent par le préfixe `$`.** Le préfixe `$` est réservé aux identifiants attribués par le Hub.
8. **Les charges restent en JSON lisible**, bornées à 4 096 octets. Les morceaux de description passent en base64 au lieu des tableaux JSON de nombres. La charge compacte de la V7 § 7.3 n'est pas retenue en v1.
9. **Aucun client extérieur sur le courtier en v1.** Le courtier n'écoute qu'en boucle locale et n'admet que le Hub et les modules. Les observateurs passent par la passerelle authentifiée du Hub. Les clients extérieurs, les sujets par appareil et un espace de noms par foyer sont hors v1 (§ 10).
10. **La V7 reste la cible de conception**, sauf ce que cette décision remplace. Le § 11 dit quelles sections sont normatives pour le socle.

## 3. L'arbre des sujets

| Sujet | Qui publie | Qui s'abonne | Contenu | Rang | État |
| --- | --- | --- | --- | --- | --- |
| `moli/v1/in/<module>` | le module ; le courtier pour `lost` à la coupure d'un lien TCP | le Hub (`in/+`) | trames `describe`, `observe`, `seen`, `lost` ; `occur` et `synced` à ajouter | `sequence` du module, par génération | codé, sauf `occur`, `synced` et le `sequence` de `seen` |
| `moli/v1/val/<module>` | le Hub seul | observateurs autorisés | la valeur officielle d'un point | `rank` du module | codé, sans `hub_epoch` ; rang global à rendre par module |
| `moli/v1/evt/<module>` | le Hub seul | observateurs autorisés | une occurrence (appui, sonnette, passage), jamais fusionnée | `rank` du module | **à ajouter** |
| `moli/v1/avail/<module>` | le Hub seul | observateurs autorisés | disponibilité d'un module ou d'un appareil, avec sa raison | `rank` du module | **à ajouter** |
| `moli/v1/sys/$hub` | le Hub seul | observateurs | démarrage, battement avec les rangs de chaque module, état des modules et du courtier | `rank` propre à `sys` | **à ajouter** |
| `moli/v1/meta/<module>` | le Hub seul | observateurs autorisés | description du module, par morceaux | non (`index`/`total`) | codé |
| `moli/v1/cmd/<module>` | le Hub seul, après la garde | le module | un ordre, avec son échéance absolue | non | codé |
| `moli/v1/control/<module>` | le Hub seul | le module | `cancel` ; `resync` à ajouter | non | codé pour `cancel` |
| `moli/v1/res/<module>` | le module | le Hub | l'issue d'un ordre reçu sur `cmd/` | non | codé |
| `moli/v1/req/$observer_<n>` | l'observateur de cette session | le Hub | une demande d'ordre ou d'état | non | codé |
| `moli/v1/res/$observer_<n>` | le Hub seul | l'observateur de cette session | l'issue d'une demande, les blocs d'état | non | codé ; état à déplacer ici |

**Le flux d'un module** regroupe `val/<module>`, `evt/<module>` et `avail/<module>`. Ces trois sujets partagent un compteur `rank` propre au module. Le flux du système `sys/$hub` a son propre compteur. Un rang par module, plutôt qu'un rang global, permet à une session autorisée sur une partie des modules de vérifier sa continuité sans voir de faux trous (§ 6.2).

Le Hub s'abonne par filtres `+` (`in/+`, `res/+`, `req/+`). Les modules et les observateurs s'abonnent à des sujets exacts : `Role::Module` et `Role::Observer` refusent `+`. Aucun sujet ne porte un identifiant unique par message. Les caches par sujet du courtier restent donc bornés, comme l'exigeait la V7 § 11.4.

### 3.1 Qui a le droit d'écrire quoi

Le courtier vérifie le rôle à **chaque** publication et à **chaque** abonnement, sur les liens en mémoire comme en TCP (`moli-courtier/src/lib.rs`, `Role::permits`). Ce choix remplace l'« aucune vérification par message » de la V7 § 6.2 et § 7.2. Il coûte un découpage de sujet et quelques comparaisons, contre aucune vérification prévue pour les modules internes.

| Rôle | Publie | S'abonne |
| --- | --- | --- |
| Hub | `val`, `evt`, `avail`, `sys`, `meta`, `cmd`, `control`, `res`, `req` | `in/+`, `res/+`, `req/+` ; `val/+` et `meta/+` aujourd'hui (voir § 12, E7) |
| Module (liste fermée d'identifiants) | `in/<id>`, `res/<id>` | `cmd/<id>`, `control/<id>` |
| Observateur (une session, liste de modules) | `req/<sa session>` | sujets exacts : `val`, `evt`, `avail` et `meta` de ses modules ; `sys/$hub` ; `res/<sa session>` |

En TCP, le courtier contrôle aussi la génération de chaque `in/` : une connexion ne change jamais de génération en cours de vie (`tcp.rs`). À la coupure, il tente de publier lui-même `lost` pour chaque génération connue.

### 3.2 La passerelle des observateurs

En v1, un observateur ne se connecte **jamais** au courtier. Il parle MQTT 3.1.1 sur WebSocket à la passerelle du Hub, sur la route `/api/modules-fixture/mqtt` (`moli-api/src/mqtt.rs`). La passerelle :

- exige une session humaine propriétaire valide et un `Origin` du même hôte. Elle **n'exige pas** une adresse cliente en boucle locale : elle est joignable là où l'API l'est ;
- attribue la session (`$observer_<n>`), son époque de session et son permis côté serveur ;
- émet, juste après `CONNACK` et pour cette seule connexion, le message d'amorçage `moli/v1/session` : `{"v":1,"session":"$observer_3","epoch":"<session>","req":"moli/v1/req/$observer_3"}`. Ce sujet n'a qu'un niveau après le préfixe. Il n'est jamais publié sur le courtier et n'est pas une famille ;
- n'accepte que les abonnements exacts du rôle observateur, en QoS 0, et refuse toute publication hors de `req/<sa session>` ;
- livre à la session les messages du Hub **dans l'ordre où le Hub les a publiés** (après E7). C'est cette livraison ordonnée qui rend le rang par module vérifiable. Deux filtres distincts du courtier ne la garantiraient pas.

Le rôle `Role::Observer` du courtier existe et reste la règle de droit appliquée par la passerelle. Un observateur branché directement sur le courtier est hors v1.

## 4. Les identifiants

| Identifiant | Règle v1 | Où |
| --- | --- | --- |
| Module (`<module>`) | 1 à 64 caractères `[A-Za-z0-9_-]` ; ni `/`, ni `+`, ni `#`, ni `$`, ni `.` ; unique dans une installation ; stable quelle que soit la topologie (fusionnée, groupée, isolée) | sujet ; `moli_courtier::identifier` |
| Identifiant réservé au Hub | commence par `$` : `$observer_0` à `$observer_31`, `$hub` ; jamais attribué à un module | sujet |
| Génération | 1 à 64 caractères `[A-Za-z0-9_-]` ; aujourd'hui 128 bits aléatoires en hexadécimal ; nouvelle à chaque démarrage d'un module ; jamais réutilisée | charge |
| Époque du Hub (`hub_epoch`) | 128 bits aléatoires en hexadécimal, tirés à chaque démarrage du plan V7 du Hub | charge |
| Époque de session (`epoch` de `session`, `req/` et `res/`) | 128 bits aléatoires par session d'observateur ; distincte de `hub_epoch` | charge |
| Appareil | `<module>:<identifiant natif>` ; il commence obligatoirement par l'identifiant de son module | charge (`DeviceId`) |
| Clé de point | 1 à 64 caractères `[A-Za-z0-9_.-]` ; ni au début ni à la fin un `.`, jamais deux `.` de suite. Le point est admis pour les clés aplaties des pilotes actuels (`color.x`). Une clé native hors de cette grammaire est refusée : le module ou la façade (#147) la transforme par une correspondance injective et documentée, sans collision dans le même appareil | charge |
| Point | `<appareil>/<clé>` | charge (`PointId`) |
| Ordre (`id` de `cmd/`, `control/`, `res/<module>`) | nonce de 128 bits tiré par le Hub ; à usage unique par génération | charge |
| Demande (`id` de `req/`) | 1 à 32 caractères `[A-Za-z0-9_-]`, choisi par l'observateur ; unique dans sa session (128 au plus) | charge |

Le `/` et le `.` d'un `PointId` ne gênent pas, puisqu'ils ne figurent que dans la charge. Le code refuse encore le `.` dans une clé (§ 12, E12).

## 5. QoS, sessions et retenus

| Règle | Ce qu'elle tient | Preuve dans le code |
| --- | --- | --- |
| QoS 0 en publication et en abonnement | pas d'accusé, pas de file de redélivrance, pas de doublon `DUP` | `tcp.rs` (QoS 0 seulement, `dup` refusé) ; `link.rs` ; passerelle `mqtt.rs` |
| Aucun message retenu | le Hub sert l'état, le courtier ne garde rien (V7 § 6.3) | `Publisher::publish` refuse `retained` |
| Sessions propres, pas de testament, pas de reconnexion automatique | aucun ordre ne survit dans une file ; une connexion perdue est une fin, pas une pause | `tcp.rs` ; `ModuleLink::remote` ; `mqtt-observer.js` |
| Un seul client actif par identité de connexion | un ancien hôte ne déloge pas le nouveau | `tcp.rs` |

**Ce qui remplace le QoS 1 de la V7.** Sur un courtier embarqué en boucle locale, un message se perd surtout de trois façons :

- le journal d'un filtre déborde, et l'abonné saute en avant sans être averti ;
- une file pleine signale `Unschedule` ;
- une publication locale est refusée (`try_publish`), ou une liaison ou un processus se rompt.

Avec des sessions propres, le QoS 1 ne protégerait d'aucun de ces cas. Il ajouterait en revanche des doublons à éliminer et des files à borner. La v1 remplace donc l'accusé par trois mécanismes :

1. **Le rang** : `sequence` sur `in/` et `rank` sur chaque flux du Hub, sans trou, avec un témoin périodique qui porte le dernier numéro. Ils rendent toute perte visible dans un délai borné (§ 6).
2. **La resynchronisation** : elle reconstruit l'**état**, sans rejouer les messages (§ 6.3).
3. **L'échéance absolue** de chaque ordre : un `cmd/` ou un `res/` perdu se termine par l'issue honnête de l'échéance. L'ordre n'est jamais rejoué (D-V3-09).

Une **occurrence** perdue (appui, sonnette) ne se rattrape pas. La v1 garantit qu'elle est **détectée dans un délai borné**, pas qu'elle est livrée. Le délai est celui du témoin périodique du module ou du Hub (§ 6.1, § 6.2). Une redélivrance bornée des occurrences récentes est hors v1 (§ 10).

### Refus locaux — raccord #168

Le raccord distingue synchroniquement trois résultats : publication admise,
refusée sans admission, liaison fermée. Ce résultat n'est pas un reçu de livraison.
La cause n'est jamais déduite du texte d'une erreur ni d'une requête privée.

Pour `val/`, `evt/`, `avail/` et les témoins `sys/`, un refus conserve la mutation
RAM et le rang consommé. Le prochain message et le battement final rendent le trou
visible ; aucun élément admis n'est réémis ni renuméroté. L'export refusé ne demande
pas de resynchronisation au module et ne consomme pas son budget de relance.
Une liaison réellement fermée suit la collecte de #144.

Les morceaux `meta/` de la description déjà installée sont parcourus par un
curseur, un pas par tour du propriétaire réseau. Ils partagent les morceaux
figés du présent ; aucune file réseau supplémentaire n'est ajoutée. Le refus
non admis peut être repris dans l'échéance **originale** de description,
resynchronisation ou transition, jamais renouvelée. À son expiration, l'export
reste incomplet et le diagnostic `metadata_export_incomplete` est tracé ; la
source valide ne devient pas une entrée invalide. L'arrêt annule ce curseur.

Avant l'admission de **tous** les `meta/` du schéma installé, les exports
`val/` et `evt/` de la source sont également non admis. Le diagnostic
`schema_not_admitted` distingue cette cause d'une file pleine. Le Hub conserve
la mutation, l'occurrence logique, les contacts et le rang consommé ; aucune
valeur ni occurrence n'est mise en réserve ou rejouée à l'ouverture du flux.
Le prochain rang et le témoin final rendent la perte visible. Les `avail/`
négatifs et témoins de santé continuent de passer. Le parcours fractionné
restaure l'ordre normal schéma puis données ; sous refus, cette
inadmissibilité d'export est un comportement nouveau, sans erreur de source.

Dans la passerelle, chaque session suit uniquement les préfixes `meta/`
**effectivement livrés**, après son filtre d'abonnement. L'état est limité
aux identités génération/catalogue/total et aux empreintes des morceaux d'un
préfixe incomplet, pour les 32 modules et 32 morceaux déjà bornés ; aucun corps
ni événement n'est gardé. Seul un doublon aux mêmes identité, index et octets
dans ce préfixe incomplet est supprimé. Un trou, un total incohérent ou un
contenu différent au même index rompt la session. Avant son premier index 0,
une session tardive ignore les suffixes non commencés, sans les compter reçus ;
sa demande d'état recommence à 0. Les empreintes sont libérées à complétude,
au changement d'identité ou à la fermeture ; un échec d'écriture ferme la
session et ne réutilise jamais une progression prétendument livrée.
Ce raccord ne filtre aucun `evt/` et ne garantit pas l'amorçage général sous
occurrences vivantes : une occurrence reçue avant le schéma reste une rupture
observable pour le client actuel. La réserve et la jonction relèvent de #148.

Un `cmd/` n'est présenté qu'une fois. Dans l'hôte, un résultat `res/` refusé,
y compris une réponse de refus métier, est perdu sans arrêter la boucle ni
réessayer. L'appelant conserve l'issue honnête de son échéance. Le refus d'une
**publication** ne prouve pas un refus ou une absence d'émission **physique**.
Les capacités, délais, QoS et retenus restent inchangés.

## 6. Rang, époques, pertes et resynchronisation

### 6.1 Du module vers le Hub : `sequence`

- Les trames `observe` et `occur` portent un `sequence`. Ce compteur part de 1 à chaque génération et progresse de 1 exactement, sur toutes les trames numérotées du module.
- **Témoin du module** : la trame `seen` porte le `sequence` de la dernière trame numérotée produite, sans l'incrémenter. Un module en émet une au moins à chaque période de battement. Cette période est bornée : sa valeur par défaut et son maximum sont fixés par #145, et le module peut la déclarer dans sa description dans ces bornes. Un `seen` dont le `sequence` dépasse le dernier reçu révèle un trou, même si le module ne publie plus de valeur.
- Une trame numérotée dont le `sequence` est inférieur ou égal au dernier vu est un doublon ou une trame ancienne. Le Hub l'ignore sans effet (codé, `ingest::current`). Un `seen` dont le `sequence` est inférieur au dernier vu est ancien et ignoré.
- **Un trou se reconnaît de deux façons, qui ne se confondent pas.** Le dernier `sequence` reçu étant `d`, la resynchronisation suit (§ 6.3) dans les deux cas :
  - une trame numérotée (`observe`, `occur`) de `sequence` `q > d + 1` révèle la perte de `d + 1` à `q − 1`, soit `q − d − 1` trames ;
  - un témoin `seen` de `sequence` `h > d` révèle la perte de `d + 1` à `h`, soit `h − d` trames. Le témoin n'est pas lui-même numéroté. Exemple : `d = 10`, `occur` 11 perdue, puis `seen` 11 ; la trame 11 est déclarée perdue. Le module n'est pas déclaré perdu. Aujourd'hui, le code le déclare perdu sans reprise possible (§ 12, E1).
- **Description** : le premier morceau reçu fixe `total`. Un trou de description est l'un de ces trois cas :
  - un morceau d'`index` inattendu ;
  - une description encore incomplète après un délai borné, fixé par #144 ;
  - des observations en attente de description au-delà de la borne d'attente (8 aujourd'hui).

  Chacun déclenche une resynchronisation avec `describe: true`. Le dernier morceau perdu est donc couvert par le délai.

### 6.2 Du Hub vers les abonnés : `hub_epoch` et `rank`

- Le Hub tire `hub_epoch` à chaque démarrage. Le premier message de l'époque est `sys/$hub` de type `start`, au rang `sys` 1.
- Chaque message d'un flux de module (`val/`, `evt/`, `avail/` de ce module) porte (`hub_epoch`, `rank`), où `rank` est le compteur de ce module. Il part de 1 à chaque époque et progresse de 1 à chaque message du flux, quelle que soit la famille. Chaque message `sys/$hub` porte (`hub_epoch`, `rank`) du compteur `sys`.
- **Témoin du Hub** : le battement `sys/$hub` (`kind: "beat"`) porte `ranks`, le dernier rang publié de chaque module. Un abonné y voit la perte du dernier message d'un flux, même si ce flux ne publie plus rien.
- Les instantanés ne consomment **aucun** rang (§ 8).
- La continuité d'un module n'est garantie que pour une session qui reçoit **ses trois sujets** `val/`, `evt/` et `avail/`, par la livraison ordonnée de la passerelle (§ 3.2). Une session abonnée à une partie seulement des sujets d'un module n'a aucune garantie de continuité pour ce module. Le client doit s'abonner aux trois sujets, ou ne pas suivre le module.
- **La perte en fin de flux** (le dernier message d'un module, quand le module se tait ensuite) n'est détectée que si la session est **aussi abonnée à `sys/$hub`** et surveille son échéance. Sans battement reçu dans le délai borné fixé par #144, la session tient le Hub pour injoignable et redemande l'état. Les trois sujets d'un module, seuls, ne la détectent pas.
- Un abonné qui a vu en dernier (`E`, `r`) pour un module classe chaque message reçu de ce module (`E'`, `r'`) ainsi :

| Reçu | Sens | Ce que fait l'abonné |
| --- | --- | --- |
| `E' = E`, `r' = r + 1` | continuité | il applique le message |
| `E' = E`, `r' ≤ r` | doublon ou message ancien | il l'ignore |
| `E' = E`, message du module de rang `r' > r + 1` | **trou** : rangs `r + 1` à `r' − 1` perdus, soit `r' − r − 1` messages, occurrences comprises peut-être | il demande l'état (§ 8), puis reprend aux rangs qu'il indique |
| `E' = E`, battement `sys/$hub` avec `ranks[module] = H > r` | **trou en fin de flux** : rangs `r + 1` à `H` perdus, soit `H − r` messages | idem |
| `E' ≠ E` | **le Hub a redémarré** : rangs, générations et état antérieurs ne valent plus | il oublie tout, demande l'état, puis repart de la nouvelle époque |

- Le même tableau s'applique au flux `sys/$hub` avec son propre compteur. Le rang d'un battement ne sert qu'à la continuité de `sys/$hub` : il ne compte jamais les pertes d'un module, que seul `ranks` révèle.
- Un compteur est un `u64`. Si l'un arrive à saturation, le plan V7 s'arrête (codé pour le rang actuel). Le redémarrage ouvre alors une nouvelle époque.
- `meta/` n'est pas rangé. Une description incomplète, ou une valeur dont la génération n'a pas de description complète, compte comme un trou : l'abonné demande l'état.

### 6.3 La resynchronisation d'un module

Ce mécanisme remplace le `cmd/<module>/$etat` de la V7 § 10.3.

**Demande.** Le Hub publie `resync` sur `control/<module>`, avec un `id` neuf, la génération courante et `describe` (§ 7.6). Au moment du trou, il accepte la trame qui le révèle si elle est valide, et cale son compteur sur elle. Une seule demande reste ouverte par module.

**Réponse du module**, sur `in/<module>`, dans la même génération et d'un seul tenant (aucune trame vivante intercalée) :

1. si `describe` vaut `true`, la description complète, `index` 0 à `total − 1` ;
2. une trame `observe` par point lisible dont il connaît une valeur, avec la suite normale de ses `sequence` ;
3. une trame **`synced`** : `{"v":1,"kind":"synced","module","generation","id","first","last"}`. Ici, `first` et `last` bornent les `sequence` des `observe` de la réponse. Si la réponse n'en contient aucun, `first = last + 1`, et `last` est alors le dernier `sequence` produit.

**Achèvement.** La demande est **achevée** quand trois conditions sont réunies :

- le Hub a reçu `synced` avec le même module, la même génération et le même `id` ;
- il a reçu tous les `sequence` de `first` à `last` sans trou ;
- la description est complète, si elle était demandée.

Le Hub remet alors le module à l'état actif. Les points que la réponse ne republie pas gardent leur valeur et leur `stamp`. Leur fraîcheur relève de la santé (#145).

**Échec d'une tentative.** Une tentative échoue dans trois cas :

- `synced` n'arrive pas avant l'échéance de la demande ;
- un nouveau trou apparaît avant l'achèvement, dans la réponse ou à côté ;
- la description demandée reste incomplète.

Un `synced` dont l'`id` est inconnu ou ancien est ignoré. Après un échec, le Hub peut ouvrir une nouvelle tentative avec un `id` neuf. Après un nombre borné de tentatives, ou de trous dans une fenêtre bornée, la génération est **perdue** : le Hub publie `avail/` `hors_ligne`, et seule une nouvelle génération relève le module. La relance bornée de l'hôte relève de #144.

**Repli du module.** Un module incapable de répondre publie `lost` et redémarre sous une nouvelle génération.

L'échéance d'une demande, le nombre de tentatives et la fenêtre des trous sont des bornes fixées par #144. Elles ne changent pas ce protocole.

### 6.4 Génération et identités

**Amendement du 13 novembre 2026, décision du propriétaire « TRANSITION DOUCE » (#146).** Une génération décrit toujours un jeu fixe d'appareils et de points. Ajouter ou enlever un appareil ouvre une nouvelle génération ; une transition préparée permet de le faire sans déclarer le module perdu. Le protocole suivant est ajouté à la v1, entre composants du même build.

1. Le propriétaire courant publie sur `in/<module>` une trame fermée `replace` : `{"v":1,"kind":"replace","module":"…","generation":"<courante>","next_generation":"<nonce neuve>","catalogue":2}`. Seul le module authentifié pour cette identité peut l'émettre. La génération courante doit être active, sans resynchronisation ni transition déjà ouverte ; la génération suivante doit être différente et n'avoir jamais été utilisée par ce propriétaire dans la vie du Hub. Au plus 128 renouvellements sont admis dans cette vie du Hub : à saturation, le renouvellement est refusé, jamais une ancienne identité recyclée.
2. Le Hub ferme immédiatement l'admission de nouveaux ordres et invalide définitivement les permis non encore émis de l'ancienne génération. Il conserve le modèle officiel et ses dernières valeurs. Une seule description suivante est préparée, bornée à 64 Kio, 1 024 appareils, 16 384 points et **deux secondes monotones depuis `replace`**. Les `describe` suivants portent `next_generation` et le nouveau `catalogue`, avec les indices contigus habituels. Le module sérialise `replace` et tous les morceaux de sa description par rapport aux trames vivantes : aucune ne s'intercale. Le Hub refuse explicitement tout `observe`, `occur`, `seen` ou `synced` reçu pendant la préparation et fait échouer la transition. Si la trame refusée est une occurrence, il émet sur `sys/$hub` un message `health` portant `discontinuity: {module, generation, first, last, reason: "catalogue_transition"}` ; `first = last` est sa séquence source. Ce signal rangé annonce la perte à l'application, sans inventer ni rejouer l'occurrence, sans tampon supplémentaire. Une occurrence reçue ne disparaît donc jamais silencieusement dans ce renouvellement.
3. Le catalogue est un `u32` strictement croissant **par module, dans une incarnation d'hôte** : 1 à son démarrage, puis exactement précédent + 1 par transition réussie. Il n'est pas persisté entre redémarrages ; une nouvelle incarnation a une génération aléatoire neuve et peut repartir à 1. À `u32::MAX`, refuser le renouvellement, sans retour à zéro. La redescription d'une même génération pendant `resync` garde exactement son catalogue et ses identités.
4. Le Hub valide toute la description avant de modifier le présent. Au dernier morceau valide, il installe **atomiquement** le nouveau catalogue et ses identités, change la génération, remet `sequence` à zéro et rouvre l'admission. Il publie ensuite les morceaux `meta/` de cette génération d'un seul tenant. Aucun `lost` ni état de module `perdu` n'est produit pour une transition réussie. Les relevés suivants seuls établissent les valeurs fraîches ; aucune occurrence n'est inventée.
5. L'appareil que le catalogue n'annonce plus devient **absent de cette source**, distinct d'un retrait humain D-V3-15 : sa dernière description, ses valeurs, ses étiquettes et son histoire restent conservées, il n'est plus commandable par cette source. Il peut revenir sous son identité stable. Un nouvel appareil ne récupère jamais l'identité d'un ancien. Le retrait humain définitif, la succession et la libération des places restent hors de ce renouvellement.
6. Une trame `replace` rejouée, une génération ancienne ou une redescription spontanée sont ignorées ; elles ne prolongent aucune échéance et ne ferment pas l'admission du propriétaire actuel. Une seconde transition ne remplace jamais celle en cours. Une description préparée invalide, un trou de morceaux, une perte de liaison ou l'expiration des deux secondes font échouer la transition : aucun morceau du candidat n'entre dans le présent ; le dernier modèle reste conservé et devient indisponible selon la perte réelle du protocole. La génération suivante échouée n'est pas réutilisée. La reprise bornée relève de #144, avec une incarnation neuve, sans rejeu d'ordre.
7. Les échéances d'émission et de réponse de l'ancienne génération ne sont jamais prolongées. À l'échéance de réponse, le Hub rend l'issue humaine qu'il peut prouver. Le travail déjà remis à l'émission reste possédé sous son **ancienne** génération jusqu'à sa récolte effective, même si elle finit après ce délai : expiration, annulation et abandon de l'appelant ne valent pas collecte. Un résultat déjà acquis est conservé. Cela n'autorise ni une attente réseau sans borne ni un rejeu ; le transport borne et termine son travail, puis son propriétaire le récolte réellement. Une perte après remise à `cmd/` sans résultat acquis vaut `uncertain`, jamais `non_envoye`. Les demandes qui attendaient une approbation ne peuvent pas ressusciter un ancien permis après la bascule.
8. Le courtier TCP conserve la règle « une génération par connexion et module », avec cette seule exception authentifiée et bornée : après un `replace` de sa génération courante, il autorise les morceaux de la génération suivante annoncée. Il n'autorise pas un changement spontané, ni le retour à la précédente ; son `lost` de déconnexion vise la dernière génération annoncée. Un `lost` visant `next_generation` **avant** installation fait échouer la transition en cours ; il n'est pas ignoré comme une génération étrangère. Sur lien mémoire, le Hub applique les mêmes contrôles d'identité. Un `lost` ancien ne clôture jamais une génération nouvelle installée.

Une resynchronisation #144 ne chevauche pas un renouvellement : elle est rejetée pendant la préparation, et une transition ne démarre pas pendant une resynchronisation. Un état #148 capture soit le modèle antérieur complet, admission fermée pendant la préparation, soit le nouveau modèle complet ; jamais un mélange. Il filtre les valeurs par génération et catalogue, n'inclut aucune occurrence et ne consomme aucun rang. Les compteurs de rang par module ne sont pas remis à zéro par ce renouvellement ; seule `sequence`, attachée à la génération, repart à zéro. Les trames officielles gardent l'époque du Hub et les règles de jonction du § 8.

Sans transition douce, une génération nouvelle reste admise seulement après la perte de l'ancienne. Une nouvelle description dans la **même** génération reste admise seulement pendant une resynchronisation demandée avec `describe: true`.

## 7. Les charges

Toutes les charges sont des objets JSON en UTF-8, de 4 096 octets au plus. Un ordre (`command`) tient en 1 024 octets au plus. Le champ `v` est la **version du contrat**, et vaut `1`. Ce n'est pas la valeur.

Les trames échangées entre module et Hub (`in/`, `cmd/`, `control/`, `res/<module>`) sont **fermées** : un champ inconnu fait refuser la trame (`deny_unknown_fields`). En v1, le Hub, le courtier et les hôtes viennent du même build. Les messages du Hub vers les observateurs (`session`, `val/`, `evt/`, `avail/`, `sys/`, `meta/`, `res/$observer_<n>`) sont **ouverts** : un observateur ignore un champ qu'il ne connaît pas, et traite une valeur de `status` inconnue comme « incertain ».

### 7.1 `in/<module>` : du module vers le Hub

```json
{"v":1,"kind":"describe","module":"ariston_a","generation":"<128 bits hex>","catalogue":1,"index":0,"total":3,"b64":"<au plus 2 048 octets bruts, soit 2 732 caractères base64>"}
{"v":1,"kind":"observe","module":"ariston_a","generation":"…","catalogue":1,"sequence":88,"point":"ariston_a:velis_1/temperature","value":52.5,"source_ms":1794569811000,"contact":27,"cached":false}
{"v":1,"kind":"occur","module":"…","generation":"…","catalogue":1,"sequence":89,"point":"…/bouton","value":"appui_long","source_ms":1794569811020}
{"v":1,"kind":"seen","module":"…","generation":"…","sequence":89}
{"v":1,"kind":"synced","module":"…","generation":"…","id":"<nonce>","first":90,"last":112}
{"v":1,"kind":"lost","module":"…","generation":"…"}
```

- **`describe`** : la concaténation des morceaux, dans l'ordre d'`index`, forme le JSON `{"devices":[…],"catalogues":[…]}` du module, de 64 Kio au plus. Le code envoie aujourd'hui le morceau sous la forme `"bytes":[123,34,…]`, un tableau JSON de nombres, environ 3,5 fois plus gros que l'original. La v1 retient **`"b64"`**, du base64 standard avec remplissage, soit 1,33 fois l'original. Un morceau peut alors passer de 768 à 2 048 octets bruts, ce qui donne 2 732 caractères et laisse de la marge sous la limite de 4 096 octets (§ 12, E9).
- **`observe`** : la valeur au canon du point déclaré. Elle peut valoir `null`, qui signifie « inconnu ». `source_ms` est l'instant de la source, en heure murale.
- **`occur`** (à ajouter) : une occurrence sur un point déclaré comme tel dans la description. Elle n'est jamais fusionnée avec la précédente, n'est jamais une valeur présente et ne figure jamais dans l'état servi.
- **`seen`** : le témoin du module, qui porte le dernier `sequence` produit, sans l'incrémenter (§ 6.1). Sans `points`, il prouve seulement la vie de l'hôte. L'extension santé #145 ci-dessous permet de déclarer un contact appareil explicite.
- **`synced`** (à ajouter) : la fin d'une réponse à `resync` (§ 6.3).
- **`lost`** : la fin d'une génération, annoncée par le module ou par le courtier.

#### Extension santé #145 — rythme et preuve de contact

La description contient `health`, au même niveau que `devices` et `catalogues` :

```json
{"heartbeat_ms":10000,"devices":{"sample:device":{"period_ms":300000,"missed_reports":2}}}
```

`health.devices` associe chaque appareil déclaré à son rythme. Sans déclaration,
le repli explicite est **60 000 ms, deux pertes tolérées**, soit 180 s. Le kit
matérialise ces valeurs dans sa description. Le délai maximal sans contact est
`period_ms × (missed_reports + 1)` ; à l'échéance exacte, l'appareil devient `muet`.
La période doit être comprise entre 1 ms et sept jours, la tolérance entre 0 et 100.
`period_ms:null` déclare explicitement un appareil événementiel ou en veille :
il ne devient pas muet par silence. Sans premier contact attesté, aucune valeur
conservée ou description ne suffit à le déclarer en ligne.

`heartbeat_ms` règle séparément le témoin d'hôte : défaut **10 s**, minimum 1 s,
maximum 30 s. L'hôte l'émet indépendamment de ses relevés. Le Hub perd la génération
après trois périodes sans trame valide de cet hôte ; cette échéance ne dépend pas
du rythme d'un appareil. Un appareil muet n'arrête ni son module ni ses voisins.

`observe.contact` est une preuve entière `u64`, strictement positive, produite par
le module. Pour chaque point, elle progresse seulement lors d'un contact appareil
réel et nouveau ; elle est locale à la génération authentifiée. Un cache, une
restauration ou une réponse `resync` reprend la preuve du relevé original, jamais
un numéro neuf du seul fait de la retransmission. `sequence` continue de compter
les trames : ces deux compteurs ont des fonctions différentes. Une preuve ancienne
ou identique ne repousse aucune échéance et ne remplace pas une valeur plus récente.
Les occurrences, qui ne sont jamais rejouées par `resync`, attestent leur contact
par leur `sequence` neuf.

Un contact sans changement de valeur peut être déclaré par :

```json
{"v":1,"kind":"seen","module":"sample","generation":"…","sequence":89,"points":[{"point":"sample:device/on","contact":28}]}
```

`points` contient au plus 16 points lisibles, sans occurrence ni doublon. Un
`seen` vide ne rafraîchit aucun appareil. Une preuve ne vaut que pour son point,
son propriétaire et sa génération. Les `observe` retransmis pendant `resync` peuvent compléter le présent sans
inventer un contact. Une preuve nouvelle explicitement attestée par `seen.points`
ou une occurrence vivante conserve en revanche son instant de réception, même
pendant l'attente : elle relance l'échéance de l'appareil, sans rouvrir sa
disponibilité avant l'achèvement cohérent de la réparation. `observe.cached` est obligatoire : `false` atteste une lecture nouvelle ; `true`
identifie une retransmission (cache fournisseur identique ou réponse `resync`).
Le kit publie toujours `cached:true` dans sa réponse de réparation. Même une
preuve découverte pour la première fois dans un cache ne relance pas l'échéance.
Elle n'efface pas non plus un vrai contact reçu avant elle. Une observation
vivante, une occurrence ou un `seen.points` neuf garde immédiatement son Instant,
y compris entre les tentatives de réparation ; seule la disponibilité attend
l'achèvement cohérent. Aucune réserve de contacts par tentative n'est nécessaire.

Un adaptateur qui relit un cache fournisseur doit en conserver la révision
(`Observation::revision`), ou ne rendre aucune observation nouvelle. Une
réponse HTTP réussie et inchangée ne fabrique donc pas de contact.

Le Hub mesure ces durées avec ses `Instant` de réception. `source_ms` reste une
date descriptive : ni son âge, ni le futur, ni un recul d'horloge murale ne
prononcent une perte. Les transitions de disponibilité passent par `avail/` ;
la perte conserve la dernière valeur et son `stamp` sans republier `val/`.
L'apprentissage et la proposition humaine d'un rythme restent ultérieurs.

### 7.2 `val/<module>` : la valeur officielle

Forme v1, celle du code plus `hub_epoch`, avec un `rank` propre au module :

```json
{"v":1,"hub_epoch":"<128 bits hex>","rank":4127,"point":"ariston_a:velis_1/temperature","value":52.5,"available":true,
 "stamp":{"module":"ariston_a","generation":"<128 bits hex>","catalogue":1,"sequence":88,
          "received_ms":1794569811123,"changed_ms":1794569811123,"source_ms":1794569811000,"quality":"simulated"}}
```

- `stamp` contient des métadonnées, pas une seconde valeur. `received_ms` correspond au « dernier rapport » et `changed_ms` au « dernier changement » de la V7.
- `available` donne la disponibilité au moment de la publication. Le changement de disponibilité lui-même passe par `avail/`.
- **Taille** : 299 octets mesurés pour cet exemple sans `hub_epoch`, 346 octets avec. La v1 vise **400 octets au plus** pour une valeur scalaire dont les identifiants font 32 caractères au plus. La borne dure reste 4 096 octets.
- **La charge compacte de la V7 § 7.3** (`{"v","o","r","c","s"}`, environ 75 octets) **n'est pas retenue en v1.** Elle exige des clés courtes et un schéma porté par `meta/`, ce qui crée une seconde forme à entretenir. Il n'est pas prouvé que les octets comptent à l'échelle d'une maison. L'essai de charge de #148, sur 2 264 valeurs dans les trois topologies, tranchera. S'il montre que la taille compte, la compaction ouvrira `moli/v2/` à côté de `v1`. Les chiffres de mémoire et d'octets de la V7 (§ 7.3, § 11) décrivent donc cette cible, pas le contrat v1.

### 7.3 `evt/<module>` : une occurrence (à ajouter)

La forme est celle de `val/` sans `available` : `{"v":1,"hub_epoch","rank","point","value","stamp"}`. Chaque occurrence reçue produit un message, sans fusion ni tampon « dernière valeur gagne ». Elle n'entre pas dans l'état servi. Sa trace historique suit la sortie de compatibilité `Event`, comme une observation.

### 7.4 `avail/<module>` : la disponibilité (à ajouter)

```json
{"v":1,"hub_epoch":"…","rank":4128,"module":"ariston_a","generation":"…","device":null,"state":"hors_ligne","reason":"module_perdu"}
```

- Si `device` vaut `null`, le message concerne tout le module. Sinon, il porte un identifiant d'appareil.
- `state` prend une valeur parmi `en_ligne`, `muet` et `hors_ligne`. La santé par appareil de #145 produit `muet` ; la perte d'un module ou du courtier produit `hors_ligne`.
- `reason` est un code ASCII stable, traduit à l'affichage : `module_perdu`, `aucune_nouvelle`, `arret`, `courtier`, `resynchronisation_echouee`, ou d'autres codes ajoutés par #145.
- À la perte d'un module, **un seul** message `avail/` remplace la republication de chaque valeur avec `available:false` que fait le code aujourd'hui. La dernière valeur et son `stamp` restent dans l'état servi, comme l'exige #115.

### 7.5 `sys/$hub` : l'état du système (à ajouter)

```json
{"v":1,"hub_epoch":"…","rank":1,"kind":"start","broker":{"healthy":true},"modules":[{"module":"ariston_a","generation":null,"state":"attendu"}]}
{"v":1,"hub_epoch":"…","rank":57,"kind":"beat","ranks":{"ariston_a":4128,"ariston_b":310}}
```

- `kind` vaut `start` (premier message d'une époque, au rang `sys` 1), `health` (changement d'état d'un module ou du courtier) ou `beat` (battement périodique, avec `ranks`).
- Le battement permet à un abonné qui ne reçoit rien de distinguer trois situations : une maison calme, un Hub disparu ou redémarré, la perte du dernier message d'un flux. Sa période est bornée et fixée par #144, de l'ordre de 10 s.
- `state` d'un module : `attendu`, `actif`, `resynchronisation`, `perdu` ou `desactive`.

### 7.6 `cmd/` et `control/` : du Hub vers le module

```json
{"v":1,"kind":"command","module":"…","generation":"…","catalogue":1,"id":"<nonce>","point":"…","value":…,"expires_ms":1794569816000}
{"v":1,"kind":"cancel","module":"…","generation":"…","id":"<nonce>","expires_ms":1794569816000}
{"v":1,"kind":"resync","module":"…","generation":"…","id":"<nonce>","describe":false,"expires_ms":1794569816000}
```

- **`command`** : un ordre est publié une fois, après la garde, avec son permis encore vivant juste avant la publication. `expires_ms` est une échéance absolue, jamais renouvelée. Le module la recontrôle avec son horloge monotone ancrée (`effective_now`) et refuse tout ordre déjà échu ou trop lointain.
- **`cancel`** (statut v1 : **normatif**, absent de la V7) : il révoque l'identifiant pour la génération, même si le `cmd/` arrive après lui. Un module n'exécute jamais un identifiant révoqué. Une annulation reçue après l'émission ne rappelle rien : les octets déjà envoyés restent envoyés. Le module ne répond rien à un `cancel`. C'est la forme versionnée des marqueurs `$annule` de la V7.
- **`resync`** (à ajouter) : voir § 6.3. `expires_ms` est l'échéance de la tentative.
- Les identifiants admis ou révoqués sont bornés par génération, 128 aujourd'hui. Quand la borne est atteinte, le module refuse les nouveaux ordres plutôt que d'évincer une révocation.

### 7.7 `res/<module>` : l'issue rendue par le module

```json
{"v":1,"kind":"result","module":"…","generation":"…","id":"<nonce>","status":"simulation"}
```

Le code connaît trois valeurs de `status` : `simulation`, `refused` et `uncertain`. Le vocabulaire complet des issues de la V7 § 5.6, avec « exécuté par le pont », « confirmé » et les autres, est ajouté par #146 **dans la v1**. Ajouter une valeur reste compatible à une condition : le Hub doit traiter une valeur inconnue comme `uncertain`. Aujourd'hui, `Issue` est une énumération fermée. Une issue indécodable est ignorée, et le Hub attend l'échéance (§ 12, E10).

### 7.8 `req/$observer_<n>` et `res/$observer_<n>` : observateurs

```json
{"v":1,"kind":"request","epoch":"<session>","id":"r42","point":"…","value":…,"generation":"…","catalogue":1}
{"v":1,"kind":"snapshot","epoch":"<session>","id":"r43"}
```

Les issues renvoyées sur `res/$observer_<n>` ont toutes la même enveloppe :

```json
{"v":1,"request_id":"r42","epoch":"<session>","status":"non_envoye","reason":"refused","sent":false,"state_confirmed":false}
```

- `status` vaut aujourd'hui `non_envoye`, `retenue` (avec `approval`) ou `snapshot`. #146 l'étend au vocabulaire des issues.
- `sent` ne vaut `false` que si l'ordre n'est **certainement** pas parti. Après une publication sur `cmd/`, une issue `uncertain` doit dire `sent` inconnu, et non `false` (§ 12, E10).
- L'observateur ne déclare ni origine, ni acteur, ni rôle. Le serveur les établit à partir de la session (codé).

### 7.9 Façade des pilotes historiques — amendement du 14 novembre 2026

Les pilotes historiques utilisent une admission unique par `in/<module>`. La
façade traduit leurs clés natives selon le § 4, garde le catalogue et le cache de
source, puis remet chaque ordre uniquement après son `cmd/`, sous le permis
vivant du Hub. Les erreurs de l’API historique restent exactes ; une remise
historique ne devient jamais une confirmation d’état. `cmd/` et `res/` gardent
les issues du § 7.7. Aucun ordre n’est rejoué.

**Pulsation d’un état.** `observe` accepte le booléen optionnel `pulse`, faux par
défaut. Il demande la diffusion forcée d’un état historique seulement lors d’une
admission vivante et ouverte. Il n’agit jamais avec `cached:true`, pendant une
resynchronisation ou pendant une transition de catalogue. Une occurrence typée
reste portée par `occur` et n’entre jamais dans l’état servi. Ni restauration ni
réparation ne recréent une pulsation ou une occurrence.

**Disponibilité explicite par appareil.** `in/<module>` accepte la trame fermée
`availability` avec `v`, `module`, `generation`, `catalogue`, `sequence`, `device`,
`online`, `contact` et `cached`. `online` et `cached` sont des booléens ; `contact`
est un entier strictement positif. La trame partage le compteur `sequence` des
observations et occurrences, avec les mêmes règles de trou, doublon et ancienne
génération. Le propriétaire authentifié, la génération et le catalogue doivent
correspondre à l’admission courante ; l’appareil appartient au module et à sa
description. Les bornes d’inventaire et de trame restent celles des § 4 et 7.

Une disponibilité négative ferme la disponibilité sans retirer la dernière
valeur. Une disponibilité positive exige une preuve nouvelle, strictement
supérieure à la dernière preuve de statut de cet appareil et attestée en direct.
Une preuve ancienne ou en cache ne réactive jamais un appareil et ne renouvelle
jamais son contact monotone. Une retransmission garde `contact`, `cached:true`
et le statut d’origine. Une annonce de statut ne crée aucune valeur de point.
Un battement d’hôte continue de prouver uniquement la vie de l’hôte.

**Identité publique d’une occurrence détenue par le Hub.** `evt/` peut porter le
champ ouvert `occurrence`, contenant l’identité métier déjà attribuée : `id`
(`source`, `sequence`), `stream`, `position`, `point`, `value`, `ts`, `durable` et,
si présente, la corrélation publique `correlation`. Les identités gardent leurs
bornes métier ; le champ et son enveloppe respectent la borne existante de
4 096 octets. Aucun objet de métadonnées privées, acteur, secret ou saisie privée
n’est exporté. Cette sortie conserve la même identité que l’événement métier,
est exportée une seule fois, et n’est jamais réadmise dans `in/`. La barrière de
schéma et les pertes QoS 0 du § 5 s’appliquent aussi à cette sortie : aucune
occurrence perdue n’est mise en réserve pour un rejeu.

**Qualités de provenance.** `stamp.quality` peut porter `observed`, `cached` ou
`computed`, en plus de `simulated` et `unknown`. Ces chaînes décrivent la
provenance ; aucune ne constitue une preuve de contact de santé. Une valeur
nulle reste inconnue. Un consommateur garde la règle des messages ouverts et ne
ferme pas sa liaison pour une qualité inconnue.

**Âge lors d’une transition douce.** Le § 6.4 conserve l’instant monotone du
contact seulement pour le même propriétaire, la même source et un appareil dont
la description est inchangée. Le délai est recalculé selon sa politique déclarée.
Les compteurs de preuve sont remis à zéro avec la génération sans renouveler
cet instant ni rouvrir un ancien permis. Une perte (`lost`) ou un redémarrage ne
transmet aucun ancien contact à la nouvelle incarnation. Le cache seul ne peut
pas rétablir la santé.

Les deux bouts de ces trames fermées entrent dans le même build. Il n’y a aucun
nouveau sujet ni famille, aucun retenu et aucun changement de QoS. Le § 5, y
compris le raccord #168, reste applicable.

**Texte d’erreur borné (amendement du 22 novembre 2026, #174).** Une commande
de la façade garde au plus r octets de texte d’erreur, réservés avec elle. Un
texte plus long n’est jamais refusé : la façade le coupe sur une frontière
UTF-8, et le marqueur traduit donne la taille totale et l’identifiant de
commande du fil. Pour un point de commande privé, la façade rédige d’abord le
texte. Elle rend ensuite le résultat, puis écrit le texte complet au journal du
core, sous la cible `moli_facade_detail`. Variante, identifiant d’approbation,
statut, issue et classe HTTP restent exacts. Aucun sujet, champ ni trame ne
change. Détail et conditions : finalisation des résultats natifs v3, amendement
du 22 novembre 2026.

## 8. Le canal d'état d'un nouvel abonné

Un abonné qui arrive, qui a vu un trou ou qui a vu une nouvelle époque demande l'état par `snapshot` sur `req/<sa session>`. Ce mécanisme remplace les sujets `etat/demande` et `etat/<abonné>` de la V7 § 10.4. La demande et la réponse restent dans les familles existantes, et le droit de la session suffit.

**Côté Hub :**

- Le Hub prend l'état **en une fois**, à un instant où son acteur ne publie rien d'autre. Tous les blocs d'un même état portent donc le même `request_id`, le même `hub_epoch` et les mêmes `ranks` : le rang de chaque module au moment où l'état est pris.
- Il répond **sur `res/<sa session>` seulement**, par blocs de 4 096 octets au plus, numérotés `index` sur `total` :
  `{"v":1,"request_id","epoch","status":"snapshot","hub_epoch","ranks":{…},"index","total","descriptions":[…],"values":[…],"avail":[…]}`.
- L'état contient les descriptions, la dernière valeur de chaque point autorisé avec son `stamp`, et la disponibilité. Il ne contient **jamais** d'occurrence.
- Il ne contient que ce que le permis de la session autorise. Comme le flux d'un module reste visible en entier par toute session autorisée sur ce module, le filtrage par pièce reste hors v1 (§ 10).
- **L'état n'est jamais republié sur `val/` ni sur `meta/`** et ne consomme aucun rang. Le code fait aujourd'hui l'inverse (§ 12, E6).

**Côté abonné :**

**Règle de base : une occurrence reçue n'est jamais jetée en silence.** L'état absorbe les **valeurs** et les **disponibilités**, pas les occurrences. L'abonné tient donc, par module, un **curseur de livraison des occurrences** : le rang de la dernière occurrence livrée à l'application. La demande d'état ne remet pas ce curseur à zéro.

1. Dès l'envoi de la demande, l'abonné **met de côté** les messages des flux qu'il reçoit, dans une réserve bornée.
2. Il n'installe l'état qu'après avoir reçu et validé **tous** les blocs. Ils doivent tous porter le même `request_id`, `hub_epoch` et `ranks`, et `index` doit aller de 0 à `total − 1`.
3. À l'installation, pour chaque module :
   - les messages `val/` et `avail/` mis de côté de rang inférieur ou égal à `ranks[module]` sont écartés : l'état les contient déjà ;
   - les occurrences `evt/` mises de côté et non encore livrées sont livrées une fois, dans l'ordre des rangs, **quel que soit leur rang par rapport à `ranks[module]`** ;
   - les messages de rang supérieur à `ranks[module]` sont ensuite appliqués dans l'ordre, et la continuité est vérifiée à partir de `ranks[module]`.
4. **Signal de discontinuité.** Pour une session déjà active, dont le dernier rang continu est `r`, les rangs de `r + 1` à `ranks[module]` qui n'ont été reçus ni avant la demande, ni dans la réserve, ont pu contenir des occurrences. L'abonné signale cette plage à l'application **avant** de reprendre. À la première ouverture, l'état fixe le point de départ et aucune plage n'est signalée.
5. La tentative est **invalide** dans quatre cas : un bloc manquant, un délai dépassé, une réserve qui déborde, ou une époque qui change pendant le transfert. Dans la même époque, l'abonné livre d'abord les occurrences reçues dans la réserve, puis il écarte le reste et refait une demande avec un `id` neuf. S'il doit jeter des occurrences (réserve débordée, époque changée), il signale à l'application la discontinuité et la plage concernée avant toute reprise.

L'état reconstruit le présent ; il ne reconstruit jamais les occurrences.

**Précision du 14 novembre 2026, arbitrage de l'Architecte Rust pour #168.**
Le chemin `snapshot` actuel, antérieur aux blocs de #148, n'a pas de budget
absolu de transfert. #168 n'en introduit aucun : il émet dans l'ordre tant que
le transport admet, puis arrête **au premier refus**, sans attente ni réessai.
Les éléments et rangs déjà acquis restent acquis ; le marqueur final positif
`res/status:snapshot` n'est pas émis après un refus intermédiaire. Le refus
existant est adressé au seul demandeur s'il peut être admis immédiatement.
Sinon, l'annulation locale de cette session fait remonter une rupture par
`ObserverSession::recv`, et la passerelle API ferme sa socket hors de la file
MQTT saturée. Le Hub, les autres sessions et les travaux d'ordre déjà émis
conservent leur vie et leur collecte. Une nouvelle demande d'état prend un
identifiant neuf ; elle ne rejoue aucun ordre.

Un snapshot peut admettre tous les `meta/` d'un module puis échouer sur une
valeur ou son marqueur final. Le schéma de ce module est alors prêt pour les
exports suivants et son curseur est annulé ; la tentative d'état reste
incomplète, sans marqueur positif. Un refus avant la complétude des `meta/`
n'ouvre jamais ce flux.

Cette règle ne prétend pas que le client web actuel réalise déjà la réserve,
l'installation atomique, le délai et la jonction du §8.5. Le chemin existant
republie encore `meta/` et des `val/` rangées (E6) ; #168 préserve leurs rangs,
y compris ceux d'un refus, sans anticiper leur migration vers les blocs.

Les bornes, comme la taille de la réserve et le délai d'une tentative, sont fixées par #148. Les consommateurs intégrés au processus du Hub (historique, automatismes, API) lisent l'état en RAM, pas par MQTT.

## 9. Évolution du contrat

Amendement du **14 novembre 2026**, décision du propriétaire pour #147 : les
cinq extensions du § 7.9 (`observe.pulse`, `availability`, `evt.occurrence`,
qualités de provenance, âge de contact en transition douce) sont acceptées en
v1 avec les garde-fous normatifs et un témoin par extension. Elles sont livrées
avec les deux bouts dans le même build ; elles ne changent ni les sujets ni les
familles, le QoS 0, l’absence de retenu ou l’interdiction de rejouer un ordre.


- Le préfixe `moli/v1/` et le champ `v` changent ensemble. Un changement incompatible ouvre `moli/v2/` à côté de `v1`, pour une période de transition.
- Ces changements restent compatibles en v1 : une valeur de `status` ou de `reason` nouvelle, un champ nouveau dans un message du Hub vers les observateurs, une trame `kind` nouvelle de module vers Hub, ajoutée en même temps aux deux bouts du même build.
- Amendement #146 du 13 novembre 2026 : `replace` (§ 6.4), publié sur `in/<module>`, est une nouvelle trame v1 fermée ajoutée simultanément au module, au courtier et au Hub. Elle est la seule exception au refus de changement de génération sur une connexion vivante ; aucune autre règle de transport n'est modifiée.
- Ces changements sont incompatibles et imposent `v2` : un niveau de sujet en plus, le QoS 1, les retenus, une clé renommée, une charge compacte.

## 10. Hors périmètre v1

| Hors v1 | Pourquoi | Où cela reste décrit |
| --- | --- | --- |
| Clients extérieurs sur le courtier (Zigbee2MQTT, appareils du réseau local, secours en lecture seule), avec ACL par motifs et quotas | le courtier n'écoute qu'en boucle locale et n'admet que le Hub et les modules ; l'ACL par motifs n'existe pas | V7 § 6.1, § 6.2, § 6.4, § 15, § 18 |
| Observateur branché directement sur le courtier | la livraison ordonnée et l'amorçage de session ne sont tenus que par la passerelle (§ 3.2) | — |
| Sujets par appareil et par point | retenus seulement si des clients extérieurs doivent filtrer par sujet ; ce sera alors en `v2` | V7 § 7.1 (arbre du 22 octobre) |
| QoS 1, retenus, testament, sessions persistantes | refusés par le courtier ; contraires à l'absence de rejeu | V7 § 8.4.4 pour les ponts extérieurs |
| `ord/`, `meta/forme/<f>`, `prive/<pair>`, rang par pièce `sp`, `in/<module>/$issue`, charge `cmd` à `d`/`i`/`f`/`E` | contrats de l'analyse ordres v3, non validée ; aucun code | ordres v3 § 10.5, § 12, § 16 |
| Continuité pour une vue partielle d'un module, et filtrage du flux par pièce | le rang est tenu par module ; une vue plus fine demande un rang par périmètre | ordres v3 § 16.3 |
| Redélivrance des occurrences récentes après un trou (queue du flux en RAM) | la v1 détecte la perte, elle ne la répare pas | V7 § 10.3 |
| Charge compacte de `val/` | voir § 7.2 ; à trancher après l'essai de #148 | V7 § 7.3, § 11 |
| Plusieurs foyers sur un même Hub | le préfixe et le Hub sont uniques ; v1 suppose une installation par foyer, une hypothèse du code à confirmer (Q5 du rapport) | — |
| Moteur à sujets propre, remplaçant `rumqttd` | aucune nécessité prouvée | V7 § 6.1, § 9.4.3 |

## 11. Ce qui est normatif dans la V7 pour le socle

« Normatif » signifie que le socle doit s'y conformer, avec les amendements de cette décision. « Cible » signifie une direction de conception, sans obligation pour le socle v1.

| Section de `mqtt-modules.md` | Statut |
| --- | --- |
| § 2, décisions du 22 octobre : Hub seul propriétaire de la vérité, courtier qui diffuse, aucun retenu | **normatif** |
| § 6.2, niveaux de confiance | **normatif tel qu'amendé** : rôles vérifiés pour tous (§ 3.1) ; clients extérieurs hors v1 |
| § 6.3, ce que le courtier garde | **normatif** ; la ligne « messages QoS 1 en vol » est sans objet |
| § 6.1, § 6.4, reprise et réglage de `rumqttd` | cible ; le code règle 2 segments de 16 Kio au lieu de 4 de 64 Kio (voir #144) |
| § 7, sujets et charges | **remplacé** par cette décision ; le texte du 22 octobre reste comme trace |
| § 8.1, § 8.2, chemin d'une valeur et d'un ordre ; § 8.4.3, pas de rejeu | **normatif** |
| § 8.4.4, QoS des ponts extérieurs | cible, hors v1 |
| § 5.6, vocabulaire des issues | **normatif pour #146** |
| § 5 (reste), § 3, § 4, kit, profils, exemples | cible |
| § 9.4.1, cloisons | normatif dans le principe ; la tenue en mode fusionné reste à prouver (rapport, C11) |
| § 9.4.2, relance d'un module en processus | cible ; la politique de relance est décidée par #144, et toute relance ouvre une nouvelle génération sans rejouer aucun ordre |
| § 10.1, le seul écrivain | **normatif**, sauf le journal par lots de 100 ms (cible) |
| § 10.2, boucle d'ingestion | esquisse ; tampon d'entrée cible (rapport, C12) |
| § 10.3, trous | **normatif tel qu'amendé** (§ 6) |
| § 10.4, état courant | **normatif tel qu'amendé** (§ 8) |
| § 10.5, santé par appareil | **normatif**, réalisé par #145 |
| § 11, mémoire | cible ; ses chiffres ne décrivent pas la v1 (§ 7.2) |
| § 12 à § 21 | cible |
| § 22, plan | cible ; l'ordre de réalisation suit le backlog : #115, puis #149 et #143 à #148 |

Dans l'analyse ordres v3, le § 10.5 et les sujets du § 16 sont **hors v1** (§ 10). Les règles d'ordres et de droits (§ 11 à § 13), qui ne dépendent pas des sujets, ne sont pas concernées par cette décision.

## 12. Écarts que le code doit encore combler

| # | Écart avec ce contrat | Code lu | Ticket |
| --- | --- | --- | --- |
| E1 | Un trou de `sequence` fait passer le module à l'état perdu définitif, au lieu de déclencher `resync` | `runtime mqtt/ingest.rs` (`apply`, `lost`) ; `mod.rs` (`packet`) | #144 |
| E2 | `Notification::Unschedule` est traité comme une rupture : le lien du Hub tombe, puis tout le plan V7 | `moli-courtier/src/lib.rs` (`recv`, `subscribe_ready`) ; `runtime mqtt/mod.rs` (`run`) | #144 |
| E3 | Protocole de resynchronisation absent : trame `resync` sur `control/`, réponse d'un seul tenant de l'hôte terminée par `synced`, achèvement, échec, tentatives bornées, re-description dans la même génération (refusée aujourd'hui), délai de description incomplète | `wire.rs` ; `host.rs` ; `context.rs` ; `ingest.rs` | #144 |
| E4 | `sys/$hub` absent : pas de message `start`, pas de battement avec `ranks`, rôles du courtier à étendre | `lib.rs` (`Role::permits`) ; `runtime mqtt/mod.rs` | #144 |
| E5 | `hub_epoch` absent de `val/` ; un seul rang global remis à 0 sans époque, au lieu d'un rang par module et d'un rang `sys` | `runtime mqtt/mod.rs` (`Official`, `rank`) ; `ingest.rs` ; `requests.rs` | #148 |
| E6 | L'état est republié sur `val/` et `meta/` partagés et consomme des rangs. Il doit partir en blocs cohérents sur `res/<session>`, avec `ranks`, sans occurrence ; la jonction côté abonné suit le § 8 (curseur des occurrences, signal de discontinuité) | `runtime mqtt/requests.rs` (`dispatch`, `Snapshot`) | #148 |
| E7 | Le Hub s'abonne à ses propres `val/+` et `meta/+` pour alimenter les observateurs ; il doit les passer directement à la passerelle, dans l'ordre de publication | `runtime mqtt/mod.rs` (`start`, `packet`) ; `requests.rs` (`Gateway::forward`) | #148 |
| E8 | `avail/` absent ; la perte republie chaque valeur avec `available:false` ; fraîcheur fixée en dur à 3 s et à 3 000 ms en heure murale ; `seen` sans `sequence` et sans période de battement bornée | `ingest.rs` (`lost`, `apply`) ; `mod.rs` (`tick`) ; `wire.rs` (`Seen`) ; `host.rs` | #145 |
| E9 | Morceaux de description en tableaux JSON de nombres (`bytes: Vec<u8>`) au lieu de `b64` ; morceaux de 768 octets | `moli-modules/src/wire.rs` (`Describe`, `CHUNK`) ; `context.rs` ; `mqtt-observer.js` (`message.bytes`) | #146 |
| E10 | Trois issues seulement, dans une énumération fermée : une issue inconnue est ignorée au lieu de valoir `uncertain`. `res/<session>` dit toujours `sent:false`, même pour `uncertain` après publication du `cmd/` | `wire.rs` (`Issue`) ; `runtime mqtt/mod.rs` (`result`) ; `endpoint.rs` (`complete_route`) | #146 |
| E11 | `catalogue == 1` codé en dur ; jeu d'identités figé entre générations (« fixture identity set changed »). Amendement du 13 novembre : renouvellement gracieux `replace` et bascule atomique selon § 6.4, à réaliser et prouver | `wire.rs` ; `context.rs` ; `ingest.rs` ; `requests.rs` ; `endpoint.rs` ; `moli-courtier/src/tcp.rs` | #146 (API, Hub) et #144 (exception authentifiée TCP) |
| E12 | Bornes de module trop étroites pour de vrais pilotes (8 appareils, 256 points). Clé de point validée par `identifier`, qui refuse le `.`, au lieu de la grammaire du § 4 | `ingest.rs` (`apply`, `Describe`) | #146 (grammaire, bornes) et #147 (correspondance des clés natives) |
| E13 | Trame `occur` et famille `evt/` absentes ; aucun attribut « occurrence » dans la description d'un point | `wire.rs` ; `ingest.rs` ; `moli-core` (`PointSpec`) ; `Role::permits` | #146 |
| E14 | Rôles du courtier à étendre à `evt`, `avail` et `sys` (publication par le Hub, abonnement exact par les observateurs) | `moli-courtier/src/lib.rs` (`Role::permits`) | avec E4, E8 et E13 |
| E15 | Le client web ne contrôle ni `hub_epoch` ni la continuité du rang ; il ferme sur un trou de description au lieu de redemander l'état ; il ne s'abonne qu'à `meta/` et `val/` (il manque `evt/`, `avail/`, `sys/$hub`) ; il n'a ni réserve ni installation validée de l'état, ni curseur de livraison des occurrences ; il ne surveille pas l'échéance du battement `sys/$hub` | `clients/web/src/lib/mqtt-observer.js` | #148 |
| E16 | La passerelle n'est documentée ni par sa portée réseau ni par son amorçage `moli/v1/session` ; sa livraison doit rester ordonnée et ne servir que les abonnements exacts | `modules/api/moli-api/src/mqtt.rs` | #148 (avec E7) |

Ces écarts n'invalident pas les acquis relevés par le rapport : rôles stricts, permis vivant, absence de rejeu, échéance absolue et générations. Aucun ne demande de changer l'arbre des sujets.

## 13. Contradictions du rapport du 13 novembre

| # | Contradiction | Sort |
| --- | --- | --- |
| D1 | « Aucun retenu » contre « méta retenue », « val/ (retenu) » | **levée** : aucun retenu, pour aucune famille. V7 § 7.4, § 9.4.3 et § 10.2 corrigés |
| D2 | Quatre arbres de sujets | **levée** : un seul arbre, celui du § 3. Le POC et l'arbre du 22 octobre deviennent des traces ; ordres v3 § 10.5 est hors v1 |
| D3 | Canal d'état : `etat/` dans la V7, rien dans ordres v3 | **levée** : `snapshot` sur `req/<session>`, blocs cohérents sur `res/<session>`, jonction avec le flux définie (§ 8) |
| D4 | Relance d'un module : la V7 relance, le POC non | **classée** : hors contrat. Le contrat impose seulement qu'une relance ouvre une nouvelle génération sans rejouer aucun ordre ; la politique relève de #144 |
| D5 | Plan V7 § 22.2 (miroir, puis façade) contre la verticale fixture de #115 | **classée** : le § 22 n'est plus qu'une cible ; l'ordre suit le backlog (#115, puis #149, #143 à #148, dont la façade #147) |
| D6 | Aucune liste des sections normatives de la V7 | **levée** : § 11 |
| C2 | Sujets par appareil et par point contre un sujet par module | **levée** : un sujet par module. Les sujets par appareil passent hors v1 |
| C3 | QoS 1 contre QoS 0 | **levée** : QoS 0, rang par module, témoins, resynchronisation et échéance (§ 5, § 6) |
| C4 | `evt/`, `avail/`, `sys/` absents ; `control/` non documenté | **levée** : trois familles ajoutées au contrat, à coder (E4, E8, E13) ; `control/` normatif (§ 7.6) |
| C5 | Charge compacte de la V7 contre charge réelle d'environ 300 octets ; descriptions environ 3,5 fois trop grosses | **levée** : forme réelle normative avec `hub_epoch`, taille visée de 400 octets au plus ; base64 pour les descriptions (E9) ; compaction hors v1 |

## 14. Options écartées

| Option | Pourquoi elle est écartée |
| --- | --- |
| Arbre V7 § 7, par appareil et point, avec QoS 1 | décision du propriétaire ; davantage de sujets à borner ; le QoS 1 ne protège pas des pertes réelles d'un courtier local (journal plein, `Unschedule`, rupture) et ajoute des doublons |
| Arbre ordres v3 § 10.5 | dépend de l'analyse ordres v3, non validée ; aucun code |
| Famille `etat/` séparée | `req/` et `res/` de la session portent déjà le bon cloisonnement ; une famille de moins à protéger |
| Un rang global pour tout le flux du Hub | une session autorisée sur une partie des modules voit de faux trous (rang 1 pour A, 2 pour B, 3 pour A) ; le droit d'observateur est justement défini par module |
| Un rang par famille | trois compteurs par module, et des pertes d'une famille invisibles à qui ne suit qu'une autre ; le rang par module couvre les trois familles d'un coup |
| Détection sans témoin | la perte du dernier message d'un flux resterait invisible tant que le flux se tait |
| Charge compacte dès la v1 | gain non prouvé ; débogage moins lisible ; à reconsidérer sur la mesure de #148 |
| Description en texte brut dans une chaîne JSON | un découpage à 2 048 octets peut couper un caractère UTF-8 ; l'échappement des guillemets double presque la taille ; le base64 reste prévisible |

## 15. Relecture

| Date | Relecteur | Constat | Suite donnée |
| --- | --- | --- | --- |
| 13 novembre 2026 | Architecte Rust — intégration et relecture (lecture statique) | 1. Un rang global ne vaut que pour qui reçoit tout le flux | rang par module, continuité exigée sur les trois sujets d'un module, livraison ordonnée par la passerelle (§ 3, § 3.2, § 6.2, E5, E7) |
| | | 2. La perte du dernier message n'est pas détectée | `seen` porte le dernier `sequence` ; battement `sys/$hub` avec `ranks` ; délai pour une description incomplète (§ 6.1, § 6.2, § 7.5, E3, E8) |
| | | 3. La resynchronisation n'a ni réponse corrélée ni fin | trame `synced`, achèvement, échec, tentatives bornées (§ 6.3, E3) |
| | | 4. La jonction de l'état avec le flux reste implicite | état cohérent unique, réserve bornée, installation validée, invalidation, signal de perte d'occurrences (§ 8, E6, E15) |
| | | 5. L'amorçage `moli/v1/session` et la portée de la passerelle manquent | § 3.2, § 2 point 9, § 10, E16 |
| | | 6. La grammaire des clés et le repli d'une issue inconnue ne sont pas tenus | grammaire des clés au § 4 ; E10 et E12 précisés |
| | | Précisions de forme : exemple base64, filtres `+` des observateurs, causes de perte | § 3, § 5, § 7.1 |
| 13 novembre 2026 | même relecteur, seconde lecture | 1. Le témoin et le message numéroté sont confondus dans la règle du trou ; la plage perdue n'est pas calculée de la même façon ; la détection en fin de flux suppose `sys/$hub` | règles séparées et plages explicites (§ 6.1, § 6.2) ; abonnement à `sys/$hub` et surveillance de son échéance exigés pour la détection en fin de flux ; note V7 § 10.3 alignée |
| | | 2. Une demande d'état peut jeter en silence une occurrence reçue | curseur de livraison des occurrences, livraison des occurrences mises de côté quel que soit leur rang, signal de discontinuité avant reprise, y compris sur tentative invalide (§ 8, E6, E15) ; note V7 § 10.4 alignée |

| 13 novembre 2026 | même relecteur, lecture ciblée | **Avis documentaire final : OK.** Les deux dernières réserves sont levées. L'avis ne valide ni compilation, ni exécution, ni intégration ; E1–E16 restent à réaliser dans leurs tickets | consigné sur #143 |
