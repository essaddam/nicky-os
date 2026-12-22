# Façade V7 — mesures et proposition de budget agrégé

> **Décision du propriétaire, 16 novembre 16:22 UTC.** Chaque pilote a un
> plafond **non réservé**, sous un maximum d'installation ; le stockage se prend
> au besoin. Alléger puis mesurer complètement avant de fixer liste, défaut et
> seuils ; objectif du premier palier : 1 Mio, sans garantie actuelle. L'ancienne
> liste 8→1 024 Mio, le défaut 8 et « palier + 24 Mio » ne sont plus en vigueur.
> Les chiffres anciens restent historiques. Le budget produit par profil relève
> de #175/#148. Réglage explicite, aucun relèvement automatique ; isolement de
> la demanderesse et politique de relance restent confirmés.


Proposition pour l'arbitrage B1 de #147, sans nouvelle restriction appliquée.
Les limites et les politiques encore ouvertes sont détaillées dans
[le tableau par détenteur](2026-11-16-bornes-facade-v7-arbitrage.md).

**Historique remplacé le 16 novembre à16:22 : 8 Mio agrégés, source isolée.**
La valeur est retenue, mais le dépassement doit arrêter uniquement la source
fautive. La proposition d'arrêt global ci-dessous est donc écartée. Le modèle
de charge et les frontières de cet isolement doivent être conçus et relus avant
tout code de production. Ce choix ne qualifie ni 32 Mio ni les 45 intégrations.

**Historique remplacé : palier explicite par installation, 8 Mio par défaut.**
Le plafond fixe décrit ici est remplacé par le réglage de palier ; ce rapport
conserve ses mesures et le cadrage du cas 8 Mio. Les paliers confirmés sont
8, 16, 32, 64, 128, 256, 512 et 1 024 Mio ; le budget produit cible est le
palier + 24 Mio, à mesurer et non une consommation garantie. Un plan
hors palier est refusé, sans promotion automatique. Isolement, absence de purge
et reprise bornée restent acquis ; aucun code de production n'est autorisé.

## Trois mesures distinctes

Les octets demandés à l'allocateur Rust, les allocations retenues par une racine
et les pages anonymes du cgroup ne mesurent pas la même chose. Les compteurs de
naissance indiquent où une allocation a été créée ; ils ne désignent pas son
propriétaire actuel. Les blocs partagés sont dédupliqués par identité de vie
d'allocation, jamais par contenu ni par somme de maxima pris à des instants
différents.

| Poste | Mesure acquise | Portée |
| --- | ---: | --- |
| Avant création des pilotes | 54 155 octets Rust vivants | Runtime privé debug dans l’image de contrôle ; avant les constructeurs |
| Après les vingt constructeurs Demo | 879 279 octets Rust vivants, pic 941 386 | Inclut le socle initial et la configuration ; aucun `Expected` ni double fixture |
| Allocations nées dans les constructeurs/futurs des pilotes à onze secondes | 1 066 305 octets vivants | Origine d'allocation, comprenant aussi des blocs ensuite partagés avec le Hub/façade |
| Allocations nées dans préparation, callbacks et acteur de façade à onze secondes | 1 228 123 octets vivants | Origine, pas compte exclusif des détenteurs |
| Union des blocs effectivement résolus sous les détenteurs de façade à onze secondes | 813 534 octets | Une seule photo globale des vingt sources ; couverture partielle explicite |
| Buffers vides non résolus de cette même photo | 40 buffers ; capacité × taille d'élément = 330 144 octets | Distinct du total résolu ; capacités conservées, pas de taille d'allocateur inventée |
| Autres handles non parcourus | 121 | Canaux, jetons et autres objets opaques ; pas supposés gratuits |
| Serveur complet simulé, maximum des 17 relevés anonymes | 12 423 168 octets, soit 11,848 Mio | Master + core, fusionné, un worker core, debug dans l’image de contrôle, aucun client connecté |

