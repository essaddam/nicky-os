# #174 — E3 : rejeu, versions d’inventaire et collecte

**Tranche privée exécutée, couverture partielle.** Vingt vrais Resync par
variante, puis remplacement/retrait/réapparition contrôlés et suivi d’une
cohorte d’allocations jusqu’aux jointures et drops. Aucun plafond choisi,
aucun profil déclaré complet. Le candidat partagé et les anciens gels sont
intacts ; aucun patch #176 ou code de production n’est appliqué par E3.

## Base et acteurs

E3 part de la méthode E2 relue, sans répéter ses 82 photos de démarrage.
Les vingt Demo/fixtures/protocoles/cadences restent identiques entre variantes ;
leurs SHA sont dans [la provenance](provenance-paire.json). Les trois
allègements restent privés et le correctif read déjà intégré à #147 est commun
aux deux variantes. Les sources E3 dérivent du SUT instrumenté E2, pas d’un
binaire de production sans instrumentation.

Placement : un processus de diagnostic, un worker asynchrone, futures natives
Demo, propriétaire façade et acteur Hub actifs ; thread propre du routeur.
MqttBus et liens natifs/Hub locaux comme E2. Le catalogue déclare 112 appareils
et 771 points ; la photo de cache contient 489 valeurs. Aucun Master/IPC ni processus
isolé, passerelle WebSocket, compte, Home Assistant ou appareil réel.

Toolchain : rustc/Cargo 1.99.1, aarch64-unknown-linux-musl, LLVM 23.1.1,
Alpine 3.24.4 ; image de contrôle 59c80e8f… Les deux binaires et versions sont
[identifiés](compilateur-binaires.txt). Deux caches privés distincts, offline,
deux CPU/6 Gio. Le budget de latence sans diagnostic n’est pas mesuré.

## Périmètre de mesure

La [méthode E2](../../../docs/reports/2026-11-16-profil-facade-v7-e2.md) reste la référence
pour le ledger. Les octets sont les tailles demandées à l’allocateur Rust,
capacités retenues comprises, résolues par identité d’allocation et dédupliquées
à chaque photo. Les racines et les détentions partagées ne s’additionnent pas.
Les realloc gardent leur identité logique ; leurs pics internes ne sont pas
capturés. Piles, allocations C, fragmentation et mémoire résidente ne sont pas
mesurées par ce total. Le tas global est une mesure distincte du graphe visité.

L’instrumentation ajoute notamment le wrapper de future (24 octets alloués et
8 octets en ligne par pilote), l’index Source (4 octets plus alignement) et le
Notify WAKE conservé par le diagnostic. Les métadonnées, JSON et listes d’IDs
sont sous tag PROFILER, hors tas SUT. Les barrières et photos modifient le temps
d’exécution ; ces résultats ne mesurent pas la latence de production.
Aucun majorant de charge n’est établi dans cette tranche.

## Scénario et barrières

Le contrôle privé utilise le pulse existant de 20 ms du Hub, sans nouvel
ordonnanceur ou échéance de production : recovery.request(false) publie le
contrôle réel. La façade le reçoit et parcourt son vrai chemin resync ; le
succès est signalé seulement après validation du nonce par recovery.synced,
avec tentative inchangée. Une reprise automatique supplémentaire aurait fait
échouer le scénario. Le resync conserve son délai de 2 s et la politique de reprise.
La borne de 5 s du harness arrête un diagnostic bloqué, sans prolonger ce délai.

Après une barrière initiale, chaque source est réparée séquentiellement. Les
photos Source+Ingress+temporaires sont prises après constitution du clone/de
la vue de cache, après constitution du clone/de la vue de disponibilité, puis
après formation du lot avec Synced. Les autres sources ne sont pas parcourues
dans ces photos : **ce ne sont pas des unions globales de la façade**. Aux
barrières avant/après, Stable parcourt les vingt sources et déduplique leur union.

Pour l’inventaire, une source tuya est sélectionnée ; un de ses plus gros
Device est renommé, retiré puis réintroduit. Les contrôles passent directement
par Ingress, sous le propriétaire façade ; c’est une découverte contrôlée,
pas une restauration publique DriverCtx/Hub. Les arguments sont reconstruits
sous tag producteur DRIVER ; les backups sont du JSON diagnostic sans Arc du
produit. Les allocations d’entrée réellement retenues ne sont pas cachées sous
PROFILER. Aucune modification du protocole des vingt pilotes Demo.

InventoryQueued capture toute la façade après mutation de l’inventaire natif,
avant flush de Source : V2 native/Inbox avec V1 encore dans Source lors du
remplacement, ou les responsabilités correspondantes au retrait/retour. Le
contrôle de barrière lit catalogue/meta actifs, séquence Hub rattrapée et sortie
vide dans BOOK. Ces observations sont actualisées séparément par le Hub et la
façade : elles ne prouvent pas un état simultané, ni que la sortie était encore
vide à la photo suivante. Les unions restent celles des racines visitées à
chaque photo validée ; les labels avant/après ne prouvent pas la quiescence. Les photos Stable supplémentaires servant de réveil sont opportunistes :
leur seule étiquette 510/520/530 ne les transforme pas en photo avant mutation.
L’ordre réel des JSONL fait foi.

