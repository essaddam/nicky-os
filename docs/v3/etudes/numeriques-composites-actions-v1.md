# Étude : numeriques composites actions v1

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

Une valeur possède une forme de base, un sens, une échelle et des règles. Ses capacités de lecture et d’écriture s’y rattachent ; les actions sans état associé existent à côté.

Question de conception : comment couvrir les mesures, réglages, composites et gestes existants avec un vocabulaire commun, sans faire passer un argument de commande pour un état observé ? Ce complément affine la proposition précédente. Tout champ présenté comme cible est proposé, non implémenté.

### 1. Partir des types de base et séparer les autres dimensions

| Dimension | Contenu proposé | Exemple | Règle |
| --- | --- | --- | --- |
| Représentation scalaire | Bool, entier signé i64, réel fini f64, texte borné | Compteur entier ; température flottante | Enum et temporel ajoutent des contraintes à une forme de base. Null exprime ici l’absence de valeur connue, pas un zéro. |
| Représentation décimale exacte, optionnelle | Entier + échelle décimale fixe | 215 × 10⁻¹ °C = 21,5 °C | À introduire seulement pour les contrats qui exigent l’exactitude ; pas de conversion automatique de tout Float. |
| Grandeur et rôle | Température, puissance, énergie… ; mesure, consigne, diagnostic, projection | 21,5 °C ambiant ; 21,5 °C consigne | Une même forme et une même unité ne rendent pas les usages interchangeables. |
| Unité et préfixe | Identifiant d’unité, dimension, facteur et éventuel offset | W / kW / MW ; Wh / kWh | Le préfixe n’est pas un type de valeur. Une unité source et une unité d’affichage peuvent différer. |
| Domaine et résolution | Bornes distinctes pour observation et commande ; grille quantifiée | Consigne 16–30 °C, pas 0,5 °C | Le minimum accepté en écriture n’est pas forcément l’origine d’une échelle. |
| Présentation | Décimales, suffixe, unité affichée, format local | 21,50 °C ou 1,25 kW | La présentation ne doit ni modifier le brut ni promettre une précision de capteur. |
| Capacités | Lire l’état connu, demander un rafraîchissement, affecter, invoquer | get température ; set consigne ; lancer impression | Chaque action décrit ses effets, arguments, droits et confirmation. |

Dans le code actuel, `Value` a cinq variantes : Null, Bool, Int, Float, Text. `Kind::Numeric` ne distingue pas un contrat entier d’un contrat réel et `validate` normalise ses nombres en Float ; les compteurs métier conservent un contrat Int spécifique. Un éventuel `NumericSpec` enrichi doit donc ajouter explicitement la représentation souhaitée, sans effacer les contrats compteur/minuteur.

### 2. Pourcentages : trois cas et une conversion réversible

**Cas A — pourcentage natif.** Humidité, batterie, luminosité Hue déjà publiée en % : conserver la valeur. Une luminosité Hue dont le minimum réglable est 5 % reste à 5 %, pas à 0 %. Le minimum réglable et le zéro de l’échelle sont différents.

**Cas B — ratio.** Un ratio de 0 à 1 peut s’afficher en % par multiplication par 100 si ce sens est déclaré. Ne pas traiter tout nombre compris entre 0 et 1 comme un ratio.

**Cas C — position dans une plage linéaire.** Une commande native 0–254 peut exposer une projection en pourcentage. Il faut connaître les deux extrémités de référence et leur sens, pas seulement deux bornes de validation :

```text
lo et hi : bornes numériques de référence, finies ; hi > lo
sens croissant : p = 100 × (x − lo) / (hi − lo)
inverse        : x = lo + (p / 100) × (hi − lo)
sens décroissant : p_inverse = 100 − p

Exemple synthétique : échelle native 0–254
x = 127 → 50 %
p = 25 % → x idéal = 63,5 → x accepté = 64 si pas entier, arrondi choisi
projection réelle de 64 → environ 25,20 %
```

