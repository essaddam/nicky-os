# Relier des appareils sans leur céder les règles de la maison

Chaque intégration traduit un protocole particulier vers le vocabulaire commun de Moli. Un appareil compatible, un pilote présent et un usage réellement qualifié restent trois niveaux de preuve distincts.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Un pilote natif gère les protocoles exigeants ; un profil déclaratif décrit les requêtes, points et écritures que son moteur sait réellement exécuter. Le catalogue fixe les capacités et les limites par famille. Le moteur courant de profils couvre HTTP/HTTPS et les lectures Meross signées, sans promettre MQTT, BLE ou renouvellement OAuth déclaratifs.

L’instance possède ses appareils et accède seulement aux secrets nécessaires. Toute écriture rejoint le hub et la garde. Un profil externe exige l’approbation de son texte exact ; une nouvelle version change ce consentement. Un matériel déjà piloté ailleurs garde un propriétaire explicite : ajouter une découverte ne transfère pas sa radio ou ses sorties.

## Fonctionnement

Vous choisissez une intégration et autorisez ses destinations, identités et capacités. Elle lit, traduit et publie qualité et instants sans inventer les retours absents du matériel. Les contrats simulés vérifient le protocole prévu ; la qualification réelle reste un jalon distinct avant de conclure à l’usage domestique.

Les familles encore à compléter gardent leur voie technique : pont EnOcean, proxy BLE, Music Assistant ou futur adaptateur Matter. Leur présence dans le concept ne livre pas leur raccordement. Si un transport ou un modèle n’est pas couvert, l’intégration reste indisponible au lieu d’utiliser un repli implicite.

## Parcours

1. Vérifier modèle et contrat couvert
2. Autoriser configuration et secrets
3. Lire ou commander via le hub
4. Qualifier l’usage et sa propriété

## Exemple

Le pilote peut envoyer une commande si son contrat le permet. Il ne publie pas ensuite une position certaine calculée seulement depuis l’ordre : l’absence de retour reste visible.

## Catalogue natif et interne : une entrée par famille

37 kinds sont enregistrés dans le binaire, dont profile décrit dans la section suivante. Les 36 autres kinds et le pilote interne lumieres sont détaillés ici. Présence du code, preuve de contrat simulé, qualification matérielle et reprise d’usage sont quatre états distincts ; aucun test n’est rejoué pour cette revue.

<a id="fondations-integration-alexa"></a>

### Amazon Echo et groupes Alexa

**Repère `fondations-integration-alexa` · Raccordement partiel.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

API non officielle de l’application Alexa, sans mot de passe Amazon reçu par Moli. Une connexion humaine livre un jeton gardé au coffre ; lecture/pause, musique recherchée, volume, phrase, annonce et commande sont proposés.

Les groupes doivent publier leur portée complète pour la garde. Observation toutes les trente secondes. Le code publie encore sign_in comme point texte : la cible déplace ce retour sensible dans une passerelle humaine privée avec génération et audit expurgé.

Qualification : Aucun modèle Echo matériel qualifié n’est établi par le README ; l’API peut changer sans préavis.

**Suite et conséquences.** Conserver le connecteur, isoler son autorisation sensible et qualifier groupe/lecteur/opération.

**Limites.**

