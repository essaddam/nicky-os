# #174 — annexe de conception v2, sans GO de production

> **Décision du propriétaire, 16 novembre 16:22 UTC.** Chaque pilote a un
> plafond **non réservé**, sous un maximum d'installation ; le stockage se prend
> au besoin. Alléger puis mesurer complètement avant de fixer liste, défaut et
> seuils ; objectif du premier palier : 1 Mio, sans garantie actuelle. L'ancienne
> liste 8→1 024 Mio, le défaut 8 et « palier + 24 Mio » ne sont plus en vigueur.
> Les chiffres anciens restent historiques. Le budget produit par profil relève
> de #175/#148. Réglage explicite, aucun relèvement automatique ; isolement de
> la demanderesse et politique de relance restent confirmés.


Complément au [cadrage](2026-11-16-budget-et-isolement-source-v7.md).
La politique 8 Mio/source isolée et 3 relances/1–2–4 s/sans reset/vie master
est confirmée. Les six préalables A–F restent des portes de conception.

Mise à jour : le propriétaire a remplacé le plafond universel par un palier
configuré explicitement, 8 Mio par défaut. Tous les calculs de cette annexe
restent ceux du cas 8 Mio, sans changement automatique de palier. Le propriétaire
a confirmé les paliers jusqu'à 1 024 Mio et la cible produit palier + 24 Mio.

## Historique du modèle de paliers, remplacé le 16 novembre à 16:22

| Façade (Mio) | Façade (octets) | Budget produit cible (Mio) |
| ---: | ---: | ---: |
| 8, défaut | 8 388 608 | 32 |
| 16 | 16 777 216 | 40 |
| 32 | 33 554 432 | 56 |
| 64 | 67 108 864 | 88 |
| 128 | 134 217 728 | 152 |
| 256 | 268 435 456 | 280 |
| 512 | 536 870 912 | 536 |
| 1 024 | 1 073 741 824 | 1 048 |

La liste est fermée ; toute autre valeur de `modules.facade_memory_mib` échoue
avant pilotes. Le compte et les majorants doivent utiliser `u64`, avec
`checked_add`, `checked_mul` et `checked_sub`. Une conversion vers `usize` ou
un offset est vérifiée à son bord, jamais obtenue par un cast tronquant. Le
maximum cible produit est 1 098 907 648 octets ; les deux maximums tiennent
dans 32 bits non signés, sans autoriser pour autant des intermédiaires non
contrôlés. Une erreur arithmétique refuse le plan/la transaction, sans arrondi
ni remise à zéro du compte.

Le prototype privé `tier-arithmetic-20261116-1794844795438855000` a compilé
et exécuté ces conversions contrôlées, le refus des valeurs hors liste et les
cas de débordement, code 0. Il vérifie aussi les conversions vers `u32` ; ce
n'est pas une qualification croisée de toutes les cibles ni une implémentation
du paramètre de production. Le complément privé
`tier-alignment-20261116-1794845353183167000` passe aussi, code 0 :
arrondis d'alignement contrôlés, alignements invalides et débordements de
produits/arrondis refusés. Les sources du dépôt importées sont identiques
avant/après. Ce témoin ne prouve toujours aucune allocation physique à 1 Gio.

L'extension jusqu'à 1 024 Mio exige aussi les produits et arrondis d'alignement
vérifiés, ainsi qu'un codec privé indépendant de la taille machine. Une valeur
qui tient dans `u64` ou `u32` ne garantit ni une allocation possible ni un espace
virtuel contigu suffisant, particulièrement sur une cible 32 bits. Le stockage
doit croître progressivement sous réservation, sans préallouer systématiquement
le palier configuré. Les échecs d'allocation ne créent aucun crédit ni hausse
automatique de palier.

