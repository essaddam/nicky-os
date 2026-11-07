# Continuer sans créer deux maisons qui commandent

La continuité couvre plusieurs pannes différentes : un appareil lent, un cœur arrêté ou une machine perdue. La cible annonce pour chaque reprise le support qui a réellement conservé l’état.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Les cloisons projetées isolent les pilotes sur leurs threads, répartissent les ordres par voies et limitent les passerelles partagées. Le gardien conserve en mémoire un relais cohérent et son suffixe critique ; les pairs recopient les sorties de l’actif avec leurs instants d’origine. Un instantané complète cette protection, sans journal de réplication disque.

Le témoin attribue une époque et un bail à l’autorité active. Chaque module contrôle ce droit juste avant émission ; une copie à jour reste passive. Secrets, sessions et radios suivent leurs propres règles de reprise. Le secours distant ne prend que les rôles cloud sur geste humain. Ces mécanismes restent une cible à intégrer et à qualifier.

## Fonctionnement

Un appareil muet ouvre sa voie ou son disjoncteur sans immobiliser ses voisins. Si le cœur tombe, le gardien et les pairs permettent une reprise depuis le rang conservé. L’ancien actif consulte les copies avant de reprendre ; il ne leur impose pas un état ancien.

Sans pair survivant, une perte électrique peut ramener au dernier instantané : l’âge et les intervalles inconnus sont affichés. Les engagements automatiques exigeant l’accusé du pair attendent son retour. Une nouvelle image Docker remplace aussi le gardien et demande un arrêt figé puis une reprise à froid ; les connexions ne sont jamais restaurées comme des données métier.

## Parcours

1. Contenir la panne dans sa voie
2. Conserver sorties et relais cohérents
3. Reprendre puis obtenir le droit actif
4. Réconcilier les effets incertains

## Exemple

Les appareils dépendants deviennent indisponibles et les tentatives sont bornées. Les fonctions locales indépendantes continuent ; une consigne possiblement envoyée n’est pas répétée pour masquer la panne.

## Le fonctionnement prévu quand un appareil ou un bus répond mal

La cible sépare le temps d’un appareil du temps des autres : thread par pilote, voies paresseuses, passerelle commune et disjoncteurs. La maison décide sur son état vif ; les files partagent un plafond global de 2 Mio, et chaque refus explique ce qui n’a pas pu partir. Les tentatives ne franchissent jamais une frontière d’émission ambiguë.

<a id="runtime-thread"></a>

### Un thread par module, avec les horloges du hub sur le cœur

**Repère `runtime-thread` · Cible proposée.**

Couche recommandée depuis V2, avec contrat esquissé en V7.

Le pilote garde sa propre boucle, mais l’exécute sur un thread et un runtime dédiés. Les tâches communes du hub doivent être lancées sur un Handle du cœur explicitement retenu, sinon elles suivraient par erreur le runtime du pilote appelant.

Le superviseur crée le thread, construit le runtime local puis y exécute le pilote ; les pannes ordinaires gardent les mêmes statuts et le même backoff.

Lorsqu’un pilote active un calcul ou une durée, le hub envoie son horloge sur son propre runtime. Un blocage du pilote des aides ne doit pas figer les aides de toute la maison.

Le thread protège les autres du calcul long ; il ne rend pas rapide le module bloqué et ne le tue pas de manière préemptive.

**Suite et conséquences.** V2 K1 découvre le risque des horloges lancées par l’appelant ; V3 le rend constitutif du pattern et V7 le conserve.

**Limites.**

- 19 Kio est une mesure de thread minimal sous Linux musl, pas le coût de chaque pilote complet.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v2.md:204](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v2.md.html#L204>) Deux précautions : Handle du cœur et protection des inondations.
- [docs/proposition/isolation-reactivite-runtime-v7.md:3433](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3433>) Contrat spawn_driver_isole.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:426](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L426>) Un observateur peut encore être lancé sur le runtime courant.

<a id="runtime-voies"></a>

### Une voie naît quand un appareil reçoit un ordre

**Repère `runtime-voies` · Cible proposée.**

Prototype V4 mesuré hors dépôt ; kit commun à implémenter.

Une voie ne réserve pas une tâche permanente pour chaque appareil. Un répartiteur crée sa petite file quand un ordre attend, n’autorise qu’un envoi en vol et détruit la file vide, ce qui évite qu’un appareil muet monopolise tout son pilote.

L’ordre arrive dans la voie choisie par le module : appareil, compte cloud, box ou station selon la contrainte réelle du transport.

Avant chaque émission, la voie revérifie l’appelant et le délai. Deux consignes consécutives du même point peuvent fusionner ; un appui reste ordonné et ne peut être écrasé.

La voie remplacée ou pleine rend une issue explicite. Le banc V4 obtient 237 succès sur 237 pour les appareils sains, avec moins de 0,6 Mio de pic pour le processus du harnais.

**Suite et conséquences.** V2 prouve l’isolation avec tâches permanentes ; V3 chiffre le gaspillage de 7,3 Kio par appareil ; V4 écrit les voies paresseuses ; le crible V7 ajoute la distinction consigne/appui et la clé libre.

**Limites.**

