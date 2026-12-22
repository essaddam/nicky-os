# #174 — E4 : canaux natifs vides et détenteurs Tx/Rx

**Tranche privée exécutée : attribution des cohortes vides, couverture limitée.**
Les deux variantes donnent les mêmes naissances et durées de détention dans ce
protocole. Un constructeur natif retient ici deux allocations de 6 432 et
512 octets, soit 6 944 octets. Cela ne mesure ni un canal chargé, ni un majorant,
ni le coût complet d’un pilote. Aucun plafond ou profil produit n’est validé.

## Configuration et opérations réellement exercées

Le hook encadre le vrai `mpsc::channel::<CommandRequest>(64)` de
`Facade::prepare`. Vingt identités Demo du même `examples/villa/moli.toml` sont
utilisées par scénario. Les paramètres et le type de message restent ceux du
candidat ; aucune commande n’est construite, envoyée ou réservée. Des contrôles
bloquants vérifient longueur nulle, capacité disponible 64 et état de fermeture.
Les Rx ne sont jamais pollés : aucune attente Pending ou rétention de Waker
n’est exercée.

Un Hub de RAM, la façade et leurs vrais Ingress sont construits. Le succès de
`Hub::register_driver` prend le vrai Rx dans `Ingress.receiver` une seule fois.
Le scénario A appelle ensuite le vrai `DriverCtx::new`, comme le fait le
superviseur. Les contextes sont détenus par le runner ; aucun futur de
supervision n’est créé. Le hook de fermeture appelle directement
`Receiver::close` dans le contexte : ce n’est pas un cycle de grâce du
superviseur. Aucun constructeur/run de Demo, acteur HubMqtt, courtier, runtime
asynchrone ou autre thread n’est lancé. Les autres canaux de ces composants ne
sont pas inclus dans l’attribution native.

Le placement est donc différent du banc E3. Les fixtures et protocoles Demo
restent identiques entre variantes, mais leurs données ne sont pas chargées
par un pilote dans E4. Les cadences des Spec sont celles par défaut, comme E3 ;
aucun rythme de publication n’est exercé. Les trois allègements privés sont
présents dans la variante après, le correctif read147 est commun et le patch
courtier #176 est absent. Aucune intégration de ces allègements n’est faite.

## Méthode et nouvelles ancres

Le ledger revu est réutilisé sans modifier son allocateur. Avant/après chaque
constructeur synchrone, une photo est prise ; les nouvelles identités de vie
encore présentes après l’appel constituent sa cohorte. Seule l’opération réelle
porte le tag de naissance propre à cette source/session/classe. La sonde refuse
une cohorte native vide et toute nouvelle identité SUT vivante d’un tag étranger.
Le compteur d’appels d’allocation est publié séparément.

Le processus vérifie qu’il ne possède qu’un thread OS. Aucun verrou ni gel du
ledger n’est conservé pendant le constructeur ; chaque snapshot se gèle en
interne. La validation de la photo avant précède l’appel ; celle de la photo
après suit l’attribution. La version SUT peut changer pendant le constructeur,
ce qui est attendu. Les photos de détention sont prises dans le même thread,
entre opérations synchrones, et validées sans mutation SUT pendant leur lecture.
Il n’y a pas de barrière BOOK actualisée par deux acteurs dans ce protocole.

Aucune taille ou adresse réutilisée ne sert d’ancre, aucun layout Tokio n’est
supposé ou déréférencé. La provenance est celle du constructeur : les deux
allocations ne sont pas désignées comme « une Tx, une Rx » ni découpées selon
un rôle interne supposé. Les IDs sont locaux à chaque processus : un même numéro entre deux variantes
ne désigne pas un objet partagé. Les identités sont ensuite intersectées avec les IDs
vivants de chaque nouvelle photo, avec leur taille courante. Une adresse
réutilisée avec un nouvel ID ne ranime pas l’ancienne cohorte.

Le registre de cohortes conserve uniquement des nombres et des noms. Les JSON,
listes d’IDs, métadonnées et Spec d’entrée sont créés sous PROFILER ; les copies
réelles faites par la façade et les propriétaires actifs diagnostiques restent
distincts. Ces derniers sont explicitement les contextes, leurs conteneurs,
les Rx bruts et le Sender supplémentaire du scénario A. Le registre numérique
ne conserve aucun Arc/Tx/Rx produit. L’inspection crée brièvement un Arc Ingress,
compté comme tel dans les champs de diagnostic ; il est détruit avant la photo.

