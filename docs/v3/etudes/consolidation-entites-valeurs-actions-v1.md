# Un langage commun pour les données de la maison.

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

PROPOSITION — NON IMPLÉMENTÉE



Entités, valeurs, fonctions et intégrations : voir les contrats existants, puis consolider leur représentation et leur stockage.

**44**paquets du catalogue

**12**variantes Kind

**26**sémantiques

**89**points de profils statiques

<a id="lecture"></a>

Analyse / 01

## Ce que cette version permet de décider

Comment unifier les valeurs et les actions de Moli sans perdre le sens des données, la sûreté des commandes ni le budget mémoire ?

Cette V1 est un inventaire statique et une proposition de consolidation. Elle ne change aucun contrat d’exécution. Les familles d’entités ci-dessous sont des regroupements d’analyse : `Device` ne porte actuellement aucun enum de type d’appareil.

**Périmètre réel.** Le corps initial analyse le dépôt. Le complément final « Les deux Home Assistant » ajoute désormais les états, attributs, registres et services de deux exports privés hors ligne. Aucun système en production n’a été interrogé en direct ; la couverture et les limites des exports sont détaillées dans ce complément. L’expression « zozos assistants » est interprétée provisoirement comme Home Assistant, à confirmer.

Révision source : `a83589366f67d6b8273a10ad41658d688e498fda`. Génération à partir du contenu local, qui peut inclure des modifications non commitées. Aucun secret, nom d’appareil réel, emplacement ou identifiant de maison n’est lu par le générateur.

<a id="constats"></a>

Analyse / 02

## Quatre dimensions à démêler

Identité stable
**appareil / point**→Valeur
**forme + grandeur + rôle**→Capacité
**lecture / action / événement**→Persistance
**source / projection / historique**

| Constat vérifié | Conséquence | Source |
| --- | --- | --- |
| 5 variantes Value ; 12 variantes Kind ; 26 variantes Semantic | Kind mélange forme scalaire et propriétaire métier ; Semantic mélange grandeur, usage et protection. | engine/moli-core/src/spec.rs engine/moli-core/src/value.rs |
| Device possède des points et éventuellement des membres, sans type d’entité exclusif | Classer par capacités cumulables : une prise peut mesurer ; une caméra peut détecter. | engine/moli-core/src/model.rs |
| Kind sait déjà distinguer opérations, occurrences et cache | Préserver is_operation, is_occurrence et uses_state_cache pendant toute migration. | engine/moli-core/src/spec.rs |
| Diagnostic et Config sont larges ; Control et Lock participent aux protections | Ajouter les dimensions manquantes sans supprimer prématurément les sémantiques de garde. | docs/components/coeur.md |
| Les profils exposent binary/numeric/enum/text ; les pilotes peuvent construire des points dynamiques | Une liste lexicale du code ne remplace pas le catalogue d’une instance. | docs/components/profils.md |

<a id="entites"></a>

Analyse / 03

## Vue par type d’entité

Regroupement par affinité : les capacités se cumulent, les identités ne fusionnent pas. La colonne intégrations indique des familles de couverture, pas la présence vérifiée de chaque point sur chaque modèle.

| Famille | Intégrations et moteurs | Valeurs | Actions | Point de consolidation |
| --- | --- | --- | --- | --- |
| Lumière et groupe | hue, z2m, tapo, tuya, twinkly, overkiz | marche, luminosité, température de couleur, couleur | affecter ; couleur composite ; groupe | Un groupe possède ses membres ; garder leurs protections. Luminosité native et % nécessitent un adaptateur explicite. |
| Prise et relais | z2m, tuya, tapo, overkiz, Meross (mesures) | marche, W, Wh/kWh, V, A | affecter ; basculer si contrat permis | Une prise multifonction cumule commande et mesure. Énergie cumulative ≠ puissance instantanée. |
| Climat et eau chaude | daikin-brp069, ariston, voltalis | température, consigne, mode, ventilateur, préréglage | consigne ; sélection de mode | Une consigne en °C a une grandeur température et un rôle consigne ; Config seul est trop large. |
| Capteur ambiant et sécurité | z2m, netatmo, iopool, open-meteo, open-meteo-air, reolink, frigate, esphome | mesure, contact, occupation, fuite, fumée, qualité air/eau | lecture ; événement selon équipement | Prévision et observation ont des temporalités distinctes. Contact ouvert ≠ alimentation éteinte. |
| Volet et portail | overkiz, z2m, tuya | position, mouvement, état | ouvrir ; fermer ; arrêter ; positionner | Le sens de 0/100 et les limites viennent du pilote ; aucun renommage ne doit inverser une commande. |
| Serrure et clavier | nuki, z2m | verrou, batterie, occurrence publique | verrouiller ; déverrouiller ; tirer le pêne | Les codes privés restent dans le canal dédié, sans valeur publique ni historique. |
| Caméra et vision | reolink, frigate | occupation, détection, enregistrement, métadonnées | réglages ; accès média séparé | Ne pas mettre les images dans une valeur texte. Accès protégé et capacité média distincte. |
| Audio et télévision | sonos, philips, samsung, androidtv, cast, alexa | volume, sourdine, transport, application, média | lecture ; pause ; arrêt ; touche ; média ; annonce | Distinguer volume récepteur et média ; une perte de liaison signifie inconnu, pas arrêt. |
| Machine et impression | bambu, klipper, moonraker, ipp, landroid, roborock | état métier, progression, températures, erreur | démarrer ; pause ; annuler ; retour base | Control engage une machine : conserver la garde humaine ; répétition et reprise sont propres à chaque action. |
| Hôte, réseau et service | host, asuswrt, huawei-lte, netgear, igd, smlight, wyoming | charge, trafic, durée, état, version | lecture ; WoL/arrêt sur hôte selon contrat | Diagnostic est un rôle, pas une unité : °C de puce ≠ température ambiante ; B/s ≠ énergie. |
| Présence, téléphone, messagerie | presence, phones, telegram | présence, batterie, connectivité, position, texte | notifier ; rapport entrant | Données personnelles hors dépôt ; réduire précision et rétention selon usage ; message sortant exige accord. |
| Aide et ressource virtuelle | helpers, reservations ; moteurs scènes/calculs/durées/plannings | bool, nombre, enum, date/heure, compteur, minuteur, occurrence | affecter ; incrémenter ; reset ; lancer/annuler ; activer scène | Propriétaire métier durable ; valeur calculée et restant minuteur sont des projections, pas des sources autonomes. |
| Démonstration | demo | points simulés issus du jeu de démonstration | simulation | Ne qualifie aucun protocole ni matériel réel. |

<a id="valeurs"></a>

Analyse / 04

## Vue par type de valeur

| Forme logique | Contrats actuels | Exemples | Stockage proposé | Précaution |
| --- | --- | --- | --- | --- |
| Bool | Binary, Schedule | marche, présence, contact, état de planning | transitions + durée vraie/fausse/inconnue | Garder la polarité déclarée ; pas de moyenne de booléens sans définition métier. |
| Int | Counter, Timer ; Value::Int | compteur métier, génération, échéance, secondes | entier signé exact ; compteur monotone ou avec resets explicités | L’historique SQLite courant utilise REAL pour num : une précision au-delà de 2^53 demande un contrat et une migration. |
| Float | Numeric, Computed | mesure, consigne, projection calculée | réel fini ; statistiques selon grandeur | validate(Numeric) transforme aussi Int en Float ; bornes de commande ≠ filtre des mesures. |
| Enum (Text) | Enum ; Timer::State | mode, état machine, source, tarif | codes stables versionnés ; transitions/durée | Ne pas stocker les libellés traduits comme identité ; unknown et nouvelle variante fournisseur restent explicites. |
| Text | Text | titre média, erreur, version, notification | rétention ciblée ; pas de résumé numérique | Les objets/tableaux JSON sont actuellement convertis en texte par Value::from_json ; éviter les documents opaques en série. |
| Temporel (Text) | Temporal | date, heure locale, datetime avec fuseau | format validé ; propriétaire métier | Ne pas remplacer une heure locale par UTC sans zone ; séparer date métier et horodatage de mesure. |
| Null | Value::Null ; commandes Button/CounterCommand/TimerCommand | mesure inconnue OU charge vide d’une opération | qualité explicite pour une mesure ; reçu pour une opération | Null ne doit jamais devenir 0, false, chaîne vide ou événement persistant. |
| Composite | couleurs xy/RGB, média, position | plusieurs composantes liées | schéma borné + mise à jour atomique si requise | Proposition : capacités composites, pas un Value JSON universel ; ne pas autoriser un membre non commandable seul. |
| Occurrence | Button, Timer::Expired ; Event::Occurrence | appui, expiration, événement métier | identité d’occurrence, source, temps, payload borné | Deux appuis identiques sont deux faits ; jamais dédupliqués sur la seule égalité de valeur. |

### Les variantes exactes du cœur

**Value :** `Null`, `Bool`, `Int`, `Float`, `Text`.

**Kind :** `Timer`, `TimerCommand`, `Temporal`, `Computed`, `Schedule`, `Counter`, `CounterCommand`, `Button`, `Binary`, `Numeric`, `Enum`, `Text`.

**Semantic :** `OnOff`, `Brightness`, `ColorTemp`, `Color`, `Power`, `ApparentPower`, `Energy`, `Voltage`, `Current`, `Temperature`, `Humidity`, `Pressure`, `Illuminance`, `Battery`, `BatteryLow`, `SignalStrength`, `Contact`, `Occupancy`, `WaterLeak`, `Smoke`, `Tamper`, `Config`, `Control`, `Lock`, `Diagnostic`, `Other`.

### Unités : normaliser sans effacer le sens

Le cœur définit 16 unités nommées et `Other`. Un symbole inconnu est conservé par `Unit::parse`, tandis que les profils utilisent une liste d’unités autorisées. Un catalogue commun doit porter dimension, symbole canonique, facteur, offset et domaine d’usage ; une unité seule ne détermine jamais le rôle métier.

| Conversion proposée | Règle | Interdit |
| --- | --- | --- |
| Wh ↔ kWh ; mV ↔ V ; s ↔ min ↔ h | Conversion explicite à l’ingestion, unité source conservée dans le descripteur | Mélanger des séries anciennes et nouvelles sans version de schéma |
| Luminosité native ↔ % ; mired ↔ kelvin | Échelle ou relation inverse propre au contrat ; température de couleur distincte de °C | Traiter une échelle 0–254 comme un pourcentage |
| W ; VA ; énergie cumulative ; débit B/s | Grandeurs différentes et agrégations propres | Sommer un index cumulatif ou convertir VA en W sans facteur |
| °C diagnostic ; °C ambiant ; °C consigne | Même dimension, rôles différents | Inférer toute la sémantique à partir de °C |

<a id="actions"></a>

Analyse / 05

## Vue par type d’action et de fonction

| Famille | Contrat existant | Argument | Admission / validation | Rejeu et persistance |
| --- | --- | --- | --- | --- |
| Affecter une valeur | Set ; hub.command | bool / nombre / enum / texte validé | point inscriptible, bornes, unité et garde | Une affectation absolue peut être idempotente seulement si le pilote le garantit. |
| Basculer | Toggle | état booléen observé | état connu ; garde conservatrice sur verrou | Non idempotent ; ne pas rejouer après délai ou reconnexion. |
| Impulsion | Button | null | identité de requête et reçu ; occurrence distincte | Un nouvel appui identique représente une nouvelle intention. |
| Compteur | CounterCommand : Increment, Reset | null | propriétaire durable, génération et reçus | Ne jamais convertir en simple écriture numérique ; préserver bornes et ordre. |
| Minuteur | TimerCommand : Start, Cancel | entier secondes / null | propriétaire durable ; génération ; expiration unique | Restant projeté ; ne pas écrire un échantillon à chaque seconde. |
| Machine | Semantic::Control | enum ou payload du pilote | validation et garde humaine existantes | Distinguer ordre admis, envoyé, observé et résultat inconnu ; aucune reprise aveugle. |
| Accès | Semantic::Lock | bool ou ouverture write-only | verrouiller ≠ ouvrir ; cible/membres protégés | Point lisible true = verrouillé ; autre écriture potentiellement ouvrante. |
| Composite et média | couleur, play_media, groupes | contrat structuré spécifique | validation atomique, capacités réelles, permis vivant | Ne pas déduire la capacité du nom ou du fabricant ; conserver corrélation et annulation. |
| Scène | Step::Scene ; modèle scène | identité de scène publiée | version, portée et confirmation bornée | Une scène n’est pas une transaction physique ; échecs partiels visibles. |
| Notifier | Step::Notify ; phones/telegram/sonos | texte borné et canaux | accord du propriétaire ; échappement ; garde applicable | Un retry peut doubler un message : décider explicitement de l’idempotence. |
| Orchestrer | Wait, WaitFor ; déclencheurs ; If | temps, règles et dépendances | exécution déterministe ; timeout ; version publiée | Ce sont des fonctions du moteur, pas des valeurs d’appareil. |
| Rédiger | Step::Write | prompt puis texte | LLM limité à la rédaction selon architecture | Ne décide jamais de la commande physique. |
| Administrer | Action du journal : labels, approbations, automatismes, dépendances… | définitions, décisions et métadonnées | journalisation et validations existantes | Le type Action du journal décrit l’audit ; ce n’est pas le catalogue des actions physiques. |

### Grammaire complète des automatismes dans le code

`WhenOccurrence`, `WhenState`, `WhenThreshold`, `AtTime`, `AtSun`, `Every`, `OnStart`, `Manual`, `If`, `Set`, `Toggle`, `Scene`, `Wait`, `WaitFor`, `Notify`, `Write`.