- Le résultat de prototype ne garantit pas le comportement de tous les ponts et comptes cloud réels.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:3457](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3457>) Contrat de voie et garde-fous.
- [docs/proposition/isolation-reactivite-runtime-v4.md:267](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v4.md.html#L267>) Voies paresseuses et résultats sous charge.

<a id="runtime-passerelle"></a>

### Une API partagée distribue ses places entre appareils

**Repère `runtime-passerelle` · Cible proposée.**

Passerelle commune recommandée, avec priorité et débit bornés.

Une tâche par ordre ne suffit pas si toutes les requêtes arrivent sur les quatre mêmes places d’une API de pont. La passerelle combine plafond de concurrence, équité entre appareils et priorité des commandes sur les lectures périodiques.

Chaque voie ne présente qu’un ordre actif ; la passerelle distribue les places disponibles au lieu de les laisser toutes prendre par un appareil lent.

Un budget de requêtes et les reculs imposés par le fournisseur évitent qu’une reprise de connexion devienne une rafale contre le cloud.

Si le pont est globalement indisponible, le disjoncteur de bus s’ouvre pour toutes les voies. Un appareil muet seul ne doit pas condamner ses voisins.

**Suite et conséquences.** V2 C3 passe d’environ 1,43 s à 32 ms pour les ordres sains sous API à quatre places ; V7 conserve la passerelle et laisse la clé de voie au module.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v2.md:244](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v2.md.html#L244>) Comparaison tâche par ordre et voies avec API à quatre places.
- [docs/proposition/isolation-reactivite-runtime-v7.md:3503](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3503>) Contrat Passerelle.

<a id="runtime-disjoncteur"></a>

### Refuser vite un bus mort, stabiliser un bus intermittent

**Repère `runtime-disjoncteur` · Cible proposée.**

Cible arrêtée : hystérésis, admission prédictive et sondes de lecture ; aucune réémission après émission possible.

Un bus lent peut coûter plus d’attente qu’un bus franchement mort. La V4 propose de suivre les échecs consécutifs et la latence récente, puis de refuser immédiatement un ordre dont la file dépasserait déjà l’échéance.

Trois échecs consécutifs ou une déconnexion du transport ouvrent le bus. L’ouverture dure 5 s ; les sondes de lecture sont espacées de 1, 2, 4, 8, 16 puis 30 s au plafond. Trois succès consécutifs ferment le défaut ; un ConnAck clôt le défaut de liaison, sans prétendre confirmer les appareils.

Au-delà d’une médiane de 1,5 s, l’admission estime le temps de file ; un ordre voué à expirer rend non_envoye plutôt que consommer plusieurs secondes.

Les simulations Q1–Q3 comparent bus lent, intermittent et partiel ; le signal ConnAck peut fermer une panne du transport sans multiplier les tentatives physiques.

Résolution de synthèse : les tentatives adaptatives s’arrêtent à toute émission potentielle ; si la livraison est ambiguë, lire le statut et rendre incertain plutôt que renvoyer, même pour une consigne.

**Suite et conséquences.** Le disjoncteur simple de V3 basculait trop souvent ; V4 ajoute hystérésis, prévision et délai adaptatif, repris dans V7.

**Limites.**

- Les seuils retenus proviennent des simulations V4 ; le portage doit vérifier qu’ils limitent l’attente et les appels sur le matériel et les services réels.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v4.md:143](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v4.md.html#L143>) Les quatre protections comparées sur bus capricieux.
- [docs/proposition/isolation-reactivite-runtime-v7.md:3519](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3519>) Contrat avec hystérésis et latence.

<a id="runtime-coalescence"></a>

### Fusionner les mesures remplaçables, conserver les transitions significatives

**Repère `runtime-coalescence` · Arbitrage éditorial de la revue.**

Cible arrêtée : fusion des seules mesures remplaçables ; transitions critiques conservées sous plafonds en comptes et octets, saturation visible.

La cible de synthèse fusionne seulement les mesures déclarées remplaçables et les projections continues. Les changements d’état significatifs, occurrences et issues conservent leur ordre et leur identité ; une saturation devient une perte visible, jamais une garantie fictive de continuité.

L’ingestion classe les mesures remplaçables, les projections continues, les transitions d’état significatives et les occurrences. Seules les deux premières catégories peuvent remplacer une entrée du même point ; les autres reçoivent une identité et gardent leur place.

Au vidage, les dernières mesures sont validées et publiées en lot ; les transitions critiques restent séquencées. Le banc historique P2 rapporte zéro déclencheur de sonde perdu avec une rafale de 5 000, pour 6 à 15 ms sous Linux ; il ne prouve pas le nouveau classement complet.

Un aller-retour ouvert puis fermé dans la fenêtre doit rester deux transitions. Le simple tampon final de l’étude est donc insuffisant pour cette classe ; la synthèse le remplace par le flux critique conservé et borné.

Résolution de synthèse : une transition de porte n’est pas une mesure coalescible. Les plafonds coappliqués sont 2 Mio pour toutes les files transitoires de publications et de rattrapage, tous modules réunis, 4 096 changements critiques par instance et 1 024 occurrences par module. Ce sont des plafonds simultanés, jamais des réservations : le premier atteint bloque l’admission concernée. Chaque entrée est comptée à son coût réel, charge et métadonnées comprises ; les octets priment sur le nombre. Une saturation marque la perte, dégrade les consommateurs dépendants et exige leur réconciliation sans inventer un événement ni rejouer un effet supposé.

**Suite et conséquences.** V2 introduit le budget d’entrée ; V3 P2 en mesure le principe ; V4 rejoue sous Linux ; V7 le place sur in/.

**Limites.**

- Les microbancs antérieurs ne qualifient pas encore le coût de ce classement ni les limites globales ; le portage doit mesurer les tailles variables et la saturation.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1469](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1469>) Tampon d’entrée et exemption des occurrences.
- [docs/proposition/isolation-reactivite-runtime-v7.md:3531](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3531>) Contrat du tampon d’entrée.
- [docs/proposition/isolation-reactivite-runtime-v4.md:117](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v4.md.html#L117>) Mesure des inondations et limite des rafales.

<a id="runtime-rattrapage"></a>

### Rattraper un retard demande plus qu’un nouvel instantané

**Repère `runtime-rattrapage` · Raccordement partiel.**

Correctif F1 prouvé sur copie, non reporté dans le moteur actuel observé.

Aujourd’hui, le moteur relit le présent après un Lagged et remplace sa mémoire précédente. Le correctif V4 compare d’abord le présent à cette mémoire pour rejouer une transition nette ; V7 veut aller plus loin avec un flux numéroté et une queue de changements.

Le correctif conserve ce que le moteur savait, calcule les points dont la valeur finale diffère et passe chaque différence dans le chemin normal on_state. Les événements déjà rattrapés deviennent égaux et ne déclenchent pas deux fois.

F1 rapporte zéro sonde perdue sur sa copie modifiée ; l’action après rafale reste retardée d’environ 109 ms : la correction ne supprime pas la charge.

Pour reconstituer toutes les transitions, y compris aller-retour, le consommateur doit relire le tronçon numéroté tant qu’il existe. Un instantané final ne suffit jamais à retrouver un passage bref.

**Suite et conséquences.** V1 découvre le défaut ; V2 le quantifie ; V4 prouve un correctif minimal sur copie ; V7 généralise le rang s et le rattrapage.

**Limites.**

- Même V7 revient à un instantané au-delà de la queue récente ; l’exhaustivité historique demande un autre stockage disponible.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:2852](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L2852>) Correctif prouvé hors dépôt.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1626](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1626>) Rattrapage selon le consommateur et queue récente.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/engine.rs:84](<../preuves/code/crates/moli-automation/src/engine.rs.html#L84>) Lagged appelle encore refresh_live puis remember_all, sans replay des différences.

## Redémarrer le cœur tout en gardant un relais et des modules vivants

Un gardien conserve écouteurs, relais versionné et modules isolés pendant le remplacement du cœur. Dossiers et exécutions se reprennent par file/relais et pairs, sans journal disque ; l’instantané est horaire avec un pair à jour, toutes les quinze minutes sinon. La reprise conserve la distinction entre arrêt prévu, crash du cœur, mort du gardien et remplacement d’image Docker ; ce mécanisme reste à porter et qualifier.

<a id="runtime-froid"></a>

### Le redémarrage actuel reconstruit depuis les fichiers

**Repère `runtime-froid` · Raccordement partiel.**

Cache d’état et vidage de fin livrés ; reprise complète des exécutions absente.

Le service annule les tâches, attend l’historique et l’énergie puis écrit son cache d’état final. Les connexions et les exécutions sont interrompues ; les demandes d’approbation du hub restent uniquement en mémoire.

SIGTERM ou Ctrl-C déclenchent l’annulation globale ; les pilotes sont attendus, puis les derniers lots métier et le cache sont traités.

Au départ suivant, l’API refait un bind et les pilotes reconnectent leurs appareils. Les écrans ouvrent un nouveau flux et reçoivent un instantané.

La garde conserve au plus 50 demandes pendant dix minutes, sans section de persistance observée ; conserver les dernières valeurs ne signifie donc pas conserver la mémoire complète d’exécution.

**Suite et conséquences.** V2 prépare instantané et secours ; V7 garde les baux comme cible ; le document restart inventorie précisément les pertes du comportement actuel.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:172](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L172>) Inventaire du redémarrage actuel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:488](<../preuves/code/crates/moli-os/src/main.rs.html#L488>) Séquence arrêt et persist_state final.
- [crates/moli-runtime/src/hub.rs:173](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L173>) Durée des demandes et plafond.
- [crates/moli-runtime/src/hub.rs:243](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L243>) Demandes retenues dans une map en mémoire.
- [crates/moli-automation/src/engine.rs:104](<../preuves/code/crates/moli-automation/src/engine.rs.html#L104>) Annulation des exécutions à l’arrêt.

<a id="runtime-gardien"></a>

### Un gardien garde les portes et un état encodé, pas l’ancien tas

**Repère `runtime-gardien` · Cible proposée.**

Architecture proposée le 23 octobre ; commande gardien non livrée.

Un nouveau processus Rust ne peut pas reprendre les pointeurs du tas précédent. Le cœur encoderait donc ses données champ par champ dans un relais versionné et scellé, gardé par un processus minimal qui possède aussi les écouteurs et les modules isolés.

Le gardien ouvre les portes une fois, lance le cœur et lui transmet les descripteurs. Pendant la coupure, le noyau peut garder les nouvelles connexions en attente ; les anciennes connexions TCP et TLS sont fermées.

Le relais memfd contient rang, époque, horloges, valeurs, exécutions, ordres en vol, demandes de garde et courbes. La zone de produits est bornée à 1 Mio, 64 dossiers et 16 Kio par dossier, plafonds coappliqués avec contenu et métadonnées compris. Aucun secret n’entre dans le relais ; le nouveau cœur relit le coffre.

Les pages du relais sont shmem : elles restent dans le plafond total du conteneur même si elles ne sont pas comptées dans anon. Le gardien ne doit ni choisir pour la maison ni renouveler son bail à sa place.

**Suite et conséquences.** V7 faisait lancer les processus par le cœur ; monitoring puis restart les confient au gardien pour qu’ils survivent à sa mort.

**Limites.**

- L’écouteur conservé ne préserve ni les connexions établies ni une file d’attente infinie.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:208](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L208>) Pourquoi sérialiser le contenu plutôt que copier la RAM.
- [docs/proposition/redemarrage-a-chaud.md:316](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L316>) Gardien minimal et responsabilités.
- [docs/proposition/redemarrage-a-chaud.md:362](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L362>) Sections du relais, scellement et comptabilité shmem.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [Dockerfile:28](<../preuves/code/Dockerfile.html#L28>) L’image actuelle lance directement moli-os serve.
- [crates/moli-os/src/main.rs:448](<../preuves/code/crates/moli-os/src/main.rs.html#L448>) Bind direct actuel, sans écouteur hérité.

<a id="runtime-publications-survivantes"></a>

### Le module isolé garde jusqu’à l’accusé, puis rejoue sans doublon

**Repère `runtime-publications-survivantes` · Cible proposée.**

Protocole k/accusé et tampons bornés à implémenter.

Les modules enfants du gardien conserveraient leur connexion à l’appareil pendant le redémarrage du cœur. Ils garderaient les publications non accusées, puis les renverraient avec leur numéro propre pour que le hub reconnaisse les doublons.

Le tampon garde les dernières mesures remplaçables par point et les transitions/occurrences dans l’ordre ; les issues restent jusqu’à leur accusé. Les plafonds coappliqués sont 2 Mio pour toutes les files transitoires de publications et de rattrapage, tous modules réunis, 4 096 changements critiques par instance et 1 024 occurrences par module. Ce sont des plafonds simultanés, jamais des réservations : le premier atteint bloque l’admission concernée. Chaque entrée est comptée à son coût réel, charge et métadonnées comprises ; les octets priment sur le nombre.

Le hub accuse un numéro k seulement après l’avoir rangé dans le relais ou dans la file survivante. Au retour, le module renvoie ce qui dépasse cet accusé et republie sa disponibilité.

Une commande déjà émise par le module va à son terme ; son issue retrouve l’ordre dans la table transmise au nouveau cœur. Une reconnexion au courtier ne doit jamais autoriser une commande au-delà de son échéance.

Les compteurs contigus sont distincts pour mesures remplaçables, transitions/occurrences et issues : une mesure fusionnée ne crée pas un faux trou critique. L’accusé de catégorie avance seulement après conservation dans le relais ou la file survivante. En saturation, aucun accusé ne couvre une entrée critique absente ; le module émet un intervalle perdu explicite et les consommateurs concernés deviennent inconnus.

**Suite et conséquences.** V7 fournit les rangs in/ et val/ ; restart ajoute l’accusé de conservation durable au crash du cœur.

**Limites.**

- Les numéros k et accusés décrits par la proposition doivent être précisés par catégorie ; le contrôle final du code doit rejouer pertes, doublons et débordements.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:420](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L420>) Tampons des modules et protocole de reprise avec accusé.

<a id="runtime-passage-main"></a>

### Un arrêt prévu passe par un point de gel vérifiable

**Repère `runtime-passage-main` · Cible proposée.**

Objectifs de coupure proposés, non résultats mesurés sur le cœur.

Le nouveau cœur se préparerait sans pilote ni accès exclusif pendant que l’ancien sert encore. Puis l’ancien se figerait au rang N, confierait le relais et céderait verrou, base et portes ; le nouveau comparerait l’empreinte avant de reprendre.

Le gardien précharge le nouveau binaire ; le mode reprise charge configuration, catalogue et plans sans agir. Après « prêt », l’ancien annonce son arrêt et cesse d’accepter.

Les ordres isolés continuent ; ceux des modules du cœur ont une seconde pour finir. Le hub vide son entrée, fige la mémoire, écrit le dernier lot et sort ; alors seulement le nouveau devient actif.

Le même boot_id permet de conserver l’origine monotone et les échéances. Le gardien garde le binaire précédent pour revenir en arrière après trente secondes sans santé ; formats incompatibles exigent conversion ou repli à froid explicite.

**Suite et conséquences.** La reconstruction partielle V4 n’était pas ce protocole complet ; restart ajoute état complet HA v2, portes héritées, versions et horloge commune.

**Limites.**

- Les 132/272 µs viennent du banc d’état complet HA v2, pas du gardien entier ; 1 s en production et 2 s sur Pi sont des objectifs R1.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:463](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L463>) Pas à pas du redémarrage prévu et critères de preuve.
- [docs/proposition/redemarrage-a-chaud.md:448](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L448>) Horloge monotone et boot_id.
- [docs/proposition/redemarrage-a-chaud.md:571](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L571>) Compatibilité des sections et retour arrière.

<a id="runtime-crash-et-support"></a>

### Le relais survit au cœur, pas à la perte de toute la machine

**Repère `runtime-crash-et-support` · Arbitrage éditorial de la revue.**

Choix de conception retenu par cette consolidation, avec les sources antérieures et les preuves d’existant citées séparément.

Après crash, le cœur lirait le dernier relais puis la file de sorties critiques gardée en memfd. Cette protection demeure volatile : sans pair ni disque récent, une coupure de courant peut perdre ce qui n’a jamais atteint un support survivant.

La file du gardien conserve jusqu’à 10 000 sorties, sous le plafond commun de 2 Mio de toutes les files transitoires, sans réservation de 0,45 Mio : charges et métadonnées variables sont comptées avant admission. Les changements ordinaires sont groupés par lots de 10 ms ; un engagement externe doit être inscrit avant émission et accusé par un pair à jour avant tout effet automatique irréversible ou vers un tiers.

Les dossiers et exécutions n’ont aucun journal disque. Avec pair à jour, l’instantané complet est horaire ; sans pair à jour, il est pris toutes les quinze minutes, ainsi qu’à l’arrêt et avant mise à jour. Sans pair, les engagements automatiques irréversibles ou vers des tiers sont suspendus ; une action humaine explicite reste possible avec avertissement de l’incertitude, sans promesse exactement une fois.

Une clé reconnue renvoie le reçu antérieur sans refaire l’effet ; elle ne prouve pas l’idempotence d’un service externe. Après émission ambiguë, aucun rejeu automatique : lire le statut s’il existe, sinon conserver incertain. Audit et export D13 restent des flux durables distincts du mécanisme de reprise.

Sous systemd, le gardien et ses descripteurs subsistent pendant le remplacement du cœur. Une nouvelle image Docker remplace aussi le gardien : arrêt figé, instantané puis reprise à froid avec modules reconnectés. Les événements externes manqués pendant cette coupure constituent un intervalle inconnu, jamais une continuité supposée.

La perte électrique ou la mort du gardien sans pair survivant ramène au dernier instantané. La reprise annonce son âge et les intervalles inconnus ; elle ne réactive pas les engagements dont l’issue ne peut être établie. Si le contrôle de sécurité, droits, coffre ou identité active échoue, seul le diagnostic authentifié démarre.

Invariant de reprise locale : le gardien possède un relais scellé au rang C et un suffixe critique contigu C+1 à S. Avant d’évincer une sortie non intégrée, le cœur construit un relais plus récent, le gardien l’admet atomiquement puis seulement libère le préfixe. Si cette opération ne tient plus dans les budgets, suspendre l’admission et les accusés ; aucune éviction silencieuse d’un état déjà acquitté.

Le profil compact borne un état complet encodé à 4 Mio. Le pic ancien relais plus nouveau relais, les zones de travail, les dossiers endormis et les files sont comptés dans le budget réel du processus/cgroup. La limite de 4 Mio et les plafonds par objet s’appliquent ensemble : refuser une nouvelle admission qui rendrait impossible la constitution du prochain relais.

**Suite et conséquences.** V7 conserve journal local et instantanés ; la proposition HA v2 citée puis restart remplacent ce journal de reprise par relais/file et pairs, sans livraison démontrée ni modification des documents antérieurs.

**Limites.**

- Crash du gardien, renouvellement du bail, accusés perdus, évolution des formats et panne totale demandent les scénarios R1–R14 ; aucun n’est rejoué ici.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:527](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L527>) Crash, replay et limites avant la file memfd.
- [docs/proposition/redemarrage-a-chaud.md:548](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L548>) Étages de durée et écriture avant engagement.
- [docs/proposition/redemarrage-a-chaud.md:591](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L591>) Différences Docker/systemd.
- [docs/proposition/redemarrage-a-chaud.md:674](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L674>) Décisions à trancher et modifications conditionnelles des autres études.