#174 livre le réglage et la comptabilité, **pas la qualification des huit
paliers**. Chaque palier doit être mesuré avant d'être déclaré opérationnel.
Le budget produit cible ne vaut ni limite cgroup `memory.max` ni garantie de
consommation. Le plafond conteneur de 128 Mio documenté ne peut pas contenir
152 Mio anonymes : déploiement et marge doivent être cadrés séparément, sans
redimensionnement automatique. Le conteneur de validation de 6 Gio n'est pas
une preuve du budget produit. La qualification et la mise à jour transverse
du budget seront portées par #148 et le suivi des performances.

Les limites Q/P/D, 32 propriétaires, tailles de trame et bornes de protocole
ne montent avec aucun palier. Les pools fixes du prototype 8 Mio ne démontrent
pas qu'un palier supérieur est utilisable : le dimensionnement réel doit
recalculer la base et les réservations, puis signaler toute classe ou limite
qui empêcherait d'utiliser la capacité annoncée. L'utilité effective de 256,
512 et 1 024 Mio reste non démontrée ; aucune impossibilité n'est déduite du
seul nombre d'objets alors que les tailles et historiques restent variables.

### Atteignabilité par classe et borne de travail B2

| Classe | Usage possible d'un palier supérieur | Preuve nécessaire, limites inchangées |
| --- | --- | --- |
| Inventaire et cache actifs | Davantage de charges simultanées ou de contenu, si le modèle le permet | Maximum simultané des objets, types et capacités ; D/P/32 propriétaires et limites du fil inchangés |
| Correspondances et versions | Historique encore nécessaire et versions coexistantes | Longueurs et nombre conservés, partages, anciens permis/cache ; aucune purge supposée |
| Inbox, extraits et outgoing | Charges plus grandes dans les slots autorisés | Q et tailles de trame inchangés ; maximum simultané des buffers et payloads, pas une augmentation de file |
| Travail, résultats et temporaires | Chevauchements réellement détenus | Crédits et concurrence existants inchangés ; résultat historique et libération effective prouvés |
| Transport/courtier | Rétentions ajoutées pour le plan retenu | Corps, sujets, index, buffers et transitoires ; aucun agrandissement implicite des segments ou files |

Si une représentation ou une classe sature bien avant le palier, l'annoncer
explicitement dans le diagnostic et la table de dimensionnement. Un palier
supérieur n'est pas une promesse de davantage d'appareils.

B2 doit borner le travail **en octets** entre rendus, en plus des éléments et
opérations. Un même lot de 64 éléments avec des charges plus grosses ne prouve
pas la même latence. Validation, scans, encodage et replay doivent exposer leurs
bornes de travail simultanées et leurs points de coopération. Aucun quantum
numérique ni délai supplémentaire n'est choisi par ce complément ; CPU,
latence et démarrage gardent leurs budgets.

Les témoins de comptabilité peuvent franchir les seuils sans allouer 1 Gio.
Ils ne qualifient pas une installation : les profils réels, les allocations et
libérations, pics anonymes agrégés, isolement/reprise et pression mémoire sur
la cible restent à mesurer. La qualification des huit profils et les limites
de déploiement relèvent du sous-ticket séparé de #148 annoncé par le chef.
#174 conserve le minimum Demo/courtier, le compte et la validation du réglage.

## Dimensionnement : optimiser avant de choisir un palier

La précision du propriétaire du 16 novembre conserve l'optimisation comme
objectif. Un palier supérieur répond à l'infrastructure et à la taille de
l'installation ; il ne justifie pas une représentation plus coûteuse. Le
réglage reste explicite, et le dimensionnement ne crée aucune détection ni
promotion automatique.

Le calcul de préparation doit distinguer : base fixe, coût par source, par
appareil, par point, par correspondance conservée, versions simultanées,
travail acquis, temporaires et enveloppe du courtier. Il doit calculer un état
simultané majoré, pas sommer des maxima mesurés à des instants différents.

