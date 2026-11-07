# La mémoire part surtout dans les descriptions et les tampons MQTT.

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

Moli · Dossier V6 · 27 octobre 2026



Deux graphes mémoire réels du worker à vingt maisons ont été capturés et analysés avec les outils Apple.
Le budget surveillé est de **1 Gio** ; le maximum RSS échantillonné atteint **528,62 Mio**, sans franchissement observé.

La seconde capture contient 1 650 718 allocations malloc pour 304,91 Mio de tailles arrondies.
Les nœuds d’arbres JSON représentent 69,69 Mio, les allocations attribuées à `String::clone`
44,43 Mio. Une autre vue des piles montre environ 76 Mio de tampons MQTT.

[Campagne de charge](../../preuves/documents/proposition/analyse/v6/charge.html) · [Dossier V6](../../preuves/documents/proposition/analyse/v6/index.html) ·
[Reçu des captures](../../preuves/documents/proposition/analyse/v6/heap-snapshot-recu.json) · [Mesures et sources](../../preuves/documents/proposition/analyse/v6/heap-snapshot-analyse.json)

<a id="budget"></a>

## 01 · Budget et méthode

1 Gio signifie 1 073 741 824 octets. Le contrôleur vérifie le RSS du seul worker toutes les 0,5 seconde et peut arrêter son groupe de processus.
Sur ce poste macOS sans Docker installé, cette garde est une **surveillance échantillonnée**, avec dépassement possible entre mesures, et non un plafond cgroup strict.
Elle n’a pas été déclenchée lors des 320 observations.

Le même binaire optimisé est lancé avec `MallocStackLogging=lite`. Les allocations passent par l’allocateur système.
`leaks --noContent --outputGraph` enregistre deux memgraphs privés, puis `heap`, `vmmap` et `malloc_history`
les analysent hors ligne. Les symboles du binaire suffisent à rattacher les allocations aux chemins Rust ; les fichiers bruts restent hors dépôt.

Le profilage a perturbé l’initialisation : incidents MQTT et redémarrages ont été observés. La première capture n’est pas un état stabilisé ;
la seconde correspond au modèle complet de 31 540 points et 31 250 retained. Les deux instants ne forment pas un test de fuite à modèle constant.
La parité des workflows du passage profilé est fausse ; les résultats fonctionnels et CPU de référence viennent des passages non instrumentés.

<a id="types"></a>

## 02 · Vue par allocations : ce qui occupe le tas

| Origine reconnue dans les piles | Capture initiale, Mio | Seconde capture, Mio | Blocs seconde capture |
| --- | --- | --- | --- |
| Nœuds BTreeMap de serde_json::Value | 82,91 | 69,69 | 107 893 |
| Allocations attribuées au symbole String::clone | 36,70 | 44,43 | 1 046 704 |
| Nœuds BTreeMap des canaux House | 11,18 | 15,38 | 4 500 |
| Nœuds BTreeMap de Sample | 6,74 | 7,44 | 11 969 |
| Autres allocations | 143,50 | 167,96 | 479 652 |

Ces lignes sont une partition des classes dérivées par l’outil, tailles malloc arrondies comprises. Elles ne sont pas des tailles logiques de textes,
et l’optimisation du compilateur peut fusionner des symboles. `String::clone` ne veut pas dire que tous ces octets sont des titres musicaux :
les identifiants, clés et métadonnées sont aussi des chaînes.

Le calcul structurel des 31 540 Sample de 32 octets donnerait seulement environ 0,96 Mio, hors index et clés.
Le POC garde les canaux et descriptions dans des conteneurs dynamiques, plusieurs représentations JSON et le modèle du Hub :
ce coût est très supérieur au seul stockage des valeurs. Les canaux température et humidité restent indépendants ; les supprimer ne serait pas l’optimisation recherchée.

**Priorité :** remplacer les copies profondes de descriptions par une vue canonique immuable ou une lecture froide, et sérialiser des structures typées
plutôt que conserver partout des arbres JSON à clés répétées. La méthode `metadata::Bank::read()` clone actuellement le JSON en mode RAM ;
`House::publications()` construit et compare aussi des versions. Les snapshots montrent ces chemins, sans prouver que toutes leurs allocations sont inutiles. Une pile indique le site d’allocation, pas le propriétaire actuel : canonique, publication en attente et temporaire peuvent se mêler.

<a id="buffers"></a>

## 03 · Vue par piles : le coût du chargement initial reste dans les buffers

| Groupe observé | Volume arrondi | Blocs | Source privée relative |
| --- | --- | --- | --- |
| Tampons de lecture du broker | ≈ 46,2 Mio | 40 | end-malloc_history.stdout:3211 |
| Tampons d’écriture MQTT des ponts | ≈ 29,4 Mio | 20 | end-malloc_history.stdout:3221 |
| Copies de payloads dans le hook du broker | ≈ 39,4 Mio | 31250 | end-malloc_history.stdout:32 |