La quantification se fait sur une grille déclarée `anchor + n × step`, avec règle d’arrondi, traitement des égalités et bornes. Le pas peut dépendre de la plage ou du mode ; il ne suffit pas toujours d’un scalaire constant. Contrôler la valeur quantifiée et renvoyer sa valeur effective. Un retour observé reste nécessaire pour confirmer le résultat physique.

- **Bornes absentes ou égales :** pas de projection calculable. Ne pas inventer le maximum à partir de la plus grande valeur observée. Android TV peut publier un volume dont le maximum n’est pas encore connu.

- **Observation hors plage :** conserver le fait ou le marquer invalide selon contrat, avec diagnostic ; ne pas le cacher par un clamp systématique. Une commande hors plage est refusée ou ajustée seulement par une règle explicite.

- **Non-linéarité :** luminosité perçue, décibels et courbes de moteur peuvent demander une courbe ou une table. Min/max seuls ne décrivent pas la perception ni la physique.

- **Arrêt et niveau :** 0 % ne doit pas remplacer automatiquement une commande off. Certains pilotes séparent marche et niveau ; certains appareils n’acceptent pas de consigne lumineuse à zéro.

- **Référence et mode :** versionner une plage dynamique. Une commande calculée avec un ancien maximum doit être revalidée avant envoi ; pas d’inversion silencieuse d’un volet.

Une consigne de 16–30 °C peut mathématiquement être normalisée à 50 %, mais cela signifie « milieu de la plage », jamais humidité ou rendement. Conserver la grandeur température et désigner cette vue comme position normalisée, distincte d’un pourcentage physique natif.

Sources : [Hue : brightness en %, minimum réglable et maximum 100](../../../plugins/hue/src/model.rs) ; [Android TV : volume natif et maximum facultatif](../../../plugins/androidtv/src/model.rs).

### 3. Unités et kilo/méga : un catalogue, pas une devinette sur les lettres

| Notion | Exemple | Décision proposée |
| --- | --- | --- |
| Préfixe décimal | milli 10⁻³ ; kilo 10³ ; méga 10⁶ | Conversion déclarée pour chaque unité autorisée. Les symboles sont sensibles à la casse : m et M diffèrent. |
| Préfixe binaire | KiB = 1024 B ; MiB = 1024² B | Ne pas confondre MB et MiB. Distinguer bit et octet, débit et quantité. |
| Unité composée | kWh, m³, km/h, µg/m³ | Utiliser un identifiant d’unité connu ; ne pas découper aveuglément le symbole. kWh = 1000 Wh ; km/h a son propre facteur vers m/s. |
| Masse | kg, g, mg | kg est l’unité de base SI de masse malgré son préfixe apparent. Le registre gère les facteurs, pas un parseur naïf des premières lettres. |
| Conversion affine | Température absolue avec changement d’origine | Forme générale y = a × x + b ; distinguer température absolue et écart de température. Ne pas appliquer deux fois le facteur source. |
| Conversion non linéaire | mired ↔ kelvin : K = 10⁶ / mired | Fonction de conversion dédiée, domaine positif et validation. Ce n’est ni un préfixe ni une simple multiplication. |
| Unité non reconnue | Symbole conservé via Unit::Other | Conserver sans convertir ; égalité de symbole ne suffit pas toujours à prouver une grandeur commune. |

**Actuel :** le cœur a 16 unités nommées plus Other. Les agrégats autorisent explicitement Wh/kWh, mV/V et s/min/h ; ils n’offrent pas un moteur universel kilo/méga. Les profils ont une liste de symboles autorisés, un `scale` de lecture et un `round`. Les unités et conversions supplémentaires de cette section sont une proposition, pas des capacités déjà livrées.

```text
UnitDescriptor — proposition
  unit_id, quantity_dimension, symbol
  conversion_to_reference : identité | affine(a,b) | fonction autorisée
  allowed_display_units   : liste bornée

NumericDescriptor — proposition
  storage : i64 | f64 | decimal_scaled(i64, échelle fixe)
  unit_id ; role
  source_codec : décodage natif → valeur de référence
  command_codec : valeur de référence → commande native
  command_domain ; observation_domain facultatif
  normalization : aucune | ratio | plage linéaire | courbe autorisée
  quantization : anchor, step, règle d’arrondi
  presentation : unité affichée, décimales
```

