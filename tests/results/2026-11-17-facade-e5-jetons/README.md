# #174 — E5 à vide : exécution autorisée des jetons R/C

**Exécution bornée terminée, résultats de portée limitée soumis à relecture.**
Deux vérifications synthétiques passent dans chaque variante, puis les deux
programmes relus terminent chacun leurs deux séquences et 20 photos. Aucun
échec, restant final des cohortes suivies, retry ou modification du code.
Ces observations ne constituent ni un profil global, ni un maximum ou plafond.

## Autorisation et intégrité

Le [signal propre à ce run](autorisation.json) est l’affectation
`asg-0mwjww3uj-4c2fbea3`, message `msg-0mwjww3uk-229b3314` du chef. Il complète
la préparation relue, gel
`f9dae262a4fd060584a824fd7b6eaa3e4477b6aa93f02f64e25364c5e93ecf85` ;
le [plan préparatoire](../2026-11-16-facade-preparation-e5-jetons/execution-desactivee.json)
reste `enabled: false`. Aucun ancien plan, gel ou rapport n’a été réécrit.

Les quatre [ELF de référence](artefacts-reference.json) ont été exécutés en
série, une fois chacun : harness avant, harness après, programme avant, programme
après. Les deux programmes reçoivent seulement l’argument autorisé
`--execute-reviewed-e5-protocol`. Aucun Cargo, recompilation, `--help`, `--list`,
autre scénario ou répétition E1–E4. Le préflight ne trouvait aucun concurrent
annoncé par commands_list ni conteneur actif ; aucune tâche voisine interrompue.

Dix points de contrôle valident les SHA, tailles et modes des 7 928 fichiers
sources et des quatre exécutables 0755, avant/après les processus. Les locks
effectifs 57 623 octets, SHA `d6a28c55…`, restent ceux de la préparation. L’image,
les options et les montages sont ceux du contrôle prévu. Le [reçu intégral](execution-recu.json)
donne les argv, codes, sorties, digests et horloges d’exploitation ; la
[provenance](provenance.json) fixe image, compilateur, cible et inventaires.
Les horloges ne servent à aucune comparaison CPU/latence.

## Contrôles exécutés

| Processus | Résultat | Sorties intégrales |
| --- | --- | --- |
| Harness avant | code 0, 2 réussites, 0 échec/ignoré | [stdout](before-checks.stdout), [stderr vide](before-checks.stderr) |
| Harness après | code 0, 2 réussites, 0 échec/ignoré | [stdout](after-checks.stdout), [stderr vide](after-checks.stderr) |
| Programme avant | code 0, 232 opérations, 20 photos | [JSONL](before-protocol.stdout), [stderr vide](before-protocol.stderr) |
| Programme après | code 0, 232 opérations, 20 photos | [JSONL](after-protocol.stdout), [stderr vide](after-protocol.stderr) |

Les deux noms exacts des [vérifications synthétiques](verifications-synthetiques.json)
sont `method_checks::reused_address_is_new_lifetime` et
`method_checks::surviving_id_resize_is_visible`. Elles contrôlent le comparateur
sur des allocations synthétiques ; elles ne sont pas une mesure du produit.
Les 253 lignes de chaque programme contiennent 232 opérations, 20 photos et
une complétion. Les deux sorties de 470 991 octets sont identiques octet pour
octet. Les IDs restent locaux à chaque processus : un même numéro entre
variantes ne désigne pas une allocation commune.

Le contrôleur conservait le premier défaut et les cas non atteints, sans retry.
Aucun arrêt n’a été nécessaire : les quatre processus prévus ont été atteints.
Les contrôles des états, phases, unions et derniers détenteurs sont passés ;
aucune valeur favorable n’a été substituée à un restant.

## Objets présents et méthode

La [carte et le protocole relus](../2026-11-16-facade-preparation-e5-jetons/README.md)
restent la référence. Chaque séquence utilise R neuf et l’unique enfant C du
raccord modules, vingt identités Demo, la vraie Facade avec R, les vrais
Ingress, DriverCtx/DriverShutdown et le vrai champ Hub.owned_output avec C.
Les carriers sans superviseur et le clone C diagnostique sont des propriétaires
actifs déclarés. Aucun futur de superviseur, Actor, runtime, waiter, poll,
pilote, trafic, ordre, résultat, IPC ou reprise n’est exécuté.

Les photos sont prises sur un thread OS vérifié, sans verrou/gel à travers
une opération. Métadonnées sous PROFILER, registre numérique sans handle produit.
Les snapshots validés suivent nouveaux IDs, disparitions et tailles courantes
des survivants. L’union déduplique les naissances des fenêtres pures encore
vivantes ; les fenêtres mixtes restent séparées. Aucun layout Tokio, rôle de
bloc ou propriétaire exclusif n’est inféré de sa seule taille/adresse.

Par variante : 180 fenêtres pures et 52 mixtes. Les 166 fenêtres de clone pur
n’observent aucun appel d’allocation suivi, naissance, disparition ou resize.
Les clones retiennent néanmoins du stockage partagé déjà vivant ; leurs
headers figurent aussi dans leurs propriétaires, hors de cette attribution.
Zéro nouvelle naissance ne signifie pas zéro mémoire.