Source : [`modules/automation/moli-automation/src/model.rs`](../../../modules/automation/moli-automation/src/model.rs). Les déclencheurs, conditions, attentes, effets et rédaction restent des catégories séparées. L’audit du cœur possède encore son propre enum [`engine/moli-core/src/event.rs`](../../../engine/moli-core/src/event.rs).

<a id="integrations"></a>

Analyse / 06

## Toutes les intégrations présentes dans le catalogue

**44 paquets.** Les colonnes Rust sont des références lexicales `Kind::`, `Semantic::` et `Unit::` dans la crate déclarée, tests compris. « — » signifie aucune référence repérée, jamais absence de capacité. Une crate partagée apparaît sous plusieurs paquets ; les points dynamiques Zigbee/Tuya/ESPHome et les alias importés exigent une extraction à l’exécution.

Filtrer les intégrations 

<a id="integration-count"></a>

<a id="integration-table"></a>

| Paquet | Pilote / transport | Kind repérés | Semantic repérés | Unit repérées | Points profil | Manifeste |
| --- | --- | --- | --- | --- | --- | --- |
| alexa | alexa https | Binary, Numeric, Text | Config | Percent | 0 | plugins/alexa/integration.toml |
| androidtv | androidtv tcp | Binary, Enum, Numeric, Text | OnOff | Second | 0 | plugins/androidtv/integration.toml |
| ariston | ariston https | Binary, Enum, Numeric | — | Celsius, Minute | 0 | plugins/ariston/integration.toml |
| asuswrt | asuswrt http | Numeric, Text | Diagnostic, SignalStrength | Other, Percent | 0 | plugins/asuswrt/integration.toml |
| bambu | bambu mqtt | Binary, Enum, Numeric, Text | Control, Other | Celsius, Minute, Percent | 0 | plugins/bambu/integration.toml |
| cast | cast tcp | Binary, Enum, Numeric, Text | — | Percent, Second | 0 | plugins/cast/integration.toml |
| daikin-brp069 | profile http | — | — | — | 8 | plugins/daikin-brp069/integration.toml |
| demo | demo native | Binary, Numeric | ApparentPower, Current, Energy, Humidity, Illuminance, Occupancy, Power, SignalStrength, Temperature, Voltage | KiloWattHour, Volt | 0 | plugins/demo/integration.toml |
| esphome | esphome tcp | Binary, Enum, Numeric, Text | — | Percent | 0 | plugins/esphome/integration.toml |
| frigate | frigate mqtt | Binary, Numeric, Text | Other | Hour, Percent | 0 | plugins/frigate/integration.toml |
| helpers | helpers native | Binary, Button, Computed, Counter, CounterCommand, Enum, Numeric, Schedule, Temporal, Text, Timer, TimerCommand | OnOff, Other | Second | 0 | plugins/helpers/integration.toml |
| host | host native | Binary, Numeric | Control, Other | Celsius, Percent, Second | 0 | plugins/host/integration.toml |
| huawei-lte | huawei-lte http | Binary, Numeric | Diagnostic, SignalStrength | Decibel, Other, Second | 0 | plugins/huawei-lte/integration.toml |
| hue | hue https | Binary, Enum, Numeric, Text | Battery, Brightness, Color, ColorTemp, Contact, Illuminance, Occupancy, OnOff, Other, Temperature | Celsius, Lux, Other, Percent | 0 | plugins/hue/integration.toml |
| igd | igd upnp | Binary, Numeric, Text | — | Second | 0 | plugins/igd/integration.toml |
| iopool | profile https | — | — | — | 7 | plugins/iopool/integration.toml |
| ipp | ipp http | Binary, Enum, Numeric, Text | Control, Other | Percent | 0 | plugins/ipp/integration.toml |
| klipper | moonraker http | Binary, Enum, Numeric, Text | Config, Control, Other, Temperature | Celsius, Hour, Minute, Percent | 0 | plugins/klipper/integration.toml |
| landroid | landroid mqtt | Binary, Enum, Numeric, Text | Battery, Config, Control, Other, SignalStrength, Temperature | Celsius, Hour, Minute, Other, Percent | 0 | plugins/landroid/integration.toml |
| meross-em06 | profile http | — | — | — | 36 | plugins/meross-em06/integration.toml |
| moonraker | profile http | — | — | — | 8 | plugins/moonraker/integration.toml |
| netatmo | netatmo https | Exchange, Numeric, Refresh, Weather | Battery, Humidity, Other, Pressure, Temperature | — | 0 | plugins/netatmo/integration.toml |
| netgear | netgear https | Binary, Numeric, Text | Diagnostic, SignalStrength | Other, Percent, Second | 0 | plugins/netgear/integration.toml |
| nuki | nuki http | Binary, Enum, Numeric, Text | Battery, BatteryLow, Contact, Lock, Other | Percent | 0 | plugins/nuki/integration.toml |
| open-meteo | profile https | — | — | — | 15 | plugins/open-meteo/integration.toml |
| open-meteo-air | profile https | — | — | — | 6 | plugins/open-meteo-air/integration.toml |
| overkiz | overkiz https | Binary, Enum, Numeric | Brightness, OnOff, Other | Percent | 0 | plugins/overkiz/integration.toml |
| philips | philips https | Binary, Enum, Numeric, Text | OnOff, Other | Second | 0 | plugins/philips/integration.toml |
| phones | phones https | Binary, Numeric, Text | Occupancy, Other | Percent | 0 | plugins/phones/integration.toml |
| presence | presence native | Binary | Occupancy, Other | — | 0 | plugins/presence/integration.toml |
| reolink | reolink https | Binary, Text | Other | — | 0 | plugins/reolink/integration.toml |
| reservations | reservations https | Binary, Enum, Numeric, Text | Other | — | 0 | plugins/reservations/integration.toml |
| roborock | roborock udp | Binary, Enum, Numeric | Battery, Control, Other | Minute, Other, Percent | 0 | plugins/roborock/integration.toml |
| samsung | samsung https | Binary, Enum, Numeric, Text | OnOff, Other | Percent | 0 | plugins/samsung/integration.toml |
| smlight | profile http | — | — | — | 7 | plugins/smlight/integration.toml |
| sonos | sonos upnp | Binary, Enum, Numeric, Text | OnOff, Other | Percent | 0 | plugins/sonos/integration.toml |
| tapo | tapo http | Binary, Numeric | Brightness, OnOff | Percent | 0 | plugins/tapo/integration.toml |
| telegram | telegram https | Text | Other | — | 0 | plugins/telegram/integration.toml |
| tempo | profile https | — | — | — | 2 | plugins/tempo/integration.toml |
| tuya | tuya tcp | Binary, Enum, Numeric, Text | Battery, Humidity, OnOff, Other, Power, Temperature | Ampere, Celsius, KiloWattHour, Watt | 0 | plugins/tuya/integration.toml |
| twinkly | twinkly http | Binary, Numeric, Text | Brightness, Color, OnOff | Percent | 0 | plugins/twinkly/integration.toml |
| voltalis | voltalis https | Binary, Enum, Numeric, Text | Config, Control, Other | Celsius | 0 | plugins/voltalis/integration.toml |
| wyoming | wyoming tcp | Binary, Text | Diagnostic, OnOff | — | 0 | plugins/wyoming/integration.toml |
| z2m | z2m mqtt | Binary, Enum, Numeric, Text | Config, OnOff, Power, Temperature | Minute, Watt | 0 | plugins/z2m/integration.toml |

<a id="profils"></a>

Analyse / 07

## Déclarations exactes des profils TOML

89 déclarations de points dans les `profile.toml` du catalogue. Une sémantique absente est indiquée « inférée ». L’accès ci-dessous vient de la présence d’un `[[write]]` associé, sans prétendre remplacer la validation du moteur.

Filtrer les points 

<a id="point-count"></a>

<a id="point-table"></a>

| Intégration | Clé | Type | Unité | Sémantique | Accès déclaré | Extraction / source |
| --- | --- | --- | --- | --- | --- | --- |
| daikin-brp069 | on | binary | — | on_off | R/W | control.pow plugins/daikin-brp069/profile.toml |
| daikin-brp069 | mode | enum | — | inférée | R/W | control.mode plugins/daikin-brp069/profile.toml |
| daikin-brp069 | target_temperature | numeric | °C | config | R/W | control.stemp plugins/daikin-brp069/profile.toml |
| daikin-brp069 | temperature | numeric | °C | temperature | R | sensor.htemp plugins/daikin-brp069/profile.toml |
| daikin-brp069 | outdoor_temperature | numeric | °C | temperature | R | sensor.otemp plugins/daikin-brp069/profile.toml |
| daikin-brp069 | humidity | numeric | % | humidity | R | sensor.hhum plugins/daikin-brp069/profile.toml |
| daikin-brp069 | fan | enum | — | inférée | R/W | control.f_rate plugins/daikin-brp069/profile.toml |
| daikin-brp069 | error | numeric | — | other | R | control.err plugins/daikin-brp069/profile.toml |
| iopool | temperature | numeric | °C | inférée | R | pools.0.latestMeasure.temperature plugins/iopool/profile.toml |
| iopool | ph | numeric | — | inférée | R | pools.0.latestMeasure.ph plugins/iopool/profile.toml |
| iopool | orp | numeric | mV | inférée | R | pools.0.latestMeasure.orp plugins/iopool/profile.toml |
| iopool | measured_at | text | — | inférée | R | pools.0.latestMeasure.measuredAt plugins/iopool/profile.toml |
| iopool | action_required | binary | — | inférée | R | pools.0.hasAnActionRequired plugins/iopool/profile.toml |
| iopool | filtration | numeric | h | inférée | R | pools.0.advice.filtrationDuration plugins/iopool/profile.toml |
| iopool | mode | text | — | inférée | R | pools.0.mode plugins/iopool/profile.toml |
| meross-em06 | power_1 | numeric | W | inférée | R | e.payload.electricity.[channel=1].power plugins/meross-em06/profile.toml |
| meross-em06 | current_1 | numeric | A | inférée | R | e.payload.electricity.[channel=1].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_1 | numeric | V | inférée | R | e.payload.electricity.[channel=1].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_1 | numeric | — | other | R | e.payload.electricity.[channel=1].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_1 | numeric | Wh | inférée | R | e.payload.electricity.[channel=1].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_1 | numeric | Wh | inférée | R | e.payload.electricity.[channel=1].mConsume plugins/meross-em06/profile.toml |
| meross-em06 | power_2 | numeric | W | inférée | R | e.payload.electricity.[channel=2].power plugins/meross-em06/profile.toml |
| meross-em06 | current_2 | numeric | A | inférée | R | e.payload.electricity.[channel=2].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_2 | numeric | V | inférée | R | e.payload.electricity.[channel=2].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_2 | numeric | — | other | R | e.payload.electricity.[channel=2].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_2 | numeric | Wh | inférée | R | e.payload.electricity.[channel=2].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_2 | numeric | Wh | inférée | R | e.payload.electricity.[channel=2].mConsume plugins/meross-em06/profile.toml |
| meross-em06 | power_3 | numeric | W | inférée | R | e.payload.electricity.[channel=3].power plugins/meross-em06/profile.toml |
| meross-em06 | current_3 | numeric | A | inférée | R | e.payload.electricity.[channel=3].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_3 | numeric | V | inférée | R | e.payload.electricity.[channel=3].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_3 | numeric | — | other | R | e.payload.electricity.[channel=3].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_3 | numeric | Wh | inférée | R | e.payload.electricity.[channel=3].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_3 | numeric | Wh | inférée | R | e.payload.electricity.[channel=3].mConsume plugins/meross-em06/profile.toml |
| meross-em06 | power_4 | numeric | W | inférée | R | e.payload.electricity.[channel=4].power plugins/meross-em06/profile.toml |
| meross-em06 | current_4 | numeric | A | inférée | R | e.payload.electricity.[channel=4].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_4 | numeric | V | inférée | R | e.payload.electricity.[channel=4].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_4 | numeric | — | other | R | e.payload.electricity.[channel=4].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_4 | numeric | Wh | inférée | R | e.payload.electricity.[channel=4].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_4 | numeric | Wh | inférée | R | e.payload.electricity.[channel=4].mConsume plugins/meross-em06/profile.toml |
| meross-em06 | power_5 | numeric | W | inférée | R | e.payload.electricity.[channel=5].power plugins/meross-em06/profile.toml |
| meross-em06 | current_5 | numeric | A | inférée | R | e.payload.electricity.[channel=5].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_5 | numeric | V | inférée | R | e.payload.electricity.[channel=5].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_5 | numeric | — | other | R | e.payload.electricity.[channel=5].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_5 | numeric | Wh | inférée | R | e.payload.electricity.[channel=5].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_5 | numeric | Wh | inférée | R | e.payload.electricity.[channel=5].mConsume plugins/meross-em06/profile.toml |
| meross-em06 | power_6 | numeric | W | inférée | R | e.payload.electricity.[channel=6].power plugins/meross-em06/profile.toml |
| meross-em06 | current_6 | numeric | A | inférée | R | e.payload.electricity.[channel=6].current plugins/meross-em06/profile.toml |
| meross-em06 | voltage_6 | numeric | V | inférée | R | e.payload.electricity.[channel=6].voltage plugins/meross-em06/profile.toml |
| meross-em06 | power_factor_6 | numeric | — | other | R | e.payload.electricity.[channel=6].factor plugins/meross-em06/profile.toml |
| meross-em06 | energy_today_6 | numeric | Wh | inférée | R | e.payload.electricity.[channel=6].today plugins/meross-em06/profile.toml |
| meross-em06 | energy_month_6 | numeric | Wh | inférée | R | e.payload.electricity.[channel=6].mConsume plugins/meross-em06/profile.toml |
| moonraker | state | enum | — | inférée | R | q.result.status.print_stats.state plugins/moonraker/profile.toml |
| moonraker | progress | numeric | % | inférée | R | q.result.status.display_status.progress plugins/moonraker/profile.toml |
| moonraker | file | text | — | inférée | R | q.result.status.print_stats.filename plugins/moonraker/profile.toml |
| moonraker | print_duration | numeric | min | inférée | R | q.result.status.print_stats.print_duration plugins/moonraker/profile.toml |
| moonraker | nozzle_temperature | numeric | °C | temperature | R | q.result.status.extruder.temperature plugins/moonraker/profile.toml |
| moonraker | nozzle_target | numeric | °C | config | R | q.result.status.extruder.target plugins/moonraker/profile.toml |
| moonraker | bed_temperature | numeric | °C | temperature | R | q.result.status.heater_bed.temperature plugins/moonraker/profile.toml |
| moonraker | bed_target | numeric | °C | config | R | q.result.status.heater_bed.target plugins/moonraker/profile.toml |
| open-meteo | temperature | numeric | °C | inférée | R | w.current.temperature_2m plugins/open-meteo/profile.toml |
| open-meteo | feels_like | numeric | °C | inférée | R | w.current.apparent_temperature plugins/open-meteo/profile.toml |
| open-meteo | humidity | numeric | % | inférée | R | w.current.relative_humidity_2m plugins/open-meteo/profile.toml |
| open-meteo | precipitation | numeric | mm | inférée | R | w.current.precipitation plugins/open-meteo/profile.toml |
| open-meteo | cloud_cover | numeric | % | inférée | R | w.current.cloud_cover plugins/open-meteo/profile.toml |
| open-meteo | wind_speed | numeric | km/h | inférée | R | w.current.wind_speed_10m plugins/open-meteo/profile.toml |
| open-meteo | wind_gusts | numeric | km/h | inférée | R | w.current.wind_gusts_10m plugins/open-meteo/profile.toml |
| open-meteo | weather_code | numeric | — | inférée | R | w.current.weather_code plugins/open-meteo/profile.toml |
| open-meteo | daylight | binary | — | inférée | R | w.current.is_day plugins/open-meteo/profile.toml |
| open-meteo | today_max | numeric | °C | inférée | R | w.daily.temperature_2m_max.0 plugins/open-meteo/profile.toml |
| open-meteo | today_min | numeric | °C | inférée | R | w.daily.temperature_2m_min.0 plugins/open-meteo/profile.toml |
| open-meteo | today_rain | numeric | mm | inférée | R | w.daily.precipitation_sum.0 plugins/open-meteo/profile.toml |
| open-meteo | today_rain_chance | numeric | % | inférée | R | w.daily.precipitation_probability_max.0 plugins/open-meteo/profile.toml |
| open-meteo | sunrise | text | — | inférée | R | w.daily.sunrise.0 plugins/open-meteo/profile.toml |
| open-meteo | sunset | text | — | inférée | R | w.daily.sunset.0 plugins/open-meteo/profile.toml |
| open-meteo-air | aqi | numeric | — | inférée | R | a.current.european_aqi plugins/open-meteo-air/profile.toml |
| open-meteo-air | pm2_5 | numeric | µg/m³ | inférée | R | a.current.pm2_5 plugins/open-meteo-air/profile.toml |
| open-meteo-air | pm10 | numeric | µg/m³ | inférée | R | a.current.pm10 plugins/open-meteo-air/profile.toml |
| open-meteo-air | no2 | numeric | µg/m³ | inférée | R | a.current.nitrogen_dioxide plugins/open-meteo-air/profile.toml |
| open-meteo-air | ozone | numeric | µg/m³ | inférée | R | a.current.ozone plugins/open-meteo-air/profile.toml |
| open-meteo-air | uv_index | numeric | UV | inférée | R | a.current.uv_index plugins/open-meteo-air/profile.toml |
| smlight | firmware | text | — | diagnostic | R | info.Info.sw_version plugins/smlight/profile.toml |
| smlight | esp32_temp | numeric | °C | diagnostic | R | sensors.Sensors.esp32_temp plugins/smlight/profile.toml |
| smlight | zb_temp | numeric | °C | diagnostic | R | sensors.Sensors.zb_temp plugins/smlight/profile.toml |
| smlight | uptime | numeric | s | diagnostic | R | sensors.Sensors.uptime plugins/smlight/profile.toml |
| smlight | ram_usage | numeric | — | diagnostic | R | sensors.Sensors.ram_usage plugins/smlight/profile.toml |
| smlight | ethernet | binary | — | diagnostic | R | sensors.Sensors.ethernet plugins/smlight/profile.toml |
| smlight | wifi_connected | binary | — | diagnostic | R | sensors.Sensors.wifi_connected plugins/smlight/profile.toml |
| tempo | today | enum | — | inférée | R | today.codeJour plugins/tempo/profile.toml |
| tempo | tomorrow | enum | — | inférée | R | tomorrow.codeJour plugins/tempo/profile.toml |

