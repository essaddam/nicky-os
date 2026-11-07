# Étude : approfondissement binary v1

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

Un booléen dit quelle proposition est vraie. Il ne dit, à lui seul, ni ce que cette proposition signifie, ni si elle est fraîche, ni si on peut la commander.

Complément fondé sur le code du dépôt. Les exemples sont des contrats de pilotes, sans observation d’une maison réelle. Les propositions ci-dessous ne modifient aucune polarité existante.

### 1. Le contrat actuel, précisément

`Kind::Binary` accepte uniquement `Value::Bool(true/false)` dans `validate`. Les nombres 0/1, les chaînes ON/OFF et `Null` ne sont pas des commandes binaires valides. La conversion du protocole appartient au pilote. Les états observés peuvent toutefois porter `Null` : domaine des commandes et qualité des observations sont deux sujets distincts.

`PointSpec` ajoute accès et sémantique, mais ne décrit pas explicitement le sens de true/false, la fraîcheur ni les opérations autorisées au-delà de read/write. `Binary` utilise normalement le cache d’état ; il n’est classé ni comme opération ni comme occurrence par les méthodes de `Kind`. À l’inverse, `Schedule` est aussi projeté en booléen, mais reste possédé par son moteur et exclu du cache périodique.

Sources : [`spec.rs`](../../../engine/moli-core/src/spec.rs) et [`value.rs`](../../../engine/moli-core/src/value.rs).

### 2. Les familles binaires à distinguer

| Famille | Proposition portée par true | False signifie | Commande et stockage |
| --- | --- | --- | --- |
| Alimentation / marche | La fonction est déclarée en marche | Elle est déclarée arrêtée | Souvent R/W ; transitions. Ne prouve pas une consommation électrique ni un fonctionnement physique. |
| Contact | Le contact est fermé, dans les contrats Hue et Nuki examinés | Le contact est ouvert | Lecture ; durée fermé/ouvert. Fermé ne prouve pas verrouillé. |
| Occupation / présence | La source signale une présence ou un mouvement selon son contrat | La source n’en signale pas | Lecture ; expiration propre à la source. Absence de mouvement ne prouve pas absence humaine. |
| Fuite / fumée / sabotage | Le signal d’alerte est actif | Le signal est inactif | Lecture ; transitions et durée d’alerte. Ne pas assimiler un capteur muet à une alerte inactive. |
| Batterie faible | Le seuil fournisseur est signalé | Le seuil fournisseur n’est pas signalé | Lecture ; conserver séparément le pourcentage. Aucun seuil universel à inventer. |
| Verrouillage | Le verrou est déclaré verrouillé | Il n’est pas déclaré verrouillé dans les états couverts | R/W ; garder l’état métier détaillé. Chez Nuki, mouvement ou blocage peuvent projeter false : ce n’est pas une preuve de porte ouverte. |
| Configuration | Une fonction est activée : détection, sourdine, option… | La fonction est désactivée | Accès selon pilote ; ne pas confondre activation de détection et détection actuelle. |
| Diagnostic | Un prédicat technique nommé est vrai : en charge, connecté… | Le prédicat est faux | Lecture ou réglage explicitement décrit. La disponibilité reste un signal indépendant. |
| Aide virtuelle | La valeur humaine ou calculée est vraie | Elle est fausse | Propriétaire déclaré : aide, planning, calcul. Ne pas inventer un appareil physique derrière cette valeur. |
| Action déguisée en booléen | Une intention déclenche l’action | Peut être refusé, et non une action inverse | Exemple Nuki unlatch : write-only, true seulement. À décrire comme invocation explicite dans le modèle cible. |

### 3. Ce que font réellement les adaptateurs examinés