| Unité | Ce qui est établi | Ce qui manque pour dimensionner |
| --- | --- | --- |
| Base fixe | Layouts privés Core/Master compilés ci-dessous | Coûts réels des wrappers, transports, IPC et objets hors layout |
| Source | Slot de 320 octets dans le prototype seulement | Canaux, tâches, contrôles et enveloppe native du vrai raccord |
| Appareil | Repère Demo : 112 appareils au total | Descripteur, membres, versions et index ; pas un coût constant par appareil |
| Point | Repère Demo : 771 points déclarés | Type, options, unités, valeurs, schéma et versions ; nombre seul insuffisant |
| Correspondance conservée | Historique explicitement retenu et chargé | Longueurs des deux clés, index, partage et croissance sur la vie du plan |
| Payload | Bloc proposé : 256 octets plus 24 de métadonnées | Raccord réel des objets et contraintes Send/Sync |
| Record | Slot proposé : 128 octets | Nombre de records réellement requis par chaque classe de données |
| Courtier | Domaine confirmé : rétentions ajoutées par sujets/liens natifs | Maximum justifié des corps, sujets, index, buffers et chevauchements |

La table de choix devra être calculée avec des profils de types et de longueurs
déclarés. Deux installations ayant autant de points peuvent avoir des coûts
différents ; le nombre d'appareils seul ne garantit pas l'admission.

| Palier évoqué par le propriétaire | Capacité appareils/points démontrée |
| --- | --- |
| 8 Mio, défaut | Non établie ; les 20 Demo / 112 appareils / 771 points sont un repère mesuré, pas une preuve du minimum avec courtier |
| 16 Mio | Non établie ; aucune extrapolation proportionnelle retenue |
| 32 Mio | Non établie |
| 64 Mio | Non établie |
| 128 Mio | Non établie |
| 256 Mio | Non établie ; utilité réelle à vérifier sous les limites inchangées |
| 512 Mio | Non établie ; utilité réelle à vérifier sous les limites inchangées |
| 1 024 Mio | Non établie ; utilité réelle à vérifier sous les limites inchangées |

Ces valeurs sont les paliers confirmés. La table numérique « jusqu'à combien » reste une
porte de conception : elle sera indicative si des coûts de profils ne sont pas
majorés, et ne doit jamais être publiée comme garantie à partir du seul ratio
des Demo. Les capacités fonctionnelles existantes ne sont pas relevées avec
le palier.

## A/B — premier layout contrôlé mesuré

Un prototype privé Rust sûr, sans allocateur global, a été compilé et exécuté
dans le conteneur de référence. Il utilise des blocs de payload de 256 octets,
des records de 128 octets, des handles à génération, des réservations possédées
et des racines Core/Master distinctes comptées dans un seul total.

| Layout proposé | 20 sources | 32 sources |
| --- | ---: | ---: |
| Master, réservé avant le core | 565 264 | 565 264 |
| Core | 6 841 136 | 6 844 976 |
| Total des layouts | 7 406 400 | 7 410 240 |
| Reste sous 8 388 608 | 982 208 | 978 368 |

Les tailles de slots proposées sont 320 octets/source et 64 octets/tâche.
Payload, métadonnées de blocs et records sont déjà compris dans ces layouts.
Les essais locaux de partage, déplacement et destruction de leases passent
dans ce prototype. Reçu :
`private-design-layouts-v2-20261116-1794843268023360000`, code 0.

**Ce tableau ne prouve pas un minimum compatible du raccord existant.** Le
prototype n'installe ni les vrais objets DriverCtx/Hub ni les canaux, tâches,
futurs et buffers de bibliothèques dans ces slots. Son stockage `Cell/RefCell`
n'est pas un raccord Send/Sync aux tâches Tokio existantes. Les objets ajoutés
hors représentation doivent avoir leur propre réservation ; ils ne peuvent
être placés gratuitement dans les 978 368 octets restants. Le modèle n'est pas
accepté parce que la seule somme des tableaux est inférieure à 8 Mio.

Le choix de représentation doit donc être arrêté avec ses wrappers et ses
majorants réels, puis le plan refusé avant activation s'il ne tient pas. Il
n'est pas établi ici que le minimum dépasse 8 Mio, ni qu'il y tient.