## Résultats avant/après

Exécution `memory-native-e4-empty-channels-20261116-1794866024282362000` :
**code 0, 146,88 s**, compilation comprise. Deux builds `--offline --locked`,
deux processus d’autocontrôle et deux processus de mesure. Par variante :
60 constructeurs suivis, dont 40 natifs (20 dans chacun des deux scénarios),
20 constructeurs DriverCtx et 16 photos validées. Il s’agit de processus de
mesure/autocontrôle, pas de groupes de tests Cargo : le reçu en compte zéro.
Les deux autocontrôles vérifient rétention par clone Arc puis collecte après le
dernier drop, et refus d’une naissance sous tag étranger.

Pour chacun des 40 constructeurs natifs de chaque variante : deux appels,
deux IDs vivants de 6 432 et 512 octets. Les cohortes de canaux distincts ont
des IDs disjoints. Pour chacun des 20 `DriverCtx::new` : une autre naissance
vivante de 72 octets ; elle reste séparée du canal. Les colonnes avant/après
ci-dessous sont identiques : **gain observé nul dans ce scénario vide**.

### A — Rx transférés dans les contextes, puis Sender diagnostique en dernier

| Photo | Cohorte native : IDs / octets | Autres naissances DriverCtx : IDs / octets |
| --- | ---: | ---: |
| Façade préparée, Tx/Rx dans Ingress | 40 / 138 880 | 0 / 0 |
| Rx pris et déplacés dans les contextes | 40 / 138 880 | 20 / 1 440 |
| Sender diagnostique source air cloné, puis déplacé | 40 / 138 880 | 20 / 1 440 |
| Façade détruite | 40 / 138 880 | 20 / 1 440 |
| Rx fermés mais encore détenus | 40 / 138 880 | 20 / 1 440 |
| Dix contextes détruits | 40 / 138 880 | 10 / 720 |
| Tous les contextes détruits, Hub encore détenu | 40 / 138 880 | 0 / 0 |
| Dernier Hub détruit, seul Sender diagnostique conservé | 2 / 6 944 | 0 / 0 |
| Dernier Sender diagnostique détruit | 0 / 0 | 0 / 0 |

La façade et le Book du Hub partagent l’Ingress, qui contient un seul handle
Sender natif. Cloner cet Arc Ingress ne clone pas le Sender. Les contextes
détiennent leur Rx **et un clone du Hub**. Le drop de façade ne détruit donc
pas ces propriétaires. Le Sender supplémentaire de la source air est un
propriétaire actif ajouté uniquement au diagnostic, vérifié par `same_channel` ;
il n’est pas présenté comme une rétention du chemin de production. Son passage
par valeur exerce un transfert de propriété logique, sans inférer un déplacement
physique de header. Clone et transfert ne changent pas la cohorte retenue à la
photo ; cela ne mesure pas un pic transitoire.

### B — vrais Rx transférés, conservés en dernier hors DriverCtx

| Photo | Cohorte native : IDs / octets, dans chaque variante |
| --- | ---: |
| Façade préparée | 40 / 138 880 |
| Rx pris par register_driver, propriétaires diagnostiques explicites | 40 / 138 880 |
| Façade détruite | 40 / 138 880 |
| Dernier Hub détruit, Tx natifs détruits, Rx encore détenus | 40 / 138 880 |
| Rx fermés mais encore détenus | 40 / 138 880 |
| Derniers Rx détruits | 0 / 0 |

Ce second scénario garde réellement les receivers au point entre leur remise
par `register_driver` et la création éventuelle de DriverCtx. Il ne prétend pas
être une tâche de pilote. Ces suppressions ordonnées sont des témoins de
rétention par des propriétaires connus ; la seule présence d’un ID ne permet
pas d’identifier arbitrairement son détenteur.

Les [JSONL bruts avant](before-brut.jsonl) et [après](after-brut.jsonl) donnent
IDs, tailles, tags et contrôles d’état. Les [mesures dérivées](mesures.json) et
[phases](phases.csv) ne somment pas les deux scénarios ou des instants différents.
Le tas SUT global est publié séparément des cohortes ; les constructions du Hub
et d’autres racines n’y sont pas renommées « coût Tx/Rx ».

