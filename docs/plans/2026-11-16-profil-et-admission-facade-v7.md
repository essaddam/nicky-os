# #174 — profil complet et modèle d’admission : deux livrables distincts

Cadrage du propriétaire du 16 novembre à 16:22 UTC, complété par les exigences
de relecture de 16:24. **Conception en cours, sans autorisation de production.**
Les maxima locaux non réservés vivent sous un maximum commun ; liste, défaut
et valeurs restent à fixer après allègement et mesure. Objectif 1 Mio pour le
premier palier, sans compatibilité actuellement acquise. Les anciennes valeurs
8→1 024 Mio et la règle produit +24 sont remplacées. Le profil produit relève
de #175/#148.

## 1. Profil mesuré avant/après

Le livrable doit comparer les vingt mêmes Demo, fixtures inchangées, avec les
mêmes cadences, topologies, workers et charges contrôlées. Il doit donner les
empreintes source/compiler/cible/binaire/options et les acteurs réellement
présents. Le diagnostic instrumenté et les binaires sans instrumentation sont
deux exécutions identifiées ; aucune soustraction tas/anonyme ne produit une
attribution exacte du reste du produit.

Les mesures existantes sont **partielles** :

| Poste / phase | Évidence actuelle | Complément indispensable |
| --- | --- | --- |
| Préparation vide | Vrai Facade::prepare, 1/2/20/32 sources, sans tâches ni courtier | Inclure contrôles d’isolement/reprise, Master/IPC et chevauchement réel ; encore non implémentés |
| Inventaires natif et Source, schéma, cache, mapping | 82 photos ; union résolue simultanée à onze secondes et phases de description/extrait | Partage/version exacts, inventaire remplacé, retrait/réapparition, historiques et temporaires simultanés |
| Capacités vides | 40 buffers, capacité × élément =330144 octets distincts du résolu | Résoudre leur vraie allocation, capacité et propriétaire ; ne pas les compter deux fois lorsqu’ils sont remplis |
| Courtier local, sans publication | Avant/après allocation progressive, 20/32 sources ; IDs ajoutés/retirés/realloc suivis | Trafic, rotations, caches de filtres, buffers, liens TCP et nonnatifs ; pas de coût nul supposé |
| Cache replay et disponibilités | Phases demandées mais non atteintes dans le relevé Demo | Scénario de resync contrôlé et borner la détention simultanée ; préserver dates/contacts et interdiction de rejouer les occurrences |
| Source attendant son schéma / source active | Parcours et tests fonctionnels existants | Même protocole de photo couvrant les deux et leur coexistence |
| Staging, permis, canaux natifs, tâches et résultats prêts | 121 handles opaques dans le parcours courant | Graphe réel attribué, ordres avant remise/après émission/au résultat prêt, avant et après collecte |
| owned_output et attente | Non intégralement attribués | File, capacité, élément acquis et sortie simultanément comptés |
| Saturation et extraits/sorties | Témoin de rétention avant validation ; photo calme insuffisante | Jeux contrôlés de saturation avec pertes/refus honnêtes et maxima simultanés ; pas de baisse des limites |
| Isolement, réessai, collecte et bootstrap | Modèle documenté uniquement | Témoins exécutés une fois les mécanismes implémentés et relus ; jamais une mesure inventée à partir de l’arrêt global courant |
| Produit sans diagnostic | Serveur complet fusionné, master+core vérifiés, 17 points anonymes sur 160 s | Profils/cibles/topologies et couverture de pics définis dans #175/#148 ; aucun maximum universel déduit |

Le profil complet couvre tous les détenteurs et phases qu’il annonce, pas tous
les catalogues possibles. Toute phase non exercée doit être majorée avec une
justification exécutable, ou rester bloquante pour cette classe. Ne pas appeler
« complet » un rapport dont seules les photos stables sont acquises.

### Protocole de cohérence et attribution

Le gel des allocations ne stabilise pas à lui seul le graphe. Le banc doit
posséder une barrière qui parque les propriétaires du graphe à un point connu,
garde leurs objets vivants et interdit les mutations visitées pendant le
parcours. Aucun verrou tenu à travers await ; aucun futur acquis abandonné pour
faire une photo. Le routeur et les transports ont leurs propres propriétaires :
leur allocation gelée ne prouve pas que leur graphe est quiescent.

Les photos incohérentes sont refusées et conservées, sans nouvelle tentative
silencieuse pour produire un chiffre favorable. Les perturbations du diagnostic
sont annoncées ; une photographie qui sérialise les allocations ne mesure pas
la latence de production. Les pics transitoires de croissance/realloc doivent
être instrumentés autrement que par une photo calme ; le ledger actuel ne voit
pas le transitoire interne de realloc, ce trou reste explicite.

À chaque instant : identités de vie des allocations, union globale dédupliquée,
coût exclusif par source, coût partagé et capacités vides. Aucun total par
addition des maxima des racines. La somme des lignes par source peut compter
plusieurs fois un bloc partagé ; elle ne remplace pas l’union globale.

