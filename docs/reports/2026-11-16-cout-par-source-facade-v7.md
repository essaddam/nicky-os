# Façade V7 — coût par source et allocation au besoin

Réponse D–G au cadrage du propriétaire transmis le 16 novembre à 16:13 UTC.
Aucun code de production ajouté. La décision de16:22 confirme les plafonds locaux non réservés sous maximum
commun ; liste, défaut et valeurs restent à fixer après mesure complète.
La règle « palier + 24 Mio » n’est plus en vigueur. La façade est un surcoût
de compatibilité distinct de l'état officiel du Hub.

## D — source vide et coût incrémental

Un nouveau banc utilise **le vrai `Facade::prepare`**, sans pilote construit,
sans acteur démarré et sans courtier. Hub, runtime et specs existent avant la
photo ; la mesure inclut les allocations provoquées par la préparation et
l'installation du Book dans le Hub. Chaque cas est un processus neuf, sous
ledger privé avec gel ; aucun résultat d'un processus n'est soustrait d'un
maximum d'un autre.

| Sources vides préparées | Tas demandé ajouté | Moyenne, avec structures communes |
| ---: | ---: | ---: |
| 1 | 11 471 octets | 11 471 |
| 2 | 19 152 octets | 9 576 |
| 20 | 168 902 octets | 8 445,1 |
| 32 | 264 922 octets | 8 278,8 |

Reçu `empty-source-min-v1-20261116-1794845895927866000`, code 0,
quatre photos cohérentes et sources importées identiques avant/après. Le
passage des cas 1 à 2 augmente la construction de 7 681 octets avec ces noms ;
ce n'est pas une constante universelle, car noms et nœuds BTree interviennent.
La classe de 6 432 octets apparaît une fois par source ; les classes de 512,
464 et 64 aussi. Leur identification de type n'est pas déduite de leur seule
taille. Le relevé est une construction vide mesurée, **pas le plancher complet
d'une source en fonctionnement** : tâches, liens, ordres acquis, données,
versions, historique et temporaires restent à ajouter.

`Q=16 384` est une limite logique : Inbox démarre avec une `VecDeque` vide,
sans préallocation de 16 384 événements. Outgoing démarre vide aussi. Le canal
natif utilise une capacité logique de 64 ; ses allocations sont comprises dans
la préparation mesurée. Les 330 144 octets de capacités vides du relevé Demo
sont des capacités conservées **après activité**, pas le coût initial d'une
Inbox vide.

Les moyennes `813534/20 ≈ 40,7 ko` ou `(813534+330144)/20 ≈ 57,2 ko`
ne sont donc pas des planchers. Les ratios par appareil ou point mélangent
frais fixes, types, longueurs et partage : aucun coût incrémental fiable par
appareil/point n'en découle. Le layout de pools 7 406 400/20 ≈ 370 ko ne mesure
pas vingt sources : il répartit artificiellement une arène globale incomplète.

## E — vingt Demo, observation partielle source par source


Reçu `memory-demo-profile-freeze-d2-20261116-1794838518378740000` ; dernière photo Stable `81` parmi 82 photos cohérentes, avant Stop, vers onze secondes. Fusionné, un worker, profil privé. Aucun nouveau run.

Les allocations de tous les détenteurs sont dédupliquées **dans chaque source** par identité du ledger. Les buffers vides non résolus restent une colonne distincte (capacité × taille d’élément). Le sous-total combiné est un indicateur partiel, pas une mesure complète de rétention.

| Source | Appareils | Points déclarés | Résolu (octets) | Capacité vide × élément (octets) | Sous-total partiel (Kio) |
| --- | ---: | ---: | ---: | ---: | ---: |
| air | 1 | 6 | 14 607 | 5 248 | 19.390 |
| bambu | 1 | 15 | 24 185 | 8 448 | 31.868 |
| box | 1 | 6 | 14 711 | 2 624 | 16.929 |
| canon | 1 | 9 | 15 845 | 4 224 | 19.599 |
| circuits | 1 | 36 | 40 260 | 20 992 | 59.816 |
| daikin | 4 | 32 | 38 922 | 20 992 | 58.510 |
| frigate | 2 | 22 | 27 107 | 10 496 | 36.722 |
| hue | 42 | 167 | 188 827 | 68 608 | 251.401 |
| machines | 2 | 32 | 37 916 | 20 992 | 57.527 |
| meteo | 1 | 15 | 24 357 | 10 496 | 34.036 |
| piscine | 1 | 7 | 15 067 | 4 224 | 18.839 |
| presence | 2 | 2 | 14 388 | 2 112 | 16.113 |
| reolink | 2 | 9 | 16 847 | 5 248 | 21.577 |
| snapmaker | 1 | 37 | 31 817 | 5 248 | 36.196 |
| sonos | 3 | 27 | 29 797 | 10 496 | 39.349 |
| tele | 1 | 14 | 21 788 | 5 248 | 26.402 |
| telegram | 1 | 1 | 10 964 | 1 312 | 11.988 |
| telephones | 2 | 22 | 27 358 | 10 496 | 36.967 |
| tuya | 31 | 231 | 193 940 | 72 704 | 260.395 |
| z2m | 12 | 81 | 81 503 | 39 936 | 118.593 |

