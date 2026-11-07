# Migrer depuis Home Assistant.

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

HOME ASSISTANT → MOLI / MÉTHODE ET IMPACTS

Un composant à la fois



Comprendre ce qui change, qui garde la main, ce qui reste en mémoire et comment revenir en arrière. Les appareils et les workflows peuvent avancer à des rythmes différents.

Briques créées et testées en simulationBascule matérielle encore ferméeAucune action système dans ce guide

### Une seule autorité pour chaque effet.

Plusieurs systèmes peuvent observer un état. Pour une commande physique, un seul chemin doit être autorisé à écrire. Pour un même workflow, un seul moteur doit décider et déclencher les effets.

Lire le guide comme un parcours cible

Le pont et le registre sont implémentés ; leur chemin TaHoma est qualifié sur des transports et une box simulés. La neutralisation HA réelle, les références et la migration du moteur de workflows ne sont pas automatisées. Les étapes correspondantes sont des conditions à réaliser, pas des boutons déjà disponibles.

<a id="parcours"></a>

01

## Deux migrations indépendantes.

Reprendre un appareil ne signifie pas reprendre l’automatisme qui le commande. On peut garder HA comme moteur, tout en faisant exécuter l’ordre par un pilote Moli.

<a id="phase-panel"></a>

<a id="phase-title"></a>

### A. Observer, comparer, préparer

<a id="phase-status"></a>

Parcours préparatoire

<a id="phase-description"></a>

HA continue à gérer les appareils et les automatismes. Moli reçoit les descriptions et valeurs prises en charge, sans devenir un deuxième écrivain natif.

Appareil du lot

<a id="device-owner"></a>

**HA**

<a id="device-impact"></a>

Le pilote HA reste l’unique chemin physique actif.

Workflow du lot

<a id="workflow-owner"></a>

**HA**

<a id="workflow-impact"></a>

Le brouillon Moli ne produit aucun effet.

Ce qui reste chargé

<a id="memory-owner"></a>

**HA + Moli en observation**

<a id="memory-impact"></a>

La coexistence ajoute une copie et le pont.

<a id="phase-route"></a>

Automatisme HA

→

Pilote HA

→

Appareil

<a id="phase-caption"></a>

Moli observe ce parcours. Les adaptateurs de commande du premier lot du pont sont limités aux volets pris en charge.

| Phase | Commande physique du lot | Décision du workflow | Peut-on arrêter HA ? |
| --- | --- | --- | --- |
| A · Observation | HA | HA | Non |
| B · Appareil transféré | Moli, après arrêt vérifié du chemin HA | HA, via le proxy du pont | Non : HA exécute encore le scénario |
| C · Workflow transféré | Propriétaire de chaque appareil, explicitement routé | Moli pour ce workflow, HA arrêté pour son original | Pas si d’autres lots dépendent encore de HA |
| D · Retrait de HA | Moli pour tous les chemins conservés | Moli pour les scénarios repris | Seulement après inventaire et validation complets |

**La coexistence est un état normal de migration.** Ce sont les deux écrivains physiques ou les deux moteurs du même workflow qui posent problème, pas deux observateurs d’une même température.

<a id="inventaire"></a>

02

## Définir le lot avant de déplacer.

La bonne unité de migration est le périmètre que l’on sait réellement neutraliser et restaurer. Elle peut être un appareil, un groupe, une intégration ou toute une box.

### Cartographier les dépendances

- Appareils et tous leurs canaux : mesure principale, valeurs secondaires, unité, disponibilité et commandes.

- Groupes, scènes, scripts, automatismes, appels directs, tableaux de bord et assistants vocaux.

- Identité du pilote et du compte : radio, box partagée, API cloud, sessions ou jetons renouvelés.

- Contrats exacts : retour d’état, commandes acceptées, plages, quotas et temporisations.

### Trois identités à conserver

Référence HA stableInstallation HA + ID du registre d’entité / appareil

Adresse logique actuelle dans HA`cover.volet_temoin` — peut être renommée et reste utilisée dans des références

Cible MoliID natif et point, plus correspondance de migration persistée

Un proxy HA créé par le compagnon possède son propre ID. Il ne récupère pas automatiquement l’ancien `entity_id`. Renommer une carte ne réécrit pas les appels.

### Conserver la vraie hiérarchie

À vérifier dans chaque transfert

Maison · ID stable
  └─ Étage déclaré · ID stable
      └─ Pièce · ID stable
          ├─ Appareil multicanal
          │   ├─ Température · °C
          │   └─ Humidité · %
          ├─ Ambiance de la pièce
          ├─ Groupe lumière
          └─ Groupe volets

Une pièce appartient à son étage s’il existe ; sinon elle peut dépendre directement de la maison. On ne range pas les pièces à côté des étages pour simplifier une vue.

L’équipement d’ambiance peut regrouper plusieurs points sans confondre leurs valeurs. Lumières et volets forment des groupes métier distincts, avec membres et commandes propres.

La hiérarchie a été projetée dans le POC. Son transfert complet dans le nouveau catalogue de pont reste à réaliser ou à valider : celui-ci transporte aujourd’hui les appareils et canaux, sans contrat complet d’étages et de pièces.