## Reçu et contrôles

Première compilation : `memory-native-e3-20261116-1794859612241002000`,
code 101, arrêt avant exécution : deux nouveaux variants manquaient dans le
sérialiseur des phases. Reçu et erreur conservés ; aucun chiffre acquis depuis
cette tentative.

Mesure `memory-native-e3-phases-fixed-20261116-1794859848752031000` :
**code 0, 156,37 s**, compilation incluse. Il s’agit d’une exécution de mesure,
pas d’une campagne de tests ; le reçu indique donc zéro groupe de tests. Par variante : 98 photos valides,
0 photo invalide/indisponible/non résolue dans les racines visitées ;
29 Stable, 23 ReplayCache, 23 ReplayAvailability, 20 ReplayBuilt,
3 InventoryQueued. Vingt RPC explicitement terminés par leur nonce ; les trois
replays supplémentaires sont ceux des changements d’inventaire. Les audits des
vingt RPC retrouvent le même nombre de valeurs par source (489 au total), les
valeurs/source_ms/contact du cache, cached=true/pulse=false, sans occurrence
ni ordre dans le lot. Les replays automatiques d’inventaire ne reçoivent pas
le même audit RPC supplémentaire. Le nombre d’Observe et chaque Observe
sont contrôlés ; l’unicité des points et les champs online/contact des
disponibilités ne sont pas vérifiés par cet audit. Il ne prouve donc pas
l’exactitude complète du lot.

Les futurs sont joints normalement même en cas d’échec de photo ; aucun verrou
n’est porté à travers await. Les nouvelles opérations d’inventaire utilisent
les mutateurs déjà tracés, ne déplacent pas les en-têtes des deux VecDeque et
ne remplacent pas leurs propriétaires. Le graphe Source est parcouru par son
acteur sans await sur le worker unique ; le thread runner ne modifie que les
contrôles diagnostiques. Après Stop, les relevés de cohorte ne déréférencent
plus le graphe : ils comparent seulement les identités vivantes du ledger.
Cette méthode reste à relire pour E3, pas généralisée à d’autres callbacks.

## Mesures comparables, sans somme de pics

[Mesures détaillées](mesures.json), [temporaires](temporaires.json) et
[matrice phase × détenteur](matrice.csv). Les exclusivités indiquées ne valent
que parmi les sources effectivement visitées ; ce n’est pas une propriété
exclusive dans tout le produit. Aux photos d’une source, l’exclusivité globale
entre sources ne peut pas être conclue. Un plateau observé n’est pas le maximum
interne d’allotement/realloc.

### Exemple de vrai rejeu : source tuya

| Union Source+temporaires à la photo | Avant | Après |
| --- | ---: | ---: |
| Cache copié / vue empruntée | 287 672 | 208 716 |
| Disponibilités copiées / vue, Observes déjà en sortie | 271 732 | 211 776 |
| Lot et Synced constitués | 270 980 | 212 960 |

Dans le premier cliché, les identités propres au clone de cache, absentes des
autres détenteurs visités, représentent **20 936 octets avant / 0 après**. Le clone
de disponibilité ajoute 1 936 octets avant / 0 après dans sa propre photo. Ce zéro
vise les clones supprimés, pas le cache ni les trames : les backings sortants,
valeurs, identités et définitions nécessaires restent comptés. Les lignes ne
s’additionnent pas et ne doivent pas être extrapolées à vingt sources en pic.

### Unions globales aux barrières

| Phase | Avant | Après |
| --- | ---: | ---: |
| Avant demandes | 1 144 230 | 902 846 |
| Après les 20 Resync | 1 164 198 | 926 910 |
| Remplacement en attente | 1 167 438 | 930 326 |
| Après remplacement | 1 164 542 | 927 254 |
| Retrait en attente | 1 162 694 | 927 294 |
| Après retrait | 1 157 022 | 921 446 |
| Réapparition en attente | 1 162 150 | 924 862 |
| Après réapparition / avant arrêt | 1 162 150 | 924 862 |

Ce sont des octets résolus dans la même photo de chaque variante. Les capacités
retenues peuvent différer avec l’ordonnancement : la différence avant/après
n’est pas automatiquement attribuable aux trois optimisations. Les valeurs
se rapportent à ces variantes et à leurs contrôles, pas à E2 comme minimum
cumulé. Les 61 visites opaques globales restent présentes (trois dans les photos
d’une seule source). Le partage est fourni par identité, sans addition des
racines ou des totaux pris à d’autres instants.