### Un seul plafond entre les processus

Le débit fixe Master est pris avant bootstrap et reste détenu lorsque le core
est absent. Le core ne reçoit que le reste après les réservations communes.
Sa destruction réellement constatée par le master libère les allocations de
ce processus ; une simple déconnexion ou échéance ne le fait pas.

En groupé/isolé, le courtier peut aussi conserver des données des sujets natifs.
Une enveloppe de transport/courtier calculée depuis les capacités existantes
doit être réservée une fois et soustraite du même plafond, sans troisième
budget. La frontière de cette attribution est soumise à l'Architecte avant
calcul final : ni retour `Admitted` ni présence dans un autre processus ne
rendent ces rétentions gratuites.

### Résultat historique : obstacle de durée de vie

Le prototype déplace un résultat et sa réservation vers son waiter ; cela
prouve que le crédit n'est pas rendu au seul déplacement. Cela ne borne pas
la construction d'un `String` historique arbitraire ni ne permet de refuser
silencieusement le résultat exact d'un ordre acquis.

Voie à examiner : le sender API original existe avant le staging. Le runtime
de réponse lui remettrait directement le résultat, puis notifierait seulement
une issue bornée préallouée au chemin de façade. Il faudrait prouver que les
nouvelles tâches/slots de façade ne retiennent jamais le texte et que sa durée
de vie chez le demandeur/journal reste celle de l'API préexistante. Aucun
`await` ni slot de résultat non borné ne peut être caché dans ce raccord.
L'absence de clone n'est pas une preuve. La revue a confirmé que cette voie
**ne peut pas répondre directement** : `reply_collected` attend le verdict,
y compris pour Err ; Ok natif + Uncertain doit rester une erreur API. Même
Err direct changerait les courses d'échéance et le journal.

La [proposition de finalisation v3](2026-11-16-resultats-natifs-facade-v7.md)
décrit une cellule exacte unique, coupée au verdict endpoint au même bord que
la réception non bloquante actuelle. Elle ne résout pas gratuitement la taille
des erreurs : `CommandError::Driver(String)` et d'autres variantes n'ont pas de
borne de capacité. Conservation exacte inconditionnelle, attente du verdict et
plafond fini universel ne sont pas simultanément démontrables avec ce contrat.
Il faut une borne contractuelle/réserve avant émission ou un amendement explicite ;
aucune troncature, substitution d'erreur ou attribution « mémoire API » n'est
acceptée implicitement. La frontière reste bloquante avant production.

## C — protocole et coupures

Le master possède une table fixe par identité du plan. Chaque échange privé
porte `master_epoch`, `core_epoch`, slot source, session, identifiant incident,
commande et grant. Une commande identique redonne le même résultat ; même
identifiant avec contenu différent est rejeté. Aucune ligne ne naît d'un
Device fourni par un pilote.

Le bootstrap bloque la factory et le vrai spawn avant autorisation. INITIAL
est unique pour le plan, sans réinitialiser les compteurs au changement de
core. En revanche, la formulation précédente « tout départ supplémentaire
requiert un numéro » n'est **pas une politique arrêtée** : elle ferait payer
une panne globale à une source saine. L'Architecte demande de distinguer
reprise globale #144 et relance locale #174. La table ci-dessous est une
proposition à arbitrer, pas une autorisation de code. Une reconstruction ne
peut ni effacer un incident connu ni déverrouiller une source épuisée.

