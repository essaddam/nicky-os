# Pourquoi la maison choisit une ambiance ou un contexte

Vous pouvez être chez vous, en soirée et en vigilance élevée simultanément. La cible sépare ces contextes et garde la raison de chaque consigne plutôt que multiplier les modes combinés.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Un groupe de modes n’a qu’un état actif, mais plusieurs groupes coexistent. Chaque groupe définit ses sources autorisées, leur priorité et la durée d’une correction manuelle. Les profils réutilisent les scènes et leur chemin de commande ; ils ne constituent pas une seconde autorité sur les appareils.

Les raisons temporaires forment une pile bornée. Pour chaque point, la raison prioritaire admissible donne la valeur voulue. À son retrait, la suivante reprend sans restaurer aveuglément une ancienne capture. Cette conception des modes reste projetée ; les signaux et scènes déjà présents constituent ses fondations.

## Fonctionnement

Un capteur, un planning ou un geste humain propose un changement. Le groupe arbitre selon ses règles, engage le nouvel état puis déroule les réactions de sortie, de passage et d’entrée. Le contexte de transition reste immuable pour expliquer ce parcours.

Les entrées distinguent changement d’état, occurrence et échéance : deux appuis identiques peuvent être deux événements. GPS, Bluetooth et calendrier apportent des indices avec leurs limites ; un téléphone oublié ne prouve pas la présence d’une personne. Une réservation décrit un séjour prévu, jamais un désarmement. Une information absente n’est pas transformée en départ certain.

## Parcours

1. Recevoir un signal avec sa provenance
2. Arbitrer dans le groupe concerné
3. Appliquer les raisons prioritaires
4. Retirer une raison sans écraser votre geste

## Exemple

Un profil Cinéma baisse la lumière. Si vous la réglez ensuite manuellement, sa fin retire seulement sa propre raison ; la cible préserve votre intervention selon la priorité et la durée définies.

## Modes, transitions et profils d’équipements

Vue globale : la cible unique réunit groupes de contextes, transitions explicables et scènes partagées. Des couches bornées arbitrent les raisons simultanées et leur retrait ; les descriptions de capture du 21 octobre sont conservées comme filiation, sans constituer un second moteur concurrent.

<a id="usages-groupes-modes"></a>

### Plusieurs contextes sans multiplier toutes les combinaisons

**Repère `usages-groupes-modes` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Groupes métier proposés ; mode principal actuel encore une aide select.

Maison, séjour, occupation, activité et vigilance peuvent rester actifs simultanément, avec un seul état par groupe. Cela évite un état combiné différent pour chaque configuration de la famille.

Donner des identités stables aux groupes et états, des libellés traduisibles et une portée visible.

Conserver un seul principal à l’accueil et afficher les autres sur une page générique ; une maison choisit seulement les groupes utiles.

Distinguer séjour prévu, présence physique, occupation et armement ; indisponible n’est jamais assimilé à libre, absent ou vert.

**Suite et conséquences.** Le sélecteur actuel est conservé comme point de départ ; son adoption par le service de modes demanderait un aperçu et une validation explicites.

**Limites.**

