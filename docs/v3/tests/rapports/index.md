<a id="haut"></a>

# Rapport : index

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

<a id="synthese"></a>

## 01 · Synthèse

Vérification incomplète

Le remplacement étudié porte sur le **serveur web et la passerelle auparavant en Node**. Le Hub était déjà en Rust. La coque PWA facilite le lancement de l’interface ; elle ne remplace ni le moteur de commandes ni la politique de stockage du serveur.

### Descriptions et états

**Séparés**

Les catalogues décrivent ; les états transportent les valeurs et références nécessaires.

### Mesures mémoire

**3 modes**

Node de référence, Rust avec descriptions en RAM, Rust avec descriptions sur disque.

### Activité CPU actuelle

**Mesuré**

Aucun gain chiffré n’est présenté sans campagne comparable.

La parité complète avec les deux sources et la livraison d’ordres de volets depuis ce prototype ne sont pas démontrées.

**État du 27 octobre 2026.** La passerelle clients/web/MQTT/WebSocket fonctionne en Rust sur le port 1414, avec descriptions sur disque. Le Hub et les ponts tournent dans un second processus Rust. La projection active décrit 291 appareils physiques, 104 entités autonomes et 21 nœuds, avec 1 789 canaux sources ; le Hub déclare 416 équipements/virtuels et 1 831 points. Ces compteurs ont des périmètres différents.

- **Canaux :** température et humidité sont conservées indépendamment, avec valeur, unité, qualité et provenance. Le canal choisi pour une tuile ne supprime pas les autres.

- **Mémoire :** passerelle à 7,22 Mio RSS et Hub/ponts à 20,22 Mio sur la fenêtre actuelle ; tables enum mesurées à 8 014 octets pour les deux exports.

- **Actions :** 25 contrats MQTT de lumières et 43 de sorties sont décrits. Les commandes HA des volets, chauffe-eau et lecteurs multimédia restent absentes du POC.

- **Parité :** Source A : 1 295 entités décrites sur 1 303 activées, huit champs de saisie explicitement exclus. Source B : transport actif, zéro projection. Aucune parité complète n’est revendiquée.

[Mesures anonymisées](../../preuves/documents/proposition/analyse/v6/mesures.json) · [Registre des preuves](../../preuves/documents/proposition/analyse/v6/preuves.json). Le dossier consolide le travail réalisé ; le regroupement final du design est différé.

<a id="architecture"></a>

## 02 · Passerelle Rust et coque PWA

Contrats vérifiés

<svg aria-labelledby="architecture-title architecture-description" class="diagram" role="img" viewbox="0 0 920 295"><title id="architecture-title">Données, interface et stockage initial</title><desc id="architecture-description">Les sources alimentent le Hub Rust et la passerelle Rust. Le navigateur reçoit les descriptions et les états. Le cache PWA conserve seulement les assets statiques ; les descriptions initiales restent sous la responsabilité du serveur, en RAM ou sur disque.</desc><defs><marker id="arrow" markerheight="7" markerwidth="7" orient="auto-start-reverse" refx="9" refy="5" viewbox="0 0 10 10"><path d="M0 0 10 5 0 10z" fill="#8494ad"></path></marker></defs><g fill="white" stroke="#d2dbe8" stroke-width="1.5"><rect height="95" rx="12" width="170" x="30" y="55"></rect><rect height="95" rx="12" width="170" x="260" y="55"></rect><rect height="95" rx="12" width="170" x="490" y="55"></rect><rect height="95" rx="12" width="170" x="720" y="55"></rect><rect height="60" rx="10" width="230" x="460" y="207"></rect><rect height="60" rx="10" width="194" x="708" y="207"></rect></g><g fill="none" marker-end="url(#arrow)" stroke="#8494ad" stroke-width="2"><path d="M200 102h60"></path><path d="M430 102h60"></path><path d="M660 102h60"></path><path d="M575 150v57"></path><path d="M805 150v57"></path></g><g font-size="17" font-weight="650" text-anchor="middle"><text x="115" y="94">Sources</text><text x="345" y="94">Hub Rust</text><text x="575" y="94">Passerelle Rust</text><text x="805" y="94">Interface PWA</text></g><g font-size="12" text-anchor="middle"><text x="115" y="121">Descriptions et observations</text><text x="345" y="121">Déjà en Rust</text><text x="575" y="121">Web · MQTT · routage</text><text x="805" y="121">Affichage et saisies</text><text x="575" y="231">Descriptions initiales</text><text x="575" y="250">RAM ou disque côté serveur</text><text x="805" y="231">Cache local de la coque</text><text x="805" y="250">HTML · bibliothèque · icônes</text></g></svg>

Schéma de lecture simplifié. Les flèches représentent la circulation des données, pas un contournement du routage et des validations de commande.

- Le cache PWA ne conserve automatiquement ni identifiants, ni réponses API, ni données MQTT, ni états de la maison.

- Hors connexion, les anciennes observations de la session sont distinguées des états actuels. Les commandes ne sont ni mises en file ni rejouées au retour du réseau.

- Les choix de stockage des descriptions initiales concernent le serveur. Ils sont indépendants du cache statique du navigateur.

Le binaire `web-gateway` assure HTTP sur 1414, WebSocket `/mqtt` et un broker de démonstration sur une écoute TCP locale. Il lance la sonde qui alimente un vrai `moli_runtime::Hub`. Le serveur Node de référence est arrêté ; les deux options Rust sont `--description-storage memory` et `--description-storage disk`.

Le client reçoit un ticket WebSocket signé, valable cinq minutes, puis s’authentifie aussi en MQTT. Les secrets restent côté serveur, hors URL et fichiers du dépôt. Le contrôle détaillé du service est réservé à un socket Unix privé ; le statut HTTP public se limite à la disponibilité.

Les descriptions sont des retained versionnés : initialisation complète puis changements réels. Les états sont différentiels par canal. Le client sait attendre la version exacte du catalogue si l’ordre d’arrivée des retained diffère de l’ordre d’émission.

**Bornes du broker POC :** 32 clients, 256 abonnements par connexion, paquet de 4 Mio, 16 384 retained et 32 Mio de payloads ; files de 128 livraisons avec déconnexion des clients trop lents, puis resynchronisation. MQTT 3.1.1 est limité aux sessions propres, QoS 0/1 entrants et sorties QoS 0 ; wills, QoS 2 et sessions persistantes sont refusés. Ce n’est pas un remplacement général de Mosquitto.

