# Façade V7 — preuves de reprise du 16 novembre

État partiel de #147 sur `bb5c2df`. Le gel 2 reste immuable. Les sources de
chaque exécution sont identifiées par son manifeste, avant et après contrôle.
Aucun succès ci-dessous ne clôt B1/B2 ni ne qualifie le démarrage de #148.
La pré-relecture a soulevé F1/F2 sur les preuves P1/P2. L'Architecte les a levées
après lecture des corrections et reçus ; l'avis final de #147 reste distinct.
P3 reçoit un avis favorable dans sa seule portée ciblée.

## Capture et référence indépendante

La feature `moli-runtime/facade-contract-test` est activée par la dépendance de
développement du serveur. Les événements de capture sont absents d'une
construction de production sans cette feature. Les cinq tests de capture
vérifient l'inactivité, le filtrage par source, le débordement visible, la
correspondance entre appel natif et entrée de façade, les appels répétés de même
valeur et la décision réelle d'export. La fermeture attend la fin des seules
opérations synchrones observées ; elle ne réessaie aucune donnée métier.

Les fixtures alimentent séparément les 489 clés non nulles attendues, les
descripteurs et la correspondance des clés. Chaque reçu est comparé à son
échantillon natif identifié, y compris lorsque sa valeur a changé depuis la
fixture. Une trace manquante, une erreur de lecture ou une erreur de collecte
invalide le scénario. Le comptage des admissions observe aussi une écriture
métier qui n'émet pas d'événement historique parce que sa valeur est identique.

## Matrice P1/P2

Reçu `facade-matrix-recv-20261116-1794828589971896000`, code 0 : trois tests
purs et une matrice de six cases. Manifeste des sources :
`d8090ba6e0eba373f2b2f59cc7776f28e08e997d77602fc408a30eb67c380221`.

| Topologie | Workers | Assertions initiales P1/P2 | Pertes de capture | Clés de K jamais reçues |
| --- | ---: | --- | ---: | ---: |
| Fusionnée | 1 | Vertes, réserves F1/F2 | 0 | 0 |
| Groupée | 1 | Vertes, réserves F1/F2 | 0 | 13 |
| Isolée | 1 | Vertes, réserves F1/F2 | 0 | 20 |
| Fusionnée | 2 | Vertes, réserves F1/F2 | 0 | 0 |
| Groupée | 2 | Vertes, réserves F1/F2 | 0 | 25 |
| Isolée | 2 | Vertes, réserves F1/F2 | 0 | 32 |

Les vingt pilotes Demo et leurs cadences sont inchangés. La fenêtre de reçu
reste dix secondes. Les photos précèdent Stop ; les acteurs sont ensuite joints
et leurs erreurs propagées. Pour les pilotes natifs non portés, groupé et isolé
utilisent le trajet core→courtier TCP ; cette matrice ne prouve pas l'isolation
d'un pilote dans un hôte séparé. Les tests de processus assemblés couvrent les
hôtes des modules déjà portés.

« Zéro clé jamais reçue » signifie seulement que chaque clé de K a été reçue
au moins une fois. Cela ne prouve ni la réception de chaque échantillon ni un
présent final synchronisé. Le champ `house_nominal_start_acquired` demeure faux
dans les six rapports. Les quatre cases TCP restent incomplètes pour #148.

Le premier reçu de cette nouvelle matrice,
`facade-matrix-first-20261116-1794827649676010000`, reste rouge : deux ruptures
d'observateur. Le coût du compteur de progression du banc a ensuite été réduit
et les causes de réception détaillées. La réussite suivante ne suffit pas à
attribuer rétrospectivement ces ruptures à une cause unique.

Le banc initial et ses rouges de complétude sont conservés sans modification
dans `tests/results/2026-11-14-facade-premieres-valeurs/`.

## Réserves de preuve F1/F2

F1 : plusieurs identités MQTT pouvaient être rattachées au même contact vivant.
Le négatif `f1-native-contact-negative-red-20261116-1794832328044114000`
échoue avant correctif : un seul appel natif, deux séquences, deux admissions et
deux reçus étaient acceptés avec `p1=true` et `p2=true`. Ce rouge caractérise une
lacune du banc ; il ne démontre pas un défaut de production. Le correctif réserve
une seule affectation et admission vivante par `(source, contact)` ; les reprises
de transport de la même trame et les réponses `cached` restent distinctes.

F2 : l'échéance pouvait gagner la sélection alors qu'une erreur de réception
était déjà prête. Le correctif contrôle l'échéance absolue avant sélection et à
réception, puis sonde une seule fois le lecteur sans attendre, avant Stop. Il
propage une erreur prête même à budget coopératif épuisé. Les deux paquets au
plus lus à la frontière sont tracés hors couverture : ils n'augmentent pas K et
ne sont pas présentés comme des reçus P2 dans la fenêtre. Cette sonde ne draine
pas le flux.