La distribution finale décrit les types/longueurs, appareils, points, clés
natives/encodées, versions, valeurs et travaux simultanés. Les seuils
64/128/256/512 Kio/1 Mio, s’ils sont affichés, distinguent mesuré, majoré et
non couvert, avec marge et catalogue exacts. Aucune capacité en nombre
d’appareils n’est garantie sans hypothèses sur les données.

La fin de scénario relève avant/pendant/après destruction et collecte réelle,
y compris erreurs, ancien résultat prêt et références partagées restantes.
La part permanente d’une source isolée reste visible et facturée ; aucune
promesse de rendre toute sa place au seul isolement.

## 2. Coût d’admission exécutable et majorants

Le modèle doit convertir une opération connue en majorants contrôlés, puis
réserver **avant** copie, allocation ou mutation de version. Un pic observé ne
constitue pas un majorant. JSON.len n’est ni la taille d’un objet Rust ni la
capacité allouée d’un conteneur. Le prototype de pools A-v2 n’est pas ce modèle :
ni objets réels, ni Send/Sync, ni transport complet, ni erreur exacte bornée.

Classes à financer : stockage et métadonnées, nœuds/index, enveloppes Arc,
files et capacité conservée, version ancienne/nouvelle, encodeur et chunks,
travaux/futurs/handles/résultats, contrôles Master/IPC, chevauchements et
rétentions ajoutées aux transports/courtier. Toute classe opaque doit recevoir
un majorant lié à sa bibliothèque/cible avec validation exécutable, être
remplacée par une représentation contrôlée, ou rester bloquante. Elle ne peut
pas recevoir le coût zéro.

### Proposition de convention locale/commune, à relire

Les objets communs indépendants d’une source paient le compte commun. Une
allocation propre à une source conserve sa provenance stable, y compris si une
ancienne session ou un autre propriétaire la retient. Le partage d’un backing
ne crée ni nouvelle charge globale ni crédit ; les nouveaux handles et nœuds
paient leur propre coût. Si une identité budgétaire fiable ne peut être établie,
le modèle doit déclarer le surcompte conservateur, pas dédupliquer par contenu.

Pour chaque réservation de source, vérifier atomiquement le disponible local
et global ; une réservation commune ne vérifie que le global. La somme des
maxima locaux n’est pas réservée d’avance. Une source sous son maximum local
peut être refusée au maximum commun : la demanderesse est isolée, sans purge ni
choix rétrospectif d’un autre détenteur. Distinguer les deux causes dans la
cellule d’incident préfinancée. Cette convention de provenance n’est pas encore
une API de production ni une politique de partage validée.

Le compte commun ne se multiplie pas au changement de processus. Master et
courtier conservent leurs charges quand le core est absent ; l’ancien et le
nouveau core ne reçoivent pas gratuitement le même disponible. Les réservations
sont possédées jusqu’à libération effective. Move, Admitted, résultat prêt,
expiration ou isolement ne constituent jamais une libération.

### Portes encore ouvertes

- Majorants des représentations réelles et raccord Send/Sync.
- Résultat exact CommandError à capacité libre : conserver l’arbitrage endpoint,
  les échéances et le journal ; aucune réponse native directe ni texte tronqué.
- Budget et protocole survivant aux coupures, dont incident local inconnu du
  master avant perte du core ; frontière reprises globales/locales à arrêter.
- Collecte réelle par source, incluant tâches et I/O internes, avant relance.
- Visibilité publique sans détourner Waiting humain ; amendement si nécessaire.
- Seen, délai de deux secondes et quantum, dont travail en octets entre rendus.

## 3. Ordre de travail et gel courtier

1. Allègements privés : réserves du courtier, inventaires/version partagés,
   replay sans clone complet et textes de clés partagés ; pas de restriction
   implicite de Q/canal/QoS/limites.
2. Diff courtier figé relu favorablement en statique ; #176 est confié à un
   autre auteur en copie isolée pour la validation partagée. Aucun patch du
   courtier n’entre dans le candidat #147. Son coût après croissance et le pic
   transitoire restent non établis jusqu’aux preuves du lot. Le statut actuel
   du gel est ajouté dans un fichier voisin, sans modifier son manifeste.
3. Profil avant/après et modèle ci-dessus avec leur couverture réelle.
4. Proposition de maxima locaux et global, marges et couverture ; propriétaire
   fixe liste, défaut et valeurs, aucune promotion automatique.
5. Implémentation après revue de conception, validation complète sur target
   neuf et relecture indépendante avant clôture de #147/#174.

Gel privé courtier : `freeze-broker-lazy-v1-20261116/manifest.json`, SHA-256
`ca8ef6300690ce96c37f42467810949f366e5bfbf4bce8d3e48a79bf9740b19d`.
Diff de deux lignes : `cf7aaa7b0299b4f24a2a9e4c4d48252f4c4f68891328ce231ce1c123d5912072`.
Le dossier est hors dépôt, dans les preuves privées de #147 ; les deux reçus et
neuf tests existants y sont figés. Ces tests ne requalifient pas le composant
partagé en production.