**PWA :** sept ressources statiques sont cachées ; les données de maison restent en mémoire de la session navigateur. Le coût JavaScript/DOM côté client n’a pas été mesuré. Le tunnel public utilisé précédemment renvoie actuellement « Tunnel Disconnected » ; l’accès HTTP/WebSocket local est vérifié. Ce défaut d’accès distant est distinct du pont.

<a id="multicanaux"></a>

## 03 · Un équipement, plusieurs canaux

Canaux indépendants vérifiés

Un canal « principal » n’est qu’une **priorité d’affichage**. Il ne définit ni une classe physique d’appareil, ni le propriétaire de toutes ses mesures, ni une limite du modèle de données.

| Niveau | Rôle | Exemple fictif |
| --- | --- | --- |
| Équipement | Identité stable et regroupement des canaux | device-synthetic |
| Canaux de fonctionnement | États et actions réellement disponibles | Sortie A, sortie B, température |
| Autres mesures et diagnostics | Valeurs indépendantes, même si la tuile donne priorité à une autre | Humidité, énergie, état de liaison |
| Configuration et diagnostic | Informations accessibles dans le détail ; pas de commandes principales par défaut | Configuration déclarée, diagnostic reçu |

Plusieurs sorties commandables restent indépendantes. Une mesure n’est attribuée à une sortie que par un lien explicite ; sinon elle reste présentée comme une mesure de l’appareil.

**Capture retained actuelle :** 189 appareils physiques possèdent plusieurs canaux ; 10 décrivent température et humidité, dont 5 ont une valeur numérique connue pour les deux au moment de la lecture. Un canal inconnu reste décrit : il n’est ni supprimé ni remplacé par zéro.

Le test `all_channels_keep_their_units_values_and_entity_room_override` vérifie les deux mesures, leurs unités et la priorité de la pièce déclarée pour l’entité. Le test TCP `real_mqtt_loopback_replays_all_channels_and_publishes_metrics_with_echo` rejoue deux entités d’un même appareil vers le vrai Hub et relit les publications ainsi que leur écho. Les deux tests ont été rejoués avec succès pour ce dossier.

Les attributs métier admis deviennent eux aussi des points : température courante, humidité, luminosité, consommation, position disponible, volume, titre et coordonnées de couleur. Les listes, noms, unités et contrats appartiennent aux descriptions. Les attributs non admis ne deviennent pas automatiquement des canaux : cette couverture reste explicite.

**Agrégation ≠ conservation.** Une sonde d’eau chaude, une consigne ou un diagnostic restent consultables mais sont exclus de la température ambiante. Le générique actuel privilégie le capteur de pièce configuré ; en son absence, il calcule une moyenne des sources admissibles, regroupées par unité. Il ne calcule donc pas toujours la moyenne de toutes les sondes. Cette préférence est constatée dans le code ; aucun test dédié ne couvre encore le choix `temperature_entity_id`/`humidity_entity_id`. Le test de priorité de pièce ci-dessus vérifie seulement `area_id`.

Pour répondre sans ambiguïté au besoin, la cible proposée expose séparément `temperature_reference` et `temperature_moyenne`, puis leurs effectifs, minima/maxima et qualité. Même principe pour l’humidité. Aucun mélange brut °C/°F ni double comptage d’un thermostat et de sa sonde équivalente.

<a id="memoire"></a>

## 04 · Comparatif mémoire

Captures mesurées

Captures du POC sur le même poste macOS ARM64. Les trois modes ont été observés, à des instants et échauffements différents. Unité : Mio (1 048 576 octets). La passerelle seule est comparée ici, sans le Hub ni le navigateur.

### Passerelle Node de référence

**69,32**

Mio RSS · capture de référence, avant migration

### Rust · descriptions en RAM

**10,23**

Mio RSS · mesure ponctuelle avant enums

### Rust · descriptions sur disque

**7,22**

Mio RSS · mesure actuelle ; précédente : 8,72

| Mesure à distinguer | Ce qu’elle permet de conclure | Preuve |
| --- | --- | --- |
| RSS de la passerelle seule | Empreinte du processus mesuré | Node : 69,32 Mio sur la capture de référence. Rust RAM : 10,23 Mio . Rust disque avant enums : 8,72 Mio . Rust disque actuel : 7,22 Mio en fin de fenêtre de 20 s. Observations ponctuelles, sans facteur de gain global garanti. |
| Allocations vivantes | Mémoire suivie par l’allocateur ; différente du RSS | Actuel : 4 823 865 octets, soit 4,60 Mio demandés et encore vivants dans la passerelle. Cette quantité ne s’additionne pas au RSS : les allocations demandées et les pages résidentes sont des comptabilités différentes. Elle n’inclut pas tous les surcoûts de l’allocateur. Le tas Node de 19,79 Mio et son RSS de 69,32 Mio ne s’additionnaient pas non plus. |
| Descriptions en RAM / sur disque | Coût du stockage choisi et volume réellement chargé | Actuel : 1 634 419 octets sur disque et 0 octet de payload de description retained en RAM dans le broker de la passerelle. L’index et les lecteurs occupent toujours de la RAM. Lecture par blocs de 8 Kio ; une lecture ne réécrit pas les fichiers. Les versions sur disque, lecteurs inclus, ont un budget de 16 Mio. |
| Hub, ponts et navigateur | Coûts distincts à ne pas inclure ou exclure implicitement | Hub/ponts : 20,22 Mio RSS séparés des 7,22 Mio de passerelle. Somme des deux processus locaux : 27,44 Mio ; ce n’est pas la consommation totale de la machine. Navigateur, cache de pages, HA et Mosquitto amont sont exclus. |

### Ce que recouvre réellement la mémoire

Mesure locale macOS ARM64, binaires Rust debug, données réelles passivement reçues, sans injection de charge ni commande physique. La passerelle passe de 7,30 à 7,22 Mio RSS et le Hub/ponts de 20,33 à 20,22 Mio pendant 20,008 s. Il ne s’agit ni d’un maximum ni d’un profil release embarqué.

Les **3 038 842 octets de payloads retained logiques**, soit 2,90 Mio pour 1 815 topics, incluent les descriptions sur disque. Ils ne sont donc pas tous résidents en RAM. Les 1 404 423 octets logiques restants n’incluent ni index, ni capacités réservées, ni buffers réseau. Ne pas additionner retained, allocations vivantes et RSS.

