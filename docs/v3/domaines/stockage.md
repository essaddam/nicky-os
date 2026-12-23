# Garder le passé sans alourdir le présent

Le présent sert à décider maintenant ; l’historique sert à comprendre une période. Leur conservation ne suit donc ni le même propriétaire ni les mêmes garanties de reprise.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

La cible garde les décisions et définitions métier dans maison.db, le récent dans moli.db avec Turso, et le long terme dans une archive Parquet indépendante. Le présent appartient au hub, au gardien, aux pairs et à l’instantané complet. Aucun rédacteur point_state parallèle ne revient concurrencer cette autorité. Le produit consulté utilise encore SQLite pour le récent.

Un seul rédacteur numérote les opérations historiques ; les copies appliquent ses lots exacts. L’archive distingue réception durable et publication dans un manifeste cohérent. Son service existe, mais cela ne prouve pas un raccordement actif du cœur ni la livraison du format typé et des paliers proposés.

## Fonctionnement

Une mesure rejoint le récent selon sa nature. L’export transmet des lots sans partager les fichiers du cœur. Une lecture choisit une frontière publiée, puis complète avec les opérations locales plus récentes sans compter deux fois la même donnée.

Le vieillissement écrit et vérifie le palier suivant avant de retirer l’ancien. Une moyenne respecte la durée et la couverture ; un index d’énergie produit des deltas, jamais une moyenne. Les trous restent inconnus. Raccourcir la conservation demande un plan précis et une validation humaine ; les données personnelles ont leurs propres durées et droits.

## Parcours

1. Classer la donnée par nature
2. Écrire les opérations récentes
3. Exporter puis publier un manifeste
4. Vérifier les paliers avant la purge

## Exemple

La courbe indique une couverture incomplète. Le résumé ne transforme pas la panne en consommation nulle et ne moyenne pas directement les relevés cumulés du compteur.

## Stockage local, écriture et sauvegarde

La cible conserve Turso pour le récent, maison.db pour les décisions et définitions métier et Parquet pour le long terme. Pour le présent, HA v2 prime : copies RAM et instantané complet remplacent state.json et le writer point_state proposé auparavant. Le produit consulté ouvre encore SQLite ; toute migration doit conserver garde B1, confidentialité et retour arrière.

<a id="donnees-quatre-etages"></a>

### Quatre étages et deux rédacteurs locaux

**Repère `donnees-quatre-etages` · Cible proposée.**

Cible de revue : maison.db pour métier, moli.db pour récent, archive pour long terme ; présent repris par instantané HA v2.

La mémoire décide, maison.db conserve décisions et définitions métier, moli.db conserve le récent et l’archive le long terme. La cible la plus récente reprend le présent depuis les pairs et un instantané complet, sans un second writer périodique point_state.

Un rédacteur par base et des lecteurs sur connexions séparées ; aucun accès disque dans la décision vive.

Entre fichiers, garder les noms PointId/DeviceId et aucune clé étrangère interne ; chaque base se restaure seule. Coffre chiffré et TOML d’amorçage restent séparés.

La V3 retire tout agrégat non énergétique local ; l’archive calcule heures/jours et la lecture locale agrège seulement en secours.

Synthèse retenue : point_state périodique et state.json sont des étapes historiques de migration ; ils ne restent pas deux autorités concurrentes de l’instantané HA v2.

**Suite et conséquences.** D13 décrit un seul moli.db ; V1/V3 proposent deux bases ; HA v2 propose ensuite l’instantané comme état courant.

**Limites.**