<a id="choix"></a>

Analyse / 08

## Trois approches, puis un choix explicite

Méthode : regroupement par affinité, puis score de 1 à 5 sur couverture, facilité de migration et sobriété attendue. Poids égaux ; scores de jugement architectural, pas résultats de benchmark.

| Approche | Pourquoi elle pourrait marcher | Couverture | Migration | Sobriété | Total / 15 |
| --- | --- | --- | --- | --- | --- |
| A. Conserver les enums et harmoniser les noms | Faible coût initial ; corrige les doublons visibles mais laisse les dimensions entremêlées. | 3 | 5 | 4 | 12 |
| B. Catalogue commun + capacités composables | Enrichit les descripteurs existants ; rend unités, agrégations, rôles et actions explicites. | 5 | 4 | 4 | 13 |
| C. Une structure Rust par famille d’appareil | Validation très spécialisée ; multiplication des cas et difficultés pour appareils hybrides. | 4 | 2 | 2 | 8 |

**Proposition B : consolider les contrats, garder les identités.**

Le catalogue décrit ; le moteur déterministe valide ; le pilote adapte. Les contrats métier compteur/minuteur/temporel restent possédés par leur moteur. Le protocole fournisseur ne devient jamais le modèle de stockage.

### Descripteur cible proposé

```text
PointDescriptor (versionné)
  identity       : PointId stable, source native
  value_schema   : bool | i64 | f64 | enum | text | temporal
  quantity       : temperature | energy | power | duration | …
  role           : measured | setpoint | diagnostic | configuration | derived
  unit           : symbole + dimension + conversion explicite
  state_policy   : source durable | cache | projection | aucun état
  history_policy : famille, agrégation, fraîcheur, rétention
  capabilities   : read, assign, invoke, observe_occurrence
  safety         : protections existantes, jamais déduites du libellé

ActionDescriptor
  operation_id, schema_arguments, portée, confirmation,
  idempotence, délai, garde, version du contrat
```

Ce schéma est conceptuel. Il ne promet ni nouveau champ réseau ni migration automatique. La qualité proposée distingue connu, inconnu, périmé et hors ligne ; elle ne remplace pas la disponibilité de l’appareil. Conserver horodatage d’observation et, si utile, de réception.

<a id="stockage"></a>

Analyse / 09

## Stocker selon la nature de la donnée

La décision D13 est conservée : stockage chaud Turso, archive séparée et Parquet. Le code SQLite historique reste présent ; sa présence ne prouve pas le backend déployé. Cette proposition concerne la représentation des valeurs et ne rouvre pas le choix du moteur.

| Objet | Représentation / règle proposée | Agrégation et efficacité |
| --- | --- | --- |
| Identités et descripteurs | Dictionnaire de PointId vers identifiant interne ; métadonnées versionnées hors échantillons | Le dictionnaire points existe déjà en SQLite : le préserver, pas présenter sa création comme un gain nouveau. |
| État courant | Une valeur par point éligible au cache, plus horodatage et qualité | Pas de texte de libellé répété dans chaque échantillon ; projections reconstruites. |
| Mesures physiques | Colonnes scalaires typées ; validation des nombres finis | Moyenne pondérée par temps si retenue, min/max, couverture connue et inconnue ; aucune interpolation implicite. |
| Booléens et enums | Transitions avec ancre avant fenêtre et codes stables | Durées par état ; garder les coupures et les périodes inconnues. |
| Index énergie / compteurs | Entier exact si contrat entier ; sinon réel source ; resets explicites | Différences contrôlées ; ne jamais sum les index cumulés. Les heures énergie se remplacent par version. |
| Textes et métadonnées média | Borne métier ; cadence et rétention adaptées ; dictionnaire enum si bénéfice mesuré | Ne pas répéter titres, erreurs longues, JSON ou listes à haute fréquence. Ne pas tronquer silencieusement. |
| Actions et occurrences | Journal/reçus dédiés ; identité, corrélation, résultat et séquence | Pas de dernière valeur artificielle ; ne pas dédupliquer deux événements identiques distincts. |
| État métier | Compteur/minuteur/temporel : transaction du propriétaire avant confirmation | Ne pas réintroduire dans le cache périodique ; pas de persistance à chaque tick du restant. |
| Archive | Contrat D13, outbox et journal immuable ; accusés durable/published conservés | Pas de purge sur simple accusé durable ; versions de catalogue et résumés publiées ensemble. |

### Les écarts à mesurer avant migration

SQLite historique encode `b/i/f/t/z`, avec `num REAL` et `txt TEXT`. Ajouter un entier exact aurait un coût de migration, et le contrat archive actuel transporte aussi les entiers via un nombre réel : corriger un seul maillon ne suffit pas. Les collisions temporelles et l’identité des occurrences doivent rester traitées selon leur contrat, pas par écrasement sur timestamp.

Expérience proposée : même jeu synthétique, mêmes politiques de rétention et d’index, comparaison taille disque totale (WAL, outbox, journal et archive inclus), octets par changement, débit, p95 API, mémoire anonyme et reprise après interruption. Les économies restent **non mesurées**. Budgets actuels : 32 Mio anonymes, 0,5 % CPU au repos, image 40 Mo, p95 listes 25 ms et santé 5 ms, démarrage sain 2 s.

Sources : [`modules/history/moli-history/src/store.rs`](../../../modules/history/moli-history/src/store.rs), [`docs/ARCHITECTURE.md`](../decisions/historique-adr.md), [`docs/components/archive-protocol.md`](../reference/archive-protocol.md), [`docs/PERFORMANCE.md`](../tests/budget-performance.md).

<a id="migration"></a>

Analyse / 10

## Une consolidation progressive et vérifiable

- **Compléter l’observation.** Relever en lecture seule les catalogues Moli et HA ; garder le brut privé, ne publier que des agrégats anonymisés.

- **Valider le dictionnaire.** Attribuer grandeur, rôle, unité, forme, action et politique de stockage ; conserver les cas non résolus comme tels.

- **Ajouter sans casser.** Générer les nouveaux descripteurs à côté des PointSpec existants ; aucune nouvelle permission, aucun changement de PointId.

- **Comparer en lecture.** Vérifier parité des valeurs, conversions, nulls, protections, groupes, événements et projections sur données synthétiques.

- **Migrer la chaîne complète.** Si nécessaire : schéma chaud, export, archive et lecteurs ; versionner avant toute écriture nouvelle ; reprise et retour arrière testés.

- **Qualifier une famille à la fois.** D’abord capteurs en lecture, puis prises/lumières sur cible neutre ; commandes sensibles seulement selon validation humaine existante.

### Trois premières expériences

| Priorité | Essai | Critère de réussite |
| --- | --- | --- |
| 1 — Noms et dimensions | Température ambiante, de puce et consigne ; Wh/kWh ; W/VA | Une même grandeur reste comparable ; rôles et protections distincts ; conversion réversible à la précision déclarée. |
| 2 — État contre opération | Deux appuis identiques, reset compteur, expiration minuteur, redémarrage | Aucun événement perdu ou rejoué ; pas de cache des opérations ; état métier restauré par son propriétaire. |
| 3 — Stockage | Rejouer un flux représentatif sans matériel ; mesurer avant/après | Aucune perte de sens, aucune purge non autorisée ; budgets et reprise respectés ; gain réellement chiffré. |

<a id="manques"></a>

Analyse / 11

## Ce qu’il reste à relever sur Home Assistant et Moli

Pour couvrir l’intégralité demandée, l’analyse doit être complétée avec un accès identifié aux instances. Le dépôt seul ne donne pas les valeurs courantes, les points dynamiques ni les services réellement enregistrés. Les exports privés retrouvés depuis cette première analyse sont étudiés dans le complément final ; les manques ci-dessous concernent désormais la qualification complète et la mise à jour en direct. Aucune connexion distante non identifiée n’a été utilisée.

| Source en lecture seule | Champs nécessaires | Sortie publique autorisée |
| --- | --- | --- |
| HA : états, registres entités/appareils, entrées de configuration, services | Domaine, platform, device_class, state_class, unités, types/attributs, disabled/hidden, fonctions/services et schémas | Comptages par type et exceptions anonymisées ; jamais noms, IDs, coordonnées, URL ou attributs bruts. |
| Moli : catalogue d’appareils/points, états et catalogue d’intégrations | Kind complet, accès, Semantic, unité, bornes, membres, disponibilité, fraîcheur | Couverture et matrice type ↔ valeur ↔ action ; aucun identifiant réel. |
| Historique et profils de charge | Taux de changement, longueurs de texte, cardinalité enum, nulls, volumes par famille et rétention | Distribution agrégée ; pas de séries révélant la vie du foyer. |
| Actions | Opérations effectivement admises, arguments, confirmation, garde, portée | Schémas anonymisés ; aucune commande exécutée pour découvrir une capacité. |

Critère d’exhaustivité futur : chaque entité et service de l’instantané privé doit être rattaché à une ligne de correspondance ou à une exception explicite ; total source = total classé + total non résolu. Une valeur observée ne suffit pas à inférer son domaine de validité.

<a id="sources"></a>

Analyse / 12