Le mode disque retire la copie sérialisée permanente des descriptions de la passerelle. Dans ce banc, le processus de projection conserve encore ses métadonnées JSON avec `--metadata-memory` et le Hub possède ses propres fiches. La suppression de toutes les doubles représentations n’est pas livrée. Un fichier local sert l’initialisation sans écriture à la lecture ; une modification réelle de catalogue peut en revanche créer une nouvelle version.

### Pourquoi le Hub dépasse largement ses seules valeurs

À titre de calcul structurel, 1 831 emplacements Sample de 32 octets représentent 58 592 octets, environ 57,2 Kio. Les 1 831 PointSpec de 112 octets représenteraient 205 072 octets et les 416 Device de 160 octets 66 560 octets. Ce calcul donne l’ordre de grandeur des enveloppes fixes ; ce n’est pas une mesure du tas réel et il ne prouve pas que chaque point possède déjà un Sample.

Les chaînes, vecteurs, index, capacités réservées, catalogues, représentations JSON, files et buffers s’y ajoutent, ainsi que le runtime, les piles et les pages de code dans le RSS. Le banc conserve encore JSON de projection et fiches du Hub : il ne représente pas le minimum d’un cœur compact. La capture initiale montrait 24,34 Mio RSS et 11,75 Mio d’allocations vivantes pour Hub/ponts ; ces deux mesures ne s’additionnaient pas. Une ventilation exacte du processus actuel nécessiterait un profil de tas par catégorie, encore absent.

### Pourquoi Node était proche de 70 Mio

Trois processus de mesure distincts donnent environ 39,5 Mio RSS au lancement, puis 69,3–70,6 Mio après import des bibliothèques MQTT/WebSocket. Un broker vide ajoute environ 0,8–1,3 Mio. Le coût fixe du runtime et des dépendances explique l’essentiel de ce niveau ; cela ne ventile pas exactement les 69,32 Mio du processus vivant.

Les captures Rust RAM/disque et la capture actuelle n’ont ni le même échauffement ni exactement le même schéma : 1 788 puis 1 789 canaux. L’écart complet ne peut être attribué aux enums ou au seul stockage disque. La baisse du RSS de la passerelle est observée pour le POC ; le broker Rust offre moins de fonctions générales qu’Aedes.

### Comparaison Home Assistant : périmètres différents

Le processus HA de Source A, sur un autre hôte, passe de 1 221,09 à **1 218,63 Mio RSS** pendant son observation de 20 s. La mesure courante de Source B n’a pas été obtenue dans l’accès autorisé. La couverture fonctionnelle, les machines et les services diffèrent : aucun ratio « Moli remplace HA avec ce gain » n’est déduit. Les anciens chiffres de pages anonymes de conteneur du budget de performance ne sont pas comparables directement au RSS mesuré ici.

<a id="cpu"></a>

## 05 · CPU et temps de traitement

Trafic courant mesuré

**Aucun gain CPU mesuré n’est affirmé ici.** La diminution d’un RSS ou d’un payload ne prouve pas, à elle seule, une diminution du temps processeur.

| Scénario / observation | Durée / débit | Node | Rust | État |
| --- | --- | --- | --- | --- |
| Repos, mêmes clients | Fenêtres contrôlées à effectuer | Non mesuré | Non mesuré | Restant |
| Chargement initial des descriptions | Même corpus et mêmes clients à fixer | Non mesuré | Non mesuré | Restant |
| Trafic courant, sans référence Node | 20,008 s · ≈ 16,2 messages/s reçus | Pas de référence comparable | 0,30 % web + 3,05 % Hub/ponts | Mesuré ; comparaison restante |

### Observation passive courante

Pendant **20,008 s**, le temps CPU augmente de 0,06 s dans la passerelle et de 0,61 s dans le Hub/ponts, soit **0,30 %** et **3,05 %** d’un cœur logique. Total local : environ **3,35 % d’un cœur**. La machine possède dix cœurs logiques ; ce pourcentage n’est pas la moyenne sur les dix.

Le transport reçoit 204 messages de Source A et 120 de Source B, soit environ 16,2 messages/s au total. Source A republie 46 messages durant cette fenêtre ; Source B ne projette aucun canal. Les compteurs CPU fournis par le système ont une précision limitée : ces petits pourcentages sont des ordres de grandeur. Ni repos contrôlé, ni stress, ni mesure du navigateur.

Sur une fenêtre distante distincte de 20 s, le processus HA de Source A consomme 2,0 s CPU, soit environ 10 % d’un cœur. Autre hôte et autres tâches : **ce résultat ne constitue pas un comparatif à parité**. Aucun gain CPU Node → Rust n’est établi.

### Télémétrie republiée sur MQTT

| Mesure cumulative debug | Moyenne | Échantillons |
| --- | --- | --- |
| Transformation des messages | 18,41 µs | 110 466 |
| Calcul des génériques | 2,257 ms | 22 417 |
| Préparation et publications | 16,337 ms | 5 802 |
| Aller-retour par écho MQTT | 54,869 ms | 21 014 |

Le topic système expose aussi 110 466 messages reçus, 6 491 retained, 22 186 publications, 70 entrées écartées et un débit cumulatif d’environ 17 messages/s. Ce relevé cumulatif n’a pas la même fenêtre que la mesure CPU. Préparation et calcul incluent davantage que l’arithmétique : sérialisation, parcours, installation des fiches et envois peuvent intervenir.

**L’écho mesure le pont et le broker, jamais un appareil.** La fenêtre de suivi est bornée à 64 entrées ; une entrée évincée n’est pas un paquet perdu démontré. Les 70 rejets sont des refus applicatifs, pas un taux de perte réseau. Aucun p95 n’est calculé ici.

### Optimisations livrées et pistes restantes

- États publiés sur changement, descriptions non réécrites si identiques, états en attente coalescés par topic ; pas de fenêtre fixe imposée de 50 ms.

- Enums : validation par masque fixe, aucun texte sélectionné à recopier dans ce chemin, et exclusion des calculs numériques.

- Le calcul actuel des génériques conserve des parcours et des représentations en double. Indexer les dépendances par pièce/rôle et éviter de marquer une pièce modifiée pour une métadonnée identique sont des pistes, pas des gains déjà obtenus.