- Ces frontières ne sont pas encore portées dans le démarrage courant ; livrer par migrations versionnées avec retour arrière.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/ARCHITECTURE.md:198](<../preuves/code/docs/ARCHITECTURE.md.html#L198>) Décision de moteur et fichier
- [docs/proposition/valeurs-appareils-stockage.md:637](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L637>) Deux bases et indépendance
- [docs/proposition/valeurs-appareils-stockage-v3.md:105](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L105>) Quatre étages

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:430](<../preuves/code/crates/moli-os/src/main.rs.html#L430>) Ouverture énergie SQLite
- [crates/moli-os/src/main.rs:982](<../preuves/code/crates/moli-os/src/main.rs.html#L982>) Ouverture historique SQLite

<a id="donnees-double-ecriture"></a>

### Une double écriture bornée et silencieusement réconciliée

**Repère `donnees-double-ecriture` · Historique.**

Alternative V1/V3 mesurée et conservée pour traçabilité ; remplacée dans la cible de revue par l’instantané HA v2 pour le présent.

Le présent complet et les changements retenus répondent à deux usages différents. Leur recouvrement ne dépasse pas une dernière ligne par point et la mémoire reste leur seule vérité vive.

Décisions métier et échéances durables s’écrivent tout de suite ; valeurs touchées, instants et disponibilité se regroupent chaque minute et à l’arrêt.

Un historique retenu s’écrit par lots de 2 s ; le présent peut donc perdre 60 s mais un point historisé récupère le dernier relevé validé. Un point non historisé reste limité par le lot de présent.

Au démarrage : charger maison.db, marquer incertain sans événement, démarrer ; ouvrir le récent en arrière-plan et comparer les dates sans déclenchement.

Aucune transaction commune entre les deux fichiers : les fenêtres de retard et la réconciliation remplacent cette atomicité.

Cible finale : garder la double responsabilité présent/historique, mais présent=RAM+instantané ; ne pas ajouter point_state60s en parallèle. Les pertes60s décrivent seulement l’alternative ancienne.

**Suite et conséquences.** V1 corrige sa propre ancienne règle « jamais dans les deux » ; V3 conserve le mécanisme.

**Limites.**

- La réconciliation doit distinguer une valeur filtrée d’un relevé réellement perdu.
- Les bases persistées sont des copies datées : ne pas les relire pour décider.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:767](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L767>) Double écriture, pertes et trois conditions
- [docs/proposition/valeurs-appareils-stockage-v3.md:399](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L399>) Mécanisme conservé

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/main.rs:522](<../preuves/code/crates/moli-os/src/main.rs.html#L522>) state.json encore configuré
- [crates/moli-runtime/src/hub.rs:2176](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2176>) État courant et restauré réunis pour sauvegarde

<a id="donnees-journal-compact"></a>

### Écrire en ajout, ranger à l’heure close

**Repère `donnees-journal-compact` · Qualification restante.**

Optimisation mesurée sur proxy SQLite ; modification du journal D13 et du rythme encore à soumettre à revue.

Le coût d’une écriture suit les pages salies et les validations, pas les seuls octets utiles. Une opération compacte en ordre temporel réduit le coût avant son rangement par point.

La proposition ops fige valeur, type, point et instant dans la transaction ; elle sert au journal d’heure et à l’export, puis se range par point avec déduplication.

À l’heure close, trier la plage de séquences et insérer dans samples ; une courbe lit une plage par point plus le journal de l’heure, sans balayer la journée.

Mesure du 21/10 : environ 258 Mo/j d’historique + 65 Mo/j de présent contre 3,1 Go/j pour le chemin D13 modélisé ; tous les scénarios retrouvent leurs relevés.

La séquence reste non réattribuée après purge ; le lot rendu pour le réseau doit rester immuable malgré changements de catalogue et de dictionnaire.

**Suite et conséquences.** V1 introduit le mécanisme ; V3 le conserve mais retire ses agrégats locaux.

**Limites.**

- SQLite synchronous OFF sert à compter les octets, pas à prouver la durabilité Turso FULL.
- À confirmer sur Turso puis sur microSD ; les valeurs sont fictives et la forme de charge privée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:863](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L863>) Amplification par pages et journal compact
- [docs/reports/mesure-ecritures-2026-10-21T114647Z.md:34](<../preuves/code/docs/reports/mesure-ecritures-2026-10-21T114647Z.md.html#L34>) Méthode WAL et scénarios

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/storage-writes/measure.py:1](<../preuves/code/tools/storage-writes/measure.py.html#L1>) Mesure reproductible, non rejouée
- [tools/storage-bench/src/journal.rs:1](<../preuves/code/tools/storage-bench/src/journal.rs.html#L1>) Journal immuable D13 déjà modélisé séparément

<a id="donnees-turso-contrat"></a>

### Migrer vers Turso avec ses limites prouvées

**Repère `donnees-turso-contrat` · Qualification restante.**

D13 décidé et banc à Turso 0.8.3 ; bascule du cœur non constatée. Depuis le 22 décembre 2026, le récent Turso est raccordé comme choix explicite, sans migration : [état et limites](../reference/historique-energie.md#récent-partagé-turso-c2).

Le choix conserve un rédacteur, des lecteurs séparés et un schéma portable SQLite. Le banc montre aussi ce que Turso ne sait pas faire, ce qui borne migration, outils d’agents et exploitation.

Ne jamais ouvrir les anciennes tables WITHOUT ROWID avec Turso : copier vers des tables rowid STRICT et clés calculées.

FULL protège les séquences déjà exportées ; next_seq se met à jour dans la transaction, car un rowid ordinaire peut être réutilisé. Éviter MVCC expérimental, vecteurs et plein texte dans le schéma de secours.

Importer et sauvegarder par le processus propriétaire : second écrivain refusé. Créer TURSO_TMPDIR sur le volume et temp_store=MEMORY ; le backend par défaut fonctionne sans io_uring.

Remplacer le SQL libre des agents par des requêtes structurées bornées : l’absence d’autorisateur et de limites suffit à invalider le maintien de history_sql tel quel.

**Suite et conséquences.** D13 reste le socle ; les propositions ultérieures changent disposition et frontières, pas les incompatibilités mesurées.

**Limites.**

- kill -9 ne simule pas une coupure électrique.
- La réserve énergie 7 jours à 30–32 ms et le budget de 32 Mio anonymes restent à lever dans le cœur intégré.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/ARCHITECTURE.md:202](<../preuves/code/docs/ARCHITECTURE.md.html#L202>) Compatibilité et règles de Turso
- [docs/annexe-d13-stockage.md:27](<../preuves/code/docs/annexe-d13-stockage.md.html#L27>) 18 essais et comparaison SQLite
- [docs/annexe-d13-stockage.md:54](<../preuves/code/docs/annexe-d13-stockage.md.html#L54>) 31 kill -9 documentés

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [tools/storage-bench/src/compat.rs:1](<../preuves/code/tools/storage-bench/src/compat.rs.html#L1>) Essais de compatibilité du banc
- [tools/storage-bench/src/schema.rs:1](<../preuves/code/tools/storage-bench/src/schema.rs.html#L1>) Schéma cible isolé du cœur
- [crates/moli-history/src/store.rs:13](<../preuves/code/crates/moli-history/src/store.rs.html#L13>) Moteur actuel rusqlite

<a id="donnees-garde-retention"></a>

### La réduction de conservation reste une décision humaine

**Repère `donnees-garde-retention` · Documenté comme livré au 24 octobre.**

Garde B1 codée dans SQLite ; invariants à porter sans affaiblissement vers Turso et E1.

Une configuration plus courte ne supprime pas seule les données. L’interface compte un plan précis, le propriétaire le valide par PIN et chaque lot recontrôle la garde.

Conserver une ancre avant la limite ; un trou ne doit pas effacer la dernière valeur stable. Écrire le plancher du nouveau point avec sa première mesure.

Une hausse relève immédiatement le plancher ; maximum admis, génération de consentement et position du bus empêchent un ancien événement d’annuler une réduction validée.

La baisse valide seulement la période et le nombre annoncés, avec contrôle de famille et de version ; plan périmé ou modifié refusé. Un agent n’a pas d’outil de validation.

Après arrêt brutal ou échec de hausse/écriture, suspendre durablement les purges ; reprise avec validation explicite, pas à la simple réouverture.

**Suite et conséquences.** B1 présent ; V3 exige la même validation pour raccourcir les paliers d’archive.

**Limites.**

- Un reçu durable d’archive n’est pas une publication et ne suffit pas à autoriser une purge locale.
- Déplacer la purge à la nuit ne doit pas modifier les contrôles de consentement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/historique-energie.md:89](<../preuves/code/docs/components/historique-energie.md.html#L89>) Purge par lots
- [docs/components/historique-energie.md:100](<../preuves/code/docs/components/historique-energie.md.html#L100>) Planchers et consentements
- [docs/components/historique-energie.md:158](<../preuves/code/docs/components/historique-energie.md.html#L158>) Suspension et reprise

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-history/src/store.rs:491](<../preuves/code/crates/moli-history/src/store.rs.html#L491>) Recontrôles SQL de la garde par lot
- [crates/moli-history/src/store.rs:653](<../preuves/code/crates/moli-history/src/store.rs.html#L653>) Marqueur de run et suspension au redémarrage

<a id="donnees-nuit"></a>

### Des nuits courtes, reprenables et observables

**Repère `donnees-nuit` · Cible proposée.**

Fenêtre 03 h 30–06 h proposée ; déplacement du rythme B1 encore ouvert.

Les opérations qui peuvent attendre passent par tranches, avec progrès écrit dans la même transaction. L’énergie et la mémoire vive continuent au fil de l’eau.

À l’heure close : ranger l’heure ; la nuit : purge, sauvegarde et checkpoint. La V3 confie heures/jours et paliers à l’archive, supprimant les agrégats généraux du cœur.

Chaque tranche visée ≤50 ms passe par le rédacteur unique et persiste son curseur ; à 06 h arrêter et reprendre la nuit suivante. Nuit manquée : rattraper après dix minutes, plus ancien d’abord.

Si B1 est suspendue, sauter la purge mais continuer les tâches non destructrices et afficher la raison. Les pages libérées sont réutilisées sans VACUUM quotidien du fichier vivant.

Les compteurs existants exposent échecs, saturation, volumes et query_ms à la demande ; une erreur de comptage reste indisponible et ne devient pas zéro.

**Suite et conséquences.** V1 §13.9 conservé avec retrait des agrégats du cœur en V3 ; l’observabilité du stockage existe déjà.

**Limites.**

- Durée de nuit ×2 sur Pi non mesurée.
- Débit et latence doivent être mesurés pendant la maintenance, pas seulement sans concurrent.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:938](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L938>) Nuit et reprise
- [docs/proposition/valeurs-appareils-stockage-v3.md:411](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L411>) Répartition cœur/archive
- [docs/components/historique-energie.md:180](<../preuves/code/docs/components/historique-energie.md.html#L180>) Croissance visible

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-history/src/lib.rs:1](<../preuves/code/crates/moli-history/src/lib.rs.html#L1>) Recorder et suivi courant
- [crates/moli-history/src/store.rs:277](<../preuves/code/crates/moli-history/src/store.rs.html#L277>) Rédacteur et lecteurs actuels

<a id="donnees-sauvegarde-contrats"></a>

### Sauvegarder des autorités, pas seulement une liste de fichiers

**Repère `donnees-sauvegarde-contrats` · Raccordement partiel.**

Sauvegarde existante ; inventaire contractuel, empreintes et couverture complète recommandés dans le rapport, non constatés.

L’inventaire distingue autorité métier, cache, média personnel, secret et source de rejeu. Une même primitive ne donne pas à toutes ces données la même durabilité ni le même droit à l’effacement.

Le code courant collecte 23 fichiers et deux bases via VACUUM INTO ; le rapport ancien en comptait 16. people.json, settings.json, assistant.json et fichiers alarm ne figurent toujours pas dans la liste consultée.

Le manifeste actuel contrôle la taille ; une modification à taille constante reste indétectable. Deux snapshots SQLite successifs ne prouvent pas un instantané global des identités et sessions.

Recommandation : inventaire d’artefacts avec propriétaire, schéma, sensibilité, groupe de cohérence, limites, récupération et sauvegarde ; distinguer absent, corrompu et indisponible.

Mutualiser seulement primitives de fichiers et journaux bornés ; conserver chiffrement, filtres privés, consentements et transactions chez leurs domaines. Mobile SecureStore, DPAPI Windows et cookies restent sur leurs surfaces propres.

**Suite et conséquences.** Rapport de persistance → V1 propose tables métier dans maison.db ; aucune migration universelle n’est décidée par le rapport.

**Limites.**

- Ce constat est statique, sans restauration rejouée.
- Le coffre reste chiffré ; la clé maître ne doit pas être régénérée ni incluse dans une sauvegarde générale.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/reports/inventaire-persistance-2026-10-20T060728Z.md:259](<../preuves/code/docs/reports/inventaire-persistance-2026-10-20T060728Z.md.html#L259>) Constats F01–F12
- [docs/reports/inventaire-persistance-2026-10-20T060728Z.md:290](<../preuves/code/docs/reports/inventaire-persistance-2026-10-20T060728Z.md.html#L290>) Contrats proposés
- [docs/reports/inventaire-persistance-2026-10-20T060728Z.md:224](<../preuves/code/docs/reports/inventaire-persistance-2026-10-20T060728Z.md.html#L224>) Destination des familles

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-os/src/backup.rs:22](<../preuves/code/crates/moli-os/src/backup.rs.html#L22>) 23 fichiers actuels et omissions vérifiées
- [crates/moli-os/src/backup.rs:97](<../preuves/code/crates/moli-os/src/backup.rs.html#L97>) Manifeste de tailles
- [crates/moli-os/src/backup.rs:127](<../preuves/code/crates/moli-os/src/backup.rs.html#L127>) Vérification avant copie

## Archive, résumés et lectures du passé

Le service d’archive est présent et autonome, mais son existence ne prouve pas un client actif dans le cœur. Il distingue reçu durable et données publiées, avec lectures attachées à un manifeste. La V3 propose ensuite un format typé et des paliers : ces gains et ces horizons ne sont pas un vieillissement déjà livré.

<a id="donnees-archive-protocole"></a>

### Une archive indépendante avec deux accusés

**Repère `donnees-archive-protocole` · Documenté comme livré au 24 octobre.**

Service C1 présent ; client C2 et fusion D1 explicitement distincts.

Le cœur et l’archive ne partagent aucun fichier. Un lot peut être durable sans être encore visible dans les lectures.

Envoyer gzip NDJSON de séquences contiguës, ≤5 000 opérations, ≤1 Mio compressé et ≤8 Mio décompressé ; identité d’installation dédiée au service.

L’idempotence utilise installation, plage et SHA-256 des octets décompressés avec retours à la ligne ; trou, recouvrement ou contenu différent donne 409 et le statut.

Le journal reçu autorise durable_upto ; seules publication, synchronisation et vérification du manifeste autorisent published_upto. Après erreur réseau, lire le statut puis reprendre à durable_upto+1.

L’époque change lors d’une restauration explicite, pas d’un déplacement ou redémarrage ; les reçus publiés expirent au plus à sept jours ou plus tôt sous quota.

**Suite et conséquences.** D13 implémenté par C1 ; numérotation des tickets différente de l’introduction historique D13.

**Limites.**

- Un banc Turso sans HTTP ne prouve pas l’archive ; inversement, C1 ne prouve pas l’export branché du cœur.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/archive-protocol.md:3](<../preuves/code/docs/components/archive-protocol.md.html#L3>) Séparation cœur/archive
- [docs/components/archive-protocol.md:9](<../preuves/code/docs/components/archive-protocol.md.html#L9>) Lots, accusés et idempotence

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-archive/src/protocol.rs:8](<../preuves/code/crates/moli-archive/src/protocol.rs.html#L8>) Bornes de protocole
- [crates/moli-archive/src/receipt.rs:1](<../preuves/code/crates/moli-archive/src/receipt.rs.html#L1>) Journal et reçus
- [crates/moli-archive/src/store.rs:1](<../preuves/code/crates/moli-archive/src/store.rs.html#L1>) Autorité de publication du service

<a id="donnees-energie-deltas"></a>

### Énergie : quantités additives et corrections absolues

**Repère `donnees-energie-deltas` · Raccordement partiel.**

Deltas robustes et versions archive présents ; élagage généralisé et index de fin V3 proposés.

Un index ne se moyenne jamais. Le moteur produit des quantités consommées et l’archive résout la dernière version d’une heure avant toute somme.

Relevés rares : répartir le delta au prorata des heures, avec borne de long trou ; baisse suspecte, remise confirmée et resoclage après relevés cohérents, jamais de delta négatif.

Jour = somme des heures et mois = somme des jours ; ne pas faire fin−début si remise ou trou. Principal et sous-compteurs ne s’ajoutent pas deux fois ; puissance intégrée reste une estimation quand un index existe.

energy_hour exporte l’état complet kWh et coût ; la séquence maximale remplace la paire compteur/heure. Un coût absent reste inconnu.

V3 propose heures→jours→mois avec index de fin réel horodaté et conservé ; D13 prévoit déjà totaux journaliers et mensuels locaux.

**Suite et conséquences.** V1 §7.5 hérité et rendu explicite par l’élagage V2/V3 ; règles de meter.rs préservées.

**Limites.**

- Les métadonnées physiques de plusieurs fichiers versionnés ne sont pas des totaux logiques à additionner.
- Couverture d’une heure énergie non déduite du seul kWh.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:309](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L309>) Règles des index
- [docs/proposition/valeurs-appareils-stockage-v3.md:207](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L207>) Élagage et index réel de fin
- [docs/components/archive-protocol.md:45](<../preuves/code/docs/components/archive-protocol.md.html#L45>) Versions des heures

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-energy/src/meter.rs:1](<../preuves/code/crates/moli-energy/src/meter.rs.html#L1>) Calcul de delta et reprise des compteurs
- [crates/moli-archive/src/merge.rs:1](<../preuves/code/crates/moli-archive/src/merge.rs.html#L1>) Résolution des versions avant lecture

<a id="donnees-rollup"></a>

### Résumés avec couverture et ancrage

**Repère `donnees-rollup` · Documenté comme livré au 24 octobre.**

Calcul pur moli-rollup présent et utilisé dans l’archive ; pas assimilé aux courbes locales toutes migrées.

La moyenne respecte le temps tenu par chaque valeur et sa fraîcheur. Un intervalle inconnu reste une absence de couverture, jamais un zéro.

Construire les heures UTC avec moyenne pondérée, min/max, changements, ancre, qualité et origine ; réunir jours et mois au calendrier local.

Null ou valeur périmée interrompt la couverture ; sans règle de catalogue, publier le brut en other avec résumé inconnu.

Un catalogue tardif ou une règle modifiée recalcule une révision cohérente sans modifier les opérations reçues ni leurs empreintes. Les jours de 23/25 h sont conservés.

**Suite et conséquences.** V1 proposait des agrégats locaux ; V3 conserve le calcul existant mais l’attribue à l’archive.

**Limites.**

- La lecture des intervalles à bande V3 n’est pas ajoutée au seul motif que le calcul pur existe.
- Le support de fuseaux à minuit non aligné sur heure UTC reste limité dans le contrat actuel.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/historique-energie.md:286](<../preuves/code/docs/components/historique-energie.md.html#L286>) Calcul A3 et catalogue tardif
- [docs/components/archive-protocol.md:60](<../preuves/code/docs/components/archive-protocol.md.html#L60>) Publication cohérente du catalogue

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-rollup/src/lib.rs:148](<../preuves/code/crates/moli-rollup/src/lib.rs.html#L148>) Calcul pur des résumés
- [crates/moli-archive/src/summaries.rs:1](<../preuves/code/crates/moli-archive/src/summaries.rs.html#L1>) Consommateur archive des agrégations

<a id="donnees-parquet-type"></a>

### Passer du JSON par ligne au Parquet typé

**Repère `donnees-parquet-type` · Qualification restante.**

archive_v2 proposé et mesuré ; service actuel toujours archive_v1.

La forme du fichier pèse plus que la seule compression. Le rapport compare un payload JSON générique à des colonnes par nature avec dictionnaires et zstd.

Par nature et mois UTC, trier par point et début ; colonnes numériques et codes remplacent entity/kind/payload répétés. Activer dictionnaire et statistiques sur point/instant, sans JSON par ligne.

Série formes : brut actuel 40,7 o/ligne contre 6,1 typé ; heures 59,3 contre 1,3. Les heures denses pèsent 17 Mo/an contre 12 creuses : V3 conserve le dense.

Migrer par compaction v1→v2 : écrire nouvelles parts, vérifier, publier manifeste, puis collecter les anciennes sans changer reçus ni journal de réception.

Le résumé de bande ajoute lo, hi, mean et n au protocole ; catalogue porte nature, scale et codes. Archive d’abord, producteur ensuite puisque les champs inconnus sont refusés.

**Suite et conséquences.** V2 estime ; V3 mesure puis abandonne heures creuses et coupure systématique de bande à chaque heure.

**Limites.**

- Grands groupes de 65 536 lignes du banc Python ne prouvent pas le budget mémoire du service Rust actuel.
- Les facteurs dépendent des valeurs synthétiques ; aucun nouveau banc lancé ici.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage-v3.md:289](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L289>) Format et migration
- [docs/reports/formes-parquet-2026-10-21T200551Z.md:20](<../preuves/code/docs/reports/formes-parquet-2026-10-21T200551Z.md.html#L20>) Valeurs synthétiques et tailles

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-archive/src/parquet.rs:27](<../preuves/code/crates/moli-archive/src/parquet.rs.html#L27>) Schéma archive_v1 actuel
- [crates/moli-archive/src/parquet.rs:191](<../preuves/code/crates/moli-archive/src/parquet.rs.html#L191>) Snappy et dictionnaire désactivé

<a id="donnees-codes-dictionnaires"></a>

### Codes stables et contrôle de cardinalité

**Repère `donnees-codes-dictionnaires` · Cible proposée.**

Cible de revue : codes de bout en bout avec dictionnaires en ajout seul dans catalogue ; variante texte seulement historique.

Un code d’énumération ne dépend pas du libellé traduit. La proposition transforme la limite de 64 états d’une période en alerte de dictionnaire, plutôt qu’en panne de publication.

Dictionnaire en ajout seul : clé stable → code jamais réutilisé ni renuméroté ; option inconnue ajoutée et affichée brute en attendant traduction.

Catalogue révisionné transporte les clés ; l’opération transporte le code. Un code reçu avant le catalogue reste stockable et se décode plus tard.

Alternative minimale : clé texte dans le réseau et dictionnaire Parquet, avec mêmes gains d’octets mais maintien du plafond de cardinalité du calcul actuel.

Ne pas mélanger numéro du hub, id SQL, code d’état et référence de contenu : leurs propriétaires et durées de vie diffèrent.

La cible retient les codes ; leur bénéfice est sémantique et de cardinalité, au-delà du gain de compression. Déployer catalogue/lecteur avant émission des codes.

**Suite et conséquences.** Dictionnaires V1 → codes réseau V2 → catalogue révisionné plutôt qu’opération spéciale en V3.

**Limites.**

- Test d’énumération à plus de 64 valeurs sans blocage encore listé à faire.
- Un code stable doit survivre aux migrations et sauvegardes de son dictionnaire.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage.md:198](<../preuves/code/docs/proposition/valeurs-appareils-stockage.md.html#L198>) Règle de dictionnaire
- [docs/proposition/valeurs-appareils-stockage-v3.md:330](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L330>) Protocole minimal et variante
- [docs/proposition/valeurs-appareils-stockage-v3.md:353](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L353>) Codes de bout en bout

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-rollup/src/lib.rs:236](<../preuves/code/crates/moli-rollup/src/lib.rs.html#L236>) Borne actuelle des états de durées
- [crates/moli-archive/src/protocol.rs:1](<../preuves/code/crates/moli-archive/src/protocol.rs.html#L1>) Contrat export actuel strict

<a id="donnees-paliers"></a>

### Vieillir selon la nature et le consentement

**Repère `donnees-paliers` · Cible proposée.**

Choix de conception retenu par cette consolidation, avec les sources antérieures et les preuves d’existant citées séparément.

Les transitions d’état restent intactes dans leur fenêtre et les mesures deviennent progressivement des résumés. La V3 retire la conservation implicite éternelle des transitions de sûreté.

Puissance : récent7j, détail archive30j, heures10ans ; climat14j/90j/5ans ; états31j/365j ; diagnostic7j sans archive ; autres7j/30j.

Énergie : heures locales deux mois civils, totaux quotidiens 62 jours et mensuels 13 mois ; archive horaire dix ans. Au-delà du détail des états, conserver des durées et nombres quotidiens selon l’horizon configuré, avec un plafond par défaut de dix ans ; tout allongement de détail reste un consentement explicite. Les séries climatiques horaires gardent cinq ans selon D13.

E1 écrit le palier suivant, vérifie quantités/durées/nombres/min-max/couverture, publie la révision puis retire l’ancien : jamais supprimer d’abord.

Un état ne se lisse ni ne se rééchantillonne ; un cumul additionne ses deltas ; un segment de mesure fusionne ses statistiques pondérées. Une conservation éternelle exige un choix explicite.

**Suite et conséquences.** V2 conservait les transitions de sûreté pour toujours ; V3 se réaligne sur D13 et la vie privée.

**Limites.**

- Collecter une ancienne génération n’est pas une purge temporelle E1.
- Les segments à tolérance restent optionnels après mesure sur valeurs réelles.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/valeurs-appareils-stockage-v3.md:243](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L243>) Matrice des paliers
- [docs/proposition/valeurs-appareils-stockage-v3.md:276](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L276>) Algorithme de vieillissement
- [docs/ARCHITECTURE.md:278](<../preuves/code/docs/ARCHITECTURE.md.html#L278>) Horizons D13

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-archive/src/parts.rs:1](<../preuves/code/crates/moli-archive/src/parts.rs.html#L1>) Collecte des fichiers sans référence
- [tools/haute-dispo-banc/README.md:104](<../preuves/code/tools/haute-dispo-banc/README.md.html#L104>) Banc distinct du produit ; les scénarios d’élection, radios et arrêt complet restent des limites documentées, pas des fonctions livrées.

<a id="donnees-lecture-fusion"></a>

### Une lecture du passé attachée à un manifeste

**Repère `donnees-lecture-fusion` · Raccordement partiel.**

Lectures archive codées ; fusion D1 récente+archive proposée et non constatée.

Une requête d’archive voit une époque, une révision et un published_upto cohérents. D1 doit utiliser cette même frontière pour ajouter les opérations locales plus récentes et la dernière valeur vive.

Épingler le manifeste avant lecture ; catalogue et parts restent fixes même pendant publication. Bornes alignées par résolution, intervalle demi-ouvert et refus d’un dépassement plutôt que troncature silencieuse.

Heure/jour/mois : archive jusqu’à sa frontière, puis bande locale résumée ; brut : local dans sa fenêtre, archive au-delà avec palier réellement disponible annoncé.

Archive injoignable : rendre la portion locale avec archive=unavailable ; ne pas fabriquer un passé vide. État en segments et énergie en deltas, pas courbe d’index moyennée.

Bornes actuelles :128 identifiants,5 000 valeurs et1 Mio JSON ; une mutation lourde et une lecture ont des permis séparés. Une seconde lecture simultanée peut être refusée sous saturation.

**Suite et conséquences.** D13 définissait le complément distant ; V3 donne son algorithme, C1 expose déjà la frontière par réponse.

**Limites.**

- Le statut lu à un autre instant ne doit pas remplacer le published_upto du manifeste utilisé.
- La performance de bout en bout avec HTTP et rendu n’est pas prouvée par le banc de stockage seul.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/archive-protocol.md:67](<../preuves/code/docs/components/archive-protocol.md.html#L67>) Requête bornée et manifeste
- [docs/components/archive-protocol.md:83](<../preuves/code/docs/components/archive-protocol.md.html#L83>) published_upto du même manifeste
- [docs/proposition/valeurs-appareils-stockage-v3.md:421](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L421>) Algorithme D1

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-archive/src/manifest.rs:163](<../preuves/code/crates/moli-archive/src/manifest.rs.html#L163>) Lecture depuis un manifeste
- [crates/moli-archive/src/manifest.rs:217](<../preuves/code/crates/moli-archive/src/manifest.rs.html#L217>) Frontière renvoyée par la lecture
