# Ce que l’assistant comprend et ce que le moteur autorise

L’assistant vous aide à comprendre la maison, rédiger et préparer des automatismes. La cible lui confie aussi certains choix bornés, uniquement dans le contrat d’un workflow validé.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

La conversation existante utilise des outils sous la garde : une phrase du modèle ne crée aucun droit supplémentaire. Les réflexes restent entièrement déterministes. Dans une démarche projetée, Sarah peut choisir une branche ou une valeur parmi celles prévues ; le moteur valide la structure, les bornes et les capacités avant toute émission.

Les entrées nécessaires sont déclarées : météo, agenda ou consommation ne se déduisent pas d’une valeur sans rapport. Un texte extérieur conserve sa provenance et ne devient pas une instruction privilégiée. Le dossier de démarche hérite de l’audience des données lues ; il reste distinct de la mémoire personnelle de conversation. Images et localisation précise restent hors du modèle de conversation.

## Fonctionnement

Le moteur rassemble les données autorisées et signale les manques. Sarah produit soit un texte pour vous, soit une fiche structurée attendue par le programme. Le moteur refuse une réponse hors schéma et prend le repli prévu ; une confiance déclarée par le modèle ne remplace pas une validation.

Si une décision humaine est nécessaire, la démarche pose une question dont la portée et l’expiration sont explicites. La réponse ne libère pas une action devenue périmée. Les plafonds d’appels et l’évaluation des modèles appartiennent à la cible de contrôle, pas à une garantie actuelle de justesse.

## Parcours

1. Rassembler les entrées autorisées
2. Demander un produit ou un choix borné
3. Valider le résultat et son origine
4. Appliquer la branche ou le repli prévu

## Exemple

Sarah reçoit les données autorisées de la journée et rédige. Si une source manque, le résumé l’indique ; il n’invente ni consommation ni rendez-vous et n’envoie rien à un tiers sans l’accord requis.

## Assistant, personnes et confiance

Vue globale : Moli converse et prépare des brouillons sous la garde. La cible retenue autorise une décision bornée de Sarah seulement si le workflow validé la lui confie explicitement, avec un plancher compilé ; elle distingue ce contrat proposé des fonctions réellement présentes.

<a id="usages-conversation"></a>

### La conversation explique et commande sous la garde

**Repère `usages-conversation` · Documenté comme livré au 24 octobre.**

Assistant actuel présent ; accès aux secrets, images caméra et localisation précise filtrés.

Moli répond par texte ou voix, choisit des cartes et peut demander une commande sous Origin::Assistant. Une commande retenue reste à autoriser par une personne ; une phrase du modèle ne crée pas un droit.

Construire un inventaire adapté, présenter les outils autorisés et borner le nombre de tours et d’appels payants.

Lire les faits par les outils d’inventaire, énergie et historique avant d’affirmer ce qui s’est passé ; créer les automatismes comme brouillons.

Retirer latitude, longitude, précision et Wi-Fi de l’inventaire du modèle ; la zone et home peuvent rester visibles, sans donner une position au mètre près.

**Suite et conséquences.** La conversation actuelle reste distincte d’un moteur qui déléguerait un choix à Sarah dans un workflow validé.

**Limites.**