Les callbacks sont marqués dès l'entrée `DriverCtx` dans la copie privée pour
séparer leurs allocations de la construction préalable des arguments par le
pilote. La façade ne peut empêcher cette construction antérieure. Les objets
et valeurs des vrais Demo ainsi que leurs cadences restent inchangés.

## Détenteurs observés au même instant

Chaque ligne ci-dessous déduplique ses propres blocs ; **les lignes ne sont pas
additionnables**, car certaines racines partagent des allocations.

| Détenteur | Allocations uniques résolues | Octets demandés résolus |
| --- | ---: | ---: |
| Ingress | 20 | 9 280 |
| Inventaire natif courant | 2 810 | 230 752 |
| Historique des correspondances | 3 522 | 218 112 |
| Porte de schéma | 200 | 5 308 |
| Inbox, hors buffers vides non résolus | 20 | 1 280 |
| Inventaire de Source | 2 810 | 230 752 |
| Cache | 1 754 | 201 240 |
| Disponibilités | 144 | 16 072 |
| Spécifications et nœuds de sources | 104 | 15 994 |

L'union globale de ces identités est 813 534 octets. Les photos temporaires de
description et de lot extrait existent pour les vingt sources. Les phases de
rejeu non atteintes restent marquées **non acquises**, sans maximum nul supposé.
La détention des files `owned_output`/`owned_waiting`, des travaux actifs et des
transports n'est pas intégralement attribuée par ce parcours ; leurs bornes
restent à justifier dans B1/B2.

## Témoin avant validation

Une fixture privée séparée prépare un seul appareil et remplit la limite
existante de l'Inbox : un `Upsert` et 16 383 états. Chaque texte contient 4 000
caractères de quatre octets, dans une allocation indépendante. Aucun acteur
MQTT, ordre ou sérialiseur métier n'est lancé pour cette photo.

- Textes effectivement retenus et identifiés dans l'Inbox : **262 390 128
  octets demandés**, en 16 383 allocations.
- Tas Rust vivant global du scénario à cet instant : **267 181 208 octets**.
- Après destruction de façade, contexte et Hub : aucune allocation de texte
  producteur encore vivante ; tas vivant **1 272 689 octets**.

Le contrôle croise, dans le même instantané, les identités trouvées sous l'Inbox
avec celles du ledger global. Le payload seul représente au moins 262 128 000
octets, hors en-têtes. Ce résultat prouve la retenue avant validation actuelle ;
il ne constitue ni un essai de courtier ni une charge de maison pour #148.

## Méthode et limites

Correction de provenance du 16 novembre : les anciennes mentions « GNU » de ce
rapport sont retirées. Le gel du banc courtier identifie rustc1.99.1,
`host=aarch64-unknown-linux-musl`, image de contrôle Alpine. L’architecture
exacte et les empreintes restent liées à chaque reçu ; ces exécutions debug ne
qualifient pas l’image finale du Dockerfile ni le matériel de déploiement.

Le ledger privé délègue à `System`. Ses photos initiales sous trafic concurrent
ont été refusées : 29 incohérences, conservées dans le premier reçu. La version
suivante sérialise les opérations d'allocation pendant la photo et la visite,
puis libère ce verrou avant le JSON ou l'écriture. Cette instrumentation
perturbe l'ordonnancement ; aucune performance de production n'en est déduite.
Le graphe des callbacks est quiescent dans ce scénario à un worker ; le gel des
allocations ne serait pas à lui seul un gel de toute mutation d'une application
arbitraire.

Les seize tests de l'outil passent. Les 82 photos demandées du scénario Demo
sont cohérentes, sans nouvelle tentative ; les photos Demo précèdent Stop, et
le témoin de rétention distingue explicitement avant, rempli et après destruction.
Le profil conserve ses trous, capacités et demandes de phases non
consommées. Le registre statique, ses instantanés et sa sortie appartiennent au
profilage. La copie ajoute notamment un index de source et un adaptateur de
futur : les mesures instrumentées ne sont pas les octets exacts d'une image de
production. Le transitoire interne de `realloc`, les allocations C, la
fragmentation et les piles ne sont pas attribués par le ledger Rust.

