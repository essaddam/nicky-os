# Performances : la règle

> Mesures et protocole datés ; respecter l’environnement et le périmètre annoncés.
> État transversal et écarts : [synthèse V3](../synthese.md).

Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.


Moli OS n'a de sens que s'il reste **très loin devant Home Assistant**, brique après brique.
Chaque livraison est mesurée : après le déploiement, un script côté hôte, **hors de ce
dépôt**, compare Moli à HA sur la même machine, au même moment, et signale tout dépassement
de budget ou toute dégradation de plus de 20 % depuis la mesure précédente. Il ajoute une
ligne JSON par mesure à `data/perf.jsonl` ; Moli ne fait que lire ce fichier (les 20
dernières lignes, telles quelles, servies par `/api/system` et affichées sur la page
Système). Les mesures ci-dessous viennent d'une installation réelle, à côté de son Home
Assistant.

**Une alerte se corrige avant de passer à la suite**, ou s'explique noir sur blanc ici.

## Budget

| Mesure | Budget | Pourquoi |
|---|---|---|
| Mémoire (mémoire **anonyme** du cgroup : tas et piles, aucun cache de fichiers ; **la même définition pour Moli et HA** ; le RSS de Moli est noté à côté) | ≤ 32 Mio (plafond conteneur 128) | HA : ~2,1 Gio. Rester sous 1/50. |
| CPU **au repos** (compteur du cgroup sur 30 s, aucun client connecté) | ≤ 0,5 % | HA : 1,5–2,5 %. Rien ne tourne pour rien. Une mesure faite avec un dashboard ouvert est notée « en usage » (nombre de connexions) et n'est pas jugée contre ce budget. |
| Image | ≤ 40 Mo (25 jusqu'au 17 octobre 2026) | HA : 2,3 Go. Relevé par le propriétaire pour Turso (ADR D13) : les sondes mesurent un delta de +11,4 Mo, projetant le binaire linux/arm64 actuel de 23,1 à 34,4 Mo (35,7 pendant le retour arrière avec SQLite) . **Dépassé en linux/x86-64, même sans Turso** : [mesure du 22 décembre](#taille-de-limage--mesure-du-23-décembre-2026). Réévalué à chaque montée de version de Turso. |
| API, p95 | ≤ 25 ms (listes), ≤ 5 ms (santé) | Le dashboard doit répondre au doigt. |
| Démarrage | ≤ 2 s jusqu'à « sain » | Un redémarrage ne doit rien coûter. |

### Réserves de la bascule Turso (18 octobre 2026)

Le [banc D13](<stockage-d13.md>) a terminé trois tours avec journal
immuable, en linux/arm64, limité à un CPU : énergie sur 7 jours à
**30,37–31,83 ms** au p95 avant HTTP ; rafale de **949,24–965,17 op/s**
pour 974 visées avec cinq lecteurs. C2 doit prouver le coût du graphique
et la capacité requise avant bascule. Pic RSS du processus de comparaison :
**53,21–54,32 Mio**, options écartées comprises ; les 32 Mio anonymes du
cœur intégré restent à mesurer sur les seuls chemins retenus. La projection
d'image était de 34,43 Mo (35,69 Mo avec les deux moteurs) en linux/arm64 ;
l'image réelle de C2 a depuis été [mesurée en linux/x86-64](#taille-de-limage--mesure-du-23-décembre-2026),
bien au-dessus. Les budgets du tableau restent inchangés.

Le journal conservé sept jours après publication porte le fichier du banc à
**465,14 Mo**, contre 151,74 Mo avant correction ; le chargement de
2 322 732 relevés prend 213,38–251,49 s contre 141,80–161,20 s.
Ce coût d'écriture et de disque assure les réessais identiques et la reprise
après restauration, y compris les imports anciens dont les lignes ont été purgées.

## Principes de conception qui tiennent le budget

- Rien ne se recalcule « au cas où » : ce qui sert à chaque seconde ou à chaque événement
  est mis en cache et recalculé seulement quand il change (ex. : la liste des automatismes
  actifs, voir ci-dessous).
- Une brique inactive ne coûte rien : pas de tâche, pas de minuterie, pas de mémoire.
- AUTO-H4 : l'index `when_occurrence` est construit lors des changements de
  définitions, à partir de la même liste active partagée. Un appui consulte les
  seuls déclencheurs de son point ; aucune empreinte globale n'est recalculée.
  Les fichiers métier restent bornés à 1 Mio chacun ; fenêtres de reçus et de
  consommation bornées, chargement paresseux, aucun sondage ni nouvelle tâche
  permanente. Les synchronisations avant publication/admission font partie de
  la latence de l'appui ; aucune mesure de latence physique ou de production
  n'est déduite des tests simulés.
- AUTO-H2 : propriétaire unique chargé paresseusement, 128 valeurs et 64 fenêtres
  de 32 reçus au plus, fichier plafonné à 1 Mio. Aucune minuterie ni tâche permanente.
  Les mutations attendent le commit atomique ; les tests simulés ne constituent pas
  une mesure de latence sur l'installation réelle.
- Les pilotes écoutent (MQTT, SSE, websockets) plutôt que d'interroger quand l'appareil le
  permet ; sinon intervalle le plus long qui reste utile.
- Le LLM n'est jamais sur un chemin chaud : seulement à la demande d'une personne ou d'un
  automatisme validé (texte).

## Historique

| Date | RSS | CPU | Image | Note |
|---|---|---|---|---|
| 2026-10-02 | 4,3 Mio | 0,00 % | 5,5 Mo | MVP, 7 appareils Zigbee |
| 2026-10-03 | 7,9 Mio | — | — | 38 appareils |
| 2026-10-03 | 12,5 Mio | **0,58 %** | 12 Mo | 71 appareils, 87 brouillons d'automatismes : **régression** |
| 2026-10-03 | 12,0 Mio | 0,25 % | 12 Mo | Corrigé : le moteur hachait (SHA-256) chaque brouillon à chaque seconde et à chaque événement pour savoir lesquels sont actifs ; la liste active est désormais en cache. HA au même instant : 2,14 Gio, 2,4 % CPU. |
| 2026-10-03 | 12,2 → 12,7 Mio | 0,51 → **0,23 %** | 12,1 Mo | Première alerte automatique (0,51 % > 0,5) : mesurée 15 s après le redémarrage, pendant la connexion des pilotes. À froid : 0,23 %, HA 1,92 % (÷8), mémoire ÷360. La mesure attend désormais 2 min 30 de fonctionnement (régime normal). |
| 2026-10-03 | 12,6 Mio | **2,09 %** (en usage) | 12,2 Mo | Alerte expliquée : un tableau de bord resté ouvert montrait une caméra **Reolink en direct** (une image par seconde, 430 Ko/s). Mesuré au cgroup : une image Reolink/s coûte **+1,45 %** (~15 ms par image), une image Frigate/s +0,04 %, un client SSE de plus ~0. Pas une régression du déploiement (le changement ne touche que le traitement des requêtes). Conséquences : le script de mesure prend le CPU au cgroup sur 30 s et note les clients connectés (une mesure « en usage » n'est plus jugée contre le budget de repos) ; le chemin d'image Reolink est à optimiser (connexion réutilisée, cache d'une seconde partagé entre clients). |
| 2026-10-04 | 12,2 Mio (5,1 cgroup) | 0,42 % | 15,7 Mo | Deux dérives attrapées par la mesure : `/api/automations` p95 28,4 ms (> 25) car la recherche des enceintes copiait tout le modèle pour chacun des 87 automatismes → lecture sans copie, capacités calculées une fois par liste (13,5 ms) ; CPU au repos 0,42 % dont ~0,13 % pour le healthcheck Docker (39 ms par appel, toutes les 30 s) → retiré, le chien de garde interroge `/api/health` depuis l'hôte. Image +3 Mo : symboles gardés (`strip = "debuginfo"`). |
| 2026-10-04 | 12,3 Mio | 0,24 % | 15,8 Mo | Fausse alerte « mémoire +39 % » : la mesure façon `docker stats` compte le cache de fichiers actif, qui variait de 4,9 à 8,5 Mio selon ce qui venait d'être lu, RSS stable à 12,3 Mio. La mémoire mesurée est désormais la mémoire anonyme du cgroup, des deux côtés. |
| 2026-10-04 | 4,0 Mio anonyme (12,6 RSS) | 0,24 % | 16,1 Mo | Corrections de la contre-relecture (inconnus refusés, budget de codes, file d'annonces, sauvegarde du plan). Rien de mesurable : HA 2 138 Mio, 1,5 % (mémoire ÷534, CPU ÷6). p95 `/api/automations` 12,5 ms. |
| 2026-10-04 | — | — | 6,5 Mo | arm64 : même `deploy/docker/Dockerfile` en `linux/arm64` (musl, `ring`, `rusqlite` bundled) : compile, 21 min sous émulation QEMU sur un PC x86. Pas encore lancé sur un Pi. |
| 2026-10-04 | 4,2 → 4,8 Mio anonyme | 0,33 % | 16,2 Mo | Pilote Telegram natif. Alerte `/api/automations` p95 27,5 ms (> 25) **passagère** : `/api/energy`, non touché, avait doublé au même instant (hôte chargé). Remesure 3 min après : 14,1 ms et 7,6 ms, budget OK. |
| 2026-10-04 | 7,0 → 7,2 Mio anonyme (16,9 RSS) | 0,26 % (en usage) | 17,0 Mo | Pilote téléphones + appli mobile. Alerte « mémoire +43 % » mesurée avec **11 à 12 clients connectés** (réseau local et tunnel : appli mobile, tableaux de bord), bien plus que d'ordinaire ; latences `/api/automations` 28,4 ms à la 1re mesure (hôte chargé, charge 1,7), 14,8 ms à la remesure. Mémoire suivie 2 min 30 : 7,2 Mio stable (7 à 11 connexions), pas de croissance. **À revérifier au repos** (mesure de nuit) : si elle reste au-dessus de 5 Mio sans client, chercher. |
| 2026-10-04 | 6,1 Mio anonyme (15,4 RSS) | 7 % → **0,32 %** | 17,2 Mo | Ambiances, cadran de clim, conseils d'énergie. Alerte au déploiement expliquée : un onglet de vérification était resté sur l'Accueil (image de la sonnette rafraîchie, comme le 3 oct.) : 4 à 9 % tant qu'il était ouvert, 0,1 à 0,5 % une fois fermé. Remesure : budget OK, `/api/energy` p95 7,9 ms. |
| 2026-10-04 | 6,1 Mio anonyme (15,9 RSS) | 0,36 % | 17,5 Mo | Alerte `/api/automations` p95 35,1 ms (> 25), mesurée pendant le démarrage ; hors démarrage 16,4 ms, en hausse depuis 12 ms avec 10 brouillons de plus (103 automatismes). Profil local sur les vraies données : l'**empreinte** (graphe sérialisé puis SHA-256) recalculée 4 fois par automatisme et par listing était le gros du temps, puis la vérification qui copiait tout l'état de chaque appareil cité. Corrigé : `Hub::describe` (description + étiquette, sans l'état), une seule empreinte par vue, puis **empreintes gardées entre deux écritures** (oubliées sous le verrou d'écriture ; valider et lancer recalculent toujours). `/api/automations` **16,4 → 8,5 ms** (p95 9,6). |

## Budget des minuteurs AUTO-H1

Un propriétaire, fichier métier de 1 Mio, 128 minuteurs, 64 clients et 32 reçus par
client. Ordonnanceur sans poll au repos ; projections hors cache périodique et sans
fsync à chaque seconde. En activité, au plus 128 variations de restant par seconde,
visibles en SSE et à l'historique selon B1 : jusqu'à 11 059 200 par jour au plafond.
La rétention B1 n'est pas modifiée. Ces limites ne sont pas une mesure de charge
ou de latence physique et ne remplacent pas une qualification de l'installation.

## Budget des aides temporelles AUTO-H3

128 aides au niveau du hub, fichier de 1 Mio, un seul rédacteur ; aucune éviction
automatique d'une valeur durable. Aucun ordonnanceur, poll ou calcul au repos.
Normalisation aux mutations et comparaisons explicites, publication aux changements ;
aucune écriture du cache périodique pour ces projections. Ces limites ne remplacent
pas une mesure de charge sur une installation réelle.

### AUTO-H5 : chemins simulés et bornes

Les définitions sont chargées paresseusement : sans planning configuré, aucun
ordonnanceur supplémentaire ne démarre. Un seul ordonnanceur couvre les plannings
courants ; les brouillons ne produisent aucune échéance. Le battement de 60 secondes
ne parcourt les prédicats qu’en cas de saut d’horloge ; sinon seuls les plannings dus
sont recalculés. Aucune empreinte de graphe n’est recalculée à chaque tick de planning.
L’index des consommateurs est rafraîchi aux mutations de définitions ; un aperçu humain
revérifie son instantané directement auprès du propriétaire des graphes, sans dépendre
du retard du bus. Le fichier métier est plafonné à 4 Mio et 128 définitions, avec deux
têtes et 256 créneaux chacune. Le test `auto_h5_calendar_budget_at_maximum_slots` rend
mesurables 100 recherches à la borne maximale ; cette mesure native debug ne remplace
ni les mesures cgroup ni la qualification de production, hors périmètre de ce lot.


### AUTO-K1 : propagation indexée simulée

Les calculs réutilisent le registre borné de versions d’AUTO-H5. Une observation ne
réveille que les racines de son index ; les calculs touchés sont triés par rang
précalculé, sans balayage global des définitions. Les échéances ont deux files
ordonnées (monotone et timestamps de cache futurs). La file sale contient 128
identités au plus, les observations/index 4096 sources, et une propagation reste
bornée à 8192 arêtes/lectures sur une profondeur maximale de 16.

Les tests simulés mesurent le cas 128 calculs × 32 sources (4096 lectures), vérifient
qu’un point non indexé ne provoque aucune lecture et qu’une chaîne ne renouvelle
pas la fraîcheur. Ces mesures natives debug ne constituent pas une mesure cgroup
ni une qualification de production. Sans calcul courant, aucune échéance ni
observation de calcul n’est entretenue. Les valeurs dérivées ne sont pas écrites
dans le cache périodique ; les définitions restent dans le fichier métier commun.
### Scènes (AUTO-S1)

Aucune tâche ni horloge de scène sans lancement. Un index des points n’observe
que les cibles actives ; les portées de continuations utilisent des références
faibles bornées à 512 appareils. Quatre scènes et quatre voies au total ; 32 cibles
et 128 appareils de portée par scène. Les portées communes partagent une voie
séquentielle. Les validations, empreintes et écritures de définitions restent
hors du chemin d’observation ; le suivi d’une valeur égale ne fabrique pas un
événement State. Les seules attentes actives sont bornées par le lancement
(120 s au plus). Les 64 résultats éphémères ne déclenchent aucun rejeu.

### AUTO-K3 — couverture et durée bornées

Sans courant `duration`, aucun ordonnanceur ni travail de capture n’est activé.
L’index inverse visite au plus 128 durées dépendantes d’un même point, sans file de
transitions à croissance libre. Chaque durée garde 256 segments au plus ; la perte
par saturation est explicitement de la couverture inconnue. Le rédacteur sérialise
au plus un fichier de 4 Mio par checkpoint ordinaire d’une seconde.

Sonde simulée `auto_k3_bounded_capture_and_checkpoint_budget` : 128 définitions,
256 segments chacune, JSON de **1 263 914 octets**. Sur le poste natif en debug,
une passe a mesuré **50,65 ms** de sérialisation et **86,54 ms** pour 1 000 captures
visant chacune les 128 définitions. Ces chiffres décrivent cette fixture et ce
poste, sans extrapolation à une machine de déploiement. Le test rejoue la borne et
imprime les temps ; il n’impose pas une limite murale instable en CI. L’écriture
réelle inclut fsync et reste hors du verrou de capture. Le bilan conserve sa date
pour rendre un checkpoint lent visible ; les échecs rendent la projection indisponible.

## Cœur récent C2 : comparaison native du 21 octobre 2026

**Budgets non admis à ce stade.** Le vrai binaire natif macOS compare SQLite
et Turso sans activation d’une installation. SQLite reste le défaut. Le jeu
contient 3 024 points et 2 471 578 relevés fictifs : les 2 322 732 de D13, plus
148 846 événements pour remplir la fenêtre de trente jours. La série
événementielle la plus active répète son motif horaire synthétique sur 31 jours ;
les autres gardent leur distribution D13. L’énergie contient 127 452 heures
récentes et 1 140 ancrages mensuels pour 114 compteurs. Aucun nom, valeur ou
appareil réel n’est reproduit. Le banc natif, écrit en Python, n’est pas repris dans
l’arborescence (Rust est le langage de base du projet) : il reste dans l’historique Git de
la branche de travail C2, `tools/storage-native-c2.py` au commit `b2a56dd`. Ses générateurs
Rust sont conservés dans `modules/api/moli-api/examples/` pour rejouer la qualification. Le
binaire mesuré est celui de cette branche, avant sa reprise dans l’organisation actuelle du
dépôt.

Trois tours, 101 réponses par cas après trois chauffes, ordre SQLite/Turso
alterné, un worker par serveur. Les temps incluent connexion et corps HTTP
complet ; le décodage JSON client est exclu. Le banc refuse une énergie vide,
des nombres ou bornes différents entre les jeux, une modification de la forme
ou du binaire et un arrêt non nul. Les six processus se terminent normalement.
L’hôte est partagé et très chargé : charge moyenne initiale 42,25, finale 8,96.
Les caches système ne sont pas purgés. Ces conditions ne permettent pas
d’attribuer tous les écarts au moteur ni de qualifier le matériel cible.

P95 en millisecondes, tours 1 / 2 / 3 :

| Cas | SQLite | Turso |
|---|---|---|
| Santé | 7,60 / 2,55 / 1,59 | 8,48 / 3,48 / 1,51 |
| Système | 636,10 / 211,78 / 102,94 | 22,17 / 6,27 / 3,58 |
| Courbe active, 24 h | 8,85 / 8,29 / 5,37 | 8,61 / 9,87 / 5,47 |
| Puissance, 24 h | 12,37 / 3,11 / 2,27 | 11,88 / 3,23 / 2,37 |
| Puissance, 7 j / 2 000 points | 14,25 / 15,81 / 11,93 | 13,93 / 17,75 / 11,51 |
| Courbe stable, 24 h | 0,81 / 3,37 / 0,84 | 1,11 / 3,11 / 0,71 |
| Courbe médiane, 24 h | 0,86 / 4,65 / 0,88 | 0,86 / 4,66 / 0,92 |
| Événements, 720 h / 2 000 points | 157,48 / 184,72 / 108,91 | 93,50 / 106,27 / 77,24 |
| 20 mini-courbes successives | 21,67 / 32,19 / 23,80 | 20,81 / 29,76 / 19,87 |
| Résumé énergie | 840,18 / 174,29 / 130,72 | 7,93 / 4,37 / 3,49 |
| Énergie, 24 h | 18,87 / 10,40 / 5,21 | 8,54 / 9,94 / 4,36 |
| Énergie, 168 h | 122,75 / 38,05 / 29,27 | 39,88 / 33,69 / 24,15 |
| Énergie, 30 j | 380,74 / 98,47 / 79,28 | 10,02 / 8,29 / 6,91 |
| Énergie, 12 mois | 452,84 / 134,93 / 116,49 | 7,84 / 3,59 / 2,76 |

Les vingt mini-courbes sont vingt requêtes, pas une liste unique à comparer
au plafond de 25 ms. Sur Turso, le modèle complet est prêt en 328–353 ms ;
le CPU au repos sur 30 s vaut 0,033–0,067 % d’un cœur. L’empreinte `footprint`
macOS au repos vaut 25,45 / 23,53 / 23,50 Mio, et après les lectures
24,59 / 24,53 / 24,74 Mio. Le RSS seul n’est pas utilisé pour conclure sur la
mémoire : compression et swap de l’hôte sont présents. Ces empreintes ne sont
pas des mesures de mémoire anonyme de cgroup Linux.

Le cache Turso est borné à 1 Mio par connexion ; les curseurs ne recopient plus
chaque ligne entière, le lecteur de diagnostic est réutilisé, et les agrégations
de courbes et de contrôle des totaux évitent une table de tri temporaire.
Les cas courbe active 24 h et puissance 24 h / 7 j restent dans +20 % sur ces
trois comparaisons. Les cas courts présentent aussi des écarts relatifs :
par exemple la courbe stable passe de 0,81 à 1,11 ms au premier tour.
Aucune admission globale du critère relatif n’est déduite de ces observations.

Le cas événementiel de trente jours dépasse les 25 ms dans les trois tours,
malgré un coût inférieur à SQLite. L’énergie 168 h dépasse aussi le budget
dans les deux premiers tours ; la santé dépasse 5 ms dans le premier.
Il faut encore isoler la part CPU du cas événementiel, corriger son coût et
rejouer la comparaison sans compilation concurrente. La mémoire anonyme Linux
reste à mesurer avant la bascule ; l’image l’a été depuis,
[en linux/x86-64](#taille-de-limage--mesure-du-23-décembre-2026). Le binaire mesuré ici est
un Mach-O de 40 590 896 octets : ce n’est pas une image Linux.

Le premier banc natif du jour rendait des fenêtres d’énergie vides à cause
d’un décalage commun erroné entre calendriers brut et énergie ; ses latences
d’énergie sont invalides. Le banc actuel décale chaque famille séparément et
refuse une fenêtre vide. Les anciens résultats restent conservés.

Preuves hors dépôt : `moli-c2-native-tibt7aa4/results-1792583606058629000/`,
sorties `vmmap`, `footprint`, journaux et JSON des trois tours.

- Forme d’entrée SHA-256 : `ad7d65a0171c9ed5a1851ec31f7c594d0ad7b5a5f579de678cb62ff10a8abb85`.
- Binaire SHA-256 : `5dfc810bce810dbf17b19224385b22dd2425d8bc2bc3c36080b584e4c8fe8b39`.
- Résultat SHA-256 : `80517cf46f6cb19b28365d601fb93cad7b569f26760bc305eb6154a9c4eb3da5`.

### Taille de l’image : mesure du 23 décembre 2026

Les trois binaires de l’image, en octets, construits en linux/x86-64 (musl, profil de
release) :

| Construction | `moli-os` | `moli-master` | `moli-module-host` | Total |
|---|---|---|---|---|
| Avant C2 (`2888902`) | 37 347 104 | 1 981 896 | 4 389 080 | **43 718 080** |
| Image livrée, sans le moteur Turso | 37 710 784 | 2 012 136 | 4 424 184 | **44 147 104** |
| `MOLI_FEATURES=moli-os/turso` | 51 510 984 | 2 011 784 | 4 415 488 | **57 938 256** |

Le budget de 40 Mo était donc déjà dépassé avant C2, qui ajoute 0,4 Mo à l’image livrée.
Le moteur Turso en ajoute 13,8 de plus, d’où l’option de construction. Les symboles gardés
pour lire la trace d’un plantage (`strip = "debuginfo"`) pèsent 8,2 Mo : sans eux, l’image
livrée fait 35 900 568 octets. Garder les symboles ou tenir le budget reste une décision du
propriétaire. L’image linux/arm64, celle des projections de D13, n’a pas été mesurée.

### Critères de fin de C2

Le plan de C2 n’est pas repris dans l’arborescence ; il reste lisible par
`git show b2a56dd:docs/superpowers/plans/2026-10-18-stockage-recent-turso.md`. Avant de
proposer Turso à une maison habitée, il demande, sous Linux et sur le cœur intégré :

- un arrêt brutal aux frontières de transaction, d’envoi et d’accusé, puis la vérification
  des données, du journal, des séquences, de la reprise d’énergie et des purges ;
- les tableaux de bord rejoués sur les deux moteurs : trente jours pleins, énergie sur 168 h,
  imports aux limites de conservation ;
- mémoire anonyme du cgroup ≤ 32 Mio, démarrage ≤ 2 s, API ≤ 25 ms au p95 (santé ≤ 5 ms),
  variation ≤ 20 %, CPU au repos ≤ 0,5 %, image réelle ≤ 40 Mo (non tenu en
  linux/x86-64 : [57,9 Mo](#taille-de-limage--mesure-du-23-décembre-2026)).

### Diagnostic du lecteur et nouvelle variante de courbe

Le lecteur réutilise désormais un waker local au thread pour les futures d’un
même curseur. La variante retire l’allocation de ce waker à chaque ligne ; elle
ne modifie ni les requêtes, ni les seaux, ni les bornes des transactions. Les
33 tests de stockage avec les nouveaux contrats passent avant modification ;
les 163 tests ciblés stockage/historique/énergie passent après modification,
ainsi que Clippy du workspace et les contrôles de format et de fuites.

Les chiffres des trois tours ci-dessus concernent toujours le binaire
`5dfc810b`, antérieur à cette variante. Un diagnostic isolé compare ensuite
`dcc23a4` et `ade1185` (versions de travail absentes du dépôt, comme `22853fbc` et
`fca3da5b` plus bas) sur trois fenêtres fixes : 14 817 lignes sur 24 h,
21 657 sur 168 h et 185 649 sur 720 h. Les comptes, digests et résultats des
quinze lots concordent. Sur 720 h, le p95 des seuls seaux Rust passe de 29,835
à 27,430 ms ; leur CPU de lot passe de 2,86 à 2,68 s pour 101 appels. Le SQL
groupé passe aussi de 57,641 à 62,651 ms : ce passage ne prouve pas un gain
universel. Le CPU de lot comprend les vérifications ; le parcours séparé
comprend son SHA-256. Ce diagnostic instrumenté ne mesure ni la série complète
ni HTTP. Résultat conservé : `measurement-1792590230633197000/result.json`,
SHA-256 `2b59b2ee27b1b2f39df7d3de20b4af2558bf132a5e073b67ad72d4b51dcb73f0`.

La variante suivante de `Store::series` borne le comptage initial au plafond
de sortie plus un. Une grande série numérique est ensuite comptée pendant son
parcours, sans refaire un comptage complet. À la première valeur sans nombre,
le curseur est fermé ; le suffixe est compté en SQL puis seules ses valeurs
numériques alimentent les mêmes seaux. Les séries textuelles ne passent donc
pas entièrement par la boucle Rust. Le total inclut toujours les valeurs sans
nombre ; les bornes, valeurs brutes et règles de troncature sont conservées.

Trois tests de caractérisation contenant 180 comparaisons avec SQLite passent
avant et après cette modification, dont les types mixtes, chaque position de
valeur nulle et la dernière date de clé. Les 166 tests ciblés de stockage,
historique et énergie, Clippy du workspace et le format passent pour ce premier
candidat expérimental (`22853fbc`).

La comparaison suivante appelle le vrai `Store::series` sur treize cas, avec
trois chauffes puis 101 appels, dans l’ordre avant/candidat/SQLite. Les sorties
avant/candidat sont exactement identiques ; SQLite est équivalent, avec une
tolérance limitée aux moyennes. Sur 720 h, la médiane passe de 76,405 à
59,328 ms, le p95 de 142,603 à 128,634 ms et le CPU du lot de 6,19 à 4,94 s.
Les p95 puissance 24 h / 168 h et texte augmentent cependant. Le CPU inclut
sérialisation et vérifications, hors temps mural ; l’origine des écarts de queue
reste à établir. Aucun gain uniforme ni budget n’est admis par ce passage unique.
Résultat : `measurement-1792595109988124000/result.json`, SHA-256
`43b0439bf198486795f59c4771f8251283da78084b6400a537fa0bb33ff952d0`.

La relecture `C2-SERIES-001` a ensuite révélé un défaut concurrent de ce candidat :
après fermeture du curseur, le suffixe pouvait être compté dans un autre état
validé que le préfixe. Un test natif déterministe le reproduit : deux états de
quatre lignes produisent un total erroné de six, avec témoin inchangé à quatre.
Le correctif ouvre désormais une transaction de lecture commune au catalogue,
aux comptes, aux ancres et aux valeurs. Le même entrelacement garde quatre et
confirme que le rédacteur termine son commit avant la reprise du lecteur ; la
lecture suivante voit le nouvel état. Succès, retours anticipés et erreurs
libèrent aussi la transaction de lecture.

Les 170 tests ciblés, dont les caractérisations initiales et quatre tests de
concurrence/cycle de vie, passent après ce correctif (`fca3da5b`), relu
favorablement sur le seul point fonctionnel. Une comparaison contrebalancée
avant/corrigé/corrigé/avant suit, sur six cas fixes et 101 appels après trois
chauffes. Les six sorties restent exactes aux quatre étapes. Sur 720 h, les
p95 sont respectivement 57,915 / 33,119 / 26,257 / 25,342 ms et les CPU de lot
3,54 / 2,80 / 2,58 / 2,46 s. La dérive du premier au dernier témoin ne démontre
pas un bénéfice stable ; aucune cause n’est attribuée à cette dérive. Résultat :
`measurement-1792598487996271000/result.json`, SHA-256
`5a716edfdebd1d02fe8165576065e18cae2eb880ffea45db668f41a4b6f6e81c`.

Le comptage fusionné est donc retiré du candidat courant. La base simple
reprend un compte SQL unique, puis les bornes et les valeurs dans la même
transaction de lecture cohérente. Les caractérisations sont conservées ; le
rendez-vous concurrent est déplacé après le compte et avant les bornes et les
valeurs, avec le commit du rédacteur toujours terminé avant la reprise du
lecteur. Les variantes expérimentales, les anciens rouges et leurs mesures
restent archivés distinctement. Ce nouveau candidat n’hérite d’aucun chiffre
de performance précédent ; les budgets HTTP/Linux et le cas énergie 168 h
restent ouverts.