- Ancien microbanc arithmétique debug : recalcul de moyenne 2 344 ns contre 19 ns par delta, zéro allocation des deux côtés. L’option delta reste non adoptée : retraits, unités, vieillissement et cohérence restent à qualifier. Ce chiffre ne compare pas le traitement complet actuel.

<a id="enums"></a>

## 06 · Listes de choix : références compactes

Implémenté et testé

### Listes inventoriées

**96**

Deux exports HA privés expurgés

### Choix / tables

**418 / 43**

Choix décrits et tables partagées

### Allocation demandée mesurée

**7,8 Kio**

Tables et Arc ; hors RSS/JSON/index

La sélection utilise un code u8 en mémoire ; le message chaud transporte ce code et une référence de catalogue/version. La description initiale conserve les valeurs natives et les libellés. Un catalogue modifié est versionné ou forké ; les anciens codes ne sont pas réattribués à de nouveaux choix.

- La résolution attend une description et une version exactes ; elle n’interprète jamais un code avec une ancienne table.

- Un choix inconnu ou inactif garde une qualité explicite. Un petit nombre ordinaire ne devient jamais une énumération par déduction.

- Le libellé sert à l’affichage ; la valeur native sert aux contrats existants. L’identifiant d’une application peut rester dans le catalogue sans être répété à chaque état.

**Implémenté :** `Value::EnumCode(u8)`, `Kind::EnumCode`, référence/version et masque de 256 possibilités (32 octets) dans le cœur. Les tables de conversion restent dans l’adaptateur ; leur coût entre donc toujours dans le budget du processus si l’adaptateur tourne avec le Hub. L’ancien `Kind::Enum` à valeur texte reste compatible avec les pilotes existants : tous les pilotes natifs ne sont pas migrés.

**96 listes options, 418 choix, 2 837 octets UTF-8 avant partage → 43 tables partagées, 8 014 octets alloués demandés** après libération des temporaires, références Arc comprises. C’est environ 7,8 Kio, et non la précédente estimation théorique de 6 Kio. Ni RSS, ni JSON de description, ni index de routage, ni en-têtes d’allocateur système ne sont inclus.

Les exports contiennent 77 `select`, quatre `input_select` et 15 capteurs enum ; 61 sélections sont connues, 35 indisponibles. Cinq sélections qui ressemblent à des nombres restent des enums. Sur ces 96 états, aucun octet de sélection native textuelle n’est conservé. Source A correspond ici à 65 listes ; Source B à 31. Les anciennes lettres issues du tri des fichiers étaient inversées ; les totaux ne changent pas.

Le code couvre `options`, `operation_list`, `hvac_modes`, `source_list` et le catalogue d’applications. Réordonnancement, retrait, réactivation, libellé renommé, limite de 256 codes, cache/redémarrage, versions manquantes et valeur avant schéma sont testés. Les codes ne deviennent jamais des températures ou des nombres d’historique.

Une application TV connue a un code chaud et un identifiant/libellé froid ; un nouvel identifiant étend d’abord le catalogue. Le nom seul ne suffit pas à identifier une application. Les catalogues TV complets sont absents des exports : leur coût total reste à inventorier. La dernière relecture du déploiement trouvait 116 canaux enum attendus et 39 sélections codées connues, toutes résolues dans la bonne version ; elle concernait seulement Source A.

**Coût du cœur :** `Value` reste à 24 octets et `Sample` à 32 sur cette cible. Un code utile tient sur un octet, mais le sample complet et le JSON MQTT ne tiennent pas sur un octet. Le cache privé persiste les identités/catalogues, jamais la sélection courante ; une sauvegarde identique ne réécrit rien. L’attente de schéma reste bornée dans l’adaptateur à 512 entrées, 128 Kio et 30 s.

<a id="textes"></a>

## 07 · Textes libres : état actuel et option

Option à évaluer

### Actuel · Value::Text

Le traitement des textes libres reste distinct des listes de choix. Leur contenu n’est pas converti arbitrairement en codes d’énumération.

La structure réelle est `Value::Text(Arc<str>)`. Une copie de Value partage le texte : zéro allocation et zéro duplication du contenu au clonage. La création d’un nouveau texte alloue son contenu et les compteurs de référence ; il n’y a pas de petit texte embarqué dans la version livrée.

Après reconnaissance des enums, les deux exports rejoués contiennent **494 valeurs texte, 5 260 octets UTF-8 utiles** : 313 textes ≤ 8 octets, 35 de 9 à 16 et 146 de 17 à 64. Donc 348/494, soit 70,4 %, tiennent dans 16 octets. Le « 100 % ≤ 16 » historique ne concernait qu’un ancien sous-ensemble Zigbee, pas cette projection.

Les exports expurgés ne contiennent aucun titre/artiste/album exploitable pour une distribution média. Une lecture passive actuelle de retained trouve six titres : médiane 28 octets, maximum 48, un seul ≤ 16. Ce petit instantané ne prouve ni fraîcheur, ni longueur maximale des futurs titres. Artiste et album ne sont pas décrits dans cet échantillon.

**Bornes distinctes :** le pont refuse un payload scalaire sérialisé de plus de 4 096 octets avant décodage JSON ; les guillemets et échappements comptent. Le cœur valide certains textes de commande à 4 000 caractères, pas octets. Le constructeur Arc et le chemin d’observation texte d’un pilote de confiance n’imposent pas une borne générale : il serait faux de présenter « 4 Kio maximum dans tout le cœur » comme une garantie actuelle.

Titre, artiste, album et date de position sont admis. `program`, `current_program`, `media_channel` et `media_series_title` restent à raccorder : optimiser les octets ne remplace pas leur inventaire fonctionnel.

### Proposé · inline 16 + annexe bornée

Étudier une petite valeur embarquée et une annexe pour les textes plus longs. « 16 » décrit une option de représentation à préciser, pas une économie déjà mesurée ni un format livré.

**Recommandation :** conserver Arc à court terme, puis évaluer ≤ 16 octets UTF-8 inline + textes longs dans une réserve bornée. Un titre libre reste du texte ; aucune enum automatique ou table infinie de titres.

Un prototype de layout Rust sûr fait tenir une variante inline de 16 octets et une variante partagée dans un Value de 24 octets sur cette cible. À 24 octets inline, le Value passe à 32 ; à 32, il passe à 40. Ce résultat de layout n’est ni une garantie ABI ni une implémentation livrée : UTF-8, égalité, sérialisation, snapshots et durée de vie restent à vérifier.