## Sources et reproduction

Le générateur ne lit que le code et les manifestes publics ; il n’exécute aucun pilote. Les références lexicales détaillées (fichier et ligne) sont dans le JSON. Les liens de code utilisent un fragment de ligne compatible avec les lecteurs Git ; un navigateur de fichiers peut ignorer ce fragment.

- [Inventaire JSON complet](../preuves/documents/proposition/analyse/inventaire-types-v1.json) : variantes, paquets, points de profils et références lexicales.

- [Générateur autonome Python 3.11+](../preuves/documents/proposition/analyse/generer-consolidation-v1.py) : `python3 docs/proposition/analyse/generer-consolidation-v1.py`.

- [`docs/components/coeur.md`](../reference/coeur.md) · [`docs/components/pilotes.md`](../reference/pilotes.md) · [`docs/components/profils.md`](../reference/profils.md).

- [`docs/components/historique-energie.md`](../reference/historique-energie.md) · [`docs/components/archive-protocol.md`](../reference/archive-protocol.md).

Version de proposition V1 · 25 octobre 2026 · Aucun contrat logiciel modifié, aucun équipement commandé.

<a id="binary"></a>

Analyse / 13

## Approfondissement : les types Binary

Un booléen dit quelle proposition est vraie. Il ne dit, à lui seul, ni ce que cette proposition signifie, ni si elle est fraîche, ni si on peut la commander.

Complément fondé sur le code du dépôt. Les exemples sont des contrats de pilotes, sans observation d’une maison réelle. Les propositions ci-dessous ne modifient aucune polarité existante.

### 1. Le contrat actuel, précisément

`Kind::Binary` accepte uniquement `Value::Bool(true/false)` dans `validate`. Les nombres 0/1, les chaînes ON/OFF et `Null` ne sont pas des commandes binaires valides. La conversion du protocole appartient au pilote. Les états observés peuvent toutefois porter `Null` : domaine des commandes et qualité des observations sont deux sujets distincts.

`PointSpec` ajoute accès et sémantique, mais ne décrit pas explicitement le sens de true/false, la fraîcheur ni les opérations autorisées au-delà de read/write. `Binary` utilise normalement le cache d’état ; il n’est classé ni comme opération ni comme occurrence par les méthodes de `Kind`. À l’inverse, `Schedule` est aussi projeté en booléen, mais reste possédé par son moteur et exclu du cache périodique.

Sources : [`spec.rs`](../../../engine/moli-core/src/spec.rs) et [`value.rs`](../../../engine/moli-core/src/value.rs).

### 2. Les familles binaires à distinguer

| Famille | Proposition portée par true | False signifie | Commande et stockage |
| --- | --- | --- | --- |
| Alimentation / marche | La fonction est déclarée en marche | Elle est déclarée arrêtée | Souvent R/W ; transitions. Ne prouve pas une consommation électrique ni un fonctionnement physique. |
| Contact | Le contact est fermé, dans les contrats Hue et Nuki examinés | Le contact est ouvert | Lecture ; durée fermé/ouvert. Fermé ne prouve pas verrouillé. |
| Occupation / présence | La source signale une présence ou un mouvement selon son contrat | La source n’en signale pas | Lecture ; expiration propre à la source. Absence de mouvement ne prouve pas absence humaine. |
| Fuite / fumée / sabotage | Le signal d’alerte est actif | Le signal est inactif | Lecture ; transitions et durée d’alerte. Ne pas assimiler un capteur muet à une alerte inactive. |
| Batterie faible | Le seuil fournisseur est signalé | Le seuil fournisseur n’est pas signalé | Lecture ; conserver séparément le pourcentage. Aucun seuil universel à inventer. |
| Verrouillage | Le verrou est déclaré verrouillé | Il n’est pas déclaré verrouillé dans les états couverts | R/W ; garder l’état métier détaillé. Chez Nuki, mouvement ou blocage peuvent projeter false : ce n’est pas une preuve de porte ouverte. |
| Configuration | Une fonction est activée : détection, sourdine, option… | La fonction est désactivée | Accès selon pilote ; ne pas confondre activation de détection et détection actuelle. |
| Diagnostic | Un prédicat technique nommé est vrai : en charge, connecté… | Le prédicat est faux | Lecture ou réglage explicitement décrit. La disponibilité reste un signal indépendant. |
| Aide virtuelle | La valeur humaine ou calculée est vraie | Elle est fausse | Propriétaire déclaré : aide, planning, calcul. Ne pas inventer un appareil physique derrière cette valeur. |
| Action déguisée en booléen | Une intention déclenche l’action | Peut être refusé, et non une action inverse | Exemple Nuki unlatch : write-only, true seulement. À décrire comme invocation explicite dans le modèle cible. |

### 3. Ce que font réellement les adaptateurs examinés

| Source | Comportement constaté | Conséquence pour la consolidation |
| --- | --- | --- |
| Zigbee2MQTT | Le catalogue conserve value_on/value_off ; ces deux valeurs deviennent true/false au décodage et sont réémises à l’encodage. Une autre valeur passe par Value::from_json. | Le booléen reflète la polarité de l’exposition fournisseur. Une valeur inattendue peut donc rester texte/nombre : vérifier le chemin de publication avant de conclure qu’elle est rejetée. Prévoir une politique explicite d’invalidité. |
| Profils HTTP | Map explicite puis conversion binaire ; bool JSON et chaînes 1/true/on/ON ou 0/false/off/OFF reconnues. Les autres cas suivent le traitement de valeur invalide du profil. | Centraliser la description du codec, sans étendre implicitement les valeurs admises. L’absence de champ et missing=keep/null sont distinctes de false. |
| Hue contact | Lorsqu’un état texte contact_report.state est reçu, le code produit state == "contact". | Tout autre texte produit false dans ce chemin. Une extension fournisseur inconnue risquerait donc d’être interprétée comme ouvert : point de revue à vérifier sur fixtures, sans affirmer un incident réel. |
| Nuki door | État 2 → true (fermé), 3 → false (ouvert), autre → Null ; capteur désactivé non publié comme contact actif. | Exemple de table de vérité explicite qui préserve l’inconnu. Une absence de capacité ne vaut pas une mesure false. |
| Nuki locked | État 1 → true ; états 2 à 7 → false ; autre → Null. Un point enum state conserve les détails. | Le booléen est une projection d’un état plus riche. Garder cet enum pour expliquer mouvement et blocage. |
| Nuki unlatch | Binary write-only, sémantique Lock ; true accepté, false refusé par le pilote. | Le validateur générique Binary accepte pourtant les deux booléens : l’admission générique ne décrit pas tout le domaine d’action du pilote. Ajouter un contrat d’opération restreint, sans relâcher la garde. |
| Frigate | Le constructeur utilise Semantic::infer(key, None) ; motion est un Binary en lecture. | Une forme binaire ne suffit pas à classer les autres clés du pilote : inventorier les inférences et leurs exceptions plutôt que supposer une sémantique commune. |

Sources : [codec Z2M](../../../plugins/z2m/src/catalog.rs), [profils et conversion](../../../modules/profiles/moli-profile/src/profile.rs), [modèle Hue](../../../plugins/hue/src/model.rs), [modèle Nuki](../../../plugins/nuki/src/model.rs), [Frigate](../../../plugins/frigate/src/lib.rs).

### 4. Le catalogue binaire proposé

Méthode : séparer les dimensions, puis choisir le descripteur minimal qui couvre les cas observés. Conserver un seul scalaire booléen, enrichi par des métadonnées ; éviter un nouveau type Rust pour chaque capteur.

```text
BinaryDescriptor — proposition, non livré
  predicate       : contact_closed | motion_detected | locked | enabled | …
  true_label_key  : clé de traduction du sens vrai
  false_label_key : clé de traduction du sens faux
  role            : observation | configuration | projection
  source_mapping  : valeurs natives exactes ↔ booléen
  invalid_policy  : observation inconnue + diagnostic borné
  freshness       : observation datée + politique propre à la source
  operations      : aucune | assign_bool | invoke_action
  history         : transitions + couverture + ancre
  safety          : contrat existant conservé séparément
```

Les noms de prédicats sont proposés ; ils ne constituent pas un enum existant. `Contact` peut rester une famille d’affichage, mais le prédicat explicite doit dire « fermé » ou « ouvert ». Les libellés traduits ne déterminent jamais la polarité. La transformation d’une polarité existante exige une nouvelle version, avec adaptation des automatismes et interprétation de l’historique ; aucun retournement en place.

Pour `unlatch`, la cible proposée est une opération nommée, sans état retenu. L’ancienne écriture true reste un adaptateur de compatibilité jusqu’à migration des clients. Un faux état « porte ouverte » ne doit jamais être publié en réponse à cette intention.

### 5. Inconnu, périmé et hors ligne ne sont pas des états faux

Le domaine logique reste {true, false}. La connaissance de la valeur est une dimension séparée : inconnu (pas de mesure valide), périmé (dernière observation trop ancienne), hors ligne (disponibilité de l’appareil). Une ancienne valeur true peut rester consultable comme dernière observation datée sans être considérée vraie maintenant. Une remise en ligne seule ne renouvelle pas une observation.

À l’écriture, null doit rester refusé pour une affectation binaire ; à la lecture, une donnée invalide ne doit devenir ni false ni un maintien frais silencieux. Les sources événementielles, les capteurs endormis et les sources interrogées périodiquement nécessitent des politiques de fraîcheur différentes, déclarées et bornées.

Le moteur de durées possède déjà ces distinctions : fermeture de couverture sur invalidité/hors ligne, péremption, reprise sans temps inventé, nouvelle observation requise. Une observation égale renouvelle la fraîcheur sans créer une nouvelle transition. La consolidation doit réutiliser ce contrat plutôt qu’en créer un concurrent. Source : [durées et couverture](../reference/durees.md).

### 6. Commandes : affecter, basculer, invoquer

- **Affecter true/false :** seulement si les deux intentions sont admises ; attendre le retour observé pour confirmer l’état physique. Un acquittement de transport n’est pas une observation.

- **Basculer :** exige un état valide et un contrat explicite ; non idempotent. Ne pas rejouer après timeout ou reconnexion. Un verrou doit garder son traitement de sûreté conservateur.

- **Invoquer :** ouvrir une gâche, appuyer, déclencher. Deux intentions identiques sont distinctes ; reçu et corrélation remplacent une valeur retenue artificielle.

- **Groupes :** true/false ne décrit pas un ensemble dont les membres sont mixtes ou inconnus. Conserver une projection explicite (tous, au moins un…) et les protections de chaque membre.

Ne jamais déduire une permission de `Binary`, du nom « on » ou d’un libellé. Conserver accès, origine, garde, portée des membres et permis vivant. Pour `Lock`, le contrat existant considère true sur un point lisible comme verrouillage ; une ouverture write-only reste sensible. Source : [PointSpec::opens](../../../engine/moli-core/src/spec.rs) et [garde](../reference/coeur.md).

### 7. Stockage efficace : conserver le temps connu, pas seulement les bits

La priorité est d’éviter les écritures répétitives sans perdre la fraîcheur. Stocker les transitions logiques et les changements de qualité, avec l’ancre précédente nécessaire à une fenêtre. Les renouvellements d’observation identique doivent nourrir la couverture selon le contrat du moteur ; les éliminer partout rendrait une durée fausse. Ne pas inventer de heartbeat disque à chaque seconde.

```text
Exemple synthétique sur une fenêtre de 10 minutes
00:00  true, observation valide
00:02  false, observation valide
00:05  hors ligne → couverture inconnue
00:08  true, nouvelle observation valide
00:10  fin de fenêtre

Temps vrai    = 4 min ; temps faux = 3 min ; inconnu = 3 min
Couverture    = 7 / 10 = 70 %
Part du vrai parmi le connu = 4 / 7 ≈ 57,1 %
Part du vrai sur la fenêtre = 4 / 10 = 40 %
```

Hypothèse de cet exemple : fraîcheur suffisante jusqu’à chaque transition ou invalidation. Afficher le dénominateur ; 40 % et 57,1 % répondent à deux questions différentes. Un résumé conserve au minimum durées vraie/fausse/inconnue et bornes de fenêtre ; le comptage des fronts n’est pas le comptage d’occurrences d’un bouton.

Dans le schéma SQLite historique, bool est déjà codé par kind=b et num=0/1. Un bitset n’est donc pas une économie démontrée : identités, index, horodatages et journal peuvent dominer. Garder la chaîne D13, tester les types booléens et encodages du stockage retenu avec leurs coûts réels. La compaction doit préserver les trous, l’ancre, la version de polarité et les données nécessaires aux résumés.

### 8. Choix et expériences proposés

| Option | Couverture des cas / 5 | Migration / 5 | Sobriété / 5 | Choix |
| --- | --- | --- | --- | --- |
| Bool nu + conventions de noms | 2 | 5 | 5 | 12/15 ; laisse polarité et actions implicites. |
| Bool + prédicat, qualité et capacités | 5 | 4 | 4 | 13/15 ; recommandé, déploiement additif possible. |
| Type et table spécialisés pour chaque usage | 4 | 2 | 2 | 8/15 ; multiplication des contrats et migrations. |

Scores architecturaux indicatifs, poids égaux ; aucun gain de stockage mesuré. La proposition retenue pour discussion est le booléen accompagné d’un prédicat explicite, d’une qualité indépendante et d’un contrat d’action.

- **Table de vérité par adaptateur :** valeurs natives vraies/fausses, champ absent, null, texte inconnu, nombre inattendu ; résultat attendu explicite, aucun false par défaut non justifié.

- **Polarité et compatibilité :** contact fermé, verrou, batterie faible et activation ; mêmes règles et historiques avant/après ajout des métadonnées.

- **Sûreté des actions :** unlatch true/false, verrouillage/déverrouillage, groupe mixte, valeur périmée ; aucune permission élargie.