- Aucun modèle Echo matériel qualifié n’est établi par le README ; l’API peut changer sans préavis.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [plugins/alexa/README.md:3](<../preuves/code/integrations/alexa/README.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alexa/src/lib.rs:1](<../preuves/code/crates/moli-alexa/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1233](<../preuves/code/crates/moli-os/src/main.rs.html#L1233>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-androidtv"></a>

### Android TV et Google TV

**Repère `fondations-integration-androidtv` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Pilote autonome avec identité <instance>:tv et appairage Polo humain, utilisant la bibliothèque commune à Philips. Remote fournit le pilotage observé et Cast les métadonnées ; une coupure donne inconnu, jamais veille supposée.

Le PIN ouvre une tentative de 120 s ; identité RSA et empreinte Remote sont enregistrées ensemble. FIFO quatre, un ordre en vol, volume par touche puis observation. play_media consomme une cible explicite, sans recherche réseau ni repli accueil masquant un refus.

Qualification : Appairage et services réels restent à qualifier après H1 ; lien transmis, application ouverte et programme lu ne sont pas équivalents.

**Suite et conséquences.** Conserver le pilote générique et qualifier séparément chaque niveau de résultat.

**Limites.**

- Appairage et services réels restent à qualifier après H1 ; lien transmis, application ouverte et programme lu ne sont pas équivalents.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:944](<../preuves/code/docs/components/pilotes.md.html#L944>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-androidtv/src/lib.rs:1](<../preuves/code/crates/moli-androidtv/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1236](<../preuves/code/crates/moli-os/src/main.rs.html#L1236>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-ariston"></a>

### Chauffe-eau Ariston NET

**Repère `fondations-integration-ariston` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Cloud Ariston NET pour Velis/Andris medPlantData, au plus quatre appareils. Température, consigne, mode, chauffe, eau disponible et anti-légionelle conservent leur sens métier.

Fournisseur fixe, secrets au coffre. Lectures trois minutes, accélérées pendant confirmation. Chaque ordre part une seule fois dans la file commune ; l’acceptation cloud est suivie d’une relecture sous trois minutes, sinon notice. Le plafond réglé sur l’appareil reste respecté.

Qualification : Fixtures reconstruites et cloud simulé ; aucun chauffe-eau réellement qualifié dans cette documentation.

**Suite et conséquences.** Qualifier chaque opération, en particulier plafond et protection anti-légionelle.

**Limites.**

- Fixtures reconstruites et cloud simulé ; aucun chauffe-eau réellement qualifié dans cette documentation.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:419](<../preuves/code/docs/components/pilotes.md.html#L419>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-ariston/src/lib.rs:1](<../preuves/code/crates/moli-ariston/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1239](<../preuves/code/crates/moli-os/src/main.rs.html#L1239>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-asuswrt"></a>

### Diagnostic ASUSWRT

**Repère `fondations-integration-asuswrt` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Lecture JSON native de santé et clients explicitement choisis, sans administration, scan ni présence. L’inventaire réseau ne représente pas automatiquement des personnes.

login.cgi et hooks appGet.cgi sont fixes, JSON strict sans JavaScript évalué ; pin durable avant secrets. Sélection vide par défaut, trente-deux clients et 139 points au plus. Les capacités restaurées demeurent définies mais Null avant mesure fraîche ; cycles, cookies et rétablissements sont bornés.

Le contrat JSON actuel ne publie pas de température : les routes amont concernées renvoient du JavaScript. CPU dérivé de ticks compatibles, mémoire KiB convertie en octets et débit B/s calculé sur delta monotone ; aucune association n’est déduite de isOnline/isWL.

Qualification : Contrats synthétiques seulement ; aucun firmware matériel qualifié avant H1.

**Suite et conséquences.** Conserver le diagnostic RO et qualifier unités, identité et association sans reprendre la présence.

**Limites.**

- Contrats synthétiques seulement ; aucun firmware matériel qualifié avant H1.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/reseau.md:118](<../preuves/code/docs/components/reseau.md.html#L118>) Périmètre, fonctionnement et limites documentés.
- [docs/superpowers/plans/2026-10-21-asuswrt-lecture.md:15](<../preuves/code/docs/superpowers/plans/2026-10-21-asuswrt-lecture.md.html#L15>) Plan relu : contrat précis, limites et preuves distinctes du matériel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-asuswrt/src/lib.rs:1](<../preuves/code/crates/moli-asuswrt/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1242](<../preuves/code/crates/moli-os/src/main.rs.html#L1242>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-bambu"></a>

### Imprimantes Bambu et AMS

**Repère `fondations-integration-bambu` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le pilote fusionne les deltas MQTT TLS des A1/P1/X1 ; AMS et bobine externe deviennent des appareils par série/emplacement. Un delta incomplet n’efface pas un filament encore connu.

Pin avant code d’accès, secrets au coffre et rapport complet périodique. Lumière commandable ; pause/reprise/arrêt sont Control et gardés pour l’agent. La cible conserve l’absence de lancement autonome d’impression et distingue fraîcheur des sous-systèmes et état cache.

Qualification : AMS et rapports sont documentés mais non vus réellement dans le dossier de cette famille.

**Suite et conséquences.** Qualifier imprimante et AMS séparément, avec autorité humaine des opérations de machine.

**Limites.**

- AMS et rapports sont documentés mais non vus réellement dans le dossier de cette famille.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:449](<../preuves/code/docs/components/pilotes.md.html#L449>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-bambu/src/lib.rs:1](<../preuves/code/crates/moli-bambu/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1245](<../preuves/code/crates/moli-os/src/main.rs.html#L1245>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-cast"></a>

### Récepteurs vidéo Google Cast

**Repère `fondations-integration-cast` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Activation explicite de chaque récepteur, sans publication automatique à la découverte. La propriété exclusive exclut les TV et propriétaires externes déclarés, sans arbitrage automatique.

mDNS privé borné trois secondes, sélection d’une génération exacte, activation et pin durables au coffre. FIFO quatre et générations activation/connexion capturées dès admission. Média exige session observée ; volume utilise le receiver avec réponse corrélée. Révoquer ferme les ordres non émis et retire l’appareil.

Qualification : Contrats synthétiques uniquement ; zéro appareil réel qualifié. La réservation externe Music Assistant ne prouve pas sa présence dans main.

**Suite et conséquences.** Conserver l’exclusivité et DELETE 200 avec vue confirmée, corrigé après revue.

**Limites.**

- Contrats synthétiques uniquement ; zéro appareil réel qualifié. La réservation externe Music Assistant ne prouve pas sa présence dans main.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/superpowers/specs/2026-10-21-cast-design.md:3](<../preuves/code/docs/superpowers/specs/2026-10-21-cast-design.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-cast/src/lib.rs:1](<../preuves/code/crates/moli-cast/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1248](<../preuves/code/crates/moli-os/src/main.rs.html#L1248>) Raccordement actuel du pilote dans le binaire.
- [crates/moli-cast/src/driver.rs:121](<../preuves/code/crates/moli-cast/src/driver.rs.html#L121>) FIFO et générations.
- [crates/moli-cast/src/ownership.rs:31](<../preuves/code/crates/moli-cast/src/ownership.rs.html#L31>) Propriété explicite.

<a id="fondations-integration-demo"></a>

### Maison de démonstration sans réseau

**Repère `fondations-integration-demo` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le démonstrateur publie appareils et points fictifs avec les mêmes contrats que les pilotes imités. Il simule ordres, groupes, énergie, climats et travaux sans aucun accès matériel.

L’interface consomme les surfaces ordinaires ; chaque fixture indique son pilote imité. demo=true admet des visiteurs mais refuse les pilotes réels et les changements durables affectant les visiteurs suivants. La cible conserve données, jetons et stockage distincts d’une vraie installation.

Qualification : Une simulation ne prouve ni protocole, ni consommation, ni sûreté d’une maison réelle.

**Suite et conséquences.** Garder un démonstrateur pédagogique reproductible et clairement identifié.

**Limites.**

- Une simulation ne prouve ni protocole, ni consommation, ni sûreté d’une maison réelle.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [plugins/demo/README.md:3](<../preuves/code/integrations/demo/README.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-demo/src/lib.rs:1](<../preuves/code/crates/moli-demo/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1251](<../preuves/code/crates/moli-os/src/main.rs.html#L1251>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-esphome"></a>

### Satellites vocaux ESPHome

**Repère `fondations-integration-esphome` · Raccordement partiel.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le client actuel vise les satellites vocaux par API native TCP 6053 chiffrée Noise. Volume, sourdine et phase de voix sont observés ; ce n’est pas encore une intégration universelle ESPHome.

Connexion permanente, pings, silence borné et reconnexion progressive ; clé API au coffre. Les messages audio ne couvrent pas les annonces Bluetooth Xiaomi. La cible réutilise seulement les primitives adaptées puis ajoute un adaptateur d’annonces distinct, sans déguiser les capteurs en satellites vocaux.

Qualification : Le README décrit un répondeur utilisant les mêmes primitives ; cette preuve ne qualifie pas toute version matérielle ESPHome.

**Suite et conséquences.** Conserver l’audio et développer BLE sous contrat chiffré séparé.

**Limites.**

- Le README décrit un répondeur utilisant les mêmes primitives ; cette preuve ne qualifie pas toute version matérielle ESPHome.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [plugins/esphome/README.md:3](<../preuves/code/integrations/esphome/README.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-esphome/src/lib.rs:1](<../preuves/code/crates/moli-esphome/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1254](<../preuves/code/crates/moli-os/src/main.rs.html#L1254>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-frigate"></a>

### Frigate : événements, réglages et images

**Repère `fondations-integration-frigate` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Frigate publie mouvement, objets, réglages et santé du serveur sur MQTT ; les images sont fournies par HTTP à la demande. Le commentaire de module « No HTTP » est incomplet face au code.

Les changements detection/recording/snapshots passent sous garde et sont refusés sans broker. Le nom de caméra Frigate est l’identité : le renommer demande une correspondance explicite. La cible garde JPEG hors abonnement MQTT, destination d’images configurée et authentification broker dès que l’installation l’exige.

Qualification : Frigate historiquement vu ; l’absence d’option d’authentification MQTT limite les déploiements.

**Suite et conséquences.** Aligner commentaire et contrat sur les images effectivement accessibles.

**Limites.**

- Frigate historiquement vu ; l’absence d’option d’authentification MQTT limite les déploiements.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:395](<../preuves/code/docs/components/pilotes.md.html#L395>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-frigate/src/lib.rs:1](<../preuves/code/crates/moli-frigate/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1257](<../preuves/code/crates/moli-os/src/main.rs.html#L1257>) Raccordement actuel du pilote dans le binaire.
- [crates/moli-frigate/src/lib.rs:62](<../preuves/code/crates/moli-frigate/src/lib.rs.html#L62>) Source d’image HTTP effective.

<a id="fondations-integration-helpers"></a>

### Aides et pilotes métier internes

**Repère `fondations-integration-helpers` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Les aides typées réutilisent garde et journal. Valeur cache, bouton événementiel, compteur, minuteur et valeur temporelle sont des contrats différents, pas des booléens interchangeables.

Bouton sans état restauré ; compteur/minuteur avec génération et reçus durables avant acquittement ; temporel distingue civil et instant avec fuseau. Le registre doit aussi couvrir les propriétaires internes énergie/personnes sans les compter comme nouveaux kinds configurables. Une projection state.json ne remplace pas l’autorité métier.

Qualification : Une preuve de primitive logicielle ne confirme pas les effets physiques du graphe déclenché.

**Suite et conséquences.** Conserver reçus, définitions et groupes cohérents de restauration.

**Limites.**

- Une preuve de primitive logicielle ne confirme pas les effets physiques du graphe déclenché.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:737](<../preuves/code/docs/components/pilotes.md.html#L737>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-helpers/src/lib.rs:1](<../preuves/code/crates/moli-helpers/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1260](<../preuves/code/crates/moli-os/src/main.rs.html#L1260>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-host"></a>

### Hôte Linux et ordinateurs de la maison

**Repère `fondations-integration-host` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

La santé hôte vient de /proc et /sys, sans socket Docker. Les autres ordinateurs sont suivis/réveillés et l’agent Windows sortant transmet des rapports puis reçoit des ordres.

Puissance/redémarrage/veille sont Control ; l’accès distant demande le code humain à chaque activation. Le jeton reste au PC et son hash côté maison. infra.json provient d’un script opérateur non fourni : le catalogue ne promet pas son installation. Rapports périmés et ordres non rejoués doivent être explicites.

Qualification : Hôte Linux et PC Windows documentés comme vus ; autres OS et états de veille restent à qualifier.

**Suite et conséquences.** Documenter installation et récupération du PC séparément de la sauvegarde du cœur.

**Limites.**

- Hôte Linux et PC Windows documentés comme vus ; autres OS et états de veille restent à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:713](<../preuves/code/docs/components/pilotes.md.html#L713>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-host/src/lib.rs:1](<../preuves/code/crates/moli-host/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1263](<../preuves/code/crates/moli-os/src/main.rs.html#L1263>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-huawei-lte"></a>

### Huawei LTE HiLink

**Repère `fondations-integration-huawei-lte` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Client XML de diagnostic, signaux radio, trafic et connexion, sans SMS ni identifiants mobiles publiés. SIM absente ou connexion non prouvée n’émet pas de trafic frais.

Routes et login type4 choisis explicitement, sans essais de toutes les variantes. TLS épinglé avant secrets ; cookies/jetons et rétablissement bornés. Onze points au plus. Les grands compteurs ne sont pas convertis en faux entiers exacts ; baisse ou reconnexion réinitialise la référence de débit.

Qualification : Fixtures synthétiques ; schéma et firmware matériel attendent H1.

**Suite et conséquences.** Conserver diagnostic RO, unités observées et absence de déduction de présence.

**Limites.**

- Fixtures synthétiques ; schéma et firmware matériel attendent H1.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/reseau.md:140](<../preuves/code/docs/components/reseau.md.html#L140>) Périmètre, fonctionnement et limites documentés.
- [docs/superpowers/plans/2026-10-21-huawei-lte-lecture.md:16](<../preuves/code/docs/superpowers/plans/2026-10-21-huawei-lte-lecture.md.html#L16>) Plan relu : contrat précis, limites et preuves distinctes du matériel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-huawei-lte/src/lib.rs:1](<../preuves/code/crates/moli-huawei-lte/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1266](<../preuves/code/crates/moli-os/src/main.rs.html#L1266>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-hue"></a>

### Philips Hue et groupes de pièces

**Repère `fondations-integration-hue` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

CLIP v2 local charge les ressources puis suit SSE. Appairage par bouton physique, clé et pin au coffre ; une empreinte différente refuse la liaison.

UUID stable, lumières/capteurs/boutons/batteries ; membres publiés pour la garde des groupes. Pièces écrivables et zones RO selon le contrat courant. Les effets suivent les capacités annoncées. Flux muet/excessif provoque rechargement ; lampe coupée au mur n’est jamais un éclairage confirmé.

Qualification : Pont CLIP v2 et fixtures réelles documentés ; tous les effets et générations d’ampoules ne sont pas qualifiés.

**Suite et conséquences.** Conserver le groupement Hue et présenter les luminaires composites comme une autre couche.

**Limites.**

- Pont CLIP v2 et fixtures réelles documentés ; tous les effets et générations d’ampoules ne sont pas qualifiés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:191](<../preuves/code/docs/components/pilotes.md.html#L191>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-hue/src/lib.rs:1](<../preuves/code/crates/moli-hue/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1269](<../preuves/code/crates/moli-os/src/main.rs.html#L1269>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-igd"></a>

### Passerelles internet UPnP IGD

**Repère `fondations-integration-igd` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le pilote RO donne connexion, adresse publique, durée et débit de ligne. Aucun débit instantané n’est fabriqué depuis des compteurs de box jugés non fiables.

Adresse apprise, description humaine, recherche et annonces SSDP servent la découverte. Série prioritaire sur UDN variable ; déplacement journalisé sans réécriture de configuration. La cible garde source SSDP/identité vérifiées et un remplacement explicite, sans ajouter NAT ou ouverture de port à cette lecture.

Qualification : Livebox réellement documentée ; les autres marques restent à établir.

**Suite et conséquences.** Préserver l’identité et traiter la migration d’étiquette/historique de l’ancien UDN.

**Limites.**

- Livebox réellement documentée ; les autres marques restent à établir.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:681](<../preuves/code/docs/components/pilotes.md.html#L681>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-igd/src/lib.rs:1](<../preuves/code/crates/moli-igd/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1272](<../preuves/code/crates/moli-os/src/main.rs.html#L1272>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-ipp"></a>

### Imprimantes réseau IPP

**Repère `fondations-integration-ipp` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

IPP décrit état, cartouches et travaux ; le dashboard envoie images/pages rendues dans une file RAM bornée. Un worker transmet, car l’impression peut prendre plusieurs minutes.

Pages plafonnées, file trente-deux Mio et arrêt par époque ; identify/cancel portent Control. La cible distingue mis en file, envoyé et imprimé, conserve papier/bourrage fidèles et ne rejoue pas une ancienne file après redémarrage. Un niveau d’encre zéro n’est pas corrigé par supposition.

Qualification : Canon MG3600 et réponses réelles documentées ; IPP Everywhere ne qualifie pas toutes les particularités.

**Suite et conséquences.** Conserver bornes RAM et niveaux de résultat distincts.

**Limites.**

- Canon MG3600 et réponses réelles documentées ; IPP Everywhere ne qualifie pas toutes les particularités.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:702](<../preuves/code/docs/components/pilotes.md.html#L702>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-ipp/src/lib.rs:1](<../preuves/code/crates/moli-ipp/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1275](<../preuves/code/crates/moli-os/src/main.rs.html#L1275>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-landroid"></a>

### Worx Landroid filaires

**Repère `fondations-integration-landroid` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Cloud Worx OAuth puis MQTT websocket pour les filaires protocole 0, pas les Vision protocole 1. Numéro de série stable et huit tondeuses maximum.

Brokers/sujets validés, identifiants refusés et quotas imposent attente sans bloquer le compte. FIFO quatre, un ordre en vol, publication unique QoS1. PUBACK confirme le broker ; l’état doit suivre sous une minute. Départ et planning sont Control ; délai de pluie garde son contrat.

Qualification : Fixtures et broker simulés ; aucun modèle matériel qualifié par le tableau courant.

**Suite et conséquences.** Qualifier départ, retour base et effets du planning séparément.

**Limites.**

- Fixtures et broker simulés ; aucun modèle matériel qualifié par le tableau courant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:472](<../preuves/code/docs/components/pilotes.md.html#L472>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-landroid/src/lib.rs:1](<../preuves/code/crates/moli-landroid/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1278](<../preuves/code/crates/moli-os/src/main.rs.html#L1278>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-moonraker"></a>

### Klipper natif : état riche et commandes limitées

**Repère `fondations-integration-moonraker` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le pilote natif lit forme Klipper, outils, plateau, enceinte, filaments, travail et vignette. Le profil RO reste une option de lecture simple.

Requête groupée et cadence adaptée à impression/repos ; métadonnées/totaux à leur rythme utile. Hostname identifie la machine et doit rester stable. Lumière commandable ; pause/reprise/annulation sont Control. Lancement d’impression exclu car le plateau doit être vérifié ; vignette n’est pas une caméra.

Qualification : Snapmaker U1 et fixtures réelles documentés ; autres variantes à qualifier.

**Suite et conséquences.** Choisir natif riche ou profil RO, sans deux propriétaires du même usage.

**Limites.**

- Snapmaker U1 et fixtures réelles documentés ; autres variantes à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:521](<../preuves/code/docs/components/pilotes.md.html#L521>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-moonraker/src/lib.rs:1](<../preuves/code/crates/moli-moonraker/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1281](<../preuves/code/crates/moli-os/src/main.rs.html#L1281>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-netatmo"></a>

### Météo Netatmo et OAuth durable

**Repère `fondations-integration-netatmo` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Station, extérieur et pluie sont lus par pilote natif ; HTTP 200 ne rafraîchit pas une ancienne date source. L’autorisation read_station appartient à une session PIN exacte.

State à usage unique, origine configurée et retour GET statique puis POST same-origin conservent les protections de cookie. Jeu de jetons durable en une entrée avant usage ; rotation ambiguë après envoi exige reconnexion humaine. Périmés/absents deviennent Null/hors ligne même pendant lecture lente/backoff.

Qualification : Contrats synthétiques ; aucun module réellement qualifié avant H1.

**Suite et conséquences.** Conserver les mesures physiques sans substitution par prévisions et qualifier OAuth/dates/modèles.

**Limites.**

- Contrats synthétiques ; aucun module réellement qualifié avant H1.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:531](<../preuves/code/docs/components/pilotes.md.html#L531>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-netatmo/src/lib.rs:1](<../preuves/code/crates/moli-netatmo/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1295](<../preuves/code/crates/moli-os/src/main.rs.html#L1295>) Raccordement actuel du pilote dans le binaire.
- [crates/moli-netatmo/src/observed.rs:40](<../preuves/code/crates/moli-netatmo/src/observed.rs.html#L40>) Fraîcheur source et expiration.

<a id="fondations-integration-netgear"></a>

### Diagnostic Netgear SOAP

**Repère `fondations-integration-netgear` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

SOAP fixe et authentification explicitement choisie, sans scan ni activation de Traffic Meter. Identité par série au coffre et clients sélectionnés, jamais déduits en personnes.

Trente-deux clients, inventaire 512, sous-ensemble 101 points ; bornes du registre conservées après sélection. Une méthode facultative absente est mémorisée par session. Un compteur sans unité vérifiée reste inconnu ; une liste attachée ne prouve pas l’association actuelle. Les autres erreurs invalident le cycle.

Qualification : Transports scriptés et serveurs synthétiques uniquement ; aucun firmware réel qualifié.

**Suite et conséquences.** Qualifier unité, identité et inventaire à H1 sans reprendre la présence.

**Limites.**

- Transports scriptés et serveurs synthétiques uniquement ; aucun firmware réel qualifié.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/netgear.md:7](<../preuves/code/docs/components/netgear.md.html#L7>) Périmètre, fonctionnement et limites documentés.
- [docs/superpowers/plans/2026-10-20-netgear-lecture.md:14](<../preuves/code/docs/superpowers/plans/2026-10-20-netgear-lecture.md.html#L14>) Plan relu : contrat précis, limites et preuves distinctes du matériel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-netgear/src/lib.rs:1](<../preuves/code/crates/moli-netgear/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1296](<../preuves/code/crates/moli-os/src/main.rs.html#L1296>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-nuki"></a>

### Serrures Nuki derrière pont matériel

**Repère `fondations-integration-nuki` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Pont HTTP local avec jeton haché et lecture du cache pour préserver la pile. Le numéro Nuki est stable ; observed garde l’heure du dernier contact du pont avec la serrure.

Verrouillage et ouverture sont séparés : déverrouiller/tirer le pêne reste sensible dans toutes les pièces. Une requête en vol, abandon vérifié avant émission avec plain_if, aucun rejeu de réponse perdue. Opener est ignoré ; un état relu ne rajeunit pas sa source.

Qualification : Fixture reconstruite, pas de pont/serrure qualifié ; le jeton haché est documenté déprécié.

**Suite et conséquences.** Conserver l’ouverture gardée et traiter un transport chiffré dans un lot qualifié distinct.

**Limites.**

- Fixture reconstruite, pas de pont/serrure qualifié ; le jeton haché est documenté déprécié.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:565](<../preuves/code/docs/components/pilotes.md.html#L565>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-nuki/src/lib.rs:1](<../preuves/code/crates/moli-nuki/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1299](<../preuves/code/crates/moli-os/src/main.rs.html#L1299>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-overkiz"></a>

### Somfy TaHoma et Connectivity Kit

**Repère `fondations-integration-overkiz` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Classes RTS/OGP explicitement couvertes, route locale épinglée ou cloud Somfy. Connectivity Kit n’est pas supposé posséder une API locale ; RTS sans retour ne publie aucune position inventée.

deviceURL stable ; apply envoyé une fois, FIFO huit et seize attentes au plus. COMPLETED confirme l’exécution, sinon accepté puis suivi/notice. Les lectures consommantes et sessions ne rejouent jamais l’ordre. Perte après envoi devient incertaine ; quotas mettent lectures et ordres en pause.

Qualification : Box simulées et fixtures de spécification ; routes matérielles non qualifiées.

**Suite et conséquences.** Conserver le suivi d’exécution et valider un propriétaire par usage avant transfert.

**Limites.**

- Box simulées et fixtures de spécification ; routes matérielles non qualifiées.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:577](<../preuves/code/docs/components/pilotes.md.html#L577>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-overkiz/src/lib.rs:1](<../preuves/code/crates/moli-overkiz/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1302](<../preuves/code/crates/moli-os/src/main.rs.html#L1302>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-philips"></a>

### Téléviseurs Philips et Android historique

**Repère `fondations-integration-philips` · Raccordement partiel.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

JointSpace conserve alimentation/audio/Ambilight ; Remote et Cast couvrent applications et médias. Le générique Android ne casse pas les signatures ni ne double la propriété de cette télé.

Identifiants JointSpace et identité Android importée restent distincts des nouveaux Polo. Le code identifie encore la télé par host ; changer DHCP peut créer un nouvel appareil. Cible : identité native persistante qualifiée et migration des références avant suivi d’adresse, sans adopter une autre télé silencieusement.

Qualification : Philips Google TV documentée en lecture ; toutes les commandes/réveils/apps ne sont pas qualifiés.

**Suite et conséquences.** Préserver le constructeur et corriger son identité par migration explicite.

**Limites.**

- Philips Google TV documentée en lecture ; toutes les commandes/réveils/apps ne sont pas qualifiés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:372](<../preuves/code/docs/components/pilotes.md.html#L372>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-philips/src/lib.rs:1](<../preuves/code/crates/moli-philips/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1305](<../preuves/code/crates/moli-os/src/main.rs.html#L1305>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-phones"></a>

### Téléphones : rapports et notifications

**Repère `fondations-integration-phones` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Le téléphone rapporte batterie, charge, Wi-Fi, position et présence vers sa maison. Son jeton est au trousseau ; seul son hash reste serveur et sa route de rapports est limitée.

Enregistrement depuis session autorisée et maison apprise d’une position précise sur Wi-Fi déclaré. Expo/Apple sont des fournisseurs de notification explicites. La cible sépare révocation serveur, arrêt du suivi/géofences, effacement SecureStore et purge des anciennes données ; désinstaller l’app ne garantit pas tout cela côté maison.

Qualification : iPhone documenté utilisé ; Android et modes arrière-plan de chaque OS restent à qualifier.

**Suite et conséquences.** Conserver la portée du jeton et classifier toutes les sorties assistant.

**Limites.**

- iPhone documenté utilisé ; Android et modes arrière-plan de chaque OS restent à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [plugins/phones/README.md:3](<../preuves/code/integrations/phones/README.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-phones/src/lib.rs:1](<../preuves/code/crates/moli-phones/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1308](<../preuves/code/crates/moli-os/src/main.rs.html#L1308>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-presence"></a>

### Présence Wi-Fi par voisinage

**Repère `fondations-integration-presence` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

UDP et ARP de l’hôte repèrent des téléphones choisis puis appliquent une temporisation d’absence. Cette source historique est distincte des nouveaux inventaires réseau RO.

Réseau /24–/30 et MAC donnés dans configuration privée. Pas d’absence au démarrage avant temporisation ; machines par IP ont un contrat différent. La cible conserve cette estimation sans lui attribuer l’autorité d’ouverture ou désarmement ; sommeil Wi-Fi, MAC privées, VLAN et répéteurs restent des limites visibles.

Qualification : Téléphones Wi-Fi documentés vus, sans garantie universelle de détection.

**Suite et conséquences.** Conserver jusqu’à une fusion de présence définie et qualifiée.

**Limites.**

- Téléphones Wi-Fi documentés vus, sans garantie universelle de détection.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:793](<../preuves/code/docs/components/pilotes.md.html#L793>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-presence/src/lib.rs:1](<../preuves/code/crates/moli-presence/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1315](<../preuves/code/crates/moli-os/src/main.rs.html#L1315>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-reolink"></a>

### Reolink : images, détections et parole

**Repère `fondations-integration-reolink` · Raccordement partiel.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

HTTPS épinglé avant identifiants fournit détections et images. Le code dépasse le vieux libellé RO : say existe sur les canaux avec haut-parleur et des chemins talk/listen/door réagissent aux visites.

UID privilégié, canaux endormis conservés, panne station rend détections inconnues. Images à la demande sans verrou réseau. La cible classe parole et réponse de porte comme effets distincts, avec origine, garde, délai et non-rejeu ; elle ne masque pas ces routines sous une intégration annoncée seulement lectrice.

Qualification : Home Hub/caméras/sonnette vus historiquement ; leur preuve ne qualifie pas automatiquement say et interphone.

**Suite et conséquences.** Réconcilier catalogue/code et qualifier détection, image, parole et dialogue séparément.

**Limites.**

- Home Hub/caméras/sonnette vus historiquement ; leur preuve ne qualifie pas automatiquement say et interphone.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:248](<../preuves/code/docs/components/pilotes.md.html#L248>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-reolink/src/lib.rs:1](<../preuves/code/crates/moli-reolink/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1322](<../preuves/code/crates/moli-os/src/main.rs.html#L1322>) Raccordement actuel du pilote dans le binaire.
- [crates/moli-reolink/src/lib.rs:313](<../preuves/code/crates/moli-reolink/src/lib.rs.html#L313>) Point say conditionnel effectif.

<a id="fondations-integration-reservations"></a>

### Calendriers ICS en lecture

**Repère `fondations-integration-reservations` · Raccordement partiel.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

URL HTTPS au coffre fournie par l’humain, cinq fenêtres planifiées et occurrences sans rejeu au démarrage. Aucun accès direct à une serrure.

Lien personne/réservation édité humainement. La fraîcheur reste vérifiée jusqu’à émission ; annulation/hors-ligne/expiration retire les droits même à un cookie ou ordre déjà pris. Limites du compte et de réservation sont indépendantes ; une ouverture attend toujours l’autorité PIN habituelle.

Qualification : Présence du connecteur ne qualifie pas chaque fournisseur ICS ni ses calendriers particuliers.

**Suite et conséquences.** Garder fenêtres éphémères et sauvegarder ensemble leurs liens de personnes.

**Limites.**

- Présence du connecteur ne qualifie pas chaque fournisseur ICS ni ses calendriers particuliers.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:981](<../preuves/code/docs/components/pilotes.md.html#L981>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-reservations/src/lib.rs:1](<../preuves/code/crates/moli-reservations/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1325](<../preuves/code/crates/moli-os/src/main.rs.html#L1325>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-roborock"></a>

### Aspirateurs Roborock dans Mi Home

**Repère `fondations-integration-roborock` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

miIO UDP local avec jeton humain, hello pour identité/horloge puis miIO.info confirmant un aspirateur. Les appareils de l’app Roborock moderne ne sont pas implicitement compatibles.

Un autre did à la même adresse bloque ; paquets vérifiés avant déchiffrement. Quatre ordres, un échange en vol, abandon avant envoi et émission unique. Silence après émission signifie peut-être parti/non confirmé, jamais retry physique. start/pause/stop/home sont Control ; les lectures accélèrent pendant le travail.

Qualification : Aspirateur UDP simulé et fixtures reconstruites ; pas de S6 matériel qualifié.

**Suite et conséquences.** Conserver Mi Home et qualifier identité et commandes sur cible neutre.

**Limites.**

- Aspirateur UDP simulé et fixtures reconstruites ; pas de S6 matériel qualifié.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:269](<../preuves/code/docs/components/pilotes.md.html#L269>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-roborock/src/lib.rs:1](<../preuves/code/crates/moli-roborock/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1328](<../preuves/code/crates/moli-os/src/main.rs.html#L1328>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-samsung"></a>

### Téléviseurs Samsung Tizen

**Repère `fondations-integration-samsung` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

WebSocket TLS pour touches/applications et SOAP local pour audio absolu. WoL allume, une touche explicite éteint ; silence n’est pas une veille présumée.

Pin durable avant jeton, device.id au coffre indépendant du nom/IP. Aucune URL issue de réponse ne choisit une destination. FIFO quatre, un ordre en vol, vérification après connexion et aucun rejeu. État vient des observations ; pas de texte libre/URL/touche maintenance ni application courante inventée.

Qualification : Contrats TLS/SOAP synthétiques ; aucun modèle réel qualifié.

**Suite et conséquences.** Qualifier modèle, firmware, audio UPnP et réveil séparément.

**Limites.**

- Contrats TLS/SOAP synthétiques ; aucun modèle réel qualifié.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:314](<../preuves/code/docs/components/pilotes.md.html#L314>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-samsung/src/lib.rs:1](<../preuves/code/crates/moli-samsung/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1331](<../preuves/code/crates/moli-os/src/main.rs.html#L1331>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-sonos"></a>

### Sonos et annonces locales

**Repère `fondations-integration-sonos` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Lecteur par UPnP/SOAP local ; annonces Piper diffusées en clip audio TLS avec WAV temporaire imprévisible. Une annonce demeure une commande gardée, texte borné et certificat épinglé.

Le code ajoute quiet : les annonces sont suspendues quel que soit l’appelant jusqu’à arrêt/expiration. L’acquittement rapide ne confirme pas la parole finale ; un échec ultérieur reste signalé. La cible conserve cette priorité locale, sépare musique multi-pièces et lecteur simple, et ne suppose pas les groupes Sonos déjà gérés.

Qualification : Sonos Beam documentée vue ; toutes variantes de clip/modèle restent à qualifier.

**Suite et conséquences.** Conserver lecture/annonces et éviter une double propriété avec le système musical.

**Limites.**

- Sonos Beam documentée vue ; toutes variantes de clip/modèle restent à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:342](<../preuves/code/docs/components/pilotes.md.html#L342>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-sonos/src/lib.rs:1](<../preuves/code/crates/moli-sonos/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1335](<../preuves/code/crates/moli-os/src/main.rs.html#L1335>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-tapo"></a>

### Ampoules et prises Tapo KLAP

**Repère `fondations-integration-tapo` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

KLAP v2 local utilise un auth_hash du compte au coffre, sans mot de passe brut. Les capacités lumière viennent du modèle et ne sont pas déduites du nom commercial.

La poignée prouve connaissance de clé. Relocalisation combine MAC et même device_id : une autre ampoule du compte ne suffit pas. Couleur/température et coupure murale restent distinguées ; la cible conserve capacités observées, reconnexion bornée et remplacement explicite à adresse identique.

Qualification : Comparaison KLAP à python-kasa documentée, mais L530 reste non qualifiée réellement.

**Suite et conséquences.** Qualifier modèle et effets sans adopter silencieusement une autre ampoule.

**Limites.**

- Comparaison KLAP à python-kasa documentée, mais L530 reste non qualifiée réellement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:648](<../preuves/code/docs/components/pilotes.md.html#L648>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-tapo/src/lib.rs:1](<../preuves/code/crates/moli-tapo/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1338](<../preuves/code/crates/moli-os/src/main.rs.html#L1338>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-telegram"></a>

### Notifications Telegram sortantes

**Repère `fondations-integration-telegram` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

notify envoie aux chats configurés par API Bot, sans relais. Le canal d’automatisme reste une commande gardée/journalisée ; la réception n’est pas faite.

Le jeton vient de token_file tmpfs monté RO et non du coffre : la cible ne prétend donc pas une centralisation déjà totale. Destinataires explicitement autorisés et consentement d’envoi externe sont conservés. Toute migration de secret garde l’ancien jeton sans affichage ; une conversation entrante demanderait identité et contrat séparés.

Qualification : Bot et destinataire documentés vérifiés ; pas de preuve de dialogue entrant.

**Suite et conséquences.** Maintenir le canal sortant et documenter token_file comme secret opérateur.

**Limites.**

- Bot et destinataire documentés vérifiés ; pas de preuve de dialogue entrant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [plugins/telegram/README.md:3](<../preuves/code/integrations/telegram/README.md.html#L3>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-telegram/src/lib.rs:1](<../preuves/code/crates/moli-telegram/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1341](<../preuves/code/crates/moli-os/src/main.rs.html#L1341>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-tuya"></a>

### Tuya local d’abord et cloud RO

**Repère `fondations-integration-tuya` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Versions locales 3.3/3.4/3.5 après import des clés/DP ; appareils pile sans LAN restent lus par cloud configuré. Écritures cloud refusées, protocole 3.1 exclu.

L’import sépare coffre et tuya.json sans clé. DP typés autorisent seulement booléens/nombres/enums. UDP ne rétrograde pas une version prouvée ; recherche par clé vérifie l’appareil. Commande avant ConnAck refusée. La cible garde une fraîcheur propre au cloud sans l’assimiler à une preuve locale et n’expose aucun texte libre arbitraire.

Qualification : Prises locales avec écriture et capteurs cloud documentés vus ; chaque DP/modèle reste à qualifier.

**Suite et conséquences.** Conserver import secret et compatibilité par version explicite.

**Limites.**

- Prises locales avec écriture et capteurs cloud documentés vus ; chaque DP/modèle reste à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:215](<../preuves/code/docs/components/pilotes.md.html#L215>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-tuya/src/lib.rs:1](<../preuves/code/crates/moli-tuya/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1344](<../preuves/code/crates/moli-os/src/main.rs.html#L1344>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-twinkly"></a>

### Lumières Twinkly locales v1

**Repère `fondations-integration-twinkly` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Marche, luminosité et RGB statique direct sur variantes compatibles, sans film de secours ni effets/playlists implicites. IPv4 et MAC sont validées par l’humain.

Challenge/login/verify produisent un jeton RAM ; huit ordres et un échange en vol respectent échéance/abandon. Seule relecture publie l’effet. Allumer reprend un mode compatible observé/choisi sinon refuse. Verify pouvant affecter une autre session, le propriétaire unique doit être désigné avant même le login réel.

Qualification : Contrats synthétiques ; authentification matérielle également soumise à H1.

**Suite et conséquences.** Conserver le périmètre statique et qualifier firmware avant tout nouvel effet.

**Limites.**

- Contrats synthétiques ; authentification matérielle également soumise à H1.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:811](<../preuves/code/docs/components/pilotes.md.html#L811>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-twinkly/src/lib.rs:1](<../preuves/code/crates/moli-twinkly/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1347](<../preuves/code/crates/moli-os/src/main.rs.html#L1347>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-voltalis"></a>

### Chauffage fil pilote Voltalis

**Repère `fondations-integration-voltalis` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Radiateurs VX_WIRE et programmes sont commandés par cloud ; VX_RELAY chauffe-eau reste RO, faute de protocole d’écriture établi. Fournisseur fixe et compte au coffre.

Lectures et joignabilité ont leurs cadences. Réglage manuel complet envoyé une fois, dans l’ordre et avant échéance ; réponse cloud suivie d’une relecture sous deux minutes, sinon notice. Mode/preset/consigne/programme portent Control. Renouveler une session ne rejoue pas un effet, quotas mettent en pause.

Qualification : Cloud simulé et fixtures reconstruites ; pas de radiateurs matériels qualifiés.

**Suite et conséquences.** Conserver l’autorité humaine et qualifier modes/programmes/plages sur appareils.

**Limites.**

- Cloud simulé et fixtures reconstruites ; pas de radiateurs matériels qualifiés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:660](<../preuves/code/docs/components/pilotes.md.html#L660>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-voltalis/src/lib.rs:1](<../preuves/code/crates/moli-voltalis/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1350](<../preuves/code/crates/moli-os/src/main.rs.html#L1350>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-wyoming"></a>

### Supervision Wyoming sans appropriation de la voix

**Repère `fondations-integration-wyoming` · Qualification restante.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Piper, Whisper et openWakeWord sont supervisés par describe/info, sans audio. Le codec partagé reste utilisé par les fonctions vocales existantes ; aucun transfert de propriété de la chaîne voix n’est implicite.

Instance/service stable, hôte/port humains. Une sonde ouvre/demande/vérifie/ferme sous délai global ; header et JSON bornés, binaire refusé avant allocation. Métadonnées triées/dédupliquées/effacées après panne ; prochaine sonde après période entière, pas de rafale.

Qualification : 735 tests historiques sur base 835d9b8 sont consignés, sans qualifier services installés ni main actuel.

**Suite et conséquences.** Conserver supervision RO et qualifier chaque service réel séparément sans audio.

**Limites.**

- 735 tests historiques sur base 835d9b8 sont consignés, sans qualifier services installés ni main actuel.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/wyoming.md:5](<../preuves/code/docs/components/wyoming.md.html#L5>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-wyoming/src/lib.rs:1](<../preuves/code/crates/moli-wyoming/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1353](<../preuves/code/crates/moli-os/src/main.rs.html#L1353>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-z2m"></a>

### Zigbee via Zigbee2MQTT

**Repère `fondations-integration-z2m` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Exposes Z2M déterminent les points ; identité IEEE indépendante du friendly_name. Zigbee2MQTT reste propriétaire radio et Moli consomme/commande son contrat MQTT.

Composites/unités/catégories définissent accès ; secteur relu progressivement, capteurs endormis sous cache ancien. Set/get propres ignorés, commande avant broker refusée. Codes/claviers vont au privé ; appuis et états restent distincts. Cible runtime spéciale : 512 messages et 4 Mio cumulés par entrée Z2M, un bridge/devices jusqu’à 4 Mio, disponibilité 4 Kio ; le petit canon MQTT 4 Kio ne tronque pas cet inventaire.

Qualification : Fixtures Z2M réelles et appareils variés ; pas de qualification universelle des exposes.

**Suite et conséquences.** Conserver ce pont et son exception de volume, puis qualifier chaque famille.

**Limites.**

- Fixtures Z2M réelles et appareils variés ; pas de qualification universelle des exposes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:155](<../preuves/code/docs/components/pilotes.md.html#L155>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-z2m/src/lib.rs:1](<../preuves/code/crates/moli-z2m/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.
- [crates/moli-os/src/main.rs:1356](<../preuves/code/crates/moli-os/src/main.rs.html#L1356>) Raccordement actuel du pilote dans le binaire.

<a id="fondations-integration-lumieres"></a>

### Luminaires composites : un objet familial

**Repère `fondations-integration-lumieres` · Documenté comme livré au 24 octobre.**

Contrat de famille dans le dépôt ; présence logicielle confirmée par la fabrique actuelle.

Plusieurs ampoules et leur relais deviennent une lampe ; la garde évalue tous les membres. Éteindre la pièce ne coupe jamais télévision ou enceinte.

Extinction des ampoules joignables d’abord, relais seulement si aucune ne répond. Allumer rétablit relais puis ampoules sous continuation quinze secondes. La cible conserve résultat par membre et permis vivant : réponse du relais ne confirme pas encore toutes les ampoules. powered et disponibilité restent honnêtes ; membres visibles atelier mais masqués dans l’agrégat familial.

Qualification : Ampoules Hue derrière relais documentées vues ; mélanges intermarques à qualifier.

**Suite et conséquences.** Conserver l’agrégation sémantique, distincte d’un groupe réseau.

**Limites.**

- Ampoules Hue derrière relais documentées vues ; mélanges intermarques à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:773](<../preuves/code/docs/components/pilotes.md.html#L773>) Périmètre, fonctionnement et limites documentés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-lights/src/lib.rs:1](<../preuves/code/crates/moli-lights/src/lib.rs.html#L1>) Implémentation actuelle consultée ; aucun test rejoué.

## Huit profils et un moteur déclaratif contrôlé

BUILTIN contient huit profils. Le moteur courant traite HTTP/HTTPS et GET Meross signé ; MQTT, BLE et OAuth renouvelable ne sont pas des transports déclaratifs déjà disponibles. Un profil externe est approuvé sur son texte exact.

<a id="fondations-moteur-profils"></a>

### Les lectures ne cachent pas d’écriture

**Repère `fondations-moteur-profils` · Documenté comme livré au 24 octobre.**

D2 et moteur actuel, enrichi pour SMLIGHT.

Le profil compile requêtes, points, identités et writes avant échange. Un fichier externe exige un SHA-256 approuvé ; le moindre changement demande un nouveau consentement. Une intégration embarquée correspond à une ligne explicitement relue dans BUILTIN.

Query interdite en lecture hors liste sûre ; en-têtes de changement de méthode refusés. Chaque write vise un point connu, encode la valeur et relit ses dépendances avant le réglage entier.

Un secret substitué exige HTTPS et destination liée ; Meross signe sans transporter la clé. fixed_target désactive le suivi d’adresse ; missing=null invalide les champs absents et le cache froid. L’intervalle minimal conserve son effet à la reprise.

**Suite et conséquences.** Garder le moteur simple ; choisir natif lorsqu’une session, un protocole ou sa fraîcheur dépasse ce contrat.

**Limites.**

- profile trust prouve le consentement au texte, pas une compatibilité matérielle.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:15](<../preuves/code/docs/components/profils.md.html#L15>) Writes et lectures.
- [docs/components/profils.md:297](<../preuves/code/docs/components/profils.md.html#L297>) Approbation exacte.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-profile/src/profile.rs:440](<../preuves/code/crates/moli-profile/src/profile.rs.html#L440>) Compilation des writes.
- [crates/moli-profile/src/lib.rs:914](<../preuves/code/crates/moli-profile/src/lib.rs.html#L914>) Approbation/secret avant exécution.

<a id="fondations-profil-daikin-brp069"></a>

### Daikin BRP069

**Repère `fondations-profil-daikin-brp069` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

HTTP local, MAC stable et lectures basic/sensor/control. Quatre writes reconstructent tout le réglage depuis une relecture, pour ne pas écraser un changement fait à la télécommande.

Changer de mode reprend ses paramètres mémorisés sans allumer. ret=OK est requis car HTTP 200 peut refuser ; une direction manquante interdit l’ordre partiel. La cible garde les bornes de consigne et ne confond pas observation de température et acquittement de réglage.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Lecture réelle documentée ; écritures non essayées sur une unité.

**Suite et conséquences.** Conserver le profil et qualifier séparément les quatre écritures.

**Limites.**

- Lecture réelle documentée ; écritures non essayées sur une unité.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:455](<../preuves/code/docs/components/profils.md.html#L455>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/daikin-brp069/profile.toml:1](<../preuves/code/integrations/daikin-brp069/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-iopool"></a>

### Sonde de piscine iopool

**Repère `fondations-profil-iopool` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

HTTPS fournisseur et clé API pour le premier bassin du compte ; température, pH, ORP, date, alertes et conseils, sans commande de filtration.

Identité bassin plutôt que titre. La cible garde l’âge propre de la mesure : polling réussi ne prouve pas eau nouvellement mesurée. Le caractère premier bassin reste visible ; un deuxième bassin n’est pas agrégé ou ignoré silencieusement dans une interface qui promettrait tout le compte.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Usage réel annoncé mais aucune fixture intégrée.

**Suite et conséquences.** Conserver le périmètre et définir fraîcheur avant automatisme critique.

**Limites.**

- Usage réel annoncé mais aucune fixture intégrée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:513](<../preuves/code/docs/components/profils.md.html#L513>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/iopool/profile.toml:1](<../preuves/code/integrations/iopool/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-meross-em06"></a>

### Meross EM06/EM06P

**Repère `fondations-profil-meross-em06` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

Messages GET Meross signés, identité UUID, six circuits et unités W/A/V/Wh explicitement converties. La clé ne voyage pas et ne figure pas dans la configuration.

Canal choisi par numéro dans le contenu, jamais ordre du tableau. Absence n’est pas zéro ; les nouvelles variantes doivent choisir missing=null pour invalider les mesures disparues. Puissance et énergie cumulative restent deux grandeurs différentes avec leurs dates et unités.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : EM06P vu ; les fixtures historiques ne couvrent pas tous les circuits 3–6.

**Suite et conséquences.** Conserver le profil et qualifier les six voies réellement installées.

**Limites.**

- EM06P vu ; les fixtures historiques ne couvrent pas tous les circuits 3–6.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:478](<../preuves/code/docs/components/profils.md.html#L478>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/meross-em06/profile.toml:1](<../preuves/code/integrations/meross-em06/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-moonraker"></a>

### Moonraker déclaratif RO

**Repère `fondations-profil-moonraker` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

Lecteur simple de Klipper : travail, progression, durée, températures, sans write. Il reste disponible face au pilote natif riche sans devenir un deuxième propriétaire du même usage.

Hostname doit rester stable ; préciser le port nécessaire. objects/query est autorisé parce qu’il nomme seulement des objets à lire ; ni impression ni macro arbitraire n’entrent dans les lectures. La cible conserve cette option minimale quand elle suffit et indique les capacités volontairement absentes.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Snapmaker U1 vue et fixture réelle ; autres variantes à qualifier.

**Suite et conséquences.** Choisir profil RO ou natif selon l’usage, sans double commande.

**Limites.**

- Snapmaker U1 vue et fixture réelle ; autres variantes à qualifier.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:489](<../preuves/code/docs/components/profils.md.html#L489>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/moonraker/profile.toml:1](<../preuves/code/integrations/moonraker/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-open-meteo"></a>

### Météo et prévisions Open-Meteo

**Repère `fondations-profil-open-meteo` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

API HTTPS publique à lat/lon privés, météo courante et du jour. Ces valeurs proviennent d’un service de prévision et ne deviennent pas des mesures physiques de la maison.

Identité actuelle par hôte API/port, pas identité d’un capteur. La cible garde emplacement météo, date de publication/horizon et âge ; aucune présence ou température intérieure n’en est déduite. La précision géographique doit correspondre au besoin et les champs absents ne conserveront pas indéfiniment une ancienne valeur.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Service utilisé selon le tableau, sans fixture intégrée.

**Suite et conséquences.** Conserver comme prévision avec provenance/date, sans remplacer Netatmo ou BLE.

**Limites.**

- Service utilisé selon le tableau, sans fixture intégrée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:497](<../preuves/code/docs/components/profils.md.html#L497>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/open-meteo/profile.toml:1](<../preuves/code/integrations/open-meteo/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-open-meteo-air"></a>

### Qualité de l’air Open-Meteo

**Repère `fondations-profil-open-meteo-air` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

API HTTPS des modèles CAMS : indice européen, particules, NO₂, ozone et UV. Même principe de destination contrôlée et variables privées, aucun secret ni write.

Unités et définition de l’indice restent visibles ; une sortie modélisée ne mesure pas une pièce. La cible distingue source, horizon et âge puis rend inconnu un polluant absent. Une future ventilation automatique devra employer la couverture réelle plutôt que présenter ces chiffres comme capteurs locaux.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Usage annoncé sans fixture ; aucun capteur matériel concerné.

**Suite et conséquences.** Conserver l’information extérieure modélisée et fixer le contrat de fraîcheur.

**Limites.**

- Usage annoncé sans fixture ; aucun capteur matériel concerné.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:504](<../preuves/code/docs/components/profils.md.html#L504>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/open-meteo-air/profile.toml:1](<../preuves/code/integrations/open-meteo-air/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-smlight"></a>

### Supervision publique SMLIGHT

**Repère `fondations-profil-smlight` · Qualification restante.**

Profil réellement inscrit dans BUILTIN et son paquet.

Deux GET publics fixed_target, /ha_info et /ha_sensors. La radio appartient à Zigbee2MQTT ; pas de secret, socket radio, API de repli ou write.

MAC obligatoire validée, sept liaisons Diagnostic fixes, départs espacés d’une seconde y compris au démarrage/reprise. Une identité différente bloque ; panne rend Null/hors ligne. Mémoire brute sans unité inventée, tableaux multichip ignorés, champs absents inconnus et définitions conservées.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Contrats synthétiques seulement ; le vieux tableau « vérifié en vrai » est erroné au regard du contrat récent.

**Suite et conséquences.** Conserver le public strict et qualifier firmware/unités/disponibilité après H1.

**Limites.**

- Contrats synthétiques seulement ; le vieux tableau « vérifié en vrai » est erroné au regard du contrat récent.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:603](<../preuves/code/docs/components/profils.md.html#L603>) Contrat propre au profil.
- [docs/superpowers/plans/2026-10-21-smlight.md:23](<../preuves/code/docs/superpowers/plans/2026-10-21-smlight.md.html#L23>) Plan relu : contrat précis, limites et preuves distinctes du matériel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/smlight/profile.toml:1](<../preuves/code/integrations/smlight/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

<a id="fondations-profil-tempo"></a>

### Couleurs EDF Tempo

**Repère `fondations-profil-tempo` · Raccordement partiel.**

Profil réellement inscrit dans BUILTIN et son paquet.

API publique du jour et lendemain en énumération fermée. Inconnu reste une valeur explicite et ne devient jamais une couleur favorable inventée.

La couleur du lendemain peut être publiée plus tard ; HTTP réussi ne prouve pas la décision nouvelle. La cible exige date de validité et source avant calcul tarifaire, distingue officiel/estimation/absence et interdit qu’une couleur reçue pour un autre jour contamine l’énergie. La conservation des anciennes couleurs suit le propriétaire métier, pas une supposition du profil.

Le moteur commun maintient destination contrôlée, bornes HTTP, absence de writes non déclarés et distinction entre cache et observation. Qualification : Usage public documenté, aucune fixture intégrée.

**Suite et conséquences.** Conserver le profil et qualifier date/fraîcheur du consommateur énergie.

**Limites.**

- Usage public documenté, aucune fixture intégrée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/profils.md:508](<../preuves/code/docs/components/profils.md.html#L508>) Contrat propre au profil.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [plugins/tempo/profile.toml:1](<../preuves/code/integrations/tempo/profile.toml.html#L1>) Texte embarqué actuel.
- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Liste effective des huit profils.

## Intégrations complémentaires : une cible, des preuves manquantes

Ces familles sont conservées dans le concept sans devenir des pilotes prétendument livrés. La voie technique est fixée ; adresses, secrets et transferts d’usage restent des choix d’installation humaine.

<a id="fondations-enocean"></a>

### EnOcean conserve le pont MQTT et ses EEP

**Repère `fondations-enocean` · Cible proposée.**

Cadrage capteurs du 18 octobre ; voie maintenue.

La cible utilise le pont radio MQTT existant sans réassociation ni prise de port série. Un adaptateur natif borné traduit uniquement les EEP/canaux contractuellement connus. Le moteur de profils n’a pas ce transport aujourd’hui.

Le propriétaire fournit hors dépôt version, identités radio, sujets, EEP, canaux, QoS/retain, échelles et signal de vie. Sans schéma, rester en étude ; aucun sujet d’écriture n’est deviné.

PUBACK confirme la publication, pas le mouvement. Commandes non retained et jamais rejouées après reconnexion ; un interrupteur sans télégramme périodique ne devient pas en panne faute d’appui. Les retained sans date fiable ne prouvent aucune fraîcheur.

**Suite et conséquences.** Implémenter l’adaptateur natif après contrat de pont, puis qualifier chaque famille avec l’humain.

**Limites.**

- Crate et paquet absents du catalogue courant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/capteurs-lumieres.md:122](<../preuves/code/docs/components/capteurs-lumieres.md.html#L122>) Contrat EEP/MQTT.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-profile/src/profile.rs:1266](<../preuves/code/crates/moli-profile/src/profile.rs.html#L1266>) Pas de profil EnOcean.
- [crates/moli-os/src/main.rs:994](<../preuves/code/crates/moli-os/src/main.rs.html#L994>) Pas de kind EnOcean.

<a id="fondations-xiaomi-ble"></a>

### Xiaomi BLE par proxy d’annonces chiffré

**Repère `fondations-xiaomi-ble` · Cible proposée.**

Voie proposée au cadrage du 18 octobre, sélection maintenue par la synthèse.

La cible choisit un proxy ESPHome recevant les annonces et un décodeur Xiaomi pur dans Moli. Elle évite l’ajout implicite de BlueZ/D-Bus et privilèges radio hôte. Proxy, version et couverture doivent être autorisés ; aucun achat ou flash n’est déduit.

Le client d’annonces est distinct du client audio existant ; clé proxy et clés Xiaomi au coffre, sans extracteur cloud. UUID, version, identité, longueur et objets sont vérifiés avant publication.

Déduplication inter-proxy et rebouclages ne suppriment pas les vraies mesures. Batterie/RSSI récent ne rafraîchit pas la température ; proxy en ligne ne signifie pas tous capteurs disponibles. Une tension dérivée d’un pourcentage reste une estimation.

**Suite et conséquences.** Développer sous fixtures puis qualifier radio et modèles sur cible neutre autorisée.

**Limites.**

- Aucun client d’annonces BLE ni modèle réel qualifié dans la famille.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/capteurs-lumieres.md:34](<../preuves/code/docs/components/capteurs-lumieres.md.html#L34>) Choix et contrats.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-esphome/src/lib.rs:5](<../preuves/code/crates/moli-esphome/src/lib.rs.html#L5>) Client courant orienté voix.
- [crates/moli-os/src/main.rs:994](<../preuves/code/crates/moli-os/src/main.rs.html#L994>) Pas de kind Xiaomi BLE.

<a id="fondations-music-assistant"></a>

### Music Assistant reste propriétaire cible des files musicales

**Repère `fondations-music-assistant` · Raccordement partiel.**

Conception Cast du 21 octobre ; travail signalé sur une autre branche, absent du binaire lu.

La cible conserve Music Assistant pour files, flux et synchronisation, Moli restant client de commandes gardées. Le code Cast réserve les propriétaires externes mais KINDS ne contient pas music-assistant ; aucune crate ou paquet correspondant n’existe dans cet arbre. Une mémoire de branche ne prouve pas une intégration.

Contrat à conserver : websocket authentifié, un ordre en vol, réponses corrélées et portée complète des groupes ; membre inconnu refuse l’ordre car la garde ne connaît pas sa pièce.

Recherche ou identifiant contrôlé, jamais URL libre/imbriquée ; recherche puis lancement restent sous la même échéance sans rejeu. L’intégration réintroduite livre paquet, fabrique, unités, autorisation et exclusivité. Apple TV AirPlay de MA n’est pas télécommande Apple TV native.

**Suite et conséquences.** Conserver le contrat musical cible et constater l’écart documentaire de livraison ; réintégration seulement par paquet, fabrique et preuves dans ce dépôt, sans accès requis à une branche extérieure.

**Limites.**

- La mémoire décrit un travail non présent dans l’arbre ; seule une livraison versionnée et relue dans ce dépôt pourra établir l’intégration.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/superpowers/specs/2026-10-21-cast-design.md:9](<../preuves/code/docs/superpowers/specs/2026-10-21-cast-design.md.html#L9>) Propriétaire des enceintes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-cast/src/ownership.rs:31](<../preuves/code/crates/moli-cast/src/ownership.rs.html#L31>) Réservations externes.
- [crates/moli-os/src/main.rs:994](<../preuves/code/crates/moli-os/src/main.rs.html#L994>) Kind absent du registre lu.

<a id="fondations-matter"></a>

### Matter reste hors du socle retenu, avec un contrat d’entrée défini

**Repère `fondations-matter` · Cible proposée.**

ADR D9 historique ; synthèse finale : hors du socle actuel, contrat natif fixé pour une intégration ultérieure.

La cible conserve les pilotes et ponts actuels comme socle ; Matter est un adaptateur natif extérieur à ce chantier, sans achat ni migration implicite. Son futur ajout suit un contrat d’entrée déjà défini plutôt qu’un changement d’architecture ou une commande générique de clusters.

Une crate pilote et un paquet de catalogue possèdent un commissionnement humain explicite, identité/fabric stable, clés au coffre, liste fermée des clusters pris en charge et mapping typé des points. Un cluster inconnu ne publie aucun ordre libre ; le hub reste l’autorité unique.

Abonnements et fraîcheur, tailles/délais, échéance et abandon avant émission, non-rejeu et état observé sont obligatoires. Budget mémoire/CPU/image du cœur intégré, provenance/version de pile, tests de protocole et qualification modèle/firmware forment les portes de livraison. Aucun support matériel actuel n’est revendiqué.

**Suite et conséquences.** Conserver Matter hors socle ; toute première livraison applique ce contrat natif et ses portes, sans rouvrir le choix du hub ni remplacer les ponts utiles.

**Limites.**

- Aucune implémentation actuelle prouvée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/ARCHITECTURE.md:164](<../preuves/code/docs/ARCHITECTURE.md.html#L164>) ADR D9 : transport standard à évaluer après MVP.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:994](<../preuves/code/crates/moli-os/src/main.rs.html#L994>) Aucun kind Matter.