**Une référence non résolue bloque le lot cible.** Rechercher aussi les appels par groupe, zone, appareil et template. Une entité désactivée dans une vue ne prouve pas que tous les autres chemins vers la box sont arrêtés. L’analyse automatique et la réécriture de ces références ne sont pas livrées.

<a id="appareils"></a>

03

## Un transfert d’autorité, par étapes.

Le registre sait représenter la bascule et sa réconciliation. Pour agir réellement, il lui manque encore un observateur qualifié qui prouve l’arrêt de l’ancien écrivain HA.

- **Inventorier et figer le plan**Définir le lot, les correspondances, la révision, l’empreinte et les effets attendus. Conserver la configuration et les références d’origine.

- **Sauvegarder et essayer la restauration**Préserver HA, les données Moli du lot, les coffres et les conditions de redémarrage. Une sauvegarde non relue n’est pas encore un retour testé.

- **Préparer Moli fermé**Charger le pilote et ses capacités sans lui accorder l’écriture. Les instances natives gérées sont fermées avant même la découverte de leurs appareils.

- **Comparer en lecture**Vérifier canaux, unités, modes, disponibilité et valeurs secondaires. Un état inconnu ou un retained ancien doit rester identifié comme tel.

- **Neutraliser le chemin HA**Appliquer la procédure adaptée au périmètre. Vérifier arrêt, absence de commandes en attente et portée réelle ; une simple perte de réseau ne suffit pas.

- **Accorder Moli durablement**Acquitter une preuve liée au plan exact. Persister la nouvelle génération avant d’ouvrir l’écriture ; une ancienne requête ne récupère pas son droit.

- **Vérifier les parcours utiles**Essai neutre encadré, refus de l’ancien chemin, commandes par les interfaces conservées et comportement des scénarios HA retargetés vers le proxy.

- **Observer avant de retirer**Garder une fenêtre de retour définie par le lot : cycles journaliers, horaires, redémarrage et coupure du pont. Retirer l’ancien composant après preuve de couverture.

| Phase du registre | Écriture physique | Condition de passage |
| --- | --- | --- |
| Ha | HA seul ; natif Moli fermé | Plan exact préparé et révision cohérente |
| PreparedToMoli | Aucun nouveau droit Moli | Ancien écrivain observé arrêté et quiescent |
| HaStopped | Ancien chemin fermé ; nouveau non encore accordé | Nouvelle autorité logique vérifiée puis décision durable |
| Moli | Moli seul, à la génération courante | Anciennes générations refusées jusqu’au transport natif |
| ReconcileRequired | Écriture fermée | Relecture et nouveau défi ; jamais « réessayer pareil » |

**Point d’arrêt actuel.** Le compagnon ne désactive pas automatiquement les config entries HA. Sans observateur fiable, `advance` attend une preuve et le compagnon répond `quiescence_not_proven`. Ce guide n’autorise pas à fabriquer cette preuve pour débloquer le registre.

La préparation déclarant une instance native comme gérée change réellement ses droits : ne pas activer ce réglage sur un pilote en service comme une simple option de visualisation.

<a id="composants"></a>

04

## Composant par composant.

Les pilotes natifs existants et la maturité de leur transfert ne sont pas la même chose. Chaque fiche distingue leur état, leur portée, les impacts et le retour.

Seul le chemin de commandes de volets du premier lot du nouveau pont est qualifié en simulation. Les autres fiches décrivent un parcours proposé et les comparaisons nécessaires, pas des adaptateurs de migration déjà validés.

<a id="filter-count"></a>

8 fiches affichées

<a id="composant-tahoma"></a>

01**Volets et TaHoma**Priorité du premier lot+

**État actuel.** Pilote Overkiz natif et chemin MQTT→Hub→Overkiz testés en simulation. L’observateur de neutralisation HA reste fermé.

#### Définir le lot

L’appareil et tous les chemins qui peuvent le commander : intégration, groupes, scènes, scripts et commandes directes de la box. La portée peut être toute une box, pas un seul volet.

#### Comparer avant

- Relever ouvrir / fermer / stop ; ajouter le favori seulement s’il est déclaré.

- Identifier les groupes ou scénarios qui atteignent le même moteur.

- Distinguer le dernier ordre d’une position réellement mesurée.

#### Parcours cible

Préparer le pilote Moli fermé en écriture. Neutraliser et vérifier le périmètre HA complet avec un adaptateur qualifié ; accorder ensuite une nouvelle génération Moli. Les automatismes HA utilisent alors le proxy prévu et validé.

#### Retour arrière

Fermer d’abord le droit Moli et ses ordres encore en attente, observer l’arrêt, puis réaccorder HA avec une génération neuve. Si une commande est peut-être partie, réconcilier avant de rejouer quoi que ce soit.

Mémoire

HA garde sa mémoire tant qu’il héberge les automatismes ou l’interface. La copie des états et descriptions Moli s’ajoute pendant cette phase.

Workflows et références

Les proxies ont de nouveaux identifiants. Les références HA ne sont pas réécrites automatiquement. RTS : état ouvert/fermé et pourcentage restent inconnus sans retour.

<a id="composant-sensors"></a>

02**Capteurs, Zigbee et compteurs**Commencer par observer+