Total des fixtures : **112 appareils, 771 points déclarés**. Les points incluent toutes les déclarations, sans filtre K489, accès, occurrence ou confidentialité. Ce total ne se compare donc pas au cardinal K.

Union globale dédupliquée : **813 534 octets**. La somme des unions par source vaut 870 206 octets : **56 672 octets d’attribution répétée**  sur 4 allocations communes. Ne pas additionner les lignes. Les 40 buffers vides exposent au total 330 144 octets de capacité × élément  non résolus par le ledger.

`813534 / 20 = 40676.7` octets, soit **40,677 ko décimaux ou 39,723 Kio** : moyenne arithmétique globale seulement, **pas un plancher complet** par source. Elle diffère de la moyenne des lignes qui répètent certains blocs partagés.

## Extrêmes et seuils inclusifs

- Résolu seulement : minimum **10964 octets** (telegram ; 10.707 Kio), maximum **193940 octets** (tuya ; 189.395 Kio).
- Résolu + capacité vide, sous-total partiel : minimum **12276 octets** (telegram ; 11.988 Kio), maximum **266644 octets** (tuya ; 260.395 Kio).

| Seuil | Sources au plus, résolu seulement | Sources au plus, sous-total partiel avec capacités vides |
| --- | ---: | ---: |
| 64 Kio | 17/20 | 17/20 |
| 128 Kio | 18/20 | 18/20 |
| 256 Kio | 20/20 | 19/20 |
| 512 Kio | 20/20 | 20/20 |
| 1 Mio | 20/20 | 20/20 |

## Réserves

La photo déclare **121 handles opaques au total**, sans ventilation fiable par source. Courtier, canaux, tâches, travaux actifs et transports ne sont pas intégralement attribués. Les nœuds BTree partagés peuvent apparaître sous plusieurs sources ; la déduplication par source ne supprime pas ce partage entre sources.

Ces nombres ne constituent **ni un plancher complet, ni une preuve qu’un plafond de 64/128/256/512 Kio ou 1 Mio conviendrait**. Les objets absents du parcours ne sont pas gratuits ; les temporaires et phases de rejeu non atteintes ne deviennent pas zéro. Aucun coût par point n’est incrémental : ajouter un point peut partager un bloc, déclencher une capacité ou créer un nœud. Aucune compatibilité des intégrations réelles ni qualification 32 Mio n’est déduite.

Les identités exactes, empreintes des vingt fixtures, tailles et seuils en octets sont dans `demo-per-source-costs.json`.

## Courtier — coût ajouté avant toute donnée

Le banc séparé utilise le vrai MqttBus et deux liens locaux : un Hub après
ses huit abonnements, puis un lien natif après `cmd/control` de chaque source.
Aucun Hub métier, pilote, valeur ou essai de maison n'est lancé. Les ajouts,
retraits et reallocations persistantes sont suivis par identité ; les deltas
recomposent exactement le tas vivant. Les snapshots sont cohérents.

| Sources | Filtres natifs ajoutés | Delta natif seul | Dont segments préalloués |
| ---: | ---: | ---: | ---: |
| 20 | 40 | 9 775 414 octets | 40 × 237 568 = 9 502 720 |
| 32 | 64 | 15 529 626 octets | 64 × 237 568 = 15 204 352 |

Reçu exact : `broker-min-v2-20261116-1794845659122993000`, code 0.
Le message préliminaire au chef contenait un suffixe de reçu erroné, corrigé
ici ; les nombres rapportés sont inchangés. Les huit filtres Hub coûtent
séparément environ 2,12 Mo au-delà du bus seul dans ce relevé. Ce n'est pas un
pic anonyme ni un maximum, et les buffers futurs ne valent pas zéro.