| Coupure | État conservé par le master | Raccord du core |
| --- | --- | --- |
| Avant autorisation initiale | Initial non utilisé | Aucun pilote construit |
| Initial autorisé, core perdu avant construction | Initial utilisé | Ancien grant périmé ; reprise numérotée après collecte du processus |
| Incident avant collecte | Compteur inchangé, session close | Futur et travaux gardés ; aucun armement |
| Collecte achevée, demande non reçue | Dernière session close | Même demande retransmise, pas de preuve déduite d'un compteur nul |
| Armement accepté avant échéance | Identifiant/échéance fixes, numéro non consommé | Doublon sans réarmement ; reconstruction conserve l'échéance |
| Autorisation consommée avant réception | Numéro consommé | Réémission seulement au même core ; jamais transférée au nouveau core |
| Réserve prise avant activation | Numéro consommé | Annuler seulement les objets réellement abandonnés ; aucune génération active prématurée |
| Run ouvert, succès avant acquittement | Grant consommé et session identifiée | Réconciliation idempotente, aucun second spawn |
| Refus pendant découverte | Même essai consommé | Fermeture locale, collecte, puis attente suivante si autorisée |
| Core réellement récolté | Compteurs conservés, anciens grants révoqués | Nouveau bootstrap gated ; aucune résurrection d'ancien permis |
| Canal privé rompu, master vivant | Registre et débits fixes inchangés | Sources saines conservées ; nouveaux grants bloqués et sources isolées fermées |
| Master arrêté | Fin de cette vie du plan | Arrêt/collecte global existant ; aucun réarmement autonome du core |

### Frontière entre reprise globale et relance locale — à confirmer

| État connu avant perte du core | Reprise proposée | Compteur local proposé | Point restant à prouver |
| --- | --- | --- | --- |
| Source active, aucun incident local | Reprise globale #144 | Conservé, non consommé | Autorisation privée portant le statut actif antérieur, sans nouveau INITIAL |
| Source isolée, collecte en cours | Collecte du processus effectivement constatée puis cycle local #174 | Conservé ; prochaine autorisation de prévalidation consomme un essai | Aucun Arm avant preuve de collecte ; mêmes identités d'incident |
| Source isolée, attente déjà armée | Cycle local #174, échéance existante | Conservé jusqu'à autorisation | Pas de nouvelle attente ni de reset en reconstruisant le core |
| Grant local consommé, activation non prouvée | Essai déjà consommé ; pas de transfert de l'ancien grant au nouveau core | Conservé | Réconciliation idempotente, aucun deuxième spawn |
| Source verrouillée | Reste fermée après reprise globale | Épuisé, inchangé | Factory et spawn toujours bloqués |
| Incident local fermé dans le core mais pas encore connu du master | **Non tranché** | Aucun reset permis ; traitement du départ suivant à arrêter | Preuve d'incident survivant au crash, ou politique explicite du cas indéterminé |

Le dernier cas interdit de déduire « source saine » de la seule absence d'un
message IPC. Attendre un acquittement ne supprime pas la coupure avant cet
acquittement. Un registre survivant au core ou une règle de reprise du cas
indéterminé doivent être arrêtés et chiffrés. Le total de trois relances
locales, les attentes 1–2–4 s et l'absence de remise à zéro restent confirmés ;
leur croisement avec #144 ne l'est pas. La table de coupures précédente doit
être relue avec cette réserve, notamment la ligne « initial autorisé, core
perdu » : elle ne prouve pas à elle seule une consommation locale.

Les attentes sont des minimums après acceptation d'armement post-collecte.
Une collecte incomplète ne reçoit pas d'échéance qui autoriserait son abandon.
L'autorisation consomme le numéro avant prévalidation ; un refus compte.

## D — découverte dynamique et transaction

La prévalidation de relance porte sur la factory, la configuration, les frais
fixes et les capacités indispensables ; elle ne prétend pas connaître
l'inventaire qui sera découvert pendant le run. La session est créée fermée
et son vrai futur est possédé avant le premier poll.

Chaque callback prépare ensuite sa transaction : vérifier identité/session,
calculer et réserver le nouveau coût et ses chevauchements, construire, puis
commettre ensemble version, mapping et entrée. Un refus laisse l'ancien
inventaire et les correspondances intacts. Il reste un échec du même essai,
sans nouveau compteur ni publication d'un préfixe comme inventaire admis.

## E — clôture, collecte et réapparition