**État actuel.** Import HA multicanal typé et pilote Zigbee2MQTT existants. La bascule physique des réseaux radio n’est pas qualifiée par le premier lot du pont.

#### Définir le lot

Pour MQTT : abonnement et chemins de commande. Pour une radio : coordinateur et réseau d’appairage ; ne pas changer de coordinateur comme une simple adresse de broker.

#### Comparer avant

- Compter température, humidité, batterie, contact et diagnostic séparément.

- Conserver les unités, les états inconnus et les instants de dernière observation.

- Garder le rang, le total et le reset des compteurs d’énergie ; éviter un double comptage.

#### Parcours cible

Observer en parallèle sans effet. Si le même Zigbee2MQTT reste en place, conserver la radio et changer uniquement le propriétaire des commandes nécessaires ; une reconfiguration de radio est un autre lot.

#### Retour arrière

Rétablir le propriétaire précédent sur le même réseau conservé. Si la radio ou l’appairage a changé, prévoir sa restauration spécifique ; un snapshot MQTT ne recrée pas les appairages.

Mémoire

Un capteur température/humidité reste un appareil à deux valeurs. Dupliquer l’observation ajoute un état, pas nécessairement un nouveau pilote radio. Les historiques restent un poste séparé.

Workflows et références

Recâbler les conditions et génériques vers les IDs des canaux ; un inconnu ne devient jamais une porte fermée, une présence absente ou une mesure à zéro.

<a id="composant-lights"></a>

03**Lumières, prises et multiprises**Plan de migration à qualifier+

**État actuel.** Des pilotes natifs existent notamment pour Hue, Tapo, Tuya et Zigbee. Les commandes du nouveau pont HA sont limitées aux volets dans ce premier lot.

#### Définir le lot

Chaque sortie réelle, avec ses groupes et son luminaire. Une multiprise conserve une sortie et un état par canal ; les groupes ne deviennent pas des appareils physiques supplémentaires.

#### Comparer avant

- Vérifier marche/arrêt, variation, couleur et température de couleur avec leurs plages.

- Identifier les relais d’alimentation des luminaires et les groupes HA qui les recouvrent.

- Séparer éclairage, prises d’équipements et mesures de puissance.

#### Parcours cible

Préparer un lot simple puis qualifier les adaptateurs manquants. Transférer les sorties et leurs groupes cohérents après arrêt vérifié de l’ancien chemin. Ne pas déplacer automatiquement toutes les prises d’une pièce avec ses lumières.

#### Retour arrière

Fermer les écritures du nouveau pilote avant de rétablir l’ancien. Reconstituer groupes et références d’origine ; l’état électrique après une action réelle nécessite une observation, pas une restauration de JSON.

Mémoire

Descriptions de groupes et membres peuvent être partagées ; états par sortie restent distincts. Les agrégats ne doivent pas recopier toutes les mesures des membres en permanence.

Workflows et références

Scènes, commandes de pièce et temporisations dépendent des mêmes membres. Migrer les références et vérifier que l’on n’additionne pas un groupe dérivé avec ses propres enfants.

<a id="composant-heat"></a>

04**Chauffage et chauffe-eau**Ariston / Voltalis : contrat à comparer+

**État actuel.** Les pilotes Ariston et Voltalis existent. Le premier lot HA ne qualifie pas leurs commandes ni une migration complète de thermostats climate.

#### Définir le lot

L’appareil, les programmations et les services cloud du compte concerné. Laisser une seule autorité pour les changements de mode et la rotation des sessions quand elle est exclusive.

#### Comparer avant

- Comparer mode, consigne, température mesurée et activité réelle de chauffe.

- Conserver les listes operation_list / hvac_modes comme catalogues, leurs sélections comme codes.

- Relever horaires, fuseau, plages et programmes déjà stockés dans l’appareil.

#### Parcours cible

Observer un cycle complet avant toute reprise d’action. Qualifier les modes et paramètres sur le modèle exact, puis transférer le plan avec maintien des programmes attendus ; ne pas traiter « mode heat » comme une preuve de chauffe active.

#### Retour arrière

Stopper la nouvelle planification avant de rendre l’autorité. Restaurer les programmes et consignes validés puis constater l’état ; un retour logiciel n’annule pas l’eau déjà chauffée ou l’énergie consommée.

Mémoire

Le catalogue de modes est froid ; le mode courant est un code. Les programmes, calendriers, sessions et statistiques ont une mémoire propre. HA reste nécessaire tant qu’il exécute leur programmation.

Workflows et références

Réconcilier les créneaux en cours et délais restants. Aucun programme HA et Moli ne doit réappliquer alternativement deux consignes opposées.

<a id="composant-weather"></a>

05**Météo, soleil et aides de maison**Stabiliser les dépendances d’abord+

**État actuel.** Météo et calculs horaires existent dans plusieurs briques ; l’équivalence des informations exactes doit être vérifiée pour chaque workflow.

#### Définir le lot

Source de données, position de référence, calendrier, fuseau et helpers persistants ; les minuteries et compteurs ne sont pas de simples capteurs.

#### Comparer avant

- Comparer météo actuelle, prévisions, lever/coucher et aube/crépuscule séparément.

- Vérifier fuseau, changement d’heure et décalages avant/après le soleil.

- Inventorier input_boolean, sélecteurs, compteurs, minuteries et leurs valeurs de démarrage.