## Naissances et détentions observées

Dans chacune des deux séquences, dans chaque variante :

| Fenêtre | Nouvelles identités encore vivantes au retour | Octets |
| --- | --- | ---: |
| `CancellationToken::new` de R | une identité | 112 |
| `R.child_token` | deux identités de 112 et 32 octets | 144 |
| Union à la photo préparée | trois identités dédupliquées | 256 |

L’appel enfant peut créer du stockage lié au parent. Ses 144 octets ne sont
pas imputés exclusivement à l’enfant ; les deux tailles ne sont pas utilisées
pour nommer des champs internes. Le suivi des IDs constate ensuite qu’annuler
R libère l’identité de 32 octets issue de cet appel, tandis que les deux autres
restent vivantes. Aucun resize réel n’a été observé dans ces séquences.
Le succès du contrôle synthétique de resize ne prouve donc pas qu’un chemin
de redimensionnement réel a été exercé.

Les colonnes suivantes valent dans les deux variantes, sans addition d’instants :

| Photo | A : C annulé, R intact dans le banc sans Actor | B : R annulé, C annulé |
| --- | ---: | ---: |
| Préparation | 3 IDs / 256 o | 3 IDs / 256 o |
| Après annulation logique | 3 IDs / 256 o | 2 IDs / 224 o |
| Après drops Facade, signaux et contextes, Hub encore détenu | 3 IDs / 256 o | 2 IDs / 224 o |
| Après dernier Hub, R local et clone C diagnostique encore détenus | 3 IDs / 256 o | 2 IDs / 224 o |
| Après R local, clone C diagnostique seul | 1 ID / 112 o | 1 ID / 112 o |
| Après dernier clone C diagnostique | 0 ID / 0 o | 0 ID / 0 o |

Le [détail des phases](phases.csv) et les [mesures dérivées](mesures.json)
conservent toutes les étapes. Le drop de façade ne détruit pas les clones R
retenus dans les Ingress du Book du Hub. Les contextes retiennent aussi Hub ;
son champ owned_output conserve C. Le dernier clone C ici est ajouté au
diagnostic, et ne représente pas une rétention cachée du produit.

Dans A, les contrôles publics constatent C/son clone annulés et R non annulé.
Dans B, R et ses clones ainsi que C/son clone sont annulés. **A ne prouve aucune
isolation du serveur** : le pont produit
`C.cancel → Actor.close_admission → Ingress.stop_observations → R.cancel`
reste statique et absent de ce banc sans Actor.

## Couverture et limites

La [matrice](matrice.csv) distingue observation, attribution et non-couverture.
Le gain observé avant/après vaut zéro pour ces fenêtres vides. Les données
chargées visées par les trois allègements privés ne sont pas exercées ici.
Aucune union E3/E4/E5/#176 ou multiplication par clones/sources n’est calculée.

Les fenêtres mixtes n’ont aucune nouvelle naissance persistante observée ;
leurs libérations d’autres objets ne sont pas renommées coût de jeton. Le tas
SUT global reste un champ distinct. WAKE du profileur conserve une identité de
48 octets hors des cohortes de jetons ; ce n’est pas une fuite produit.
La disparition des IDs suivis ne prouve ni la libération globale ni celle de
tous les opaques ou allocations postérieures. Les 61 visites opaques d’E3 ne
sont pas converties en 61 allocations.

Piles, fragmentation, allocations C et pics internes/transitoires ne sont pas
couverts. Le graphe complet des jetons, davantage d’enfants, les waiters,
les tâches et les ordres acquis restent hors de ces séquences. L’outillage
interpose son allocator et ses photos ; ce n’est pas un budget de processus
réel ni une mesure de latence sans instrumentation. Aucun coût complet,
maximum chargé, majorant, seuil de 1 Mio, B1/B2, profil global, production ou
clôture #147/#174 n’est acquis. Aucune nouvelle tranche n’est enchaînée.

## Pièces et préservation

Gel distinct `freeze-memory-native-e5-run-20261117`, 31 pièces ; SHA-256 de son
`manifest.json` :
`ad57c1b9a352661841428f4593ac35f464bd20033c455a9f55c7e9b73bf98ab1`.
Il conserve signal complet/autorisation, sources exactes, quatre ELF en octets,
locks, contrôleur, argv/reçus/stdout/stderr/JSONL et intégrités, scripts et
synthèse. L’archive `e5-authorized-run-20261117-outputs.tar` contient les sorties
complètes, l’archive de préparation fournit les binaires effectivement utilisés.
Les empreintes des pièces publiques sont dans `preuves.sha256.json`, sans
référence circulaire à ce manifeste.

La [préservation](preservation.json) vérifie les fichiers partagés contrôlés et
la préparation publiée. Tous les anciens gels/rapports restent intacts, aucun
paramètre/source/binaire modifié, aucune recompilation, commit/push/stash/pull/
fetch. Contrôles documentaires anti-fuite et diff complètent la remise ; la
relecture indépendante de la méthode et des chiffres reste attendue.