La réserve doit borner **le total d’octets et le nombre de textes**, y compris les anciennes versions encore référencées par les événements, lecteurs ou historiques. Des références avec génération évitent de lire un emplacement réutilisé. Un budget dépassé produit une qualité explicite et un compteur ; pas de troncature silencieuse ni de faux nouveau titre. L’ellipse d’affichage peut conserver le texte complet.

Ne pas réserver 4 Kio pour chaque point : sur les 3 084 canaux du corpus hors ligne, cela ferait **12,05 Mio** de capacité utile, contre 5 260 octets de textes réellement présents. Un budget global configurable et des limites par champ se choisissent après une capture de longueurs seule, sur la durée. Les exemples expurgés ne justifient pas de figer les titres à 64 octets.

Internage seulement si la réutilisation est mesurée : un titre unique coûte une recherche et une entrée supplémentaires. Une comparaison systématique des longs textes peut elle aussi coûter plus qu’un remplacement partagé. Les labels répétés de modes/applications appartiennent déjà aux catalogues froids.

### Coût d’un texte actuellement partagé

Microbanc synthétique sur Apple M4 / ARM64, macOS, Rust 1.99.1, optimisation O3 et cible native : cinq passages de 50 000 opérations. Le compteur d’allocations est exécuté séparément des chronométrages. Les durées suivantes concernent le banc historique sur la source réelle de Value isolée ; le banc Cargo public permet une nouvelle mesure avec le vrai moli-core.

| Texte UTF-8 | Allocation demandée | Sample + allocation | Création médiane | Clonage médian | Remplacement médian |
| --- | --- | --- | --- | --- | --- |
| 16 octets | 32 octets | 64 octets | 33,1 ns | 4,59 ns | 30,1 ns |
| 64 octets | 80 octets | 112 octets | 26,4 ns | 3,92 ns | 25,4 ns |
| 256 octets | 272 octets | 304 octets | 28,2 ns | 3,57 ns | 27,0 ns |
| 4 096 octets | 4 112 octets | 4 144 octets | 64,1 ns | 3,36 ns | 65,4 ns |

Une allocation à la création ; zéro au clonage. Allocation utile demandée = longueur + 16 octets de compteurs Arc sur cette cible. Sample = 32 octets. En-têtes d’allocateur système et RSS exclus. Le cas de 4 096 octets emploie 2 048 caractères « é » : une limite mémoire se compte bien en octets.

Le clonage est déjà peu coûteux. Sur le cas de 4 096 octets, comparer systématiquement un texte égal pour éviter un remplacement prend 82,8 ns dans ce banc, contre 65,4 ns pour un remplacement différent : **une déduplication n’est pas un gain CPU universel**. Ce microbanc ne mesure pas le coût JSON, réseau, interface ou historique.

Un titre de média changeant librement n’a pas le même cycle de vie qu’un état appartenant à un catalogue fini. La représentation doit suivre cette différence.

<a id="parite"></a>

## 08 · Parité des deux sources

Parité incomplète

| Source anonymisée | Registre du 27 octobre | Lecture autorisée | À établir |
| --- | --- | --- | --- |
| Source A | 1 295 / 1 303 entités décrites | Couverture élevée sur le périmètre compté, pas preuve de parité totale | Registre : 291 appareils activés, dont 284 avec une entité active ; 1 303 entités activées. Les huit exclues sont deux input_text et six text . Le total 1 789 compte aussi les attributs et ne se compare pas directement aux entités HA. |
| Source B | 0 / 990 entités décrites | Absence de parité démontrée sur ce périmètre | Transport MQTT connecté mais aucun registre reçu dans la connexion de test. Le registre existe côté HA et était visible avec son compte local, pas avec le compte de test. L’hypothèse ACL/routage reste à confirmer ; aucune configuration n’a été contournée ou modifiée. |

Ces nombres ne prouvent ni une fraîcheur des états, ni une équivalence des commandes, ni une couverture complète des métadonnées. Chaque dimension doit avoir son contrôle séparé.

Référence de registre lue par SSH le 27 octobre : A possède 17 pièces et deux étages ; B 17 pièces et quatre étages. A compte 31 entités lumière, 141 switch, huit volets, un chauffe-eau et 53 lecteurs média ; B respectivement 34, 21, un, un et 33. Un autre export expurgé ne comporte que 51/32 lecteurs média : il ne s’agit pas du même inventaire daté.

| Dimension | Source A | Source B |
| --- | --- | --- |
| Description et hiérarchie | 291 appareils physiques ; 17 pièces / 2 étages projetés | 0 projeté ; 201 appareils et 990 entités de registre côté HA |
| Valeurs et attributs | 1 789 canaux décrits ; disponibilité incomplète possible | Aucune couverture de projection démontrée |
| Actions | 25 contrats lumière et 43 sorties MQTT ; HA non raccordé | Aucun contrat projeté |
| Apple TV | Projection de champs, catalogues testés ; pas de commande ni parité instantanée authentifiée | Aucune projection |
| Fraîcheur | Réception locale horodatée ; âge réel des retained inconnu | Non prouvée |

`mqtt_statestream` relaie des changements d’état et d’attributs ; il ne fournit pas, à lui seul, un instantané initial authentifié de tous les états ni une API de services. Le fait que HA affiche l’Apple TV à jour ne prouve pas que ces informations ont été publiées et reçues sur MQTT.

L’entrée normalisée `moli-probe/source/<instance>/snapshot` permet un snapshot API atomique, borné et lié à sa source. Le contrat et son passage vers le vrai Hub sont testés, mais aucun connecteur HA authentifié continu n’est raccordé. La comparaison HA instantanée, différée par le propriétaire, reste nécessaire.

Ne pas additionner les deux registres comme un inventaire physique dédupliqué. Les 17 anciennes passes MQTT et la parité arithmétique K1 restent des preuves de leurs chemins historiques ; elles ne démontrent pas la parité fonctionnelle actuelle des deux HA. Un pont d’intégration n’est pas une réplication haute disponibilité de la garde, des effets ou de la reprise D13.

<a id="virtuels"></a>

## 09 · Virtuels par pièce : choix de regroupement

Recommandation proposée

Dans « Pièce A », une température et une humidité calculées peuvent être exposées de deux façons. Le regroupement de présentation ne doit pas changer l’identité des sources ou la qualité des observations.

### Un équipement multicanal

Un virtuel de pièce porte température et humidité, chaque canal gardant sa définition et ses dépendances. Lecture compacte ; détails à rendre accessibles.

