# Ce qu’une valeur permet réellement de savoir

Un nombre seul ne suffit pas pour commander. Vous devez connaître son sens, sa source, son âge et l’équipement auquel il appartient ; le temps et l’identité font donc partie du modèle.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Le pilote normalise unité et échelle avant publication. Le hub possède les valeurs vives et distingue observé, reçu et changé. La réception prouve un contact ; seule une observation source nouvelle rafraîchit les points concernés. Une température inchangée peut être fraîche, tandis qu’un cache récemment lu reste ancien.

La mémoire compacte projetée utilise une place, une génération et une incarnation de registre. Les noms métier restent stables dans les données durables. Les durées suivent une horloge monotone ; les rendez-vous suivent l’heure murale. La cause d’une exécution conserve la transition initiale, tandis qu’une condition après attente lit le présent. Ces contrats dépassent encore leur intégration actuelle.

## Fonctionnement

À chaque rapport, le hub contrôle identité et qualité avant d’alimenter les consommateurs. Une échéance dépassée rend la qualité périmée : le dernier nombre reste visible avec son âge, sans devenir une mesure utilisable par défaut. Si l’heure murale est douteuse, le calendrier attend une heure sûre.

Retirer un appareil est un geste humain distinct d’une panne. Le retrait bloque ses usages ; le nettoyage libère ensuite sa place avec une génération nouvelle. Un remplaçant reçoit sa propre identité et son histoire. La succession validée réoriente les usages futurs sans réécrire les mesures anciennes.

## Parcours

1. Identifier la source et normaliser
2. Contrôler génération et fraîcheur
3. Évaluer le présent ou une échéance
4. Retirer ou remplacer avec validation

## Exemple

Deux températures égales ne produisent pas forcément deux changements. Le second rapport ne rafraîchit la mesure que s’il atteste une observation nouvelle ; une simple relecture de cache ne suffit pas.

## Valeurs, temps de mesure et équipements

La valeur passe une seule fois du langage du matériel au canon de la maison. Le hub garde le présent et sa qualité ; la nature du point détermine ensuite le stockage et le calcul. La V3 conserve expressément les mécanismes de la V1 sur les instants, la fraîcheur, les équipements et les familles particulières ; ils ne disparaissent pas avec le remplacement du document.

<a id="donnees-canon"></a>

### Une valeur canonique, plusieurs présentations

**Repère `donnees-canon` · Raccordement partiel.**

Typage et unités déjà structurants ; normalisation complète et codes proposés, non livrés.

Le pilote traduit sens, unité et échelle avant publication. Le stockage conserve une valeur stable, tandis que le libellé traduit appartient à l’affichage.

Réception → contrôle du Kind → inversion ou décalage déclaré → unité canonique → publication au hub ; une écriture applique la transformation inverse.

Un décimal prend la résolution réelle de sa source, jamais un arrondi arbitraire ; une nouvelle unité ou échelle ouvre une version de point.

Null représente l’inconnu ; ni zéro ni chaîne vide ne le remplacent. Les textes sont bornés à 4 000 caractères Unicode.

**Suite et conséquences.** V1 §4 conservé par V3 §13 ; le domaine actuel reste la base de la migration.

**Limites.**