Le stockage choisit une représentation et une unité de référence stables par série versionnée ; pas une conversion générale forcée vers toutes les unités SI. Un compteur fournisseur entier en Wh peut rester en Wh et s’afficher en kWh. Cela conserve son exactitude et évite les doublons de séries pour chaque présentation.

Sources : [unités](../../../engine/moli-core/src/spec.rs), [unit_ratio et agrégats](../../../engine/moli-core/src/aggregate.rs), [profils numériques](../../../modules/profiles/moli-profile/src/profile.rs).

### 4. Les décimales : quatre contrats différents

| Contrat | Effet | Exemple / piège |
| --- | --- | --- |
| Précision de mesure | Incertitude ou résolution garantie par la source | Afficher 21,500 ne rend pas plus précis un capteur à ±0,5 °C. Une résolution de sortie n’est pas une incertitude. |
| Grille de commande | Valeurs effectivement admises | Pas de 0,5 ou de 0,25 ; décimales=1 ne suffit pas à décrire ces deux grilles. Le step actuel sert notamment à proposer un pas UI ; validate(Numeric) ne vérifie pas une grille. |
| Arrondi de stockage | Transformation avec perte éventuelle | round du profil arrondit déjà la lecture. Ce n’est pas un simple format d’affichage ; ne pas l’introduire globalement sans mesurer l’impact sur seuils et agrégats. |
| Présentation / encodage | Nombre de chiffres visibles ou attendus par le protocole | display_decimals=2 n’altère pas la donnée ; decimals de CompiledWrite formate le nombre envoyé au fournisseur. |

`f64` ne représente pas exactement tous les décimaux et sa précision ne se résume pas à « N décimales ». Garder i64 pour les compteurs exacts ; un décimal fixe peut servir aux montants si son échelle, ses bornes et ses débordements sont définis de bout en bout. Ne pas convertir un grand i64 en f64 pour l’affichage ou le transport si l’exactitude est requise. Le passage actuel par REAL dans l’historique et le contrat d’archive reste à traiter avant de promettre cette exactitude.

Les conversions d’unité et les normalisations calculent avant l’arrondi final de commande. L’inverse de scale en lecture ne doit pas être supposé automatiquement en écriture : le profil actuel décrit ses writes séparément. Les textes formatés « 1,25 kW » restent une présentation, pas une nouvelle valeur numérique.

### 5. Composites : identifier ce qui doit rester ensemble

Une collection d’états sur un appareil n’est pas forcément une valeur composite. Température et batterie ont des cycles indépendants. En revanche, une coordonnée xy, un RGB ou une position géographique peuvent avoir un schéma commun, des contraintes croisées et une cohérence d’observation à préserver. Un paquet média à lancer est d’abord un argument structuré d’action, même s’il a aussi un schéma composite.

| Cas | Autorité / structure | Projection et écriture |
| --- | --- | --- |
| Couleur xy | Record borné {x, y}, espace colorimétrique et contraintes de domaine | x/y lisibles ; affectation du couple si le pilote la permet. Ne pas donner automatiquement un set à chaque axe. |
| Couleur RGB/hex | RGB 3 composantes ou hex validé ; représentation choisie selon source | Si xy est la source, RGB est une projection susceptible de perdre de l’information ; ne pas faire autorité avec les deux. |
| Position | Latitude/longitude, précision et date si réellement fournies ; champs facultatifs explicites | Instantané cohérent ; données personnelles tenues hors dépôt. Une composante inconnue ne devient pas zéro. |
| Paramètres climatiques | Plusieurs valeurs indépendantes ou un record selon le protocole | Daikin réémet plusieurs paramètres à l’écriture ; cela impose une coordination pilote, pas forcément un unique composite public pour toute la climatisation. |
| Minuteur | État, génération et échéance possédés ensemble par le moteur | Restant calculé ; start/cancel autonomes. Ne pas transformer ce propriétaire durable en simple record affectable. |
| Média / notification | Arguments bornés : cible exacte, titre, message… | Stocker le schéma commun ; invocation et reçu dans le journal, pas une dernière valeur artificielle. |
| Liste / document | Collection bornée, pagination ou ressource externe selon usage | Ne pas ouvrir des tableaux arbitraires, récursion ou blobs dans chaque Sample sous prétexte de composite. |