### Un équipement par rôle

Un virtuel de température et un autre d’humidité. Rôles plus isolés ; davantage d’objets à présenter et à maintenir.

### Recommandation : ambiance multicanal, groupes métier distincts

Un virtuel **ambiance de pièce** porte température, humidité, présence et compteurs d’ouvertures indépendants. Chaque point garde unité, qualité, sources et fraîcheur. Un virtuel **lumières** et un virtuel **volets** séparés portent leurs propres membres, capacités et ordres. Ce découpage suit les responsabilités et évite de donner à une commande la portée de tous les appareils de la pièce.

Le modèle actuel possède une liste de membres au niveau de l’équipement, pas une liste différente par point. Mélanger toutes les familles pilotables dans un seul équipement géant rendrait donc les portées de garde plus difficiles à borner. Une température et une humidité n’ont en revanche pas besoin de deux identités techniques séparées pour être deux valeurs à part entière.

```text
Maison (ID stable)
└─ Étage (si déclaré)
   └─ Pièce (ID stable)
      ├─ Ambiance : température, humidité, présence, ouvertures…
      ├─ Groupe lumières : membres et commandes propres
      └─ Groupe volets : membres, ordres et qualité de retour propres
```

Une pièce sans étage déclaré reste directement sous la maison. Les identifiants d’appareils, pièces et canaux ne dépendent pas des libellés ; déplacer ou renommer une pièce modifie sa description et sa parenté, pas les clés des mesures. Cette hiérarchie réelle est déjà projetée ; l’ancien arbre de démonstration réparti par hash est historique.

**Comparatif synthétique :** 17 objets ambiance à deux points contre 34 objets à un point ; toujours 34 valeurs. Allocations de construction : 9 408 contre 13 624 octets, soit 4 216 octets d’écart. Descriptions JSON : 6 121 contre 7 634 octets. Le surcoût structurel d’équipements explique une partie de l’écart : `Device` 160 octets, `PointSpec` 112 sur cette cible. Index, disponibilités et états du Hub ne sont pas inclus : ce n’est pas un gain RSS de toute la maison.

Chaque point peut rester publié sur son propre topic différentiel : **un équipement multicanal n’impose pas de republier toutes ses valeurs**. Les vues par rôle peuvent référencer les points sans dupliquer leur état. Des virtuels satellites restent utiles si propriétaire, cycle de vie ou portée de commande diffèrent réellement.

**Restant :** formaliser les groupes métier MQTT stables et leurs dépendances. Exclure les groupes HA déjà dérivés d’un calcul sur leurs membres pour éviter un double comptage ; publier effectif connu, inconnu, exclu et politique d’agrégation. Le chauffage actif provient d’une activité déclarée, pas du seul mode `heat`. Un inconnu n’est jamais un arrêt ou une porte fermée.

<a id="groupes"></a>

## 10 · Lumières, couleurs et groupes

Contrats testés ; qualification partielle

Les actions visibles doivent venir d’un contrat réel : marche/arrêt, intensité, température du blanc ou couleur selon les possibilités déclarées. Une couleur choisie dans le navigateur est un brouillon jusqu’à son envoi explicite.

Une commande de groupe n’est **pas une confirmation homogène**. Les retours peuvent être partiels, différés ou contradictoires. L’état reçu de chaque membre reste la preuve pertinente.

- Le mode couleur suit les possibilités déclarées et les canaux de retour disponibles ; aucun gamut matériel n’est inventé.

- Les observations différentielles peuvent ne republier qu’une coordonnée modifiée. Une confirmation exige néanmoins un retour vivant après l’envoi.

- L’écriture MQTT et son accusé ne prouvent jamais l’état physique d’une lampe.

Le POC distingue les sorties d’une multiprise, conserve les contrats par canal et regroupe les luminaires pour la présentation. Un clic simple bascule une sortie simple ; appui prolongé ou clic droit ouvre le détail. Le groupe donne accès à ses luminaires ; ses actions actuelles distribuent les commandes par membre depuis le client. **Un équipement virtuel MQTT de groupe doté de son moteur de commande n’est pas encore livré.**

La relecture du déploiement trouve 25 contrats lumière, 43 contrats switch sur 23 appareils dont huit multisorties, et neuf contrats couleur XY. Les tests VM couvrent aussi RGB/HS annoncés, coordonnées différentielles, brouillons préservés pendant une saisie, envoi explicite, contrat absent/inconnu et absence de publication hors connexion.

Une valeur choisie dans le sélecteur ne change pas l’état observé. Ni PUBACK, ni retour retained antérieur à l’envoi ne confirme une action physique. Les tests simulent les publications et les observations ; aucune lumière ou prise de la maison n’a été commandée pour ce dossier.

Pour le futur groupe métier : nombre allumé/éteint/inconnu, état mixte, nombre pilotable et couverture. Les options communes peuvent agir sur tous les membres ; une option propre à un sous-ensemble doit annoncer sa portée. La garde doit examiner toutes les cibles et les résultats rester individuels en cas d’échec partiel. Les garde-fous du POC ne constituent pas le raccord complet à la garde de production.

<a id="volets"></a>

## 11 · Volets RTS : actions sans position inventée

Routage POC non raccordé

Le pilote natif dispose d’ordres d’ouverture, fermeture et arrêt. Cela ne prouve pas que la passerelle de ce prototype possède une route de commande opérationnelle pour ces appareils.

Sans retour fiable de position, aucun pourcentage ni état final ne doit être déduit de l’envoi d’un ordre, de sa durée ou d’un accusé de transport.

Un groupe de volets peut recevoir un même ordre tout en gardant des résultats inconnus ou différents par membre. L’interface doit montrer cette limite sans fabriquer de progression commune.

**Audit des exports :** les huit volets de Source A (sept Overkiz et un groupe) et le volet de Source B annoncent `supported_features = 11`, soit **OPEN 1 + CLOSE 2 + STOP 8**. Aucun n’annonce SET_POSITION 4 ; aucun ne possède `current_position` dans ces captures. A : six états inconnus, deux indisponibles ; `assumed_state=true` sur six et absent sur deux. B affiche un libellé fermé, sans position mesurée ; ce seul libellé ne qualifie pas un retour physique.

**Installation Source A :** le propriétaire confirme que ces TaHoma RTS ne renvoient pas l’état. Cela doit devenir une capacité explicite sans retour, indépendante du dernier ordre. Le pont actuel ne projette pas encore `assumed_state` : point à corriger avant consolidation des actions et de leur présentation.

