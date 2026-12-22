# #174 — profil E2 : buffers vides et blocs de contrôle

Extension privée du [comparatif E1](2026-11-16-allegements-prives-facade-v7.md),
sans changement de production ni intégration du courtier #176. Les maxima
locaux/global et le premier palier ne sont toujours pas fixés. Ce profil reste
**partiel**.

## Résultat accepté

Reçu `memory-native-e2-owner-tests-fixed-20261116-1794850310648919000`,
code 0, 67,23 s. Quatorze tests de l’outil passent. Chacune des deux variantes
termine avec 82 photos cohérentes, zéro photo invalide et arrêt collecté.
Même configuration des vingt Demo, mêmes fixtures et cadences, fusionné,
un worker ; même courtier sans patch #176. L’image et le ledger sont ceux du
banc privé précédent ; les interventions de l’outil restent séparées du code
unitaire et de l’image sans diagnostic.

| Dernière photo stable | Avant allègements | Après allègements |
| --- | ---: | ---: |
| Union des allocations résolues | 1 140 134 octets | 902 846 octets |
| Régions non résolues de ce parcours | 0 | 0 |
| Racines indisponibles | 0 | 0 |
| Visites de handles encore opaques | 61 | 61 |
| Ingress et blocs directs de contrôle, union | 9 832 octets | 9 832 octets |
| Inbox, objets et backing résolus | 222 880 octets | 222 880 octets |
| Outgoing, backing résolu | 104 448 octets | 104 448 octets |

Le gain de représentation reste **237 288 octets** sur cette paire. Le
pourcentage de 29,2 % publié pour E1 garde son ancien périmètre résolu ; il
ne doit pas être appliqué à cette union élargie. Les capacités retenues peuvent
varier entre exécutions : le total de backing résolu des buffers est ici
326 048 octets, contre l’indicateur de 330 144 octets dans E1. Les deux cas E2
ont la même capacité au checkpoint ; ce changement entre bancs n’est pas un
gain attribué aux trois optimisations.

Les 902 846 octets ne sont ni un maximum ni un budget complet à comparer comme
garantie à 1 Mio. Le tas demandé global est distinct : 18 435 966 / 18 189 620
octets à onze secondes. Aucun résultat anonyme produit n’est déduit de ces
allocations de diagnostic.

## Résoudre un buffer vide sans le deviner par sa taille

Le registre auxiliaire observe un vrai pointeur d’élément avant/après chaque
mutation des VecDeque concernés, sous leur contrôle existant. Il conserve une
adresse numérique, capacité, type d’élément, propriétaire, session et époque ;
il ne reconstruit aucune référence et ne déréférence jamais ce pointeur.
L’opération originale reste exécutée telle quelle, entre les deux observations :
aucun changement de stratégie de croissance de VecDeque. Les scopes PROFILER
se terminent avant l’opération du SUT puis reprennent après ; ses allocations
ne sont pas exclues du bilan par erreur de marquage.

Sous la photo cohérente, le registre vérifie la continuité instrumentée, puis
résout l’adresse dans les identités vivantes du ledger. Il vérifie les bornes
du slot et du bloc avec arithmétique contrôlée. Aucun bloc n’est choisi à partir
d’une taille semblable. Les opérations couvertes sont push, extend, retain,
retain_mut, clear et pop_front effectivement utilisés dans Inbox/outgoing.
Les drains de helpers cfg(test), hors de ce runner, ne sont pas déclarés couverts.

Capacité et adresse du propriétaire ne suffisent pas seules contre un remplacement
non tracé. Le contrat de l’outil exige tous les mutateurs observés, propriétaire
stable et invalidation à sa vraie fin de vie. Son registre est limité à 64
bindings. Le contrôle du graphe reste celui du cas à un worker ; ce n’est pas
un protocole universel de photo de tâches concurrentes.

## Durées de vie : Source et Inbox se distinguent