- **Durées :** répétition d’observation identique, expiration sans événement, coupure, retour en ligne, redémarrage et ancre purgée ; vraie + fausse + inconnue = durée de fenêtre couverte par le contrat.

- **Mesure :** comparer volume écrit, disque total et latence sur le même flux synthétique ; dédupliquer les transitions sans perdre la fraîcheur ni les occurrences.

**Conclusion proposée :** consolider les `Binary` par leur proposition logique et leur contrat d’usage. Le stockage reste commun ; les sens, les protections, les projections et les actions restent explicites.

<a id="numeriques-composites-actions"></a>

Analyse / 14

## Types de base, échelles, composites et actions

Une valeur possède une forme de base, un sens, une échelle et des règles. Ses capacités de lecture et d’écriture s’y rattachent ; les actions sans état associé existent à côté.

Question de conception : comment couvrir les mesures, réglages, composites et gestes existants avec un vocabulaire commun, sans faire passer un argument de commande pour un état observé ? Ce complément affine la proposition précédente. Tout champ présenté comme cible est proposé, non implémenté.

### 1. Partir des types de base et séparer les autres dimensions

| Dimension | Contenu proposé | Exemple | Règle |
| --- | --- | --- | --- |
| Représentation scalaire | Bool, entier signé i64, réel fini f64, texte borné | Compteur entier ; température flottante | Enum et temporel ajoutent des contraintes à une forme de base. Null exprime ici l’absence de valeur connue, pas un zéro. |
| Représentation décimale exacte, optionnelle | Entier + échelle décimale fixe | 215 × 10⁻¹ °C = 21,5 °C | À introduire seulement pour les contrats qui exigent l’exactitude ; pas de conversion automatique de tout Float. |
| Grandeur et rôle | Température, puissance, énergie… ; mesure, consigne, diagnostic, projection | 21,5 °C ambiant ; 21,5 °C consigne | Une même forme et une même unité ne rendent pas les usages interchangeables. |
| Unité et préfixe | Identifiant d’unité, dimension, facteur et éventuel offset | W / kW / MW ; Wh / kWh | Le préfixe n’est pas un type de valeur. Une unité source et une unité d’affichage peuvent différer. |
| Domaine et résolution | Bornes distinctes pour observation et commande ; grille quantifiée | Consigne 16–30 °C, pas 0,5 °C | Le minimum accepté en écriture n’est pas forcément l’origine d’une échelle. |
| Présentation | Décimales, suffixe, unité affichée, format local | 21,50 °C ou 1,25 kW | La présentation ne doit ni modifier le brut ni promettre une précision de capteur. |
| Capacités | Lire l’état connu, demander un rafraîchissement, affecter, invoquer | get température ; set consigne ; lancer impression | Chaque action décrit ses effets, arguments, droits et confirmation. |

Dans le code actuel, `Value` a cinq variantes : Null, Bool, Int, Float, Text. `Kind::Numeric` ne distingue pas un contrat entier d’un contrat réel et `validate` normalise ses nombres en Float ; les compteurs métier conservent un contrat Int spécifique. Un éventuel `NumericSpec` enrichi doit donc ajouter explicitement la représentation souhaitée, sans effacer les contrats compteur/minuteur.

### 2. Pourcentages : trois cas et une conversion réversible

**Cas A — pourcentage natif.** Humidité, batterie, luminosité Hue déjà publiée en % : conserver la valeur. Une luminosité Hue dont le minimum réglable est 5 % reste à 5 %, pas à 0 %. Le minimum réglable et le zéro de l’échelle sont différents.

**Cas B — ratio.** Un ratio de 0 à 1 peut s’afficher en % par multiplication par 100 si ce sens est déclaré. Ne pas traiter tout nombre compris entre 0 et 1 comme un ratio.

**Cas C — position dans une plage linéaire.** Une commande native 0–254 peut exposer une projection en pourcentage. Il faut connaître les deux extrémités de référence et leur sens, pas seulement deux bornes de validation :

```text
lo et hi : bornes numériques de référence, finies ; hi > lo
sens croissant : p = 100 × (x − lo) / (hi − lo)
inverse        : x = lo + (p / 100) × (hi − lo)
sens décroissant : p_inverse = 100 − p

Exemple synthétique : échelle native 0–254
x = 127 → 50 %
p = 25 % → x idéal = 63,5 → x accepté = 64 si pas entier, arrondi choisi
projection réelle de 64 → environ 25,20 %
```

La quantification se fait sur une grille déclarée `anchor + n × step`, avec règle d’arrondi, traitement des égalités et bornes. Le pas peut dépendre de la plage ou du mode ; il ne suffit pas toujours d’un scalaire constant. Contrôler la valeur quantifiée et renvoyer sa valeur effective. Un retour observé reste nécessaire pour confirmer le résultat physique.

- **Bornes absentes ou égales :** pas de projection calculable. Ne pas inventer le maximum à partir de la plus grande valeur observée. Android TV peut publier un volume dont le maximum n’est pas encore connu.

- **Observation hors plage :** conserver le fait ou le marquer invalide selon contrat, avec diagnostic ; ne pas le cacher par un clamp systématique. Une commande hors plage est refusée ou ajustée seulement par une règle explicite.

- **Non-linéarité :** luminosité perçue, décibels et courbes de moteur peuvent demander une courbe ou une table. Min/max seuls ne décrivent pas la perception ni la physique.

- **Arrêt et niveau :** 0 % ne doit pas remplacer automatiquement une commande off. Certains pilotes séparent marche et niveau ; certains appareils n’acceptent pas de consigne lumineuse à zéro.

- **Référence et mode :** versionner une plage dynamique. Une commande calculée avec un ancien maximum doit être revalidée avant envoi ; pas d’inversion silencieuse d’un volet.

Une consigne de 16–30 °C peut mathématiquement être normalisée à 50 %, mais cela signifie « milieu de la plage », jamais humidité ou rendement. Conserver la grandeur température et désigner cette vue comme position normalisée, distincte d’un pourcentage physique natif.

Sources : [Hue : brightness en %, minimum réglable et maximum 100](../../../plugins/hue/src/model.rs) ; [Android TV : volume natif et maximum facultatif](../../../plugins/androidtv/src/model.rs).

### 3. Unités et kilo/méga : un catalogue, pas une devinette sur les lettres

| Notion | Exemple | Décision proposée |
| --- | --- | --- |
| Préfixe décimal | milli 10⁻³ ; kilo 10³ ; méga 10⁶ | Conversion déclarée pour chaque unité autorisée. Les symboles sont sensibles à la casse : m et M diffèrent. |
| Préfixe binaire | KiB = 1024 B ; MiB = 1024² B | Ne pas confondre MB et MiB. Distinguer bit et octet, débit et quantité. |
| Unité composée | kWh, m³, km/h, µg/m³ | Utiliser un identifiant d’unité connu ; ne pas découper aveuglément le symbole. kWh = 1000 Wh ; km/h a son propre facteur vers m/s. |
| Masse | kg, g, mg | kg est l’unité de base SI de masse malgré son préfixe apparent. Le registre gère les facteurs, pas un parseur naïf des premières lettres. |
| Conversion affine | Température absolue avec changement d’origine | Forme générale y = a × x + b ; distinguer température absolue et écart de température. Ne pas appliquer deux fois le facteur source. |
| Conversion non linéaire | mired ↔ kelvin : K = 10⁶ / mired | Fonction de conversion dédiée, domaine positif et validation. Ce n’est ni un préfixe ni une simple multiplication. |
| Unité non reconnue | Symbole conservé via Unit::Other | Conserver sans convertir ; égalité de symbole ne suffit pas toujours à prouver une grandeur commune. |

**Actuel :** le cœur a 16 unités nommées plus Other. Les agrégats autorisent explicitement Wh/kWh, mV/V et s/min/h ; ils n’offrent pas un moteur universel kilo/méga. Les profils ont une liste de symboles autorisés, un `scale` de lecture et un `round`. Les unités et conversions supplémentaires de cette section sont une proposition, pas des capacités déjà livrées.

```text
UnitDescriptor — proposition
  unit_id, quantity_dimension, symbol
  conversion_to_reference : identité | affine(a,b) | fonction autorisée
  allowed_display_units   : liste bornée

NumericDescriptor — proposition
  storage : i64 | f64 | decimal_scaled(i64, échelle fixe)
  unit_id ; role
  source_codec : décodage natif → valeur de référence
  command_codec : valeur de référence → commande native
  command_domain ; observation_domain facultatif
  normalization : aucune | ratio | plage linéaire | courbe autorisée
  quantization : anchor, step, règle d’arrondi
  presentation : unité affichée, décimales
```

Le stockage choisit une représentation et une unité de référence stables par série versionnée ; pas une conversion générale forcée vers toutes les unités SI. Un compteur fournisseur entier en Wh peut rester en Wh et s’afficher en kWh. Cela conserve son exactitude et évite les doublons de séries pour chaque présentation.

Sources : [unités](../../../engine/moli-core/src/spec.rs), [unit_ratio et agrégats](../../../engine/moli-core/src/aggregate.rs), [profils numériques](../../../modules/profiles/moli-profile/src/profile.rs).

### 4. Les décimales : quatre contrats différents

| Contrat | Effet | Exemple / piège |
| --- | --- | --- |
| Précision de mesure | Incertitude ou résolution garantie par la source | Afficher 21,500 ne rend pas plus précis un capteur à ±0,5 °C. Une résolution de sortie n’est pas une incertitude. |
| Grille de commande | Valeurs effectivement admises | Pas de 0,5 ou de 0,25 ; décimales=1 ne suffit pas à décrire ces deux grilles. Le step actuel sert notamment à proposer un pas UI ; validate(Numeric) ne vérifie pas une grille. |
| Arrondi de stockage | Transformation avec perte éventuelle | round du profil arrondit déjà la lecture. Ce n’est pas un simple format d’affichage ; ne pas l’introduire globalement sans mesurer l’impact sur seuils et agrégats. |
| Présentation / encodage | Nombre de chiffres visibles ou attendus par le protocole | display_decimals=2 n’altère pas la donnée ; decimals de CompiledWrite formate le nombre envoyé au fournisseur. |

`f64` ne représente pas exactement tous les décimaux et sa précision ne se résume pas à « N décimales ». Garder i64 pour les compteurs exacts ; un décimal fixe peut servir aux montants si son échelle, ses bornes et ses débordements sont définis de bout en bout. Ne pas convertir un grand i64 en f64 pour l’affichage ou le transport si l’exactitude est requise. Le passage actuel par REAL dans l’historique et le contrat d’archive reste à traiter avant de promettre cette exactitude.

Les conversions d’unité et les normalisations calculent avant l’arrondi final de commande. L’inverse de scale en lecture ne doit pas être supposé automatiquement en écriture : le profil actuel décrit ses writes séparément. Les textes formatés « 1,25 kW » restent une présentation, pas une nouvelle valeur numérique.

### 5. Composites : identifier ce qui doit rester ensemble

Une collection d’états sur un appareil n’est pas forcément une valeur composite. Température et batterie ont des cycles indépendants. En revanche, une coordonnée xy, un RGB ou une position géographique peuvent avoir un schéma commun, des contraintes croisées et une cohérence d’observation à préserver. Un paquet média à lancer est d’abord un argument structuré d’action, même s’il a aussi un schéma composite.

| Cas | Autorité / structure | Projection et écriture |
| --- | --- | --- |
| Couleur xy | Record borné {x, y}, espace colorimétrique et contraintes de domaine | x/y lisibles ; affectation du couple si le pilote la permet. Ne pas donner automatiquement un set à chaque axe. |
| Couleur RGB/hex | RGB 3 composantes ou hex validé ; représentation choisie selon source | Si xy est la source, RGB est une projection susceptible de perdre de l’information ; ne pas faire autorité avec les deux. |
| Position | Latitude/longitude, précision et date si réellement fournies ; champs facultatifs explicites | Instantané cohérent ; données personnelles tenues hors dépôt. Une composante inconnue ne devient pas zéro. |
| Paramètres climatiques | Plusieurs valeurs indépendantes ou un record selon le protocole | Daikin réémet plusieurs paramètres à l’écriture ; cela impose une coordination pilote, pas forcément un unique composite public pour toute la climatisation. |
| Minuteur | État, génération et échéance possédés ensemble par le moteur | Restant calculé ; start/cancel autonomes. Ne pas transformer ce propriétaire durable en simple record affectable. |
| Média / notification | Arguments bornés : cible exacte, titre, message… | Stocker le schéma commun ; invocation et reçu dans le journal, pas une dernière valeur artificielle. |
| Liste / document | Collection bornée, pagination ou ressource externe selon usage | Ne pas ouvrir des tableaux arbitraires, récursion ou blobs dans chaque Sample sous prétexte de composite. |

Le code Hue illustre déjà une séparation utile : `color` est un texte hex commandable, `color.x` et `color.y` sont numériques en lecture seule pour l’historique ; l’envoi produit un couple xy. Le modèle Z2M aplatit les composites et ne rend pas leurs membres commandables seuls. La cible doit conserver ces limites tout en rendant le regroupement explicite.

### 6. Comment stocker les composites sans tout dupliquer

Trois approches : texte JSON opaque (simple mais difficile à valider et interroger), composants indépendants (économiques mais risque d’assemblage de dates différentes), ou record typé avec regroupement d’observation (cohérent, mais migration plus exigeante). Je recommande la troisième au niveau logique, avec réutilisation des scalaires au niveau physique.

```text
CompositeSchema — définition enregistrée une fois, versionnée
  schema_id, version, champs bornés et typés
  champs requis / facultatifs, contraintes croisées
  projections, politique d’absence, écriture complète ou patch autorisé

CompositeObservation — une observation cohérente
  composite_id, schema_version, observation_id, observed_at, qualité
  composants typés + présence de chaque composant

Action(arguments : CompositeSchema)
  même vocabulaire de schéma ; instance d’argument distincte d’un état
```