**Pilote natif `moli-overkiz` :** un point de commande est créé si la box déclare ouverture et fermeture ; les options sont l’intersection des ordres réellement annoncés, parmi `open`, `stop`, `my` et `close`. Il est écrivable et non lisible. Le codeur refuse une option absente. Un équipement RTS ne publie jamais une position fictive.

**Trois tests natifs rejoués avec succès :** `an_rts_shutter_moves_but_never_claims_a_position`, `an_rts_gate_offers_only_its_own_moves` et `orders_are_what_the_box_expects`. Ils prouvent les contrats et payloads synthétiques ; aucun ordre physique n’a été émis.

**POC :** la route HA vers ces volets est toujours absente. Décrire les commandes natives ne suffit pas à rendre les boutons du POC opérationnels. Les états à distinguer seront : non envoyé/refusé, transmis à la box, accepté/en exécution, fin d’exécution annoncée et état physique observé. Une fin Overkiz `COMPLETED` ne prouve pas une position.

Un groupe RTS expose ouvrir/fermer/stop si les membres le permettent, avec résultats individuels et **position inconnue**. Aucun slider de pourcentage, progression chronométrée ou « fermé à 100 % » issu de la commande. Un appareil bidirectionnel devra posséder un canal de position réellement mesuré, avec sa propre qualité.

<a id="tests"></a>

## 12 · Registre des tests et des preuves

Preuves rattachées

Un résultat historique situe le travail ; il ne remplace pas une exécution sur les fichiers et le binaire courants.

| Contrôle | Résultat documenté | Périmètre / limite | Preuve courante |
| --- | --- | --- | --- |
| Tests client historiques | Contrats antérieurs : historiques | Contrats VM et statiques ; aucun ordre physique | Campagnes antérieures : tests de contrats, proxy, contrôle d’accès WebSocket et streaming ; leurs périmètres et compteurs ont évolué. Ne pas les additionner aux suites courantes comme des validations indépendantes. |
| Tests client courants | 17 réussites · lot enums | Enums, brouillons, retours, mode hors connexion, cache PWA | 17 tests VM/statique verts lors du lot enums ; le fichier client n’est pas modifié par ce dossier. Relecture réelle Chrome des versions enum et du code zéro, puis fixtures retirées. Aucun effet physique testé. |
| Passerelle Rust | 28 réussites · lot enums | Transport, validation, stockage des descriptions, absence de rejeu | 28 tests Rust verts : authentification ticket + MQTT, flux fragmenté, retained de 1,5 Mo, fichier de 40 Kio par blocs, bornes, refus QoS 2/will, files lentes et snapshot plus grand que la file. |
| Syntaxe et traductions | Fmt, Clippy, i18n et fuites verts ; dossier contrôlé | Parsing, égalité des catalogues embarqués, clés des langues | Dernier lot : fmt et Clippy workspace stricts, catalogue FR/EN de 3 770 clés, zéro texte d’interface hors catalogue et contrôle de fuites verts. Ce dossier ajoute ses contrôles HTML/JSON/liens et empreintes. Le recontrôle de fuites actuel est propre pour les motifs génériques ; aucune liste noire privée n’est disponible dans ce checkout. |
| Mémoire et CPU | RSS/CPU réels + microbancs synthétiques | Mesures comparables ; pas des tests de livraison physique | Fenêtre CPU/RSS de 20 s et lecture passive des canaux le 27 octobre ; microbancs séparés pour allocations/layout. Comparaison CPU Node/Rust contrôlée et profil release encore manquants. |
| Rendu navigateur | Chrome · local, ordinateur et mobile | Dimensions, popups, contenu et navigation ; sans preuve matérielle | POC : rendu Chrome, catalogue exact et largeur 390 px vérifiés au lot précédent. Dossier : contrôle Chrome local ordinateur/mobile et ancres décrit dans le registre final ; aucun test matériel. |

### Suites du dernier lot d’implémentation

**Sonde/passerelle : 144 réussites** (13 dans enum-audit, 103 dans la sonde principale, 28 dans web-gateway), un test d’allocation ignoré. Les tests de pool enum sont aussi compilés dans enum-audit : 144 exécutions ne signifient pas 144 contrats métier distincts. Interface : 17 tests VM/statique. Cœur : 50 réussites ; runtime : trois tests enum et 28 tests Hub ; compatibilité : 82 tests d’historique, rollup, profil, automatisme et assistant. Aucun de ces nombres ne constitue une validation physique.

Compilation `cargo check --workspace --all-targets` et Clippy strict réussis sous Rust 1.99.1, deux jobs. Les résultats du lot sont consignés ; toutes les suites n’ont pas été relancées pour un changement documentaire. Les deux tests multicanaux/TCP et les trois tests RTS ont été rejoués pour le dossier. Les nouveaux bancs publics fournissent des commandes reproductibles.

[preuves.json](../../preuves/documents/proposition/analyse/v6/preuves.json) donne commandes, statuts, date, périmètre et limites. Les empreintes des fichiers relus accompagnent le dossier ; elles situent le worktree non commité, sans signer rétroactivement les anciennes sorties de test. Les journaux privés et valeurs natives ne sont pas joints.

<a id="limites"></a>

## 13 · Dette, limites et inconnues

Restant

- Relier chaque chiffre au bon processus et au bon corpus ; séparer mémoire totale, allocations et stockage disque.

- Fermer les écarts de parité et documenter les parties inaccessibles avant de conclure sur la couverture réelle.

- Qualifier les chemins de commandes réellement raccordés ; distinguer contrat disponible, ordre transmis et état physique observé.

- Vérifier les comportements aux versions de catalogue manquantes, états sans description, reconnexions et flux différentiels.

- Arbitrer les virtuels de pièce et les textes libres sans confondre proposition de format et résultat mesuré.

- Le regroupement du design et la consolidation finale de l’interface seront revus ultérieurement ; ce rapport ne les considère pas décidés.