Le courtier crée actuellement un `Vec` de 1 024 `PublishData` à chaque nouveau
filtre, y compris sans publication. Les filtres natifs seuls excèdent donc
8 Mio dans cette représentation actuelle. Cela ne démontre pas l'impossibilité
d'une représentation optimisée. Une allocation progressive est étudiée en
copie privée, sans modifier les limites logiques, segments, QoS ou retenus.
Le coût commun ne peut pas être dissimulé sous vingt petits plafonds par
source. Des pages préallouées encore peu touchées peuvent aussi expliquer
pourquoi le tas demandé et l'anonyme échantillonné ne coïncident pas.

### Allocation progressive, résultat du prototype privé

Une copie complète isolée du source remplace les deux seules réserves initiales
`Vec::with_capacity(1024)` par `Vec::new()`, dans `Segment::new` et `with_offset`.
Le checkout reste inchangé. Les limites logiques sont toujours la taille du
segment et son nombre, et les curseurs utilisent longueur/offsets ; la capacité
du Vec n'est pas une limite de protocole.

| Sources | Delta natif après prototype | Bus + Hub + lien natif, au-delà du runtime de diagnostic |
| ---: | ---: | ---: |
| 20 | 272 694 octets | 746 449 octets |
| 32 | 329 562 octets | 803 317 octets |

Reçu `broker-lazy-v1-20261116-1794846107384675000`, code 0 ; huit
snapshots cohérents, source importée identique avant/après et **9 tests
existants des segments passés**. Les deltas gardent reallocations et retraits,
ils ne sont pas une simple soustraction de la projection. Les huit filtres
Hub sont compris dans la deuxième colonne de coût commun, pas dans le delta
natif seul. Le cas 32 diffère légèrement du résidu théorique, ce qui interdit
de substituer une projection à une mesure.

Le gain observé de 9 502 720 octets sur le delta natif à vingt sources élimine
une préallocation inutile sans trafic. Les publications devront ensuite
allouer et faire croître les Vec ; ce coût passe sur le chemin chaud, y compris
aux rotations. Aucun maximum en charge, pic transitoire, budget de latence ou
minimum complet des vingt Demo n'est acquis par ce relevé. Les chiffres
courtier et Demo précédents ne sont pas sommés comme des maxima simultanés.
Aucune modification du courtier de production ni autorisation de l'appliquer
n'est déduite de ce prototype.

## F — dimensionner par pilote avant de réduire

Proposition de conception, aucune nouvelle limite appliquée :

- Garder les files allouées au besoin ; borner leurs **octets retenus**, éléments
  et travail entre rendus. Un nombre d'éléments seul ne borne pas des textes.
- Déclarer le profil attendu : appareils/points/types, tailles de clés/textes,
  plus gros inventaire/changement, rafales et commandes simultanées. Dimensionner
  les crédits depuis ces déclarations et les pics simultanés vérifiés.
- Examiner des plafonds locaux de 64/128/256/512 Kio puis 1 Mio pour les petites
  sources, sous un maximum d'installation avec postes communs. La photo actuelle
  justifie leur étude, pas leur acceptation ni leur attribution automatique.
- Une réduction de Q ou de canal doit être une restriction explicite, avec
  effet du refus et tests de rafale/isolement. Ne pas choisir Q depuis une photo
  vide ou K489 : ce n'est ni le pic de file ni le plus gros lot natif.
- Mutualiser les descriptions immuables et les clés lorsque propriété, version
  et correspondance restent correctes ; éviter une seconde copie des contenus.
  Conserver les données de resync/historique réellement nécessaires tant que
  leur rôle n'est pas remplacé par une preuve équivalente.

Plafond par source, facturation des partages et budget commun relèvent de
l'arbitrage en cours. Rien n'autorise une somme de plafonds locaux à dépasser
silencieusement le maximum d'installation. Une source sous plafond local peut
encore rencontrer un refus du maximum commun : le contrat doit le dire.

## G — pools fixes et maximum jamais préalloué

Les pools fixes du prototype A-v2 **ne conviennent pas en l'état** à cette
intention : leur représentation engage une grosse base indépendante de la
charge. Ils ne sont pas des objets de production et n'ont jamais démontré le
minimum Demo/courtier.

Un compte de réservations peut imposer un maximum sans allouer ce maximum.
La représentation devrait croître par blocs réservés avant allocation,
comptabiliser métadonnées, arrondis et croissance transitoire, puis restituer
le crédit seulement après libération réelle. Les petits frais fixes de contrôle
restent à justifier. Ni arène de la taille du palier, ni multiplication d'un
pool global par nombre de sources, ni promotion automatique ne sont proposées.
Le seuil minimal effectivement compatible doit encore être établi, avec les
objets réels, le courtier optimisé, les résultats d'ordre et les temporaires.
