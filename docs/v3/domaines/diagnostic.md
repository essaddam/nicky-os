# Voir ce qui ralentit et ce que les mesures prouvent

Le diagnostic distingue l’appareil, le module et le processus. Vous pouvez ainsi comprendre une panne locale sans conclure que toute la maison est lente ou indisponible.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

La supervision actuelle capture les paniques ordinaires des pilotes, marque leurs appareils hors ligne et relance avec recul progressif. Elle ne préempte pas un calcul bloquant et ne protège pas contre toutes les fautes du processus. Les threads dédiés, la surveillance des briques métier et le courtier contrôlé décrivent les protections supplémentaires de la cible.

Le monitoring projeté sépare santé des équipements, activité des modules et coût du processus. Les limites de messages et d’octets s’appliquent ensemble ; les plafonds ne réservent pas automatiquement de mémoire. Une brique inactive reste dormante. Mémoire allouée, mémoire anonyme et mémoire totale du processus mesurent des objets différents.

## Fonctionnement

Lorsqu’une file sature, l’admission refuse ou signale une perte visible. Une mesure remplaçable peut être fusionnée, mais une transition significative ou une occurrence conserve son identité et son ordre. Le consommateur critique se réconcilie après un trou ; un instantané final ne prouve pas toutes les transitions intermédiaires.

Pour évaluer un changement, vous rattachez les chiffres au banc, à la date, au matériel et au scénario mesurés. Les prototypes montrent l’intérêt d’un mécanisme sans prouver son coût dans le produit assemblé. Les budgets existants restent la référence ; cette revue ne transforme pas une projection en nouvelle mesure ni en garantie matérielle.

## Parcours

1. Identifier le niveau réellement en défaut
2. Observer files, latences et mémoire
3. Rendre refus et pertes visibles
4. Comparer aux preuves et budgets existants

## Exemple

Une panique peut être récupérée, mais un calcul qui ne rend pas la main demande une autre protection. La cible le sépare du cœur ; le diagnostic doit encore signaler que ce module ne répond plus.

## Mesurer la maison, le processus et le module sans les perturber

La proposition de monitoring distingue trois questions : la machine est-elle saturée, quel processus consomme, et quelle part revient à un module ? Le dépôt expose déjà des statistiques et des sondes d’équipement, mais pas l’observatoire ni les mesures par module imaginés ici. Les estimations et les mesures exactes doivent rester reconnaissables à l’écran.

<a id="runtime-observatoire"></a>

### Le monitoring proposé part des compteurs du noyau

**Repère `runtime-observatoire` · Cible proposée.**

Proposition du 23 octobre, explicitement sans modification de code.

La machine serait lue dans /proc et /sys, le processus dans /proc/<pid>, et le module selon sa place. L’observatoire calculerait CPU, débits et tendances par différence de compteurs monotones, sans demander au module de se mesurer lui-même.

L’équipement fournit CPU, mémoire disponible, températures, réseau, puis pression, écritures et bridage si disponibles. Le processus fournit mémoire anonyme, pages partagées, descripteurs, disque et sorties.

Le relevé serait chaque minute, accéléré à 10 s seulement quand la page Système est regardée. Une lecture smaps_rollup plus coûteuse n’aurait lieu que toutes les cinq minutes.

Le dépôt lit aujourd’hui VmRSS, qui comprend des pages de fichier ; il ne faut pas appeler ce chiffre le respect du budget anonyme du cgroup.

**Suite et conséquences.** D8 prévoyait TaskMonitor ; monitoring propose un observatoire plus large, sans confondre son rôle avec celui du superviseur.

**Limites.**