Le code Hue illustre déjà une séparation utile : `color` est un texte hex commandable, `color.x` et `color.y` sont numériques en lecture seule pour l’historique ; l’envoi produit un couple xy. Le modèle Z2M aplatit les composites et ne rend pas leurs membres commandables seuls. La cible doit conserver ces limites tout en rendant le regroupement explicite.

### 6. Comment stocker les composites sans tout dupliquer

Trois approches : texte JSON opaque (simple mais difficile à valider et interroger), composants indépendants (économiques mais risque d’assemblage de dates différentes), ou record typé avec regroupement d’observation (cohérent, mais migration plus exigeante). Je recommande la troisième au niveau logique, avec réutilisation des scalaires au niveau physique.

```text
CompositeSchema — définition enregistrée une fois, versionnée
  schema_id, version, champs bornés et typés
  champs requis / facultatifs, contraintes croisées
  projections, politique d’absence, écriture complète ou patch autorisé

CompositeObservation — une observation cohérente
  composite_id, schema_version, observation_id, observed_at, qualité
  composants typés + présence de chaque composant

Action(arguments : CompositeSchema)
  même vocabulaire de schéma ; instance d’argument distincte d’un état
```

**Rangement physique proposé :** dictionnaire de schémas et de chemins de composants ; en-tête d’observation commun ; scalaires associés à cet en-tête, publiés dans la même transaction. Pour un record fixe très fréquent, des colonnes dédiées peuvent être plus efficaces ; le choix entre lignes de composants et colonnes se mesure sur le banc. L’archive peut utiliser un struct typé ou des colonnes cohérentes après évolution de son contrat : D13 n’accepte pas aujourd’hui un nouveau payload composite par simple ajout libre de champs.

- **Autorité unique :** conserver une seule observation de référence. Les chemins scalaires publics sont des vues/projections ; ne pas conserver en plus un JSON complet et chaque vue historique sans besoin démontré.

- **Atomicité :** même en-tête, transaction et publication pour les composantes liées. Un delta fournisseur se fusionne uniquement si sa base est connue et compatible ; sinon composite incomplet ou attente d’un instantané.

- **Absence :** distinguer champ absent d’un patch, champ explicitement inconnu et champ non supporté. Aucun assemblage silencieux d’un nouveau x avec un ancien y périmé.

- **Évolution :** une version de schéma détermine l’unité et le sens de chaque champ. Les lecteurs anciens refusent ou exposent une compatibilité déclarée ; les anciens échantillons restent interprétables.

- **Écriture :** set du composite complet par défaut ; patch seulement si le contrat autorise la fusion et vérifie la révision attendue. Atomicité interne ne promet pas atomicité physique d’un appareil.

- **Bornes :** nombre de champs, profondeur, taille, listes, cadence et budget définis avant livraison. Les clés privées et secrets restent exclus du modèle public, y compris dans les arguments.

Un composite n’a généralement pas « une unité » ni « un nombre de décimales » : chacun de ses champs possède son propre descripteur. Le composite porte les contraintes communes et la cohérence, pas un formatage uniforme.

### 7. Rattacher get/set aux valeurs, garder les autres actions autonomes

Ta proposition peut se traduire par une fiche de valeur qui expose directement ses capacités : `get` pour consulter, `set` pour affecter si autorisé. Le contrat d’exécution d’un set reste référencé et partagé avec le catalogue d’actions : il ne devient pas un simple changement mémoire.