| Source | Comportement constaté | Conséquence pour la consolidation |
| --- | --- | --- |
| Zigbee2MQTT | Le catalogue conserve value_on/value_off ; ces deux valeurs deviennent true/false au décodage et sont réémises à l’encodage. Une autre valeur passe par Value::from_json. | Le booléen reflète la polarité de l’exposition fournisseur. Une valeur inattendue peut donc rester texte/nombre : vérifier le chemin de publication avant de conclure qu’elle est rejetée. Prévoir une politique explicite d’invalidité. |
| Profils HTTP | Map explicite puis conversion binaire ; bool JSON et chaînes 1/true/on/ON ou 0/false/off/OFF reconnues. Les autres cas suivent le traitement de valeur invalide du profil. | Centraliser la description du codec, sans étendre implicitement les valeurs admises. L’absence de champ et missing=keep/null sont distinctes de false. |
| Hue contact | Lorsqu’un état texte contact_report.state est reçu, le code produit state == "contact". | Tout autre texte produit false dans ce chemin. Une extension fournisseur inconnue risquerait donc d’être interprétée comme ouvert : point de revue à vérifier sur fixtures, sans affirmer un incident réel. |
| Nuki door | État 2 → true (fermé), 3 → false (ouvert), autre → Null ; capteur désactivé non publié comme contact actif. | Exemple de table de vérité explicite qui préserve l’inconnu. Une absence de capacité ne vaut pas une mesure false. |
| Nuki locked | État 1 → true ; états 2 à 7 → false ; autre → Null. Un point enum state conserve les détails. | Le booléen est une projection d’un état plus riche. Garder cet enum pour expliquer mouvement et blocage. |
| Nuki unlatch | Binary write-only, sémantique Lock ; true accepté, false refusé par le pilote. | Le validateur générique Binary accepte pourtant les deux booléens : l’admission générique ne décrit pas tout le domaine d’action du pilote. Ajouter un contrat d’opération restreint, sans relâcher la garde. |
| Frigate | Le constructeur utilise Semantic::infer(key, None) ; motion est un Binary en lecture. | Une forme binaire ne suffit pas à classer les autres clés du pilote : inventorier les inférences et leurs exceptions plutôt que supposer une sémantique commune. |

Sources : [codec Z2M](../../../plugins/z2m/src/catalog.rs), [profils et conversion](../../../modules/profiles/moli-profile/src/profile.rs), [modèle Hue](../../../plugins/hue/src/model.rs), [modèle Nuki](../../../plugins/nuki/src/model.rs), [Frigate](../../../plugins/frigate/src/lib.rs).

### 4. Le catalogue binaire proposé

Méthode : séparer les dimensions, puis choisir le descripteur minimal qui couvre les cas observés. Conserver un seul scalaire booléen, enrichi par des métadonnées ; éviter un nouveau type Rust pour chaque capteur.

```text
BinaryDescriptor — proposition, non livré
  predicate       : contact_closed | motion_detected | locked | enabled | …
  true_label_key  : clé de traduction du sens vrai
  false_label_key : clé de traduction du sens faux
  role            : observation | configuration | projection
  source_mapping  : valeurs natives exactes ↔ booléen
  invalid_policy  : observation inconnue + diagnostic borné
  freshness       : observation datée + politique propre à la source
  operations      : aucune | assign_bool | invoke_action
  history         : transitions + couverture + ancre
  safety          : contrat existant conservé séparément
```

Les noms de prédicats sont proposés ; ils ne constituent pas un enum existant. `Contact` peut rester une famille d’affichage, mais le prédicat explicite doit dire « fermé » ou « ouvert ». Les libellés traduits ne déterminent jamais la polarité. La transformation d’une polarité existante exige une nouvelle version, avec adaptation des automatismes et interprétation de l’historique ; aucun retournement en place.

Pour `unlatch`, la cible proposée est une opération nommée, sans état retenu. L’ancienne écriture true reste un adaptateur de compatibilité jusqu’à migration des clients. Un faux état « porte ouverte » ne doit jamais être publié en réponse à cette intention.

### 5. Inconnu, périmé et hors ligne ne sont pas des états faux

Le domaine logique reste {true, false}. La connaissance de la valeur est une dimension séparée : inconnu (pas de mesure valide), périmé (dernière observation trop ancienne), hors ligne (disponibilité de l’appareil). Une ancienne valeur true peut rester consultable comme dernière observation datée sans être considérée vraie maintenant. Une remise en ligne seule ne renouvelle pas une observation.

À l’écriture, null doit rester refusé pour une affectation binaire ; à la lecture, une donnée invalide ne doit devenir ni false ni un maintien frais silencieux. Les sources événementielles, les capteurs endormis et les sources interrogées périodiquement nécessitent des politiques de fraîcheur différentes, déclarées et bornées.

Le moteur de durées possède déjà ces distinctions : fermeture de couverture sur invalidité/hors ligne, péremption, reprise sans temps inventé, nouvelle observation requise. Une observation égale renouvelle la fraîcheur sans créer une nouvelle transition. La consolidation doit réutiliser ce contrat plutôt qu’en créer un concurrent. Source : [durées et couverture](../reference/durees.md).

### 6. Commandes : affecter, basculer, invoquer

- **Affecter true/false :** seulement si les deux intentions sont admises ; attendre le retour observé pour confirmer l’état physique. Un acquittement de transport n’est pas une observation.