Cette vue recoupe la précédente : **ne pas additionner les deux tableaux**. Les piles sont inclusives ;
un parent et son descendant ne représentent pas deux allocations distinctes.

Le broker lit de gros registres et descriptions au démarrage ; ses `BytesMut` grossissent. Les clients MQTT des ponts conservent eux aussi un tampon d’écriture devenu grand.
La source montre des buffers réutilisés entre paquets ; les mesures trouvent 40 gros tampons de lecture et 20 d’écriture.
Ce sont des capacités à examiner, en plus des payloads retained nécessaires.

**Piste concrète :** rendre une grosse capacité de lecture après un paquet froid, lorsque le tampon ne contient plus de fragment en attente,
et mesurer une politique analogue pour l’écriture. Il faut conserver les bornes, l’assemblage des paquets partiels et les données réellement retenues.
Le gain potentiel doit être vérifié avant/après ; environ 76 Mio de buffers observés ne garantissent pas 76 Mio de RSS libérés.

<a id="automations"></a>

## 04 · Une copie de tous les états pour les automatismes

Le chemin `remember_all` du moteur construit une mémoire précédente sur les états du Hub. Les piles lui attribuent environ 8 Mio, dont 4,76 Mio de clés et 3,08 Mio de table. Le banc ne référence pourtant que 60 entrées dans ses quarante graphes.

Une piste est de partager les identifiants et de limiter cette mémoire précédente aux dépendances nécessaires. Les canaux restent tous conservés dans le Hub. Cette optimisation doit préserver les franchissements de seuil, les transitions, les changements de graphes et la reprise après perte du bus ; elle n’est pas livrée ici.

<a id="interpretation"></a>

## 05 · Occupation, réserve et suspicion de fuite

Les tailles malloc passent de 281,02 à 304,91 Mio,
alors que leur nombre diminue de 26 774. Le modèle et les files évoluaient encore : ce changement ne démontre pas une fuite.

L’empreinte physique rapportée par vmmap passe de 425,7 à
315,9 Mio. Le RSS, cette empreinte, les tailles malloc arrondies et les octets demandés au Meter
sont des mesures distinctes. Des zones d’allocateur vides ou réservées et des pages partagées expliquent aussi une partie des écarts ; aucune soustraction unique ne les ventile précisément.

Une recherche de fuites sur la seconde capture signale **31 648 blocs, 29,80 Mio**.
Le mode conservateur produit le même signalement. Le premier groupe contient 15 grands tampons d’écriture `rumqttc / BytesMut` pour 22 986 752 octets ; l’autre racine principale vient de `remember_all`.
Ce résultat demande validation : capacité encore possédée, pointeurs encodés ou intérieurs et vraie mémoire sans propriétaire ne se distinguent pas par le RSS.
La libération après fermeture des connexions et la croissance sur une durée plus longue restent à tester avant de conclure à une fuite Rust.

- **D’abord :** réduire les copies de descriptions et mesurer le tas vivant par catégories.

- **Ensuite :** rendre les grandes capacités réseau après initialisation, sans perdre les paquets partiels.

- **Puis :** suivre un état stabilisé et la fermeture des connexions pour qualifier les blocs signalés par leaks.

- **Enfin :** comparer release, mêmes données et mêmes clients, avec le RSS, l’empreinte et les compteurs séparés.

La représentation inline des textes courts peut supprimer de petites allocations ; elle n’explique pas à elle seule les dizaines de Mio d’arbres JSON et de buffers.
Aucune optimisation de stockage n’est présentée comme déjà livrée par cette analyse.

<a id="preuves"></a>

## 06 · Preuves conservées

Les deux memgraphs font 8,54 et 8,90 Mio.
Les captures et les six analyses natives ont réussi. Les fichiers publics contiennent les totaux, empreintes des artefacts, lignes sources et limites ;
les graphes bruts et les sorties complètes restent dans leur dossier temporaire privé.

[Reçu natif](../../preuves/documents/proposition/analyse/v6/heap-snapshot-recu.json) · [Agrégats exacts et empreintes](../../preuves/documents/proposition/analyse/v6/heap-snapshot-analyse.json) ·
[Code et vérifications](../../preuves/documents/proposition/analyse/v6/charge-empreintes.json) ·
[Capture reproductible](../../../../tests/experiments/mqtt-live-probe/snapshot-load.py) ·
[Analyse reproductible](../../../../tests/experiments/mqtt-live-probe/analyze-heap-snapshot.py).

Documentation primaire : [journalisation malloc Apple](https://developer.apple.com/library/archive/documentation/Performance/Conceptual/ManagingMemory/Articles/MallocDebug.html),
[graphes mémoire et piles d’allocation](https://developer.apple.com/documentation/xcode/gathering-information-about-memory-use).
Les aides des outils installés précisent les options de cette capture. Aucune commande physique n’a été envoyée.