## Portée et prochaine action bornée

La [matrice](matrice.csv) distingue attribution, mesure et classes non couvertes.
Les données visent les allocations encore vivantes au retour des constructeurs,
pas toutes leurs allocations temporaires ni le graphe privé Tokio complet.
Les pics internes de realloc, pile, fragmentation et allocations C ne sont pas
mesurés. Les 61 visites opaques d’E3 ne deviennent pas 61 allocations ; ces
résultats ne sont pas automatiquement injectés dans son union globale.

Le premier Notify retenu par WAKE du profileur reste identifié à 48 octets,
hors cohortes natives. Il n’est pas déclaré fuite produit. La disparition des
IDs suivis ne prouve pas la libération globale, celle de tous les opaques ou
des allocations nées plus tard. Aucun message, résultat prêt, travail acquis,
attente Pending, tâche, IPC ou reprise n’est mesuré. Aucune somme E3/E4/#176,
aucun maximum en charge, majorant ou seuil de 1 Mio n’est déduit.

Prochaine tranche proposée, non lancée : identifier la cohorte du vrai
CancellationToken partagé du plan, ses clones/enfants réellement construits et
ses derniers propriétaires, toujours à vide sans waiter, poll, tâche ou ordre.
Elle traiterait une autre classe opaque ; elle ne remplacerait pas la couverture
ultérieure des ordres acquis ou un modèle de réservation en charge.

## Reproduction et préservation

Les octets du lock effectif ont été [archivés avant tout build](lock-avant-build.json),
SHA `d6a28c55c9b48429a428ac00975c972da7d4807cff7d05229d5544f20ca04f42`,
57 623 octets par variante ; [copie commune](runner-profile.Cargo.lock).
Aucun lock racine n’est substitué, aucune résolution ou régénération n’a été
faite. Les 7 927 entrées des inventaires effectifs avant/après exécution sont
identiques ; les entrées de chaque variante concordent avec les inventaires
d’entrée archivés avant lancement, locks compris.

[Provenance](provenance.json) et [reçu](mesure-recu.json) fixent commandes,
options, sources, image, compilateur, cible et binaires. Rustc/Cargo 1.99.1,
LLVM 23.1.1, cible aarch64-unknown-linux-musl, Alpine 3.24.4 ; image locale
immuable identifiée, réseau coupé, deux CPU, 6 Gio, deux jobs, compilation dev non optimisée, informations de
debug et incremental désactivés, deux caches distincts. La latence produit sans
instrumentation n’est pas mesurée. Aucun programme de relecture externe
n’est présenté comme l’exécution du banc auteur.

Gel privé séparé `freeze-memory-native-e4-empty-channels-20261116`, 27 pièces ;
SHA-256 de `manifest.json` :
`551124b466035ab2f608cccd1fef0800840b4cc90e55e391ed34ce0cd62ae427`.
Il contient archive complète d’entrée, locks prébuild en octets, sources et
patchs privés, scripts de préparation/analyse, protocole, inventaires avant/
après, sorties brutes, versions, reçus et trace d’exécution.

Reconstituer les entrées consiste à extraire `memory-native-e4-input.tar` ;
les deux `runner-profile/Cargo.lock` exacts y sont déjà inclus. Le reçu donne
ensuite les commandes verrouillées et les caches distincts. Les sorties et
locks récupérés après exécution sont dans `e4-outputs-20261116.tar` ; aucune
réécriture rétrospective des entrées n’est nécessaire.

Les contrôles anti-fuite et `git diff --check` passent. La [préservation](preservation.json)
raccorde les fichiers partagés contrôlés aux entrées de cette exécution et
identifie les anciens manifestes. Les SHA des pièces publiques sont dans
`preuves.sha256.json`, sans inclusion circulaire de ce manifeste.

Le candidat partagé, les anciens gels et rapports E1/E2/E3/read/TCP restent
inchangés. Aucun appareil réel, compte, code/configuration produit,
commit/push/stash/pull/fetch ni clôture #147/#174. Cette tranche est remise
pour relecture indépendante de sa méthode et de ses résultats limités.