Le serveur complet est mesuré séparément, sans cet allocateur ni capture,
depuis le Mac par lecture de `memory_stats.stats.anon` du Docker Engine. Aucun
processus de mesure n'entre dans son cgroup. Les deux processus attendus sont
vérifiés ; les 17 relevés couvrent 160 secondes, puis l'arrêt est collecté.
Les vingt Demo, les services et le seed de villa sont conservés, dont la
génération d'énergie de démonstration existante. L'assistant est construit avec
ses défauts, sans clé fournisseur ni conversation. Ce sont des pages anonymes
échantillonnées, pas un pic continu ni une qualification de l’image finale, d’une cible
de déploiement ou des topologies groupée/isolée.

## Proposition chiffrée à décider

Je propose **8 Mio agrégés pour les retenues de façade**, partagés par toutes
les sources, incluant inventaires et versions encore détenues, correspondances
historiques, valeurs, capacités, files et temporaires ajoutés par ce raccord. Aucun budget
par source multiplié par 32. Aucune purge de correspondance nécessaire ni
troncature d'inventaire. Un objet partagé ne libère son coût que lorsqu'il
quitte les détenteurs compris dans ce compte.

Cette valeur est une proposition de restriction nouvelle. Le modèle exact de
charge des conteneurs et des objets opaques doit être borné et relu avant code :
les seules tailles JSON ou longueurs de chaînes ne constituent pas ce compte.
Les réservations doivent précéder copie et rétention, suivre les déplacements
sans créer un nouveau crédit et couvrir les temporaires bornés. Le scénario
ci-dessus doit alors montrer le refus visible avant la retenue excessive.

Pour cadrer la marge, sans soustraire du cgroup une façade déjà comprise dans
sa mesure, on peut réserver **en plus** du maximum nominal observé l'enveloppe
complète de 8 Mio, temporaires compris :

`12 423 168 + 8 388 608 = 20 811 776 octets`.

Il reste ainsi **12 742 656 octets, soit 12,152 Mio**, sous 32 Mio dans ce
cadrage nominal volontairement conservateur. Ce calcul n'est pas une preuve
du maximum du produit : les autres topologies, les allocations préalables du
pilote, les scénarios de renouvellement/rejeu et le reste non attribué doivent
encore être vérifiés. Le budget physique du processus reste celui du produit.

Débordement initialement proposé, **écarté par le propriétaire** : rejet atomique de la nouvelle rétention, conservation de
l'inventaire et des identités précédents jusqu'à l'arrêt, incident visible puis
Stop global existant. Aucun nouveau permis émis, aucun travail acquis abandonné.
Les issues et les échéances d'origine étaient conservées dans cette proposition.
Le comportement retenu est l'isolement de la source, avec ses frontières encore
à concevoir ; aucun arrêt global n'est autorisé par défaut pour ce dépassement.

Compatibilité des 45 intégrations réelles avec ce nouveau plafond : **non
mesurée**. Les vingt Demo ne les remplacent pas. Les autres politiques B2
(`Seen`, épisode de refus, quantum et opérations synchrones bornées) restent
également à cadrer ; ce document n'autorise leur modification.

## Reçus conservés

- `memory-demo-baseline-d-20261116-1794835506132088000` : code 0.
- `memory-demo-profile-d-20261116-1794835722536957000` : code 1, photos refusées.
- `memory-freeze-build-d2-20261116-1794837691691127000` : code 0, seize tests.
- `memory-demo-profile-freeze-d2-20261116-1794838518378740000` : code 0.
- `memory-retained-input-d2-20261116-1794838691615158000` : code 0.
- `server-full-memory-d1-20261116-1794837112127418000` : code 1, démarrage interrompu.
- `server-full-memory-d2-20261116-1794838283724388000` : code 0, dix-sept relevés et collecte.

Les archives de sources, deltas privés, empreintes binaires et sorties complètes
restent associés à ces reçus. Aucun budget de production n'a été appliqué.