Le Book stable pointe vers une session remplaçable. DriverCtx capture sa session
et ne relit jamais la nouvelle par seul identifiant. Les fences d'observation
et d'admission ferment immédiatement ; le permis conserve aussi la politique
et l'échéance originales jusqu'au vrai `begin_send`.

Avec opt-in de grâce, le signal d'arrêt est compatible avec le contrat de
collecte et le même futur reste pollé. Sans opt-in, le signal de run est
**différé** tant que les travaux acquis ne sont pas prouvés récoltés : conserver
le futur externe ne suffirait pas si son `select!` annulait une I/O interne.
La preuve inclut transports, handles et résultats prêts ; API count = 0 ne
suffit pas. Si elle manque, la source reste Collecting sans signal ni essai.

Le témoin privé `SourceWorkReady` est émis après possession réelle des handles.
`Collected` est construit par les branches ayant observé les Ready/jointures
et récolté les résultats, pas par le pilote ni par une déclaration IPC seule.
Les tâches brutes non attribuées restent une lacune à traiter, pas un succès
de collecte. Le processus entier effectivement récolté est une preuve distincte,
avec issues physiques éventuellement incertaines et aucun ordre rejoué.

Les anciennes sessions et leurs historiques restent chargés jusqu'à disparition
des références nécessaires. Une nouvelle session a un canal et une génération
neufs, sans réutiliser un receiver fermé ni réactiver l'ancien Ingress. Les
résultats tardifs sont récoltés sous leur ancienne identité, sans nouvelle
admission métier. Les autres sources et automatismes indépendants progressent.

## F — incident sans allocation et visibilité

Les types privés `repr(C)` de contrôle ont aussi été compilés avec leurs
assertions de taille. Ils décrivent **8 720 octets de métadonnées fixes** :
MasterBook 4 160, CoreBook 4 160, deux buffers IPC de 200. Ce calcul n'est pas
ajouté au layout A comme un coût gratuit ou une deuxième réserve : les deux
propositions doivent être fusionnées en une seule représentation comptée.
Wrappers, réveils, sessions, stockage des identités et transport restent à
inclure au calcul final.

Une cellule Incident de 64 octets par source contient charges, disponible,
date, session, code et phase ; aucune String ni copie du payload rejeté. Sa
cellule et sa notification locale fiable sont réservées avant activation.
Le Hub consulte le même contrôle/fence et ne dépend pas d'un `Lost` QoS 0.
Les publications publiques respectent leurs résultats réels et leur saturation.

Le codec IPC proposé utilise des messages fixes de 96 octets, sérialisés
explicitement, jamais les octets bruts des structs Rust. Le stockage et le
nombre de messages simultanés, buffers OS compris s'ils détiennent les données,
doivent être arrêtés dans l'enveloppe de transport ; 96 n'est pas le coût
entier d'une connexion.

Pour la visibilité attente/essai/verrouillage, le vocabulaire public et ses
coûts de formatage ne sont pas encore arrêtés. Réutiliser `Waiting.reason`
pour une attente automatique modifie son sens actuel de blocage humain :
cela demanderait un amendement sémantique explicite. Aucun champ fermé de v1
ni aucun nouveau sujet ne sera ajouté implicitement. Ce point doit être
tranché avant le raccord de publication.

## Portes restantes avant production

1. Modèle de charge complet et minimal du vrai plan, incluant les objets hors
   layouts, les rétentions de transport/courtier et le résultat historique.
2. Représentation Send/Sync et réservations avant allocation, sans double
   allocation cachée entre arène et objets extérieurs.
3. Protocole privé et budget réellement commun malgré reconstructions, avec
   injections de toutes les coupures du tableau.
4. Preuve de collecte par source et classes de pilotes qui ne la fournissent
   pas encore ; aucune reprise à leur place tant qu'elle reste incomplète.
5. Champs/semantique publics relus, amendement si nécessaire, puis témoins
   A–F dans les trois topologies à un worker et gel final sur target neuf.

Cette annexe ne transforme aucun de ces points en porte acquise et ne permet
pas de commencer un modèle de production incomplet sous couvert du check vert.
