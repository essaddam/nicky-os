# Du graphe validé à une exécution qui s’explique

Vous validez une logique précise, puis le moteur suit ses règles. Un réflexe agit sur la maison ; une démarche peut aussi attendre un service, un produit ou une réponse humaine.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Le graphe livré relie déclencheurs, conditions, attentes et actions. Les minuteurs, compteurs, plannings et calculs fournissent des faits réutilisables ; un planning publie un contexte sans commander lui-même. Le programme décrit la logique, la fiche d’exécution conserve le curseur et le dossier de démarche porte les produits privés : ces trois mémoires ne se confondent pas.

La cible compile les champs disponibles et réserve les produits avant admission. Les dossiers actifs ou endormis restent bornés et sont conservés par le gardien et les pairs, sans journal de réplication disque. Le parallélisme projeté concerne des démarches indépendantes explicitement admises ; les modes de concurrence actuels restent le socle séquentiel.

## Fonctionnement

Un agent prépare un brouillon. La validation humaine porte sur son contenu exact ; une modification périme cet accord. Lorsqu’un événement arrive, le moteur suit l’ordre enregistré, vérifie les conditions et transmet les actions à la garde. L’essai à blanc explique un parcours possible, sans prouver toutes les branches ni appeler réellement Sarah.

Une étape lente range son résultat dans une case typée, puis reprend au curseur prévu. Avant un engagement automatique irréversible ou auprès d’un tiers, l’intention doit être copiée au pair ; l’acte auprès d’un tiers exige aussi son Oui humain ponctuel. Une reprise ambiguë conserve l’incertitude au lieu de doubler l’effet.

## Parcours

1. Préparer puis valider le graphe exact
2. Admettre une exécution et ses produits
3. Parcourir conditions, attentes et actions
4. Conserver l’issue avant une reprise

## Exemple

Une démarche prépare un récapitulatif puis attend votre choix. Son dossier garde le produit et son audience ; à votre réponse, le moteur revérifie sa validité avant la branche autorisée.

## Automatismes : ce qui tourne et ce qui doit évoluer

Vue globale : la famille valide une logique précise, puis un moteur déterministe réagit aux événements. Les zooms distinguent ce socle livré de la nouvelle conception des démarches, encore proposée.

<a id="usages-graphe"></a>

### Un graphe validé décrit le comportement

**Repère `usages-graphe` · Documenté comme livré au 24 octobre.**

Modèle et exécution présents dans le dépôt ; aucune qualification réelle supplémentaire déduite.

Un automatisme relie des déclencheurs, des conditions, des attentes et des actions. Le moteur suit les liens dans leur ordre enregistré : la disposition visuelle ne fixe pas l’ordre réel.

Choisir une entrée : état, seuil, heure, soleil, intervalle, démarrage, occurrence ou lancement manuel ; les conditions filtrent ensuite la suite.

Parcourir les branches l’une après l’autre, avec 100 étapes au maximum ; une attente sur la première peut retarder la suivante.

Conserver les bornes de 60 nœuds, 120 liens et 400 automatismes ; un graphe cyclique est refusé.

**Suite et conséquences.** Le graphe reste la base ; la critique propose de clarifier les voies et les données lues, sans ajouter des boucles générales.

**Limites.**