**Rangement physique proposé :** dictionnaire de schémas et de chemins de composants ; en-tête d’observation commun ; scalaires associés à cet en-tête, publiés dans la même transaction. Pour un record fixe très fréquent, des colonnes dédiées peuvent être plus efficaces ; le choix entre lignes de composants et colonnes se mesure sur le banc. L’archive peut utiliser un struct typé ou des colonnes cohérentes après évolution de son contrat : D13 n’accepte pas aujourd’hui un nouveau payload composite par simple ajout libre de champs.

- **Autorité unique :** conserver une seule observation de référence. Les chemins scalaires publics sont des vues/projections ; ne pas conserver en plus un JSON complet et chaque vue historique sans besoin démontré.

- **Atomicité :** même en-tête, transaction et publication pour les composantes liées. Un delta fournisseur se fusionne uniquement si sa base est connue et compatible ; sinon composite incomplet ou attente d’un instantané.

- **Absence :** distinguer champ absent d’un patch, champ explicitement inconnu et champ non supporté. Aucun assemblage silencieux d’un nouveau x avec un ancien y périmé.

- **Évolution :** une version de schéma détermine l’unité et le sens de chaque champ. Les lecteurs anciens refusent ou exposent une compatibilité déclarée ; les anciens échantillons restent interprétables.

- **Écriture :** set du composite complet par défaut ; patch seulement si le contrat autorise la fusion et vérifie la révision attendue. Atomicité interne ne promet pas atomicité physique d’un appareil.

- **Bornes :** nombre de champs, profondeur, taille, listes, cadence et budget définis avant livraison. Les clés privées et secrets restent exclus du modèle public, y compris dans les arguments.

Un composite n’a généralement pas « une unité » ni « un nombre de décimales » : chacun de ses champs possède son propre descripteur. Le composite porte les contraintes communes et la cohérence, pas un formatage uniforme.

### 7. Rattacher get/set aux valeurs, garder les autres actions autonomes

Ta proposition peut se traduire par une fiche de valeur qui expose directement ses capacités : `get` pour consulter, `set` pour affecter si autorisé. Le contrat d’exécution d’un set reste référencé et partagé avec le catalogue d’actions : il ne devient pas un simple changement mémoire.

```text
Resource / appareil
  values[]
    id, schema scalaire ou composite, rôle, unité, qualité
    get : lecture de l’état connu
    refresh : référence d’action facultative, si interrogation possible
    set : référence d’action facultative, argument lié au schéma d’écriture
  actions[]
    id, nom d’opération, paramètres typés, résultat / reçu
    target_value_id facultatif
    effets, portée, droits, délai, idempotence, confirmation

Une action peut cibler une valeur ; elle n’est pas obligée d’en avoir une.
Un argument de type nombre/texte/record n’est pas une valeur d’état stockée.
```

| Opération | Relation à une valeur | Effets et limites |
| --- | --- | --- |
| get connu | Valeur obligatoire | Lecture du snapshot avec date/qualité ; pas de commande physique implicite. |
| refresh | Valeur ou groupe de valeurs facultatif | Lecture du protocole si supportée, avec limites de charge ; aucun résultat frais garanti par une simple réponse 202. Un capteur endormi peut ne pas être interrogeable. |
| set absolu | Référence de valeur, domaine d’écriture explicite | Garde, validation, mise en file et observation conservées. Ne pas écraser l’état observé par la consigne demandée. |
| toggle, increment, reset | Valeur liée possible | Opérations métier distinctes : lire puis set n’est pas atomique. Les reçus et règles de rejeu restent propres à l’opération. |
| invoke sans état | Aucune valeur exigée | Sans argument (ouvrir, pause) ou arguments (message, média, durée). Peut retourner un reçu ; « sans état » ne signifie pas « sans données ». |
| observer une occurrence | Canal événementiel | Un fait publié n’est ni un get de dernière valeur ni nécessairement une action : deux appuis identiques restent deux événements. |

Le terme get désigne ici une capacité logique, pas une permission déduite du verbe HTTP. Certains protocoles utilisent une requête GET pour écrire ; seuls les contrats de lecture prouvés peuvent servir de refresh. Les profils possèdent déjà des restrictions spécifiques à ce sujet.

Le schéma d’état et celui d’écriture sont liés, mais pas toujours identiques : la lecture peut être inconnue ou hors bornes de commande ; une consigne peut accepter moins de variantes que l’état fournisseur ; un composite peut exposer des champs lisibles sans pouvoir les écrire séparément. Réutiliser les définitions compatibles, puis ajouter les restrictions d’écriture.

Ce choix conserve la séparation proposée dans [Ordres appareils V3](../architecture/ordres-droits.md) : valeurs et ordres ont chacun leur existence ; get/set sont rattachés dans la fiche par référence, sans dupliquer les définitions ni supprimer les ordres autonomes. Cette proposition existante est une référence de conception, pas la preuve que son modèle est déjà livré.

### 8. Est-ce que les usages existants rentrent dedans ?

| Usage existant | Valeurs et forme | Actions rattachées / autonomes | Verdict et réserve |
| --- | --- | --- | --- |
| Lumière Hue / Zigbee | Bool marche ; niveau numérique ; couleur et composantes | set marche/niveau/couleur ; refresh si supporté | Oui ; % natif ou normalisé selon pilote ; xy lié et gamuts, RGB projeté. |
| Volume TV | Entier natif avec maximum potentiellement inconnu ; bool sourdine | set absolu ; touches autonomes | Oui ; pas de % tant que l’échelle n’est pas connue ; une séquence de touches peut produire un résultat partiel. |
| Climatisation Daikin | Température, consigne, mode, ventilation | set par valeur ; réémission coordonnée des paramètres | Oui ; l’adaptateur conserve la logique multi-paramètres et l’état requis. Un set ne se réduit pas à une requête générique. |
| Énergie et diagnostics | W, Wh/kWh, V/mV ; B et B/s ; rôles distincts | get ; refresh facultatif | Oui ; préfixes validés, entiers exacts à migrer si nécessaire, agrégations par grandeur. |
| Volet à retour d’état | Position et état moteur quand disponibles | set position ; ouvrir/fermer/stop | Oui ; polarité explicite et opérations distinctes. |
| Volet RTS sans retour | Aucune position observée exigée | ouvrir, fermer, stop, favori | Oui, grâce aux actions autonomes ; ne jamais inventer une position après l’ordre. |
| Serrure et gâche | locked + état détaillé si disponibles | set locked pour compatibilité ; unlatch autonome | Oui ; la garde dépend de l’effet et reste conservée ; une intention d’ouverture ne prouve pas l’ouverture. |
| Compteur, minuteur, planning | Entiers/bool/enum/temporel ; projections du propriétaire | increment/reset/start/cancel ; modification des définitions séparée | Oui si propriétaires et reçus restent explicites ; pas de set libre sur une projection métier. |
| Notification, annonce, télécommande | Pas de valeur retenue obligatoire | invoke avec texte, touche ou record borné | Oui ; arguments typés, accord du propriétaire pour les envois, aucune pseudo-valeur de message courant. |
| Caméra, catalogue média, impression | Scalaires de statut ; ressources volumineuses séparées | snapshot, recherche, play_media, imprimer : contrats propres | Partiellement : les schémas d’arguments rentrent ; flux vidéo, image, fichier et page de résultats restent des ressources dédiées, hors Sample. |
| Scène et automatisme | Définitions versionnées, pas un simple nombre ou record assignable | activer, lancer, publier, approuver | Leurs entrées peuvent réutiliser les schémas ; versions, droits, moteur et effets partiels restent un domaine distinct. |

Cette matrice est une confrontation architecturale avec des usages repérés dans le dépôt, pas une preuve d’exhaustivité opérationnelle. Un audit de chaque point, ordre et modèle dynamique reste nécessaire. Les ressources volumineuses, les définitions exécutables et les secrets ne doivent pas être forcés dans une valeur universelle.

### 9. Convergence : un modèle partagé, deux objets distincts

Méthode : trois options comparées sur couverture, migration et coût attendu. Scores indicatifs de 1 à 5, poids égaux ; ils ne remplacent pas un benchmark.

| Option | Couverture | Migration | Sobriété | Total |
| --- | --- | --- | --- | --- |
| Tout est une valeur, y compris chaque geste | 2 | 4 | 3 | 9/15 : simple en façade, oblige à inventer des états pour les commandes. |
| Valeurs et actions, schémas partagés, get/set liés par référence | 5 | 4 | 4 | 13/15 : recommandé ; couvre les gestes autonomes et les composites sans multiplier les copies. |
| Un modèle spécifique à chaque famille d’appareil | 4 | 2 | 2 | 8/15 : spécialisations fortes mais migrations et duplication accrues. |

**Proposition affinée :** un catalogue de schémas scalaires/composites partagé ; un registre de valeurs observées ou possédées ; un registre d’actions. Les fiches de valeurs exposent get, refresh et set via des liens vers leurs contrats. Unités, préfixes, normalisation et décimales sont des métadonnées explicites, sans changement automatique des données historiques.

### 10. Expériences à réaliser avant implémentation

- **Conversions :** 0–254, niveau Hue déjà en %, minimum réglable non nul, plage inversée, bornes manquantes, maximum dynamique ; aller-retour à une erreur de quantification bornée, sans double normalisation.

- **Unités et précision :** Wh/kWh, mV/V, W/kW/MW proposés, B/MiB, kg/g, décimaux à pas 0,25, limites i64 ; aucune conversion non déclarée, aucune perte présentée comme exacte.

- **Composites :** xy complet, delta sans base, champ inconnu, coordonnées de dates différentes, arrêt pendant transaction ; aucun instantané partiel publié comme cohérent.

- **Actions :** get sans réseau, refresh supporté ou absent, set refusé, geste sans valeur, invocation répétée ; garde, idempotence, corrélation et confirmation inchangées.

- **Stockage :** comparer texte JSON, composants avec en-tête commun et colonnes fixes ; mémoire anonyme, écritures, index, journal, archive, p95 et restauration, à information égale.

Sources complémentaires : [profils et écritures](../reference/profils.md), [conversion couleur et limites](../../../engine/moli-core/src/color.rs), [composites Z2M](../../../plugins/z2m/src/catalog.rs), [volets et contrats de commande](../../../plugins/overkiz/src/model.rs), [contrat archive à faire évoluer explicitement](../reference/archive-protocol.md).

<a id="lignes-memoire"></a>

Analyse / 15

## Une même ligne mémoire : valeurs, actions et équipements

64 octets pour une ligne commune avec références ; 96 octets si l’on garde aussi min, max, pas et origine de grille dans chaque ligne. Ces tailles sont vérifiées en Rust sous Linux ARM64 ; elles ne sont pas le poids total de toutes les données.

**Il n’existe pas de taille fixe minimale qui contienne intégralement toutes les valeurs possibles.** Un texte ou composite peut dépasser n’importe quelle case fixe. Un scalaire i64/f64 tient en 8 octets ; une fiche complète doit ajouter son type, ses dates, ses capacités et ses références. Les formats 64/96 o sont deux contrats proposés et vérifiés, pas une preuve de minimum théorique universel.

### 1. Ce qu’on met dans la même ligne

Un tableau contigu de fiches de même taille ; un numéro stable donne la position, un discriminant indique `value`, `action` ou `device`. Les équipements ont donc eux aussi une ligne. Les références parent/enfants relient les objets ; les identités publiques restent dans un annuaire. Une case vide n’est pas un objet absent : présence, inconnu et capacité sont des flags explicites.

| Offset | Champ | Taille | Sens |
| --- | --- | --- | --- |
| 0 | payload u64 | 8 o | Bits d’un i64/f64, bool/enum, ou handle vers texte/record ; jamais une conversion i64→f64 implicite. |
| 8 | observed_ms u64 | 8 o | Date d’observation amont, si connue ; présence séparée. |
| 16 | received_ms u64 | 8 o | Dernière réception valide dans le hub. |
| 24 | changed_ms u64 | 8 o | Dernier changement de la valeur effective selon le contrat ; pas chaque réception. |
| 32 | parent u32 | 4 o | Équipement, composite ou conteneur parent. |
| 36 | identity u32 | 4 o | Référence d’identité dans l’annuaire ; libellés via métadonnées. |
| 40 | schema u32 | 4 o | Référence de descripteur versionné, partagé quand identique. |
| 44 | aux u32 | 4 o | Extension typée : numérique, liens d’actions, équipement… |
| 48 | revision u32 | 4 o | Révision locale de fiche ; saturation/changement d’époque défini, jamais ABA ignoré. |
| 52 / 54 | unit / semantic u16 | 4 o | Numéros de dictionnaires, pas des symboles répétés. |
| 56 | flags u16 | 2 o | Lisible, set présent, refresh présent, qualité, dates/bornes présentes… Répartition normative à figer ; extension si nécessaire. |
| 58 / 59 | scale i8 / decimals u8 | 2 o | Échelle décimale fixe éventuelle et précision d’affichage ; sentinelles/validité explicites. Pas un facteur d’unité universel. |
| 60 / 61 | row_kind / value_kind u8 | 2 o | Objet value/action/device et représentation de sa charge. |
| 62 | codec u16 | 2 o | Référence bornée de conversion ; le contrat complet est externe. |

**Total exact : 64 octets, sans champ Option Rust ni pointeur natif.** Les dates sont en millisecondes UTC sur 64 bits. Cela évite de gagner quelques octets avec des secondes u32 ou des écarts i16 au prix de bornes temporelles cachées. L’horloge monotone nécessaire aux délais reste à part ; les dates civiles ne deviennent pas une autorité pour les timeouts.

