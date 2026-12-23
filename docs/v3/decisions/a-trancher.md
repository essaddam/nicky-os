# Questions ouvertes et qualifications restantes

Ces points ne sont pas résolus par la rédaction de la V3. Ils doivent être suivis avec une preuve nouvelle, sans modifier les reçus historiques.

**Revue du 28 octobre 2026.** Les scénarios vidéo complètent les usages à couvrir ; ce sont des maquettes de comportement, pas une preuve de livraison ni une approbation de leurs choix techniques. À la demande du propriétaire, les travaux qui nécessitent un arbitrage architectural restent hors de la file d'exécution. Les propositions ci-dessous ne sont pas des décisions acquises.

Les corrections du produit existant peuvent avancer avec leurs contrats actuels. D13, la garde, le moteur déterministe et les choix particuliers déjà attribués au propriétaire ne sont pas remis en discussion. Développer directement sur `main`, sans worktree, avec un relecteur distinct pour chaque ticket.

Les arbitrages A5 (famille : #66–#68) et A8 (premier raccord audio : #19) sont aussi enregistrés comme décisions bloquantes du backlog. Fermer un préalable technique ne les autorise pas. La pause du design #26 reste sans auteur automatique ; elle ne bloque pas l'interface fonctionnelle d'alarme #64 réalisée avec les composants existants.

## Acquis à conserver, sans nouveau vote

Un essai peut établir un mécanisme ou départager ses coûts ; il ne donne pas à lui seul une autorisation de compte, de données ou de commande physique. Le manque de raccordement n'est pas un manque de décision.

| Sujet | Choix ou mécanisme établi | Limite actuelle et suite |
| --- | --- | --- |
| Modules | Configuration `merged`, `grouped` ou `isolated`, module désactivable ; master toujours séparé ; mêmes identifiants quelle que soit l'affectation | Trois topologies et panne d'enfant testées dans le [POC](../tests/rapports/modules.md#modules). Porter ce mécanisme au produit ; l'affectation se règle selon le coût et le domaine de panne, pas par un choix binaire global |
| Mémoire et temps | Numéros durables jamais redonnés, références contrôlées, deux horloges, index par point, réveil au plus proche, seconde ; sept jours d'agenda et reprise selon les règles du 23 octobre | [Choix mémoire §12](../architecture/memoire-temps.md) et bancs ; migration et budget intégré à réaliser |
| Énumérations | Code séparé des nombres, catalogue partagé et versionné, compatibilité des pilotes textuels | Types et conversions ciblées [présents](../architecture/enumerations.md) ; tous les pilotes ne sont pas migrés |
| Réplication | Copier les sorties de l'actif au rang `s`, suffixe RAM et instantané, pont à deux bouts, aucun journal disque de réplication ; secours distant copie/alerte/cloud sur geste humain, jamais les radios | [Contrat §18](../architecture/replication.md) et [campagnes locales](../tests/continuite.md) ; raccordement et WAN réel distincts |
| Stockage | D13 : Turso récent, export transactionnel, archive Parquet ; journal d'export distinct de la réplication | [Banc D13](../tests/stockage-d13.md) ; récent Turso raccordé en [choix explicite](../reference/historique-energie.md#limites-du-récent-turso) et en option de construction, SQLite par défaut ; terminer migration (C3), lecture unifiée (D1), sauvegarde coordonnée et purge, et tenir les budgets de lecture et d’image, sans rouvrir le moteur choisi |
| Modes | Propriétaire unique des couches dans le Hub, six rangs, huit couches maximum par point, geste humain prioritaire et dérogation de deux heures par défaut ; retirer une raison ne rejoue pas un ancien ordre | [Conception consolidée](../domaines/modes.md#usages-couches), à implémenter et qualifier ; ce n'est pas un moteur livré ni un essai matériel |
| Démarches | Produits/dossiers bornés, admission au départ et non à la compilation, persistance liée à l'engagement, séquentiel ou parallèle explicitement borné ; une étape franchie ne se rejoue pas | [Réponses et contrat](../architecture/demarches.md) ; intégration et charge restant à qualifier ; droits des nouveaux effets à fixer |
| Médias | R1 : identité source+identifiant, contenu distinct de l'offre et d'une référence lançable ; T0 audio Rust local Null/WAV, contrôle MQTT séparé du PCM | [Contrats R1](../reference/medias.md) et [T0](../../../tests/experiments/music-engine-poc/README.md) ; ni fournisseur réel, ni application TV, ni parité Music Assistant prouvés |
| Famille | Pronote horaires/devoirs ; Qustodio états/pause/reprise ; Moli seul sans Python ; autres services exclus | Contrat privé, client admissible et authentification restent à qualifier, sans reposer ce périmètre |
| Météo | Mesures Netatmo, prévisions/air Open-Meteo en lecture seule ; mesure, prévision et fraîcheur distinctes | [Sources existantes](../domaines/integrations.md) ; nouvelles alertes et irrigation restent séparées |

Les réponses sur tablette partagée, profils d'enfants, reconnaissance vocale, approbateur habilité, adoption d'automatismes et visibilité de l'audit sont attribuées au propriétaire dans [ordres et droits §22](../architecture/ordres-droits.md). L'analyse globale reste non validée ; cela ne rouvre pas ces réponses et n'empêche pas les corrections E1–E6 déjà demandées.

## Autorité et droits

L’analyse ordres v3 porte des choix particuliers explicitement attribués au propriétaire, mais son ensemble n’est pas déclaré validé. Le raccordement complet du principal, de la personne et des mandats reste à distinguer des sessions et permis actuels. La reconnaissance vocale ne prouve pas à elle seule l’autorité pour une action sensible. Voir [ordres et droits](../architecture/ordres-droits.md).

## Continuité

Les mécanismes de suffixe, instantané, rang et topologie sont éprouvés localement. Restent à fixer la cadence d'instantané, le témoin, les autorisations fournisseur du secours et la promotion locale automatique. Le déploiement WAN et ses pertes temporaires/prolongées restent à qualifier ; cette qualification manquante ne remet pas en cause les mécanismes déjà démontrés. Voir [continuité](../tests/continuite.md).

## Migration HA

Le pont et le registre de transfert sont livrés en simulation : 487 tests Rust, 22 tests Python purs et cinq contrats avec le framework HA 2026.10.4, selon le [rapport](../tests/rapports/pont-ha-moli.md). Il manque l'observation fiable de la neutralisation HA réelle, la migration de références et d'automatismes, la qualification TLS de bout en bout et le renouvellement de session en exploitation continue. Ce sont des suites à intégrer ou qualifier, pas une raison de rediscuter le principe d'écrivain unique. Voir [migration](../domaines/migration-ha.md).

## Données et performance

Les textes courts inline, réserves de textes longs, agrégats, fenêtres temporelles et schémas compacts doivent conserver leurs bornes, invalidations et échéances. Un budget intégré doit inclure index, descripteurs, capacité des conteneurs, files, pics de copie, piles, allocation et nombre de processus. Les mesures sur cible matérielle restent distinctes des mesures macOS et Linux de banc. Voir [performance](../tests/performance.md).

## Sauvegarde et vie privée

Définir et vérifier le périmètre exact des fichiers sauvegardés, la restauration des comptes et réglages avec leurs dépendances, la rétention des sauvegardes et l’effacement d’une donnée dans ses dérivés. Ne jamais régénérer une clé maître pour contourner une restauration impossible. Voir [opérations](../exploitation/operations.md), [confidentialité](../reference/confidentialite.md).

La sauvegarde des fichiers actuels (#9) précède H1 et le raccordement persistant de l'alarme ; elle n'attend pas Turso. L'instantané Turso et ses références d'archive (#118) constituent un lot distinct après le raccordement D13, avant bascule et purge. Ce séquencement ne change aucun choix de stockage.

## Livraison des pilotes et de l’alarme

Un contrat pur, une fixture protocolaire ou un test de serveur local ne remplace pas la qualification matérielle. Les pages de référence conservent les limites par pilote. Le moteur pur et les profils d’alarme ne prouvent pas à eux seuls que sorties, raccordements et installation sont qualifiés. Voir [alarme](../reference/alarme.md), [profils d’alarme](../reference/alarme-profils.md), [pilotes](../reference/pilotes.md).

## Arbitrages restants et suites déjà cadrées

Pour chaque sujet, distinguer l'acquis, le raccordement restant et la décision réellement nouvelle. Les suites déjà cadrées ont leurs lots au backlog. Seules les extensions nécessitant un nouvel arbitrage attendent ici ; une fois décidées, reporter le résultat dans le contrat du domaine et créer seulement les lots nécessaires.

### A1 — Modules configurables : raccordement, sans nouvel arbitrage d'isolation

**Scénarios concernés :** architecture, modules API→MQTT, courtier, isolation et parcours d'un message.

**Acquis :** la même implémentation fonctionne fusionnée, groupée ou isolée selon configuration, avec master séparé. Le POC a testé l'équivalence sémantique et la panne ciblée. Ne pas demander à nouveau s'il faut isoler les modules.

**Travail de raccordement :** une seule chaîne verticale, d'un adaptateur simulé existant jusqu'au Hub et au client, avec lecture, commande, révocation et issue. Conserver les trois topologies et le Hub comme autorité. Qualifier les identités, la fraîcheur après panne et le retour au chemin actuel. Ce lot est au backlog ; il n'attend pas un vote sur les topologies.

**Réglage à faire au déploiement :** affecter chaque module à un groupe ou un processus selon ses mesures et son domaine de panne. Ce réglage n'ajoute ni sandbox, ni mémoire partagée, ni reconfiguration à chaud.

**Décision nouvelle seulement si nécessaire :** proposer explicitement toute extension absente du contrat actuel, par exemple reconfiguration à chaud ou isolation de permissions. Les tests d'intégration et choix ordinaires de séquencement restent du travail de réalisation. Voir [MQTT et modules](../architecture/mqtt-modules.md) et [existant](../architecture/existant.md).

### A2 — Mémoire compacte, catalogue et références de production

**Scénarios concernés :** maison en mémoire, numéros, catalogue, mémoire des workflows et du temps.

**Acquis :** numéros fixes, générations/incarnations, alias, index, deux horloges et catalogues enum ne sont pas à choisir à nouveau. Les tailles mesurées restent attachées à leur type, cible et périmètre.

**Proposition :** conserver les identités durables ; résoudre des références locales avec génération et incarnation pour une première lecture fréquente mesurable. Un alias partage sa valeur ; un calcul possède son résultat. Mesurer aussi index, textes, capacités et copies.

**Alternative :** remplacer d'un coup tous les objets par le layout d'un banc ; risque de perdre des types, des métadonnées ou la compatibilité de reprise.

**Travail restant :** versionner et tester la migration des identités existantes ; qualifier retrait, réemploi, redémarrage et catalogue périmé. Le budget intégré et la variante 40/32 octets sur la cible sont des mesures à obtenir. N'ouvrir un arbitrage que si ces mesures exigent de modifier le contrat retenu. Les corrections de calendrier et d'indexation du moteur actuel n'attendent pas ce portage. Voir [mémoire et temps](../architecture/memoire-temps.md), [énumérations](../architecture/enumerations.md) et [performance](../tests/performance.md).

### A3 — Reprise et secours entre installations

**Scénarios concernés :** haute disponibilité et mémoire de bout en bout jusqu'au secours.

**Choix restant :** cadence d'instantané, remplacement de `state.json` par l'instantané, protection contre la perte simultanée des supports, témoin et conditions d'une promotion locale automatique. Le rang, le pont à deux bouts, le suffixe RAM et l'absence de journal de réplication disque restent acquis. La file de 10 000 sorties est le dimensionnement retenu au banc, à vérifier dans le produit, pas une capacité à augmenter sans mesure.

**Proposition :** qualifier d'abord une reprise locale fermée en cas d'incertitude, puis le secours distant en observation ; toute reprise cloud reste sur geste humain, sans prise spontanée des radios. Conserver la distinction entre réplication du présent et journal durable d'export historique.

**Alternative pour le secours local :** promotion humaine tant que les témoins et tests matériels ne justifient pas l'automatisme. La promotion automatique distante n'est pas une alternative retenue : le choix acquis impose un geste humain pour le cloud et exclut les radios.

**Pour lever l'attente :** fixer ce qui peut être perdu, les délais, les preuves de possession et le retour arrière ; convenir ensuite d'un essai sur deux hôtes autorisés. Voir [réplication](../architecture/replication.md) et [continuité](../tests/continuite.md).

### A4 — Droits complets et mandats

**Scénarios concernés :** chemin d'un ordre, droits, invités, famille et réactions sensibles.

**Choix restant :** validation de l'analyse ordres v3 dans son ensemble, preuve d'identité des canaux, durée exacte et stockage des sessions personnelles, mandats délégués et leur révocation. Les choix particuliers du propriétaire restent acquis ; ils ne valident pas tous les mécanismes proposés.

**Proposition :** corriger d'abord les contournements avec les contrats actuels et transmettre une personne attestée distincte du texte d'acteur. Raccorder ensuite les sessions personnelles et approbations selon les choix déjà actés, après revue du contrat de stockage et d'expiration. Traiter les mandats étendus dans un lot ultérieur explicitement approuvé.

**Alternative :** introduire immédiatement le modèle complet des bancs ; cela mêlerait corrections urgentes et changement global d'autorisation.

**Pour lever l'attente :** figer les points encore ouverts sans rouvrir les réponses déjà attribuées, tester les refus par canal et la révocation jusqu'à l'émission. Voir [ordres et droits](../architecture/ordres-droits.md).

### A5 — Données privées et connecteurs de la famille

**Scénarios concernés :** famille, enfants et devoirs.

**Choix restant :** surface privée et lecteurs autorisés, stockage/chiffrement/rétention, bibliothèque Pronote admissible et authentification Qustodio autorisée.

**Proposition :** une surface dédiée à des sessions personnelles autorisées, avec cache local borné et expirant pour le premier lot. Aucune projection dans les points ordinaires, l'assistant, MCP, le SSE général ou les sauvegardes ordinaires. Réutiliser un client Rust sûr et compatible avec la distribution ; ne pas adopter les candidats étudiés tant que leurs limites ne sont pas levées.

**Alternative :** points ordinaires filtrés partout ; chaque consommateur devient alors une frontière de confidentialité supplémentaire à maintenir. Un compagnon Python n'est pas une alternative retenue : le choix acquis est Moli seul, sans Python.

**Pour lever l'attente :** matrice de lecteurs et de non-divulgation, contrat des erreurs et suppressions, revue du client et des licences, mécanisme d'authentification. Le périmètre acquis reste Pronote emploi du temps/devoirs et Qustodio états/pause/reprise Internet, sans GPS, bonus, routines ou détail d'applications. Les cours photographiés, quiz et tutorat constituent un domaine supplémentaire à cadrer. Voir le [cadrage détaillé des services de la famille](../reference/services-famille.md) (clients examinés, bornes, sous-lots F0 à F3), [confidentialité](../reference/confidentialite.md) et [usages](../domaines/usages.md).

### A6 — Modes, profils et contexte des personnes

**Scénarios concernés :** modes, automatismes, séjour des enfants, invités, sommeil et retour de Cinéma vers Normal ou Nuit.

**Acquis de conception :** groupes simultanés, contexte `from`/`to`, pile de raisons bornée dans le Hub, priorité humaine et sortie selon destination. La consolidation du 24 octobre remplace l'ancienne restauration par une suite d'ordres ; elle n'est pas un banc de production des modes.

**Proposition :** premier parcours limité à un groupe d'activité et un profil réversible. La transition conserve `from`, `to` et sa cause ; une intervention humaine reste prioritaire. Séjour prévu, présence observée, sommeil et alarme restent distincts et peuvent être inconnus.

**Choix encore ouverts :** quelles sources de présence/sommeil et quels suivis consentis ; comment configurer les groupes et leurs sources dans une installation donnée. Ne pas réintroduire la restauration autonome de chaque scène comme architecture concurrente. Déduire le sommeil ou la présence d'un téléphone silencieux est exclu sans contrat de preuve.

**Travail restant :** porter le registre de raisons et ses bornes ; éprouver Cinéma→Normal, Cinéma→Nuit, correction humaine vers la même valeur et reprise. Le lot #117 utilise une configuration statique dans les fixtures et un adaptateur simulé, sans nouvel écran, API publique de configuration, source personnelle ni déclenchement de scène. Le raccord aux scènes attendra leurs contrôles de droits ; l'éditeur de groupes et les sources d'installation attendent cet arbitrage. Le moteur peut ainsi être développé sur données synthétiques sans attendre une décision matérielle de suivi. Voir [modes](../architecture/modes.md) et [déclencheurs](../architecture/declencheurs.md).

### A7 — Agendas, messages et démarches de l'assistant

**Scénarios concernés :** agenda, réactions, semaine familiale et coordination d'une sortie.

**Acquis :** dossier/produits bornés, persistance selon l'engagement et non la durée, admission mémoire au départ, file et parallélisme bornés, étapes non rejouées. La conception consolidée part d'une zone de 1 Mio, de produits/démarches de 16 Kio maximum et de 64 cases ; ce sont des bornes de conception à éprouver, pas une mesure du moteur livré.

**Choix restant :** fournisseurs d'agenda et autorisations de lecture/écriture, effets des nouveaux produits, corrélation réelle des messages et articulation de la délégation à Sarah avec les instructions actuelles du moteur déterministe. Ne pas traiter la cible « Sarah choisit » comme une modification implicite de ces instructions. Le pilote ICS de réservations n'est pas un agenda familial général.

**Proposition :** commencer par un agenda sélectionné en lecture seule et des échéances déterministes ; conserver version, annulation, fuseau et fraîcheur. Un message reste une donnée sans autorité. L'assistant peut préparer une proposition bornée ; le moteur déterministe et le Hub valident toute commande, avec accord humain pour les envois à des tiers.

**Alternative :** accès général aux comptes et aux messages, puis interprétation libre en ordres ; ce périmètre dépasse les autorisations actuelles.

**Pour lever l'attente :** fixer le fournisseur, le lecteur, les effets permis, les délais et la reprise des démarches. Les étapes déjà franchies ne sont pas rejouées. Voir [démarches](../architecture/demarches.md), [déclencheurs](../architecture/declencheurs.md) et [assistant](../reference/moli.md).

### A8 — Découverte média, lecture et écrans

**Scénarios concernés :** soirées, nouvelles, cube et musique, écrans iPhone/tablette/TV/montre.

**Acquis :** contrats synthétiques R1 et moteur audio T0 Null/WAV ; contrôle distinct du PCM. Le choix attribué du 24 octobre est MQTT sur WebSocket pour les écrans, dans l'analyse globale encore non validée ; REST/MCP restent les voies scripts/agents. Ne pas rouvrir le transport comme si aucune réponse n'existait.

**Choix restant :** première source réelle et ses droits, lecteur cible, première tranche du moteur audio natif par rapport au connecteur MA non intégré, bibliothèque MQTT navigateur à mesurer et priorité des plateformes. Un pilote de télévision n'est pas une application TV ; R1 ne raccorde encore aucune source réelle ni lancement depuis sa recherche.

**Proposition :** séparer métadonnées, offre et référence lançable ; qualifier une seule source et un lecteur avant d'élargir. Partir du web et du client mobile existants ; choisir ensuite une destination TV ou montre sur un parcours concret, sans imposer maintenant son framework.

**Alternative :** agrégateur universel et nouvelles applications simultanées ; leur coût et les droits fournisseurs seraient engagés avant preuve du premier parcours.

**Pour lever l'attente :** choisir source et plateforme, autoriser le compte, définir ce qui prouve le lancement du contenu exact, le contrôle parental et l'échec. Les qualifications des pilotes déjà écrits restent distinctes de ce futur service. Voir [usages média](../domaines/usages.md#usages-identites-medias) et [clients](../../../clients/README.md).

### A9 — Nouveaux domaines personnels et domestiques

**Scénarios concernés :** papiers, santé, cuisine, dossiers des appareils, trajets et voiture.

**Choix restant :** périmètre de chaque domaine, données autorisées, services externes, traitement local/distant, synchronisation, conservation et effacement. Ces usages ne sont pas livrés par un pilote d'appareil ni par le connecteur Pronote.

**Proposition :** choisir un seul parcours privé et local en lecture seule pour le premier essai ; séparer les domaines et leur autorisation. Pour les documents, commencer par import choisi, extraction vérifiable et brouillon. Pour la santé, aucune décision médicale ni transmission automatique. Pour la mobilité, aucune ouverture déduite de la géolocalisation seule.

**Alternatives :** coffre documentaire, données de santé et inventaire cuisine dans le Hub général ; ou connexion immédiate de tous les comptes. Ces options élargissent fortement la surface de confidentialité et les dépendances.

**Pour lever l'attente :** une fiche par domaine retenu, avec fournisseur, lecteurs, droit d'effacement, restauration et preuve utilisateur. Les exclusions précédentes de courses, piles, WhatsApp et iCloud3 restent en vigueur jusqu'à nouvelle décision ; leur apparition dans une vidéo ne les réactive pas. Voir [usages](../domaines/usages.md), [confidentialité](../reference/confidentialite.md) et [opérations](../exploitation/operations.md).

### A10 — Météo, jardin et optimisation énergétique

**Scénarios concernés :** météo, jardin, énergie et réactions aux prévisions.

**Acquis :** Netatmo pour les mesures et Open-Meteo pour prévisions/air sont déjà raccordés. L'énergie et les résumés ont des briques livrées ; leur raccordement uniforme aux lectures locales n'est pas à confondre avec leur existence.

**Choix restant :** nouvelles alertes/fournisseurs au-delà de ceux présents, matériel et politique d'irrigation, repli en cas de donnée périmée et nouveaux objectifs d'optimisation.

**Proposition :** séparer mesure, prévision et alerte ; commencer par une recommandation visible, avec sa source et sa fraîcheur. Une réaction automatique est une règle déterministe validée, avec bornes et repli explicites. Le pilote de tondeuse n'implique pas un système d'arrosage.

**Alternative :** traiter une prévision comme une mesure ou laisser l'assistant choisir directement une consigne ; cela ne respecte pas le contrat du moteur ni l'incertitude de la source.

**Pour lever l'attente :** désigner source, actionneur et règles acceptées, puis qualifier sur cible neutre. Les corrections de compteurs et l'arrêt des kWh d'un appareil retiré restent exécutables indépendamment. Voir [intégrations](../domaines/integrations.md), [historique et énergie](../reference/historique-energie.md) et [pilotes](../reference/pilotes.md).

### A11 — Transport Bluetooth des capteurs

**Acquis et travail disponible :** le décodeur MiBeacon pur peut être développé et testé sur des trames synthétiques sans radio ni connexion. Il n'attend ni l'installation réelle ni un choix matériel.

**Choix restant :** confirmer qu'un proxy Bluetooth ESPHome exploitable existe, puis son schéma/version et sa couverture ; sinon choisir entre un proxy à préparer et une radio de l'hôte. Aucun proxy n'est déclaré disponible par sa simple mention dans un scénario.

**Proposition :** réutiliser un proxy confirmé et ses annonces passives, avec décodage local, entrées et files bornées, disponibilité et fraîcheur explicites. À défaut, présenter les coûts, permissions et contraintes des deux transports avant d'en implémenter un.

**Alternative :** BLE hôte/BlueZ après choix explicite ; ne pas développer les deux voies à la fois. Aucun achat, flash, appairage ou accès physique n'est autorisé par cette proposition.

**Pour lever l'attente du transport :** inventaire privé et contrat d'annonces qualifié, ou décision du propriétaire. Le ticket peut avancer sur le décodeur puis s'arrêter à ce point, sans bloquer son étape pure ni créer un second ticket. Voir [intégrations](../domaines/integrations.md) et [pilotes](../reference/pilotes.md).

## Couverture des scénarios pendant l'attente

| Famille de scénarios | Suite autorisée sans nouvel arbitrage | Partie réservée ci-dessus |
| --- | --- | --- |
| Ordres, appareils, invités | Corrections des gardes, des issues, des fuites et du cycle de retrait déjà cadrées | Modèle complet des mandats et représentation mémoire : A2/A4 |
| Automatismes, réactions | Indexation, calendrier, durées et reprise du moteur actuel ; import en brouillons | Modes, agenda général et démarches : A6/A7 |
| Alarme | Raccordements du contrat validé, confidentialité des codes et qualification humaine prévue | Toute extension non couverte par le contrat reste à proposer |
| Énergie | D13, sauvegarde, import et compteurs selon les contrats acquis | Nouveaux objectifs d'optimisation : A10 |
| Famille et devoirs | Périmètre Pronote/Qustodio conservé ; aucun compte réel avant le jalon humain | Contrats privés et clients : A5 ; tutorat et médias pédagogiques : A8/A9 |
| Soirées, nouvelles et multiécran | Qualification des pilotes existants, sans promettre une recherche lançable | Sources média et applications clientes : A8 |
| Papiers, santé, cuisine, trajets, voiture | Aucun nouveau domaine activé | A9 |
| Météo et jardin | Qualification des pilotes déjà présents | Prévisions, irrigation et nouvelles actions : A10 |
| Journées composées | Utiliser les scènes comme exemples d'acceptation des lots correspondants | Ne pas créer un ticket par scène ni une fonctionnalité « toute une journée » |

Les sources vidéo restent dans leur dossier extérieur au dépôt public. Leurs noms de scénarios servent à la traçabilité ; aucune donnée d'installation, URL de publication privée ou identité personnelle n'est reprise ici.