- La fiche canonique à échelle et dictionnaire ne doit pas être présentée comme le contrat courant de tous les pilotes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:169](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L169>) Types et traduction au bord
- [docs/proposition/valeurs-appareils-stockage-v3.md:442](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L442>) Héritage explicite

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-core/src/model.rs:55](<../preuves/code/crates/moli-core/src/model.rs.html#L55>) Sample actuel : valeur et un seul ts
- [crates/moli-archive/src/protocol.rs:1](<../preuves/code/crates/moli-archive/src/protocol.rs.html#L1>) Validation des valeurs exportées existante

<a id="donnees-trois-instants"></a>

### Observé, reçu et changé restent distincts

**Repère `donnees-trois-instants` · Cible proposée.**

Trois instants retenus dans la conception, pas ajoutés au Sample de production.

Un rapport identique avance reçu sans devenir un changement. Après un redémarrage, une valeur restaurée reste incertaine et se réconcilie silencieusement.

Observé situe la mesure selon la source ; reçu situe le rapport au hub ; changé situe la dernière transition réelle.

Chaque appareil conserve aussi son dernier contact, y compris pour un message sans valeur. DriverCtx pourrait recevoir un horodatage source facultatif.

Au démarrage, restaurer la fiche sans événement ; comparer ensuite au récent et garder l’information la plus récente sans déclencher un automatisme.

**Suite et conséquences.** V1 §5 hérité par V3 ; mémoire v2 transporte les trois instants dans ses fiches.

**Limites.**

- Réémettre une restauration comme un changement ajouterait des relevés et des départs artificiels.
- L’horodatage source ne doit pas prendre la place du contact mesuré localement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:225](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L225>) Règles des trois instants
- [docs/proposition/valeurs-appareils-stockage.md:817](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L817>) Réconciliation silencieuse

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-core/src/model.rs:55](<../preuves/code/crates/moli-core/src/model.rs.html#L55>) Un seul ts dans Sample courant
- [crates/moli-runtime/src/hub.rs:2116](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2116>) Événements de valeurs restaurées encore construits puis émis

<a id="donnees-qualite"></a>

### Fraîcheur et santé : deux garanties différentes

**Repère `donnees-qualite` · Raccordement partiel.**

Disponibilité et supervision présentes ; qualité fine, rapport attendu et péremption unifiée proposés.

Le contact de l’appareil prouve que son transport répond ; la fraîcheur d’un point prouve que sa source de mesure a avancé. Une température inchangée peut être fraîche, tandis qu’une valeur relue dans un cache peut rester périmée.

Tout rapport valide peut avancer reçu et le contact de l’appareil. L’échéance de fraîcheur avance uniquement pour les points dont le rapport prouve une observation source nouvelle ; la réception d’une batterie ne rajeunit pas la température et une réponse cache ne rajeunit rien par sa seule arrivée.

Le module distingue observé, reçu et changé, annonce la source et les points couverts par vu/, et déclare le rythme attendu avec ses pertes tolérées. Une source sans instant fiable porte cette limite ; le hub n’invente pas une observation à l’instant de réception.

L’échéancier publie l’expiration comme un événement de qualité : les feuilles composées sont relues et une attente exige encore une valeur admissible. Le dernier nombre reste consultable avec son âge ; il ne commande pas comme une mesure valide.

La pause d’un fournisseur suspend l’attente du transport, pas le vieillissement de ses points. Les variantes d’appareils sans rapport périodique gardent une disponibilité explicitement inconnue plutôt qu’une panne calculée depuis leur dernier appui.

**Suite et conséquences.** V1 §8 conservé ; mémoire v2 corrige le simple calcul à la lecture pour la fraîcheur du point.

**Limites.**

- Les rythmes chiffrés des tableaux sont des exemples, pas une garantie vérifiée pour chaque matériel.
- Le banc mémoire prouve un modèle, pas le raccordement de tous les pilotes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:351](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L351>) Rythmes, qualités et cascade
- [docs/proposition/memoire-v2.md:509](<../preuves/code/docs/proposition/memoire-v2.md.html#L509>) Péremption publiée comme événement

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/valeurs.rs:207](<../preuves/code/tools/memoire-banc/src/valeurs.rs.html#L207>) État proposé et colonnes de santé
- [crates/moli-runtime/src/hub.rs:2209](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2209>) Disponibilité actuelle distincte des valeurs

<a id="donnees-filtres"></a>

### Filtrer l’historique sans masquer les seuils

**Repère `donnees-filtres` · Cible proposée.**

Anti-rebond au bord seulement si prouvé ; bande au stockage recommandée, adoption encore à valider.

L’automatisme reçoit la valeur exacte. Seule la copie historique peut absorber du bruit, avec un résumé de ce qu’elle a absorbé.

Un rebond démontré se traite dans le pilote ou profil, car un bref aller-retour de porte peut être un événement réel.

Mesure : la bande garde aire temporelle, min, max et nombre de rapports ; la ligne écrite ferme l’intervalle précédent.

État, occurrence et index ne partagent pas ce filtre : conserver les transitions ; garder le dernier index avant remise à zéro.

Précision de cible : un intervalle coupé à l’heure expose lo/hi réellement observés ; si une borne epsilon stricte est promise, la fermeture sur excursion prime sur intervalle_min.

**Suite et conséquences.** V1 séparait bande morte, intervalle minimal et accumulateur ; V2/V3 les remplacent par le relevé à bande.

**Limites.**

- Le gain de 4,6 sur les lignes est synthétique ; il dépend du bruit réel.
- Une coupure perd le résumé de bande ouverte si celui-ci n’a pas été figé.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:244](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L244>) Séparation bord/stockage
- [docs/proposition/valeurs-appareils-stockage-v3.md:167](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L167>) Algorithme du relevé à bande

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/storage-writes/parquet_forms.py:1](<../preuves/code/tools/storage-writes/parquet_forms.py.html#L1>) Outil existant comparant les formes synthétiques
- [crates/moli-history/src/lib.rs:1](<../preuves/code/crates/moli-history/src/lib.rs.html#L1>) Recorder actuel, sans portage du mécanisme V3 constaté

<a id="donnees-roles"></a>

### Composer les équipements par liaisons

**Repère `donnees-roles` · Cible proposée.**

Généralisation de D12 proposée ; [[equipment]] et son édition restent à décider.

Un équipement relie des rôles à des points physiques au lieu de recopier leurs valeurs. Sa qualité indique normal, dégradé ou indisponible selon les rôles encore utilisables.

Définir commande, état, mesure et consigne comme liens avec inversion, codes ou échelle sans perte.

Une lecture suit la source et transforme sa valeur et sa courbe ; l’écran expose la provenance. Une commande suit hub → garde → pilote source.

Un portail avec commande saine mais contact perdu reste commandable avec retour d’état absent ; l’inverse devient lecture seule. Une valeur calculée apporte une information nouvelle et se stocke une seule fois.

**Suite et conséquences.** V1 §9 intégralement conservé dans V3 §13 ; D12 sert de précédent limité aux luminaires.

**Limites.**

- Une liaison ne doit pas créer une seconde histoire indépendante du point source.
- Un profil de scène vise des valeurs cibles ; ce concept reste distinct de la composition d’un équipement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:386](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L386>) Rôles, liaisons et mode dégradé
- [docs/proposition/valeurs-appareils-stockage-v3.md:446](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L446>) Héritage V1 §9

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-core/src/model.rs:25](<../preuves/code/crates/moli-core/src/model.rs.html#L25>) Membres de Device et portée de garde existants
- [crates/moli-runtime/src/hub.rs:1](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L1>) Hub actuel restant le chemin de commande

<a id="donnees-natures"></a>

### Déclarer la nature, pas la déduire de l’unité

**Repère `donnees-natures` · Cible proposée.**

Cible de revue : nature explicite, séparée de la famille ; interdire toute moyenne d’index et toute nouvelle agrégation non déclarée.

Une mesure, un index, une occurrence et un résumé de période ne se calculent pas de la même façon. La nature donne la forme et la fonction ; la famille D13 donne l’horizon.

Mesure → moyenne pondérée, min, max et couverture ; état → transitions et durées ; occurrence → comptage.

Index monotone ou à remise → deltas ; résumé de période → non historisé et recalculable, jamais réadditionné.

La classification actuelle par sémantique puis unité reste utile pour la conservation, mais un kWh de bilan ne devient pas pour autant un compteur.

**Suite et conséquences.** V1 §7.5 précise le cumul ; V2/V3 généralisent « le type décide ».

**Limites.**

- L’archive interdit Sum sur un index mais accepte encore d’autres agrégations inadaptées ; la règle de nature est à renforcer.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:315](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L315>) Nature déclarée et résumés de période
- [docs/proposition/valeurs-appareils-stockage-v3.md:137](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L137>) Matrice nature/forme/filtre/paliers

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-history/src/policy.rs:1](<../preuves/code/crates/moli-history/src/policy.rs.html#L1>) Classement de conservation actuel
- [crates/moli-energy/src/points.rs:163](<../preuves/code/crates/moli-energy/src/points.rs.html#L163>) Points énergie de synthèse distincts des compteurs

<a id="donnees-familles-personnelles"></a>

### Données scolaires et médias : modèles dédiés

**Repère `donnees-familles-personnelles` · Cible proposée.**

Choix de conception retenu par cette consolidation, avec les sources antérieures et les preuves d’existant citées séparément.

Une évaluation scolaire est un enregistrement métier et une lecture média une session. Ces données personnelles ne suivent pas automatiquement la rétention d’un capteur.

Une évaluation conserve élève autorisé, année scolaire, matière, date, note, barème, coefficient et exclusion. La moyenne officielle reste distincte d’une moyenne recalculée. Les identités privées ne sont pas des appareils ni des codes publics du catalogue.

Le profil cible conserve par défaut l’année scolaire courante et les 90 jours suivant sa fin, sans archivage automatique des données d’enfants. Les droits sont vérifiés par personne ; une conservation supplémentaire exige un accord distinct. Ce défaut de conception n’applique aucune purge au logiciel actuel.

Une session média référence un contenu unique avec début et fin, plutôt qu’une mesure de position à chaque seconde. Le profil cible conserve les sessions trente jours sans archive par défaut ; le titre s’efface dans le dictionnaire unique et les références périmées deviennent un contenu inconnu.

**Suite et conséquences.** V1 §11 conservé par V3 §13 ; V3 étend le dictionnaire de contenus sans transformer les notes en mesures.

**Limites.**

- L’effacement d’un dictionnaire courant ne prouve pas l’effacement de titres dans sauvegardes ou anciennes révisions.
- L’entrée des notes dans le périmètre nécessite encore une décision explicite.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:443](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L443>) Familles particulières héritées
- [docs/proposition/valeurs-appareils-stockage-v3.md:361](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L361>) Dictionnaire de contenus et sessions

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-core/src/model.rs:55](<../preuves/code/crates/moli-core/src/model.rs.html#L55>) Sample n’est pas un modèle de dossier scolaire
- [crates/moli-archive/src/parquet.rs:27](<../preuves/code/crates/moli-archive/src/parquet.rs.html#L27>) Archive générique actuelle, pas de sessions typées V3

## Mémoire fixe et état des workflows

La proposition remplace les recherches par noms dans le chemin fréquent par des fiches numérotées. Les noms restent les identités durables ; programme, exécutions, valeurs et agendas ont chacun leur mémoire. Les gains cités appartiennent à un banc autonome : les structures de production et leur portage restent distincts.

<a id="donnees-adresse"></a>

### Lire une fiche par place, vérifier sa génération

**Repère `donnees-adresse` · Qualification restante.**

Principe proposé et mesuré, sans remplacement du hub courant.

La référence compacte u32 contient une place de 24 bits et une génération de 7 bits. Le hub calcule la place, vérifie sa génération et son incarnation de registre, puis lit sa fiche sans rechercher un nom à chaque accès.

Le bord traduit l'identité métier stable en une référence locale typée. Le bit supérieur reste réservé aux causes temporelles ; les types Point, Appareil et Noeud empêchent de mélanger leurs espaces.

Lire utilise Vec[place], après vérification de la génération ; le numéro complet n'est donc plus un indice brut. Une référence de cache porte aussi l'incarnation. Le déplacement du tableau n'expose aucune adresse mémoire et ne modifie pas les identités métier.

Le banc mémoire v2 mesure les fiches compactes Vif de 40 octets, Def de 16 et Sante de 20, les tiroirs de textes séparés et environ 124 octets par point tout compris. Le nettoyage ajoute le contrôle générationnel. Ces tailles décrivent leurs prototypes datés, pas une mesure du produit intégré.

**Suite et conséquences.** Mémoire v1 → v2 conserve l’adresse calculée ; nettoyage propose ensuite un masque de place et une génération.

**Limites.**

- Les nanosecondes du microbanc ne mesurent ni HTTP ni délai d’un ordre physique.
- Les réserves de vecteurs et le tiroir doivent rester bornés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:198](<../preuves/code/docs/proposition/memoire-v2.md.html#L198>) Adresse, numéro et cache
- [docs/proposition/memoire-v2.md:358](<../preuves/code/docs/proposition/memoire-v2.md.html#L358>) Fiches, colonnes et tiroirs

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/valeurs.rs:84](<../preuves/code/tools/memoire-banc/src/valeurs.rs.html#L84>) Structures fixes du prototype
- [crates/moli-core/src/model.rs:55](<../preuves/code/crates/moli-core/src/model.rs.html#L55>) Sample de production reste différent

<a id="donnees-annuaire"></a>

### Un annuaire durable avant d’utiliser les numéros

**Repère `donnees-annuaire` · Cible proposée.**

Choix de conception retenu par cette consolidation, avec les sources antérieures et les preuves d’existant citées séparément.

Le rang compact est local à un registre ; le nom métier reste stable entre fichiers, imports et archives. Toute nouvelle attribution est admise dans l’état critique avant publication, avec place, génération et incarnation.

La cible conserve l’annuaire dans l’état vif, la file du gardien, les pairs et l’instantané. Elle ne garde pas un journal disque d’attribution par numéro en parallèle de HA v2. Une attribution n’est publiée qu’après son admission dans la garantie de reprise annoncée.

meta/ annonce le numéro complet et l’incarnation, val/ le référence. Un client inconnu redemande la métadonnée ; une génération périmée interdit la lecture et la commande.

Une reprise depuis un pair conserve l’incarnation et ses attributions. Une reprise obsolète sans pair ouvre une incarnation nouvelle avant l’activité ; les caches se vident et rechargent meta/. Une clé d’engagement déjà créée garde pourtant son identité opaque d’origine : l’incarnation de cache ne réécrit pas l’identité de l’effet.

**Suite et conséquences.** Décision MQTT conservée ; cases condamnées de mémoire v2 remplacées par les générations de nettoyage.

**Limites.**

- Extension d’incarnation à implémenter et qualifier ; les numéros du hub et ids SQL restent indépendants.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:270](<../preuves/code/docs/proposition/memoire-v2.md.html#L270>) Annuaire et numéros persistés
- [docs/proposition/memoire-v2.md:342](<../preuves/code/docs/proposition/memoire-v2.md.html#L342>) Décision MQTT
- [docs/proposition/nettoyage-equipements.md:652](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L652>) Retour sans pair sur vieil instantané

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/nettoyage-banc/src/numeros.rs:19](<../preuves/code/tools/nettoyage-banc/src/numeros.rs.html#L19>) Numéro entier à génération
- [tools/memoire-banc/src/valeurs.rs:148](<../preuves/code/tools/memoire-banc/src/valeurs.rs.html#L148>) Annuaire du banc mémoire

<a id="donnees-expiration"></a>

### Une colonne d’échéances, réveillée au plus proche

**Repère `donnees-expiration` · Qualification restante.**

Méthode R recommandée et mesurée ; aucune tâche d’expiration unifiée livrée démontrée.

Le numéro dit où lire une fiche, pas quelles fiches ont expiré. Une colonne contiguë de quatre octets permet de trouver les échéances avec un passage très court, seulement quand cela peut servir.

À chaque rapport, écrire échéance = maintenant monotone + délai précalculé ; le prochain passage rend le minimum restant.

Un rapport dont l’échéance est plus proche avance le réveil. Les colonnes couvrent santé, fraîcheur, attentes, exécutions et minuteries.

Le banc compare calcul à chaque seconde, colonne à chaque seconde, colonne au plus proche et tas : mêmes muets, environ 26 passages/h à ×1 pour la méthode recommandée.

**Suite et conséquences.** V1 proposait un échéancier commun ; mémoire v2 mesure la colonne et écarte le tas plus coûteux à alimenter.

**Limites.**

- Le passage reste proportionnel au nombre de places, même si son coût est bas.
- La mesure Apple M4 n’est pas une qualification Pi.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:416](<../preuves/code/docs/proposition/memoire-v2.md.html#L416>) Quatre familles d’expiration
- [docs/proposition/memoire-v2.md:448](<../preuves/code/docs/proposition/memoire-v2.md.html#L448>) Comparaison de méthodes

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/echeances.rs:43](<../preuves/code/tools/memoire-banc/src/echeances.rs.html#L43>) Passage par blocs
- [tools/memoire-banc/src/echeances.rs:241](<../preuves/code/tools/memoire-banc/src/echeances.rs.html#L241>) Accord des méthodes contrôlé par le banc

<a id="donnees-proprietaire"></a>

### Un seul propriétaire, des copies compactes

**Repère `donnees-proprietaire` · Cible proposée.**

Recommandation de partage de mémoire, pas décision de remplacer tous les verrous.

Le hub possède ses colonnes et les modifie seul. Les écrans et API reçoivent une copie ; le moteur entretient un miroir compact par les sorties du hub.

Éviter de retenir le rédacteur avec un lecteur lent : produire un instantané de lecture puis rendre le contrôle au hub.

Le banc mesure une copie de l’état vif et de la santé à environ 12 µs à ×1 ; il compare aussi verrou, snapshot partagé et lectures atomiques.

L’agenda suit la même responsabilité : table du hub, copie du moteur pour les rappels. Une perte de messages impose reconstruction du miroir.

**Suite et conséquences.** Mémoire v1 conservée par v2 ; la HA applique cette copie entre machines.

**Limites.**

- Une copie a un rang et une date ; elle ne doit pas être présentée comme plus fraîche que sa source.
- La mesure ne prouve pas l’absence de verrou dans le runtime courant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:552](<../preuves/code/docs/proposition/memoire-v2.md.html#L552>) Comparaison des partages et recommandation

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/valeurs.rs:207](<../preuves/code/tools/memoire-banc/src/valeurs.rs.html#L207>) État compact du banc
- [crates/moli-runtime/src/hub.rs:517](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L517>) Modèle actuel avec états restaurés

<a id="donnees-programme"></a>

### Compiler les graphes et indexer par point

**Repère `donnees-programme` · Qualification restante.**

Forme proposée mesurée ; défauts actuels encore visibles dans le code consulté.

Un programme immuable contient plans, nœuds, liens, règles, textes et index par point. Un changement ne parcourt alors que les déclencheurs qui le lisent.

Les plans de 12 o, nœuds de 32 o, liens de 8 o et règles de 16 o se rangent en tableaux ; debut[n]..debut[n+1] ouvre la liste des déclencheurs.

Recompiler le programme entier à chaque validation puis le remplacer d’un bloc : environ 0,45 ms à ×1 dans le banc v2.

Les exécutions utilisent (automatisme, rang du nœud), donc un autre automatisme recompilé ne déplace pas leur curseur ; une logique modifiée arrête ses propres exécutions et attend validation.

**Suite et conséquences.** V1/V2 conservent le même schéma ; mémoire v2 ajoute les fiches calendaires au programme.

**Limites.**

- ×3 et ×10 dépassent le plafond courant de 400 automatismes ; ce sont des projections.
- Le coût du banc ne comprend pas toutes les allocations et le texte du départ courant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:627](<../preuves/code/docs/proposition/memoire-v2.md.html#L627>) Programme compilé et stabilité des curseurs

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/workflows.rs:412](<../preuves/code/tools/memoire-banc/src/workflows.rs.html#L412>) Noeud fixe du banc
- [crates/moli-automation/src/engine.rs:351](<../preuves/code/crates/moli-automation/src/engine.rs.html#L351>) Balayage courant des déclencheurs

<a id="donnees-execution"></a>

### Une exécution garde sa cause, mais relit le présent

**Repère `donnees-execution` · Cible proposée.**

Lecture du présent, cause complète et flux en avant décidés par le propriétaire le 23/10 ; portage non démontré.

Après une attente, une condition lit la maison actuelle. La fiche d’exécution de 64 octets conserve séparément la transition qui a lancé le flux, accessible explicitement comme cause.

La fiche contient automatisme, curseur, réveil, demande en vol, génération, état, version, cause point/déclencheur/instant/valeur/précédente et registre.

Une étape franchie ne se rejoue pas ; restart relance, single ignore le nouveau départ et queued garde une file bornée.

Une réponse tardive porte case et génération : elle ne peut pas achever l’exécution suivante occupant la même case. Les textes seuls vont dans un tiroir variable.

**Suite et conséquences.** La v1 avait déjà évolué de 32 à 64 o après décision ; v2 conserve cette cause et ajoute des marques horloge/agenda.

**Limites.**

- Le moteur courant garde surtout une phrase de cause ; la fiche complète reste proposée.
- Une réponse d’ordre sans issue ne doit pas être renvoyée au redémarrage.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:682](<../preuves/code/docs/proposition/memoire-v2.md.html#L682>) Fiche et génération
- [docs/proposition/memoire-v2.md:727](<../preuves/code/docs/proposition/memoire-v2.md.html#L727>) Décision lecture actuelle/cause

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/moteur.rs:1](<../preuves/code/tools/memoire-banc/src/moteur.rs.html#L1>) Moteur de référence et générations
- [crates/moli-automation/src/run.rs:594](<../preuves/code/crates/moli-automation/src/run.rs.html#L594>) holds relit actuellement le hub

<a id="donnees-attentes-composees"></a>

### Attentes de 24 octets et vérités composées

**Repère `donnees-attentes-composees` · Cible proposée.**

Composées dès V7 décidées ; taille et fraîcheur corrigées en v2 ; contrôle de lisibilité ajouté par nettoyage.

Une durée se revérifie sur l’instant changé, sans une tâche par minuterie. Les déclencheurs composés gardent une vérité incrémentale, reconstruite depuis les valeurs quand il faut.

Armement : échéance monotone, depuis, dernier depuis déjà parti et point de cause ; à l’échéance, comparer changé à depuis et vérifier qualité et lisibilité.

Un « si » calcule à la demande ; le réseau sert aux composées avec un octet par feuille et compteurs. Il ne part que sur faux → vrai, avec au plus un départ par vraie-depuis.

Appliquer ensemble toutes les valeurs d’un même message avant de lire les bascules. Une feuille de valeur mauvaise est fausse ; reconstruire après démarrage, recompilation ou perte de messages.

« Attendre que » ne suit que ses points ; cela remplace l’abonnement de chaque attente à tout le bus actuel.

**Suite et conséquences.** 16 o annoncés en v1 mais 52 o réels ; 24 o en v2 sans copie de cause. Nettoyage ajoute « la valeur se lit encore ». 

**Limites.**

- Une valeur revenue à l’identique ne suffit pas : il faut comparer l’instant de transition.
- Les 29 tests et 17 mutations publiés valident le moteur de référence, pas le moteur livré.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:746](<../preuves/code/docs/proposition/memoire-v2.md.html#L746>) Attente corrigée
- [docs/proposition/memoire-v2.md:884](<../preuves/code/docs/proposition/memoire-v2.md.html#L884>) Conditions composées
- [docs/proposition/nettoyage-equipements.md:624](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L624>) Lisibilité en plus de changé

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:427](<../preuves/code/crates/moli-automation/src/run.rs.html#L427>) Chaque attente s’abonne aujourd’hui au bus
- [crates/moli-automation/src/engine.rs:477](<../preuves/code/crates/moli-automation/src/engine.rs.html#L477>) Une tâche dort pour for_s
- [tools/memoire-banc/README.md:36](<../preuves/code/tools/memoire-banc/README.md.html#L36>) 17 mutations conservées, non rejouées ici

## Calendrier, agendas et reprise temporelle

Le temps écoulé et le calendrier répondent à deux horloges différentes. Un moteur commun range les règles en fiches et ne se réveille qu’à la prochaine échéance. Les décisions du 23 octobre précisent la seconde, les nuits, les rappels et leur rattrapage ; les défauts de l’ancien moteur restent à corriger dans le produit.

<a id="donnees-deux-horloges"></a>

### Deux horloges, un seul réveil

**Repère `donnees-deux-horloges` · Cible proposée.**

Correction de conception v2 ; pas une propriété acquise de tout le runtime actuel.

Les durées utilisent le monotone, les rendez-vous utilisent le mural. Un relais du même démarrage d'hôte conserve l'origine monotone ; après un autre démarrage, la reprise reconvertit depuis les échéances murales quand l'heure est sûre.

Les durées vives utilisent des secondes u32 ; observé, changé et calendrier utilisent des millisecondes murales u64. Le changement NTP ne prolonge pas une attente et ne déclare pas un appareil muet.

Le relais du gardien porte boot_id et l'origine monotone. Sur le même boot_id, les échéances sont reprises directement. L'instantané exportable conserve la version murale ; après nouveau boot_id, calculer maintenant_mono + échéance_murale − maintenant_mural, uniquement après validation de l'heure.

Une heure murale non sûre suspend le calendrier, pas les durées nouvellement armées. La santé des appareils reçoit une grâce de démarrage. Au réveil, un écart d'une seconde entre les avancées des deux horloges recale le calendrier sans réémettre une occurrence déjà connue.

**Suite et conséquences.** V1 l’annonçait sans le tenir dans son moteur ; v2 corrige le code du banc et ajoute des mutations.

**Limites.**

- Une heure murale incertaine au redémarrage reste une limite distincte de la monotone.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:530](<../preuves/code/docs/proposition/memoire-v2.md.html#L530>) Deux horloges et conversion de reprise
- [docs/proposition/memoire-v2.md:989](<../preuves/code/docs/proposition/memoire-v2.md.html#L989>) Un seul réveil

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/minuteries.rs:1](<../preuves/code/tools/memoire-banc/src/minuteries.rs.html#L1>) Deux horloges dans les minuteries du banc
- [tools/memoire-banc/src/moteur.rs:1](<../preuves/code/tools/memoire-banc/src/moteur.rs.html#L1>) Moteur de référence mis à jour

<a id="donnees-fiches-calendaires"></a>

### Le calendrier rangé dans des fiches fixes

**Repère `donnees-fiches-calendaires` · Qualification restante.**

Fiches de 24 o plus 25 o d’état mesurées ; extension calendaire proposée.

Heures, soleil, périodes, dates portées par des valeurs et rappels partagent une fiche. Les niveaux comme nuit ou plage deviennent des points du hub partagés par tous.

Le hub possède les niveaux ; le programme possède les déclencheurs. La dernière occurrence reprend par (automatisme, rang) après recompilation.

Une fiche porte genre, jours, bornes, décalage, cible et point ; prochaine/dernière occurrence, niveau et événements restent dans l’état mutable.

Une heure portée par une valeur ne réarme que les fiches qui lisent ce point. Mois et jour du mois sont une capacité envisagée, ni écrite ni testée.

**Suite et conséquences.** Mémoire v2 explicite ce que la v1 ne détaillait pas pour plages et soleil.

**Limites.**

- Ne pas annoncer un cron général avec mois et jours du mois comme livré.
- La déduplication des plages distinctes doit préserver leur fuseau et leur sémantique.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1008](<../preuves/code/docs/proposition/memoire-v2.md.html#L1008>) Fiche, genres et deux propriétaires
- [docs/proposition/memoire-v2.md:868](<../preuves/code/docs/proposition/memoire-v2.md.html#L868>) Niveaux projetés en valeurs

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/calendrier.rs:62](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L62>) Fiche du prototype
- [tools/memoire-banc/src/calendrier.rs:400](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L400>) Réarmement sur valeur changée

<a id="donnees-heure-sure"></a>

### Attendre une heure sûre avant le calendrier

**Repère `donnees-heure-sure` · Cible proposée.**

Règle v2 proposée et éprouvée dans le banc ; raccordement au signal système non démontré.

Une machine sans horloge à pile peut démarrer à une date ancienne. Les durées peuvent courir, mais aucun départ calendaire ne s’arme tant que l’heure n’est pas sûre.

Détecter la synchronisation de l’horloge de l’hôte ; ne pas confondre processus lancé et heure fiable.

Lorsqu’elle devient sûre, armer depuis maintenant : ne rien déclencher et ne compter aucune occurrence manquée pour la période non fiable.

Les réglages d’heure ultérieurs recalent seulement les règles calendaires ; les durées restent monotones.

**Suite et conséquences.** Ajout v2 absent du mécanisme horaire détaillé en v1.

**Limites.**

- La consultation réelle de l’état de synchronisation Linux/Pi n’est pas prouvée par une variable du banc.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1001](<../preuves/code/docs/proposition/memoire-v2.md.html#L1001>) Heure sûre et absence de rattrapage antérieur

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/moteur.rs:1](<../preuves/code/tools/memoire-banc/src/moteur.rs.html#L1>) État d’heure sûre dans le modèle
- [crates/moli-automation/src/engine.rs:499](<../preuves/code/crates/moli-automation/src/engine.rs.html#L499>) on_clock courant lit l’heure locale directement

<a id="donnees-changements-heure"></a>

### Changements d’heure et nuits traversant minuit

**Repère `donnees-changements-heure` · Cible proposée.**

Nuit lundi→mardi décidée le 23/10 ; migration avec signalement des changements de sens.

Une heure absente part au saut et une heure répétée part une seule fois à la première. Une plage nocturne appartient au jour où elle commence.

Au printemps, 02:30 absent devient 03:00 ; une plage entièrement avalée par le saut ne s’ouvre pas.

À l’automne, un niveau vaut sur les deux copies, mais l’occurrence fixe ne part qu’une fois ; une période compte le temps réel aligné UTC.

Les règles « lundi 22 h–6 h » passent de lundi 0–6 + 22–24 au lundi soir→mardi matin. La migration doit nommer chaque automatisme affecté.

**Suite et conséquences.** La v2 corrige les déclencheurs horaires et rejoint WeeklySchedule ; les plannings hebdomadaires ne sont pas rejoués par ce banc.

**Limites.**

- Un changement de sens sans avertissement modifierait les nuits d’action d’automatismes déjà approuvés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1056](<../preuves/code/docs/proposition/memoire-v2.md.html#L1056>) Règles des changements d’heure
- [docs/proposition/memoire-v2.md:1112](<../preuves/code/docs/proposition/memoire-v2.md.html#L1112>) Décision de nuit et migration

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/calendrier.rs:524](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L524>) Tests de répétition et saut existants
- [crates/moli-automation/src/run.rs:651](<../preuves/code/crates/moli-automation/src/run.rs.html#L651>) Filtre du jour séparé de la plage actuelle

<a id="donnees-rattrapage"></a>

### Rattraper selon la fenêtre d'utilité déclarée

**Repère `donnees-rattrapage` · Cible proposée.**

Reprise à l’heure décidée par le propriétaire ; sémantique détaillée dans mémoire v2.

Deux minutes est le défaut des occurrences horaires ordinaires, pas une règle uniforme de toute action. Les rappels d'agenda restent utiles avant le début du rendez-vous, et un bail se termine en rétablissant sa valeur même après un retard.

Chaque étape compilée porte une fenêtre d'utilité : occurrence horaire ordinaire, deux minutes ; rappel d'agenda, avant le début ; demande humaine ou produit, avant leur expiration déclarée ; fin de bail, restauration au terme même si elle est tardive.

Une attente de condition échue pendant la panne est revérifiée sur la génération, la qualité et changé. L'exécution reprend au même curseur seulement si cette attente et la prochaine étape restent admissibles ; une étape franchie n'est pas rejouée.

La dernière occurrence partie est conservée dans l'état critique de reprise. Saut d'heure et panne utilisent le même calcul des échéances échues. Au-delà de l'utilité, produire manquée ; plusieurs manques sont regroupés dans une alerte comptée, sans rafale d'actions anciennes.

**Suite et conséquences.** V1 stockage proposait de reprendre sans rattraper ; décision mémoire du 23/10 remplace cette option.

**Limites.**

- La fenêtre d’incertitude d’une bascule HA prime sur le simple rattrapage : ne pas renvoyer une action peut-être déjà partie.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1077](<../preuves/code/docs/proposition/memoire-v2.md.html#L1077>) Rattraper et ne jamais repartir deux fois
- [docs/proposition/memoire-v2.md:1303](<../preuves/code/docs/proposition/memoire-v2.md.html#L1303>) Contrats de reprise

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/calendrier.rs:618](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L618>) Test du seuil de deux minutes
- [crates/moli-automation/src/engine.rs:319](<../preuves/code/crates/moli-automation/src/engine.rs.html#L319>) Moteur actuel marque la minute au démarrage

<a id="donnees-agendas"></a>

### Agenda séparé, sept jours et rappels utiles

**Repère `donnees-agendas` · Cible proposée.**

Horizon, absence de titres et rappel tardif décidés par le propriétaire le 23/10.

L’agenda garde des intervalles futurs dans une table propre, pas un point par rendez-vous. Le hub en projette seulement quelques valeurs utiles aux règles.

Garder sept jours glissants plus les événements en cours ; l’horizon doit couvrir le plus grand décalage de rappel plus une période de lecture.

Un événement fait 24 o : début, fin, numéro d’agenda et numéro stable ; ni titre ni participant. Remplacer la table d’un bloc à chaque lecture.

Un déclencheur « dix minutes avant » est une seule fiche pour tout l’agenda ; départs ordonnés par (instant, numéro), même pour deux événements simultanés.

Un ajout tardif ou une panne permet le rappel tant que le rendez-vous n’a pas commencé ; après le début il est manqué. Table et dernière occurrence suivent l’instantané.

Cible retenue : table chargée transportée en fragments≤4Kio, remplacée atomiquement après réassemblage contrôlé.

**Suite et conséquences.** Ajout mémoire v2 ; les valeurs de calendrier existantes restent des projections, pas toute la table future.

**Limites.**

- Le message de table proposé fait environ 5 Ko pour une semaine chargée et doit être découpé pour le plafond réseau de 4 Kio.
- Ne pas publier l’identifiant privé de la source à la place du numéro d’événement local.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1138](<../preuves/code/docs/proposition/memoire-v2.md.html#L1138>) Table, horizon, confidentialité et rappels
- [docs/proposition/memoire-v2.md:1356](<../preuves/code/docs/proposition/memoire-v2.md.html#L1356>) Décisions après v2

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/calendrier.rs:269](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L269>) Recherche de prochaine occurrence d’agenda
- [tools/memoire-banc/src/calendrier.rs:729](<../preuves/code/tools/memoire-banc/src/calendrier.rs.html#L729>) Deux événements simultanés donnent deux rappels

<a id="donnees-precision-minuteries"></a>

### La seconde pour planifier, sans promesse temps réel

**Repère `donnees-precision-minuteries` · Qualification restante.**

Seconde décidée ; minuteries proposées dans la forme compacte, principe de reprise déjà existant.

La résolution des calculs ne garantit pas l’heure d’un réveil ni d’un appareil. Le banc recommande la seconde et conserve les millisecondes dans les calculs sans promettre de réveil à la milliseconde.

Par réveil au plus proche, le coût suit les occurrences, pas une boucle à 1 000 Hz : environ 0,51 ms CPU/jour pour 400 règles dans la série citée.

Les pires retards publiés atteignent 27 ms, et un essai antérieur non conservé 0,27 s ; une impulsion courte appartient au pilote ou à l’appareil.

Une minuterie vit en monotone et se range en mural, 24 o ; si le reste calculé dépasse sa durée après recul d’horloge, elle passe « horloge invalide » au lieu de repartir seule.

**Suite et conséquences.** V2 corrige le coût des durées et ajoute des mesures de précision ; aucune garantie temps réel nouvelle.

**Limites.**

- Conteneurs sur M4 partagé ; temps absolus à refaire sur Pi et charge réelle.
- 29 tests et 17 mutations publiés n’ont pas été rejoués pour cette revue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/memoire-v2.md:1213](<../preuves/code/docs/proposition/memoire-v2.md.html#L1213>) Mesure et décision de précision
- [docs/proposition/memoire-v2.md:1122](<../preuves/code/docs/proposition/memoire-v2.md.html#L1122>) Minuteries et reprise impossible

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/memoire-banc/src/minuteries.rs:147](<../preuves/code/tools/memoire-banc/src/minuteries.rs.html#L147>) Reprise impossible explicitement testée
- [tools/memoire-banc/src/precision.rs:1](<../preuves/code/tools/memoire-banc/src/precision.rs.html#L1>) Microbanc de réveil existant

## Retrait, succession et réutilisation des places

La conception la plus récente distingue l’absence d’un matériel de sa suppression voulue. Le retrait humain reste réversible trente jours ; le lot libère les places avec génération suivante, puis un déménagement rare réduit les colonnes. La succession réécrit les références par noms sans falsifier l’histoire de l’ancien équipement.

<a id="donnees-absent-retire"></a>

### Absent et retiré sont deux états différents

**Repère `donnees-absent-retire` · Cible proposée.**

Décision propriétaire : pas de retrait automatique ; rappel après30j, grâce30j.

Un appareil temporairement absent conserve sa place et ses références. Retirer est un geste explicite qui interdit immédiatement lectures d’usage et commandes, puis prépare le nettoyage.

En service → absent sur disparition de catalogue ou arrêt d’intégration ; qualité mauvaise et aucun départ sur cette valeur, mais retour automatique avec même numéro.

Après30j d’absence, proposer le retrait sans le faire ; le rapport d’impact présente automatismes, aides, plan, accueil, énergie, alarme future et historique.

Retrait humain → état retiré, échéances désarmées, sujets gardés effacés, compteurs arrêtés ; étiquettes et placement restent pendant la grâce30j pour annulation.

**Suite et conséquences.** Corrige remove_device qui retire actuellement le modèle sans gérer toute la sortie métier.

**Limites.**

- La disparition d’une intégration configurée ne passe pas nécessairement par remove_device ; elle doit être traitée dans la cible.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:399](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L399>) Cycle et différence absent/retiré
- [docs/proposition/nettoyage-equipements.md:423](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L423>) Rapport d’impact
- [docs/proposition/nettoyage-equipements.md:810](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L810>) Décisions propriétaire

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:2201](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2201>) Suppression actuelle des états et du modèle
- [crates/moli-runtime/src/hub.rs:2221](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2221>) Événement DeviceRemoved

<a id="donnees-generation-place"></a>

### Place24bits, génération7bits, numéro jamais redonné

**Repère `donnees-generation-place` · Qualification restante.**

Dernière proposition retenue ; les cases condamnées permanentes de mémoire v2 deviennent historique.

La place redevient réutilisable sans que son ancien numéro désigne le nouvel occupant. Le bit31 reste réservé aux causes horloge et agenda.

Adresse = colonne + (numéro &0x00FFFFFF)×taille ; validité = génération[place] égale bits24..30.

À la libération, passer à la génération suivante ; après127, condamner cette place au lieu de boucler. Une référence périmée devient inerte.

Sur MQTT, i porte le numéro entier ; un cache inconnu redemande meta. Le programme recompilé ne vérifie pas chaque lecture, mais exécutions, attentes, minuteries, baux et caches durables contrôlent la génération.

**Suite et conséquences.** Remplace mémoire v2 §4.1 : ne jamais réutiliser une case ; conserve ne jamais redonner le numéro entier.

**Limites.**

- Les identifiants SQL D13 restent séparés ; l’incarnation de registre protège les références survivant au rollback global.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:349](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L349>) Encodage et vérifications
- [docs/proposition/nettoyage-equipements.md:780](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L780>) Modifications des documents précédents

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/nettoyage-banc/src/numeros.rs:19](<../preuves/code/tools/nettoyage-banc/src/numeros.rs.html#L19>) Numero et masques
- [tools/nettoyage-banc/src/numeros.rs:244](<../preuves/code/tools/nettoyage-banc/src/numeros.rs.html#L244>) Épuisement de génération et condamnation

<a id="donnees-sortie-effets"></a>

### Arrêter les effets fantômes et signaler les références cassées

**Repère `donnees-sortie-effets` · Raccordement partiel.**

Défauts documentés et encore recoupés statiquement ; correctifs listés en tickets, livraison non déduite.

La sortie d’un appareil touche davantage que sa fiche du hub. Le moteur d’énergie et les définitions qui le citent doivent recevoir une conséquence explicite.

Retrait : arrêter l’intégration de dernière puissance, terminer attentes/minuteries/baux/approbations et refuser tout ordre tardif vers l’ancien appareil.

Automatismes qui le citent sans successeur : « à revoir » et une notification ; conserver les définitions pour réparation et validation.

Sortir le retiré de la liste des appareils connus afin qu’un profil à cible unique accepte le remplaçant ; purger étiquettes et état restauré seulement au lot.

Une attente exige changé==depuis ET une valeur encore lisible : bonne génération, appareil ni absent ni muet, qualité utilisable.

**Suite et conséquences.** Nettoyage complète mémoire v2 et découvre trois défauts du produit indépendants de la future mémoire compacte.

**Limites.**

- Observation statique : aucun ordre ni consommation réelle n’a été déclenché pour la reproduire.
- Ne pas confondre les durées déjà invalidées par le hub avec l’intégrale énergie encore tenue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:225](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L225>) Constats sur le code
- [docs/proposition/nettoyage-equipements.md:438](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L438>) Retrait pas à pas
- [docs/proposition/nettoyage-equipements.md:624](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L624>) Lisibilité des attentes

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-energy/src/lib.rs:586](<../preuves/code/crates/moli-energy/src/lib.rs.html#L586>) DeviceRemoved tombe encore dans Ok(_)
- [crates/moli-energy/src/lib.rs:742](<../preuves/code/crates/moli-energy/src/lib.rs.html#L742>) Dernière puissance tenue lors des tics
- [crates/moli-runtime/src/hub.rs:2339](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2339>) Appareils connus depuis étiquettes et état restauré

<a id="donnees-succession"></a>

### Une succession validée en un seul geste

**Repère `donnees-succession` · Cible proposée.**

Succession retenue ; deux courbes par défaut avec lien suite-de choisi pour la cible.

Le remplaçant garde sa propre identité et sa propre histoire. Les usages futurs peuvent suivre ses points après correspondance vérifiée et validation humaine unique.

Appairer le nouveau en service ; proposer correspondances par clé avec contrôle de nature et unité, modifiables dans le rapport d’impact.

En une transaction de définition validée : réécrire les noms dans automatismes et aides, transférer étiquette/pièce/plan/accueil et association de compteur, puis retirer l’ancien.

La validation unique vaut celle des automatismes réécrits ; aucune modification de logique n’entre sans humain. Une refonte peut grouper les correspondances par pièce.

Historique : garder deux séries physiques et une relation explicite « suite de » pour une vue continue marquant la coupure ; ne pas reprendre le numéro de l’ancien pendant la grâce.

**Suite et conséquences.** Nettoyage ajoute une opération absente du produit ; le lien de continuité était ouvert, retenu ici avec identité historique séparée.

**Limites.**

- Le compteur physique neuf exige sa propre base d’index pour éviter un delta artificiel ; transférer la configuration ne signifie pas copier l’index précédent.
- L’annulation avant fin de grâce doit restaurer un état métier cohérent, pas juste une étiquette.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:468](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L468>) Algorithme de succession
- [docs/proposition/nettoyage-equipements.md:819](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L819>) Question historique et recommandation

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/nettoyage-banc/src/refonte.rs:1](<../preuves/code/tools/nettoyage-banc/src/refonte.rs.html#L1>) Scénario de75successions et références
- [tools/nettoyage-banc/src/moteur.rs:45](<../preuves/code/tools/nettoyage-banc/src/moteur.rs.html#L45>) Compilation depuis les noms

<a id="donnees-lot"></a>

### Le lot de nuit libère sans rétrécir toutes les colonnes

**Repère `donnees-lot` · Qualification restante.**

Grâce30j décidée ; lot actif seul et remise à zéro retenus.

Retirer ne libère rien immédiatement. Le lot rend les places disponibles et efface les noms, puis l’instantané de nuit enregistre cette nouvelle disposition.

Choisir les retraits de plus30j, au minimum24h dans les expériences ; traiter l’appareil entier avec ses points. L’actif publie meta/lot au rang s puis applique comme une copie.

Remettre valeur/précédente/instants/qualité/échéances à zéro, effacer le nom, incrémenter génération, fusionner plages libres et rogner la queue. Retasser le tiroir des noms sans garder d’ancien décalage.

Recompiler programme et reconstruire vérités ; l’état complet ne porte les fiches que des places nommées, mais tout le registre porte générations et libres.

Les places libres restent réservées pour les nouveaux ; le lot ne rend pas nécessairement la capacité mémoire à l’OS. La copie applique le même événement, sans décider sa propre coupe.

**Suite et conséquences.** Remplace les cases condamnées de mémoire v2 ; les tests ont ajouté la remise à zéro après qu’une mutation passait.

**Limites.**

- Les lots ×10/×100 dépassent4Kio et doivent passer en opération découpée puis appliquée atomiquement, pas en gros message brut.
- Copie identique ne prouve pas valeur neuve effacée si les deux copies commettent le même défaut.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:500](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L500>) Conditions et déroulé du lot
- [docs/proposition/nettoyage-equipements.md:768](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L768>) Défauts trouvés par la vérification

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/nettoyage-banc/src/numeros.rs:244](<../preuves/code/tools/nettoyage-banc/src/numeros.rs.html#L244>) Libération et génération du registre
- [tools/nettoyage-banc/src/memoire.rs:1](<../preuves/code/tools/nettoyage-banc/src/memoire.rs.html#L1>) Remise à zéro et état complet du modèle

<a id="donnees-demenagement"></a>

### Déménager rarement, avec une empreinte par noms

**Repère `donnees-demenagement` · Qualification restante.**

Propriétaire : fin de refonte avec seuil ; retenir >25% libres et >64Kio, jamais en routine.

Le déménagement rapproche les blocs vivants pour rendre une capacité devenue inutile. Il conserve les noms et les données, mais transforme les numéros de tous les objets déplacés.

Descendre les blocs appareil/points vers places libres basses ; attribuer la génération de destination et avancer celle des places quittées.

Translater causes et cibles d’exécutions, attentes, minuteries, baux, approbations et file des fins ; recompiler programme et reconstruire vérités.

Publier meta/demenagement en fragments≤4Kio, assembler et valider le tout avant application au rang critique ; comparer l’empreinte calculée par les noms avant/après.

Le banc garde une exécution de3h et une attente10min à travers le déménagement ; un oubli de translation doit devenir référence inerte, jamais commande sur un nouvel occupant.

**Suite et conséquences.** Nettoyage ajoute la réallocation que mémoire v2 ne permettait pas ; le coût est surtout la discipline des références.

**Limites.**

- Le banc de nettoyage utilise un moteur réduit et des copies en mémoire sans courtier.
- Le message1,55Mo à ×100 exige un transfert borné et une reprise, pas seulement une limite de taille.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:559](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L559>) Seuil, déplacement et empreinte
- [docs/proposition/nettoyage-equipements.md:602](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L602>) Nature du risque
- [docs/proposition/nettoyage-equipements.md:815](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L815>) Décision propriétaire

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/nettoyage-banc/src/numeros.rs:267](<../preuves/code/tools/nettoyage-banc/src/numeros.rs.html#L267>) Validation des destinations
- [tools/nettoyage-banc/src/refonte.rs:1](<../preuves/code/tools/nettoyage-banc/src/refonte.rs.html#L1>) Exécutions et attentes traversant le déménagement

<a id="donnees-oubli-espaces"></a>

### Oublier les noms et surveiller les espaces durables

**Repère `donnees-oubli-espaces` · Cible proposée.**

Retrait/lot retenus ; réutilisation des ids SQL différée, alerte à50% retenue.

Le lot efface les noms du présent et des copies, mais ne vaut pas effacement de tous les historiques. Les numéros du stockage ont une autre durée de vie que les places mémoire.

Le lot efface les noms du présent et des copies ; l'historique conserve ses identités selon sa rétention. Un oubli explicite parcourt les données désignées et leur provenance. Une sauvegarde antérieure garde sa propre durée de conservation ; elle n'est pas annoncée comme déjà expurgée.

Un secret d'intégration n'est retiré du coffre et de ses destinataires que lorsque tous ses consommateurs ont été retirés et que les besoins de restauration autorisés sont soldés. Un remplacement d'appareil ne supprime pas le secret partagé de son pont actif.

Le catalogue SQL a des identifiants distincts des places mémoire : 524 288 points et 1 024 compteurs. À 50 % de l'espace, alerter. Réutiliser un identifiant seulement après purge de toutes ses lignes et références métier, et après passage de sa dernière opération sous replay_floor ; l'opération est transactionnelle, sans remise à zéro de next_seq.

Un compteur reste réservé tant que ses totaux ou relations sont conservés, au moins les treize mois de totaux mensuels du profil courant. Les simulations de vingt ans qualifient la croissance du registre, pas l'effacement personnel sur tous les supports.

**Suite et conséquences.** Mémoire v2 évaluait seulement le coût de cases condamnées ; nettoyage étend à confidentialité, copies et espaces SQL.

**Limites.**

- Une suppression logique dans le présent ne purge ni les révisions d’archive, ni reçus, ni sauvegardes par magie.
- Les modèles synthétiques de vingt ans restent à distinguer d’un usage réel et de ses à-coups.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/nettoyage-equipements.md:667](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L667>) Noms et oubli
- [docs/proposition/nettoyage-equipements.md:680](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L680>) Espaces de la base
- [docs/proposition/nettoyage-equipements.md:869](<../preuves/code/docs/proposition/nettoyage-equipements.md.html#L869>) Limites du banc

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-history/src/privacy.rs:31](<../preuves/code/crates/moli-history/src/privacy.rs.html#L31>) Expurgation privée déjà présente
- [tools/nettoyage-banc/src/banc.rs:1](<../preuves/code/tools/nettoyage-banc/src/banc.rs.html#L1>) Simulation de vie et mesure des places