- Une aide portant le bon nom ne prouve pas l’existence d’un service de transition, de provenance ou de dérogation.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:50](<../preuves/code/docs/proposition/modes.md.html#L50>) Groupes, simultanéité et distinctions métier.
- [docs/proposition/modes.md:650](<../preuves/code/docs/proposition/modes.md.html#L650>) Migration explicite des aides existantes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [web/src/maison/pages/Accueil.svelte:42](<../preuves/code/web/src/maison/pages/Accueil.svelte.html#L42>) Recherche actuelle du suffixe :mode_maison.

<a id="usages-sources-modes"></a>

### Arbitrer les sources et les dérogations sans dernier arrivé gagnant

**Repère `usages-sources-modes` · Cible proposée.**

Priorités, fraîcheur et retour au planning proposés.

Une personne, un planning, un agenda ou un capteur peuvent demander un contexte, mais pas avec une autorité implicite. Le groupe doit définir les sources retenues, leur priorité et la durée d’une correction manuelle.

Établir origine et acteur côté serveur ; configurer une priorité stable par source. Pour un groupe ordinaire, la dérogation humaine prime pendant sa validité, puis planning validé, liaison d’agenda et estimation de capteur ; la sécurité relit sa centrale de référence.

La dérogation humaine dure deux heures par défaut. Afficher avant confirmation son terme et l’état qui reprendra ; une date, une frontière ou Reprendre le planning remplace explicitement ce défaut, jamais de maintien indéfini implicite. À la fin, recalculer le présent sans rejouer les passages manqués.

Sur panne, conserver le dernier contexte marqué périmé et fermer les nouveaux effets exigeant une preuve fraîche ; un autre repli nécessite une définition validée. Jamais agenda injoignable égale chambre libre.

**Suite et conséquences.** Réutilise les plannings et ICS existants, mais ajoute les liaisons métier et les règles d’arbitrage qui n’en découlent pas seules.

**Limites.**

- Prioriser les sources dans un groupe ne résout pas le conflit de deux groupes sur le même appareil.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:85](<../preuves/code/docs/proposition/modes.md.html#L85>) Sources et autorité.
- [docs/proposition/modes.md:104](<../preuves/code/docs/proposition/modes.md.html#L104>) Dérogations et fraîcheur.
- [docs/proposition/modes.md:400](<../preuves/code/docs/proposition/modes.md.html#L400>) Liaisons calendaires manquantes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/dependencies/mod.rs:59](<../preuves/code/crates/moli-runtime/src/dependencies/mod.rs.html#L59>) Pas de définition de mode parmi les dépendances typées actuelles.

<a id="usages-transitions"></a>

### Une transition conserve d’où l’on vient, où l’on va et pourquoi

**Repère `usages-transitions` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Contexte complet et phases proposées ; filtres from/to actuels plus limités.

Quitter Cinéma vers Nuit peut demander d’autres effets que quitter Cinéma vers Normal. Le plan proposé engage le nouvel état, puis exécute les réactions de sortie, de passage et d’entrée avec un contexte immuable.

Contrôler droits et révision attendue avant l’engagement durable ; identifier groupe, versions, cause, acteur et corrélation.

Exécuter sortie A, passage A vers B, entrée B dans cet ordre ; additionner règles générales et spécifiques en montrant les contradictions.

Une transition plus récente invalide les effets non émis de l’ancienne ; une panne d’appareil laisse B engagé avec un résultat partiel, sans rollback physique automatique.

**Suite et conséquences.** Étend les filtres d’état from/to existants à un événement métier complet ; redemander B déjà courant ne simule pas un faux passage B vers B.

**Limites.**

- Les phases de sortie lisent from=A dans le contexte alors que B est déjà courant ; relire seulement l’état courant ferait perdre la provenance.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:124](<../preuves/code/docs/proposition/modes.md.html#L124>) Contexte et trois accroches.
- [docs/proposition/modes.md:167](<../preuves/code/docs/proposition/modes.md.html#L167>) Ordre, sérialisation et erreurs.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:172](<../preuves/code/crates/moli-automation/src/model.rs.html#L172>) From/to présents sur WhenState, sans service de modes complet.

<a id="usages-profils-scenes"></a>

### Un profil d’équipements utilise le même moteur que les scènes

**Repère `usages-profils-scenes` · Raccordement partiel.**

Scènes livrées ; cible consolidée : profil ponctuel par scène et profil temporaire par session de couche, à raccorder aux modes.

Un profil décrit des valeurs voulues réutilisables pour éclairages, volets, chauffage ou volume. Il doit s’appuyer sur les scènes livrées, avec leurs résultats par cible, plutôt que créer un second moteur d’ordres.

Sélectionner des points et valeurs compatibles ou capturer un sous-ensemble explicite ; ne pas confondre profil d’équipements et profil déclaratif de pilote.

Prévalider les cibles et la portée humaine ; résoudre le courant validé ; exécuter dans les voies bornées et confirmer chaque point avec une observation récente.

Conserver lancer un film, annoncer ou ouvrir une gâche comme actions événementielles distinctes ; appliquer un profil ponctuel ne change pas implicitement un mode. Le temporaire ajoute une session au registre de couches et sa fin retire cette raison.

**Suite et conséquences.** La proposition du 21 octobre citait AUTO-S1 avant sa livraison ; scènes.md et le code montrent désormais son moteur. La cible utilise ce moteur unique pour appliquer les valeurs voulues issues des couches, sans second mécanisme de restauration par ordres anciens.

**Limites.**

- Acquittement pilote, observation cible et état simultané de tous les membres sont trois preuves différentes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:225](<../preuves/code/docs/proposition/modes.md.html#L225>) Profil fonctionnel et moteur commun.
- [docs/components/scenes.md:50](<../preuves/code/docs/components/scenes.md.html#L50>) Exécution et limites.
- [docs/superpowers/plans/2026-10-21-auto-s1-scenes.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-auto-s1-scenes.md.html#L1>) Plan du moteur partagé.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/scene_hub.rs:209](<../preuves/code/crates/moli-runtime/src/scene_hub.rs.html#L209>) Lancement de scène présent.
- [crates/moli-runtime/src/scenes.rs:49](<../preuves/code/crates/moli-runtime/src/scenes.rs.html#L49>) Résultats individuels distincts.

<a id="usages-capture-restauration"></a>

### Profil temporaire : conserver la base et retirer sa couche

**Repère `usages-capture-restauration` · Cible proposée.**

Choix consolidé : la session possède une couche bornée ; sa fin retire cette raison sans réécrire un état devenu caduc.

Le profil temporaire conserve une base connue et ajoute sa raison à l’arbitrage des points concernés. À sa fin, il retire sa couche : la prochaine raison admissible reprend, sans écraser un geste humain plus récent.

Avant la première utilisation d’un point arbitré, faire admettre sa base connue et sa provenance par le gardien et les copies requises ; une base obligatoire inconnue empêche l’application. Chaque session porte incarnation du registre, époque, identifiant, génération, échéance et points bornés.

Appliquer le profil au rang mode/profil et conserver les autres couches ; un geste humain même vers la même valeur crée sa propre révision et reste prioritaire. La capture du 21 octobre devient cette base traçable, pas une liste d’ordres de rollback.

Terminer et restaurer retire la session ; vers Nuit, installer la couche Nuit puis retirer Cinéma dans la même admission logique pour éviter un retour intermédiaire visible à Normal. Les points repris ailleurs ne sont jamais écrasés.

Au redémarrage, restaurer le registre de raisons et leurs échéances, invalider les effets non prouvés et relire les observations ; aucun ordre d’ouverture ni ancien plan physique n’est rejoué automatiquement. Une base est une valeur voulue, pas une preuve fraîche de l’état réel.

**Suite et conséquences.** La cible retient les couches du 23 octobre et conserve les garanties du 21 : base connue traçable, identité par utilisation, priorité humaine et sortie selon destination. La base courante suit les supports critiques de HA v2 ; l’ancienne restauration par ordres n’est pas une variante concurrente.

**Limites.**

- Les couches et sessions restent à implémenter. Leur survie dépend du gardien, des pairs confirmés et de l’instantané ; le résultat éphémère d’une scène actuelle ne fournit pas ce registre.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:296](<../preuves/code/docs/proposition/modes.md.html#L296>) Politiques de fin.
- [docs/proposition/modes.md:307](<../preuves/code/docs/proposition/modes.md.html#L307>) Capture avant application.
- [docs/proposition/modes.md:353](<../preuves/code/docs/proposition/modes.md.html#L353>) Provenance plutôt qu’égalité de valeur.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/scenes.rs:69](<../preuves/code/crates/moli-runtime/src/scenes.rs.html#L69>) SceneRun actuel contient résultats et version, sans session de capture/restauration.

<a id="usages-couches"></a>

### Arbitrer plusieurs usages sur un appareil par des couches

**Repère `usages-couches` · Cible proposée.**

Choix consolidé : un propriétaire de couches dans le hub, six rangs, huit couches maximum par point et dérogation humaine de deux heures par défaut.

Chaque raison possède une couche bornée et la valeur voulue vient de la raison prioritaire admissible. Retirer une raison fait reprendre la suivante sans qu’un workflow doive mémoriser puis réémettre une ancienne consigne.

Fixer les rangs sécurité, geste humain, raison de maison, mode/profil, workflow/planning et défaut ; départager à rang égal par révision logique admise puis identité stable, jamais par arrivée des paquets.

Limiter chaque point à huit couches, défaut compris. Une nouvelle raison au-delà de cette borne est refusée visiblement sans éviction implicite ; chaque couche porte propriétaire, incarnation, époque, génération, portée validée, valeur typée, révision et échéance.

Le geste humain dure deux heures par défaut ; tout autre terme est montré et confirmé explicitement. Expirer ou retirer une raison recalcule la consigne effective et ne reconstitue jamais un ordre événementiel ancien.

Afficher la raison retenue et les autres ; transmettre la nouvelle consigne au moteur de scènes avec permis vivant. Une scène ponctuelle ne crée pas une raison maintenue ; le profil temporaire possède une session dans ce registre unique.

L’état courant des raisons est gardé dans les segments et copies critiques de HA v2, avec instantané périodique et niveau de survie annoncé ; l’audit explicatif est séparé. Qualifier fenêtre ouverte puis arrivée, geste humain de même valeur, expiration, changement d’époque et reprise.

**Suite et conséquences.** Le 21 octobre reportait les superpositions ; la revue retient la cible du 23 et préserve les politiques de destination par admission logique des couches. Les anciennes captures sont la filiation de la base durable, pas une variante concurrente.

**Limites.**

- C’est un changement à réaliser dans le hub ; des valeurs de consigne ne doivent pas transformer ouvrir, annoncer ou lancer un média en états maintenus.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:481](<../preuves/code/docs/proposition/modes.md.html#L481>) Conflits et superposition reportée.
- [docs/proposition/critique-workflow.md:1458](<../preuves/code/docs/proposition/critique-workflow.md.html#L1458>) Couches et ordre proposé.
- [docs/proposition/critique-workflow.md:1692](<../preuves/code/docs/proposition/critique-workflow.md.html#L1692>) Choix encore ouvert.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/scene_hub.rs:22](<../preuves/code/crates/moli-runtime/src/scene_hub.rs.html#L22>) Suivi actuel des intentions concurrentes de scènes, distinct d’un arbitrage permanent par priorité.

<a id="usages-vigilance"></a>

### Vigilance, incidents et armement restent distincts

**Repère `usages-vigilance` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Modèle d’incidents proposé ; aucune fusion implicite avec la centrale validée.

Vert, Orange et Rouge décrivent un niveau d’incident selon des règles choisies, pas l’armement réel. Plusieurs incidents actifs maintiennent le niveau maximal encore nécessaire et un acquittement signifie vu, pas résolu.

Définir ce qui confirme l’incident : centrale de référence, combinaison déterministe ou personne ; ne pas transformer un texte suspect en preuve via le modèle.

Conserver les incidents expliquant le niveau et les réactions déjà faites ; borner anti-rebond et retour au calme.

Autoriser les descentes seulement lorsque les incidents concernés sont résolus ; une source en panne ne remet jamais automatiquement au Vert.

**Suite et conséquences.** Ajoute une coordination graduée autour de la centrale et des contextes, sans remplacer la machine d’alarme ni les protections des chambres.

**Limites.**

- Les niveaux ne doivent pas masquer couverture dégradée, capteurs inconnus et sorties non confirmées.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:370](<../preuves/code/docs/proposition/modes.md.html#L370>) Vigilance et réactions graduées.
- [docs/components/alarme.md:400](<../preuves/code/docs/components/alarme.md.html#L400>) Aucune liaison implicite avec le mode maison.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm/src/engine.rs:11](<../preuves/code/crates/moli-alarm/src/engine.rs.html#L11>) Moteur d’alarme distinct, pas moteur de niveaux de vigilance.

## Entrées techniques, agendas et localisation

Vue globale : le transport acquiert l’information, tandis que le moteur réagit à un état, une occurrence ou une échéance. Les connecteurs cités sont un catalogue de possibilités ; leur mention ne promet ni accès universel aux comptes ni qualification matérielle.

<a id="usages-signaux"></a>

### Séparer acquisition, mutation et occurrence

**Repère `usages-signaux` · Raccordement partiel.**

Distinction état/occurrence présente ; vocabulaire normalisé complet encore proposé.

Recevoir deux mesures de 21 degrés peut rafraîchir le capteur sans produire un second changement d’état. Deux scans ou appuis identiques peuvent au contraire constituer deux événements légitimes.

L’adaptateur identifie la source, l’instant de mesure et la réception, puis indique mesure acquise, valeur changée ou occurrence reçue.

Conserver l’identité logique lors d’une retransmission et en créer une nouvelle pour un nouvel événement réel.

Ne pas traiter le retour d’un abonnement, un message retained ou un cache restauré comme une nouvelle action ; distinguer fraîcheur du transport et de la mesure.

**Suite et conséquences.** Conserve State et Occurrence déjà séparés dans le modèle ; la nomenclature sample_received/state_changed/event_received est une proposition de contrat, pas trois routes garanties.

**Limites.**

- Dédupliquer le contenu ferait perdre des appuis ; ne rien dédupliquer pourrait rejouer un ancien message.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:13](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L13>) Source, adaptateur, déclencheur, condition.
- [docs/proposition/declencheurs-techniques.md:125](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L125>) Trois signaux distincts.
- [docs/components/calculs.md:57](<../preuves/code/docs/components/calculs.md.html#L57>) Rafraîchissement de même valeur déjà traité.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:166](<../preuves/code/crates/moli-automation/src/model.rs.html#L166>) Déclencheur spécifique d’occurrence.
- [crates/moli-runtime/src/computed/engine.rs:108](<../preuves/code/crates/moli-runtime/src/computed/engine.rs.html#L108>) Propagation depuis observations et signaux.

<a id="usages-mecanismes"></a>

### Quatre mécanismes et une invocation explicite

**Repère `usages-mecanismes` · Raccordement partiel.**

Bases actuelles présentes ; cron général et échéances dynamiques non établis.

La proposition regroupe les déclencheurs en planification, minuterie, mutation d’état et réception d’événement, plus un lancement explicite. Elle évite un nouveau type de moteur pour chaque source ou protocole.

Calculer une prochaine échéance pour horaires, soleil et calendriers ; préciser l’ancrage d’un intervalle plutôt que confondre heure civile et durée écoulée.

Associer une génération aux minuteries remplaçables ; comparer les anciennes et nouvelles valeurs pour les mutations.

Pour l’invocation explicite, conserver identité et droits du demandeur, même si elle est normalisée en événement interne.

**Suite et conséquences.** Le code actuel fournit horaires, soleil, Every, manuel, démarrage, états, seuils et occurrences ; cela ne prouve pas un cron général ou tous les fournisseurs d’échéances proposés.

**Limites.**

- Every actuel est aligné sur l’heure selon son modèle ; ne pas lui attribuer une durée libre ancrée au démarrage.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:36](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L36>) Familles de mécanismes.
- [docs/proposition/declencheurs-techniques.md:389](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L389>) Correspondance et limites du code.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:164](<../preuves/code/crates/moli-automation/src/model.rs.html#L164>) Catalogue actuel.
- [crates/moli-automation/src/engine.rs:499](<../preuves/code/crates/moli-automation/src/engine.rs.html#L499>) Horloge actuelle du moteur.

<a id="usages-connecteurs-messages"></a>

### Courriels et messageries deviennent des sources contrôlées

**Repère `usages-connecteurs-messages` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Mail, Teams et WhatsApp sont des pistes ; compatibilités et permissions à choisir.

Un connecteur de messagerie publie des événements structurés pour un compte ou canal sélectionné. Le texte libre reste une donnée extérieure et ne prouve jamais l’autorité d’exécuter ou d’envoyer une réponse.

Choisir humainement compte, ressource et permissions ; distinguer message reçu, modification, mention et réponse à un bouton.

Conserver curseur, identité et révision afin qu’une reconnexion ne transforme pas tout l’historique en nouveaux messages.

Borner taille, abonnements, déduplication et reprise ; n’exposer sur le bus que références opaques et champs nécessaires, sans corps privé par défaut.

**Suite et conséquences.** Prolonge les occurrences existantes ; l’envoi Telegram actuel n’établit pas une réception multi-messageries ni l’accès à une boîte WhatsApp personnelle.

**Limites.**

- Les affirmations sur les API fournisseurs sont celles du document daté ; aucune vérification extérieure ni accès à un compte n’a été effectué pour cette revue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:94](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L94>) Catalogue d’adaptateurs possibles.
- [docs/proposition/declencheurs-techniques.md:145](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L145>) Contrat des messages.
- [docs/proposition/declencheurs-techniques.md:402](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L402>) Connecteurs non déclarés livrés.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:166](<../preuves/code/crates/moli-automation/src/model.rs.html#L166>) Réutilisation possible des occurrences, sans connecteurs dédiés dans ce modèle.

<a id="usages-agenda-mobile"></a>

### Dix minutes avant une réunion, même si elle change

**Repère `usages-agenda-mobile` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Ordonnanceur générique d’agenda proposé ; ICS actuel spécialisé en réservations.

Le rappel dépend du début de l’occurrence et de son décalage, pas du moment où l’invitation arrive. Déplacer ou annuler la réunion invalide les échéances anciennes avant qu’elles puissent agir.

Identifier série, occurrence, révision et règle ; calculer début moins dix minutes dans un fuseau explicite.

À une modification, remplacer la génération et coordonner l’admission au même instant que l’échéance ; traiter exceptions et journée entière selon un contrat distinct.

Reconstituer les futures échéances à la reprise et rendre les rappels tardifs explicites ; un rendez-vous ne prouve pas une participation effective à un appel.

**Suite et conséquences.** Réutilise la mécanique de temps cible ; les fenêtres ICS de location ne sont pas un calendrier universel ni une lecture de titres de réunion.

**Limites.**

- Une annulation non synchronisée reste inconnue ; le moteur doit afficher la fraîcheur au lieu de promettre une exactitude absolue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:181](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L181>) Différence entre calendrier et présence en réunion.
- [docs/proposition/declencheurs-techniques.md:199](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L199>) Calcul, révisions et cas limites.
- [docs/components/reservations.md:9](<../preuves/code/docs/components/reservations.md.html#L9>) Portée spécialisée du lecteur existant.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-reservations/src/timeline.rs:29](<../preuves/code/crates/moli-reservations/src/timeline.rs.html#L29>) Frontières de réservations, sans décalage de réunion générique.

<a id="usages-gps-ble"></a>

### Une zone GPS et une pièce BLE sont des estimations de qualités différentes

**Repère `usages-gps-ble` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Contrat d’estimation proposé ; téléphone existant ne qualifie pas la localisation par pièce.

Le GPS situe une zone autour de la maison, le Bluetooth peut contribuer à une pièce estimée. Un appareil posé quelque part ne prouve pas que sa personne y est, et perdre le BLE ne prouve pas qu’elle a quitté la maison.

Associer explicitement appareils et personnes ; conserver précision, instant et provenance sans diffuser les coordonnées brutes dans chaque événement.

Stabiliser entrée/sortie par fraîcheur, hystérésis et durée ; en cas de récepteurs contradictoires ou de RSSI incertain, autoriser pièce inconnue.

Arbitrer GPS, BLE et Wi-Fi par une politique déterministe ; une estimation ne peut ouvrir une porte, contourner la garde ni désarmer.

**Suite et conséquences.** Conserve les états home et zone du téléphone existant ; la présence par pièce et sa confidentialité sont une extension à qualifier, pas une propriété déduite du plan 3D.

**Limites.**

- Arrière-plan mobile et émission BLE stable ne sont pas garantis par la proposition ; les règles pour enfants et invités demandent un choix explicite de visibilité.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:241](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L241>) Deux échelles et signaux.
- [docs/proposition/declencheurs-techniques.md:280](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L280>) BLE et limites d’identité.
- [docs/proposition/declencheurs-techniques.md:301](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L301>) Présence, identité et arbitrage.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/house.rs:236](<../preuves/code/crates/moli-assistant/src/house.rs.html#L236>) Coordonnées et Wi-Fi filtrés du modèle actuel.

<a id="usages-expressions-temps-long"></a>

### Composer les conditions et ranger le temps long dans la maison

**Repère `usages-expressions-temps-long` · Cible proposée.**

Choix consolidé : dépendances complètes, temps long en faits durables et fenêtres d’utilité explicites par type.

Une expression qui devient vraie doit suivre toutes ses dépendances, y compris le temps. Une échéance de plusieurs semaines doit vivre dans une date ou un compteur durable, plutôt que dans une exécution qui attend et sera perdue à la modification.

Distinguer à 22 h si présent de dès qu’il est après 22 h et présent ; le second suit le temps et toutes ses sources afin de réagir aussi à une arrivée tardive.

Garder les échéances de plusieurs jours dans dates, compteurs ou plannings ; le réveil dynamique est une fonction à réaliser, distincte de la saisie temporelle déjà présente. Les durées inconnues ne sont pas reconstruites.

Fixer la fenêtre d’utilité par type : appareil/scène deux minutes après l’instant prévu ; rappel d’agenda jusqu’au début ; récap ou notification jusqu’à l’heure limite validée, vingt-trois heures pour le récap du soir ; Demander jusqu’à son délai avec branche de défaut ; Sarah/service jusqu’à la limite du consommateur.

Un bail retire toujours sa raison à son terme, sans rejouer un événement ; une alarme ou sécurité ne rattrape jamais un ordre tardif mais traite immédiatement son état et ses échéances spécifiques. Au-delà de la fenêtre, inscrire trop tard et demander si une nouvelle intention est nécessaire.

**Suite et conséquences.** Les aides H1–H5, K1 et K3 fournissent des briques ; une expression observée complète, un calendrier plurihebdomadaire et les usages longs ne s’en déduisent pas automatiquement.

**Limites.**

- La fenêtre n’autorise jamais un ordre dont le permis, la personne, la source ou la génération n’est plus valide ; la reprise d’alarme conserve son contrat spécifique.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/declencheurs-techniques.md:314](<../preuves/code/docs/proposition/declencheurs-techniques.md.html#L314>) Opérateurs et dépendances.
- [docs/proposition/critique-workflow.md:1430](<../preuves/code/docs/proposition/critique-workflow.md.html#L1430>) Temps long et aides.
- [docs/components/dates-heures.md:124](<../preuves/code/docs/components/dates-heures.md.html#L124>) Absence de réveil implicite.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:217](<../preuves/code/crates/moli-automation/src/model.rs.html#L217>) If évalue les règles après lancement, sans abonnement général à toute expression.