## Copie conforme et haute disponibilité

La cible retenue suit HA v2 : aucun journal de réplication sur disque, une file en mémoire et une reprise depuis les pairs ou l’état complet. Le rang critique s reste distinct de la séquence historique D13 seq. Les scènes de banc expliquent les mécanismes, tandis que promotion, radios, autorisations et reprise réelle restent à qualifier dans le produit.

<a id="donnees-classes"></a>

### Trois classes et deux flux indépendants

**Repère `donnees-classes` · Cible proposée.**

HA v2 retenue pour la cible ; mécanisme encore proposé dans le dépôt.

L’état qui permet de décider est critique ; les courbes et l’audit sont historiques ; les gros octets ont un chemin propre. Un retard d’historique ne bloque pas la copie du présent.

Critique : valeurs/instants/santé/annuaire/occurrences/workflows/métier/coffre/époque dans un rang s unique.

Historique : relevés, heures énergie, journal d’exécution et audit dans le seq de la base active ; au mieux en direct, comblé ensuite.

Vidéo/audio/fichiers/Parquet ne transitent pas comme gros corps MQTT : référence, taille et empreinte dans le message, octets par HTTP ou stockage adapté.

**Suite et conséquences.** HA v1 utilisait un journal et un rang j pour une partie du critique ; v2 les retire.