Les six tests du corrélateur et les quatre tests de frontière passent, dont
`Lagged` déjà prêt lorsque le budget coopératif est épuisé. Le premier passage
de la matrice corrigée reste rouge sur `Grouped/2`, rupture `Lagged(3)` à environ
231 ms, avec zéro perte de capture. Le banc donne ensuite priorité au lecteur
public sur le traitement des traces ; celles-ci restent bornées et sont jointes
après les reçus au besoin. Aucune capacité ni durée n'a changé. Le reçu
`f1-f2-observer-priority-20261116-1794833221676932000` passe : onze tests, dont
la matrice des six cas. Cette réussite ne prouve pas rétrospectivement la cause
de toutes les ruptures antérieures. L'Architecte a levé F1/F2 sur l'archive
`source-1794838181800799000.tar`, SHA-256
`4d3ee377cab3ec990a9b7e90052ef450d793ee91762e3159128f98f565313215`.

Dans ce dernier reçu, les clés manquantes sont respectivement 0, 82, 18, 0, 20
et 16 dans l'ordre du tableau initial. Les six frontières de lecture sont encore
vivantes, avec zéro perte de capture. Ces écarts variables restent des résultats
incomplets ; ni leur variation ni une assertion d'intégrité verte ne qualifient
le démarrage complet.

## Réparation ciblée P3

Le témoin `facade_snapshot_after_refused_value_repairs_present_without_readmission_or_new_contact`
exerce trois trajets : local, TCP groupé et TCP isolé. Une source native
synthétique passe par `DriverCtx`, la préparation des trames de façade et le
transport. La saturation réelle de la file de publication provoque un export
`Refused` après l'admission métier, à un rang identifié. Un battement expose ce
rang avant la demande de réparation.

La demande Snapshot publique, avec un identifiant neuf, restitue effectivement
la valeur attendue du producteur. Le témoin vérifie les dates, génération et
séquence d'origine, l'égalité des contacts et de leur instant monotone avant et
après, deux admissions métier seulement pour les deux lectures natives,
une seule occurrence initiale et aucun ordre rejoué. Le propriétaire conserve
son activité et ne consomme aucune tentative de réparation de source.

Ce scénario contrôle la production des trames de Source ; il n'exécute pas le
tourniquet de l'acteur de façade et ne constitue donc pas une preuve B2.

Le premier timeout provenait d'un identifiant de banc de 39 caractères, refusé
par l'API dont la borne est 32. Le reçu diagnostique conserve la réponse
`status=refuse`. L'identifiant est désormais un nonce neuf de 32 caractères ;
aucun délai ni comportement d'API n'a changé.

Reçu `facade-capture-repair-lints-20261116-1794830789432816000`, code 0 :
formatage, cinq tests de capture, P3 dans les trois trajets, Clippy strict du
runtime et de la cible serveur `modules_topologies`. Manifeste :
`0992c29c2a2d88e3dfd2b399502619ee6b9149cd048566f78beb4fec9af1d4ab`.

## Construction sans diagnostic et portes restantes

Reçu `production-no-capture-20261116-1794826373781664000`, code 0 : construction
release des trois paquets `moli-os`, `moli-master`, `moli-module-host`, avec les
mêmes paquets que le Dockerfile. Les artefacts runtime et binaires ont
`profile.test=false` et aucune feature de capture. Il s'agit d'une construction
dans le conteneur Linux de développement ; l’ancienne mention « GNU » était
non étayée et est retirée. Le gel du banc courtier identifie la toolchain musl
aarch64 de l’image Alpine. Ni l’image finale du Dockerfile ni son budget
mémoire ne sont qualifiés par cette seule construction.

Le contrôle complet
`full-capture-repair-20261116-1794830878121228000` est rouge, code 101 : quinze
lints du nouveau banc `modules_compatibility`. Il n'a pas atteint les tests.
Les contrôles ciblés ne remplacent pas ce contrôle complet.

Après correction des quinze lints, le contrôle complet
`full-bank-lints-fixed-20261116-1794831089074508000` termine en code 101 :
format et Clippy workspace verts, **1 536 tests passés, un échec, cinq ignorés
préexistants**. L'échec est
`v7_full_demo_configuration_publishes_every_native_state_in_three_topologies`,
expiration à vingt secondes ; les dix-sept autres tests de sa cible passent.
Le relevé indique notamment un propriétaire `tuya` perdu, séquence zéro ; ce
seul reçu n'établit pas la cause de la perte. Les étapes après `cargo test` ne
sont pas atteintes. Le scénario et son délai sont inchangés ; son articulation
avec le transfert du démarrage complet à #148 a été soumise au chef.