Le premier E2 termine en code 1 : les photos avant arrêt ont résolu les buffers,
mais la fermeture produit vingt erreurs UnboundOwner. Le registre était retiré
au Drop de Source alors que l’Inbox pouvait encore être détenue par Ingress/Hub
et traitée pendant la fermeture. Ce résultat est conservé comme **non acquis**.

L’outil corrigé retire le binding outgoing à la fin de Source et le binding
Inbox au Drop de son propriétaire concret. Un ancien Drop ne peut pas effacer
un binding de nouveau propriétaire. Les tests couvrent notamment cette survie,
la nouvelle adresse, wrap, croissance, mutation en cours, rebind/session,
borne du registre et débordements. Deux nouveaux tests avaient d’abord marqué
leurs propres buffers comme mémoire PROFILER : ils ont correctement échoué
PointerNotLive, puis leur montage a été corrigé ; les douze tests précédents
étaient restés verts. Aucun attendu de production n’a été changé.

Reçus rouges conservés : `memory-native-e2-20261116-1794849628811867000`
(code 1, outil 12 tests verts) et
`memory-native-e2-lifetime-fixed-20261116-1794850025482982000`
(code 101, 12 tests verts / 2 nouveaux tests de montage en échec). Les rapports
bruts du premier rouge n’avaient pas été archivés avant réemploi des chemins ;
seuls son reçu, les erreurs et la lecture scalaire effectuée sont conservés.
Aucun maximum ni profil accepté n’en est tiré. Les JSONL du résultat vert sont
exportés sous un nom unique avant toute autre exécution.

## Blocs Arc directs, autres trous conservés

Réveil Notify, drapeau failed et compteur de révision sont directement visités
par leur donnée Arc ; le ledger fournit la taille du bloc entier. Pour vingt
sources, ces soixante visites représentent au plus vingt-deux blocs uniques
(réveil et failed communs, vingt révisions), ici 552 octets nouvellement résolus.
Ni size_of(Arc) ni un en-tête supposé ne servent de coût.

La baisse de 121 à 61 concerne des **visites de handles**, pas soixante
allocations. Canaux natifs et token restent opaques ; les waiters, futurs et
tâches ne sont pas rendus couverts par le seul bloc Notify. Replay n’est encore
pas exercé : les phases restent 20 descriptions de chaque forme, 20 extraits,
2 stables. Ordres, saturation, versions coexistantes, collecte/réessai, IPC et
transport en charge restent à mesurer/majorer selon le
[plan de couverture](../plans/2026-11-16-profil-et-admission-facade-v7.md).

Gel privé E2 : `freeze-memory-native-e2-20261116/manifest.json`, SHA-256
`170b245bd6ad9f060608f5a38ae0fa7db5d9198b721a79f1925d356777639b35`.
Il conserve l’entrée complète, les deux deltas de l’outil, les reçus rouges et
vert, ainsi que les JSONL verts archivés et leur synthèse. Le défaut access.read
est qualifié séparément dans
[le rapport de diagnostic](../../tests/results/2026-11-16-facade-retrait-lecture/README.md),
sans corriger le candidat de production.

## Relecture indépendante, 16 novembre à 18:11 UTC

L’Architecte a recoupé le gel et ses treize pièces, les raccords du registre,
les quatorze tests et les deux JSONL de 82 photos. Son avis est favorable à
**la méthode E2 dans ce runner**. Il ne valide ni l’exhaustivité du profil,
ni un majorant B1, ni un plafond local/global, ni 1 Mio, ni une intégration.
Les 61 visites opaques et toutes les phases absentes restent ouvertes.

Précision de durée de vie : la référence WAKE conservée par le profileur peut
prolonger la vie du réveil. Une allocation encore vivante après retrait d’une
racine ne doit donc pas être déclarée fuite du produit ; inversement, ce
montage ne prouve pas à lui seul la libération finale de ce bloc. Les prochains
scénarios de collecte doivent distinguer cette possession de diagnostic.
Toute phase introduisant moves, remplacements, nouveaux mutateurs ou callbacks
externes demande un nouvel audit des ancres. Le premier rouge sans JSONL reste
non auditable comme profil ; ses chiffres ne sont pas requalifiés.