#### Parcours cible

Comparer les sources en lecture. Transférer ensuite les helpers avec leur état métier et leurs échéances, puis les workflows qui en dépendent. Garder un helper HA partagé tant que ses appelants n’ont pas tous changé.

#### Retour arrière

Rétablir la source et la bonne valeur du helper, sans réémettre un ancien événement. Pour un minuteur, définir explicitement annuler ou reprendre l’échéance observée.

Mémoire

Prévisions et calendriers sont des tables froides bornées ; états courants et minuteurs sont différents. Une copie retained ne remplace pas leur fichier métier ni leurs conditions de reprise.

Workflows et références

Migrer ces dépendances avant un scénario de lever du soleil. Un événement horaire déjà consommé ne doit pas être redéclenché après bascule.

<a id="composant-media"></a>

06**Apple TV, applications et musique**Conserver HA tant que l’équivalent manque+

**État actuel.** Catalogues et codes d’applications sont étudiés ; des POC musique et des pilotes média existent. Aucune parité complète Apple TV / Music Assistant ni migration média réelle n’est acquise.

#### Définir le lot

Lecteur, session du fournisseur, file musicale, groupes et autorité de lecture ; la diffusion audio n’est pas un simple booléen marche/arrêt.

#### Comparer avant

- Comparer app_id / libellé d’application, volume, source et état du lecteur.

- Relever morceau, artiste, durée, progression et queue sans supposer qu’un titre est une enum.

- Identifier Cast, AirPlay et autres sorties réellement compatibles, ainsi que les sessions autorisées.

#### Parcours cible

Conserver l’exécution HA ou Music Assistant pour les chemins non prouvés. N’exposer que les capacités vérifiées ; migrer lecture, groupes et commandes seulement après une comparaison fonctionnelle sur les lecteurs exacts.

#### Retour arrière

Rendre la main à l’ancien moteur après arrêt des nouveaux ordres. La reprise d’une queue, d’un compte ou d’une progression nécessite un format compatible ; ne pas promettre de reprendre un flux au même échantillon.

Mémoire

Applications et sources : table froide + code. Titres libres : stockage texte borné à dimensionner. Buffers audio, décodage et caches sont un module séparé, hors du petit état courant.

Workflows et références

Les annonces et scènes média doivent garder une destination stable. Un accusé réseau ne prouve pas qu’une sortie diffuse effectivement du son.

<a id="composant-security"></a>

07**Serrures, alarmes et accès**Derniers lots, qualification dédiée+

**État actuel.** Des briques de sécurité existent avec des états de livraison distincts. Le premier lot du pont ne transporte pas de commandes d’alarme, code ou PIN.

#### Définir le lot

Autorité d’accès, profils, approbations, calendrier et matériel ; ce périmètre ne se réduit pas au nom d’une entité.

#### Comparer avant

- Vérifier les gardes, heures calmes et pièces protégées.

- Conserver les secrets dans les coffres autorisés, jamais dans un catalogue ou ce guide.

- Distinguer armement, désarmement, déverrouillage et simple état de porte.

#### Parcours cible

Garder l’ancien système actif pour les fonctions non qualifiées. Préparer un plan et un essai spécifique validés ; ne pas utiliser une serrure ou une alarme comme premier test du pont.

#### Retour arrière

Fermer la nouvelle autorité avant le retour. Réconcilier accès et sessions réellement valides ; ne jamais rejouer un déverrouillage ou un désarmement incertain.

Mémoire

Permissions, fenêtres d’accès et reçus d’action ont un coût distinct des états. Un secours distant ne doit pas recevoir par défaut les secrets locaux ou la clé maître.

Workflows et références

Une approbation de migration n’approuve pas toutes les futures actions. Les identités HA externes ne deviennent pas automatiquement des utilisateurs humains Moli.

<a id="composant-data"></a>

08**Historiques, énergie et interfaces**Préserver la continuité des références+

**État actuel.** Historique, énergie et interfaces ont leurs propres formats. Les états MQTT et le registre de migration ne constituent pas un import historique complet.

#### Définir le lot

Bases, rangs, unités, identités historiques, dashboards, widgets, assistants vocaux et clients mobiles.

#### Comparer avant

- Relever totaux, remises à zéro et période couverte ; contrôler les unités.

- Vérifier toutes les références entity_id, device_id, scènes, raccourcis et notifications.

- Prévoir une archive lisible pendant la coexistence et une restauration d’essai.

#### Parcours cible

Conserver l’archive HA, valider le format d’import et la liaison vers les IDs Moli. Basculer les vues et clients par lot après les commandes ; le nouveau proxy HA n’a pas automatiquement l’ancien entity_id.

#### Retour arrière

Revenir aux vues et références d’origine sans fusion aveugle de deux bases divergentes. Restaurer une base peut effacer les nouveaux enregistrements ; prévoir export et rapprochement.

Mémoire

Retirer un affichage ne libère pas la base HA. Stockage et caches disque restent présents jusqu’à une décision explicite d’archivage et de purge.

Workflows et références

Une scène ou un dashboard encore lié à un ancien ID est une dépendance active. Une simple opération de renommage ne traite pas les références dynamiques.

<a id="workflows"></a>