Capacités : `read-only = read && !has_set`. Ne pas stocker aussi un flag readonly indépendant qui pourrait contredire has_set. Write-only et absence de capacité restent possibles. Le bit has_set annonce une capacité ; le contrat et les arguments permis viennent de sa référence d’action, l’autorisation étant vérifiée au moment d’agir.

### 2. Min/max pour pourcentages et autres nombres

Chaque valeur numérique peut avoir min et max, indépendamment de son unité ; chaque borne est facultative et sa présence explicite. Un pourcentage natif porte normalement une référence 0–100, mais ses commandes peuvent être limitées, par exemple à 5–100. Une plage signée, un compteur ou une mesure peuvent aussi avoir des bornes différentes ou inconnues.

```text
Numeric32 : 32 octets — commun à tous les nombres
  min_bits    u64  8 o
  max_bits    u64  8 o
  step_bits   u64  8 o
  anchor_bits u64  8 o

Les bits sont interprétés selon le type numérique du schéma :
  i64 exact OU f64 fini OU entier décimal à échelle fixe.
La présence des champs est déclarée séparément ; zéro n’est pas « absent ».

Percent32 : 32 octets supplémentaires si une normalisation est nécessaire
  reference_low  u64   8 o
  reference_high u64   8 o
  version        u32   4 o
  curve_ref      u32   4 o
  mode           u16   2 o
  réserve              6 o
```

Numeric32 décrit ici le domaine de commande et sa grille. Une enveloppe d’observation différente reste dans une extension de schéma. Percent32 distingue ratio, % natif, plage croissante ou décroissante, courbe déclarée. Un pourcentage déjà natif peut partager son schéma et n’a pas besoin d’une extension privée de normalisation. Ces extensions peuvent être internées et partagées ; elles ne sont pas automatiquement dupliquées par ligne.

**Variante 96 o :** les 64 o communs suivis des 32 o Numeric32. Min/max/pas/origine sont donc accessibles dans la même ligne. Les actions et équipements réservent les mêmes 32 o même s’ils restent inutilisés. Une plage de référence distincte, une courbe, plusieurs domaines ou une description composite restent externes même dans ce format.

### 3. Les trois catégories gardent leur sens

| Catégorie | Charge / liens | Dates | Ce qui reste à côté |
| --- | --- | --- | --- |
| Valeur | Scalaire ou référence de composite ; liens get/set/refresh via schéma/extension | Observation amont, réception hub, changement de valeur | Ancienne valeur si nécessaire, détails qualité et date de qualité, schémas, texte, contraintes. |
| Action | Référence de contrat et éventuellement valeur cible ; paramètres non retenus comme état artificiel | Dates de synthèse de dernière activité, clairement typées ; aucune action effectuée = dates absentes | Chaque invocation, arguments, files, reçus, permis, confirmation et génération. Plusieurs invocations concurrentes ne tiennent pas dans une unique dernière ligne. |
| Équipement | État de santé résumé et références pilote, parent/bus, métadonnées et membres | Dernière observation de santé, dernier contact reçu, dernier changement de santé déclaré | Liste des points/actions, rythme, échéance monotone, capacités, pièces et protections. |

**Sur l’équipement lui-même :** last_contact peut avancer à chaque preuve de vie valide, même si toutes les valeurs restent égales. last_health_change n’avance que si sa santé change. Si l’on souhaite aussi « dernière modification d’une de ses valeurs », c’est un autre agrégat horodaté de 8 o dans l’extension ; ne pas réutiliser la date de santé. Un message d’un enfant ne prouve la disponibilité de son parent que si le pilote déclare cette relation. Les dates d’un set demandé ne remplacent jamais l’observation du matériel.

Une action get/set peut avoir sa propre fiche référencée par la valeur, conformément au souhait d’une représentation uniforme ; l’action ne duplique pas son schéma numérique. Une action autonome n’exige aucun point fictif. Le nombre de fiches actions doit être compté séparément des valeurs, sans recréer une seconde fiche pour les points write-only déjà reclassés.

### 4. Taille vérifiée, cache et limites des handles

Le petit banc Rust vérifie `size_of`, `align_of`, l’offset final et le pas réel d’un tableau. Résultat : **Linux ARM64 : Ligne64 = 64 o, alignement 64 ; Ligne96 = 96 o, alignement 8 ; Numeric32 et Percent32 = 32 o**. 2 760 fiches demandent respectivement 176 640 et 264 960 octets de contenu. Aucune mesure RSS ou de latence n’est déduite de ce test de layout.

La fiche 64 est alignée sur 64 par `repr(C, align(64))`. Sur une machine à lignes de cache de 64 o, elle occupe une ligne de cache ; ce n’est pas une garantie universelle de taille de cache. Le format 96 est une fiche logique de 96 o : si on lui impose aussi un alignement de 64, Rust arrondit son pas à 128 o. Le banc garde donc un alignement de 8 pour préserver les 96 o annoncés.

Les références u32 limitent les espaces à moins de 2³² entrées et requièrent validation, sentinelle documentée et absence de réemploi ambigu. Un handle peut numéroter des objets segmentés, sans imposer une limite globale de 4 Gio aux octets de texte. Les dictionnaires u16 sont limités à moins de 65 536 entrées par espace. Les débordements, saturations et versions doivent être refusés ou migrés explicitement.

### 5. Les environnements et leurs coûts fixes

Les études précédentes donnent une petite maison de 50 équipements / 250 points, et un jeu réunissant deux maisons de 496 équipements / 2 264 points. Leur découpage individuel n’est pas disponible dans le constructeur du banc mémoire ; aucune répartition n’est inventée. On reprend leur somme, puis ×10 et, pour une charge massive supplémentaire, ×100. Les nombres sont des dimensions de scénarios, pas un nouvel inventaire réel.

**Hypothèse de charge actions :** une fiche action par valeur dans la colonne A=V. Ce n’est ni un décompte réel ni un maximum : un appareil peut avoir plusieurs actions par valeur, ou des gestes autonomes. La colonne A=0 isole la base valeurs+équipements. Le calcul exact est `N = V + A + E` puis `64N` ou `96N`.

| Scénario | E | V | 64 o ; A=0 | 96 o ; A=0 | A supposé | 64 o ; A=V | 96 o ; A=V |
| --- | --- | --- | --- | --- | --- | --- | --- |
| Petite maison | 50 | 250 | 19 200 o (18.75 Kio ; 0.018 Mio) | 28 800 o (28.12 Kio ; 0.027 Mio) | 250 | 35 200 o (34.38 Kio ; 0.034 Mio) | 52 800 o (51.56 Kio ; 0.050 Mio) |
| Deux maisons réunies ×1 | 496 | 2264 | 176 640 o (172.50 Kio ; 0.168 Mio) | 264 960 o (258.75 Kio ; 0.253 Mio) | 2264 | 321 536 o (314.00 Kio ; 0.307 Mio) | 482 304 o (471.00 Kio ; 0.460 Mio) |
| Somme ×10 | 4960 | 22640 | 1 766 400 o (1725.00 Kio ; 1.685 Mio) | 2 649 600 o (2587.50 Kio ; 2.527 Mio) | 22640 | 3 215 360 o (3140.00 Kio ; 3.066 Mio) | 4 823 040 o (4710.00 Kio ; 4.600 Mio) |
| Somme ×100 | 49600 | 226400 | 17 664 000 o (17250.00 Kio ; 16.846 Mio) | 26 496 000 o (25875.00 Kio ; 25.269 Mio) | 226400 | 32 153 600 o (31400.00 Kio ; 30.664 Mio) | 48 230 400 o (47100.00 Kio ; 45.996 Mio) |

Le coût fixe de 96 o représente exactement +50 % par rapport à 64 o, avant extensions. Le format 64 avec Numeric32 pour toutes les valeurs coûte `64(V+A+E)+32V`, donc économise `32(A+E)` face à 96 o partout, à métadonnées égales. Si chaque valeur a une extension différente et que les équipements/actions utilisent aussi ces 32 o, l’économie disparaît. L’internage peut la renforcer, mais reste à mesurer sur les véritables descripteurs.

### 6. Budget élargi : les octets qu’il ne faut pas oublier

```text
M64 = 64N + 32Dn + 32Dp + Bpayload + Bschemas + Bannuaire
      + Bindex + Bexecution + Bcapacity + Ballocator
M96 = 96N + 32Dp + Bpayload + Bschemas + Bannuaire
      + Bindex + Bexecution + Bcapacity + Ballocator

Dn : nombre de Numeric32 uniques, pas nécessairement V
Dp : nombre de Percent32 uniques
Bpayload : textes, composites et autres données variables
```

Les deux lignes utilisent les mêmes informations : Numeric32 est externe dans M64 et inline dans M96. Le schéma doit aussi chiffrer les enveloppes supplémentaires réellement requises. Un booléen n’a pas besoin de bornes numériques ; un composite compte sa fiche parent, ses membres et leur regroupement sans double comptage des projections.

Pour donner un ordre de grandeur reproductible, le tableau suivant ajoute une **hypothèse synthétique** : Dn=V, Dp=V, 52 o d’annuaire par fiche (ancienne estimation du banc pour un nom moyen de 39 caractères), 24 o de libellé par fiche, et 256 o de charge variable pour chaque valeur et action. Rien ne prouve que ces moyennes décrivent les maisons ; ce n’est pas une borne supérieure. Les index, capacités excédentaires, allocations, historiques et exécutions restent exclus.

| Scénario | N avec A=V | 64 o + Numeric32 seuls | 64 o + hypothèses élargies | 96 o + hypothèses élargies |
| --- | --- | --- | --- | --- |
| Petite maison | 550 | 43 200 o (42.19 Kio ; 0.041 Mio) | 221 000 o (215.82 Kio ; 0.211 Mio) | 230 600 o (225.20 Kio ; 0.220 Mio) |
| Deux maisons réunies ×1 | 5024 | 393 984 o (384.75 Kio ; 0.376 Mio) | 2 007 424 o (1960.38 Kio ; 1.914 Mio) | 2 095 744 o (2046.62 Kio ; 1.999 Mio) |
| Somme ×10 | 50240 | 3 939 840 o (3847.50 Kio ; 3.757 Mio) | 20 074 240 o (19603.75 Kio ; 19.144 Mio) | 20 957 440 o (20466.25 Kio ; 19.987 Mio) |
| Somme ×100 | 502400 | 39 398 400 o (38475.00 Kio ; 37.573 Mio) | 200 742 400 o (196037.50 Kio ; 191.443 Mio) | 209 574 400 o (204662.50 Kio ; 199.866 Mio) |

Un texte accepté peut atteindre 4 000 caractères et nécessiter jusqu’à 16 000 octets UTF-8, hors index et allocation ; la moyenne de 256 o ne couvre pas un cas où toutes les valeurs atteignent cette limite. Il faut fixer les quotas de payload et de composites avant de parler de maximum garanti. Aucune des tables n’est le RSS du processus Moli complet ni la preuve du respect des 32 Mio anonymes.

### 7. Proposition et prochain banc

**Pour ton format strictement uniforme avec bornes directement présentes, retenir 96 octets par fiche.** Le modèle 64 o reste l’alternative compacte à comparer, avec extensions numériques partagées. Les deux gardent les mêmes champs communs et les mêmes discriminants ; changer de représentation ne change pas le sens ni les droits.

À information égale, le prochain banc devra mesurer : annuaire réel, descriptions uniques, payloads, index de membres, coût de recherche, lecture aléatoire, mise à jour des trois dates, contention entre voisins, copies de snapshots, exécutions concurrentes et reprise. Comparer aussi les colonnes chaud/froid de l’étude mémoire v2, qui peuvent mieux servir les parcours de conditions ; l’uniformité ne prouve pas à elle seule le meilleur débit.

Sources et reproduction : [banc Rust de layout](../preuves/documents/proposition/analyse/banc-lignes.rs), [résultat Linux brut](../preuves/documents/proposition/analyse/layout-lignes-linux.json), [étude mémoire précédente](../architecture/memoire-temps.md), [dimensions du banc](../../../tests/benchmarks/memoire-banc/src/maison.rs), [petite maison et jeu cumulé](../preuves/documents/proposition/isolation-reactivite-runtime-v5.md). Le générateur produit les tables par calcul ; les totaux élargis sont des estimations paramétrées, pas des allocations mesurées.

<a id="deux-ha-reels"></a>

Analyse / 16

## Les deux Home Assistant : inventaire exporté et coût mémoire

Les deux instantanés Home Assistant ont été analysés : états, attributs, registre des entités, registre des équipements et catalogue des services. Les chiffres ci-dessous remplacent l’hypothèse précédente « une action par valeur » pour ces exports.

**Données exportées, pas état en direct.** Les exports privés retrouvés appartiennent au dossier d’étude constitué en octobre 2026. Ils sont déjà expurgés. Aucun identifiant, nom de personne, lieu, appareil, URL ou valeur n’est publié ; seules les statistiques et empreintes des fichiers sont conservées. Les chaînes mesurées peuvent être plus courtes que les originales.

### 1. Ce que contiennent réellement les deux exports

| Mesure | Instance A | Instance B | Somme |
| --- | --- | --- | --- |
| États d’entités actifs | 986 | 1278 | 2264 |
| Entités au registre, actives ou non | 1524 | 1830 | 3354 |
| Registre sans état dans cet export | 547 | 556 | 1103 |
| Entités désactivées au registre | 547 | 556 | 1103 |
| Équipements enregistrés | 206 | 290 | 496 |
| Équipements avec au moins une entité active liée | 162 | 282 | 444 |
| Entités actives sans équipement lié | 37 | 110 | 147 |
| Définitions de services/actions | 336 | 582 | 918 |
| Schémas de service lisibles | 335 | 579 | 914 |
| Schémas expurgés/non objets : non analysables | 1 | 3 | 4 |
| Services avec cible déclarée | 193 | 247 | 440 |
| Champs de premier niveau dans les services | 634 | 1020 | 1654 |
| Entités affichant l’unité % | 54 | 47 | 101 |
| Entités exposant au moins une borne reconnue | 33 | 42 | 75 |