- Les accès /proc ont été vérifiés par l’auteur dans un conteneur, pas sur le Pi de destination.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/monitoring.md:146](<../preuves/code/docs/proposition/monitoring.md.html#L146>) Inventaire de l’existant et mesures absentes.
- [docs/proposition/monitoring.md:265](<../preuves/code/docs/proposition/monitoring.md.html#L265>) Mesure des processus et restrictions cgroups.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/stats.rs:14](<../preuves/code/crates/moli-runtime/src/stats.rs.html#L14>) rss_bytes lit VmRSS.
- [crates/moli-api/src/system.rs:92](<../preuves/code/crates/moli-api/src/system.rs.html#L92>) Réponse actuelle : stats, drivers, bricks et perf.

<a id="runtime-cpu-module"></a>

### Le CPU propre du module exige une identité d’exécution

**Repère `runtime-cpu-module` · Cible proposée.**

Dépend du thread dédié ; TaskMonitor serait une approximation intermédiaire.

Avec un runtime partagé, le noyau mesure ses workers et ne sait pas attribuer le CPU à chaque pilote. Un thread dédié permettrait de lire son temps noyau et les réveils du runtime, tout en séparant le coût induit dans le hub ou le courtier.

Le kit note le tid du thread puis l’observatoire lit schedstat sans réveiller le pilote. Les compteurs du runtime permettent de vérifier l’objectif zéro réveil quand il n’a rien à faire.

Avant cette séparation, les temps de poll peuvent être instrumentés mais comptent aussi une attente bloquante ou une déscheduling système ; ils ne sont pas du CPU exact.

Un module bavard fait travailler d’autres composants. L’écran doit présenter messages × coût unitaire comme estimation induite, séparée du CPU réellement passé sur son propre thread.

**Suite et conséquences.** D8 n’a pas été livré selon l’étude et la recherche de dépendances ; monitoring prend appui sur le futur thread de V7.

**Limites.**

- Le coût CPU d’éventuelles tâches auxiliaires hors thread ne devient pas automatiquement attribuable au module.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/monitoring.md:311](<../preuves/code/docs/proposition/monitoring.md.html#L311>) CPU par thread, métriques Tokio et coût induit.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/supervisor.rs:31](<../preuves/code/crates/moli-runtime/src/supervisor.rs.html#L31>) Les pilotes utilisent encore le runtime partagé.

<a id="runtime-memoire-module"></a>

### La mémoire partagée n’a pas un propriétaire mesurable par simple soustraction

**Repère `runtime-memoire-module` · Arbitrage éditorial de la revue.**

Cible arrêtée : mémoire connue du kit et part non attribuée en production ; étiquette seulement dans un binaire de mesure séparé.

Une allocation créée par un module peut être gardée puis libérée par le courtier. Un compteur par thread se trompe alors sur la mémoire vivante ; la proposition distingue mémoire tenue par le kit, mémoire étiquetée et mesure de processus isolé.

Toujours : additionner files, voies et caches connus, annoncer « estimée », puis montrer la part totale qui n’est pas expliquée. Une hausse persistante guide une investigation sans accuser arbitrairement un module.

Le binaire de mesure est construit avec une étiquette d’allocation ; celle-ci n’est jamais activée en marche sur des blocs antérieurs. Sa crate isolée et auditée porte l’exception unsafe ; le binaire de production garde unsafe_code=forbid sans exception. Les comptes suivent le groupe d’allocation, quel que soit le thread de libération.

À la demande : relancer isolé et lire Pss_Anon ; ce chiffre mesure alors son processus, y compris sa structure propre, pas exactement ce qu’il coûterait dans le cœur partagé.

**Suite et conséquences.** V7 garde mallocng ; monitoring écarte l’allocateur alternatif et propose l’étiquette en binaire de mesure, avec exception dédiée ou dépendance.

**Limites.**

- La somme des étiquettes suit les allocations ; elle ne couvre pas automatiquement piles, fragmentation, runtime et toutes les pages anonymes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/monitoring.md:346](<../preuves/code/docs/proposition/monitoring.md.html#L346>) Options de mémoire partagée et limites de propriété.
- [docs/proposition/monitoring.md:382](<../preuves/code/docs/proposition/monitoring.md.html#L382>) Exception unsafe et esquisse de l’étiquette.
- [docs/proposition/monitoring.md:735](<../preuves/code/docs/proposition/monitoring.md.html#L735>) Arbitrages encore ouverts.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [Cargo.toml:110](<../preuves/code/Cargo.toml.html#L110>) unsafe_code=forbid dans le workspace actuel.

<a id="runtime-messages-alertes"></a>

### Compter les rafales et grouper les alertes techniques

**Repère `runtime-messages-alertes` · Cible proposée.**

Courbes, alertes et budgets par module proposés ; seuils fixés dans la synthèse.

Le courtier compterait les connexions isolées et le kit compterait les modules internes qui partagent un lien. En plus du débit, l’observatoire garderait la plus forte rafale sur 100 ms, car une pointe instantanée peut remplir le bus malgré une moyenne faible.

Les totaux de messages, octets, erreurs, connexions et issues ne font que monter ; les courbes dérivent des différences. Toute perte chiffrée déclenche une alerte dès la première.

Le fin reste en mémoire 24 h et les agrégats de 15 min rejoignent diagnostic sept jours, sans archive : environ 342 Kio de courbes pour 40 modules et 23 040 lignes par jour selon le calcul proposé.

Les incidents sont groupés pour l’astreinte propriétaire par notice ; Telegram n’est utilisé qu’après activation explicite de ce canal par le propriétaire. Pendant les heures calmes, les alertes ordinaires attendent ; perte de messages critique, alarme, serrure ou détecteur de fumée restent immédiats pour l’astreinte, sans diffusion aux invités ni à la famille entière.

Seuils de synthèse : trois relances en dix minutes, CPU ou mémoire au-dessus du budget pendant quinze minutes, mémoire à deux fois le budget pour retrait du cœur, pression avg60 supérieure à 20 % pendant cinq minutes, mémoire disponible sous 15 %, toute perte de flux critique et toute saturation de file. Les budgets par module sont déclarés dans le paquet, puis ajustés par acceptation humaine des mesures après sept jours.

**Suite et conséquences.** V4 établit la profondeur de rafale ; V7 demande des compteurs et signaux fiables ; monitoring leur donne courbes et règles opérationnelles.

**Limites.**

- L’estimation de coût 0,015 % CPU sur Pi n’est pas une mesure ; M1–M6 doivent la qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/monitoring.md:404](<../preuves/code/docs/proposition/monitoring.md.html#L404>) Comptage courtier/kit et rafale sur 100 ms.
- [docs/proposition/monitoring.md:465](<../preuves/code/docs/proposition/monitoring.md.html#L465>) Budget des relevés et courbes.
- [docs/proposition/monitoring.md:522](<../preuves/code/docs/proposition/monitoring.md.html#L522>) Alertes techniques et seuils de départ.

<a id="runtime-placement"></a>

### Changer la place d’un module : arrêt puis départ, jamais deux écrivains

**Repère `runtime-placement` · Arbitrage éditorial de la revue.**

Cible de synthèse : autorisation d’essai puis sept jours isolé et promotion humaine ; retour isolé sur incident, livraison non démontrée.

La cible exécute une nouvelle version dans un processus limité après autorisation humaine d’essai ; elle peut rejoindre le cœur après sept jours sans incident et respect du budget, avec un PIN. Le changement de place retient les ordres, termine l’instance ancienne puis démarre la nouvelle, sans double écrivain.

Le hub marque « en bascule », conserve les échéances des commandes et suspend le défaut de silence pendant au plus 10 s. L’ancien finit l’ordre en vol en une seconde, sinon son résultat devient incertain.

Après vidage de ses sorties, l’instance rend au plus 4 Kio sans secret, s’arrête complètement puis la nouvelle démarre et relit son coffre. Le hub libère seulement les commandes encore valables.

La nouvelle instance doit être prête avant trente secondes, sinon le gardien l’arrête complètement et relance la précédente dans son ancienne place. Le changement attend la vidange de la rafale d’entrée ; aucune instance nouvelle ne prend le droit d’agir avant l’arrêt confirmé de l’ancienne. Entrer dans le cœur exige un PIN ; les conditions de retrait automatique sont fixées ci-dessous.

Paramètres retenus dans la synthèse : sept jours isolé sans incident, passage dans le cœur uniquement sur PIN, nouvelle version remise en observation ; retour isolé après trois relances en dix minutes ou dépassement de deux fois le budget. L’indisponibilité est déclarée si la bascule dépasse dix secondes, et le retour automatique est tenté à trente secondes sans instance prête.

**Suite et conséquences.** V7 fournit thread/processus ; monitoring ajoute sept jours d’observation, budgets, changement à chaud et gardien comme parent des processus.

**Limites.**

- Sept jours sans incident ne démontrent pas une absence de faute mémoire ; l’essai de bascule doit vérifier droits, échéances, arrêt de l’ancienne instance et retour automatique.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/monitoring.md:565](<../preuves/code/docs/proposition/monitoring.md.html#L565>) Règle de placement et exclusions des passerelles partagées.
- [docs/proposition/monitoring.md:609](<../preuves/code/docs/proposition/monitoring.md.html#L609>) Protocole Retenir, Finir, Passer, Lancer, Reprendre.
- [docs/proposition/monitoring.md:686](<../preuves/code/docs/proposition/monitoring.md.html#L686>) Repli en 30 s et absence de chevauchement.

## La réactivité, la mémoire et les budgets qui encadrent la cible

Les études chiffrent plusieurs périmètres différents : un algorithme, un état vif, un courtier ou un scénario de reprise. Le budget de livraison s’applique au cœur complet en conditions réelles. Les gains de représentation sont prometteurs, mais leur lecture exige de conserver la charge, l’allocateur et les postes exclus de chaque banc.

<a id="runtime-budgets"></a>

### Le budget porte sur la mémoire anonyme et le repos réel

**Repère `runtime-budgets` · Documenté comme livré au 24 octobre.**

Règle de projet explicite ; pas une certification du dernier binaire.

Le budget est de 32 Mio de mémoire anonyme, 0,5 % de CPU au repos, 40 Mo d’image, 25 ms au p95 des listes et 5 ms pour la santé. La définition du repos exclut les écrans connectés, et le plafond du conteneur reste 128 Mio.

La comparaison de livraison utilise la même mémoire anonyme du cgroup pour Moli et son étalon ; RSS et cache de fichiers sont distingués.

Un relevé CPU couvre 30 s ; les mesures en usage restent annotées sans être jugées contre le repos. Une dégradation de plus de 20 % doit être expliquée ou corrigée.

Les historiques de début octobre illustrent des erreurs de mesure réelles : caméra restée ouverte, hôte chargé ou cache de fichiers variable. Ils ne décrivent pas automatiquement l’état de fin octobre.

**Suite et conséquences.** Le budget d’image passe de 25 à 40 Mo le 17 octobre pour D13 ; le budget mémoire reste 32 Mio.

**Limites.**

- Le script hôte et les mesures récentes d’une installation ne sont pas dans le dépôt.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/PERFORMANCE.md:3](<../preuves/code/docs/PERFORMANCE.md.html#L3>) Mesure par script hôte externe et alerte de régression.
- [docs/PERFORMANCE.md:14](<../preuves/code/docs/PERFORMANCE.md.html#L14>) Budgets et définition de chaque grandeur.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/system.rs:94](<../preuves/code/crates/moli-api/src/system.rs.html#L94>) Le système expose stats et historique perf ; il ne réalise pas cette comparaison lui-même.

<a id="runtime-perimetre-memoire"></a>

### 11,8 Mio décrit un prototype optimisé, pas le produit complet

**Repère `runtime-perimetre-memoire` · Qualification restante.**

Résultat de banc V6/V7 ; intégration et marge à mesurer.

Le prototype V7 optimisé prend 6,5 Mio à ×1, 11,8 Mio à ×3 et 27 Mio à ×10 pour son périmètre. Le tableau exclut pilotes, bases, connexions d’écrans et historique en mémoire : ces chiffres ne suffisent donc pas à conclure que le cœur livré tient son budget.

La charge de base représente 496 appareils, 2 264 valeurs et 400 automatismes ; le nombre d’automatismes est une hypothèse de banc, pas le compte réel actif des deux installations agrégées.

La représentation naïve atteint 46,7 Mio à ×3, et les sujets uniques de demande font croître les caches. Les gains dépendent donc du format compact, des sujets stables et de l’absence de retenus.

Le total final doit ajouter les modules, HTTP, bases, courbes et tampons, puis être mesuré dans le cgroup réel. ×10 peut tenir dans 128 Mio sans tenir dans 32 Mio.

**Suite et conséquences.** V4 estimait 6,3 Mio pour l’état vif avec des tâches permanentes ; V5 corrige à 3,7 Mio avec voies paresseuses ; V6/V7 ajoutent le courtier et détaillent un autre périmètre.

**Limites.**

- Ne pas additionner directement des sous-totaux de versions qui comptent des objets différents.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1768](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1768>) Charge de référence, hypothèses et nombres.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1878](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1878>) Périmètre exact et mesure du prototype.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1918](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1918>) Postes exclus à ajouter.

<a id="runtime-colonnes"></a>

### Compacter les identités et les valeurs diminue les copies

**Repère `runtime-colonnes` · Historique.**

Représentation prototypée ; portage du hub restant à faire.

Contrat regroupé dans [donnees-adresse](valeurs.md#donnees-adresse). Les formulations antérieures restent dans les pièces de provenance.

**Suite et conséquences.** Un seul contrat consolidé fait référence pour ce mécanisme.

**Limites.**

- Les sous-nanosecondes sont un microbanc d’accès par index, pas une latence bout en bout de commande.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1790](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1790>) Format vif de 40 o et santé de 20 o.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1928](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1928>) Optimisations ordonnées par gain et effort.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:2443](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2443>) Modèle courant encore rangé dans les maps d’états et Sample.

<a id="runtime-cout-mqtt"></a>

### MQTT ajoute du travail ; il ne résout pas la réactivité à lui seul

**Repère `runtime-cout-mqtt` · Qualification restante.**

Mesures disponibles, justification architecturale distincte de la performance.

Le passage local par le courtier coûte environ 26 µs de médiane dans le banc, contre environ 10 µs pour le bus actuel. Le choix central répond surtout à l’unification des modules et à leur déplacement en processus, en acceptant sérialisation et sauts supplémentaires.

Une observation passe au moins par in/ puis val/ ; une demande traverse req/, cmd/ et res/. Il faut compter aussi les livraisons aux abonnés, pas seulement les publications.

Le banc mesure 3,3 µs de CPU du routeur par message à forte charge, et des ACL de quelques dizaines à une centaine de nanosecondes. Le coût au faible débit ne se déduit pas exactement du coût à 50 000/s.

Le trafic moyen de la maison reste faible ; le modèle Pi à la pointe est une estimation. La validation doit chercher les pics et la contention, même si la moyenne paraît invisible.

**Suite et conséquences.** V5 juge MQTT inutile pour gagner de la réactivité ; V6/V7 l’adoptent pour d’autres bénéfices en gardant ce constat.

**Limites.**

- Les coûts de TLS, du réseau réel et du matériel Pi ne sont pas mesurés dans ces chiffres.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:149](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L149>) Bénéfices et prix du centre MQTT.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1997](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1997>) Mesures CPU, latence et extrapolation Pi.

<a id="runtime-ecrans"></a>

### WebSocket est choisi pour unifier les échanges

**Repère `runtime-ecrans` · Cible proposée.**

Module et protocole esquissés ; SSE actuel conservé pendant migration.

La cible donne à chaque écran une connexion WebSocket pour l’état, le direct, les issues d’ordres et les courbes. Le choix unifie les échanges et l’annulation des demandes ; il ne suppose pas une économie indispensable par rapport au SSE actuel.

Un abonné global au courtier filtre selon chaque écran, garde les plafonds 8 par appelant et 64 au total, puis envoie l’état initial en blocs.

Chaque file d’écran est bornée ; en retard, l’écran reçoit une resynchronisation. Le direct passe avant les blocs d’historique et un seul bloc de 64 Kio peut être en vol.

Le réglage des tampons compte davantage que l’étiquette du protocole : le banc passe d’environ 138 Kio par WebSocket par défaut à 11 Kio réglée ; une grande trame peut laisser un tampon gonflé.

**Suite et conséquences.** V5 mesure SSE/REST et WebSocket ; V6 décide le module ; V7 reprend les chiffres et les droits des invités.

**Limites.**

- Banc serveur sans TLS ni parcours réel vers téléphone ; le palier de 1 000 WebSocket par défaut a atteint l’OOM du cgroup du banc.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:2395](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2395>) Rôle, droits et protocole du module WebSocket.
- [docs/proposition/isolation-reactivite-runtime-v7.md:2450](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2450>) Bornes de trames et mémoire des tampons.
- [docs/proposition/isolation-reactivite-runtime-v7.md:2542](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2542>) Coût des connexions mesuré.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/sse.rs:103](<../preuves/code/crates/moli-api/src/sse.rs.html#L103>) Le flux SSE actuel sert encore instantané puis événements filtrés.

<a id="runtime-stockage"></a>

### La RAM sert les décisions ; les courbes restent bornées hors MQTT

**Repère `runtime-stockage` · Arbitrage éditorial de la revue.**

Cible arrêtée : état vif unique, copie compacte des points observés, récent et archive durables ; reprise des exécutions par file/relais/pairs sans journal disque.

Le noyau vif fournit les conditions et les agrégats, avec une copie compacte des seuls points lus par le moteur. Les courbes restent dans le stockage récent et l’archive, servies en 2 000 points maximum par API ou blocs WebSocket ; aucun historique intégral permanent en RAM ni série géante sur MQTT n’est requis.

Le hub possède l’état vif et son unique rédacteur ; le moteur conserve seulement les valeurs nécessaires à ses règles. Les anciens profils 24 h, sept jours et trente jours en RAM restent des comparaisons historiques de coût, pas trois architectures concurrentes de la cible.

La durabilité de l’historique et de l’énergie suit leur propriétaire et l’export D13 ; le journal d’audit reste distinct et durable. La reprise des dossiers et exécutions passe par file/relais du gardien et copie vers les pairs, sans journal disque de ces dossiers ou exécutions.

L’instantané complet est écrit toutes les heures avec un pair à jour ; sans pair à jour, toutes les quinze minutes. L’arrêt prévu et l’avant-mise-à-jour imposent aussi un instantané. Seul le contenu nécessaire à la reprise entre dans le relais ; aucune mémoire de courbes intégrales n’est réintroduite comme prérequis.

Les rapports présents comparent environ 3,10 Go/j pour le chemin D13 simulé à 0,22–0,26 Go/j pour les opérations compactes. SQLite remplace Turso dans ce banc et synchronous=OFF exclut une preuve fsync : ces résultats ne modifient pas le contrat durable sans qualification du chemin réellement porté.

**Suite et conséquences.** V3 structure les étages ; V5 les recoupe avec les transports ; V7 les conserve ; la proposition restart plus récente retire ensuite le journal local de reprise en faveur des pairs et d’un relais.

**Limites.**

- Les tailles Parquet et gains d’écriture restent des preuves de leurs bancs et de leurs valeurs synthétiques ; les mesures du stockage intégré, du support réel et du budget global restent à produire.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:2098](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2098>) Étages et journal de reprise proposés.
- [docs/proposition/isolation-reactivite-runtime-v7.md:2207](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2207>) Historique borné et gros messages.
- [docs/reports/mesure-ecritures-2026-10-21T114647Z.md:33](<../preuves/code/docs/reports/mesure-ecritures-2026-10-21T114647Z.md.html#L33>) Méthode SQLite et mesure des octets.
- [docs/reports/formes-parquet-2026-10-21T200551Z.md:22](<../preuves/code/docs/reports/formes-parquet-2026-10-21T200551Z.md.html#L22>) Valeurs synthétiques et formes comparées.

## Ce que le runtime protège déjà, et ce qui reste exposé

Aujourd’hui, un hub en mémoire reçoit les valeurs des pilotes et distribue leurs événements sur un bus borné. Il valide les commandes et applique la garde avant de les remettre au pilote. La supervision contient les paniques ordinaires, mais les propositions demandent des cloisons supplémentaires pour les blocages, les pannes des briques et les fautes de processus.

<a id="runtime-panic"></a>

### Une panique de pilote est capturée et relancée

**Repère `runtime-panic` · Documenté comme livré au 24 octobre.**

Contrat existant D1, vérifié dans le superviseur actuel.

Un pilote qui retourne une erreur, s’arrête sans raison ou panique ne fait pas sortir la boucle de supervision. Le superviseur vide ses commandes en attente, marque ses appareils hors ligne, publie le motif puis relance avec une attente croissante.

Le pilote est enregistré une seule fois ; le même contexte de commandes survit aux essais suivants. Cela évite de changer de file à chaque reprise.

L’attente commence à 1 s, double jusqu’à 60 s et revient à 1 s après 60 s de fonctionnement. Une annulation arrête la boucle et publie stopped.

Cette protection utilise catch_unwind : elle intercepte une panique qui déroule la pile, pas un abort ou un blocage sans suspension.

**Suite et conséquences.** V1 établit cette protection par E1 ; V2 à V7 la conservent comme socle du futur isolement.

**Limites.**

- Les délais et le taux de réussite E1 sont ceux du banc, pas une mesure récente de production.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime.md:57](<../preuves/code/docs/proposition/isolation-reactivite-runtime.md.html#L57>) Protection initiale et expérience E1.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/supervisor.rs:16](<../preuves/code/crates/moli-runtime/src/supervisor.rs.html#L16>) Bornes 1–60 s et seuil de bonne santé.
- [crates/moli-runtime/src/supervisor.rs:31](<../preuves/code/crates/moli-runtime/src/supervisor.rs.html#L31>) Tâche Tokio, capture, drain, hors ligne et publication du backoff.

<a id="runtime-runtime-partage"></a>

### Deux tâches bloquantes peuvent encore retenir le cœur

**Repère `runtime-runtime-partage` · Raccordement partiel.**

Panique isolée livrée ; isolement par thread recommandé, non livré.

Les pilotes sont lancés par tokio::spawn sur le runtime de service partagé. Un timeout ne peut pas interrompre un calcul qui ne rend jamais la main : les bancs V1 puis V4 montrent pourquoi deux workers occupés suffisent à retarder toute la maison.

Au départ, le service construit un runtime multithread ; la configuration propose deux workers par défaut. La supervision n’ajoute aucun thread dédié.

Le banc Linux V4 injecte deux pilotes bloquants : médiane des ordres 202 ms, et minuterie de 10 ms retardée jusqu’à 405 ms. Six pilotes sur des threads distincts laissent le cœur répondre bien plus vite.

La proposition garde le superviseur mais déplace chaque run sur un runtime current_thread propre au pilote ; les calculs lourds et décodeurs hostiles restent à borner.

**Suite et conséquences.** V1 recommandait notamment spawn_blocking et un détecteur ; V2 choisit les threads, V4 confirme leur intérêt en Linux musl, V7 reprend cette couche.

**Limites.**

- Le conteneur du banc tourne sur un Mac arm64 ; aucune durée physique sur Pi Zero 2 W n’est démontrée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v4.md:77](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v4.md.html#L77>) Comparaison Linux/Mac et blocages partagés.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1449](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1449>) Rôle du thread dédié et maintien des tâches du hub sur le cœur.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/supervisor.rs:31](<../preuves/code/crates/moli-runtime/src/supervisor.rs.html#L31>) Lancement partagé toujours présent.
- [crates/moli-os/src/main.rs:355](<../preuves/code/crates/moli-os/src/main.rs.html#L355>) Construction du runtime de service.
- [crates/moli-os/src/config.rs:179](<../preuves/code/crates/moli-os/src/config.rs.html#L179>) Deux workers par défaut.

<a id="runtime-admission"></a>

### La file bornée et le permis d’émission existent déjà

**Repère `runtime-admission` · Documenté comme livré au 24 octobre.**

Garanties du cœur livrées ; leur application complète reste à vérifier pilote par pilote.

Le hub refuse immédiatement une file pleine et porte une échéance de cinq secondes dans chaque commande. Le pilote dispose d’un permis qui revérifie la présence de l’appelant, l’autorisation vivante et le délai juste avant de transmettre au transport.

Après validation et garde, le hub crée une réponse oneshot et utilise try_send vers la file du pilote, limitée à 64. Une saturation rend Busy ; une file fermée rend DriverUnavailable.

La prise de l’ordre et son abandon sont arbitrés atomiquement. Un appelant qui part après la prise marque l’ordre LEFT ; le contrôle de wanted doit alors empêcher une émission encore évitable.

begin_send doit être adjacent à la remise au transport, sans await entre les deux. Cette frontière donne un sens à « non envoyé » ; elle ne peut pas annuler un effet déjà émis.

**Suite et conséquences.** V1 identifie neuf usages incomplets ; le crible V7 en rapporte dix-sept parmi vingt-sept pilotes qui émettent. Le mécanisme commun existe, sa généralisation est proposée.

**Limites.**

- Un helper disponible ne prouve pas que chaque pilote le consulte au bon moment.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:3766](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3766>) Corrections de portage, dont revérification avant émission.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:64](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L64>) File de 64 commandes.
- [crates/moli-runtime/src/hub.rs:1813](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L1813>) Échéance, try_send et refus explicites.
- [crates/moli-runtime/src/driver.rs:121](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L121>) wanted et begin_send.
- [crates/moli-runtime/src/driver.rs:157](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L157>) Contrôles de délai, appelant et permis.

<a id="runtime-bus-sse"></a>

### Un consommateur lent ne bloque pas les autres

**Repère `runtime-bus-sse` · Documenté comme livré au 24 octobre.**

Diffusion bornée et reprise SSE actuelles vérifiées.

Le hub utilise toujours un broadcast dont la capacité par défaut est de 1 024 événements. Le flux SSE commence par un instantané et, s’il prend du retard, renvoie un nouvel instantané plutôt que ralentir les producteurs.

Le pilote met à jour le modèle en mémoire ; seuls les changements ordinaires créent un événement State. Les occurrences suivent un chemin distinct pour préserver les appuis répétés.

Chaque écran possède son récepteur. En cas de Lagged, le serveur filtre puis ressert l’état autorisé : une vue invitée reste limitée à ses pièces.

Ce comportement restaure l’état visible ; il ne reconstitue pas toutes les transitions intermédiaires d’un moteur d’automatismes.

**Suite et conséquences.** V1 E5 mesure l’absence de blocage des abonnés rapides ; V5 compare SSE et WebSocket ; V7 propose une migration progressive, sans prétendre que SSE interroge périodiquement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime.md:326](<../preuves/code/docs/proposition/isolation-reactivite-runtime.md.html#L326>) Chemin actuel et expérience de consommateur lent.
- [docs/proposition/isolation-reactivite-runtime-v7.md:2397](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2397>) SSE et REST actuels comparés au module WebSocket proposé.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:121](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L121>) Capacité par défaut du broadcast.
- [crates/moli-runtime/src/hub.rs:2443](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2443>) Émission State seulement si changement.
- [crates/moli-api/src/sse.rs:103](<../preuves/code/crates/moli-api/src/sse.rs.html#L103>) Instantané initial et filtrage.
- [crates/moli-api/src/sse.rs:128](<../preuves/code/crates/moli-api/src/sse.rs.html#L128>) Instantané de reprise sur Lagged.

<a id="runtime-briques"></a>

### Les tâches métier demandent une surveillance propre

**Repère `runtime-briques` · Cible proposée.**

Cible arrêtée : surveillance active de toutes les tâches métier ; relance des seules briques reconstructibles, verrou d’activation sinon.

La cible surveille activement les tâches métier, au-delà de la protection actuelle des pilotes. Toute sortie inattendue devient un défaut visible ; seules les briques capables de reconstruire un état cohérent sont relancées, les autres verrouillent les activations qui dépendent d’elles.

Une sentinelle consomme les fins des tâches pendant le service. À chaque sortie inattendue, elle inscrit un événement d’audit, publie la cause et dégrade la santé avant toute tentative de reprise.

Une brique déclarée reconstructible repart avec un backoff de 1 s doublé jusqu’à 60 s : réabonnement, restauration cohérente puis rattrapage précèdent sa remise en service. Une brique non reconstructible ferme l’admission de ses fonctions dépendantes jusqu’à une réparation authentifiée ; elle ne redémarre jamais aveuglément.

Les fonctions indépendantes continuent. Une incohérence de sécurité, droits, coffre ou identité active interdit toute activation physique et limite le service au diagnostic authentifié. Les handles actuellement attendus à l’arrêt restent un constat d’existant, distinct de cette surveillance cible.

**Suite et conséquences.** La sentinelle de V1 reste une protection transversale dans V3 et V7 ; le monitoring lui donne une visibilité mais ne remplace pas cette supervision.

**Limites.**

- Ne pas étendre à toutes les sous-tâches les garanties du seul catch_unwind des pilotes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime.md:242](<../preuves/code/docs/proposition/isolation-reactivite-runtime.md.html#L242>) Briques hors superviseur, options sentinelle et relance.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1493](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1493>) Surveillance transversale ajoutée aux sept couches.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:488](<../preuves/code/crates/moli-os/src/main.rs.html#L488>) Annulation puis attente des tâches au terme du service.
- [crates/moli-os/src/main.rs:928](<../preuves/code/crates/moli-os/src/main.rs.html#L928>) Entretien lancé par tokio::spawn.

<a id="runtime-demarrage"></a>

### Une donnée corrompue peut empêcher le démarrage global

**Repère `runtime-demarrage` · Arbitrage éditorial de la revue.**

Cible arrêtée : diagnostic authentifié sans activation si sécurité incohérente ; dégradation locale pour historique, énergie et module indisponibles.

Le démarrage cible classe les défauts avant toute activation. Une incohérence de sécurité, droits, coffre ou identité active ferme toutes les commandes ; une indisponibilité d’historique, d’énergie ou de module laisse fonctionner les fonctions indépendantes avec une couverture explicitement inconnue.

Le démarrage vérifie identité active, garde, droits et coffre avant de lancer les pilotes. Un défaut dans ces domaines ouvre uniquement le diagnostic authentifié, sans activation, sans restauration de commande et sans mode permissif de secours.

Un module indisponible est inscrit en attente avec sa cause ; ses appareils et fonctions dépendantes sont indisponibles. Les autres modules démarrent si leurs propres prérequis et droits sont cohérents.

L’historique ou l’énergie indisponibles interrompent leur continuité : couverture inconnue, intervalles manquants et lectures indisponibles sont visibles. Les fonctions indépendantes continuent, mais un automatisme exigeant cette donnée ne reçoit ni zéro fictif ni fausse preuve de continuité.

Le code actuel propage encore les erreurs d’ouverture avant le bind HTTP. Cette observation détermine le portage à réaliser ; elle ne modifie pas le contrat cible de diagnostic et de dégradation locale.

**Suite et conséquences.** V1 sépare cette question du confinement des paniques ; elle reste un préalable à un démarrage et un retour arrière réellement opérables.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime.md:301](<../preuves/code/docs/proposition/isolation-reactivite-runtime.md.html#L301>) Démarrage couplé et distinction configuration/données.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:424](<../preuves/code/crates/moli-os/src/main.rs.html#L424>) Ouverture de l’historique avant les pilotes.
- [crates/moli-os/src/main.rs:436](<../preuves/code/crates/moli-os/src/main.rs.html#L436>) Propagation de la construction des pilotes.
- [crates/moli-os/src/main.rs:448](<../preuves/code/crates/moli-os/src/main.rs.html#L448>) Écouteur ouvert après ces constructions.