05

## Migrer les décisions après les dépendances.

Un workflow regroupe déclencheurs, conditions, actions, attentes et état d’exécution. Recréer ses boîtes ne suffit pas à reprendre son comportement.

Appareil transféré
Workflow encore HA

Automatisme HA

→

Proxy HA

→

MQTT

→

Garde + pilote Moli

Workflow transféré
Original HA arrêté

Déclencheur Moli

→

Graphe approuvé

→

Propriétaire de la cible

**Appeler depuis HA ne donne pas l’identité d’un humain Moli.** La commande reste `Origin::Api`. Pièces protégées et gardes peuvent la retenir ou la refuser. Une approbation du plan de migration n’approuve pas toutes les futures actions HA.

### Le parcours cible d’un workflow

Transfert d’autorité non implémenté

- **Exporter la définition et ses références**Installation, ID HA, contenu source et empreinte ; inclure les scripts appelés, groupes, scènes, helpers, calendriers et cibles dynamiques.

- **Classer les équivalences**Convertir les fonctions connues, signaler les approximations et laisser dans HA ce qui ne possède pas d’équivalent déterministe prouvé.

- **Créer un brouillon Moli inactif**Conserver provenance structurée, empreinte source, empreinte du graphe cible et révision des correspondances. Ne pas confier cette lignée à une note libre.

- **Comparer sans effet**Examiner déclenchements et décisions sur les mêmes traces. L’essai à blanc actuel lit les conditions mais ne simule pas toute la durée d’une attente : compléter par un banc temporel.

- **Arrêter l’original HA**Couper les déclencheurs et traiter les actions déjà en cours selon le plan. Identifier aussi les appels explicites `automation.trigger`, scripts et commandes externes.

- **Activer une seule version**Après preuve d’arrêt et validation humaine des empreintes exactes, autoriser le moteur Moli pour ce workflow. Tout changement de contenu ou de correspondance impose une relecture.

- **Traiter les exécutions en cours**Définir annuler, attendre une fin observée, ou reprendre à une échéance connue. Une attente, une queue et une minuterie ne repartent pas toutes « à zéro ».

- **Valider puis surveiller les cycles réels**Tester redémarrage, répétition d’événement, changement d’heure et indisponibilité. Garder l’original HA désactivé et sa version de retour.

| Point à comparer | Question de migration | Décision si non prouvé |
| --- | --- | --- |
| Déclencheurs, for: , horaires | Changement d’état ou valeur actuelle ? Durée acquise conservée au redémarrage ? Fuseau et offsets identiques ? | Conserver HA ou préparer un cas de test temporel |
| Modes de concurrence | Restart, single et queued existent côté Moli ; équivalence de la queue et des annulations vérifiée ? Le mode parallel HA n’a pas d’équivalence automatique établie. | Ne pas traduire un mode en un autre silencieusement |
| Templates / blueprints | Jinja, variables, boucles et services dynamiques possèdent-ils un équivalent sûr ? | Rester dans HA ; un LLM ne remplace pas le moteur à l’exécution |
| Attentes et files en cours | Quelle exécution est encore légitime ? Quel événement a déjà été consommé ? | Annuler ou réconcilier, pas rejouer le lot |
| Effets irréversibles | Notification déjà envoyée, volet déplacé, eau chauffée ou accès accordé ? | Conserver le résultat ou l’incertitude ; une restauration ne l’annule pas |

### Exemple : fermer un volet le soir

Un seul appareil, puis un seul scénario ; les dépendances restent visibles.

**Première étape :** HA calcule le coucher du soleil et appelle le proxy du volet ; Moli exécute l’ordre si son rôle et sa garde l’autorisent. Les références HA doivent être adaptées et vérifiées, elles ne sont pas remplacées automatiquement.

**Deuxième étape :** Moli compare son calcul soleil/fuseau, le contact de fenêtre et les conditions de présence sur des traces sans effets. Le graphe reste inactif tant que HA est propriétaire du scénario.

**Bascule future :** arrêter l’original HA et ses appels, décider du sort d’un délai déjà lancé, approuver le graphe exact, puis activer Moli. Une commande déjà envoyée ou un coucher de soleil déjà consommé ne doit pas être rejoué.

**L’importeur existant n’est pas un bouton de transfert sûr.** Il produit des brouillons ; son lien HA historique est encore contenu dans une note effacée à la validation, et les empreintes YAML de dédoublonnage sont en RAM. Le nouveau registre sait stocker une provenance de brouillon, mais ne l’a pas encore raccordée au transfert du moteur d’automatismes. [Limites documentées de l’import](../../reference/moli.md).