```text
Resource / appareil
  values[]
    id, schema scalaire ou composite, rôle, unité, qualité
    get : lecture de l’état connu
    refresh : référence d’action facultative, si interrogation possible
    set : référence d’action facultative, argument lié au schéma d’écriture
  actions[]
    id, nom d’opération, paramètres typés, résultat / reçu
    target_value_id facultatif
    effets, portée, droits, délai, idempotence, confirmation

Une action peut cibler une valeur ; elle n’est pas obligée d’en avoir une.
Un argument de type nombre/texte/record n’est pas une valeur d’état stockée.
```

| Opération | Relation à une valeur | Effets et limites |
| --- | --- | --- |
| get connu | Valeur obligatoire | Lecture du snapshot avec date/qualité ; pas de commande physique implicite. |
| refresh | Valeur ou groupe de valeurs facultatif | Lecture du protocole si supportée, avec limites de charge ; aucun résultat frais garanti par une simple réponse 202. Un capteur endormi peut ne pas être interrogeable. |
| set absolu | Référence de valeur, domaine d’écriture explicite | Garde, validation, mise en file et observation conservées. Ne pas écraser l’état observé par la consigne demandée. |
| toggle, increment, reset | Valeur liée possible | Opérations métier distinctes : lire puis set n’est pas atomique. Les reçus et règles de rejeu restent propres à l’opération. |
| invoke sans état | Aucune valeur exigée | Sans argument (ouvrir, pause) ou arguments (message, média, durée). Peut retourner un reçu ; « sans état » ne signifie pas « sans données ». |
| observer une occurrence | Canal événementiel | Un fait publié n’est ni un get de dernière valeur ni nécessairement une action : deux appuis identiques restent deux événements. |

Le terme get désigne ici une capacité logique, pas une permission déduite du verbe HTTP. Certains protocoles utilisent une requête GET pour écrire ; seuls les contrats de lecture prouvés peuvent servir de refresh. Les profils possèdent déjà des restrictions spécifiques à ce sujet.

Le schéma d’état et celui d’écriture sont liés, mais pas toujours identiques : la lecture peut être inconnue ou hors bornes de commande ; une consigne peut accepter moins de variantes que l’état fournisseur ; un composite peut exposer des champs lisibles sans pouvoir les écrire séparément. Réutiliser les définitions compatibles, puis ajouter les restrictions d’écriture.

Ce choix conserve la séparation proposée dans [Ordres appareils V3](../architecture/ordres-droits.md) : valeurs et ordres ont chacun leur existence ; get/set sont rattachés dans la fiche par référence, sans dupliquer les définitions ni supprimer les ordres autonomes. Cette proposition existante est une référence de conception, pas la preuve que son modèle est déjà livré.

### 8. Est-ce que les usages existants rentrent dedans ?

| Usage existant | Valeurs et forme | Actions rattachées / autonomes | Verdict et réserve |
| --- | --- | --- | --- |
| Lumière Hue / Zigbee | Bool marche ; niveau numérique ; couleur et composantes | set marche/niveau/couleur ; refresh si supporté | Oui ; % natif ou normalisé selon pilote ; xy lié et gamuts, RGB projeté. |
| Volume TV | Entier natif avec maximum potentiellement inconnu ; bool sourdine | set absolu ; touches autonomes | Oui ; pas de % tant que l’échelle n’est pas connue ; une séquence de touches peut produire un résultat partiel. |
| Climatisation Daikin | Température, consigne, mode, ventilation | set par valeur ; réémission coordonnée des paramètres | Oui ; l’adaptateur conserve la logique multi-paramètres et l’état requis. Un set ne se réduit pas à une requête générique. |
| Énergie et diagnostics | W, Wh/kWh, V/mV ; B et B/s ; rôles distincts | get ; refresh facultatif | Oui ; préfixes validés, entiers exacts à migrer si nécessaire, agrégations par grandeur. |
| Volet à retour d’état | Position et état moteur quand disponibles | set position ; ouvrir/fermer/stop | Oui ; polarité explicite et opérations distinctes. |
| Volet RTS sans retour | Aucune position observée exigée | ouvrir, fermer, stop, favori | Oui, grâce aux actions autonomes ; ne jamais inventer une position après l’ordre. |
| Serrure et gâche | locked + état détaillé si disponibles | set locked pour compatibilité ; unlatch autonome | Oui ; la garde dépend de l’effet et reste conservée ; une intention d’ouverture ne prouve pas l’ouverture. |
| Compteur, minuteur, planning | Entiers/bool/enum/temporel ; projections du propriétaire | increment/reset/start/cancel ; modification des définitions séparée | Oui si propriétaires et reçus restent explicites ; pas de set libre sur une projection métier. |
| Notification, annonce, télécommande | Pas de valeur retenue obligatoire | invoke avec texte, touche ou record borné | Oui ; arguments typés, accord du propriétaire pour les envois, aucune pseudo-valeur de message courant. |
| Caméra, catalogue média, impression | Scalaires de statut ; ressources volumineuses séparées | snapshot, recherche, play_media, imprimer : contrats propres | Partiellement : les schémas d’arguments rentrent ; flux vidéo, image, fichier et page de résultats restent des ressources dédiées, hors Sample. |
| Scène et automatisme | Définitions versionnées, pas un simple nombre ou record assignable | activer, lancer, publier, approuver | Leurs entrées peuvent réutiliser les schémas ; versions, droits, moteur et effets partiels restent un domaine distinct. |