**Limites.**

- « Exacte à tout instant » signifie exacte au rang appliqué, avec retard réseau mesuré ; aucune réplication instantanée sans latence.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:172](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L172>) Trois classes, garanties et chemins

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/flux.rs:1](<../preuves/code/tools/haute-dispo-banc/src/flux.rs.html#L1>) Flux critique du prototype
- [tools/haute-dispo-banc/src/stockage.rs:1](<../preuves/code/tools/haute-dispo-banc/src/stockage.rs.html#L1>) Séquence historique séparée

<a id="donnees-sorties"></a>

### Copier les sorties, jamais retraiter les entrées

**Repère `donnees-sorties` · Qualification restante.**

Invariant retenu et mesuré ; pas de second hub actif traitant les entrées.

Le secours reprend les valeurs et instants tels que le hub actif les publie. Rejouer les entrées sur sa propre horloge changerait les dates changé et casserait les attentes.

Le séquenceur actif donne s à chaque sortie critique, rapport identique compris via vu/.

Le secours applique sans recalculer observé/reçu/changé ; tout instant qui quitte une machine est mural, les échéances monotones se reconstruisent localement.

Le banc compare une heure : copie par sorties,86 attentes revérifiées sur86 ; copie par entrées,0 sur86 et1 480 fiches différentes.

**Suite et conséquences.** Invariant v1 conservé par v2 ; le numéro i voyage en plus du nom selon mémoire v2.

**Limites.**

- Une réplication d’entrées apparemment identiques ne prouve pas l’identité des causes et attentes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:269](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L269>) Contre-épreuve entrées/sorties
- [docs/proposition/haute-disponibilite-v2.md:279](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L279>) Séquenceur critique unique

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/copie.rs:1](<../preuves/code/tools/haute-dispo-banc/src/copie.rs.html#L1>) Comparaison des deux stratégies
- [tools/haute-dispo-banc/src/flux.rs:1](<../preuves/code/tools/haute-dispo-banc/src/flux.rs.html#L1>) Sorties et application par les répliques

<a id="donnees-pont"></a>

### Pont maison : file puis état complet

**Repère `donnees-pont` · Qualification restante.**

Pont fait maison et absence de journal décidés par le propriétaire ; file10 000 retenue comme valeur de cible.

Chaque machine porte le bout actif et le bout secours du pont. Les courtiers transportent et le pont répare les pertes par les séquences.

Actif : conserver10 000 sorties binaires, répondre aux demandes de tronçons ou « hors file », construire l’état complet au rang s0.

Secours : remettre l’ordre après une grâce200ms ; trou court → fenêtres32×64 sorties ; trou long → état complet découpé≤4Kio, puis appliquer les sorties reçues après s0.

À la promotion, conserver la file reçue et continuer s sans rupture ; l’ancien actif revient en secours et se recopie depuis le nouveau.

Le banc présente zéro perte sur coupures5s/10s et sur60s dépassant la file ; il compare aussi l’abonné local du secours à l’actif.

**Suite et conséquences.** Remplace le journal disque7j et le rejeu intégral de HA v1.

**Limites.**

- La file de0,45Mio ne remplace pas une sauvegarde durable.
- L’état complet du banc ne couvre pas encore toutes les sections du vrai système.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:292](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L292>) Deux bouts et sujets
- [docs/proposition/haute-disponibilite-v2.md:337](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L337>) File ou état complet
- [docs/proposition/haute-disponibilite-v2.md:881](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L881>) Décisions du propriétaire

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/pont.rs:1](<../preuves/code/tools/haute-dispo-banc/src/pont.rs.html#L1>) Deux courtiers et pont expérimental
- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Banc explicitement distinct du produit

<a id="donnees-battement-ordre"></a>

### Battement, ordre global et contrôle d’empreinte

**Repère `donnees-battement-ordre` · Cible proposée.**

Mécanismes retenus pour détecter trous et divergences ; temps de grâce et battement pris dans HA v2.

La perte de la dernière sortie reste invisible si aucune sortie ne suit. Le battement annonce donc le dernier rang même dans une maison calme, puis une empreinte vérifie le contenu au même rang.

Toutes les500ms, repl/bout annonce s ; accusé de secours au même rythme. Si bout dépasse le rang local, demander après la grâce200ms.

Entre filtres MQTT, reconstituer l’ordre s plutôt que supposer l’ordre de réception ; répondre aux pauses Unschedule par wake et ne pas interrompre la boucle de reconnexion.

Chaque minute : CRC32 par bloc de256points, santé et exécutions ; comparer au même rang et recopier le bloc divergent. Exclure les échéances monotones propres à la machine.

**Suite et conséquences.** V1 avait l’empreinte et la remise en ordre ; v2 ajoute le battement après une perte finale trouvée au banc.

**Limites.**

- Rang égal ne prouve pas mémoire égale ; CRC détecte une divergence sans être une preuve cryptographique d’authenticité.
- Les tampons doivent avoir des limites en octets aussi pour les objets métier variables.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:357](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L357>) Perte finale et battement
- [docs/proposition/haute-disponibilite-v2.md:421](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L421>) Leçons de courtier
- [docs/proposition/haute-disponibilite-v2.md:435](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L435>) Empreinte par blocs

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/pont.rs:1](<../preuves/code/tools/haute-dispo-banc/src/pont.rs.html#L1>) Battements et reprise des abonnés du banc
- [tools/haute-dispo-banc/src/flux.rs:1](<../preuves/code/tools/haute-dispo-banc/src/flux.rs.html#L1>) Empreintes des répliques

<a id="donnees-modes"></a>

### Six modes, une seule porte vers l’actif

**Repère `donnees-modes` · Cible proposée.**

Mode passif et verrou retenus comme première étape ; code courant démarre encore directement ses pilotes.

Une machine commence en reprise et devient à jour avant de prétendre agir. Seule l’époque autorise les effets ; isolé signifie conserver et alerter, sans promotion autonome.

Reprise : aucun pilote actif, aucune commande physique et aucun accès d’écriture métier ; le diagnostic authentifié reste disponible. Rattrapage : appliquer l’état du pair. À jour : lecture autorisée selon les droits, aucun réveil qui agit.

Un secours sans battement pendant deux secondes passe isolé et cherche son pair. L’actif suit son bail du témoin : il poursuit seulement ses effets autorisés tant que ce droit reste valide, puis cesse toute émission dès expiration. Les engagements automatiques exigeant le pair sont suspendus dès que son accusé manque.

Actif : rôle unique des pilotes, du moteur et des rédacteurs ; arrêt figé : refuser les nouvelles admissions, conclure les ordres pris, vider les entrées et transmettre le relais. Un flock interdit deux instances du même hôte ; l’époque et le bail ferment l’autorité entre machines. Les identifiants MQTT fixes ne constituent jamais ce verrou.

**Suite et conséquences.** HA v1 distinguait actif/passif ; v2 explicite les six modes et transitions.

**Limites.**

- Un second processus échouant à ouvrir le port peut déjà avoir lancé des pilotes ; le port seul ne protège pas la maison.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:198](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L198>) Table des modes et transitions
- [docs/proposition/haute-disponibilite-v2.md:242](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L242>) Composants du passif

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:440](<../preuves/code/crates/moli-os/src/main.rs.html#L440>) Pilotes lancés avant écoute API
- [crates/moli-archive/src/receipt.rs:1](<../preuves/code/crates/moli-archive/src/receipt.rs.html#L1>) Verrou déjà utilisé pour le service d’archive, précédent limité

<a id="donnees-hist-replique"></a>

### Copier les opérations historiques avec leur seq

**Repère `donnees-hist-replique` · Cible proposée.**

Copie de reprise retenue ; une copie dérivée reste seulement une copie de lecture.

Deux bases qui reconstruisent chacune leur historique depuis val ne créent pas forcément les mêmes opérations. Une seule base active numérote ; la copie apte à exporter applique exactement ses lots.

run/ porte le journal d’exécution en direct pour les écrans ; la base active le range puis publie hist/ops après validation.

hist/ops conserve mêmes opérations et seq ; trou → hist/demande vers journal D13 de l’actif, à débit borné et sans bloquer s.

À la bascule, seule une copie qui a ce même journal et les mêmes octets peut continuer l’export. Une base dérivée de val ne doit jamais exporter.

Le banc montre3 827contre3 777opérations et une divergence dès1 974 pour une base dérivée ; le journal D13 reste donc nécessaire malgré l’abandon du journal critique disque.

Extension retenue pour les runs : opération execution_event versionnée, récepteur d’archive mis à jour avant producteur ; le protocole D13 actuel reste limité à ses deux types existants.

**Suite et conséquences.** Contre-exemple découvert en HA v1 ; v2 remplace son transport par MQTT, pas son invariant.

**Limites.**

- Extension du journal D13 aux runs à formaliser : protocole actuel n’accepte que sample et energy_hour.
- Reprise historique au-delà du plancher de rejeu ne peut être promise sans un autre contrat.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:467](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L467>) run puis hist
- [docs/proposition/haute-disponibilite-v2.md:513](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L513>) Copie de reprise et piège de dérivation

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/stockage.rs:1](<../preuves/code/tools/haute-dispo-banc/src/stockage.rs.html#L1>) Modèle des rangs d’export
- [crates/moli-archive/src/protocol.rs:1](<../preuves/code/crates/moli-archive/src/protocol.rs.html#L1>) Récepteur attend séquences contiguës

<a id="donnees-reprise-pairs"></a>

### Reprendre d’abord la mémoire la plus avancée

**Repère `donnees-reprise-pairs` · Cible proposée.**

Règle de reprise HA v2 retenue ; refus d’état plus vieux à implémenter et qualifier.

Un ancien actif ne redémarre jamais vide en imposant son état aux copies. Il consulte les pairs et reprend le couple époque/rang le plus avancé avant toute demande d’époque.

Lire instantané(E,s), chercher les pairs jusqu’à10s ; si un actif possède une époque vivante, devenir son secours et recevoir l’état complet.

Sinon comparer les états, choisir le plus avancé accessible, puis demander E+1 au témoin après expiration du bail. Un distant ne prend pas l’époque maison.

Avec pair à jour, la perte se limite au retard de transport ; sans aucun pair ni onduleur, le dernier instantané borne les attentes et exécutions perdues.

Retenir instantané1h avec secours à jour et15min sans secours ; créer une seule alerte explicite pour la période non récupérée.

**Suite et conséquences.** Remplace instantané+journal de v1 par pair puis instantané ; conserve la distinction d’époque de restauration de l’archive.

**Limites.**

- Les tests de promotion à froid, coupure des deux locaux et retour d’ancien actif sont marqués à écrire.
- La mémoire distante peut être en retard ou inaccessible ; cela ne constitue pas un RPO nul.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:567](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L567>) Pertes et reprise
- [docs/proposition/haute-disponibilite-v2.md:890](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L890>) Périodes recommandées

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/instantane.rs:187](<../preuves/code/tools/haute-dispo-banc/src/instantane.rs.html#L187>) Relecture avec refus de format
- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Banc distinct du produit ; les scénarios d’élection, radios et arrêt complet restent des limites documentées, pas des fonctions livrées.

## Époques, radios, secrets et arrêt

La réplication prépare le secours, mais elle ne lui donne pas le droit d’agir. La cible conserve un actif par intégration, des ordres clôturés par époque et un secours distant limité au cloud sur geste humain. L’arrêt fige des données métier versionnées ; il ne tente pas de restaurer des connexions réseau devenues invalides.

<a id="donnees-epoque"></a>

### Clôturer les anciens actifs et rendre l’incertain visible

**Repère `donnees-epoque` · Cible proposée.**

Choix de conception retenu par cette consolidation, avec les sources antérieures et les preuves d’existant citées séparément.

Un témoin attribue l’époque active après expiration du bail précédent. Chaque module contrôle lui-même l’époque et la fin du bail immédiatement avant l’émission ; un cœur bloqué ne peut pas prolonger seul son autorité.

Le bail est renouvelé chaque seconde ; l’actif cesse d’agir après deux secondes sans droit renouvelé et une nouvelle époque ne peut être accordée avant trois secondes. Le permis d’émission porte époque et expiration ; le module les vérifie à begin_send avec son horloge sûre, indépendamment de la boucle du cœur. Un bail absent, expiré ou non vérifiable interdit l’envoi.

Maison et cloud ont des domaines d’autorité distincts. Le secours local prend leurs rôles selon sa clôture ; le distant ne prend que le cloud sur geste humain. Le témoin réside hors des deux mêmes domaines de panne et ne se résume pas à un identifiant de client MQTT.

Une intégration n’est promue que si l’ancien écrivain est réellement exclu : permis locaux expirés, session révoquée, ancien processus arrêté ou clôture du matériel vérifiable. Un appareil qui ne sait pas reconnaître l’époque ne reçoit aucune promesse de fencing natif ; si cette exclusion n’est pas établie, cette intégration reste indisponible au lieu de créer deux propriétaires.

Une émission admise avant expiration peut avoir un effet encore en cours : la nouvelle autorité réconcilie son statut et ne la rejoue pas. Les occurrences entre la dernière sortie copiée et la fin du bail sont marquées peut-être déjà parties ; aucune alerte de continuité ne devient une action supposée.

La perte du pair suspend les engagements automatiques qui exigent son accusé. Elle ne retire pas à elle seule un bail encore valide du témoin : les réflexes locaux autorisés continuent jusqu’à expiration du droit, en affichant leur garantie de reprise dégradée.

**Suite et conséquences.** Règles v1 conservées par v2 ; abandon du journal ne retire ni clôture ni fenêtre d’incertitude.

**Limites.**

- La copie conforme n’empêche pas le split-brain sans témoin et clôture effectivement raccordés.
- Sélection du témoin doit être faite sur l’installation, sans publier d’identifiant de maison.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:761](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L761>) Bascule et cas incertains
- [docs/proposition/haute-disponibilite-v2.md:898](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L898>) Choix du témoin recommandé

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Pont mesuré, produit distinct
- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Banc distinct du produit ; les scénarios d’élection, radios et arrêt complet restent des limites documentées, pas des fonctions livrées.