## Collecte : cohorte de la photo avant arrêt

Le suivi garde des IDs et tailles numériques, aucune référence produit.
D’autres tâches peuvent avoir fini avant que leur jointure soit attendue ;
les labels de jointure ne sont pas une attribution causale de chaque free.
Les allocations nouvelles après la photo ne font pas partie de cette cohorte.

| Point de suivi | Avant : IDs / octets | Après : IDs / octets |
| --- | ---: | ---: |
| Avant Stop | 7 539 / 1 162 150 | 5 125 / 924 862 |
| Stop demandé, jointures pas encore awaitées | 7 539 / 1 162 150 | 5 125 / 924 862 |
| Après jointures natives | 6 504 / 682 948 | 4 303 / 591 772 |
| Après façade puis acteur Hub joints | 6 504 / 682 948 | 4 303 / 591 772 |
| Gateway/Hub/courtier réellement détruits/collectés | 1 / 48 | 1 / 48 |

Le dernier ID correspond par lookup réel au Notify détenu dans WAKE du
profileur. Les autres blocs de cette cohorte ont été libérés, y compris ceux
encore détenus par Ingress/Hub après la fin de façade. Le [classement par racine
ancienne](cohorte-attribution.json) garde les partages, donc ses lignes ne
s’additionnent pas. Le bloc de 48 octets n’est pas déclaré fuite produit ; l’outil
prolonge sa vie. L’absence d’autres IDs de la cohorte ne prouve pas la libération
de tout le produit ni des détenteurs opaques. Le tas SUT global restant est
1 331 340 octets dans les deux processus, quantité distincte de cette cohorte.

## Restes bloquants et prochaine tranche

Toujours non couverts : union globale simultanée pendant la constitution de
replay, allotements internes/pics realloc, croissance transitoire des arguments,
61 visites opaques, ordres/résultats prêts/tâches/IPC et isolement/reprise non
implémentés. Les refus locaux transitoires et pertes de flux vifs ne sont pas
comptés ici : vingt réparations réussies sans retry ne signifient pas zéro
refus/perte global. Aucun échec n’est masqué ; la compilation initiale et les
JSONL complets sont conservés. Les mesures de charge #176, profils produit
#175/#148 et latence sans instrumentation restent hors de cette tranche.

Prochaine tranche proposée : attribuer la cohorte réelle de construction des
canaux natifs et la suivre jusqu’aux propriétaires Tx/Rx détruits, sans encore
passer par des ordres acquis. Majorant en charge distinct, pas conversion de
61 visites en 61 allocations. L’union globale pendant replay demanderait en plus
un raccord de contexte de capture porté par Facade, à faire relire avant toute
fusion de métadonnées d’autres sources. Une preuve de quiescence demanderait
aussi une barrière cohérente au moment du cliché, au lieu de la conjonction
d’observations BOOK actualisées séparément.

Aucun plafond de 1 Mio/local/global ou état opérationnel n’est conclu. Sources
partagées, E1/E2 et gels read/TCP restent inchangés ; aucun commit/push/stash/
pull/fetch, appareil réel ou compte modifié. Tranche soumise avec ses limites
pour relecture de la méthode et des résultats, ni #147 ni #174 clos.

Contrôle des pièces publiques : `git diff --check` et contrôle anti-fuite
[terminé avec code 0](anti-fuite-recu.json). Les quatre fichiers du correctif
cache partagé gardent les SHA du gel relu ; HEAD et index sont inchangés.

## Pièces et reproduction

Le gel privé `freeze-memory-native-e3-20261116` est distinct des gels acquis.
Son `manifest.json` identifie les 21 pièces (tailles et SHA-256) ; son propre SHA
est `6ba5e68197c8cda864bfc8afee62373904d87573bc0c3a0749a7f94579df9061`.
Il contient les sources complètes, les différences avant/après E2, le contrôle
commun, les deux scripts de préparation, les deux reçus et traces, les JSONL
bruts, les inventaires effectifs de fichiers, les binaires identifiés et les
synthèses. Les archives restent hors du dépôt public ; aucune source privée
n’est nécessaire pour ce scénario synthétique.

Pour reconstruire les entrées exécutées : extraire `memory-native-e3.tar`, puis
superposer `memory-native-e3-phases-delta.tar` dans le même répertoire de preuve.
Le [reçu de mesure](mesure-recu.json) donne les commandes Cargo et les chemins
internes exacts ; les deux variantes utilisent des caches distincts. Le reçu
initial conserve la compilation rouge et ne sert à aucune mesure. Les SHA des
fichiers effectifs se trouvent dans `memory-native-e3-effective-metadata.tar`,
les sorties brutes dans `memory-native-e3-phases-fixed-reports.tar`. Les SHA des
pièces publiques sont dans `preuves.sha256.json`, sans référence circulaire à
ce manifeste. Ni les JSONL ni les archives n’ont été réécrits pour ce rapport.