Cette matrice est une confrontation architecturale avec des usages repérés dans le dépôt, pas une preuve d’exhaustivité opérationnelle. Un audit de chaque point, ordre et modèle dynamique reste nécessaire. Les ressources volumineuses, les définitions exécutables et les secrets ne doivent pas être forcés dans une valeur universelle.

### 9. Convergence : un modèle partagé, deux objets distincts

Méthode : trois options comparées sur couverture, migration et coût attendu. Scores indicatifs de 1 à 5, poids égaux ; ils ne remplacent pas un benchmark.

| Option | Couverture | Migration | Sobriété | Total |
| --- | --- | --- | --- | --- |
| Tout est une valeur, y compris chaque geste | 2 | 4 | 3 | 9/15 : simple en façade, oblige à inventer des états pour les commandes. |
| Valeurs et actions, schémas partagés, get/set liés par référence | 5 | 4 | 4 | 13/15 : recommandé ; couvre les gestes autonomes et les composites sans multiplier les copies. |
| Un modèle spécifique à chaque famille d’appareil | 4 | 2 | 2 | 8/15 : spécialisations fortes mais migrations et duplication accrues. |

**Proposition affinée :** un catalogue de schémas scalaires/composites partagé ; un registre de valeurs observées ou possédées ; un registre d’actions. Les fiches de valeurs exposent get, refresh et set via des liens vers leurs contrats. Unités, préfixes, normalisation et décimales sont des métadonnées explicites, sans changement automatique des données historiques.

### 10. Expériences à réaliser avant implémentation

- **Conversions :** 0–254, niveau Hue déjà en %, minimum réglable non nul, plage inversée, bornes manquantes, maximum dynamique ; aller-retour à une erreur de quantification bornée, sans double normalisation.

- **Unités et précision :** Wh/kWh, mV/V, W/kW/MW proposés, B/MiB, kg/g, décimaux à pas 0,25, limites i64 ; aucune conversion non déclarée, aucune perte présentée comme exacte.

- **Composites :** xy complet, delta sans base, champ inconnu, coordonnées de dates différentes, arrêt pendant transaction ; aucun instantané partiel publié comme cohérent.

- **Actions :** get sans réseau, refresh supporté ou absent, set refusé, geste sans valeur, invocation répétée ; garde, idempotence, corrélation et confirmation inchangées.

- **Stockage :** comparer texte JSON, composants avec en-tête commun et colonnes fixes ; mémoire anonyme, écritures, index, journal, archive, p95 et restauration, à information égale.

Sources complémentaires : [profils et écritures](../reference/profils.md), [conversion couleur et limites](../../../engine/moli-core/src/color.rs), [composites Z2M](../../../plugins/z2m/src/catalog.rs), [volets et contrats de commande](../../../plugins/overkiz/src/model.rs), [contrat archive à faire évoluer explicitement](../reference/archive-protocol.md).