<a id="donnees-radios"></a>

### Thread redondant, Zigbee et Matter à écrivain unique

**Repère `donnees-radios` · Cible proposée.**

Règle radio héritée et retenue ; pas de bascule matérielle prouvée par ce banc.

Thread peut garder plusieurs routeurs de bordure actifs sur le même jeu de données. Le coordinateur Zigbee et le contrôleur Matter restent liés à l’époque et à la clôture de l’ancien actif.

Préparer les boîtiers radio et données opérationnelles sans inventer deux coordinateurs écrivains pour un réseau Zigbee.

Au basculement, arrêter/clôturer l’ancien propriétaire avant d’autoriser le nouveau chemin de commande. Les radios ne deviennent jamais la responsabilité du distant.

Le secours conserve déjà les valeurs et instants pendant le redémarrage radio ou la relecture des appareils ; les appareils silencieux bénéficient de la grâce de démarrage.

**Suite et conséquences.** HA v1 corrige l’idée Thread actif/passif ; HA v2 conserve le fonctionnement redondant natif.

**Limites.**

- Tests matériels de partition, clôture et reprise requis avant promotion automatique locale.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite.md:507](<../preuves/code/docs/proposition/haute-disponibilite.md.html#L507>) Rôles des radios
- [docs/proposition/haute-disponibilite-v2.md:627](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L627>) Règles héritées

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Banc distinct du produit ; les scénarios d’élection, radios et arrêt complet restent des limites documentées, pas des fonctions livrées.
- [crates/moli-os/src/main.rs:440](<../preuves/code/crates/moli-os/src/main.rs.html#L440>) Démarrage courant sans sélection actif/passif

<a id="donnees-familles-integrations"></a>

### Un seul client actif par intégration

**Repère `donnees-familles-integrations` · Cible proposée.**

Invariant retenu ; classification du code à valider fournisseur par fournisseur pour les limites externes.

Le secours reçoit déjà les valeurs, il n’a donc pas à solliciter une seconde fois les appareils. Il prépare configuration, secrets et session sans appel avant l’époque.

Jeton tournant : seul l’actif renouvelle ; session par identifiant : connexion après bascule ; clé/appairage/empreinte fixe : répliquer le coffre pour éviter réappairage et nouvel épinglage silencieux.

Identifiant MQTT fixe : aucun client passif connecté ; Telegram, notifications et Toggle : un seul émetteur pour éviter les effets doubles.

Adresses liées à la machine : adresse virtuelle de l’actif quand approprié, sinon réglage par machine ; services sans état restent inutiles en double.

Quand le fournisseur accepte une autorisation propre à chaque machine sans limite gênante, elle supprime la copie de refresh token ; ne pas en déduire automatiquement les règles de tous les fournisseurs.

**Suite et conséquences.** Sept familles détaillées dans v1, résumées et conservées en v2.

**Limites.**

- Les comportements réels de révocation, quotas, sessions et autorisations nécessitent un compte fournisseur ; les modèles ne les prouvent pas.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite.md:516](<../preuves/code/docs/proposition/haute-disponibilite.md.html#L516>) Familles et conséquences
- [docs/proposition/haute-disponibilite-v2.md:643](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L643>) Table v2

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/secrets.rs:134](<../preuves/code/crates/moli-runtime/src/secrets.rs.html#L134>) Lecture de secrets depuis mémoire
- [crates/moli-os/src/main.rs:440](<../preuves/code/crates/moli-os/src/main.rs.html#L440>) Pilotes actuellement démarrés sans passif

<a id="donnees-rotation"></a>

### Renouveler un jeton : coffre puis copie puis usage

**Repère `donnees-rotation` · Cible proposée.**

Coffre+copie directe décidés par le propriétaire ; renouveleur unique retenu.

Deux renouvellements concurrents du même refresh token peuvent invalider une session. La nouvelle version doit être durable localement puis transmise au secours avant d’être utilisée.

Réponse fournisseur version n+1 → écriture chiffrée atomique avec sync → message scellé par destinataire dans rang s → usage par le pilote.

Le secours applique la version dans son coffre en mémoire puis sur disque ; modifier son seul fichier serait insuffisant car SecretStore charge une fois puis sert sa mémoire.

Modèle RFC9700 publié : deux renouveleurs échouent1 000/1 000 ; un seul et copie locale0/10 000 ; distant absent1h/j environ4,3% d’échecs, d’où retard visible et autorisation indépendante si possible.

**Suite et conséquences.** Ordre déjà appliqué localement par Netatmo selon l’étude ; HA v2 change le transport, pas l’ordre de sécurité.

**Limites.**

- Pas de garantie zéro échec fournisseur réel ; coupure pendant copie/rotation reste un scénario produit à écrire.
- Ne pas journaliser le corps des secrets pour observer la réplication.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:653](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L653>) Rotation et ordre des écritures

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/secrets.rs:117](<../preuves/code/crates/moli-runtime/src/secrets.rs.html#L117>) Chargement unique du coffre
- [tools/haute-dispo-banc/src/jetons.rs:1](<../preuves/code/tools/haute-dispo-banc/src/jetons.rs.html#L1>) Fournisseur simulé et scénarios

<a id="donnees-coffre-destinataires"></a>

### Un coffre scellé selon le destinataire

**Repère `donnees-coffre-destinataires` · Cible proposée.**

Décision propriétaire : coffre par défaut, mémoire seule au cas par cas ; clé maître locale conservée.

Le secours local reçoit ce dont il a besoin pour reprendre la maison. Le distant reçoit seulement les secrets cloud scellés avec sa propre clé.

Chaque mutation du coffre produit un message de version pour les destinataires autorisés ; trous comblés par file ou état complet avec section coffre scellée pour le demandeur.

Clé maître de la maison installée au pairage local, jamais envoyée au distant ; ses propres clés restent séparées. Le PIN s’installe avec la politique d’identité.

Mémoire seule : secret copié directement, absent du disque et des instantanés ; survives bascule, perdu si toutes ses copies mémoire s’arrêtent.

Rapatrier les secrets aujourd’hui externes au coffre lorsqu’ils doivent suivre la reprise : jeton Telegram, clé Hue, mot de passe Zigbee2MQTT, cloud Tuya et archive ; préserver les frontières opérateur.

**Suite et conséquences.** Coffre scellé de v1 conservé ; repl/coffre dans s remplace le journal de réplication de v1.

**Limites.**

- L’état complet réseau peut porter une section scellée ; l’instantané d’état écrit sur disque reste sans secrets, le coffre est son artefact séparé.
- Suppression d’intégration doit traiter aussi copies, sauvegardes et secrets devenus inutiles.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:677](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L677>) Scellement et domaines
- [docs/proposition/haute-disponibilite.md:659](<../preuves/code/docs/proposition/haute-disponibilite.md.html#L659>) Secrets externes au coffre

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/secrets.rs:142](<../preuves/code/crates/moli-runtime/src/secrets.rs.html#L142>) set sérialisé et commit
- [crates/moli-runtime/src/secrets.rs:149](<../preuves/code/crates/moli-runtime/src/secrets.rs.html#L149>) Suppression de secret déjà disponible

<a id="donnees-distant"></a>

### Le distant copie, alerte et reprend le cloud sur geste

**Repère `donnees-distant` · Cible proposée.**

Périmètre et geste humain décidés par le propriétaire ; NetBird retenu dans la conception.

Le distant protège surtout la mémoire hors site et les intégrations cloud. Il ne prend ni radios ni commandes du réseau local.

Même pont vers l’actif via lien NetBird, avec TLS applicatif ; file pour coupure courte et état complet pour absence longue. Le banc simule40±20ms,1Mbit/s et coupures régulières.

Deux veilles : silence du pont et battement HTTPS direct ; une seule panne de chemin ne vaut pas panne de maison. Promotion cloud exige les deux silences puis un geste humain.

Maison de retour : lire l’époque cloud distante avant de relancer ses intégrations ; rendre la main reste un geste. Le distant peut héberger l’archive avec son contrat propre.

Données historiques manquées se comblent ensuite ; resynchroniser le présent ne signifie pas avoir déjà récupéré toutes les courbes.

**Suite et conséquences.** Décision v1 conservée ; v2 accélère absence longue par état complet au lieu du rejeu.

**Limites.**

- NetBird, relais443 et reprise fournisseur réelle n’ont pas été qualifiés par cette lecture.
- Le compte distant peut manquer le dernier jeton malgré une mémoire récemment copiée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:692](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L692>) Lien et responsabilités du distant
- [docs/proposition/haute-disponibilite-v2.md:751](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L751>) Deux veilles et retour cloud

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/relais.rs:1](<../preuves/code/tools/haute-dispo-banc/src/relais.rs.html#L1>) Lien simulé du banc
- [tools/haute-dispo-banc/src/pont.rs:1](<../preuves/code/tools/haute-dispo-banc/src/pont.rs.html#L1>) Scénarios distant et resynchronisation

<a id="donnees-arret-fige"></a>

### Arrêt figé versionné, puis reprise des données

**Repère `donnees-arret-fige` · Cible proposée.**

Arrêt figé et instantané retenus ; objectif2s et SIGTERM complet encore à qualifier.

L’arrêt refuse les nouveaux ordres et fige un rang cohérent. L’instantané restaure la logique de la maison, jamais les connexions du processus.

Publier arrêt → refuser nouveaux ordres → donner1s aux ordres en vol puis les marquer incertains → arrêter pilotes en ordre inverse → vider entrées → figer rang N.

Écrire voisin temporaire, sync fichier, renommage, sync dossier ; instantané versionné avec CRC et sections annuaire/valeurs/santé/échéances murales/exécutions/attentes/horaires/agendas/aides, sans secret en clair.

Si un secours confirme N et même empreinte, le témoin lui donne E+1 ; sinon fin et reprise ultérieure depuis pair ou instantané.

Le lecteur refuse corruption, troncature et version future ; version récente lit les anciennes. CRIU écarté car ses connexions et son binaire exact ne survivent pas comme contrat métier.

**Suite et conséquences.** Format v1 conservé ; HA v2 retire le marqueur de journal et utilise le même format pour état complet et instantané, avec politique coffre distincte.

**Limites.**

- 132µs pour figer et3ms pour fsync au banc ne prouvent pas les2s de tous les pilotes ni la carte SD.
- Les commentaires résiduels du prototype évoquent encore le journal v1 ; le contrat cible v2 prime.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/haute-disponibilite-v2.md:786](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L786>) Procédure et format
- [docs/proposition/haute-disponibilite-v2.md:815](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L815>) Mesures d’instantané
- [docs/proposition/haute-disponibilite-v2.md:851](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L851>) SIGTERM complet encore à écrire

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/haute-dispo-banc/src/instantane.rs:113](<../preuves/code/tools/haute-dispo-banc/src/instantane.rs.html#L113>) Construction du format
- [tools/haute-dispo-banc/src/instantane.rs:258](<../preuves/code/tools/haute-dispo-banc/src/instantane.rs.html#L258>) Écriture synchronisée du prototype