Les 496 équipements précédemment utilisés par le banc sont retrouvés par la somme des deux registres. Une entité peut être virtuelle ou sans équipement lié : elle ne crée pas automatiquement un équipement fictif. Les entités sans état ne sont pas toutes désactivées ; registre, disponibilité et activité sont des notions distinctes.

### 2. Types des valeurs observées

| Type observé | Instance A | Instance B | Somme |
| --- | --- | --- | --- |
| boolean | 69 | 158 | 227 |
| enum_candidate | 112 | 186 | 298 |
| float | 31 | 100 | 131 |
| integer | 107 | 181 | 288 |
| text | 125 | 122 | 247 |
| unknown | 542 | 531 | 1073 |

Les nombres sont reconnus strictement ; integer respecte i64 et float reste fini. boolean est une projection on/off seulement pour les domaines explicitement retenus. enum_candidate signifie état textuel d’un domaine connu : ce n’est pas la liste complète des valeurs admises. unknown regroupe unknown/unavailable ; un état inconnu ne prouve ni lecture seule, ni absence de commande, ni absence de type numérique.

### 3. Les actions : compter les contrats sans inventer les liaisons

Une entrée du catalogue de services devient ici **une définition d’action partagée**. light.turn_on n’est pas dupliquée pour chaque lumière : ses paramètres et sélecteurs appartiennent au contrat. Le catalogue seul ne dit pas combien d’actions concrètes chaque appareil accepte ; les supported_features, modes, cibles et schémas partiellement expurgés exigent une résolution complémentaire. Aucun service n’a été exécuté pour vérifier une capacité.

| Indicateur | A | B |
| --- | --- | --- |
| Sans cible explicite | 142 | 332 |
| Sans champ déclaré (cible éventuelle en plus) | 123 | 174 |
| Schémas illisibles réservés quand même en mémoire | 1 | 3 |

Sans cible déclarée ne veut pas dire sans effet ni sans paramètre : un service peut être global ou décrire une cible dans ses champs. Les services incluent des gestes, des réglages, de la lecture et des opérations d’administration ; les classer tous comme set serait faux. Les entités button et les scripts sont comptées dans les états existants, les services press/run dans les contrats ; aucun nouveau bouton fictif n’est ajouté.

| Domaine public / autres regroupés | États A | Services A | États B | Services B |
| --- | --- | --- | --- | --- |
| alarm_control_panel | 1 | 7 | 1 | 7 |
| automation | 13 | 5 | 10 | 7 |
| backup | 0 | 1 | 0 | 1 |
| button | 41 | 1 | 88 | 1 |
| calendar | 1 | 2 | 3 | 4 |
| camera | 0 | 7 | 4 | 7 |
| climate | 9 | 10 | 0 | 12 |
| conversation | 0 | 2 | 0 | 2 |
| cover | 1 | 10 | 8 | 12 |
| date | 0 | 1 | 0 | 1 |
| datetime | 0 | 1 | 0 | 1 |
| device_tracker | 20 | 1 | 8 | 1 |
| fan | 0 | 9 | 0 | 9 |
| frontend | 0 | 2 | 0 | 2 |
| hassio | 0 | 15 | 0 | 15 |
| homeassistant | 0 | 13 | 0 | 66 |
| humidifier | 0 | 5 | 0 | 7 |
| image | 1 | 1 | 5 | 1 |
| input_boolean | 0 | 4 | 1 | 6 |
| input_button | 0 | 2 | 0 | 4 |
| input_number | 0 | 4 | 0 | 9 |
| input_select | 2 | 7 | 2 | 13 |
| input_text | 0 | 2 | 2 | 4 |
| light | 33 | 3 | 31 | 9 |
| lock | 1 | 3 | 0 | 3 |
| logbook | 0 | 1 | 0 | 1 |
| media_player | 32 | 24 | 51 | 26 |
| mqtt | 0 | 3 | 0 | 3 |
| notify | 3 | 7 | 3 | 24 |
| number | 19 | 1 | 31 | 5 |
| other_domains | 8 | 115 | 12 | 229 |
| persistent_notification | 0 | 3 | 0 | 3 |
| person | 3 | 1 | 2 | 3 |
| recorder | 0 | 5 | 0 | 6 |
| remote | 0 | 6 | 2 | 6 |
| scene | 0 | 5 | 0 | 5 |
| script | 0 | 4 | 10 | 14 |
| select | 22 | 5 | 55 | 6 |
| sensor | 537 | 0 | 572 | 1 |
| siren | 0 | 3 | 1 | 3 |
| switch | 21 | 3 | 132 | 3 |
| system_log | 0 | 2 | 0 | 2 |
| text | 0 | 1 | 6 | 1 |
| time | 0 | 1 | 0 | 1 |
| timer | 0 | 6 | 0 | 9 |
| tts | 0 | 3 | 0 | 3 |
| update | 59 | 3 | 148 | 3 |
| vacuum | 0 | 9 | 0 | 9 |
| water_heater | 1 | 5 | 1 | 7 |
| weather | 1 | 1 | 1 | 1 |
| zone | 1 | 1 | 1 | 4 |

### 4. Coût des lignes : deux représentations clairement séparées

**Vue principale :** V = un état par entité active, E = tous les équipements du registre, A = toutes les définitions de services, y compris les contrats illisibles réservés. N=V+E+A. Un service est partagé à l’intérieur d’une installation ; les contrats des deux installations ne sont pas dédupliqués entre eux.

**Vue développée :** on ajoute une fiche par nœud d’attribut JSON, y compris les objets/listes et leurs feuilles. Le record racine des attributs de chaque entité est compté. Cette représentation conserve toute la structure ; elle majore un modèle où les métadonnées seraient stockées uniquement dans des descripteurs partagés. Chaque feuille et conteneur n’est compté qu’une fois.

| Scénario | N principal | 64 o principal | 96 o principal | N développé | 64 o développé | 96 o développé |
| --- | --- | --- | --- | --- | --- | --- |
| Instance A | 1528 | 97 792 o · 0.093 Mio | 146 688 o · 0.140 Mio | 5435 | 347 840 o · 0.332 Mio | 521 760 o · 0.498 Mio |
| Instance B | 2150 | 137 600 o · 0.131 Mio | 206 400 o · 0.197 Mio | 6808 | 435 712 o · 0.416 Mio | 653 568 o · 0.623 Mio |
| Somme ×1 | 3678 | 235 392 o · 0.224 Mio | 353 088 o · 0.337 Mio | 12243 | 783 552 o · 0.747 Mio | 1 175 328 o · 1.121 Mio |
| Somme ×10 | 36780 | 2 353 920 o · 2.245 Mio | 3 530 880 o · 3.367 Mio | 122430 | 7 835 520 o · 7.473 Mio | 11 753 280 o · 11.209 Mio |
| Somme ×100 | 367800 | 23 539 200 o · 22.449 Mio | 35 308 800 o · 33.673 Mio | 1224300 | 78 355 200 o · 74.725 Mio | 117 532 800 o · 112.088 Mio |

Ces produits sont exacts pour les nombres de fiches et layouts retenus. Ils ne sont ni le RSS des Home Assistant ni celui de Moli. Lire un ancien état ne donne pas le nombre de changements par seconde, le maximum de chaînes ni le nombre d’invocations simultanées.

Vérification complémentaire sous Linux ARM64 : des tableaux de 3 678 puis 12 243 fiches ont été alloués par le banc Rust. Leurs contenus demandés correspondent exactement aux totaux 64/96 o ci-dessus. [Résultats bruts](../preuves/documents/proposition/analyse/layout-deux-ha-linux.jsonl). Il s’agit des octets de contenu des tableaux ; pas du RSS ni des payloads externes.

### 5. Que pèsent les attributs et les données annexes ?

| Nœuds d’attributs | A | B | Somme |
| --- | --- | --- | --- |
| boolean | 403 | 120 | 523 |
| float | 50 | 74 | 124 |
| integer | 518 | 381 | 899 |
| list | 73 | 98 | 171 |
| object | 986 | 1278 | 2264 |
| text | 1877 | 2707 | 4584 |

Une estimation supplémentaire réutilise les longueurs UTF-8 mesurées sur ces exports expurgés : identités et libellés, textes observés, codes enum candidats, clés d’attributs uniques par installation, contrats de service sous forme JSON compacte ; plus 12 o de répertoire par fiche et 16 o par en-tête composite + 8 o par lien enfant. En format 64, Numeric32 est ajouté pour chaque nombre effectivement observé ; les pourcentages ont une réserve de 32 o. En format 96, Numeric32 est déjà inline. Un état unknown d’un capteur numérique ne permet pas d’en déduire le descripteur : les extensions manquantes restent à inventorier.

| Scénario | 64 o principal + modèle | 96 o principal + modèle | 64 o développé + modèle | 96 o développé + modèle |
| --- | --- | --- | --- | --- |
| Instance A | 318 757 o · 0.304 Mio | 363 237 o · 0.346 Mio | 710 842 o · 0.678 Mio | 862 170 o · 0.822 Mio |
| Instance B | 503 276 o · 0.480 Mio | 563 084 o · 0.537 Mio | 966 615 o · 0.922 Mio | 1 160 919 o · 1.107 Mio |
| Somme ×1 | 822 033 o · 0.784 Mio | 926 321 o · 0.883 Mio | 1 677 457 o · 1.600 Mio | 2 023 089 o · 1.929 Mio |
| Somme ×10 | 8 220 330 o · 7.840 Mio | 9 263 210 o · 8.834 Mio | 16 774 570 o · 15.997 Mio | 20 230 890 o · 19.294 Mio |

**Modèle partiel, non borne maximale :** pas de table de hachage réelle mesurée, pas de padding/allocateur, pas de réserve de capacité, pas d’historique, d’outbox, de fichiers/images, de moteur de workflows ni de file d’invocations. Les attributs ne sont pas inclus dans la vue principale ; ils le sont dans la vue développée. Les contrats JSON servent ici de budget reproductible, pas de promesse de taille d’un futur schéma compilé. Un contrat absent/expurgé est réservé en ligne mais sa description complète est inconnue.

### 6. Ce qui manque pour dimensionner exactement les actions par équipement

- Résoudre chaque service vers les cibles et supported_features réels, sans exécution ; conserver une liste explicite des correspondances non prouvées.

- Choisir : un contrat partagé + liens compacts par cible, ou une fiche de 64/96 o par action concrète. La seconde représentation peut coûter bien davantage que le nombre de services.

- Pour K liaisons supplémentaires : ajouter 4K o pour des références u32 seules (index et portée en plus), ou 64K / 96K o si chaque liaison devient une fiche autonome. K n’est pas inventé ici.

- Ajouter les entités désactivées si elles doivent être préchargées, les types autorisés mais non observés, les maxima des champs texte et les quotas de composites.

- Comparer sous Linux les allocations de la représentation complète, le RSS anonyme, les lectures et mutations à ×1/×10. Le banc de layout déjà exécuté prouve 64/96 o, pas le coût complet de ces exports.

Reproduction : [analyseur hors ligne](../preuves/documents/proposition/analyse/inventorier-ha-memoire.py) ; [agrégats et empreintes des entrées](../preuves/documents/proposition/analyse/inventaire-ha-memoire-v1.json). La racine des exports reste privée et est fournie en argument ; elle n’est pas inscrite dans le rapport.

<a id="catalogue-banc-v2"></a>

Analyse / 17

## Réévaluation et bancs mémoire V2

La proposition a été réexaminée avec de vrais ID dans les fiches et trois rangements à information égale. [Lire la V2, les tests de cohérence et les mesures Linux](../preuves/documents/proposition/analyse/catalogue-memoire-v2.html). Cette nouvelle étude distingue le catalogue partagé, les liaisons d’actions encore non résolues, les allocations mesurées et le budget du processus complet.

<a id="catalogue-alias-v3"></a>

Analyse / 18

## Mémoire V3 : partager les valeurs des objets virtuels

La [V3 conserve les lignes canoniques de 96 octets et mesure les alias partagés](../preuves/documents/proposition/analyse/catalogue-memoire-v3.html) : copies, identifiants, liens par emplacement/génération et adresses fixes. Les valeurs calculées gardent leur état autonome.

<a id="orientations-v4"></a>

Analyse / 19

## Mémoire V4 : conversations, organisation et bancs séparés

La [V4 relit les conversations fournies avec esprit critique](../preuves/documents/proposition/analyse/catalogue-memoire-v4.html), conserve familles, maisons, étages, pièces et zones, et ajoute des bancs reproductibles pour les liens mémoire et l’association MQTT aux IDs internes. Les sources mesurées et leurs campagnes restent dans des dossiers distincts.

<a id="moteur-v5"></a>

Analyse / 20

## V5 : moteur réel, transformations et fenêtres temporelles

La [V5 ajoute la suite complète du dépôt, les chemins du vrai moteur et les codecs de valeurs/actions](../preuves/documents/proposition/analyse/catalogue-memoire-v5.html), puis compare quatre stockages pour les moyennes sur 1 minute, 5 minutes, 1 heure et 24 heures. Les propositions restent distinguées du code livré.

<a id="structures-v6"></a>

Analyse / 21

## V6 : structures mémoire et choix de stockage

La [V6 réunit les structures champ par champ et les diagrammes mémoire](../preuves/documents/proposition/analyse/catalogue-memoire-v6.html), avec familles, maisons, étages, pièces, zones, équipements, valeurs, actions, alias et calculs. Les mesures HA sont distinguées des budgets calculés et extrapolations jusqu’à ×1000.