HA permet `automation.turn_off` avec `stop_actions`. Cette action ne défait pas un effet déjà exécuté et ne remplace pas l’analyse des autres appelants. [Contrat officiel](https://www.home-assistant.io/actions/automation.turn_off/).

<a id="retour"></a>

06

## Le retour est une nouvelle bascule.

Revenir n’est pas rallumer HA pendant que Moli continue. Il faut fermer le nouveau chemin, constater sa neutralisation et accorder une nouvelle autorité à l’ancien.

Avant ouverture Moli

### Abandonner la préparation

Vérifier que HA est encore le seul écrivain et que Moli n’a émis aucun ordre. Conserver les références d’origine. La fermeture des écritures Moli ne doit pas être retirée à l’aveugle.

Après transfert confirmé

### Transférer dans l’autre sens

Stopper les nouveaux déclencheurs si concernés, fermer Moli, vider ou annuler les attentes légitimes, vérifier, puis réaccorder HA à une génération supérieure.

Résultat incertain

### Réconcilier d’abord

Écriture fermée. Relire le registre et l’état de chaque acteur avec un défi neuf. Une erreur après renommage ou un silence réseau ne justifie ni rollback mémoire ni nouvel envoi automatique.

Moli propriétaire

→

Préparer le retour

→

Moli arrêté et vérifié

→

HA autorisé, génération neuve

| Ce que l’on restaure | Ce que cela rend | Ce que cela ne rend pas automatiquement |
| --- | --- | --- |
| Configuration HA / intégration | Paramètres et références sauvegardés selon le contenu choisi | Preuve que Moli a cessé d’écrire ; clé de déchiffrement manquante ; nouveaux effets physiques |
| Données Moli et registre | Plans, correspondances et phases sauvegardées | Droit de réactiver une époque ancienne ; une preuve neuve reste nécessaire |
| Version approuvée d’un graphe | Logique antérieure | Retour inverse YAML HA, annulation d’un effet passé, identité de l’exécution courante |
| État retained / snapshot | Dernier état mémorisé et descriptions disponibles | Fraîcheur physique, secrets, appairages, journal de toutes les actions ou backup complet |

**Ne pas restaurer un HA ancien directement contre les appareils en service.** Ses intégrations et automatismes pourraient reprendre avec une vision antérieure de la propriété. Isoler les écritures, restaurer et relire, réconcilier les propriétaires, puis ouvrir le rôle voulu.

### Contenu du dossier de retour

- Versions HA/Moli et configuration du lot.

- Définition originale des workflows et références, version cible et empreintes.

- Registre de migration, générations et preuves acquises.

- État des sessions, helpers et minuteries ; historique à préserver.

- Accès aux coffres et clés de restauration, conservés hors du document.

### Tester la restauration avant le lot

Préparer une sauvegarde HA consultable et une sauvegarde Moli vérifiée. Restaurer dans un environnement isolé, sans appeler les appareils. Contrôler que le lot et ses secrets nécessaires sont réellement couverts.

Le backup Moli inclut `migration.json` et une liste explicite de fichiers. Cette liste ne contient pas actuellement tous les états possibles de la maison, notamment `people.json` et `settings.json` : compléter le plan de sauvegarde du périmètre, sans qualifier le backup comme exhaustif.

[Liste actuelle dans le code](../../../../apps/server/moli-os/src/backup.rs) · [Sauvegardes HA](https://www.home-assistant.io/integrations/backup/)

<a id="memoire"></a>

07

## La mémoire pendant la coexistence.

HA ne libère pas une part fixe de sa RAM à chaque appareil déplacé. Tant que son moteur, ses extensions, sa base ou ses vues restent actifs, leur coût demeure ; Moli et le pont s’y ajoutent.

| Couche | Pendant les deux systèmes | Quand un gain devient possible |
| --- | --- | --- |
| Processus et bibliothèques | HA, Moli et services séparés gardent leur coût propre | Après arrêt réel d’un processus ou d’une extension ; économie à mesurer |
| Valeurs courantes | Une valeur par canal dans chaque copie nécessaire ; température et humidité restent distinctes | En retirant une copie inutile, pas en fusionnant les deux valeurs |
| Descriptions et catalogues | Noms, unités, commandes et tables enum disponibles pour l’interface | Partage des catalogues ; stockage froid ou fichier quand le composant le permet |
| Pont, MQTT et buffers | Connexions, publications retained, queues bornées et temporaires de snapshot | Dimensionnement sur débit/retard, retrait du pont une fois ses dépendances retirées |
| Workflows en cours | Graphe HA actif + brouillon Moli ; parfois traces de comparaison | Après clôture de l’ancien moteur, de ses files et de ses timers ; pas au simple import |
| Registre et secrets | Correspondances et générations durables ; coffres propres à chaque système | Déduplication maîtrisée des métadonnées ; pas de suppression prématurée des preuves ou clés |
| Historique / audio / vidéo | Bases, caches et buffers spécialisés peuvent dominer | Import, archivage et limites spécifiques ; ce n’est pas la taille du petit état scalaire |

### Repères mesurés — des périmètres différents

Mesures datées, pas un devis RAM

Passerelle Rust disque · 27/10**7,22 Mio RSS**

Avec Hub/ponts séparés à 20,22 Mio. À cette capture, seule une source était projetée. Ce n’est pas le coût isolé du nouveau pont HA.

Tables enum · deux exports

<a id="enum-cost"></a>

**8 014 octets**

96 listes, 418 choix avant partage. Allocations des tables mesurées ; ce n’est ni le RSS ni le coût total des points.

État typé sur 64 bits**24 / 32 octets**

`Value` / `Sample` dans le relevé structurel. Un code sélectionné tient sur un octet ; l’état complet garde ses métadonnées et son alignement.

| Banc local du 27/10 | Allocations vivantes après reprise longue | Pic RSS échantillonné | CPU moyen d’un cœur |
| --- | --- | --- | --- |
| Instance A | 14,69 Mio | 65,94 Mio | 9,68 % |
| Instance B | 14,69 Mio | 66,22 Mio | 9,26 % |

Chaque instance du banc porte deux documents de maison, son courtier, un primaire et un passif ; représentation JSON debug et changements synthétiques. Les maximums RSS incluent l’échauffement, la fenêtre CPU est d’environ145s. Le contrôleur est exclu. Ces coûts ne décrivent ni un composant isolé ni le layout compact de production. [Périmètre et données complètes](../../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local.html).

**Ne pas additionner RSS + allocations + payload.** Ces nombres décrivent des comptabilités qui se recouvrent. La RSS regroupe des pages résidentes, les allocations sont demandées au tas, le payload est un volume logique. Additionner les RSS de processus distincts est une enveloppe indicative, pas un comptage de pages physiques uniques.

### Ce qui est optimisé ou prévu

Les tables enum sont séparées des sélections ; les publications d’état sont différentielles. La passerelle POC propose descriptions en RAM ou sur disque, avec lecture par blocs. Ce choix est propre à cette passerelle : il n’a pas été ajouté comme une option universelle à tous les composants.

Un virtuel d’ambiance peut partager l’équipement, pas confondre les points. Le petit banc de17pièces a économisé4 216octets d’allocations de construction avec17objets multicanaux plutôt que34objets, hors index et états du Hub.

### Ce qui reste à mesurer

La RAM incrémentale du nouveau pont HA, composant par composant, n’a pas été isolée. Les économies dues au retrait d’une intégration HA, à l’arrêt complet de HA et à la fusion de modules doivent être mesurées dans des fenêtres comparables.

Un titre musical libre reste du texte. Le stockage inline16octets + réserve partagée bornée reste une proposition à qualifier ; ne pas réserver4Kio à tous les points ni tronquer silencieusement les libellés.

<a id="budget"></a>

### Votre enveloppe de coexistence

Renseignez vos RSS mesurés, en Mio. Les champs restent uniquement dans la page, sans sauvegarde ni envoi. Inclure un broker intégré dans Moli une seule fois ; écrire0 pour un poste réellement absent.

Postes de mémoire mesurés
HA et ses extensions
Moli et ses modules actifs
MQTT / proxy séparés seulement
Autres processus de copie / secours

<a id="budget-total"></a>

À renseignerSomme indicative des RSS de processus distincts

<a id="budget-bar"></a>

<a id="budget-detail"></a>

Aucun gain HA supposé : compléter les quatre postes avant calcul.

Calcul local indisponible sans JavaScript. Formule : HA + Moli + services séparés + copies séparées, sans double compte.

**La baisse de mémoire n’est pas proportionnelle au pourcentage migré.** Mesurer le même système avant/après, en séparant démarrage, repos, trafic et reprise. Retirer HA seulement quand plus aucun composant, scénario, interface ou fournisseur ne dépend de lui ; un historique conservé sur disque ne devient pas de la RAM libre mesurée.

<a id="modules"></a>

08

## Isoler, fusionner et garder un secours.

### Modules séparés pendant la qualification

Activer seulement les modules nécessaires, identifier chaque processus et relever sa RSS, son CPU, ses files et sa disponibilité. L’isolation facilite l’attribution et la tolérance aux pannes ; elle ajoute un coût de processus et de transport.

La fusion de modules peut ensuite partager davantage de ressources. Le POC de groupes et de master existe, mais ses mesures simulées ne donnent pas un coût de production pour chaque pilote réel. [Mesures des topologies](../../preuves/documents/proposition/analyse/v6/modules.html).

### Deux maisons, deux pistes de migration

Chaque maison garde ses identités et son état d’avancement. Un serveur peut être actif pour sa propre maison et passif pour l’autre. La copie de secours conserve de la mémoire en plus ; elle n’est pas un deuxième écrivain.

Le pont de migration HA↔Moli et la réplication de continuité sont des fonctions différentes. Les pannes de pont ont été simulées sur deux instances du Mac ; elles ne qualifient pas une panne de site ni un transfert automatique de radios ou de secrets.

| Serveur | Maison A | Maison B | À préserver pendant une migration |
| --- | --- | --- | --- |
| Dans A | Actif A | Passif B | La migration A ne réactive pas une copie B comme écrivain |
| Dans B | Passif A | Actif B | Un retard de copie A ne change pas l’autorité de B |

Le banc local a maintenu les deux primaires pendant un silence de 120 s, puis repris leurs copies par instantanés. Il a mesuré une convergence en 1,198 s après retour dans ce contexte debug local. Ce chiffre n’est ni un temps de réponse d’appareil ni un RTO entre maisons. [Preuve distincte](../../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local.html).

<a id="validation"></a>

09

## Une fiche et une preuve par lot.

Le plan doit permettre de dire : ce qui est migré, ce qui reste dans HA, ce qui a été observé et à quel moment on s’arrête.

<a id="guide-checklist"></a>

Le périmètre inclut tous les canaux et tous les chemins qui peuvent écrire.
Les identités, références, groupes et helpers du lot sont répertoriés ; les inconnus sont bloquants.
Les sauvegardes du lot ont été relues et restaurées dans un environnement isolé.
Les valeurs, unités, commandes, modes et feedbacks ont été comparés sans effet.
La procédure d’arrêt de l’ancien écrivain est réellement qualifiée pour ce composant.
Le retour inverse, les ordres incertains et les exécutions de workflow en cours ont une règle écrite.
Le lot dispose d’un essai neutre, d’une observation de cycle et d’un relevé mémoire comparable.
Chaque fonction manquante est laissée à HA ou marquée comme indisponible ; rien n’est déclaré équivalent sans preuve.

<a id="checklist-meter"></a>

0 / 8 points relus dans ce guide

Ces coches ne sont qu’un aide-mémoire local. Elles ne constituent pas une preuve pour le registre, n’ouvrent aucune commande et ne sont pas conservées après rechargement.

### Modèle de fiche de lot

| Identité | Lot fictif T0 · installation HA de référence · IDs source et cible |
| --- | --- |
| Avant → après | Appareil : HA → Moli / Workflow : HA conservé dans cette première étape |
| Révision et plan | Révision attendue, empreinte du contenu exact, génération et opération |
| Preuve d’arrêt | Source observée, périmètre, absence d’attente, instant et défi correspondants |
| Contrôles | Actions supportées, garde, état inconnu, refus anciens chemins, coupure/reprise |
| Retour | Quand l’invoquer, quelle version rétablir, qui doit être fermé et quelle observation permet de rouvrir |
| Mémoire | Avant / coexistence / après, mêmes processus et fenêtre ; pic de reprise séparé |
| Décision | Observé / préparé / accordé / à réconcilier ; reste connu dans HA |

Conserver les faits et leurs versions. Ni une couleur verte ni l’absence d’erreur réseau ne remplacent cette lignée.

<a id="preuves"></a>

10

## Où en est le système aujourd’hui ?

| Fonction | État au 28 octobre 2026 | Ce que cela permet de conclure |
| --- | --- | --- |
| Pont MQTT, catalogue typé et compagnon | Implémenté, testé | Échanges et canaux pris en charge ; pas une parité exhaustive de toutes les intégrations HA |
| Chemin HA→Hub→Overkiz | Qualifié en simulation | Ordres, gardes, générations, délais et refus vérifiés avec box en mémoire |
| Registre durable et retour inverse | Implémenté, testé | Phases et preuves exactes ; fermeture après erreur ou redémarrage jusqu’à réconciliation |
| Neutralisation du writer HA réel | Non branchée | Le compagnon n’altère pas les config entries ; la preuve réelle reste bloquante |
| Analyse et réécriture des références | À implémenter | Les nouveaux proxies ne remplacent pas automatiquement les anciens IDs |
| Transfert d’exécution des workflows | À implémenter | Brouillons possibles et provenance préparée ; aucun handoff sûr du moteur encore livré |
| RAM par composant et gain réel après retrait HA | À mesurer | Des repères existent, pas un budget global démontré à parité fonctionnelle |
| Bascule matérielle et usage prolongé | Non qualifiés | Aucune installation réelle migrée par ce premier lot ; renouvellement des reçus/session à qualifier |

**<a id="rust-tests"></a>

487 tests Rust et 27 tests Python avaient passé dans le reçu du premier lot.** Parmi les 27, cinq utilisent les vrais objets Home Assistant 

<a id="ha-version"></a>

2026.10.4, avec I/O MQTT doublée et données temporaires. Ce guide réutilise ces preuves datées ; il ne prétend pas les avoir relancées ni avoir effectué une migration matérielle.

### Sources à ouvrir selon la question

- [Vérification de ce guide](../../preuves/documents/proposition/migration-home-assistant-preuves.json)Contrôles HTML, interactions Chrome et références datées ; aucune nouvelle migration matérielle.

- [Premier lot du pont et ses limites](../../preuves/documents/proposition/analyse/v6/pont-ha-moli.html)Fonctions livrées, refus et intégration simulée.

- [Reçu des tests et empreintes](../../preuves/documents/proposition/analyse/v6/pont-ha-moli-tests.json)Résultats datés et sources correspondant au jalon.

- [Configuration et API du composant](../../reference/home-assistant.md)Activation explicite, secrets, ports et opérations du registre.

- [Mesures mémoire V6](../../preuves/documents/proposition/analyse/v6/mesures.json)Périmètres, enums, textes et tailles structurelles.

- [Deux instances locales : pannes du pont](../../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local.html)120 s de silence, copies et mesures CPU/RSS en debug.

- [Modules fusionnés et séparés](../../preuves/documents/proposition/analyse/v6/modules.html)Banc de topologies ; ne qualifie pas les pilotes réels.

- [Moteur d’automatismes Moli](../../reference/automatismes.md)Approbation, essai à blanc, modes, files et journal.

- [Sauvegarde et exploitation Moli](../../exploitation/operations.md)Lire avec la liste réelle des fichiers sauvegardés.

- [HA : arrêt d’un automatisme](https://www.home-assistant.io/actions/automation.turn_off/)Déclencheurs, stop_actions et effets déjà exécutés.

- [HA : créer et restaurer des sauvegardes](https://www.home-assistant.io/integrations/backup/)Vérifier contenu et moyens de restauration de votre installation.