- Un inventaire filtré n’est pas encore une mémoire personnelle avec audiences privées ; les responsabilités doivent rester explicites.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/moli.md:3](<../preuves/code/docs/components/moli.md.html#L3>) Rôle et confidentialité.
- [docs/components/moli.md:36](<../preuves/code/docs/components/moli.md.html#L36>) Tour et outils.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/house.rs:236](<../preuves/code/crates/moli-assistant/src/house.rs.html#L236>) Filtre des points privés.
- [crates/moli-runtime/src/guard.rs:133](<../preuves/code/crates/moli-runtime/src/guard.rs.html#L133>) Assistant ne bénéficie pas du passage automatique des origines validées.

<a id="usages-ecrire-remplir"></a>

### Écrire pour des humains ou remplir une fiche

**Repère `usages-ecrire-remplir` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Write présent ; Sarah remplit + Selon est une proposition de la seconde version.

Le code actuel sait générer le dernier texte d’un automatisme. La cible sépare ce texte destiné à des humains d’une fiche structurée dont le moteur valide les champs avant un aiguillage déterministe.

Sarah écrit produit un texte borné pour Prévenir, jamais un texte libre interprété comme une consigne d’appareil.

Sarah remplit produit choix autorisé, nombre borné avec unité, date, personne et raison courte ; ne sait pas reste une issue légitime.

Un Selon déterministe choisit la suite depuis les champs ; la brique visuelle Sarah choisit peut réunir les deux sans les confondre dans le modèle.

**Suite et conséquences.** Remplace la Décision de Sarah qui mélange règles fixes, modèle et confirmation ; le nœud actuel Write ne suffit pas à réaliser cette cible.

**Limites.**

- La qualité d’une fiche ne se déduit pas de la confiance déclarée du modèle ; chaque champ et chaque issue doivent être vérifiés.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/moli.md:123](<../preuves/code/docs/components/moli.md.html#L123>) Texte actuel et arrêt sur échec.
- [docs/proposition/critique-workflow.md:1293](<../preuves/code/docs/proposition/critique-workflow.md.html#L1293>) Deux gestes et aiguillage.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:251](<../preuves/code/crates/moli-automation/src/model.rs.html#L251>) Write ne porte actuellement qu’un prompt.
- [crates/moli-automation/src/run.rs:463](<../preuves/code/crates/moli-automation/src/run.rs.html#L463>) Exécution actuelle du writer.

<a id="usages-entrees-declarees"></a>

### Donner à Sarah les données demandées et montrer les manques

**Repère `usages-entrees-declarees` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Entrées déclarées proposées ; compose actuel reçoit encore l’inventaire global filtré.

Un récapitulatif demandant agenda, météo de demain et consommation du jour ne peut pas les inventer depuis la puissance instantanée. La cible rassemble explicitement les entrées nécessaires avant l’appel et rend les données manquantes visibles.

Déclarer sur chaque étape les faits qu’elle lit ; confier aux modules agenda, historique ou école la lecture spécialisée.

Transmettre uniquement ces champs et références autorisées ; garder le contenu externe non fiable et sa provenance jusqu’au résultat.

Prévoir un repli déterministe obligatoire pour le texte et les branches erreur, trop long ou ne sait pas pour une fiche.

**Suite et conséquences.** Corrige le compose actuel qui envoie date, puissance et inventaire ; le récap des échanges livré ne devient pas pour autant le récap général de la maison imaginé par la critique.

**Limites.**

- La doc ICS exclut volontairement les titres et participants ; il faut une autre lecture autorisée pour résumer un agenda personnel.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:770](<../preuves/code/docs/proposition/critique-workflow.md.html#L770>) Cas du récap et informations manquantes.
- [docs/proposition/critique-workflow.md:1298](<../preuves/code/docs/proposition/critique-workflow.md.html#L1298>) Entrées et repli.
- [docs/proposition/critique-workflow.md:1617](<../preuves/code/docs/proposition/critique-workflow.md.html#L1617>) Correction proposée dans le moteur actuel.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/auto.rs:293](<../preuves/code/crates/moli-assistant/src/auto.rs.html#L293>) Construction réelle du prompt de compose.
- [crates/moli-assistant/src/recap.rs:32](<../preuves/code/crates/moli-assistant/src/recap.rs.html#L32>) Récap actuel fondé sur les échanges.

<a id="usages-origine-capacites"></a>

### Origine des produits et autonomie par capacité

**Repère `usages-origine-capacites` · Cible proposée.**

Cible consolidée : choix Sarah explicitement confié par un workflow validé, capacité réglée et plancher compilé non abaissable.

La seconde version rapporte que Sarah peut choisir seule dans un workflow qui lui confie la décision. Elle propose de conserver un plancher de sécurité et de faire suivre l’origine des données jusque dans les actions, au lieu de compter sur le modèle pour résister au texte externe.

Un workflow validé déclare explicitement le choix confié à Sarah, les branches autorisées, entrées, bornes et capacité ; sans cette déclaration, le modèle ne décide pas d’un appareil. Les réflexes restent entièrement déterministes.

Cumuler Validé, Maison, Estimé, Service, Personne, Sarah et Dehors jusque dans les conditions et commandes dérivées ; vérifier ce graphe à la compilation et transmettre l’origine à la garde avant émission.

La famille règle une capacité sur seule, me proposer ou jamais ; si le choix lit le dehors, le défaut est me proposer. Un Oui cette fois ne change jamais ce réglage ; Oui toujours modifie explicitement la capacité avec son autorisation requise.

Le plancher est obligatoire : une origine Sarah/Dehors/Estimé ne suffit jamais à ouvrir ou déverrouiller ; une pièce protégée attend sa personne ; désarmer exige son code ; chaque acte auprès d’un tiers attend un Oui humain ponctuel et le gardien pair.

**Suite et conséquences.** La revue conserve la décision rapportée du 23 octobre et résout le conflit rédactionnel par une cible explicite : jamais de commande libre rédigée par le modèle. Les règles du dépôt et le code courant restent les preuves de l’état livré, à faire évoluer avec ce socle.

**Limites.**

- Le contrat retenu est une cible de la revue, pas une fonction déjà raccordée ni une modification effective des règles d’exécution actuelles.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:1240](<../preuves/code/docs/proposition/critique-workflow.md.html#L1240>) Origines et plancher.
- [docs/proposition/critique-workflow.md:1665](<../preuves/code/docs/proposition/critique-workflow.md.html#L1665>) Décisions rapportées.
- [docs/proposition/critique-workflow.md:1682](<../preuves/code/docs/proposition/critique-workflow.md.html#L1682>) Réécriture encore ouverte.
- [docs/components/automatismes.md:23](<../preuves/code/docs/components/automatismes.md.html#L23>) Règle actuelle en vigueur.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/guard.rs:133](<../preuves/code/crates/moli-runtime/src/guard.rs.html#L133>) Automation passe actuellement sans masque Sarah/Dehors.
- [crates/moli-automation/src/model.rs:164](<../preuves/code/crates/moli-automation/src/model.rs.html#L164>) Pas de produits à masque d’origine dans les étapes actuelles.

<a id="usages-demander"></a>

### Une question humaine avec délai, défaut et revérification

**Repère `usages-demander` · Cible proposée.**

Choix consolidé : question gardée et copiée selon le support de survie annoncé, rôle authentifié, délai et défaut obligatoires ; revalidation avant effet.

Une personne devient un répondeur auquel la démarche pose une question structurée. La réponse précise sa portée et n’applique pas aveuglément une décision devenue périmée pendant l’attente.

Choisir le rôle ou la personne concernée, les réponses autorisées, un délai et un défaut ; le gardien et le module de messages gardent question et réponse jusqu’aux accusés exigés, sans journal disque de dossier par étape.

Au Oui, relire les préconditions et la validité de la personne ; appliquer seulement si l’action reste utile et changerait l’état. Un nouveau déclenchement met à jour la question équivalente au lieu d’en créer une rafale.

Distinguer Oui cette fois de Oui toujours ; le second modifie la capacité selon ses droits, sans abaisser le plancher. Pour un tiers, chaque engagement requiert toujours sa réponse ponctuelle et le pair ; une réponse non couverte par un support survivant ne reçoit aucune promesse de durabilité supplémentaire.

**Suite et conséquences.** Remplace la case tu confirmes d’un nœud de décision par une vraie étape ; une demande retenue de la garde ne possède pas automatiquement tout ce contrat métier.

**Limites.**

- Refus, silence, réponse tardive et compte retiré doivent tous avoir une suite ; une attente sans défaut reproduirait le problème des tablettes bloquées.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:1325](<../preuves/code/docs/proposition/critique-workflow.md.html#L1325>) Contrat de Demander.
- [docs/proposition/critique-workflow.md:1689](<../preuves/code/docs/proposition/critique-workflow.md.html#L1689>) Réglage de capacité encore ouvert.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:164](<../preuves/code/crates/moli-automation/src/model.rs.html#L164>) Aucune variante Demander actuelle.

<a id="usages-validation-modeles"></a>

### Mesurer la qualité et borner le coût

**Repère `usages-validation-modeles` · Cible proposée.**

Choix consolidé : jeux étiquetés, modèle dans l’empreinte, À revoir en cas de régression ; cinquante appels par jour et automatisme par défaut.

Un seuil de confiance auto déclaré ne mesure pas la justesse. La critique propose un jeu d’exemples étiquetés, un suivi des modèles utilisés et des plafonds d’appels ou de dépenses qui déclenchent un repli visible.

Mesurer accord, abstention et erreurs sur un jeu d’entrées étiquetées, avec le vrai modèle ; conserver séparément une soirée fictive qui couvre refus, lenteur et silence humain. La confiance déclarée reste une information, jamais un garde-fou.

Inclure moteur, modèle et version de consigne système dans l’empreinte exécutable ; rejouer les exemples à un changement. Sur régression, suspendre les choix du modèle et marquer À revoir ; sinon publier la nouvelle configuration avec la validation humaine prévue et inscrire les résultats au journal.

Fixer cinquante appels par jour et par automatisme par défaut, sous un plafond mensuel de foyer explicitement réglé. Au-delà, prendre le repli déterministe et envoyer un avis unique ; les appels déjà en vol restent suivis.

Au-delà de vingt lancements par minute, fusionner les états coalescibles et ralentir ; conserver les occurrences en file bornée plutôt que les fusionner. Si la surcharge dure dix minutes, couper la voie concernée et le signaler ; la sécurité dédiée conserve son chemin propre.

**Suite et conséquences.** La cible remplace le pourcentage auto déclaré et l’arrêt brutal actuel par une mesure observable et une limitation progressive ; elle ne prétend pas ces mécanismes déjà présents.

**Limites.**

- Les plafonds choisis sont des limites de fonctionnement à qualifier, pas des chiffres de performance ; les courriels indépendants ne doivent pas être fusionnés comme des états.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:1397](<../preuves/code/docs/proposition/critique-workflow.md.html#L1397>) Essais et empreinte du modèle.
- [docs/proposition/critique-workflow.md:1417](<../preuves/code/docs/proposition/critique-workflow.md.html#L1417>) Budgets, repli et journal.
- [docs/proposition/critique-workflow.md:1684](<../preuves/code/docs/proposition/critique-workflow.md.html#L1684>) Modèle et budget encore à trancher.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/model.rs:54](<../preuves/code/crates/moli-automation/src/model.rs.html#L54>) Empreinte actuelle sans configuration du writer.
- [crates/moli-automation/src/engine.rs:561](<../preuves/code/crates/moli-automation/src/engine.rs.html#L561>) Désactivation au seuil actuel.

<a id="usages-memoire-proactivite"></a>

### Mémoire de personne, boîte de la maison et proactivité mesurée

**Repère `usages-memoire-proactivite` · Cible proposée.**

Choix consolidé : dossiers privés, visibilité héritée, boîte par audience ; trente jours après clôture puis codes seuls.

La mémoire d’une personne et le dossier d’une démarche répondent à des besoins différents. La critique propose que les dossiers héritent de la visibilité des données lues et que les messages différés passent par une boîte de la maison plutôt que par un partage entre dossiers.

Garder le dossier privé à son exécution ; sa visibilité est l’intersection des audiences des données lues. Une personne non autorisée voit seulement l’existence et un résultat neutre, pas le contenu sensible.

Publier entre workflows seulement une donnée de maison ou un message de boîte avec audience et urgence : urgent, important ou plus tard. Canal et heures calmes appartiennent à la maison ; aucune relance sans borne ne découle du silence.

Le récap lit cette boîte et les entrées déclarées. Après clôture, transférer le dossier explicatif dans le domaine historique pour trente jours, puis les seuls codes d’issue, origine et taille ; ce journal historique ne commande jamais la reprise d’une exécution.

Ne conserver dans le dossier ni corps de courriel, ni image, ni document : seulement références et produits nécessaires. Pendant l’activité ou l’attente, les supports de vérité sont les segments du gardien, les pairs confirmés et l’instantané périodique selon le niveau de survie annoncé.

**Suite et conséquences.** La revue fixe une rétention explicite et la boîte comme propriétaire des messages différés ; le récap actuel des échanges de Moli demeure une fonction existante distincte.

**Limites.**

- La purge et l’audience héritée doivent être vérifiées dans le stockage et toutes les surfaces ; aucune durée historique citée n’est assimilée à une mise en œuvre déjà accomplie.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:1094](<../preuves/code/docs/proposition/critique-workflow.md.html#L1094>) Boîte et récap proposés.
- [docs/proposition/critique-workflow.md:1213](<../preuves/code/docs/proposition/critique-workflow.md.html#L1213>) Durée de vie et visibilité.
- [docs/proposition/critique-workflow.md:1689](<../preuves/code/docs/proposition/critique-workflow.md.html#L1689>) Rétention à décider.
- [docs/proposition/haute-disponibilite-v2.md:72](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L72>) Cible HA v2 : état critique en mémoire, pairs survivants et instantané ; remplace le journal disque des exécutions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-assistant/src/lib.rs:188](<../preuves/code/crates/moli-assistant/src/lib.rs.html#L188>) Le modèle reçoit les messages de conversation ; pas de mémoire native présumée.
- [crates/moli-assistant/src/recap.rs:32](<../preuves/code/crates/moli-assistant/src/recap.rs.html#L32>) Composition du récap des échanges.