Décision du propriétaire du 16 novembre, mécanique de l'Architecte : un attribut
`ignore` motivé sélectionne désormais cet unique scénario hors de la passe
ordinaire. `scripts/check.sh` est inchangé. La campagne explicite est
`sh scripts/check-v7-startup.sh` ; elle exige d'abord la présence d'exactement un
test ignoré portant ce nom, puis propage son code réel. Le corps complet du test
conserve le SHA-256
`40d5d35ef33804fc900cae885d3bb90912133e953250262b4ac043b3dc16da1e` ;
les 37 fichiers de helpers, fixtures et `check.sh` contrôlés sont identiques.
Le reçu `startup-campaign-explicit-20261116-1794839472112060000` vérifie un
test exactement, l'exécute réellement et termine en code 101 : fusionné atteint
la condition, puis groupé expire à vingt secondes. Isolé n'est pas atteint et
n'est pas déclaré qualifié. Le reçu
`startup-empty-filter-negative-20261116-1794839605528243000` termine en code 1
avec zéro test sélectionné, avant toute exécution finale. Le garde-fou de
sélection ne peut donc pas transformer un renommage en campagne verte.

Le contrôle ordinaire complet
`full-final-proof-pool-startup-selection-20261116-1794839647037664000`
termine en code 0, en 745,60 secondes : formatage, Clippy workspace strict,
construction des exécutables, tests, contrôles de cycle de vie, catalogue et
fuites. Le lanceur compte 2 419 exécutions de tests réussies, zéro échec et huit
résultats ignorés, dont l'oracle #148 explicitement reporté. Ce décompte n'est
pas un nombre de tests uniques : certaines cibles sont rejouées avec leurs
features de contrat. Manifeste de cette passe :
`689a265ddfc05fb5934f00469caba3cd5c0634568bcc73c2a67e5ef7c6bdff65`.
Les documents de conception ajoutés ensuite ne modifient pas ce code exécuté.

## Plan contenant seulement des pilotes natifs

La préparation de la mesure du serveur complet a trouvé un défaut de durée de
vie : sans module déjà porté, aucun hôte ni serveur RPC ne conservait le dernier
émetteur du `ServicePool`. Son worker terminait et provoquait l'arrêt du core.
La campagne mémoire correspondante est invalide, avec seulement deux points et
une sortie prématurée ; elle ne mesure pas un régime nominal.

Le témoin `native-only-lifetime-red-20261116-1794837851746263000` reproduit
l'erreur dans les trois topologies, avec un unique Demo et aucun module porté.
Le correctif fait conserver le pool par `Running` jusqu'à la collecte du worker.
Le reçu `native-only-lifetime-fixed-20261116-1794837981647004000` passe :
formatage, construction des trois exécutables, témoin dans les trois topologies
et Clippy strict. Ce témoin supplémentaire ne modifie ni les helpers ni le corps
de l'oracle de démarrage complet. L'Architecte a donné un avis ciblé favorable
sur cette détention du pool ; cela ne qualifie pas sa charge ni la mémoire.

## Premiers relevés mémoire : portée et refus

Le scénario privé conserve les vingt vrais Demo, un worker et le Hub MQTT local,
sans capture d'intégrité. Sa variante sans allocateur de profilage mesure
7 467 008 octets anonymes à une seconde et 7 479 296 à onze secondes, avant Stop
(`memory-demo-baseline-d-20261116-1794835506132088000`, code 0). Ce sous-ensemble
n'inclut pas les services du serveur complet. L'adaptateur de mesure ajoute une
boîte de 24 octets par futur de pilote dans les deux variantes ; il est déclaré
dans l'en-tête du reçu.

Le premier profil par allocations refuse 29 photos incohérentes, dont les deux
vues globales en activité (`memory-demo-profile-d-20261116-1794835722536957000`). Elles restent
**non acquises** : aucun total de façade ni budget de production n'en est déduit.
Les captures temporaires individuellement valides restent des observations
partielles ; leurs maxima ne sont pas additionnés. La méthode de photographie
est corrigée uniquement dans la copie privée, sans modifier les cadences des
Demo ni le code de production. Le relevé du serveur complet est distinct.

Les limites natives, le suivi de congestion, `Seen` et le quantum n'ont pas été
modifiés. Les mesures privées sont acquises dans les périmètres du
[rapport de budget](2026-11-16-budget-facade-v7-proposition.md) ; elles ne
qualifient aucun budget de production. La relecture finale et B1/B2 restent
à acquérir avant clôture. La conception
d'isolement et de reprise du sous-lot #174 doit être relue avant tout nouveau
code de production.