- Deux branches dessinées côte à côte ne sont pas exécutées simultanément.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:39](<../preuves/code/docs/components/automatismes.md.html#L39>) Modèle, ports et catalogue des étapes.
- [docs/proposition/critique-workflow.md:1380](<../preuves/code/docs/proposition/critique-workflow.md.html#L1380>) Évolution proposée des voies et de leur présentation.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:164](<../preuves/code/crates/moli-automation/src/model.rs.html#L164>) Types effectivement représentés.
- [crates/moli-automation/src/run.rs:170](<../preuves/code/crates/moli-automation/src/run.rs.html#L170>) Parcours séquentiel et limite des étapes.

<a id="usages-validation"></a>

### Enregistrer, valider et activer sont des actes distincts

**Repère `usages-validation` · Documenté comme livré au 24 octobre.**

Validation humaine exacte et annulation des anciennes exécutions dans le contrat actuel.

Un agent prépare un brouillon ; seule une validation humaine autorise son exécution. Le serveur vérifie l’empreinte de ce que la personne a examiné pour refuser une confirmation devenue périmée.

Calculer l’empreinte SHA-256 de la logique, du mode et des liens ; valider avec une session PIN et cette empreinte.

Après modification de logique, arrêter l’ancienne activation et ses attentes ; une sauvegarde de brouillon n’allume rien.

Pour planning, calcul ou scène, publier séparément le courant validé en montrant les consommateurs concernés ; le brouillon reste inerte.

**Suite et conséquences.** Le cadrage initial des dépendances est désormais décliné dans les composants ; les futures capacités de Sarah ne doivent pas créer un second chemin d’approbation.

**Limites.**

- Le nom et la note ne couvrent pas la logique ; ne pas traiter un texte de provenance comme une autorisation.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:9](<../preuves/code/docs/components/automatismes.md.html#L9>) Règles de validation et de brouillon.
- [docs/components/plannings.md:43](<../preuves/code/docs/components/plannings.md.html#L43>) Versions et publication des dépendances.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:54](<../preuves/code/crates/moli-automation/src/model.rs.html#L54>) Empreinte de logique.
- [crates/moli-runtime/src/dependencies/mod.rs:59](<../preuves/code/crates/moli-runtime/src/dependencies/mod.rs.html#L59>) Définitions exécutables typées présentes.

<a id="usages-execution-concurrence"></a>

### Remplacer, ignorer ou attendre son tour

**Repère `usages-execution-concurrence` · Documenté comme livré au 24 octobre.**

État courant : trois modes ; cible retenue : mode par voie et parallèle explicite avec admission chez le gardien.

Le moteur livré possède restart, single et queued, appliqués à l’automatisme entier. La cible conserve ces modes pour les voies séquentielles et ajoute un parallèle borné explicitement autorisé pour les éléments indépendants.

En restart, un nouveau lancement remplace le précédent ; en single, il est écarté avec un motif visible ; en queued, il attend selon l’ordre gardé de sa voie, avec le niveau de survie annoncé.

Chaque voie désigne sa politique ; les réactions urgentes d’orage ou de sécurité ne partagent pas une attente de confort qui les rendrait invisibles.

Le parallèle reste une concurrence entre exécutions indépendantes ; les branches d’une exécution conservent leur ordre visible et les scènes servent aux cibles simultanées.

**Suite et conséquences.** La critique du 23 octobre conserve les modes séquentiels mais ajoute le principe d’exécutions parallèles bornées et propose le découpage en voies.

**Limites.**

- La file actuelle pleine ignore le déclenchement ; la cible remplace ce comportement par une attente bornée chez le gardien et un support survivant explicitement annoncé.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:65](<../preuves/code/docs/components/automatismes.md.html#L65>) Modes livrés.
- [docs/proposition/critique-workflow.md:859](<../preuves/code/docs/proposition/critique-workflow.md.html#L859>) Exemple tondeuse et cube.
- [docs/proposition/critique-workflow.md:1669](<../preuves/code/docs/proposition/critique-workflow.md.html#L1669>) Décision rapportée sur le parallèle.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:87](<../preuves/code/crates/moli-automation/src/model.rs.html#L87>) Seulement Restart, Single, Queued.
- [crates/moli-automation/src/engine.rs:672](<../preuves/code/crates/moli-automation/src/engine.rs.html#L672>) Arbitrage actuel par automatisme.

<a id="usages-occurrences"></a>

### Un appui est une occurrence, pas un état alterné

**Repère `usages-occurrences` · Documenté comme livré au 24 octobre.**

AUTO-H4 présent ; livraison en direct au plus une fois.

Deux appuis identiques restent deux occurrences distinctes, même s’ils arrivent à la même milliseconde. Une retransmission de la même requête identifiée retrouve son reçu au lieu de produire un nouvel appui.

Publier une identité source/séquence et utiliser when_occurrence, sans faire osciller un booléen artificiel.

Persister la consommation avant le lancement ; ne viser que les lignées actives éligibles au moment de l’événement.

Après arrêt ou perte du bus, signaler l’incertitude sans fabriquer des appuis depuis l’état restauré ; aucun rejeu physique automatique.

**Suite et conséquences.** Le cadrage qui annonçait l’absence de déclencheur d’occurrence décrit une étape antérieure ; le contrat AUTO-H4 détaillé le remplace pour cette primitive.

**Limites.**

- Au plus une fois ne garantit pas qu’un effet physique ait été confirmé ; une interruption peut laisser un résultat inconnu.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:177](<../preuves/code/docs/components/automatismes.md.html#L177>) Boutons, identités, admission et fichiers durables.
- [docs/superpowers/plans/2026-10-20-auto-h4.md:1](<../preuves/code/docs/superpowers/plans/2026-10-20-auto-h4.md.html#L1>) Plan et vérifications historiques du lot.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:166](<../preuves/code/crates/moli-automation/src/model.rs.html#L166>) WhenOccurrence présent.
- [crates/moli-automation/src/engine.rs:143](<../preuves/code/crates/moli-automation/src/engine.rs.html#L143>) Admission des occurrences.

<a id="usages-essai-journal"></a>

### Comprendre un lancement et essayer sans agir

**Repère `usages-essai-journal` · Raccordement partiel.**

Essai à blanc et journal livrés ; validation exhaustive d’une démarche non livrée.

L’essai à blanc parcourt le graphe sans commander, attendre réellement ni appeler le modèle. Il explique un chemin possible, mais ne prouve pas toutes les branches, les échecs d’un service ou la qualité d’une réponse de Sarah.

Lancer le test sur les conditions courantes ; afficher les étapes simulées et les valeurs qui seraient utilisées.

Consulter le flux d’exécution et les 500 résultats gardés ; leurs détails sont tronqués, le dernier texte généré n’est pas un dossier durable.

Le WaitFor simulé suit ok même si la condition est fausse ; la critique veut éprouver aussi timeout, une soirée fictive et les issues humaines.

**Suite et conséquences.** Conserver l’essai sans effet ; ajouter plus tard des jeux d’entrée et des issues simulées explicitement distincts d’un test réel du modèle.

**Limites.**

- Un essai vert sur le chemin heureux ne qualifie ni la reprise ni les branches de refus.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:26](<../preuves/code/docs/components/automatismes.md.html#L26>) Essai sans effet et limites.
- [docs/proposition/critique-workflow.md:1397](<../preuves/code/docs/proposition/critique-workflow.md.html#L1397>) Validation comportementale proposée.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:410](<../preuves/code/crates/moli-automation/src/run.rs.html#L410>) WaitFor simulé vers ok.
- [crates/moli-automation/src/store.rs:13](<../preuves/code/crates/moli-automation/src/store.rs.html#L13>) 500 résultats conservés.
- [crates/moli-automation/src/run.rs:463](<../preuves/code/crates/moli-automation/src/run.rs.html#L463>) Write simulé sans modèle.

<a id="usages-reprise-ha"></a>

### Reprendre les usages de Home Assistant sans double commande

**Repère `usages-reprise-ha` · Raccordement partiel.**

Import en brouillons présent ; équivalence et transfert de propriété restent humains.

L’import traduit des automatismes HA vers des brouillons Moli à relire. Une traduction ne prouve ni que toutes les fonctions sont représentées ni que l’ancien moteur a cessé d’agir.

Exporter en lecture seule ; limiter les dépenses et dédupliquer les entrées avant traduction.

Relire les conditions, attentes et cibles ; conserver chez HA les logiques non représentables et les services dont la dépendance manque.

Lors de la bascule, désactiver l’usage HA avant d’autoriser celui de Moli ; pour revenir, couper et annuler Moli avant de réactiver HA.

**Suite et conséquences.** AUTO-M1/M2 proposent une provenance privée structurée et une comparaison d’équivalence ; l’import actuel conserve encore une partie de la provenance dans une note.

**Limites.**

- Les 86 traductions et 61 sans erreur sont des résultats historiques documentés, pas des tests rejoués pour cette revue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:139](<../preuves/code/docs/components/automatismes.md.html#L139>) Import et mesures historiques attribuées au document.
- [docs/components/moli.md:112](<../preuves/code/docs/components/moli.md.html#L112>) Limites de provenance et déduplication après redémarrage.
- [docs/components/automatismes-primitives.md:277](<../preuves/code/docs/components/automatismes-primitives.md.html#L277>) Reprise utile et propriétaire unique.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/import.rs:1](<../preuves/code/crates/moli-assistant/src/import.rs.html#L1>) Module de traduction actuel ; sa présence ne vaut pas bascule.

## Les briques du temps et des mesures

Vue globale : les aides portent les faits durables, les plannings donnent un contexte temporel et les calculs donnent des valeurs dérivées. Leurs contrats détaillés et leur présence dans le code priment sur les introductions anciennes qui les annoncent encore toutes comme futures.

<a id="usages-minuteur"></a>

### Minuteur durable et expiration récupérable

**Repère `usages-minuteur` · Documenté comme livré au 24 octobre.**

AUTO-H1 représenté et raccordé ; l’en-tête de son document conserve le statut de soumission initial.

Démarrer un minuteur crée une génération ; l’annuler ou le remplacer invalide cette génération. Le restant est calculé sans réécrire le fichier chaque seconde et l’expiration courante peut être livrée après redémarrage sans doubler son admission.

Admettre start avec un entier de 1 à 604800 secondes, ou cancel avec null ; conserver état, échéance UTC, génération et reçu ensemble.

Utiliser le temps monotone pendant la marche ; à la reprise, recalculer le restant depuis l’échéance durable sans rallonger silencieusement la durée initiale.

Figer au départ les destinataires validés et leurs lignées ; persister l’admission avant acquittement ; une nouvelle validation tardive ne reçoit pas l’ancienne expiration.

**Suite et conséquences.** Ce rattrapage explicite complète les occurrences live-only d’AUTO-H4 sans changer leur contrat.

**Limites.**

- Le rattrapage garantit une admission, pas une transaction entre disque et appareil ; 128 minuteurs à 1 Hz peuvent produire un volume important de variations.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/minuteurs.md:16](<../preuves/code/docs/components/minuteurs.md.html#L16>) Modèle, limites et audience figée.
- [docs/components/automatismes.md:247](<../preuves/code/docs/components/automatismes.md.html#L247>) Intégration aux graphes.
- [docs/superpowers/plans/2026-10-21-auto-h1.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-auto-h1.md.html#L1>) Plan et corrections du permis vivant.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/timers.rs:225](<../preuves/code/crates/moli-runtime/src/timers.rs.html#L225>) Commandes du propriétaire durable.
- [crates/moli-runtime/src/timer_hub.rs:198](<../preuves/code/crates/moli-runtime/src/timer_hub.rs.html#L198>) Ordonnanceur et raccordement au hub.

<a id="usages-compteur"></a>

### Compter sans perdre un incrément

**Repère `usages-compteur` · Documenté comme livré au 24 octobre.**

AUTO-H2 présent ; compteur entier et reçus atomiques.

Un compteur incrémente côté serveur selon un pas configuré et revient à son initial par reset. Le client n’effectue jamais une lecture suivie d’une affectation qui pourrait écraser un incrément concurrent.

Sérialiser les opérations après la garde ; contrôler les entiers exacts et les bornes sans clamp implicite.

Écrire valeur et reçu dans le même commit avant confirmation ; un refus de dépassement reste refusé lors d’un réessai ultérieur.

Réutiliser l’identité pour un réessai, une nouvelle séquence pour une nouvelle intention ; retry d’un ancien incrément après reset ne réapplique pas sa valeur historique.

**Suite et conséquences.** Le compteur fournit un fait durable réutilisable pour les usages longs ; il ne remplace pas encore tous les compteurs périodiques AUTO-K2.

**Limites.**

- Sans identité, un appel réessayé est une nouvelle opération ; une sauvegarde ancienne restaure aussi un ancien horizon de déduplication.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/compteurs.md:3](<../preuves/code/docs/components/compteurs.md.html#L3>) Valeur et commandes explicites.
- [docs/components/compteurs.md:26](<../preuves/code/docs/components/compteurs.md.html#L26>) Ordre et réessais.
- [docs/superpowers/plans/2026-10-20-auto-h2.md:1](<../preuves/code/docs/superpowers/plans/2026-10-20-auto-h2.md.html#L1>) Plan du lot.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/counters.rs:233](<../preuves/code/crates/moli-runtime/src/counters.rs.html#L233>) Exécution sérialisée.
- [crates/moli-helpers/src/lib.rs:108](<../preuves/code/crates/moli-helpers/src/lib.rs.html#L108>) Type Counter présent.

<a id="usages-date-heure"></a>

### Une date saisie ne programme pas encore un réveil

**Repère `usages-date-heure` · Documenté comme livré au 24 octobre.**

AUTO-H3 représenté ; échéance dynamique du futur moteur distincte.

Les aides date, time et datetime distinguent une date civile, une heure civile et un instant UTC avec fuseau. Elles valident et mémorisent une valeur ; cette valeur ne déclenche pas seule une action lorsqu’on atteint son heure.

Refuser les dates impossibles et les formes implicites ; datetime impose un fuseau IANA explicite.

Refuser une heure locale sautée ; sur une heure répétée, demander un décalage explicite cohérent puis conserver l’instant canonique UTC.

Écrire la valeur métier avant confirmation, sans la reconstruire depuis le cache ; employer aujourd’hui les déclencheurs de changement explicites, et concevoir séparément le réveil porté par une valeur.

**Suite et conséquences.** La critique propose de ranger les échéances longues dans ces aides, mais reconnaît que le réveil dynamique manque encore.

**Limites.**

- Une nouvelle affectation d’une ancienne valeur peut écraser une plus récente ; ces aides n’ont pas le registre de reçus des opérations compteur/minuteur.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/dates-heures.md:9](<../preuves/code/docs/components/dates-heures.md.html#L9>) Intention et absence de réveil implicite.
- [docs/components/dates-heures.md:45](<../preuves/code/docs/components/dates-heures.md.html#L45>) Saisie et changement d’heure.
- [docs/proposition/critique-workflow.md:1445](<../preuves/code/docs/proposition/critique-workflow.md.html#L1445>) Usage futur des dates pour le temps long.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/temporal.rs:41](<../preuves/code/crates/moli-runtime/src/temporal.rs.html#L41>) Normalisation temporelle présente.
- [crates/moli-helpers/src/lib.rs:103](<../preuves/code/crates/moli-helpers/src/lib.rs.html#L103>) Date, Time et Datetime présents.

<a id="usages-planning"></a>

### Planning hebdomadaire et publication de ses dépendances

**Repère `usages-planning` · Documenté comme livré au 24 octobre.**

AUTO-H5 présent ; ne couvre pas seul une alternance de deux semaines.

Un planning publie active, un booléen en lecture seule calculé dans son fuseau. Il n’envoie aucun ordre ; un graphe humainement validé décide des effets de ses changements.

Définir des intervalles début inclus, fin exclue ; découper les passages à minuit et refuser les chevauchements au-delà de 256 créneaux normalisés.

Préparer le brouillon, montrer les consommateurs et publier l’aperçu exact avec PIN ; en cas de modification concurrente, refuser par conflit.

À la reprise, recalculer le contexte présent sans rejouer les frontières manquées ; les deux occurrences d’une heure répétée suivent le prédicat civil.

**Suite et conséquences.** Le socle brouillon/courant est partagé avec scènes, agrégats et durées ; une alternance de séjour sur deux semaines exige une extension ou une autre source.

**Limites.**

- Une restauration de contexte n’est pas une transition observée ; ne pas en déduire une arrivée ou une commande à rattraper.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/plannings.md:7](<../preuves/code/docs/components/plannings.md.html#L7>) Créneaux, fuseau et ordonnanceur.
- [docs/components/plannings.md:43](<../preuves/code/docs/components/plannings.md.html#L43>) Contrat partagé.
- [docs/proposition/modes.md:400](<../preuves/code/docs/proposition/modes.md.html#L400>) Limite pour les séjours alternés.
- [docs/superpowers/plans/2026-10-21-auto-h5-planning.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-auto-h5-planning.md.html#L1>) Plan d’implémentation.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/dependencies/mod.rs:60](<../preuves/code/crates/moli-runtime/src/dependencies/mod.rs.html#L60>) Schedule parmi les définitions typées.

<a id="usages-agregats"></a>

### Min, max et moyenne sur les seules observations utilisables

**Repère `usages-agregats` · Documenté comme livré au 24 octobre.**

AUTO-K1 présent avec fraîcheur, unités et propagation bornées.

Un agrégat produit une valeur numérique à partir de sources compatibles et suffisamment fraîches. Une liste devenue vide produit une indisponibilité, jamais une mesure inventée égale à zéro.

Valider les sources, leur lisibilité, leur type et leurs unités ; autoriser uniquement les conversions déclarées.

Écarter données absentes, nulles, non finies, hors ligne ou périmées ; un changement d’unité exige une vraie observation nouvelle.

Propager dans un ordre topologique stable en conservant l’âge le plus ancien ; une réception fraîche de même valeur peut rétablir l’usage sans fabriquer state_changed.

**Suite et conséquences.** Ce socle sert aux durées ; les compteurs périodiques et les modèles d’estimation du cadrage restent des lots distincts.

**Limites.**

- La présence d’une valeur calculée ne signifie pas que toutes ses sources participent ; afficher la qualité et la couverture utiles à la décision.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/calculs.md:25](<../preuves/code/docs/components/calculs.md.html#L25>) Données utilisables et unités.
- [docs/components/calculs.md:55](<../preuves/code/docs/components/calculs.md.html#L55>) Âge et reprise.
- [docs/superpowers/plans/2026-10-21-auto-k1-calculs.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-auto-k1-calculs.md.html#L1>) Plan du lot.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/computed_hub.rs:12](<../preuves/code/crates/moli-runtime/src/computed_hub.rs.html#L12>) Initialisation et raccordement.
- [crates/moli-runtime/src/computed/engine.rs:108](<../preuves/code/crates/moli-runtime/src/computed/engine.rs.html#L108>) Propagation bornée.

<a id="usages-duree"></a>

### Mesurer une durée en montrant ce qu’on ignore

**Repère `usages-duree` · Documenté comme livré au 24 octobre.**

AUTO-K3 présent ; bilan durable séparant observé, connu et inconnu.

Une durée calculée compte le temps réellement observé dans un état pendant une fenêtre glissante. Elle distingue zéro mesuré et absence d’observation, et n’attribue pas la durée d’une panne à l’état précédent.

Ouvrir la couverture sur une observation valide puis la fermer sur péremption, perte de lisibilité, indisponibilité ou interruption.

Capturer les transitions sans les fusionner ; checkpoint durable au plus une fois par seconde avant publication du bilan.

À la reprise, conserver l’acquis jusqu’au checkpoint et exiger une observation réelle ; si 256 segments ne suffisent plus, rendre l’ancienne partie inconnue et signaler limited.

**Suite et conséquences.** Remplace une simple soustraction d’horodatages par une mesure avec couverture explicite ; ne constitue pas une reconstitution historique universelle.

**Limites.**

- Un arrêt brutal peut perdre la fin non checkpointée ; le bilan doit conserver sa date et son temps inconnu.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/durees.md:24](<../preuves/code/docs/components/durees.md.html#L24>) Bilan et couverture.
- [docs/components/durees.md:59](<../preuves/code/docs/components/durees.md.html#L59>) Reprise durable.
- [docs/superpowers/plans/2026-10-21-auto-k3-durees.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-auto-k3-durees.md.html#L1>) Plan et bornes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/durations.rs:1](<../preuves/code/crates/moli-runtime/src/durations.rs.html#L1>) Capture indexée et rédacteur de checkpoint.
- [crates/moli-runtime/src/duration_hub.rs:133](<../preuves/code/crates/moli-runtime/src/duration_hub.rs.html#L133>) Checkpoint des durées.

## Démarches : demander, conserver les produits, reprendre

Vue globale : la cible conserve les réflexes déterministes et leurs fiches compactes ; les démarches disposent de produits privés et bornés, gardés par le relais, les segments et les pairs de HA v2. Les sept décisions rapportées dans la critique sont conservées comme provenance ; son journal disque des dossiers est remplacé par les supports survivants et l’instantané périodique, sans base écrite à chaque événement.

<a id="usages-reflexes-demarches"></a>

### Deux usages, un moteur qui reste déterministe

**Repère `usages-reflexes-demarches` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Distinction conceptuelle de la critique ; pas deux moteurs déjà livrés.

Un réflexe lit la maison, attend le temps et donne des ordres. Une démarche attend aussi un modèle, un service ou une personne et doit garder les produits de cette attente.

Classer le graphe lors de la compilation ; un réflexe conserve sa fiche compacte sans dossier supplémentaire.

Adresser les tâches lentes à des répondeurs et traiter leur issue comme un événement ; le moteur ne devient pas un dialogue général.

Garder les calculs continus, collections et médias lourds chez leur module ; ne transférer qu’un résultat borné ou une référence.

**Suite et conséquences.** La critique conserve la mémoire v2 pour les réflexes et l’étend pour les démarches ; elle ne déclare pas cette exécution compilée présente dans main.

**Limites.**

- Les chiffres compacts de la soirée de référence ne qualifient pas les démarches avec services ou personnes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:68](<../preuves/code/docs/proposition/critique-workflow.md.html#L68>) Vocabulaire et séparation.
- [docs/proposition/critique-workflow.md:1182](<../preuves/code/docs/proposition/critique-workflow.md.html#L1182>) Trois sortes d’étapes.
- [docs/proposition/critique-workflow.md:1489](<../preuves/code/docs/proposition/critique-workflow.md.html#L1489>) Frontière du workflow.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:164](<../preuves/code/crates/moli-automation/src/model.rs.html#L164>) Modèle actuel sans types Demander ou fiche.
- [crates/moli-automation/src/run.rs:124](<../preuves/code/crates/moli-automation/src/run.rs.html#L124>) Contexte actuel limité au texte.

<a id="usages-zone-produits"></a>

### Programme, fiche de 64 octets et produits sont trois mémoires distinctes

**Repère `usages-zone-produits` · Cible proposée.**

Zone séparée conservée ; cible harmonisée avec HA v2 : gardien, pairs et instantané périodique, sans journal disque des dossiers.

La fiche compacte dit où en est une exécution ; elle ne porte ni un récapitulatif ni une date extraite. Le dossier privé réside dans la zone de produits lorsqu’il travaille, puis dans la mémoire segmentée du gardien et des pairs lorsqu’il dort.

Conserver le programme partagé et la fiche cible de 64 octets ; identifier le dossier par incarnation du registre, époque, case et génération, sans agrandir cette fiche.

Ranger produits typés, origine, instant et étape dans la zone de travail bornée ; garder corps de courriel, image et document chez leur module détenteur. Les dossiers endormis sortent de cette RAM de travail vers les segments du gardien et des pairs.

Reprendre depuis un pair survivant au rang confirmé, sinon depuis l’instantané périodique selon HA v2 ; aucun dossier ni exécution n’ajoute un journal disque par événement. Le niveau de survie est déclaré : crash du cœur, perte de machine ou panne électrique totale ne sont pas équivalents.

Ne jamais lire le dossier d’un autre workflow ; publier une valeur ou un message de maison pour partager un résultat. Le journal explicatif après clôture appartient à l’historique et ne fait jamais autorité pour la reprise.

**Suite et conséquences.** La critique du 23 octobre proposait une descente au journal du moteur ; la cible finale retient sa séparation des produits mais adopte HA v2 : segments du gardien, pairs survivants et instantané périodique. La fiche compacte des réflexes reste distincte.

**Limites.**

- Un accusé n’est durable que face au support survivant annoncé ; sans pair survivant ni arrêt figé, une panne électrique totale peut perdre ce qui est postérieur au dernier instantané.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:222](<../preuves/code/docs/proposition/critique-workflow.md.html#L222>) Pourquoi la fiche ne peut pas porter les données.
- [docs/proposition/critique-workflow.md:1196](<../preuves/code/docs/proposition/critique-workflow.md.html#L1196>) Dossier et visibilité.
- [docs/proposition/critique-workflow.md:1670](<../preuves/code/docs/proposition/critique-workflow.md.html#L1670>) Décisions rapportées sur la zone et le journal.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:124](<../preuves/code/crates/moli-automation/src/run.rs.html#L124>) Un seul Option<String> dans le contexte actuel.

<a id="usages-produits-types"></a>

### Des produits nommés dont chaque lecture est vérifiable

**Repère `usages-produits-types` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Cases typées et analyse des chemins proposées ; non présentes dans le contexte courant.

Chaque étape lente écrit son produit une seule fois dans une case nommée. La compilation refuse de lire un champ qui n’existe pas sur tous les chemins possibles, ou impose un défaut explicite.

Numéroter les cases et définir genre, taille maximale, origine et instant ; une date, une personne, un choix et un texte restent distincts.

Exiger que tout chemin vers le lecteur passe par l’issue réussie du producteur ; fiche.date ne peut pas être lue après ne sait pas sans repli.

Calculer les derniers lecteurs pour réutiliser les octets ; libérer une case après transfert des données encore nécessaires vers les segments du gardien et des pairs au niveau de survie demandé, sans écriture d’un dossier sur disque par étape.

**Suite et conséquences.** Remplace le dernier {{texte}} unique par des produits adressables ; conserve le graphe sans boucle pour rendre les écritures uniques vérifiables. La reprise repose sur les supports survivants du gardien, pas sur le journal explicatif de clôture.

**Limites.**

- La protection ne tient que si le vérificateur couvre toutes les branches et les défauts ; elle reste à construire et éprouver.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:386](<../preuves/code/docs/proposition/critique-workflow.md.html#L386>) Cases, dominance des lectures et écritures uniques.
- [docs/proposition/critique-workflow.md:596](<../preuves/code/docs/proposition/critique-workflow.md.html#L596>) Dernier lecteur et libération.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:716](<../preuves/code/crates/moli-automation/src/run.rs.html#L716>) Interpolation actuelle du dernier texte.
- [crates/moli-automation/src/check.rs:477](<../preuves/code/crates/moli-automation/src/check.rs.html#L477>) Détection actuelle des cycles.

<a id="usages-bornes-zone"></a>

### Calculer la place au pire avant d’admettre la démarche

**Repère `usages-bornes-zone` · Cible proposée.**

Choix consolidé : zone de produits de 1 Mio, 64 dossiers résidents maximum, 16 Kio cumulés par dossier ; admission simultanée en comptes et octets.

Le compilateur calcule le pic des produits vivants, plutôt que la somme de toutes les sorties. La démarche prend cette place au départ, attend si la zone est pleine et la rend à sa fin.

Calculer le maximum des produits vivants, en comptant les octets UTF-8 et les en-têtes : 2000 caractères peuvent occuper 8000 octets ; deux textes maximaux et les autres produits doivent tenir ensemble dans les 16384 octets du dossier.

Fixer 16 champs par fiche, 64 produits par démarche et 2000 caractères par texte ; refuser un graphe dont le plan dépasse le plafond cumulé et refuser un produit dépassant sa borne, sans troncature silencieuse.

Admettre un dossier seulement si les limites de 1 Mio et 64 résidents le permettent toutes deux, avec son bloc de 16 Kio maximum ; la zone en reste seule propriétaire et réutilise les octets après le dernier lecteur.

À pression mémoire, transférer les dossiers endormis les plus anciens vers la mémoire segmentée du gardien et des pairs, puis libérer leur RAM de travail. Au réveil, remonter uniquement les produits vivants ; l’instantané périodique assure la reprise annoncée hors des mémoires survivantes, sans base ni journal de dossiers par événement.

Appliquer aussi le budget global de 2 Mio à l’ensemble des files : mille causes est un plafond de compte soumis à ce plafond d’octets partagé, pas mille dossiers de 16 Kio supplémentaires. Qualifier le processus avant, pendant et après la rafale.

**Suite et conséquences.** Le principe d’empreinte connue est conservé ; la réservation de tous les workflows à la compilation est écartée. La cible utilise des blocs à propriétaire unique et la mémoire segmentée du gardien pour les attentes, avec libération déterministe de Rust.

**Limites.**

- Le budget de la zone ne couvre pas magiquement toutes les allocations du processus : métadonnées, files et répondeurs conservent leurs budgets propres ; aucune performance mesurée n’est inventée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:525](<../preuves/code/docs/proposition/critique-workflow.md.html#L525>) Calcul de l’empreinte et admission.
- [docs/proposition/critique-workflow.md:627](<../preuves/code/docs/proposition/critique-workflow.md.html#L627>) Propriété Rust et allocateur.
- [docs/proposition/critique-workflow.md:1681](<../preuves/code/docs/proposition/critique-workflow.md.html#L1681>) Bornes historiques non fixées par l’auteur ; paramètres retenus explicitement par cette revue.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/auto.rs:313](<../preuves/code/crates/moli-assistant/src/auto.rs.html#L313>) Limite actuelle en jetons sans mesure de caractères de sortie.

<a id="usages-engagements"></a>

### Écrire l’intention avant un engagement, puis conserver son reçu

**Repère `usages-engagements` · Cible proposée.**

Choix consolidé : file/relais du gardien et accusé du pair survivant avant engagement irréversible ou auprès d’un tiers ; pas de journal disque par engagement.

Un message envoyé ou un rendez-vous créé ne se reprend pas comme une lecture. Le gardien conserve l’intention et son reçu sur les supports survivants annoncés ; les engagements irréversibles ou auprès d’un tiers attendent l’acquittement du pair avant émission.

La clé inclut incarnation et époque à sa création. Un engagement déjà créé conserve sa clé originale opaque après une bascule ou un changement d’incarnation ; une restauration ne lui fabrique jamais une nouvelle clé. Sans preuve suffisante sur un effet antérieur, marquer incertain et solliciter une personne.

Placer produits nécessaires et intention dans les segments et la file du gardien, puis obtenir l’acquittement du pair exigé pour la classe irréversible/tiers. Le reçu annonce précisément ce qui survit ; aucune écriture de dossier ou d’exécution par événement n’est ajoutée.

Sans accusé requis, suspendre cet engagement ou solliciter une personne ; les réflexes locaux, lectures et préparations réversibles continuent selon leur contrat. Un acte auprès d’un tiers requiert également son Oui humain ponctuel.

Après reprise, rendre le reçu existant s’il prouve le traitement. Un renvoi réseau n’est permis que si la non-émission est prouvée, ou si le récepteur reconnaît et déduplique la même clé ; un simple constat de l’état courant ne suffit jamais. Sans preuve, rester non confirmé et demander une nouvelle intention humaine.

La mémoire endormie ne contourne pas l’admission : son stockage segmenté dans le gardien est plafonné à 2 Mio et 128 dossiers, métadonnées comprises. Le dossier garde sa réservation de reprise et son identité ; une incapacité de conservation suspend avant tout accusé à la source.

**Suite et conséquences.** La critique proposait intention et produits sur disque ; la cible finale conserve l’engagement gardé mais adopte le relais, les segments et les pairs de HA v2. L’historique explicatif après clôture reste séparé de la reprise.

**Limites.**

- Le gardien survivant permet de reprendre après crash du cœur ; sans pair ou support résistant annoncé, une panne électrique totale peut perdre les derniers reçus. Aucune garantie exactement une fois globale n’est promise.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:332](<../preuves/code/docs/proposition/critique-workflow.md.html#L332>) L’engagement, pas la durée, déclenche la descente.
- [docs/proposition/critique-workflow.md:1220](<../preuves/code/docs/proposition/critique-workflow.md.html#L1220>) Table de reprise par répondeur.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/store.rs:113](<../preuves/code/crates/moli-automation/src/store.rs.html#L113>) Journal actuel des exécutions terminées.
- [crates/moli-automation/src/run.rs:259](<../preuves/code/crates/moli-automation/src/run.rs.html#L259>) Écriture du résultat à la fin du run.

<a id="usages-ponts"></a>

### Un module de chaque côté d’un lien qui peut couper

**Repère `usages-ponts` · Cible proposée.**

Principe des deux modules rapporté décidé ; résolution de revue : accusé pair obligatoire pour la classe irréversible/tiers.

L’émetteur garde une demande ou une réponse jusqu’à son accusé, et le récepteur reconnaît une clé déjà vue. Cette règle vise aussi bien Sarah sur une autre machine qu’une réponse humaine venant d’un téléphone.

Côté maison, les segments et la file/relais du gardien portent les demandes sans issue et leurs clés ; les pairs recopient le même état critique ordonné, sans second journal disque des exécutions.

Côté répondeur ou application, garder la même réponse jusqu’à l’accusé et reconnaître une demande déjà traitée. Le téléphone ne perd pas son Oui pendant une coupure et Sarah ne refait pas une réponse encore conservée.

Un engagement irréversible ou auprès d’un tiers attend l’accusé pair ; sans lui, il reste suspendu ou revient à une personne. Une lecture tardive est écartée après sa fenêtre ; une réussite tardive d’engagement est conservée et signalée, jamais présentée comme pas fait.

Pour un service externe, reprendre la même clé incluant incarnation et époque. Ne renvoyer que si la non-émission est prouvée ou si le récepteur garantit la déduplication de cette clé ; une lecture de l’état ne transforme pas une émission ambiguë en autorisation de réessai.

**Suite et conséquences.** Le contrat garde-jusqu’à-accusé est appliqué aux deux bouts avec les supports de HA v2. Le journal du moteur proposé dans la critique est remplacé pour la cible ; le journal d’explication reste un domaine historique distinct.

**Limites.**

- Sans preuve de non-émission ni clé dédupliquée par le récepteur, une intervention humaine est nécessaire ; aucune lecture de l’état ne remplace cette preuve et aucune transaction exactement une fois globale n’est annoncée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:689](<../preuves/code/docs/proposition/critique-workflow.md.html#L689>) Ponts, accusés et service externe.
- [docs/proposition/critique-workflow.md:1671](<../preuves/code/docs/proposition/critique-workflow.md.html#L1671>) Principe décidé.
- [docs/proposition/critique-workflow.md:1694](<../preuves/code/docs/proposition/critique-workflow.md.html#L1694>) Arbitrage historique sur l’accusé de secours, résolu dans la cible de revue.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:463](<../preuves/code/crates/moli-automation/src/run.rs.html#L463>) L’appel actuel du writer est direct, limité à 60 secondes.

<a id="usages-parallele"></a>

### Parallèle borné pour des exécutions indépendantes

**Repère `usages-parallele` · Cible proposée.**

Choix consolidé : parallèle explicite, dix maximum par workflow par défaut, 64 dossiers résidents sous 1 Mio ; jusqu’à 1000 causes sous 2 Mio de files partagés.

Une rafale de courriels doit pouvoir lancer plusieurs démarches sans abandonner la précédente ni ignorer la suivante. Chaque exécution admise obtient sa fiche et son dossier ; les autres attendent chez le gardien avec une survie au crash du cœur annoncée, sans garantie électrique implicite.

Refuser le parallèle par défaut ; l’autoriser seulement pour des exécutions indépendantes par élément. Dix est le plafond par workflow par défaut ; 64 dossiers résidents, 1 Mio de produits et 16 Kio par dossier s’appliquent simultanément, avec les quotas de répondeur.

Au-delà de l’admission active, garder jusqu’à 1000 causes opaques dans l’ordre chez le gardien, sous le budget global de 2 Mio partagé par les différentes files. À la première limite atteinte, la source conserve la suite jusqu’à accusé et la saturation est visible.

La file survit au crash du cœur par le gardien et les copies reçues ; elle n’est pas durable face à une panne électrique totale sans pair survivant ou instantané couvrant ces causes. Les dossiers endormis vivent dans les segments du gardien/pairs, pas dans une base écrite à chaque événement.

Refuser le parallèle pour mode de maison et plancher de sécurité ; pour appareils ordinaires partagés, les couches ordonnent les raisons et les permis contrôlent l’envoi. Sarah sert l’urgent avant le fond et respecte ses quotas ; parallèle ne signifie pas capacité du modèle augmentée.

**Suite et conséquences.** Le principe décidé est conservé avec des plafonds explicites et simultanés. La cible remplace la perte au-delà de dix par une file gardée et un retour de pression vers la source, sous le contrat de panne de HA v2.

**Limites.**

- Mille causes n’autorise ni mille dossiers résidents ni une file supplémentaire hors budget. Un reçu ne promet jamais davantage que les supports qui ont effectivement confirmé sa copie.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:564](<../preuves/code/docs/proposition/critique-workflow.md.html#L564>) Rafales et contraintes du parallèle.
- [docs/proposition/critique-workflow.md:1674](<../preuves/code/docs/proposition/critique-workflow.md.html#L1674>) Décision rapportée.
- [docs/proposition/critique-workflow.md:1697](<../preuves/code/docs/proposition/critique-workflow.md.html#L1697>) Paramètres ouverts dans la source, fixés dans la cible consolidée avec budgets globaux.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:87](<../preuves/code/crates/moli-automation/src/model.rs.html#L87>) Absence de mode Parallel actuel.
- [crates/moli-automation/src/engine.rs:690](<../preuves/code/crates/moli-automation/src/engine.rs.html#L690>) File actuelle plafonnée à dix.