| Point ouvert | Condition de clôture |
| --- | --- |
| Source B sans projection | Accès autorisé au registre, observation indépendante des retained/échos et comparaison de couverture |
| Apple TV et autres intégrations HA | Snapshot authentifié initial + flux continu ; comparaison datée des champs et commandes réelles raccordées |
| Actions volets/chauffe-eau/média | Route native ou HA explicitement propriétaire, validation bornée, garde et preuve distincte des retours |
| RTS sans feedback | Capacité transportée jusqu’au client et distinction dernier ordre/position observée ; aucune fausse estimation |
| Textes libres | Corpus de longueurs médias sur la durée, bornes en octets de bout en bout, prototype inline et réserve qualifiés |
| Génériques de pièce | Référence et moyenne distinctes ; test dédié au capteur ambiant configuré et aux humidités multiples ; exclusions/déduplication des groupes dérivés, qualité et fraîcheur explicites |
| Mémoire/CPU de production | Même corpus, mêmes clients, build release, fenêtres répétées repos/initialisation/charge, maximums et p95 |
| Portée sécurité du POC | Raccord complet au moteur de garde/commandes de production ; le Hub miroir actuel reste en lecture seule pour les états importés |
| Accès distant | Tunnel AgentsRoom réactivé, puis test WSS indépendant de l’accès local |

Un état MQTT reçu n’est pas une preuve que l’appareil a changé récemment. Les retained n’ont pas nécessairement de date d’observation source ; la date locale de réception ne répare pas cette inconnue. Une moyenne calculée sur des valeurs connues retained n’est pas encore une moyenne qualifiée par des TTL métier de production.

<a id="consolidation"></a>

## 14 · Plan de consolidation

Ordre de travail proposé

- **Fixer le périmètre courant.** Révision, processus réellement lancés et sources accessibles.

- **Rattacher les preuves.** Registre des tests, comparatif mémoire et campagne CPU sans extrapolation.

- **Clore les écarts de données.** Descriptions, enums versionnées, textes libres et couverture des sources.

- **Arbitrer les objets virtuels.** Représentation de température/humidité dans une pièce et maintien des canaux secondaires.

- **Raccorder et qualifier les actions.** Commandes natives disponibles, groupes et absence de retour RTS ; tests physiques uniquement dans leur cadre autorisé.

- **Revoir le design consolidé.** Présentation commune après stabilisation des contrats et des limites.

Les étapes de constat, inventaire, mesures et rattachement des preuves sont réalisées dans ce dossier. Les suivantes restent **proposées** : aucune décision d’architecture supplémentaire n’est attribuée au propriétaire.

- **Données complètes :** débloquer Source B et l’initialisation/actualisation HA authentifiée ; ajouter les attributs médias manquants et la qualité sans retour.

- **Contrats de virtuels :** ambiance multicanal + groupes lumière/volets séparés ; sources, membres, règles de calcul et portée de chaque ordre explicites.

- **Actions :** choisir un seul propriétaire par appareil, raccorder les routes et la garde, vérifier sans effet les refus/limites ; une qualification physique ultérieure se fera seulement sur cible neutre autorisée avec état initial restauré.

- **Budgets :** mesurer release avec même corpus avant/après, puis décider inline16/réserve longue et éventuel calcul incrémental sur preuves.

- **Design :** reprendre popups, actions, hiérarchie et couverture dans une interface consolidée, après stabilisation des contrats.

<a id="sources"></a>

## 15 · Sources et documents liés

Sources rattachées

- [Étude mémoire V6](../../preuves/documents/proposition/analyse/catalogue-memoire-v6.html) · contexte de l’analyse existante.

- [Interface du prototype](../../preuves/documents/proposition/analyse/poc-interface-mqtt.html) · interactions et rendu.

- [Mode d’emploi de la sonde MQTT](../../../../tests/experiments/mqtt-live-probe/README.md) · périmètre et commandes documentées.

- [Coque PWA](../../../../tests/experiments/mqtt-live-probe/web-runtime/public/README.md) · chemins statiques, cache et exclusions.

- [Tests client rejouables](../../../../tests/experiments/mqtt-live-probe/web-runtime/poc-controls.test.mjs) · contrats VM et vérifications statiques.

- [Architecture du projet](../../decisions/historique-adr.md) · décisions et garde.

- [Budget de performance](../budget-performance.md) · cadre des mesures.

- [Mesures JSON anonymisées](../../preuves/documents/proposition/analyse/v6/mesures.json) et [registre des contrôles](../../preuves/documents/proposition/analyse/v6/preuves.json) ; exemples et bancs synthétiques dans [bancs/](../../preuves/documents/proposition/analyse/v6/bancs/README.md).

- [Rapport V6-KIMI antérieur](../../preuves/documents/proposition/analyse/catalogue-memoire-v6-KIMI.html) : les passes MQTT restent historiques ; le présent dossier précise les limites des anciens chiffres.

- [Étude enums et mise à jour d’implémentation](../../architecture/enumerations.md) ; [Value](../../../../engine/moli-core/src/value.rs), [PointSpec/Kind](../../../../engine/moli-core/src/spec.rs), [projection et génériques](../../../../tests/experiments/mqtt-live-probe/src/house.rs), [conversion enum](../../../../tests/experiments/mqtt-live-probe/src/house_enums.rs), [tables](../../../../tests/experiments/mqtt-live-probe/src/enum_catalogue.rs), [cache](../../../../tests/experiments/mqtt-live-probe/src/enum_store.rs).

- [Broker borné, retained et fichiers](../../../../tests/experiments/mqtt-live-probe/src/gateway_runtime/broker.rs) ; [test multicanal TCP](../../../../tests/experiments/mqtt-live-probe/src/house_wire_tests.rs) ; [contrats RTS natifs](../../../../plugins/overkiz/src/model.rs).

- [Contrat officiel HA cover](https://contributors.home-assistant.io/core/entities/cover/) : capacités d’ouverture, fermeture, arrêt et position distinctes. [Implémentation officielle mqtt_statestream](https://github.com/home-assistant/core/blob/dev/homeassistant/components/mqtt_statestream/__init__.py) : publication des changements, distincte d’une API de services.

- [Intégration officielle Apple TV](https://github.com/home-assistant/core/blob/dev/homeassistant/components/apple_tv/media_player.py) et [contrat water-heater](https://contributors.home-assistant.io/core/entities/water-heater/) : états, applications et listes de modes. Ces liens de développement peuvent évoluer ; ils documentent le contrat général, pas l’installation privée.

Sources consultées le 27 octobre 2026. Registres et snapshots privés sont exploités uniquement pour des comptages/longueurs agrégés. Aucun nom de pièce réel, identifiant natif, adresse réseau ou URL de tunnel n’est inclus.

[Revenir au début](#haut)