- **Basculer :** exige un état valide et un contrat explicite ; non idempotent. Ne pas rejouer après timeout ou reconnexion. Un verrou doit garder son traitement de sûreté conservateur.

- **Invoquer :** ouvrir une gâche, appuyer, déclencher. Deux intentions identiques sont distinctes ; reçu et corrélation remplacent une valeur retenue artificielle.

- **Groupes :** true/false ne décrit pas un ensemble dont les membres sont mixtes ou inconnus. Conserver une projection explicite (tous, au moins un…) et les protections de chaque membre.

Ne jamais déduire une permission de `Binary`, du nom « on » ou d’un libellé. Conserver accès, origine, garde, portée des membres et permis vivant. Pour `Lock`, le contrat existant considère true sur un point lisible comme verrouillage ; une ouverture write-only reste sensible. Source : [PointSpec::opens](../../../engine/moli-core/src/spec.rs) et [garde](../reference/coeur.md).

### 7. Stockage efficace : conserver le temps connu, pas seulement les bits

La priorité est d’éviter les écritures répétitives sans perdre la fraîcheur. Stocker les transitions logiques et les changements de qualité, avec l’ancre précédente nécessaire à une fenêtre. Les renouvellements d’observation identique doivent nourrir la couverture selon le contrat du moteur ; les éliminer partout rendrait une durée fausse. Ne pas inventer de heartbeat disque à chaque seconde.

```text
Exemple synthétique sur une fenêtre de 10 minutes
00:00  true, observation valide
00:02  false, observation valide
00:05  hors ligne → couverture inconnue
00:08  true, nouvelle observation valide
00:10  fin de fenêtre

Temps vrai    = 4 min ; temps faux = 3 min ; inconnu = 3 min
Couverture    = 7 / 10 = 70 %
Part du vrai parmi le connu = 4 / 7 ≈ 57,1 %
Part du vrai sur la fenêtre = 4 / 10 = 40 %
```

Hypothèse de cet exemple : fraîcheur suffisante jusqu’à chaque transition ou invalidation. Afficher le dénominateur ; 40 % et 57,1 % répondent à deux questions différentes. Un résumé conserve au minimum durées vraie/fausse/inconnue et bornes de fenêtre ; le comptage des fronts n’est pas le comptage d’occurrences d’un bouton.

Dans le schéma SQLite historique, bool est déjà codé par kind=b et num=0/1. Un bitset n’est donc pas une économie démontrée : identités, index, horodatages et journal peuvent dominer. Garder la chaîne D13, tester les types booléens et encodages du stockage retenu avec leurs coûts réels. La compaction doit préserver les trous, l’ancre, la version de polarité et les données nécessaires aux résumés.

### 8. Choix et expériences proposés

| Option | Couverture des cas / 5 | Migration / 5 | Sobriété / 5 | Choix |
| --- | --- | --- | --- | --- |
| Bool nu + conventions de noms | 2 | 5 | 5 | 12/15 ; laisse polarité et actions implicites. |
| Bool + prédicat, qualité et capacités | 5 | 4 | 4 | 13/15 ; recommandé, déploiement additif possible. |
| Type et table spécialisés pour chaque usage | 4 | 2 | 2 | 8/15 ; multiplication des contrats et migrations. |

Scores architecturaux indicatifs, poids égaux ; aucun gain de stockage mesuré. La proposition retenue pour discussion est le booléen accompagné d’un prédicat explicite, d’une qualité indépendante et d’un contrat d’action.

- **Table de vérité par adaptateur :** valeurs natives vraies/fausses, champ absent, null, texte inconnu, nombre inattendu ; résultat attendu explicite, aucun false par défaut non justifié.

- **Polarité et compatibilité :** contact fermé, verrou, batterie faible et activation ; mêmes règles et historiques avant/après ajout des métadonnées.

- **Sûreté des actions :** unlatch true/false, verrouillage/déverrouillage, groupe mixte, valeur périmée ; aucune permission élargie.

- **Durées :** répétition d’observation identique, expiration sans événement, coupure, retour en ligne, redémarrage et ancre purgée ; vraie + fausse + inconnue = durée de fenêtre couverte par le contrat.

- **Mesure :** comparer volume écrit, disque total et latence sur le même flux synthétique ; dédupliquer les transitions sans perdre la fraîcheur ni les occurrences.

**Conclusion proposée :** consolider les `Binary` par leur proposition logique et leur contrat d’usage. Le stockage reste commun ; les sens, les protections, les projections et les actions restent explicites.
