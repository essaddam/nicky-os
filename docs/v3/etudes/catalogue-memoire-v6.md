# Une valeur réelle. Plusieurs vues, sans copie.

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

PROPOSITION · EXEMPLES FICTIFS · SIMULATION LOCALE



Une petite maison, des fiches et des raccourcis : suivez une mesure, un ordre ou une action, et voyez ce qui est lu, écrit, calculé et envoyé à chaque étape.

[Suivre une opération →](#p-parcours)[Voir les tailles en mémoire](#p-rangements)[Voir les opérations mesurées](#optimisations)[96 ou 128 : comparer](#alignement)[Comparer les budgets HA](#budgets)

<a id="p-maison"></a>

Catalogue mémoire / V6

## 1. Partons d’une petite maison fictive.

Un capteur connaît une température. La pièce et l’étage peuvent afficher cette même température : on range **une mesure** et on crée **deux raccourcis**. Une moyenne, elle, produit un nouveau résultat et possède donc sa propre fiche.

**Simulation pédagogique — aucun ordre réel.**Ce parcours explique une proposition de stockage. Il ne se connecte à aucune maison.

Famille 1000→Maison 1001→Étage 1002→Pièce 1003

Zone 1004, attachée à la maison, référence la pièce et ses équipements. Un lien de zone ne crée aucune nouvelle mesure.

Les propriétaires physiques

Capteur A · D10**P101 · 21 °C**La température est stockée ici, une seule fois.

Capteur B · D20**P201 · 23 °C**Une seconde source indépendante.

Lampe · D30**P301 · 50 %**Dernier état observé dans cet exemple proposé.

les vues lisent
← ces sources101 + 201
→ calculun ordre revient
← au propriétaire

Deux vues virtuelles

Vue pièce · V900**901 → P101 · 21 °C**902 → P201 · 23 °C
903 → P301 · 50 %

Vue étage · V910**911 → P101 · 21 °C**Le même 21 ; aucun champ valeur dans l’alias.

Calcul C904 · propriété de V900**(21 + 23) / 2 = 22 °C**Nouveau résultat : une fiche et un état propres.

**Quand P101 passe à 21,5 °C :** 901 et 911 affichent aussitôt 21,5 en relisant P101. Aucune valeur n’est recopiée dans ces deux alias. C904 doit en revanche être recalculé : (21,5 + 23) / 2 = 22,25 °C.

Voir tous les objets et chaque lien de l’exemple

| Objet | Parent / propriétaire | État ou lien |
| --- | --- | --- |
| Famille 1000 | Racine | Contient la maison ; pas une mesure. |
| Maison 1001 | 1000 | Contient étage et zone. |
| Étage 1002 | 1001 | Contient la pièce 1003. |
| Pièce 1003 | 1002 | Contient D10, D20, D30 et vue pièce V900. |
| Zone 1004 | 1001 | Référence pièce 1003 et équipements ; liens, sans état copié. |
| D10 / D20 / D30 | 1003 | Trois équipements physiques. |
| V900 / V910 | 1003 / 1001 | Deux équipements virtuels ; la vue étage est rattachée à la maison. |
| P101 / P201 / P301 | D10 / D20 / D30 | 21 °C / 23 °C / 50 % : trois états propres. |
| Alias 901 / 902 / 903 | V900 | Sources 101 / 201 / 301 ; aucun état propre. |
| Alias 911 | V910 | Source 101 ; aucun état propre. |
| Calcul 904 | V900 | Sources 101 et 201 ; résultat propre à 22 °C. |
| Contrat 8001 « Identifier » | 1001 | Signature partagée de portée maison ; capacité fictive non qualifiée. |
| Binding 906 | D30 | Référence le contrat 8001 et cible la lampe D30. |
| V900 → binding 906 | Lien de présentation COMMAND_TARGET | Expose l’action depuis la vue, sans Alias32 ni valeur persistante. |

### Les liens de zone, de calcul et d’action

| Départ | Relation proposée | Arrivée |
| --- | --- | --- |
| 1004 | zone_member | 1003 |
| 1004 | zone_member | 10 |
| 1004 | zone_member | 20 |
| 1004 | zone_member | 30 |
| 900 | command_target | 906 |
| 906 | action_contract | 8001 |
| 904 | calculation_source | 101 |
| 904 | calculation_source | 201 |

Le parent de chaque canonique reste dans `canonical[].parent` : cette liste d’arêtes ne le remplace pas. Les sources d’alias restent dans `aliases[].source_id`. Les index de parcours parents, dépendances et source → alias sont des représentations de navigation supplémentaires à construire. Aucun coût d’arêtes ou d’index n’est inclus dans les 2 624 octets de base ni dans les 624 octets d’extras fixes.

Suite : [où ces objets sont rangés](#p-rangements) · [suivre une mesure ou un ordre](#p-parcours) · [comprendre le coût](#p-couts).

<a id="p-rangements"></a>

Catalogue mémoire / V6

## 2. Sept rangements ; dix-huit formats de pièces.

Les **7 régions** sont sept responsabilités de stockage. Les **18 layouts** sont les formats de petites structures que l’on peut y utiliser. Ce ne sont ni 18 objets par appareil, ni 7 copies de chaque valeur.

**Z1 · Les fiches canoniques**

Lieux, équipements, points, résultat de calcul, contrat, binding. Une fiche : Row96. Les valeurs et calculs ont un état ; les lieux et actions n’ont pas de mesure propre.

Au repos

**Z2 · Les raccourcis vers une fiche**

Quatre alias : chacun possède un ID et une source, aucune valeur ni date propres.

Au repos

**Z3 · Le répertoire pour retrouver une fiche**

ID → slot → position. Vingt GlobalSlot16 ; index ID à ajouter.

Au repos

**Z4 · Les étiquettes et règles partagées**

Vingt Meta32 ; schémas, unités et transformations partagés.

Au repos

**Z5 · Les liens entre les fiches**

Parents, membres de zone, sources de calcul, source → alias. Index variables.

Au repos

**Z6 · Les textes et gros contenus**

Noms, clés natives, textes et composites : répertoires + octets, hors budget de base.

Au repos

**Z7 · Les recettes et le travail en cours**

Définition du calcul, routes et plans ; buffers temporaires de messages séparés.

Au repos

Ces régions sont un **plan de classement logique** : des tables allouées par Rust, pas sept barrettes de RAM ni sept pages physiques fixes. Exemple : une valeur utilise une Row96 en Z1, un slot en Z3, une Meta32 en Z4 et des références vers un schéma, des liens et des textes. Ces morceaux s’additionnent ; ils ne sont pas sept versions de la température.

### Une fiche Row96 vue comme une bande de 96 octets

16 oIdentité + parent8 oCourant8 oPrécédent16 o2 dates16 oSchéma, références, version, flags et types32 oContraintes numériques

Largeurs proportionnelles. 1 octet = 8 bits ; le mot de valeur fait 8 octets = 64 bits. Une valeur booléenne n’économise pas cette réserve. Pour une organisation ou une action, la valeur absente et les contraintes inutilisées restent allouées dans Row96.

### Courant, précédent distinct et deux dates dans la même fiche

| Dans Row96 | Taille | Ce que cela signifie |
| --- | --- | --- |
| payload | 8 octets | Valeur courante, ou handle vers un contenu texte/composite dans un pool. |
| previous_payload | 8 octets | État distinct remplacé au dernier changement, ou handle vers son contenu variable. Absent avant tout changement. |
| received_ms | 8 octets | Dernière réception locale, même si la valeur est identique. |
| changed_ms | 8 octets | Date source transitoire du dernier changement de type ou valeur ; inchangée sur un relevé identique. |
| flags | Bits déjà réservés | Présence du courant : 0x10 ; du précédent : 0x40 ; type précédent : masque 0xF000. Aucun octet supplémentaire. |
| Historique complet et dates précédentes | Hors Row96 | Une seule valeur précédente distincte, sans sa date : ni archive complète, ni buffer de fenêtre temporelle. |

**21 → 22 → 22 → 23 :** au départ, courant 21 et précédent absent. Au premier changement, courant 22 et précédent 21. Le paquet identique renouvelle seulement réception et révision : précédent 21 et date du changement sont conservés. Au changement suivant, courant 23 et précédent 22. Un changement de type compte aussi, même si l’affichage numérique paraît identique. Les alias lisent courant, précédent et dates dans cette même source ; ils ne stockent aucun état.

Le premier relevé d’un point encore jamais renseigné initialise son courant sans créer de précédent. Dans la simulation, les quatre valeurs initiales ont déjà été relevées : leur premier changement conserve donc 21, 23, 50 ou 22 selon le point. Une organisation, un contrat et une action restent sans état de mesure.

Exemple : 20 °C puis encore 20 °C reçus à 08:05:01 ; seule la réception et la révision avancent. Si la valeur devient 21 °C à 08:06 et arrive à 08:06:01, le précédent devient 20, le dernier changement prend 08:06 et la réception 08:06:01. La date source arrive avec le paquet pour cette transition ; elle n’est pas conservée comme troisième horodatage dans Row96 ni dans Hot32.

Les 8 octets du précédent ne contiennent pas tout un texte ou un composite : ils portent un handle vers un pool, dont la durée de vie doit préserver les deux états. La place des octets variables et leur rétention restent en plus ; le pool composite append-only de démonstration n’est pas un historique métier. Le précédent n’inclut aucune date précédente. Les sources sans date, relevés retardés et horloges décalées demandent encore un contrat explicite.

Pour une fenêtre temporelle, il faut les échantillons et leurs dates sources dans un historique séparé. Calc48 peut suivre la réception la plus ancienne des sources et la qualité du résultat ; cela ne remplace ni les dates sources de l’historique, ni la couverture temporelle. La moyenne des dernières valeurs, comme (21,5 + 23) / 2 ici, est différente d’une moyenne pondérée par les durées.

[Row96 : tous les offsets](#layout-Row96) · [Alias32 : ses 32 octets sans valeur](#layout-Alias32) · [Slot16](#layout-GlobalSlot16) · [Meta32](#layout-Meta32) · [explorer les 18 formats](#layouts)

### Le coût par type, dans cette petite maison

**Une fiche canonique = 96 + 16 + 32 = 144 o.** Un alias = 32 + 16 + 32 = 80 o.

| Type | Nombre | Coût unitaire de base | Sous-total | Ce qui s’ajoute |
| --- | --- | --- | --- | --- |
| Famille | 1 | 144 o | 144 o | Organisation, pas de mesure. |
| Maison | 1 | 144 o | 144 o | Organisation. |
| Étage | 1 | 144 o | 144 o | Organisation. |
| Pièce | 1 | 144 o | 144 o | Organisation. |
| Zone | 1 | 144 o | 144 o | Ses membres sont des liens en plus. |
| Équipement physique | 3 | 144 o | 432 o | Capteurs A/B et lampe. |
| Équipement virtuel | 2 | 144 o | 288 o | Vue pièce et vue étage. |
| Valeur physique | 3 | 144 o | 432 o | Températures et luminosité. |
| Résultat de calcul | 1 | 144 o | 144 o | + 48 o pour sa définition, dans les extras. |
| Contrat d’action | 1 | 144 o | 144 o | Signature partagée, sans valeur. |
| Binding d’action | 1 | 144 o | 144 o | Cible D30, sans valeur. |
| Alias | 4 | 80 o | 320 o | Aucune observation propre ; liens vers trois sources. |
| Base disjointe | 16 + 4 | 20 slots | 2624 o | Sans index, liens, pools, plans, textes ni capacité libre. |

| Rangement de base | Calcul | Octets |
| --- | --- | --- |
| Z1 · fiches canoniques | 16 × 96 | 1536 |
| Z2 · alias | 4 × 32 | 128 |
| Z3 · slots | 20 × 16 | 320 |
| Z4 · métadonnées | 20 × 32 | 640 |
| Base | Somme des quatre lignes précédentes | 2624 |

### Les extras fixes de cet exemple, une seule fois

| Pièce partagée | Nombre × layout | Octets |
| --- | --- | --- |
| Schémas | 3 × Schema64 (64) | 192 |
| Transformations | 4 × Transform64 (64) | 256 |
| Définition du calcul | 1 × Calc48 (48) | 48 |
| Routes | 4 × Route32 (32) | 128 |
| Extras | Somme de ces quatre lignes | 624 |

**2624 + 624 = 3248 octets décrits**Base + extras fixes. Index ID, parents, zones, sources, publications, textes, pools, capacités, conteneurs et buffers ne sont toujours pas comptés. Ce total n’est pas la RAM du processus (RSS).

### Pourquoi existe-t-il aussi des formats plus petits ?

| Nature de fiche | A · Row96 | B · Row64 + annexe / C · Hot32 + Cold32 |
| --- | --- | --- |
| Non numérique : lieux, équipements, contrats, bindings | 144 o | 64 + 4 référence + 16 + 32 = 116 o |
| Numérique : trois valeurs et le calcul | 144 o | 64 + 32 annexe + 4 référence + 16 + 32 = 148 o |
| Alias sans état | 80 o | 80 o |
| Cet exemple : 12 non numériques + 4 numériques + 4 alias | 2624 o | 2304 o |

B et C paient 4 octets de référence par canonique : 148 o sur un numérique, contre 144 o pour A ; ils économisent sur les autres fiches, à 116 o. Ici 2 624 o contre 2 304 o pour la seule base. Aucun index, en-tête, capacité libre ou pool dans cette comparaison. C sépare le contenu chaud de 32 o du contenu froid de 32 o ; les deux font ensemble 64 o.

<a id="p-parcours"></a>

Catalogue mémoire / V6

## 3. Faites circuler une donnée, étape par étape.

**Simulation pédagogique — aucun ordre réel.**Chaque changement ci-dessous reste dans cette page. Suivant avance d’une étape ; Précédent reconstruit exactement l’état précédent.

Parcours à suivre

Publication MQTT virtuelle — choix proposé

<a id="p-position"></a>

<a id="p-current"></a>

### Le mouvement entre les fiches

<a id="p-memory-flow"></a>

<a id="p-step-work"></a>

R · lectureW · écriture permanenteT · travail / copie temporaireLe texte et la lettre doublent la couleur.

<a id="p-sim-regions"></a>

**Z1 · Les fiches canoniques**

Lieux, équipements, points, résultat de calcul, contrat, binding. Une fiche : Row96. Les valeurs et calculs ont un état ; les lieux et actions n’ont pas de mesure propre.

Au repos

**Z2 · Les raccourcis vers une fiche**

Quatre alias : chacun possède un ID et une source, aucune valeur ni date propres.

Au repos

**Z3 · Le répertoire pour retrouver une fiche**

ID → slot → position. Vingt GlobalSlot16 ; index ID à ajouter.

Au repos

**Z4 · Les étiquettes et règles partagées**

Vingt Meta32 ; schémas, unités et transformations partagés.

Au repos

**Z5 · Les liens entre les fiches**

Parents, membres de zone, sources de calcul, source → alias. Index variables.

Au repos

**Z6 · Les textes et gros contenus**

Noms, clés natives, textes et composites : répertoires + octets, hors budget de base.

Au repos

**Z7 · Les recettes et le travail en cours**

Définition du calcul, routes et plans ; buffers temporaires de messages séparés.

Au repos

### Avant → après cette étape

<a id="p-state"></a>

### Travail cumulé depuis le début du parcours

Comptage d’opérations logiques de ce modèle : ni instructions CPU, ni appels de l’allocateur Rust, ni octets réellement transférés dans les caches.

<a id="p-counters"></a>

Journal des étapes déjà parcourues

<a id="p-log"></a>

### Messages et occurrences simulés

<a id="p-messages"></a>

Activez JavaScript pour parcourir la simulation. Les cinq chapitres, tableaux et références restent lisibles sans JavaScript.

Chaque scénario repart du même état : 21 °C, 23 °C, 50 %, moyenne 22 °C. Les petites dates 1000/1900/2000 sont des millisecondes fictives de démonstration. Les tests Rust structurels V6 ne valident pas cette simulation JavaScript.

<a id="p-transformations"></a>

Catalogue mémoire / V6

## 4. Un message brut ne devient pas directement un état.

**1 · Entrée brute**`{"temperature_deci_c":215}`JSON MQTT ou réponse HTTP : buffer temporaire.

→

**2 · Recette de lecture**`215 × 0,1`Cet émetteur fictif déclare des déci-°C.

→

**3 · État canonique**`P101 = 21,5 °C`Une écriture source ; 901 et 911 pointent encore vers 101.

Ce décodage appartient à l’émetteur fictif `fixtures/temp-a/state` ou à sa réponse `GET /devices/fixture-temp-a/status`. Il ne faut pas diviser automatiquement toute température MQTT ou Zigbee2MQTT par dix.

Le calcul dépendant lit P101 et P201 puis écrit son résultat C904 = 22,25 °C. L’index inverse proposé `101 → [901, 911]` sert à retrouver les vues à notifier ; le lien de dépendance `101 → 904` sert à déclencher la moyenne. Ils ne contiennent pas de copies de la température.

### Le chemin d’un ordre est différent

```text
POST /api/command
{"point":"demo:virtual-room/brightness","value":80}

903 → P301 → propriétaire D30 → contrat % + garde
  → plan d’écriture : round(80 × 254 / 100) = 203
  → zigbee2mqtt/fixture-light/set {"brightness":203}, non retenu
  → ACK 200 {"ok":true} : accepté dans la file locale du pilote
     pas de confirmation du broker MQTT ni de mesure physique
  → retour observé : {"brightness":203}
  → plan de lecture : 203 × 100 / 254 = 79,921259… %
  → P301 mis à jour ; alias 903 affiche 79,9 %
```

**La demande à 80 % ne force jamais la fiche observée à 80.** L’état reste à 50 % jusqu’au retour de l’appareil. Zigbee2MQTT répond au succès de `try_publish` : l’acceptation dans sa file locale ne prouve ni la livraison au broker, ni l’exécution physique. Un type ou une plage refusés arrêtent le parcours avant mise en file. Si la garde retient l’ordre, il devient une demande d’approbation 202 : aucune mise en file avant décision humaine. La protection s’applique à D30, même si l’ordre vient d’une vue virtuelle.

Une commande scalaire de luminosité n’accepte pas de `request_id`. Le `correlation_id` de la simulation reste une étiquette interne à sa trace ; il n’est pas envoyé dans le corps REST.

**Statut de cet exemple.** La route REST et la forme du JSON existent aujourd’hui. Les IDs `demo:…`, les vues virtuelles, le contrat canonique en %, les recettes 0..100 ↔ 0..254 et la publication MQTT ci-dessous sont proposés. Dans le produit actuel, la luminosité Zigbee2MQTT reste dans son domaine natif 0..254.

### Notifier les vues : deux choix à décider

| Choix proposé | Après la mesure 21 → 21,5 | Ce que le client doit savoir |
| --- | --- | --- |
| Source unique | 2 messages : source 101 et résultat 904. | Le client possède le mapping 901/911 → 101 et rafraîchit les deux vues. |
| Un topic par alias | 4 messages : 101, 901, 911 et 904. | Deux sérialisations / messages supplémentaires, toujours aucune écriture de valeur dans les alias. |
| Même valeur 21 → 21 | 0 message de changement numérique dans cette leçon. | Réception et révision renouvelées ; précédent et date du changement conservés. |

```text
Topic proposé : moli/v1/example/points/901/state
{"id":"901","sourceId":"101","value":21.5,"sourceRevision":2}
```

Ces IDs sont des chaînes dans les messages. `sourceRevision` aide le client à ignorer un doublon et à éviter un écho entre vues. Un message d’état peut éventuellement être retenu par MQTT ; un ordre ou une occurrence « Identifier » ne doit pas être retenu ni rejoué au prochain abonnement. Le mode « source unique » suppose une découverte fiable du mapping.

La sérialisation fabrique des octets et des enveloppes temporaires, même avec zéro copie d’état dans les alias. Le choix du transport, de la fiabilité, des files bornées, de la rétention et de la reprise reste à concevoir et mesurer. Un alias ne rend pas la publication gratuite.

### Une action sans valeur : « Identifier » deux fois

La vue V900 présente l’action via un lien `COMMAND_TARGET → 906`. Le binding 906, rattaché à D30, référence le contrat fictif 8001 de portée maison. Ce lien d’action n’est pas un Alias32 de valeur. Deux appels de même contenu avec `request_id = aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:1` puis `aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:2` produisent deux occurrences, deux mises en file locales et deux entrées de journal. Le format 32 hexadécimaux + séquence positive identifie une occurrence : un réessai conserve exactement la même identité pour l’anti-doublon et la corrélation ; une nouvelle intention incrémente la séquence. Ce champ est réservé aux boutons, dont la valeur REST est `null`.

Une illustration native `{"identify":true}` n’est pas une capacité Zigbee2MQTT qualifiée ici. Une mise en file ne confirme ni livraison au broker ni effet matériel. La luminosité reste à 50 % ; on ne crée aucune fausse valeur persistante « pressé = true ».

<a id="p-couts"></a>

Catalogue mémoire / V6

## 5. Ce qui coûte de la mémoire, et du travail CPU.

Partager un état évite des écritures permanentes. Il reste à parser le message, suivre les liens, calculer, sérialiser et transmettre. Le coût dépend du chemin parcouru et du nombre de destinataires.

| Opération | Lectures / écritures permanentes | Mémoire temporaire | Travail à mesurer sur le vrai moteur |
| --- | --- | --- | --- |
| Recevoir + parser | Lire la route et le contrat. | Octets entrants et représentation JSON bornée. | Taille du JSON, champs, validation et codec. |
| Résoudre un alias | Lire répertoire, Alias32 et source ; aucune écriture de valeur alias. | Petit résultat local ; aucune allocation de fiche nécessaire. | Index, générations, dépendance au cache CPU. |
| Mettre à jour une source | 1 fiche source modifiée ; 0 fiche alias modifiée. | Paquet stable à copier avant de libérer le verrou. | Comparer type/valeur et renouveler les dates. |
| Recalculer une moyenne | Lire 2 états, écrire 1 résultat propre. | Résultat intermédiaire. | Dépendances, fraîcheur et nombre de calculs. |
| Notifier A alias | Parcourir les liens et lire les sources ; 0 état alias modifié. | Sérialisation et enveloppes pour les messages. | O(A) si l’on parcourt ou publie chaque alias. |
| Émettre une commande | Lire contrat, cible, garde et plan ; ne pas écrire l’état demandé. | Enveloppe native et entrée de journal. | Validation, encodage, I/O, garde et confirmation. |
| Libérer le travail | Les fiches et alias restent présents. | Libérer ou réutiliser buffers et enveloppes. | Allocateur, files, backpressure et pics transitoires. |

### Une source, une moyenne dépendante, A alias

| Nombre d’alias A | Messages source unique | Messages avec tous les alias | Valeurs d’alias écrites | Base des alias |
| --- | --- | --- | --- | --- |
| 1 | 2 | 3 | 0 | 80 o + index |
| 10 | 2 | 12 | 0 | 800 o + index |
| 100 | 2 | 102 | 0 | 8000 o + index |
| 1000 | 2 | 1002 | 0 | 80000 o + index |

Scénario de changement numérique, sans autres abonnés ni calculs. 2 = une source + un calcul ; A + 2 ajoute les alias. 80A inclut Alias32 + slot16 + Meta32 ; les index de liens et de publication restent en plus. Ce tableau calcule des comptes, pas du temps CPU ni toute la RAM.

### À quel moment le verrou est-il tenu ?

Préparer / valider→**Verrou d’écriture : modifier 1 source, copier un paquet stable**→Libérer le verrou→Calcul / sérialisation / I/O selon versions vérifiées

La proposition ne conserve pas un `RwLock` pendant une attente MQTT, une réponse du pilote ou une approbation humaine. Le paquet publié doit rester cohérent après libération : copie temporaire explicite ou snapshot versionné à choisir. Les calculs dépendants doivent vérifier les versions ; cette leçon séquentielle ne prouve aucune atomicité concurrente.

### Trois niveaux de preuve à garder séparés

| Niveau | Ce qui existe | Ce qu’il permet de conclure |
| --- | --- | --- |
| Livré dans Moli | Décodage Z2M, encodage natif, REST, garde, journal, SSE. | Les chemins actuels sont documentés ; ils ne migrent pas implicitement vers V6. |
| Prototype V6 isolé | 18 layouts, slots, Alias32, résolutions et tests structurels Rust. | Tailles et invariants locaux vérifiés ; aucun profil CPU du futur Hub. |
| Proposé / simulation locale | Canonique en %, index source → alias, MQTT virtuel, parcours et compteurs de cette page. | Explique les décisions et mouvements ; aucun temps en nanosecondes ni mémoire RSS mesurés. |

Avant tout benchmark, il faut fixer le parser, les sérialisations, les index, les files, les garanties de publication et les durées de verrou. Puis mesurer débit, latence, contention, allocations et pics sur le moteur intégré. [Les mesures historiques V2–V5](#mesures) et [les budgets calculés V6](#budgets) restent plus bas, avec leur périmètre propre.

### Les recherches sont rapides grâce aux index, pas au seul nombre 96

| Recherche | Accès prévu | État de la preuve V6 |
| --- | --- | --- |
| ID connu → valeur | Index hash ID → slot → ligne ; coût constant attendu, pas une garantie de latence. | Index et accès présents dans Bank ; latence du futur moteur non mesurée. |
| Alias → valeur réelle | Nombre borné de liens et contrôles ; les chaînes d’alias sont aplaties. | Résolution testée, sans copie d’état. |
| Membres directs d’une zone | Index de liens : parcourir les seuls membres, coût proportionnel à leur nombre. | CSR testé ; expansion et déduplication des pièces à développer. |
| Nom, type, unité, plage de valeurs, dernier changement | Index dédié ou parcours des lignes ; sans index adapté, coût proportionnel au catalogue. | Ces index de requête ne sont pas tous implémentés dans Bank. |
| Précédent distinct | Lire previous_payload et ses bits de présence/type sur la source. | Inclus dans Row96 / Hot32, lu aussi depuis les alias ; aucune date précédente. |
| Historique complet ou fenêtres temporelles | Index historique et échantillons datés ; lire les données pertinentes, hors Row96. | Banc temporel V5 distinct, intégration V6 à faire. |

Une taille fixe facilite l’accès à la position `base + indice × 96` et le rangement contigu. Elle n’identifie pas à elle seule la bonne ligne et ne transforme pas une recherche arbitraire en accès direct. Une Row96 n’est pas une ligne de cache CPU garantie ; certains scans des anciens bancs sont plus rapides avec les structures plus petites. Les tests Rust établissent les tailles et invariants, pas la performance de tous les parcours d’un moteur migré.

[Rejouer les six parcours](#p-parcours) · [Référence des sept régions](#regions) · [Référence des dix-huit layouts](#layouts) · [Fixture fictive de cette leçon](../../../tests/benchmarks/memoire-structure-v6/exemple-pedagogique.json).

[Voir ce que ces choix accélèrent, avec les mesures →](#optimisations)

<a id="optimisations"></a>

Catalogue mémoire / V6

## Ce que l’organisation mémoire accélère, mesures à l’appui.

On gagne du temps en retrouvant directement une fiche et en évitant de recopier le même état dans chaque vue. Ces gains ont un coût : index, références, vérifications et parfois une lecture supplémentaire. Voici les opérations réellement chronométrées avec la valeur précédente et les deux dates.

**MESURÉ — Bank isolé, aucune commande physique.** Ce banc importe le modèle structurel V6 ; il ne migre pas le Hub et ne mesure ni MQTT, ni REST, ni garde, ni journal, ni notifications. Les tailles A/B/somme proviennent de formes anonymisées projetées dans une topologie synthétique ; ce ne sont pas des relectures de maisons réelles.

Les graphiques montrent **somme-detail ×1** : 13 872 lignes canoniques. Les autres dimensions mesurées sont conservées plus bas. Une nanoseconde (ns) vaut un milliardième de seconde ; les résultats sont des temps par opération dans ce processus, pas une latence de bout en bout.

Relier chaque opération aux structures et au coût mémoire

| Opération | Travail évité et structures parcourues | Prix en mémoire | Résultat mesuré sur la charge affichée | Limite |
| --- | --- | --- | --- | --- |
| Retrouver un ID | Le scan visite des Row96 jusqu’à trouver l’ID. L’index retrouve Handle8 puis vérifie slot, génération et ligne. | HashMap + GlobalSlot16 ; construction et réservations hors chronomètre. | Scan linéaire : 3869.461 ns/op ; Index + résolution Bank : 22.919 ns/op | Même valeur recherchée ; les vérifications Bank s’ajoutent à son chemin. Le gain dépend de N, des requêtes et du cache matériel. |
| Recevoir une valeur identique | Comparer type/bits ; garder courante, précédente et changed_ms ; mettre à jour réception et revision. | Même ligne fixe. Pour ces entiers, aucun nouveau contenu de pool. | Relevé identique : 37.984 ns/op ; Changement + précédente : 40.202 ns/op | Deux travaux différents, sans ratio de gain. Le temps comprend observe, relecture Bank et digest ; Bank republie Row64, sans compter les octets des caches CPU. |
| Mettre à jour une source vue 64 fois | Source partagée : une observation canonique. Témoin : même observation puis copie de Row96 dans un buffer de snapshots. | Le banc alloue le même Bank avec 2 048 alias et le même buffer de 2 048 snapshots pour les deux variantes ; ce n’est pas une comparaison de RAM entre catalogues. | Source unique : 45.857 ns/op ; Miroirs Row96 : 188.679 ns/op | Copies gardant l’ID source, sans catalogue distinct. Ni lecture d’alias ni notification dans cette boucle ; ces coûts restent à ajouter. |
| Lire par un alias | Retrouver la vue, vérifier epoch/source/générations puis lire la ligne source courante et précédente. | La vue garde une référence, sans état recopié. | Index + résolution Bank : 16.856 ns/op ; Index + résolution Bank : 17.619 ns/op ; Index + résolution Bank : 19.318 ns/op ; Index + résolution Bank : 20.609 ns/op | Partage économise les copies ; la lecture comporte des contrôles et des indirections, elle n’est pas gratuite. |
| Lister une zone | Le scan filtre toutes les Edge24 ; le CSR lit la tranche d’adjacence de la zone. | Target12 + offsets et index inverse en plus des Edge24 ; buffers de construction exclus du temps de parcours. | Scan des Edge24 : 12205.375 ns/op ; Tranche CSR : 85.164 ns/op | Parcours déjà construit, sans expansion récursive ni déduplication métier des équipements. |
| Ranger des scalaires typés | Payloads, deux dates et contraintes vivent dans des buffers typés ; textes/composites passent par des handles. | 96 octets fixes + pools variables ; pas de JSON permanent par scalaire. | Layout vérifié ; gain face à un arbre JSON non chronométré dans ce banc. | 96 octets n’est pas une taille universelle de ligne de cache ; aucun gain CPU n’est déduit du seul layout. |

### 1. Retrouver une ligne par son ID

<svg aria-label="somme-detail ×1 · 1. Retrouver une ligne par son ID" class="chart" role="img" viewbox="0 0 850 145"><title>somme-detail ×1 · 1. Retrouver une ligne par son ID</title><desc>Scan linéaire : 3869.461 ns/op; Index + résolution Bank : 22.919 ns/op</desc><text class="axis" x="220" y="20">0 → 3.87e+03 ns/op · axe linéaire</text><text x="8" y="57">Scan linéaire</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">3869.461 ns/op</text><text x="8" y="97">Index + résolution Bank</text><rect fill="#6e9472" height="25" rx="3" width="2.78" x="220" y="80"></rect><text x="705" y="97">22.919 ns/op</text></svg>

somme-detail ×1 · 1. Retrouver une ligne par son ID

### 2. Recevoir un entier : deux contrats de travail

<svg aria-label="somme-detail ×1 · 2. Recevoir un entier : deux contrats de travail" class="chart" role="img" viewbox="0 0 850 145"><title>somme-detail ×1 · 2. Recevoir un entier : deux contrats de travail</title><desc>Relevé identique : 37.984 ns/op; Changement + précédente : 40.202 ns/op</desc><text class="axis" x="220" y="20">0 → 40.2 ns/op · axe linéaire</text><text x="8" y="57">Relevé identique</text><rect fill="#1b6250" height="25" rx="3" width="444.07" x="220" y="40"></rect><text x="705" y="57">37.984 ns/op</text><text x="8" y="97">Changement + précédente</text><rect fill="#6e9472" height="25" rx="3" width="470.00" x="220" y="80"></rect><text x="705" y="97">40.202 ns/op</text></svg>

somme-detail ×1 · 2. Recevoir un entier : deux contrats de travail

Les temps identique/changement sont affichés comme deux mesures absolues du parcours local, incluant observe, relecture de la ligne par Bank.read_at et calcul d’un digest. Le résultat métier diffère : on ne transforme pas leur rapport en accélération à résultat égal.

### 3. Mettre à jour la source ou ses miroirs

<svg aria-label="somme-detail ×1 · 3. Mettre à jour la source ou ses miroirs" class="chart" role="img" viewbox="0 0 850 385"><title>somme-detail ×1 · 3. Mettre à jour la source ou ses miroirs</title><desc>Source unique · 1 vues : 63.069 ns/op; Miroirs Row96 · 1 vues : 50.090 ns/op; Source unique · 4 vues : 45.654 ns/op; Miroirs Row96 · 4 vues : 65.267 ns/op; Source unique · 16 vues : 46.021 ns/op; Miroirs Row96 · 16 vues : 86.792 ns/op; Source unique · 64 vues : 45.857 ns/op; Miroirs Row96 · 64 vues : 188.679 ns/op</desc><text class="axis" x="220" y="20">0 → 189 ns/op · axe linéaire</text><text x="8" y="57">Source unique · 1 vues</text><rect fill="#1b6250" height="25" rx="3" width="157.11" x="220" y="40"></rect><text x="705" y="57">63.069 ns/op</text><text x="8" y="97">Miroirs Row96 · 1 vues</text><rect fill="#6e9472" height="25" rx="3" width="124.77" x="220" y="80"></rect><text x="705" y="97">50.090 ns/op</text><text x="8" y="137">Source unique · 4 vues</text><rect fill="#c18a40" height="25" rx="3" width="113.73" x="220" y="120"></rect><text x="705" y="137">45.654 ns/op</text><text x="8" y="177">Miroirs Row96 · 4 vues</text><rect fill="#385f7c" height="25" rx="3" width="162.58" x="220" y="160"></rect><text x="705" y="177">65.267 ns/op</text><text x="8" y="217">Source unique · 16 vues</text><rect fill="#8d697b" height="25" rx="3" width="114.64" x="220" y="200"></rect><text x="705" y="217">46.021 ns/op</text><text x="8" y="257">Miroirs Row96 · 16 vues</text><rect fill="#1b6250" height="25" rx="3" width="216.20" x="220" y="240"></rect><text x="705" y="257">86.792 ns/op</text><text x="8" y="297">Source unique · 64 vues</text><rect fill="#6e9472" height="25" rx="3" width="114.23" x="220" y="280"></rect><text x="705" y="297">45.857 ns/op</text><text x="8" y="337">Miroirs Row96 · 64 vues</text><rect fill="#c18a40" height="25" rx="3" width="470.00" x="220" y="320"></rect><text x="705" y="337">188.679 ns/op</text></svg>

somme-detail ×1 · 3. Mettre à jour la source ou ses miroirs

La source partagée reste unique quand le nombre de vues augmente. Le témoin ajoute la copie de Row96 dans un buffer de snapshots gardant le même ID source. Ce ne sont pas des points réinsérés dans un second catalogue avec leurs propres IDs, slots, métadonnées et index. La même fixture avec 2 048 alias et le même buffer de 2 048 copies sont alloués dans chaque variante. Ces boucles ne lisent pas les alias, ne notifient aucun abonné et n’exécutent aucune entrée/sortie ; une courbe plate ne promet donc pas un coût constant de livraison à toutes les vues.

### 4. Lire l’état partagé par une vue

<svg aria-label="somme-detail ×1 · 4. Lire l’état partagé par une vue" class="chart" role="img" viewbox="0 0 850 225"><title>somme-detail ×1 · 4. Lire l’état partagé par une vue</title><desc>Index + résolution Bank · 1 vues : 16.856 ns/op; Index + résolution Bank · 4 vues : 17.619 ns/op; Index + résolution Bank · 16 vues : 19.318 ns/op; Index + résolution Bank · 64 vues : 20.609 ns/op</desc><text class="axis" x="220" y="20">0 → 20.6 ns/op · axe linéaire</text><text x="8" y="57">Index + résolution Bank · 1 vues</text><rect fill="#1b6250" height="25" rx="3" width="384.40" x="220" y="40"></rect><text x="705" y="57">16.856 ns/op</text><text x="8" y="97">Index + résolution Bank · 4 vues</text><rect fill="#6e9472" height="25" rx="3" width="401.80" x="220" y="80"></rect><text x="705" y="97">17.619 ns/op</text><text x="8" y="137">Index + résolution Bank · 16 vues</text><rect fill="#c18a40" height="25" rx="3" width="440.54" x="220" y="120"></rect><text x="705" y="137">19.318 ns/op</text><text x="8" y="177">Index + résolution Bank · 64 vues</text><rect fill="#385f7c" height="25" rx="3" width="470.00" x="220" y="160"></rect><text x="705" y="177">20.609 ns/op</text></svg>

somme-detail ×1 · 4. Lire l’état partagé par une vue

### 5. Parcourir les membres d’une zone

<svg aria-label="somme-detail ×1 · 5. Parcourir les membres d’une zone" class="chart" role="img" viewbox="0 0 850 145"><title>somme-detail ×1 · 5. Parcourir les membres d’une zone</title><desc>Scan des Edge24 : 12205.375 ns/op; Tranche CSR : 85.164 ns/op</desc><text class="axis" x="220" y="20">0 → 1.22e+04 ns/op · axe linéaire</text><text x="8" y="57">Scan des Edge24</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">12205.375 ns/op</text><text x="8" y="97">Tranche CSR</text><rect fill="#6e9472" height="25" rx="3" width="3.28" x="220" y="80"></rect><text x="705" y="97">85.164 ns/op</text></svg>

somme-detail ×1 · 5. Parcourir les membres d’une zone

### Protocole, dimensions et mémoire conservée

Les contrôles sémantiques de la capture réussissent avant chronométrage : identité des lignes, égalité des lectures indexées et linéaires, résolution des alias, snapshots complets avec précédente/types/dates, paquet identique, Null précédent, membres de zone et refus d’observer un alias. Les cas exacts restent dans le JSON brut.

| Paramètre | Valeur de la capture |
| --- | --- |
| Processus indépendants | 3 |
| Rondes par processus | 3 |
| CPU / mémoire conteneur / réseau | 1 / 512m / none |
| Compilation | --edition=2024 -D warnings -C opt-level=s -C codegen-units=1 |
| Image de développement | sha256:40c4e2a8d249be4d12e160ccffe94df1642aeef82cc787a0a3db606f70abbc53 |

Le tableau de détail conserve médiane, minimum et maximum des échantillons. Un p95 sur ces quelques rondes est un résumé d’échantillons, jamais le p95 d’une API en charge. La chauffe, la création des Bank, index et CSR, les fixtures et les vérifications sémantiques sont hors des boucles mesurées. Le scan de zone et le CSR parcourent la même liste logique de membres et additionnent leurs slots sans allouer de résultat ; les durées sont par requête, sans les diviser par le nombre de membres. Pour le fanout, une opération met à jour une source avec ses vues ; pour la lecture, une opération lit une valeur. Les réservations de mémoire et les buffers nécessaires à leur construction restent à budgéter même si leur construction n’entre pas dans ces chronomètres. La construction massive de la fixture utilise un remplissage dédié qui évite les recherches de slots libres de insert ; elle ne qualifie donc pas les performances de création massive par cette API.

| Projection de formes | Canoniques | Nœuds physiques | Alias projetés | Alias du Bank mesuré | Vec utiles, octets | Vec réservés, octets | Bank alloué avant CSR, octets | Buffer snapshots réservé, octets |
| --- | --- | --- | --- | --- | --- | --- | --- | --- |
| a-principal ×1 | 2 258 | 206 | 986 | 2 048 | 703 888 | 703 888 | 736 528 | 196 608 |
| b-principal ×1 | 3 121 | 290 | 1 278 | 2 048 | 871 584 | 871 584 | 882 712 | 196 608 |
| somme-principal ×1 | 5 307 | 496 | 2 264 | 2 048 | 1 291 296 | 1 291 296 | 1 389 224 | 196 608 |
| a-detail ×1 | 6 165 | 206 | 986 | 2 048 | 1 454 032 | 1 454 032 | 1 532 168 | 196 608 |
| b-detail ×1 | 7 779 | 290 | 1 278 | 2 048 | 1 765 920 | 1 765 920 | 1 804 520 | 196 608 |
| somme-detail ×1 | 13 872 | 496 | 2 264 | 2 048 | 2 935 776 | 2 935 776 | 3 106 672 | 196 608 |
| somme-detail ×10 | 138 720 | 4 960 | 22 640 | 2 048 | 26 906 592 | 26 906 592 | 27 980 528 | 196 608 |
| somme-detail ×100 | 1 387 200 | 49 600 | 226 400 | 2 048 | 266 614 752 | 266 614 752 | 268 920 304 | 196 608 |

Les deux colonnes Vec viennent des structures effectivement construites, CSR compris. La colonne Bank alloué compte les demandes à l’allocateur avant le CSR (Vec et HashMap) ; elle recouvre une partie des colonnes Vec et ne doit pas leur être ajoutée. Le buffer de snapshots est séparé. Les colonnes Vec excluent les octets des buckets/contrôles du HashMap ; la colonne Bank alloué inclut ses allocations réservées. Aucune de ces colonnes n’inclut le surcoût d’allocateur, les piles et les temporaires de construction : aucune n’est un total mémoire du moteur ou un RSS. Les tailles projetées des alias ne sont pas toutes matérialisées : le Bank instrumente 32 sources avec 64 alias chacune, soit 2 048 vues, pour mesurer les fanouts 1/4/16/64. Les canoniques suivent la dimension annoncée ; le JSON donne la construction exacte et distingue les alias projetés de ces alias instrumentés. Le buffer de miroirs réserve aussi 2 048 × 96 = 196 608 octets d’éléments utiles, à côté du Bank, dans toutes les variantes. Alias32 + slot + métadonnée demande 80 octets utiles par vue dans le modèle, tandis qu’un snapshot Row96 ne représente que ses 96 octets d’éléments : ces périmètres différents ne prouvent aucun gain de mémoire entre deux catalogues complets.

Toutes les mesures d’opérations et compteurs d’allocation

| Projection | Opération | Variante | Vues | Médiane, ns/op | Min–max, ns/op | Allocations/op | Octets demandés/op |
| --- | --- | --- | --- | --- | --- | --- | --- |
| a-principal ×1 | lookup | Scan linéaire | — | 398.109 | 384.109–526.359 | 0 | 0 |
| a-principal ×1 | lookup | Index + résolution Bank | — | 22.873 | 22.675–45.903 | 0 | 0 |
| a-principal ×1 | observe | Relevé identique | — | 38.971 | 37.842–46.793 | 0 | 0 |
| a-principal ×1 | observe | Changement + précédente | — | 40.202 | 38.869–73.537 | 0 | 0 |
| a-principal ×1 | fanout_update | Source unique | 1 | 57.129 | 47.444–242.594 | 0 | 0 |
| a-principal ×1 | fanout_update | Miroirs Row96 | 1 | 52.368 | 51.839–60.263 | 0 | 0 |
| a-principal ×1 | alias_read | Index + résolution Bank | 1 | 15.930 | 15.452–18.290 | 0 | 0 |
| a-principal ×1 | fanout_update | Source unique | 4 | 49.846 | 47.566–160.480 | 0 | 0 |
| a-principal ×1 | fanout_update | Miroirs Row96 | 4 | 67.667 | 66.040–92.041 | 0 | 0 |
| a-principal ×1 | alias_read | Index + résolution Bank | 4 | 16.124 | 15.686–20.223 | 0 | 0 |
| a-principal ×1 | fanout_update | Source unique | 16 | 48.055 | 47.485–156.412 | 0 | 0 |
| a-principal ×1 | fanout_update | Miroirs Row96 | 16 | 88.744 | 87.484–553.628 | 0 | 0 |
| a-principal ×1 | alias_read | Index + résolution Bank | 16 | 17.293 | 16.805–48.208 | 0 | 0 |
| a-principal ×1 | fanout_update | Source unique | 64 | 62.866 | 47.607–250.000 | 0 | 0 |
| a-principal ×1 | fanout_update | Miroirs Row96 | 64 | 190.552 | 186.523–336.222 | 0 | 0 |
| a-principal ×1 | alias_read | Index + résolution Bank | 64 | 21.800 | 18.066–46.254 | 0 | 0 |
| a-principal ×1 | zone_members | Scan des Edge24 | — | 3467.445 | 3276.359–47325.727 | 0 | 0 |
| a-principal ×1 | zone_members | Tranche CSR | — | 66.670 | 66.294–1144.233 | 0 | 0 |
| b-principal ×1 | lookup | Scan linéaire | — | 583.008 | 533.203–11696.586 | 0 | 0 |
| b-principal ×1 | lookup | Index + résolution Bank | — | 22.446 | 22.207–814.075 | 0 | 0 |
| b-principal ×1 | observe | Relevé identique | — | 42.053 | 37.465–130.940 | 0 | 0 |
| b-principal ×1 | observe | Changement + précédente | — | 42.511 | 39.225–142.883 | 0 | 0 |
| b-principal ×1 | fanout_update | Source unique | 1 | 62.175 | 45.288–616.900 | 0 | 0 |
| b-principal ×1 | fanout_update | Miroirs Row96 | 1 | 65.267 | 49.315–309.732 | 0 | 0 |
| b-principal ×1 | alias_read | Index + résolution Bank | 1 | 28.178 | 22.034–225.718 | 0 | 0 |
| b-principal ×1 | fanout_update | Source unique | 4 | 69.376 | 48.177–8133.198 | 0 | 0 |
| b-principal ×1 | fanout_update | Miroirs Row96 | 4 | 80.729 | 62.907–72365.863 | 0 | 0 |
| b-principal ×1 | alias_read | Index + résolution Bank | 4 | 17.069 | 15.686–51.870 | 0 | 0 |
| b-principal ×1 | fanout_update | Source unique | 16 | 47.119 | 45.166–59.285 | 0 | 0 |
| b-principal ×1 | fanout_update | Miroirs Row96 | 16 | 84.717 | 83.943–89.437 | 0 | 0 |
| b-principal ×1 | alias_read | Index + résolution Bank | 16 | 17.456 | 16.744–3255.058 | 0 | 0 |
| b-principal ×1 | fanout_update | Source unique | 64 | 47.607 | 45.207–2551.751 | 0 | 0 |
| b-principal ×1 | fanout_update | Miroirs Row96 | 64 | 216.227 | 180.176–297.199 | 0 | 0 |
| b-principal ×1 | alias_read | Index + résolution Bank | 64 | 20.874 | 17.893–30.121 | 0 | 0 |
| b-principal ×1 | zone_members | Scan des Edge24 | — | 4195.625 | 3954.094–37676.656 | 0 | 0 |
| b-principal ×1 | zone_members | Tranche CSR | — | 86.070 | 82.123–3922.272 | 0 | 0 |
| somme-principal ×1 | lookup | Scan linéaire | — | 1285.148 | 1098.305–2193.031 | 0 | 0 |
| somme-principal ×1 | lookup | Index + résolution Bank | — | 23.020 | 22.349–153.966 | 0 | 0 |
| somme-principal ×1 | observe | Relevé identique | — | 41.321 | 39.073–64.697 | 0 | 0 |
| somme-principal ×1 | observe | Changement + précédente | — | 43.314 | 39.225–61.656 | 0 | 0 |
| somme-principal ×1 | fanout_update | Source unique | 1 | 51.147 | 45.735–73.608 | 0 | 0 |
| somme-principal ×1 | fanout_update | Miroirs Row96 | 1 | 54.442 | 49.805–262.084 | 0 | 0 |
| somme-principal ×1 | alias_read | Index + résolution Bank | 1 | 16.856 | 16.073–26.164 | 0 | 0 |
| somme-principal ×1 | fanout_update | Source unique | 4 | 47.525 | 45.735–69.458 | 0 | 0 |
| somme-principal ×1 | fanout_update | Miroirs Row96 | 4 | 65.511 | 64.249–168.944 | 0 | 0 |
| somme-principal ×1 | alias_read | Index + résolution Bank | 4 | 16.622 | 16.510–17.090 | 0 | 0 |
| somme-principal ×1 | fanout_update | Source unique | 16 | 46.874 | 45.695–82.071 | 0 | 0 |
| somme-principal ×1 | fanout_update | Miroirs Row96 | 16 | 89.152 | 85.001–308.593 | 0 | 0 |
| somme-principal ×1 | alias_read | Index + résolution Bank | 16 | 17.720 | 17.080–103.261 | 0 | 0 |
| somme-principal ×1 | fanout_update | Source unique | 64 | 47.241 | 45.654–239.786 | 0 | 0 |
| somme-principal ×1 | fanout_update | Miroirs Row96 | 64 | 196.655 | 182.861–643.513 | 0 | 0 |
| somme-principal ×1 | alias_read | Index + résolution Bank | 64 | 19.338 | 18.850–235.666 | 0 | 0 |
| somme-principal ×1 | zone_members | Scan des Edge24 | — | 6005.188 | 5658.844–21989.203 | 0 | 0 |
| somme-principal ×1 | zone_members | Tranche CSR | — | 87.036 | 84.055–1484.605 | 0 | 0 |
| a-detail ×1 | lookup | Scan linéaire | — | 1394.203 | 1359.047–1627.602 | 0 | 0 |
| a-detail ×1 | lookup | Index + résolution Bank | — | 23.936 | 22.705–24.383 | 0 | 0 |
| a-detail ×1 | observe | Relevé identique | — | 40.517 | 37.892–45.512 | 0 | 0 |
| a-detail ×1 | observe | Changement + précédente | — | 40.873 | 38.004–44.881 | 0 | 0 |
| a-detail ×1 | fanout_update | Source unique | 1 | 62.784 | 45.817–74.463 | 0 | 0 |
| a-detail ×1 | fanout_update | Miroirs Row96 | 1 | 50.699 | 49.927–65.959 | 0 | 0 |
| a-detail ×1 | alias_read | Index + résolution Bank | 1 | 15.788 | 15.706–23.020 | 0 | 0 |
| a-detail ×1 | fanout_update | Source unique | 4 | 45.573 | 45.369–51.920 | 0 | 0 |
| a-detail ×1 | fanout_update | Miroirs Row96 | 4 | 67.871 | 64.372–78.694 | 0 | 0 |
| a-detail ×1 | alias_read | Index + résolution Bank | 4 | 16.052 | 15.859–17.853 | 0 | 0 |
| a-detail ×1 | fanout_update | Source unique | 16 | 45.938 | 45.369–57.129 | 0 | 0 |
| a-detail ×1 | fanout_update | Miroirs Row96 | 16 | 86.425 | 84.960–105.875 | 0 | 0 |
| a-detail ×1 | alias_read | Index + résolution Bank | 16 | 20.284 | 16.724–26.072 | 0 | 0 |
| a-detail ×1 | fanout_update | Source unique | 64 | 47.729 | 42.562–65.999 | 0 | 0 |
| a-detail ×1 | fanout_update | Miroirs Row96 | 64 | 198.404 | 184.772–236.490 | 0 | 0 |
| a-detail ×1 | alias_read | Index + résolution Bank | 64 | 23.844 | 18.351–29.429 | 0 | 0 |
| a-detail ×1 | zone_members | Scan des Edge24 | — | 6416.648 | 6258.125–6927.398 | 0 | 0 |
| a-detail ×1 | zone_members | Tranche CSR | — | 69.753 | 68.512–149.230 | 0 | 0 |
| b-detail ×1 | lookup | Scan linéaire | — | 2050.125 | 1835.930–4764.312 | 0 | 0 |
| b-detail ×1 | lookup | Index + résolution Bank | — | 24.058 | 22.486–42.613 | 0 | 0 |
| b-detail ×1 | observe | Relevé identique | — | 39.886 | 37.597–45.542 | 0 | 0 |
| b-detail ×1 | observe | Changement + précédente | — | 40.171 | 39.012–79.122 | 0 | 0 |
| b-detail ×1 | fanout_update | Source unique | 1 | 51.270 | 45.410–70.964 | 0 | 0 |
| b-detail ×1 | fanout_update | Miroirs Row96 | 1 | 60.913 | 49.438–154.459 | 0 | 0 |
| b-detail ×1 | alias_read | Index + résolution Bank | 1 | 16.469 | 15.920–22.939 | 0 | 0 |
| b-detail ×1 | fanout_update | Source unique | 4 | 45.573 | 45.328–121.907 | 0 | 0 |
| b-detail ×1 | fanout_update | Miroirs Row96 | 4 | 70.882 | 63.313–84.676 | 0 | 0 |
| b-detail ×1 | alias_read | Index + résolution Bank | 4 | 16.937 | 16.510–22.837 | 0 | 0 |
| b-detail ×1 | fanout_update | Source unique | 16 | 62.622 | 45.247–63.477 | 0 | 0 |
| b-detail ×1 | fanout_update | Miroirs Row96 | 16 | 88.297 | 84.310–105.835 | 0 | 0 |
| b-detail ×1 | alias_read | Index + résolution Bank | 16 | 19.216 | 17.690–34.912 | 0 | 0 |
| b-detail ×1 | fanout_update | Source unique | 64 | 51.961 | 45.328–279.541 | 0 | 0 |
| b-detail ×1 | fanout_update | Miroirs Row96 | 64 | 223.754 | 183.349–1009.438 | 0 | 0 |
| b-detail ×1 | alias_read | Index + résolution Bank | 64 | 35.014 | 19.267–125.071 | 0 | 0 |
| b-detail ×1 | zone_members | Scan des Edge24 | — | 7772.117 | 7364.234–12138.641 | 0 | 0 |
| b-detail ×1 | zone_members | Tranche CSR | — | 88.033 | 84.350–292.805 | 0 | 0 |
| somme-detail ×1 | lookup | Scan linéaire | — | 3869.461 | 3582.672–5070.625 | 0 | 0 |
| somme-detail ×1 | lookup | Index + résolution Bank | — | 22.919 | 22.659–38.315 | 0 | 0 |
| somme-detail ×1 | observe | Relevé identique | — | 37.984 | 37.191–40.191 | 0 | 0 |
| somme-detail ×1 | observe | Changement + précédente | — | 40.202 | 38.544–139.261 | 0 | 0 |
| somme-detail ×1 | fanout_update | Source unique | 1 | 63.069 | 46.062–63.924 | 0 | 0 |
| somme-detail ×1 | fanout_update | Miroirs Row96 | 1 | 50.090 | 49.397–148.600 | 0 | 0 |
| somme-detail ×1 | alias_read | Index + résolution Bank | 1 | 16.856 | 16.785–23.549 | 0 | 0 |
| somme-detail ×1 | fanout_update | Source unique | 4 | 45.654 | 45.491–134.928 | 0 | 0 |
| somme-detail ×1 | fanout_update | Miroirs Row96 | 4 | 65.267 | 64.128–72.917 | 0 | 0 |
| somme-detail ×1 | alias_read | Index + résolution Bank | 4 | 17.619 | 16.948–18.605 | 0 | 0 |
| somme-detail ×1 | fanout_update | Source unique | 16 | 46.021 | 45.573–59.245 | 0 | 0 |
| somme-detail ×1 | fanout_update | Miroirs Row96 | 16 | 86.792 | 84.310–116.251 | 0 | 0 |
| somme-detail ×1 | alias_read | Index + résolution Bank | 16 | 19.318 | 17.670–28.280 | 0 | 0 |
| somme-detail ×1 | fanout_update | Source unique | 64 | 45.857 | 45.532–70.108 | 0 | 0 |
| somme-detail ×1 | fanout_update | Miroirs Row96 | 64 | 188.679 | 182.169–310.140 | 0 | 0 |
| somme-detail ×1 | alias_read | Index + résolution Bank | 64 | 20.609 | 18.839–32.766 | 0 | 0 |
| somme-detail ×1 | zone_members | Scan des Edge24 | — | 12205.375 | 11701.461–12920.211 | 0 | 0 |
| somme-detail ×1 | zone_members | Tranche CSR | — | 85.164 | 84.147–88.145 | 0 | 0 |
| somme-detail ×10 | lookup | Scan linéaire | — | 53326.614 | 46646.807–58328.053 | 0 | 0 |
| somme-detail ×10 | lookup | Index + résolution Bank | — | 23.443 | 22.491–67.932 | 0 | 0 |
| somme-detail ×10 | observe | Relevé identique | — | 38.981 | 37.771–65.877 | 0 | 0 |
| somme-detail ×10 | observe | Changement + précédente | — | 40.578 | 37.638–47.780 | 0 | 0 |
| somme-detail ×10 | fanout_update | Source unique | 1 | 63.436 | 46.021–67.424 | 0 | 0 |
| somme-detail ×10 | fanout_update | Miroirs Row96 | 1 | 50.537 | 50.171–84.025 | 0 | 0 |
| somme-detail ×10 | alias_read | Index + résolution Bank | 1 | 17.771 | 16.947–23.427 | 0 | 0 |
| somme-detail ×10 | fanout_update | Source unique | 4 | 49.072 | 45.857–194.213 | 0 | 0 |
| somme-detail ×10 | fanout_update | Miroirs Row96 | 4 | 65.633 | 64.697–118.896 | 0 | 0 |
| somme-detail ×10 | alias_read | Index + résolution Bank | 4 | 18.026 | 17.812–18.351 | 0 | 0 |
| somme-detail ×10 | fanout_update | Source unique | 16 | 62.663 | 46.062–64.087 | 0 | 0 |
| somme-detail ×10 | fanout_update | Miroirs Row96 | 16 | 86.589 | 86.141–101.603 | 0 | 0 |
| somme-detail ×10 | alias_read | Index + résolution Bank | 16 | 20.803 | 20.172–29.368 | 0 | 0 |
| somme-detail ×10 | fanout_update | Source unique | 64 | 46.387 | 45.817–123.128 | 0 | 0 |
| somme-detail ×10 | fanout_update | Miroirs Row96 | 64 | 197.265 | 186.198–224.039 | 0 | 0 |
| somme-detail ×10 | alias_read | Index + résolution Bank | 64 | 32.776 | 22.013–60.302 | 0 | 0 |
| somme-detail ×10 | zone_members | Scan des Edge24 | — | 107992.286 | 104719.964–113822.643 | 0 | 0 |
| somme-detail ×10 | zone_members | Tranche CSR | — | 86.802 | 83.180–98.093 | 0 | 0 |
| somme-detail ×100 | lookup | Scan linéaire | — | 1133340.875 | 1096908.625–1452840.000 | 0 | 0 |
| somme-detail ×100 | lookup | Index + résolution Bank | — | 24.750 | 23.366–27.832 | 0 | 0 |
| somme-detail ×100 | observe | Relevé identique | — | 40.944 | 37.872–44.240 | 0 | 0 |
| somme-detail ×100 | observe | Changement + précédente | — | 43.315 | 39.134–121.216 | 0 | 0 |
| somme-detail ×100 | fanout_update | Source unique | 1 | 65.348 | 46.143–127.156 | 0 | 0 |
| somme-detail ×100 | fanout_update | Miroirs Row96 | 1 | 51.432 | 50.130–74.707 | 0 | 0 |
| somme-detail ×100 | alias_read | Index + résolution Bank | 1 | 18.544 | 17.751–21.881 | 0 | 0 |
| somme-detail ×100 | fanout_update | Source unique | 4 | 46.183 | 45.735–104.451 | 0 | 0 |
| somme-detail ×100 | fanout_update | Miroirs Row96 | 4 | 66.568 | 65.104–212.810 | 0 | 0 |
| somme-detail ×100 | alias_read | Index + résolution Bank | 4 | 28.717 | 20.803–75.043 | 0 | 0 |
| somme-detail ×100 | fanout_update | Source unique | 16 | 59.245 | 45.776–97.331 | 0 | 0 |
| somme-detail ×100 | fanout_update | Miroirs Row96 | 16 | 92.407 | 76.782–111.491 | 0 | 0 |
| somme-detail ×100 | alias_read | Index + résolution Bank | 16 | 25.523 | 20.274–38.828 | 0 | 0 |
| somme-detail ×100 | fanout_update | Source unique | 64 | 46.753 | 46.103–63.272 | 0 | 0 |
| somme-detail ×100 | fanout_update | Miroirs Row96 | 64 | 193.766 | 190.592–226.115 | 0 | 0 |
| somme-detail ×100 | alias_read | Index + résolution Bank | 64 | 31.616 | 30.314–86.985 | 0 | 0 |
| somme-detail ×100 | zone_members | Scan des Edge24 | — | 1100893.000 | 1024799.250–1711641.500 | 0 | 0 |
| somme-detail ×100 | zone_members | Tranche CSR | — | 84.523 | 83.343–87.656 | 0 | 0 |

Les compteurs d’allocation concernent uniquement les opérations délimitées par le banc ; zéro allocation dans une boucle ne signifie pas zéro mémoire réservée, ni zéro copie, ni zéro travail dans le futur Hub.

### Reproduire et vérifier le périmètre

- [Protocole et commande de reproduction](../../../tests/benchmarks/memoire-structure-v6/operations-banc/README.md)

- [Microkernels Rust, contrôles et frontières des chronomètres](../../../tests/benchmarks/memoire-structure-v6/operations-banc/main.rs)

- [Lanceur : processus indépendants et agrégation](../../../tests/benchmarks/memoire-structure-v6/operations-banc/executer.py)

- [Résultats bruts, échantillons et empreintes des sources](../../../tests/benchmarks/memoire-structure-v6/operations-banc/sorties/resultats.json)

### Ce que ces chronomètres ne démontrent pas

- Le jeu de lookup contient 16 à 128 IDs canoniques existants, répétés par le chemin indexé. Les 32 sources et leurs vues restent petites et chaudes même quand l’arène grandit ; aucune fréquence de défauts de cache en charge aléatoire complète n’est mesurée.

- La zone contient au plus 256 membres directs. Ses IDs synthétiques denses permettent au scan de convertir ID−1 en slot, sans recherche HashMap supplémentaire ; des IDs durables arbitraires demandent une stratégie de correspondance.

- Instant mesure du temps écoulé, sans compter les cycles CPU. Le quota d’un CPU et les neuf rondes n’isolent ni les caches, ni l’ordonnancement de la VM et de l’hôte.

- Le compteur GlobalAlloc mesure les appels réussis et les octets demandés. Son instrumentation atomique peut perturber les chemins qui allouent ; elle ne mesure pas la fragmentation ou la résidence des pages.

- Une arène exécutée à ×100 qualifie ce microbanc de taille ; elle ne relève aucune limite du produit et ne prouve ni les notifications, ni les transports, ni la latence d’une maison complète.

Le protocole complet et les limites exactes de la capture sont conservés dans les fichiers liés ci-dessus.

Ces nouvelles mesures utilisent le contrat V6 avec précédente valeur. Les mesures V2–V5 restent des campagnes historiques de leurs propres implémentations. Les calculs de budget A/B/somme restent distincts de ces durées : aucune ancienne courbe ne mesure automatiquement ce nouveau contrat.

<a id="alignement"></a>

Catalogue mémoire / V6

## 96 ou 128 octets : alignement, mémoire et vitesse.

Partager une ligne de cache n’écrase aucune donnée. Le coût apparaît lorsque plusieurs cœurs travaillent sur cette même ligne. Nous avons comparé la taille des tableaux, leur mémoire réelle et la vitesse de six rangements, puis testé des écrivains concurrents.

**Nouvelle campagne mesurée, sans appareil.** Les noyaux de rangement conservent le même courant, précédent distinct, deux dates et contraintes. La sonde concurrente utilise des mots atomiques : elle étudie le partage de cache, sans remplacer le verrou ni prouver une migration du Hub.

Cache annoncé par l’hôte : **128 octets**. L’invité Linux ne publie pas ici sa géométrie de cache. Quatre vCPU sont disponibles ; les threads sont fixés aux CPU logiques 0–3 et leur placement est contrôlé. Cela n’isole pas les cœurs physiques de l’hôte.

### Voir exactement ce qui partage une ligne de cache

Géométrie illustrée

<a id="alignment-geometry"></a>

Ces schémas supposent une base à zéro, alignée sur la taille de cache sélectionnée. Le réglage 64 illustre une autre géométrie : les mesures n’ont pas été réalisées sur une machine à cache de 64 octets. Aligner le début d’un tableau ne change pas le pas de ses éléments de 96 octets. En Rust, le pas d’un tableau est `size_of` ; un type de 96 octets auquel on impose un alignement de 64 ou 128 atteint ici 128 octets. [Règles Rust de taille et d’alignement](https://doc.rust-lang.org/reference/type-layout.html).

### Le coût par objet, avant l’index ID et les contenus variables

| Rangement | État + contraintes | Méta | Slot | Total utile / canonique |
| --- | --- | --- | --- | --- |
| 96 compact | 96 | 32 à côté | 16 | 144 octets |
| 96, blocs de quatre alignés 128 | 96 | 32 à côté | 16 | 144 + au plus 3 lignes réservées en fin de tableau |
| 128 avec remplissage | 128 dont 32 inutilisés | 32 à côté | 16 | 176 octets |
| 128 avec Meta32 intégrée | 96 + Meta32 dans la même ligne | déjà comprise | 16 | 144 octets |
| Chaud/froid séparés | 32 + 32 + 32 | 32 à côté | 16 | 144 octets |
| Alias existant, inchangé | Alias32 : 32 | 32 | 16 | 80 octets |

**128 avec remplissage ajoute 33,3 % à la seule table des lignes, mais 22,2 % au socle 144 → 176.** Intégrer les 32 octets de métadonnées déjà nécessaires garde au contraire le total utile à 144. Les réservations exactes, l’index et les pages anonymes mesurées sont affichés ci-dessous ; aucun de ces nombres n’est le coût de tout le moteur.

### Mémoire et vitesse sur les mêmes charges

Projection des formes Home Assistant

Opération mesurée

<a id="alignment-serial-chart"></a>

<a id="alignment-memory"></a>

Les deux inventaires A/B, leur somme et leurs formes détaillées déterminent seulement les dimensions. Les noyaux emploient des entiers synthétiques ; ils ne rejouent pas les valeurs et intégrations HA. Chaque variante conserve les mêmes informations, les mêmes requêtes et le même index. Le bloc aligné de quatre ajoute son arithmétique d’accès. La séparation chaud/froid garde ici Numeric32 sur chaque ligne pour comparer une information égale ; ce n’est pas la variante à annexes numériques clairsemées de l’ancien budget. Cold32 porte encore la révision et les flags : une mise à jour de l’état touche donc aussi cette table, qui n’est pas entièrement froide en écriture.

Sur 1,387,200 lignes : parcours des états, 96 compact **1.839 ns**, 128 aligné **6.537 ns**, chaud/froid **1.318 ns**. Lire état + méta donne **6.446 ns** pour 96 + méta séparée et **4.340 ns** pour la méta intégrée. Ce sont les médianes de cette campagne ; les étendues min–max restent visibles. Aucun classement universel ne découle de ces résultats.

### Écritures concurrentes : le placement compte aussi

Écrivains

Travail par point

<a id="alignment-parallel-chart"></a>

<a id="alignment-parallel-table"></a>

**Alternés** : les threads écrivent des points voisins. **Par blocs** : chaque thread possède sa tranche contiguë, avec frontières par groupes de 256 points. Le nombre d’opérations est identique. Ces durées sont divisées par toutes les opérations de tous les threads : elles expriment le débit agrégé, pas la latence d’une commande. La sonde normale ne touche que courant, précédent et deux dates ; le stress écrit aussi les données froides et n’est pas une mise à jour domotique normale.

Les Hot32 naturels ne garantissent pas un début de tableau aligné sur le cache : quelques bordures de tranches peuvent encore partager une ligne. La répartition par blocs réduit l’exposition dans ces mesures, sans prouver son absence absolue. Pour garantir des frontières isolées, il faut aussi aligner la base et les limites des tranches sur la géométrie cible.

Avec quatre écrivains, les états Hot32 groupés donnent une médiane de **3.778 ns/op** en alternance et **0.384 ns/op** par blocs. Isoler chaque état dans 128 octets donne **0.397 ns/op** en alternance, mais consomme quatre fois la place du seul Hot32. Le placement par blocs évite ce remplissage dans cette sonde. Ces observations sont compatibles avec un effet de partage de cache ; aucun compteur matériel d’invalidation n’a été mesuré.

### Que mettre dans les 32 octets supplémentaires ?

**La piste la plus utile à qualifier est Meta32 intégrée.** Elle déplace une donnée déjà prévue au lieu d’en inventer une nouvelle. Le tableau séparé de métadonnées canoniques doit alors être supprimé pour obtenir l’économie ; les alias gardent leur rangement propre.

```text
#[repr(C, align(128))]
struct Ligne128 {
    etat: Row96,    // 0..96 : mêmes informations qu’aujourd’hui
    meta: Meta32,   // 96..128 : huit références u32 déjà prévues
}                  // 128 utiles, aucune réserve vide
```

| Les huit références de Meta32 | À quoi elles servent |
| --- | --- |
| label / native_key | Nom choisi et clé native, vers leurs pools partagés. |
| location / policy | Lieu et politique ; les protections physiques restent celles du Hub. |
| read_plan / write_plan | Plans déterministes de lecture et d’écriture. |
| executable / extra | Contrat exécutable et extension typée, selon le contrat final. |

La valeur précédente et les deux dates sont déjà dans Row96 : les répéter gaspillerait cette place. Ajouter systématiquement un historique, un mutex ou une commande souhaitée n’est pas justifié par ces tests. Les données variables, historiques et commandes en attente gardent leur budget séparé. Des références d’exécution supplémentaires ne se justifient que sur les points qui les utilisent, avec un contrat et des mesures.

### Choix à retenir après ces essais

| Charge dominante | Piste | Avantage / limite |
| --- | --- | --- |
| Écriture centralisée et parcours séquentiels | Garder 96 compact comme référence. | Pas de taxe de remplissage ; le multicœur réel du Hub reste à qualifier. |
| Lecture fréquente de la valeur avec son contexte | Qualifier 128 alignés avec Meta32 intégrée. | Même socle 144 ; métadonnées plus proches. Migration des slots et compactions à développer. |
| Parcours massifs du seul état | Chaud/froid séparés. | Plus dense pour le chaud ; accès complet et mises à jour touchent plusieurs tables. |
| Plusieurs écrivains | Propriétaire unique et tranches par écrivain. | Évite les voisins écrits en alternance. Une zone logique chevauchante ne suffit pas à garantir cette propriété. |
| Isoler chaque point sans contenu utile en plus | 128 avec remplissage seulement si un besoin mesuré le justifie. | Mémoire supplémentaire et scans parfois plus lents ; pas de passage global automatique. |

Ces résultats ne changent pas encore le stockage du Hub. Il faut publier les index et slots cohérents lors des déplacements ; une future ligne intégrant Meta32 doit y accéder par indice stable, sans conserver de pointeur de Vec. Le précédent reste partagé par les alias. Un écrivain par tranche impose une règle explicite lors des compactions.

Protocole, preuves et reproduction

| Contrôle | Capture |
| --- | --- |
| Tailles et sémantique | 6 variantes séquentielles et 5 formes atomiques ; transition comparée au vrai Bank. |
| Mesures | 336 groupes × 9 rondes ; 3 processus indépendants × 3 rondes. |
| Résultats identiques | 540 groupes de checksums comparés entre rangements. |
| Environnement | 4 vCPU, affinités 0-3, mémoire 768m, réseau none. |
| Compilation | --edition=2024 -D warnings -C opt-level=3 -C codegen-units=1 |
| Image figée | sha256:b1d5dd5a22a09404d3e798c0cf051b689077360374eb505fa5bb93c479693d87 |

Le compilateur est à optimisation 3 pour cette campagne ; les anciens bancs utilisaient une optimisation de taille. L’accès ID emploie un index commun vers une position, sans tous les contrôles de génération et d’incarnation du Bank. Les valeurs absolues de ces campagnes ne sont pas interchangeables. Les scans et requêtes sont chauffés ; l’ordre des variantes est inversé au deuxième processus. Les fils concurrents, leurs tableaux et leurs barrières sont préparés avant le chronomètre ; libération et attente des barrières restent incluses. Les mots atomiques relaxés évitent une course mémoire mais ne rendent pas une observation complète atomique. Les temps de construction, garde, réseau, journal et notifications ne sont pas couverts.

Sources et résultats : [protocole et commande](../../../tests/benchmarks/memoire-structure-v6/alignement-banc/README.md) · [Rust du banc](../../../tests/benchmarks/memoire-structure-v6/alignement-banc/main.rs) · [JSON complet](../../../tests/benchmarks/memoire-structure-v6/alignement-banc/sorties/resultats.json) · [échantillons bruts](../../../tests/benchmarks/memoire-structure-v6/alignement-banc/sorties/echantillons.jsonl). Les mesures sont locales au nouvel environnement Linux ARM64 virtualisé, pas une validation d’autres processeurs ni du moteur complet.

<a id="reponse"></a>

Catalogue mémoire / V6

## Une donnée, une identité, plusieurs vues.

La proposition range les objets dans des arènes typées, retrouve chaque objet par son ID durable et partage les états au travers d’alias. La ligne de 96 octets reste le point de départ recommandé ; slots, métadonnées, graphes et textes ont leur propre budget.

**Choix de référence : Row96 + Alias32 + slots générationnels.** Un canonique occupe déjà **144 octets** avec son slot et sa métadonnée ; un alias **80 octets**. Index, relations, chaînes, schémas et exécution s’ajoutent. Ces nombres ne sont pas des totaux RSS.

Dans les fiches d’organisation et d’action, les champs d’observation et la réserve numérique peuvent être absents mais restent alloués avec A. Ils ne signifient pas une mesure zéro. Une action autonome ne crée pas une valeur observée « bouton pressé » : ses exécutions et résultats vivent dans le journal et les enveloppes d’exécution. Un alias lit la valeur courante, la précédente et les deux dates de sa source, sans copie.

| Aujourd’hui dans Moli | V6 proposée et éprouvée isolément | Ce qui reste à livrer |
| --- | --- | --- |
| Hub typé : appareils, spécifications et échantillons dans ses collections Rust ; labels séparés ; accès sous verrou. | Vec<Row96>, Vec<Alias32>, Vec<GlobalSlot16>, Vec<Meta32> et HashMap<ID, Handle8>. | Migration du Hub, persistance, transactions, concurrence et mesure du moteur réellement migré. |
| Profils déjà compilés, validation, garde, journal et pilotes existants. | Références compactes vers contrats et plans partagés ; intentions de commandes sans effet physique. | Raccorder ces références au Hub sans contourner ses validations. |
| V2–V4 : microbancs ; V5 : adaptateurs devant le vrai Hub. | V6 : layouts réels, modèle structurel sûr et budgets explicites. | Les anciennes mesures ne deviennent pas des performances mesurées du stockage V6. |

<a id="organisation"></a>

Catalogue mémoire / V6

## La hiérarchie contient ; les zones relient.

<svg aria-label="Arborescence et deux zones transverses" role="img" viewbox="0 0 940 350"><title>Organisation : la zone référence, elle ne copie pas</title><g fill="none" stroke="#6c8274" stroke-width="2"><path d="M90 62V280M90 122H240V280M240 180H410V280M410 240H605"></path><path d="M90 280H240M240 280H410M410 280H605"></path><path d="M800 105C740 105 740 180 480 180M800 145C750 145 740 240 660 240" stroke="#b67c30" stroke-dasharray="6 5"></path><path d="M800 295C740 295 740 180 480 180" stroke="#4e7887" stroke-dasharray="6 5"></path></g><g fill="#e0e9da" stroke="#9daf9d"><rect height="44" rx="6" width="160" x="25" y="22"></rect><rect height="44" rx="6" width="170" x="155" y="100"></rect><rect height="44" rx="6" width="170" x="320" y="158"></rect><rect height="44" rx="6" width="210" x="510" y="218"></rect><rect height="44" rx="6" width="210" x="510" y="273"></rect><rect height="44" rx="6" width="180" x="25" y="290"></rect></g><g fill="#213f34" font-size="16"><text x="42" y="50">Famille → Maison</text><text x="173" y="128">Étage facultatif</text><text x="343" y="186">Pièce</text><text x="526" y="246">Physique → valeur/action</text><text x="526" y="301">Virtuel → alias/calcul</text><text x="40" y="318">Pièce sans étage</text><text x="780" y="95">Zone A</text><text x="780" y="138">Zone B</text><text x="766" y="287">Géozone ≠ zone</text></g></svg>

Famille → maison → étage facultatif → pièce organise les objets. Un équipement physique ou virtuel peut aussi être rattaché directement à sa maison. Valeurs, actions et calculs appartiennent à un équipement. La « famille » est ici un regroupement d’organisation, sans déduire de droits humains.

Une zone fonctionnelle porte une maison et référence des pièces ou équipements, avec chevauchement autorisé et sans copie d’état. Les liens entre maisons sont refusés. Une géozone de présence porte coordonnées/rayon en ressource froide distincte. Un groupe ou une zone Hue provient d’une intégration : sa sémantique et la restriction actuelle de commande restent à conserver, sans l’assimiler automatiquement à notre zone.

Le modèle rejette parent absent, cycle, mauvais type de parent et déplacement invalidant une zone. La topologie de 39 nœuds par monde utilisée dans les budgets est synthétique : elle n’a pas été découverte dans les inventaires HA.

<a id="regions"></a>

Catalogue mémoire / V6

## Sept régions, des responsabilités explicites.

<svg aria-label="Sept régions de stockage" role="img" viewbox="0 0 940 340"><title>Chaque région possède ses propres allocations</title><rect fill="#dbe7d8" height="72" rx="5" width="455" x="3" y="3"></rect><text font-size="18" x="18" y="30">Z1 · Canoniques</text><text font-size="13" x="18" y="55">Row96 / Row64 / Hot+Cold</text><rect fill="#efe0c5" height="72" rx="5" width="455" x="473" y="3"></rect><text font-size="18" x="488" y="30">Z2 · Vues</text><text font-size="13" x="488" y="55">Alias32 sans état</text><rect fill="#dbe7d8" height="72" rx="5" width="455" x="3" y="86"></rect><text font-size="18" x="18" y="113">Z3 · Localisation</text><text font-size="13" x="18" y="138">GlobalSlot16 + index ID</text><rect fill="#efe0c5" height="72" rx="5" width="455" x="473" y="86"></rect><text font-size="18" x="488" y="113">Z4 · Données froides</text><text font-size="13" x="488" y="138">Meta32, schémas, contrats</text><rect fill="#dbe7d8" height="72" rx="5" width="455" x="3" y="169"></rect><text font-size="18" x="18" y="196">Z5 · Graphes</text><text font-size="13" x="18" y="221">Edge24 + CSR avant/inverse</text><rect fill="#efe0c5" height="72" rx="5" width="455" x="473" y="169"></rect><text font-size="18" x="488" y="196">Z6 · Variables</text><text font-size="13" x="488" y="221">PoolEntry16 + octets</text><rect fill="#dbe7d8" height="72" rx="5" width="455" x="3" y="252"></rect><text font-size="18" x="18" y="279">Z7 · Exécution</text><text font-size="13" x="18" y="304">Plans, calculs, routes, temporaires</text></svg>

| Entité | Où elle est rangée | Ce qu’elle possède / référence |
| --- | --- | --- |
| Famille, maison, étage, pièce, zone, équipement | Z1 canonique + Z3 slot + Z4 méta | Identité, parent et type ; label, pièce, politique et extension par références. |
| Valeur scalaire | Z1 ; schéma partagé en Z4 | Valeur courante et précédente typées, deux dates, version ; unité et contraintes ne sont pas recopiées dans chaque alias. |
| Alias de virtuel | Z2 + Z3 + Z4 | Son ID, son propriétaire et le lien vers une source canonique ; aucune observation propre. |
| Calcul | Résultat propre Z1 ; définition Calc48 Z7 | Sources, opération, fraîcheur et historique référencés ; les alias peuvent lire son résultat. |
| Action / contrat / cible | Contrat ET binding : chacun sa Row96 en Z1 ; signature Z4 ; Route32 à côté en Z7 | Le budget compte c.contracts et c.bindings parmi les canoniques. binding.parent = équipement cible ; signature et paramètres partagés via schéma, cible/clé/plans dans le binding et la route. Un set intégré à une valeur ne crée pas automatiquement une Row96 d’action supplémentaire. |
| Paramètres composés, texte, binaire | Z6 : répertoire PoolEntry16 + octets | Longueurs, type, génération et version ; gros contenus hors des lignes fixes. |
| Liens parent, zones et dépendances | Z5 : sources Edge24 + index CSR | IDs durables aux sources, indices compacts dans les caches reconstruits. |
| Plans, composants et conversions | Z4/Z7 : Schema64, Transform64, Component32 | Tables typées partagées ; Meta32 ne contient que leurs références. |
| JSON/MQTT, files, snapshots | Z7 temporaire, budget distinct | Décodage, lots, sérialisation et duplication temporaire ne sont pas inclus gratuitement dans le catalogue. |

### Attributs des lieux : références, pas duplication de la géométrie

| Objet | Parent dans la ligne | Données froides référencées |
| --- | --- | --- |
| Famille | Racine, parent = 0 | Libellé et métadonnées ; ses maisons sont retrouvées par le CSR, pas copiées dans une liste de valeurs. |
| Maison | ID famille | Fuseau, préférences et ressource de plan ; les droits sont un contrat séparé. |
| Étage | ID maison | Référence de géométrie/plan avec altitude, dimensions et fond de plan ; pas ces gros contenus dans chaque ligne. |
| Pièce | ID étage ou maison | Contour du plan et pont vers la pièce du modèle actuel ; une modification doit conserver la protection physique. |
| Zone fonctionnelle | ID maison de portée | Membres dans Edge24/CSR ; aucun polygone ou état recopié implicitement. |
| Géozone | Portée maison, type distinct | Latitude/longitude/rayon dans une ressource typée de présence, indépendante des pièces et zones fonctionnelles. |
| Équipement physique/virtuel | ID pièce ou maison | Identité native/driver pour le physique ; liaisons/alias/calculs pour le virtuel. Ces objets ne portent aucune observation fictive ; une éventuelle valeur de santé doit être modélisée explicitement. |

Component32 est encore un squelette de huit mots u32 : il peut référencer ces ressources mais ne les contient pas. Leur schéma métier, leurs octets et leur politique de vie restent à définir ; leurs contenus variables ne sont pas compris dans le seul coût de 32 octets. Aucune transmutation de ces mots en coordonnées flottantes n’est proposée.

<a id="layouts"></a>

Catalogue mémoire / V6

## Voir chaque octet, retrouver chaque champ.

Les 18 layouts sont produits par `size_of`, `align_of` et `offset_of!` du binaire Rust linux/aarch64. Aucun `packed`, pointeur brut ou transmutation n’est nécessaire. Une taille de 96 octets et un alignement de 8 ne prouvent ni une ligne de cache matérielle de 96 octets ni un alignement matériel optimal. Les étendues incluent un éventuel padding ; ce ne sont pas des tailles de type déduites d’un nom.

Structure à explorer

<a id="layout-map"></a>

<a id="layout-fields"></a>

Row96 = Row64 [0..64[ + Numeric32 [64..96[. Les deux payloads et les deux dates sont dans Row64 ; Hot32 contient ces quatre mots de 8 octets. Alias32 garde alias_id, owner_id, source_id, source_slot et source_generation. La métadonnée 32 et le slot 16 s’ajoutent aux deux variantes : 96 + 16 + 32 = 144 ; 32 + 16 + 32 = 80, avant le reste.

[JSON de tous les offsets](../../../tests/benchmarks/memoire-structure-v6/layouts.json) · [Déclarations Rust exactes](../../../tests/benchmarks/memoire-structure-v6/layouts.rs)

<svg aria-label="Row96 : deux payloads, deux dates et 96 octets" role="img" viewbox="0 0 1120 155"><title>La précédente valeur remplace un mot de date ; taille fixe inchangée</title><desc>ID et parent de 0 à 16 ; payload de 16 à 24 ; previous_payload de 24 à 32 ; received_ms de 32 à 40 ; changed_ms de 40 à 48 ; schéma, auxiliaire, version, flags et types de 48 à 64 ; Numeric32 de 64 à 96.</desc><rect fill="#dfeada" height="38" width="179.0" x="20.0" y="30"></rect><text x="24.0" y="24">0</text><text style="font-size:10px" x="24.0" y="94">ID + parent</text><text x="24.0" y="116">16 octets</text><rect fill="#c4dbcc" height="38" width="89.0" x="200.0" y="30"></rect><text x="204.0" y="24">16</text><text style="font-size:10px" x="204.0" y="94">payload</text><text x="204.0" y="116">8 octets</text><rect fill="#e9d5af" height="38" width="89.0" x="290.0" y="30"></rect><text x="294.0" y="24">24</text><text style="font-size:10px" x="294.0" y="94">previous_payload</text><text x="294.0" y="116">8 octets</text><rect fill="#d4e3ed" height="38" width="89.0" x="380.0" y="30"></rect><text x="384.0" y="24">32</text><text style="font-size:10px" x="384.0" y="94">received_ms</text><text x="384.0" y="116">8 octets</text><rect fill="#c7d9e6" height="38" width="89.0" x="470.0" y="30"></rect><text x="474.0" y="24">40</text><text style="font-size:10px" x="474.0" y="94">changed_ms</text><text x="474.0" y="116">8 octets</text><rect fill="#e2e4d4" height="38" width="179.0" x="560.0" y="30"></rect><text x="564.0" y="24">48</text><text style="font-size:10px" x="564.0" y="94">contrat + flags</text><text x="564.0" y="116">16 octets</text><rect fill="#ddd8bd" height="38" width="359.0" x="740.0" y="30"></rect><text x="744.0" y="24">64</text><text style="font-size:10px" x="744.0" y="94">Numeric32</text><text x="744.0" y="116">32 octets</text><text x="1084" y="24">96</text><text x="20" y="145">Row64 [0..64[ + Numeric32 [64..96[ ; Hot32 = payload + previous_payload + received_ms + changed_ms.</text></svg>

### Les douze champs de Row64

| Champ | Type Rust | Rôle |
| --- | --- | --- |
| id | u64 | ID local indépendant du nom et de la position physique ; jamais une adresse mémoire. |
| parent | u64 | ID du conteneur/propriétaire canonique ; 0 pour la racine. |
| payload | u64 | Bits de scalaire ou référence de pool selon value_kind ; aucun type déduit du contenu. |
| previous_payload | u64 | Bits ou handle de la dernière valeur distincte avant changement ; présence et type précédent dans flags. |
| received_ms | u64 | Date à laquelle le cœur reçoit le relevé, même si sa valeur reste identique. |
| changed_ms | u64 | Date du dernier changement effectif de type ou de valeur. |
| schema | u32 | Référence de contrat partagé : type, unité, sémantique et représentation. |
| aux | u32 | Référence auxiliaire typée par le contrat du row_kind ; sa convention finale reste à fixer. |
| revision | u32 | Version de la valeur/ligne ; incrément contrôlé, épuisement refusé. |
| flags | u16 | Accès WRITE/ACTIVE_GET, présences HAS_OBSERVATION/HAS_PREVIOUS et type précédent sur quatre bits hauts. |
| row_kind | u8 | Nature de l’objet : maison, équipement, valeur, action ou calcul, etc. |
| value_kind | u8 | Discriminant du payload courant : Null, entier ou composite dans Bank ; HAS_OBSERVATION distingue Null reçu et absence. |

Numeric32 contient quatre mots u64 : min, max, step et anchor. Une numérique peut être encore Null tout en ayant ses contraintes. La proposition fixe le masque de présence ci-dessous ; le Bank met en œuvre WRITE, ACTIVE_GET, HAS_OBSERVATION, HAS_PREVIOUS et le type précédent. La classification numérique vient du schéma, même si la dernière valeur est Null. Ne pas détourner NaN en marqueur d’absence ; un futur masque explicite doit distinguer limite absente et limite zéro, et définir quand anchor est pertinent pour le pas.

### Masque flags proposé pour V6

| Masque | Sens proposé | Preuve actuelle |
| --- | --- | --- |
| 0x0001 | WRITE : un contrat de set existe. | Vérifié par intent ; autorisation finale au Hub. |
| 0x0002 | ACTIVE_GET : contrat explicite de rafraîchissement. | Vérifié par intent, indépendant de WRITE. |
| 0x0004 | READ : valeur exposable à la lecture du cache. | Proposition ; droits finaux séparés. |
| 0x0008 | AVAILABLE : source actuellement disponible. | Proposition ; santé propre de la source. |
| 0x0010 | HAS_OBSERVATION : observation effectivement reçue, même à t=0. | Implémenté ; distingue un Null reçu d’une absence d’observation. |
| 0x0020 | ACCESS_UNRESOLVED : découverte à confirmer, aucune écriture accordée. | Proposition ; les candidats HA ne suffisent pas. |
| 0x0100 / 0x0200 | MIN_PRESENT / MAX_PRESENT. | Proposition : zéro reste une vraie borne. |
| 0x0400 / 0x0800 | STEP_PRESENT / ANCHOR_PRESENT. | Proposition : step positif ; ancre pertinente pour la grille. |
| 0x0040 | HAS_PREVIOUS : une précédente valeur distincte existe. | Implémenté ; absent à la première observation, conservé sur paquet identique. |
| 0x0080 | Bit réservé, initialisé à zéro. | Aucune sémantique inventée lors du décodage. |
| 0xF000, décalage 12 | Type de previous_payload sur quatre bits. | Implémenté ; un Null précédent présent reste distinct d’une précédente absente. |

Les flags des anciens bancs V2 et ceux de cette proposition ont des espaces distincts : ne pas recopier leurs bits sans adaptation. Les schémas doivent refuser min supérieur à max, pas nul/négatif, dénominateur zéro et valeurs non finies ; ces validations de schéma restent à raccorder, elles ne sont pas prouvées par les seuls tests de layout.

<a id="layout-Row64"></a>

Row64 · 64 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| id | 0 | 8 |
| parent | 8 | 8 |
| payload | 16 | 8 |
| previous_payload | 24 | 8 |
| received_ms | 32 | 8 |
| changed_ms | 40 | 8 |
| schema | 48 | 4 |
| aux | 52 | 4 |
| revision | 56 | 4 |
| flags | 60 | 2 |
| row_kind | 62 | 1 |
| value_kind | 63 | 1 |

<a id="layout-Numeric32"></a>

Numeric32 · 32 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| min | 0 | 8 |
| max | 8 | 8 |
| step | 16 | 8 |
| anchor | 24 | 8 |

<a id="layout-Row96"></a>

Row96 · 96 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| base | 0 | 64 |
| numeric | 64 | 32 |

<a id="layout-Hot32"></a>

Hot32 · 32 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| payload | 0 | 8 |
| previous_payload | 8 | 8 |
| received_ms | 16 | 8 |
| changed_ms | 24 | 8 |

<a id="layout-Cold32"></a>

Cold32 · 32 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| id | 0 | 8 |
| parent | 8 | 8 |
| schema | 16 | 4 |
| aux | 20 | 4 |
| revision | 24 | 4 |
| flags | 28 | 2 |
| row_kind | 30 | 1 |
| value_kind | 31 | 1 |

<a id="layout-Alias32"></a>

Alias32 · 32 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| alias_id | 0 | 8 |
| owner_id | 8 | 8 |
| source_id | 16 | 8 |
| source_slot | 24 | 4 |
| source_generation | 28 | 4 |

<a id="layout-GlobalSlot16"></a>

GlobalSlot16 · 16 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| physical_index | 0 | 4 |
| generation | 4 | 4 |
| meta_index | 8 | 4 |
| arena | 12 | 1 |
| flags | 13 | 1 |
| reserved | 14 | 2 |

<a id="layout-Handle8"></a>

Handle8 · 8 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| slot | 0 | 4 |
| generation | 4 | 4 |

<a id="layout-Meta32"></a>

Meta32 · 32 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| label | 0 | 4 |
| native_key | 4 | 4 |
| location | 8 | 4 |
| policy | 12 | 4 |
| read_plan | 16 | 4 |
| write_plan | 20 | 4 |
| executable | 24 | 4 |
| extra | 28 | 4 |

<a id="layout-Schema64"></a>

Schema64 · 64 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| unit | 0 | 4 |
| semantic | 4 | 2 |
| numeric_repr | 6 | 1 |
| decimals | 7 | 1 |
| prefix_exp10 | 8 | 1 |
| value_kind | 9 | 1 |
| flags | 10 | 2 |
| max_bytes | 12 | 4 |
| max_items | 16 | 4 |
| composite_schema | 20 | 4 |
| native_min | 24 | 8 |
| native_max | 32 | 8 |
| scale_num | 40 | 8 |
| scale_den | 48 | 8 |
| reserved | 56 | 8 |

<a id="layout-Transform64"></a>

Transform64 · 64 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| mul | 0 | 8 |
| add | 8 | 8 |
| in_min | 16 | 8 |
| in_max | 24 | 8 |
| out_min | 32 | 8 |
| out_max | 40 | 8 |
| revision | 48 | 4 |
| opcode | 52 | 2 |
| flags | 54 | 2 |
| input_kind | 56 | 1 |
| output_kind | 57 | 1 |
| rounding | 58 | 1 |
| overflow | 59 | 1 |
| reserved | 60 | 4 |

<a id="layout-Edge24"></a>

Edge24 · 24 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| from | 0 | 8 |
| to | 8 | 8 |
| relation | 16 | 2 |
| flags | 18 | 2 |
| revision | 20 | 4 |

<a id="layout-Target12"></a>

Target12 · 12 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| to | 0 | 4 |
| relation | 4 | 2 |
| flags | 6 | 2 |
| revision | 8 | 4 |

<a id="layout-PoolEntry16"></a>

PoolEntry16 · 16 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| offset | 0 | 4 |
| len | 4 | 4 |
| generation | 8 | 4 |
| kind | 12 | 2 |
| flags | 14 | 2 |

<a id="layout-Slice8"></a>

Slice8 · 8 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| offset | 0 | 4 |
| len | 4 | 4 |

<a id="layout-Component32"></a>

Component32 · 32 octets · alignement 4

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| a | 0 | 4 |
| b | 4 | 4 |
| c | 8 | 4 |
| d | 12 | 4 |
| e | 16 | 4 |
| f | 20 | 4 |
| g | 24 | 4 |
| h | 28 | 4 |

<a id="layout-Calc48"></a>

Calc48 · 48 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| definition_id | 0 | 8 |
| deadline_tick | 8 | 8 |
| source_ts | 16 | 8 |
| version | 24 | 4 |
| first_edge | 28 | 4 |
| edge_count | 32 | 2 |
| operation | 34 | 1 |
| flags | 35 | 1 |
| history_ref | 36 | 4 |
| unit_ref | 40 | 4 |
| reserved | 44 | 4 |

<a id="layout-Route32"></a>

Route32 · 32 octets · alignement 8

| Champ | Offset en octets | Étendue jusqu’au champ suivant / fin |
| --- | --- | --- |
| point_id | 0 | 8 |
| handle | 8 | 8 |
| read_plan | 16 | 4 |
| write_plan | 20 | 4 |
| native_key | 24 | 4 |
| flags | 28 | 2 |
| codec | 30 | 1 |
| access | 31 | 1 |

<a id="identites"></a>

Catalogue mémoire / V6

## De l’ID durable à la ligne physique.

```text
Identité publique proposée = installation UUID + ID local u64 durable
  → HashMap<u64, Handle8> → (slot global u32, génération u32)
  → GlobalSlot16 : arène, indice physique, référence Meta32
  → Row96 / Alias32 → source canonique vérifiée
```

Le prototype reçoit des IDs synthétiques de l’appelant ; son allocateur fourni ne garantit pas la non-réutilisation durable. L’allocateur monotone/non réutilisable et la persistance de l’UUID d’installation restent à développer. Nom, pièce, topic, adresse et ordre dans un Vec ne constituent jamais l’identité. Un renommage change Meta32 ; une compaction change l’indice physique dans le slot global. Aucun pointeur de Vec ne survit à une réallocation.

Les IDs u64 restent internes ; sur une API JSON, les transmettre comme chaînes opaques avec leur espace d’installation pour préserver les valeurs au-delà de 2⁵³ dans les clients JavaScript. Les petits nombres du schéma sont des IDs de démonstration, pas un nouveau format public livré.

Lecture de 200 ou 201 : vérifier epoch du lecteur, génération du slot de l’alias, puis génération et ID de la source ; tous deux lisent 100. L’alias 201 a été créé depuis 200 et aplati immédiatement. 202 lit le calcul 101, qui possède son état 42 indépendamment de la source 100 à 21. Boucles, mauvaise source et propriétaire non virtuel sont refusés.

<svg aria-label="Deux alias partagent un seul slot et un seul état canonique" role="img" viewbox="0 0 1120 405"><title>Des alias distincts convergent sur une source unique</title><desc>IDs 200 et 201 : slots de répertoire distincts, puis Alias32 distincts ; leur cache cible le même slot source 8 génération 1 et la même ligne 100 à 21. Alias 202 cible le calcul 101 à 42, avec son état propre.</desc><defs><marker id="alias-arrow" markerheight="7" markerwidth="7" orient="auto-start-reverse" refx="9" refy="5" viewbox="0 0 10 10"><path d="M0 0L10 5L0 10z" fill="#536f5c"></path></marker></defs><rect fill="#f0e7d2" height="365" rx="6" width="210" x="5" y="5"></rect><text x="17" y="30">Z3 · répertoire ID/slot</text><rect fill="#dfeada" height="365" rx="6" width="240" x="235" y="5"></rect><text x="247" y="30">Z2 · Vec&lt;Alias32&gt;</text><rect fill="#f0e7d2" height="365" rx="6" width="245" x="505" y="5"></rect><text x="517" y="30">Z3 · slots sources</text><rect fill="#dfebe9" height="365" rx="6" width="330" x="780" y="5"></rect><text x="792" y="30">Z1 · Vec&lt;Row96&gt;</text><rect fill="#fffdf6" height="65" rx="4" width="185" x="17" y="65"></rect><text x="29" y="88">ID 200 → slot 11</text><text x="29" y="111">gén. 1 → Alias index 0</text><rect fill="#fffdf6" height="65" rx="4" width="216" x="247" y="65"></rect><text x="260" y="88">Alias32 [0] · ID 200</text><text x="260" y="111">source 100 · cache 8, 1</text><path d="M202 98H247M463 98C485 98 488 120 517 120" fill="none" marker-end="url(#alias-arrow)" stroke="#536f5c" stroke-width="2"></path><rect fill="#fffdf6" height="65" rx="4" width="185" x="17" y="155"></rect><text x="29" y="178">ID 201 → slot 12</text><text x="29" y="201">gén. 1 → Alias index 1</text><rect fill="#fffdf6" height="65" rx="4" width="216" x="247" y="155"></rect><text x="260" y="178">Alias32 [1] · ID 201</text><text x="260" y="201">source 100 · cache 8, 1</text><path d="M202 188H247M463 188C485 188 488 160 517 160" fill="none" marker-end="url(#alias-arrow)" stroke="#536f5c" stroke-width="2"></path><rect fill="#fffdf6" height="65" rx="4" width="185" x="17" y="265"></rect><text x="29" y="288">ID 202 → slot 13</text><text x="29" y="311">gén. 1 → Alias index 2</text><rect fill="#fffdf6" height="65" rx="4" width="216" x="247" y="265"></rect><text x="260" y="288">Alias32 [2] · ID 202</text><text x="260" y="311">source 101 · cache 9, 1</text><path d="M202 298H247M463 298C485 298 488 305 517 305" fill="none" marker-end="url(#alias-arrow)" stroke="#536f5c" stroke-width="2"></path><rect fill="#fffdf6" height="100" rx="4" width="221" x="517" y="90"></rect><text x="530" y="116">GlobalSlot16 [8]</text><text x="530" y="140">génération 1 · arène Row96</text><text x="530" y="166">physical_index = 2</text><rect fill="#fffdf6" height="100" rx="4" width="300" x="795" y="90"></rect><text x="809" y="116">Valeur physique</text><text x="809" y="140">Row96 [2] · ID 100</text><text x="809" y="166">payload = 21 · un seul état</text><path d="M738 140H795" fill="none" marker-end="url(#alias-arrow)" stroke="#536f5c" stroke-width="2"></path><rect fill="#fffdf6" height="100" rx="4" width="221" x="517" y="255"></rect><text x="530" y="281">GlobalSlot16 [9]</text><text x="530" y="305">génération 1 · arène Row96</text><text x="530" y="331">physical_index = 1</text><rect fill="#fffdf6" height="100" rx="4" width="300" x="795" y="255"></rect><text x="809" y="281">Calcul · résultat propre</text><text x="809" y="305">Row96 [1] · ID 101</text><text x="809" y="331">payload = 42 · un seul état</text><path d="M738 305H795" fill="none" marker-end="url(#alias-arrow)" stroke="#536f5c" stroke-width="2"></path><text x="17" y="395">Indices et générations de demo.json après compaction ; aucune adresse mémoire absolue.</text></svg>

| ID demandé | Slot | Génération | Indice physique après compaction | ID résolu | Valeur |
| --- | --- | --- | --- | --- | --- |
| 100 | 8 | 1 | 2 | 100 | 21 |
| 101 | 9 | 1 | 1 | 101 | 42 |
| 200 | 11 | 1 | 0 | 100 | 21 |
| 201 | 12 | 1 | 1 | 100 | 21 |
| 202 | 13 | 1 | 2 | 101 | 42 |

Retrait et réemploi incrémentent la génération ; l’épuisement est refusé, sans rebouclage. Un ancien cache d’alias devient invalide. L’epoch sépare les incarnations du catalogue et est vérifiée à la lecture ; elle ne remplace pas une génération. Bank initialise epoch à 1 : cela ne prouve aucune sûreté après redémarrage. Il faut encore une boot-epoch durable ou un nonce d’incarnation associé à l’UUID d’installation. Dans Bank, les mutations exigent `&mut Bank` et le CSR emprunte Bank immuablement. Un `RwLock` ou des snapshots versionnés seraient un choix d’intégration à éprouver ; aucune concurrence multi-lecteur du futur moteur n’est prouvée ici.

Écrire par 200 renvoie une intention vers propriétaire 50 / point 100. L’observation reste 21 jusqu’au retour du pilote. Le vrai Hub doit encore appliquer type, lecture seule, garde, journal, délai et confirmation : une vue virtuelle ne déplace jamais la protection physique.

### Créer, renommer, déplacer, retirer, recharger

| Opération | Transition et garanties à conserver |
| --- | --- |
| Créer | Allouer un ID durable avant son premier enregistrement ; créer ligne, slot et méta, puis publier les index et liens cohérents. |
| Renommer | Modifier le label référencé dans Meta32 ; conserver ID, slot, propriétaire et source des alias. |
| Déplacer | Vérifier la nouvelle topologie et toutes les appartenances de zones, puis changer parent et reconstruire les index concernés. Conserver les protections physiques. |
| Supprimer | Aucune cascade implicite : Bank refuse un propriétaire avec enfants. Les alias restants deviennent invalides si leur source disparaît ; un futur calcul doit passer explicitement à dégradé/inconnu, pas zéro. |
| Recharger | Vérifier l’incarnation, reconstruire slots, liens et caches depuis les IDs persistés ; les anciens handles/générations/epochs ne doivent pas être acceptés. |
| Persister | Écrire un format explicite, versionné et contrôlé, avec IDs, types et longueurs. Ne jamais sérialiser la RAM repr(C), ses HashMap ou pointeurs comme un fichier portable. |

Dans l’intégration proposée, le service vérifie droits/garde avant l’accès mutable, prend le verrou d’écriture puis obtient `&mut Bank` ; il revérifie les versions pertinentes sous verrou. Une approbation humaine ne garde pas ce verrou pendant l’attente. Bank seul ne fournit ni ce verrou, ni la garde, ni la transaction durable.

<a id="types"></a>

Catalogue mémoire / V6

## Unités, valeurs et plans ont des rôles différents.

Le type distingue Null, booléen, entier signé, float, texte et composite. Le payload u64 stocke des bits ou une référence selon `value_kind` ; « zéro » n’est pas « absent ». Bank teste Null/Integer/Composite ; les autres lignes du tableau décrivent le contrat cible, pas des codecs déjà livrés. Les chiffres de température et de pourcentage ne forcent pas tous les entiers à devenir des f64. Une somme conserve les unités compatibles et une politique explicite d’overflow ; un calcul peut nécessiter un résultat float.

| Type cible | Contenu des 8 octets du payload |
| --- | --- |
| Null | Absence donnée par le discriminant ; aucun NaN sentinelle, aucun zéro interprété comme absent. |
| Bool | Une information de 1 bit dans un mot de 8 octets ; valeurs valides à restreindre à 0 ou 1. |
| Int | 64 bits de complément à deux, interprétés comme entier signé selon le type. |
| Float | 64 bits IEEE-754 réinterprétés explicitement en f64 ; proposition : rejeter NaN et les infinis en entrée, sans détourner NaN en limite absente. |
| Text | Référence de pool typée ; longueur et génération contrôlées avant lecture UTF-8. |
| Octets binaires futurs | Référence de pool vers des octets arbitraires, avec taille/type/contrat explicites. |
| Composite | Handle encodé slot u32 + génération u32 ; accès au blob entier versionné. |

Le `Kind::Binary` actuel désigne un booléen de l’API métier ; il ne signifie pas un tableau d’octets. Un futur Value d’octets binaires est une extension distincte, dont le pool peut illustrer le rangement sans la livrer au produit.

| Donnée | Emplacement et rôle |
| --- | --- |
| Numeric32 : min, max, step, anchor | Contraintes canoniques propres au point ; représentation des bits donnée par le schéma. Le pas s’applique à partir de l’ancre. |
| Schema64 : unit, semantic, numeric_repr, decimals, prefix_exp10, value_kind | Contrat partagé : unité, sens, représentation, précision et préfixe. Décimales d’affichage ≠ préfixe physique ×10ⁿ. |
| Schema64 : native_min/max, scale_num/den | Bornes natives et échelle rationnelle ; les limites max_bytes/max_items bornent les données variables. Dénominateur nul à refuser lors d’une future compilation de schéma. |
| Transform64 | Plan déterministe avec échelle/décalage, bornes d’entrée/sortie, arrondi et overflow ; versions distinctes des plans de lecture et d’écriture. |
| Meta32, Route32 : read_plan / write_plan | Liens vers le bon codec et contrat, propriétaire et clé native. Un flag ne prouve ni permission ni validation physique. |

```text
Lecture : natif 127 / domaine 0..254 → Row Float canonique 50.0 %
Écriture : Row Float 50.0 % × 254 / 100 → 127 natif, via plan write
Réponse API : statut de commande / code du pilote ≠ valeur observée confirmée
```

Le préfixe k signifie ×10³, M ×10⁶ ; Ki signifie ×2¹⁰ et Mi ×2²⁰. prefix_exp10 encode seulement des puissances décimales, pas les préfixes binaires ; ceux-ci demandent une unité ou une échelle explicite.

Une plage 0..100 avec pas 1 et ancre 0 ne décrit pas à elle seule une inversion, un gamma ou le sens de 100 %. Garder les deux domaines et les deux plans. Ce code de conversion n’est pas raccordé au Bank : les layouts en matérialisent le coût. Lire le cache, demander un get actif et faire un set sont trois opérations distinctes. Le modèle fixe WRITE = 1 et ACTIVE_GET = 2, contrôlés séparément ; lire le cache ne déclenche jamais un get actif. Une valeur en lecture seule peut autoriser le get actif sans autoriser le set. Les présences d’observation et de précédente ainsi que le type précédent sont aussi implémentés ; READ, AVAILABLE, ACCESS_UNRESOLVED et les présences numériques restent des propositions ci-dessus. Les droits finaux et la garde sont toujours ceux du Hub, pas une déduction de ces deux bits.

<a id="variables"></a>

Catalogue mémoire / V6

## Le JSON entre et sort ; la RAM reste typée.

JSON est une frontière d’API ou de transport. Décoder un message MQTT/JSON borné, retrouver clé native et plan compilé, puis mettre à jour une ligne ne signifie pas conserver un objet JSON par point en RAM. Les actions suivent le sens inverse avec validation et codec d’écriture. Les allocations temporaires du parseur se mesurent à côté de l’état conservé.

Un composite peut rester atomique dans un pool ou exposer des enfants typés si le contrat en a besoin. Les deux inventaires HA « détail » servent une expansion de forme ; ce n’est pas une obligation de transformer chaque attribut JSON en point permanent.

```text
Format composite du prototype, little endian explicite :
version:u32 | count:u16 | réservé:u16 = 0
puis count × (clé:u32 | bits de valeur:u64)
8 + 12 × count octets ; count ≤ 64 ; clés uniques
```

Ce format wire little endian est explicite ; il ne découle pas de repr(C) et ne sert pas de format persistant du catalogue. Il prouve le parsing borné, pas toutes les formes futures. PoolEntry16 porte offset, longueur, génération et type ; les octets peuvent aussi contenir du binaire sans encodage JSON. Bornes : 4 Kio par entrée, 1 Mio d’octets et 65 536 descripteurs, y compris les valeurs vides. Une référence hors bornes, mauvaise génération, mauvais type, longueur malformée ou version concurrente est refusée.

La nouvelle valeur composite est validée entièrement avant publication du descripteur et de la version sous `&mut Bank`. Le pool append-only conserve les anciennes versions ; collecte, compaction, grosses images et persistance ne sont pas implémentées. Les limites du produit devront dépendre du contrat et de son budget.

| Date conservée | Sens | Paquet identique |
| --- | --- | --- |
| received_ms | Dernière réception locale par le cœur, sans prétendre dater la mesure physique. | Mis à jour à chaque réception acceptée. |
| changed_ms | Date du dernier changement effectif de type ou de valeur, fournie à observe par l’appelant. | Conserve la date du dernier changement. |

La date source est un argument transitoire d’observation ; sa dernière occurrence n’est plus conservée dans la ligne. Le choix d’une date en son absence reste un contrat explicite à définir par adaptateur. Un relevé identique renouvelle received_ms et peut renouveler la fraîcheur sans déplacer changed_ms ni écraser previous_payload. Les échéances demandent une horloge monotone distincte. Les dates source et qualités utiles aux fenêtres demandent une ressource temporelle externe proposée, avec son propre budget ; les deux dates du catalogue ne suffisent pas à reconstruire un historique.

### Une seule précédente valeur, à chaque changement

| Valeur reçue | Courante | Précédente distincte | received_ms | changed_ms |
| --- | --- | --- | --- | --- |
| 20 à t=10 | 20 | Absente | 10 | 10 |
| 21 à t=20 | 21 | 20 | 20 | 20 |
| 21 à t=30 | 21 | 20, conservée | 30 | 20 |
| 22 à t=40 | 22 | 21 | 40 | 40 |

Dans cet exemple 20 → 21 → 21 → 22, les dates source et de réception coïncident par convention illustrative. Un changement de type compte aussi, y compris vers ou depuis Null. Les scalaires précédents gardent leurs bits ; texte, binaire et composite gardent le handle du pool. Le pool append-only conserve les blobs nécessaires mais ne sait pas encore les récupérer. La ligne reste à 96 octets ; conserver les contenus variables précédents peut augmenter les octets du pool et doit être budgété séparément. Cette précédente valeur ne porte pas sa propre date et ne fournit aucun historique complet.

<a id="index"></a>

Catalogue mémoire / V6

## Des parcours directs, au prix de vrais index.

Le parent est déjà dans Row64. Le prototype le duplique volontairement en Edge24 pour unifier les parcours avec les zones et simplifier les preuves : c’est une redondance conservatrice, chiffrée. Une optimisation dérivant les enfants directement des parents et séparant les arêtes de zones reste **non testée**.

```text
Edge24 durable en RAM : from ID, to ID, relation, flags, version
  + CSR avant : offsets u32[S+1] + Target12[E]
  + CSR inverse : offsets u32[S+1] + indices u32[E]
  = 24E + 12E + 4E + 8(S+1) = 40E + 8(S+1) octets
```

E comprend parents, appartenances et dépendances de calcul dans le budget ; le Bank minimal ne matérialise que parents et zones. « Durable » désigne ici la source stable des caches en RAM, sans journal disque. Les IDs survivent au réordonnancement ; les CSR se reconstruisent aux changements de topologie.

Un index source → alias évite de chercher tous les alias lors d’une notification. Il est budgété séparément mais **non implémenté dans Bank**. Lire un alias n’exige pas de recopier l’état ; notifier ses abonnés a malgré tout un coût. Les index typés, tables de fraîcheur, Calc48 et Route32 sont budgétés et leurs layouts testés : aucun ordonnanceur ni moteur de routage complet V6 n’en découle automatiquement.

### Quatre accès, pas à pas

| Besoin | Chemin et travail réellement nécessaire |
| --- | --- |
| Valeur physique | ID → index → Handle8 → contrôle génération → GlobalSlot16 → Row96 → type/payload. Pour libellé ou unité : Meta32 puis schéma/pool référencé. |
| Alias | ID de la vue → Alias32 → contrôle epoch/source ID/génération → slot canonique → même Row96. La commande conserve le propriétaire physique et passe par le Hub. |
| Zone | ID de zone → slot → tranche du CSR avant → membres ; développer les pièces via enfants, sélectionner les types et lire les canoniques. Si une pièce et son appareil sont tous deux membres, dédupliquer les IDs avant somme/moyenne/commande. Cette expansion/déduplication métier reste à développer. |
| Notification et calcul | Observation canonique → index source→alias et dépendants → notifications/dirty set → calcul ordonné et vérifié → résultat propre, version et fraîcheur. Ces index et l’ordonnanceur V6 sont budgétés, pas implémentés par le seul layout Calc48. |

Reconstruire un CSR à partir de N slots et E liens coûte O(N + E), avec recherches hash attendues constantes ; recharger l’index ID et ses caches demande aussi de parcourir les objets. Une permutation ou un rechargement doit publier un ensemble cohérent. Pendant une reconstruction sans blocage prolongé, l’ancien index, le nouveau et les buffers temporaires peuvent coexister : leur pic mémoire s’ajoute au budget permanent affiché.

<a id="temps"></a>

Catalogue mémoire / V6

## Quatre fenêtres partagent un historique.

Moyenne entre appareils, moyenne des relevés, moyenne des changements enregistrés et moyenne pondérée par durée sont quatre contrats différents. Null/périmé signifie couverture inconnue ; zéro contribue réellement. Une journée civile peut durer 23 ou 25 heures ; 24 h glissantes restent 24 heures écoulées.

Pour 1 min, 5 min, 1 h et 24 h : un historique partagé par source, quatre résultats canoniques. Une ligne ne garde qu’une précédente valeur distincte ; elle ne remplace pas cet historique temporel. Les seules lignes Row96 coûtent 4 × 96 = **384 octets**, auxquels s’ajoutent slots, métadonnées, définitions, index et surtout historique. Ne pas réserver quatre historiques identiques, ni un gros anneau sur chaque point.

| V5, charge sparse | Buffer par source | 100 sources, Mio calculés | 1 000 sources, Mio calculés |
| --- | --- | --- | --- |
| deque | 98 304 octets | 9.375 | 93.750 |
| ring | 1 572 864 octets | 150.000 | 1500.000 |
| ring_small | 49 152 octets | 4.688 | 46.875 |
| buckets_10s | 414 816 octets | 39.560 | 395.599 |

Ce tableau reprend les capacités mesurées des prototypes V5 ; ses multiplications sont des extrapolations distinctes du catalogue V6. Anneau tronqué : limited=true et couverture visibles. Seaux : erreur de bord possible, sans garantie générale tirée d’un seul jeu de données. Fenêtres actives, ordonnanceur et stockage partagé restent à intégrer et mesurer ensemble.

<a id="options"></a>

Catalogue mémoire / V6

## Trois options, un choix explicite.

| Option | Structure des canoniques | Avantages | Coûts et limites | Quand choisir |
| --- | --- | --- | --- | --- |
| A · Row96 | 96N ; numérique inclus pour chaque ligne. | Lecture simple, limites proches de la valeur, invariant unique, préférence conservée. | 32 octets numériques inutiles pour les lignes non numériques ; méta et graphes restent à côté. | Référence V6 recommandée pour avancer et mesurer le vrai moteur. |
| B · Row64 + annexe | 64N + 32M + 4N références numériques. | Réserve les contraintes numériques aux M lignes concernées, y compris une numérique encore Null. | Indirection supplémentaire et cohérence de deux arènes. Le Vec<u32> par canonique est obligatoire dans ce modèle. | Si le budget RAM réel justifie la complexité. |
| C · Hot32 + Cold32 | 32N + 32N + 32M + 4N références. | Scans des seuls payloads et dates sur des buffers plus denses. | Même volume utile que B ; accès complet à plusieurs buffers et mutations plus complexes. | Après profilage montrant des scans chauds dominants ; aucun gain CPU garanti. |

N désigne toutes les lignes canoniques, M les contrats numériques. Les alias restent à part. B économise sur A lorsque M < 0,875N dans ces seules arènes ; la somme globale dépend aussi des index, pools et chaînes. Les alternatives matérialisées reconstruisent chaque champ en tests ; leur temps d’exécution V6 n’a pas été mesuré. Les anciens résultats V2 peuvent orienter une expérience, pas prédire toutes les charges.

<a id="donnees"></a>

Catalogue mémoire / V6

## Deux inventaires de formes, leur somme et leurs détails.

| Charge | Appareils | Valeurs | Contrats/actions de la fixture | Lignes de départ | Numériques | Pool synthétique, octets |
| --- | --- | --- | --- | --- | --- | --- |
| a-principal | 206 | 986 | 336 | 1528 | 142 | 197 184 |
| b-principal | 290 | 1278 | 582 | 2150 | 296 | 330 035 |
| somme-principal | 496 | 2264 | 918 | 3678 | 438 | 527 219 |
| a-detail | 206 | 4893 | 336 | 5435 | 710 | 309 786 |
| b-detail | 290 | 5936 | 582 | 6808 | 751 | 465 329 |
| somme-detail | 496 | 10829 | 918 | 12243 | 1461 | 775 115 |

A principal : 206 appareils et 986 entités ; B principal : 290 et 1 278 ; somme : 496 et 2 264. Les charges détail déplient des attributs selon leur forme et ajoutent des composites. somme-detail-liens4 ajoute des liens synthétiques. Contrats partagés et bindings cibles sont distingués dans les budgets V6 ; les anciennes lignes « actions » ne deviennent pas toutes des copies de contrat.

Valeurs, bornes, noms, identifiants et dates ont été remplacés. Min/max/pas 0..100/1 sont synthétiques ; les accès restent non résolus. 147 entités de la somme n’ont pas de parent appareil direct et 13 actives ne figurent pas dans le registre ; les conventions de fixture ne prouvent aucune permission. Les alias, virtuels, zones, textes et plans de V6 viennent d’hypothèses explicites, pas d’une découverte HA.

<a id="mesures"></a>

Catalogue mémoire / V6

## Les graphes de mesures restent séparés du calcul.

**Mesures historiques conservées.** Chaque graphe porte sa propre métrique et son périmètre. Les campagnes V2–V5 sont figées : elles ne mesuraient pas la conservation de la précédente valeur et ne sont pas comparables sur cette fonction nouvelle. Aucun ancien total n’est additionné aux nouvelles zones V6.

<svg aria-label="V2 · somme principal ×1 · allocations demandées par le microbanc" class="chart" role="img" viewbox="0 0 850 185"><title>V2 · somme principal ×1 · allocations demandées par le microbanc</title><desc>uniform96 : 0.994 Mio; uniform64 : 0.896 Mio; split : 0.896 Mio</desc><text class="axis" x="220" y="20">0 → 0.994 Mio · axe linéaire</text><text x="8" y="57">uniform96</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">0.994 Mio</text><text x="8" y="97">uniform64</text><rect fill="#6e9472" height="25" rx="3" width="423.27" x="220" y="80"></rect><text x="705" y="97">0.896 Mio</text><text x="8" y="137">split</text><rect fill="#c18a40" height="25" rx="3" width="423.27" x="220" y="120"></rect><text x="705" y="137">0.896 Mio</text></svg>

V2 · somme principal ×1 · allocations demandées par le microbanc

<svg aria-label="V2 · même charge · scan séquentiel par ligne" class="chart" role="img" viewbox="0 0 850 185"><title>V2 · même charge · scan séquentiel par ligne</title><desc>uniform96 : 0.786 ns; uniform64 : 0.637 ns; split : 1.017 ns</desc><text class="axis" x="220" y="20">0 → 1.02 ns · axe linéaire</text><text x="8" y="57">uniform96</text><rect fill="#1b6250" height="25" rx="3" width="363.36" x="220" y="40"></rect><text x="705" y="57">0.786 ns</text><text x="8" y="97">uniform64</text><rect fill="#6e9472" height="25" rx="3" width="294.37" x="220" y="80"></rect><text x="705" y="97">0.637 ns</text><text x="8" y="137">split</text><rect fill="#c18a40" height="25" rx="3" width="470.00" x="220" y="120"></rect><text x="705" y="137">1.017 ns</text></svg>

V2 · même charge · scan séquentiel par ligne

<svg aria-label="V2 · même charge · recherche ID" class="chart" role="img" viewbox="0 0 850 185"><title>V2 · même charge · recherche ID</title><desc>uniform96 : 6.867 ns; uniform64 : 7.520 ns; split : 7.519 ns</desc><text class="axis" x="220" y="20">0 → 7.52 ns · axe linéaire</text><text x="8" y="57">uniform96</text><rect fill="#1b6250" height="25" rx="3" width="429.23" x="220" y="40"></rect><text x="705" y="57">6.867 ns</text><text x="8" y="97">uniform64</text><rect fill="#6e9472" height="25" rx="3" width="470.00" x="220" y="80"></rect><text x="705" y="97">7.520 ns</text><text x="8" y="137">split</text><rect fill="#c18a40" height="25" rx="3" width="469.99" x="220" y="120"></rect><text x="705" y="137">7.519 ns</text></svg>

V2 · même charge · recherche ID

### Grand cas réellement mesuré : V2 somme détail ×100

1 224 300 lignes de fixture, dans trois layouts du microbanc V2. Ce graphe est une mesure conservée ; il ne qualifie pas les nouveaux slots, métadonnées et quotas V6. Le ×1000 du budget plus bas reste calculé.

<svg aria-label="V2 · somme détail ×100 · 1 224 300 lignes · allocations demandées" class="chart" role="img" viewbox="0 0 850 185"><title>V2 · somme détail ×100 · 1 224 300 lignes · allocations demandées</title><desc>uniform96 : 228.754 Mio; uniform64 : 195.850 Mio; split : 195.850 Mio</desc><text class="axis" x="220" y="20">0 → 229 Mio · axe linéaire</text><text x="8" y="57">uniform96</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">228.754 Mio</text><text x="8" y="97">uniform64</text><rect fill="#6e9472" height="25" rx="3" width="402.40" x="220" y="80"></rect><text x="705" y="97">195.850 Mio</text><text x="8" y="137">split</text><rect fill="#c18a40" height="25" rx="3" width="402.40" x="220" y="120"></rect><text x="705" y="137">195.850 Mio</text></svg>

V2 · somme détail ×100 · 1 224 300 lignes · allocations demandées

| Layout V2 mesuré | Lignes | Allocations demandées, Mio | Scan, ns/ligne | Lookup, ns/op |
| --- | --- | --- | --- | --- |
| uniform96 | 1 224 300 | 228.754 | 1.734 | 61.826 |
| uniform64 | 1 224 300 | 195.850 | 1.054 | 58.694 |
| split | 1 224 300 | 195.850 | 1.048 | 60.931 |

<svg aria-label="V3 · somme détail ×1 · allocations demandées du microbanc alias" class="chart" role="img" viewbox="0 0 850 265"><title>V3 · somme détail ×1 · allocations demandées du microbanc alias</title><desc>mirror : 2.837 Mio; row_alias : 2.768 Mio; id_lookup : 2.630 Mio; handle : 2.630 Mio; pointer : 2.630 Mio</desc><text class="axis" x="220" y="20">0 → 2.84 Mio · axe linéaire</text><text x="8" y="57">mirror</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">2.837 Mio</text><text x="8" y="97">row_alias</text><rect fill="#6e9472" height="25" rx="3" width="458.55" x="220" y="80"></rect><text x="705" y="97">2.768 Mio</text><text x="8" y="137">id_lookup</text><rect fill="#c18a40" height="25" rx="3" width="435.66" x="220" y="120"></rect><text x="705" y="137">2.630 Mio</text><text x="8" y="177">handle</text><rect fill="#385f7c" height="25" rx="3" width="435.66" x="220" y="160"></rect><text x="705" y="177">2.630 Mio</text><text x="8" y="217">pointer</text><rect fill="#8d697b" height="25" rx="3" width="435.66" x="220" y="200"></rect><text x="705" y="217">2.630 Mio</text></svg>

V3 · somme détail ×1 · allocations demandées du microbanc alias

<svg aria-label="V3 · somme détail ×1 · lecture alias scalaire" class="chart" role="img" viewbox="0 0 850 265"><title>V3 · somme détail ×1 · lecture alias scalaire</title><desc>mirror : 1.675 ns; row_alias : 2.029 ns; id_lookup : 10.595 ns; handle : 1.964 ns; pointer : 1.218 ns</desc><text class="axis" x="220" y="20">0 → 10.6 ns · axe linéaire</text><text x="8" y="57">mirror</text><rect fill="#1b6250" height="25" rx="3" width="74.30" x="220" y="40"></rect><text x="705" y="57">1.675 ns</text><text x="8" y="97">row_alias</text><rect fill="#6e9472" height="25" rx="3" width="90.02" x="220" y="80"></rect><text x="705" y="97">2.029 ns</text><text x="8" y="137">id_lookup</text><rect fill="#c18a40" height="25" rx="3" width="470.00" x="220" y="120"></rect><text x="705" y="137">10.595 ns</text><text x="8" y="177">handle</text><rect fill="#385f7c" height="25" rx="3" width="87.15" x="220" y="160"></rect><text x="705" y="177">1.964 ns</text><text x="8" y="217">pointer</text><rect fill="#8d697b" height="25" rx="3" width="54.06" x="220" y="200"></rect><text x="705" y="217">1.218 ns</text></svg>

V3 · somme détail ×1 · lecture alias scalaire

<svg aria-label="V3 · même charge · source mise à jour et notification" class="chart" role="img" viewbox="0 0 850 265"><title>V3 · même charge · source mise à jour et notification</title><desc>mirror : 8.511 ns; row_alias : 5.552 ns; id_lookup : 5.374 ns; handle : 5.705 ns; pointer : 5.426 ns</desc><text class="axis" x="220" y="20">0 → 8.51 ns · axe linéaire</text><text x="8" y="57">mirror</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">8.511 ns</text><text x="8" y="97">row_alias</text><rect fill="#6e9472" height="25" rx="3" width="306.58" x="220" y="80"></rect><text x="705" y="97">5.552 ns</text><text x="8" y="137">id_lookup</text><rect fill="#c18a40" height="25" rx="3" width="296.76" x="220" y="120"></rect><text x="705" y="137">5.374 ns</text><text x="8" y="177">handle</text><rect fill="#385f7c" height="25" rx="3" width="315.06" x="220" y="160"></rect><text x="705" y="177">5.705 ns</text><text x="8" y="217">pointer</text><rect fill="#8d697b" height="25" rx="3" width="299.65" x="220" y="200"></rect><text x="705" y="217">5.426 ns</text></svg>

V3 · même charge · source mise à jour et notification

<svg aria-label="V4 · somme principal ×1 · parcours avant par arête visitée" class="chart" role="img" viewbox="0 0 850 185"><title>V4 · somme principal ×1 · parcours avant par arête visitée</title><desc>nested_ids : 9.326 ns; flat_cached : 1.293 ns; csr_cached : 0.840 ns</desc><text class="axis" x="220" y="20">0 → 9.33 ns · axe linéaire</text><text x="8" y="57">nested_ids</text><rect fill="#1b6250" height="25" rx="3" width="470.00" x="220" y="40"></rect><text x="705" y="57">9.326 ns</text><text x="8" y="97">flat_cached</text><rect fill="#6e9472" height="25" rx="3" width="65.16" x="220" y="80"></rect><text x="705" y="97">1.293 ns</text><text x="8" y="137">csr_cached</text><rect fill="#c18a40" height="25" rx="3" width="42.33" x="220" y="120"></rect><text x="705" y="137">0.840 ns</text></svg>

V4 · somme principal ×1 · parcours avant par arête visitée

| V5 · 496 appareils | Tas demandé final, Mio | Pages anonymes, Mio | Pic RSS, Mio |
| --- | --- | --- | --- |
| uniform96 | 2.773 | 3.359 | 6.742 |
| compact64 | 2.727 | 3.316 | 6.625 |
| columns | 2.788 | 3.379 | 6.750 |

### Mesures V2 sur A, B et leur somme, ×1

| Charge de formes | Row96 : demandé, Mio | Row64 : demandé, Mio | Split : demandé, Mio | Row96 : lookup ID, ns |
| --- | --- | --- | --- | --- |
| a-principal | 0.371 | 0.328 | 0.328 | 6.610 |
| b-principal | 0.591 | 0.534 | 0.534 | 6.300 |
| somme-principal | 0.994 | 0.896 | 0.896 | 6.867 |
| a-detail | 0.965 | 0.821 | 0.821 | 7.805 |
| b-detail | 1.248 | 1.063 | 1.063 | 8.899 |
| somme-detail | 2.213 | 1.884 | 1.884 | 8.857 |

V2 : médianes de trois processus, sept rondes internes, un CPU, 512 Mio ; ×10 et ×100 existent aussi dans les données conservées. V3 compare notamment miroir, alias en ligne, lookup ID et handle. La variante pointer est un témoin du microbanc, pas la direction de sûreté retenue. V4 mesure une organisation synthétique de ces inventaires. V5 garde le vrai Hub et ajoute trois appareils calculés, quatre points synthétiques par appareil source : les 1 590 tests réussis appartiennent à l’ancienne campagne V5, pas à une nouvelle suite moteur V6.

Les p95, débit et limites moteur/transports sont détaillés dans V5. Les intervalles se recouvrent et les parcours diffèrent : aucun classement CPU universel de A/B/C n’est démontré. Les allocations demandées, pages anonymes et RSS sont trois mesures distinctes.

<a id="budgets"></a>

Catalogue mémoire / V6

## Le budget de base se décompose, les contenus précédents s’ajoutent.

**CALCULÉ — budget de base, hors contenu variable précédent ; catalogue hypothétique, pas RSS ni moteur complet.** Les allocations de l’index sont sondées séparément ; les autres zones sont des multiplications de layouts et d’hypothèses. Les réservations libres des Vec, en-têtes, fragmentation, processus, files, snapshots, historique et exécution temporaire ne sont pas tous couverts.

Inventaire de formes

Multiplication synthétique

Stockage canonique

<a id="budget-result"></a>

<a id="budget-chart"></a>

<a id="budget-zones"></a>

### Extrapolations du même scénario

<a id="extrapolation"></a>

### Hypothèses communes

| Paramètre | Valeur explicite |
| --- | --- |
| alias_fanout | 1 |
| values_per_virtual | 4 |
| bindings_per_device | 2 |
| calcs_per_world | 32 |
| schemas_shared | 96 |
| transforms_shared | 16 |
| label_bytes | 24 |
| key_bytes | 16 |
| native_id_bytes | 32 |
| decode_workers | 4 |
| decode_buffer_bytes | 65536 |
| event_slots | 1024 |
| command_slots | 256 |
| queue_envelope_bytes | 64 |
| vector_headers | 32 |

### Limites du dimensionnement

- Budget de dimensionnement proposé, pas allocation ni RSS d’un Bank HA complet.

- Meta32, Schema64, Transform64, Component32, Calc48 et Route32 ne contiennent pas implicitement les textes, géométries ou instructions qu’ils référencent.

- 39 conteneurs, 2 actions autonomes par équipement, alias et 32 calculs par réplication sont des hypothèses synthétiques, pas des capacités découvertes dans HA.

- Les services HA sont des contrats partagés ; les candidats HAS_SET restent non résolus.

- Les exports ne prouvent ni unique_id durable, ni bornes/unités originales complètes, ni last_changed/last_reported ; seules formes et dernières mises à jour sont exploitées.

- Les grands scénarios ne sont pas exécutables tels quels dans Bank (pool exemple limité à1Mio) ni dans le moteur actuel (128 définitions calculées maximum) ; ce sont des dimensions proposées, pas une levée des quotas.

- Le pool de valeurs reprend les octets synthétiques du manifeste ; les chaînes de métadonnées sont hypothétiques (24/16/32 octets).

- Les 8 octets de previous_payload remplacent observed_ms : les tailles fixes ne changent pas. Un précédent variable reste une référence ; son ancien texte/blob et son descripteur peuvent ajouter du pool, non isolable dans le manifeste opaque hérité et non inclus dans ces totaux de base.

- La dernière date de mesure source n’est plus conservée dans Row96. Des calculs fondés sur cette date ou sa fraîcheur exigent une donnée transitoire et/ou un historique temporel séparé, hors de ces deux dates.

- Le budget conserve les arêtes parent en plus de Row.parent ; dériver ces arêtes à la reconstruction est une optimisation séparée, pas une mesure déjà faite.

- Capacités denses hors HashMap, sans tombstones/fragmentation. Géométrie, droits/instructions variables, piles des tâches, protocoles, connexions, journaux/historiques et souscriptions supplémentaires restent à chiffrer selon configuration.

- Réserve parsing proposée 4×64 Kio et enveloppes 1024 événements+256 commandes de64 octets ; ce ne sont pas des tailles/limites actuelles de production.

- Les schémas et transformations sont partagés globalement (96 et16), y compris entre répliques identiques.

Par monde synthétique : 39 nœuds d’organisation et 32 calculs. Les alias référencent les valeurs principales, fanout 1 ; un virtuel pour quatre valeurs principales (arrondi par monde). Les bindings sont comptés à part des contrats ; la cible est hypothétique. Les 96 schémas et 16 transformations sont partagés globalement, donc ne sont pas multipliés par l’échelle.

Les textes supposent 24 octets par label, 16 par clé et 32 par identifiant natif d’appareil, plus des répertoires de 8 octets ; le pool synthétique existant s’ajoute. Le probe HashMap mesure les octets réservés demandés à l’allocateur pour `HashMap<u64, Handle8>`, avec sa capacité réelle : ce n’est pas son RSS. Ne pas le confondre avec le seul payload 16 octets par paire dans demo.json.

La réserve d’exécution ajoute quatre buffers de parsing de 64 Kio et 1 280 enveloppes de 64 octets pour événements/commandes ; ce sont des hypothèses, pas les limites actuelles de production. Les en-têtes de conteneurs sont aussi comptés. Chaque total additionne seulement ses zones disjointes. Les trois variantes partagent les mêmes hypothèses ; un écart ne vaut pas un gain produit mesuré. L’échelle ×1000 est une extrapolation, même lorsqu’un microbanc ancien a réellement mesuré ×100. Les budgets de pool ci-dessus conservent leur hypothèse de contenu : ils ne mesurent pas le surcoût de rétention des contenus variables précédents et n’en font pas un coût nul. Le pool théorique des charges somme dépasse dès ×10 la borne de 1 Mio du Bank de démonstration ; les 32 calculs par monde deviennent 320 à ×10 et 3 200 à ×100, au-delà de la limite livrée de 128 calculs. Ces scénarios sont du calcul de dimensionnement, aucune exécution validée sous ces quotas. Changer quotas, pools, chiffrement/persistance et configurations futures nécessitera ses propres contrats et mesures. Le budget produit de 32 Mio anonymes concerne toutes les briques et devra être vérifié sur un moteur intégré.

<a id="preuves"></a>

Catalogue mémoire / V6

## Chaque besoin a sa preuve et sa limite.

V4 a relu l’export fourni : cinq conversations, 43 messages balisés dont 23 utilisateur. Une sixième conversation est exclue par l’archive et le début de C04 manque. Cette couverture partielle est conservée ; V6 ne prétend pas avoir relu des échanges privés absents. La présente session complète le besoin de structures détaillées, conversions, commandes, fenêtres et coûts complets.

| Besoin retenu | Où le retrouver | Niveau de preuve |
| --- | --- | --- |
| Stockage 96 octets et alternatives | 18 layouts ; aller-retour des alternatives ; tableau de choix. | Modèle testé, moteur non migré. |
| Familles, maisons, étages, pièces, zones | Validation topologique, chevauchement, géozone distincte ; CSR. | Topologie synthétique, droits hors modèle. |
| Alias sans copie et calculs propres | 200/201 → 100 ; 202 → 101 ; stale génération/epoch et compaction. | Notifications et scheduler V6 non implémentés. |
| Actions, get, set et effets physiques | Flags séparés, binding cible et intention vers le propriétaire. | Garde du Hub à conserver ; aucun ordre physique dans ce travail. |
| Unités, précision, échelle et conversions | Schema64, Numeric32, Transform64 ; exemple 127 ↔ 50 %. | Layouts et contrat proposé ; conversions réelles étudiées en V5. |
| Composites, binaire et timestamps | Pool borné, parser little endian, publication versionnée, précédente typée et deux dates. | Format prototype ; collecte/persistance à développer. |
| Moyennes 1 min / 5 min / 1 h / 24 h | Historique partagé, couverture, quatre résultats et budget séparé. | Prototypes V5 distincts du futur catalogue. |
| HA A/B/somme et extrapolation | Mesures V2–V5 conservées ; budgets ×1/10/100/1000 explicités. | Formes anonymisées et hypothèses nouvelles, pas données brutes. |

[Analyse V4 et sources des intentions](../preuves/documents/proposition/analyse/catalogue-memoire-v4.html) · [Couverture de l’export](../preuves/documents/proposition/analyse/orientations-v4/corpus.json) · [V5 : vrai moteur et fenêtres](../preuves/documents/proposition/analyse/catalogue-memoire-v5.html) · [V2 : catalogue](../preuves/documents/proposition/analyse/catalogue-memoire-v2.html) · [V3 : alias](../preuves/documents/proposition/analyse/catalogue-memoire-v3.html)

- [Périmètre et reproduction V6](../../../tests/benchmarks/memoire-structure-v6/README.md)

- [Budgets et mesures importées JSON](../../../tests/benchmarks/memoire-structure-v6/sorties/budgets.json)

- [IDs, résolutions et capacités des Vec](../../../tests/benchmarks/memoire-structure-v6/demo.json)

- [Tests structurels Rust](../../../tests/benchmarks/memoire-structure-v6/tests.rs)

- [Mesures V2](../../../tests/benchmarks/catalogue-banc/sorties/campagnes/20261025T104218Z-d66e645aa2ad/resultats.json)

- [Mesures V3 alias](../../../tests/benchmarks/alias-banc/sorties/campagnes/20261025T113014Z-602c1a8b466f/resultats.json)

- [Mesures V4 organisation](../../../tests/benchmarks/organisation-banc/sorties/campagnes/20261025T125921Z-d031adc6cd1b/resultats.json)

- [Index des campagnes V5](../../../tests/benchmarks/moteur-suite-banc/sorties/campagnes-v5.json)

- [Manifest des formes HA anonymisées](../../../tests/benchmarks/catalogue-banc/charges/manifest.json)

Les fichiers publiés n’incluent ni conversations brutes, ni données HA privées, ni secrets. Aucune migration de production, aucun déploiement et aucune commande physique ne sont réalisés. La suite complète du dépôt exécutée en V5 reste une preuve de cette campagne ; V6 revendique ses 24 tests structurels ciblés, ses layouts et ses calculs, sans rebaptiser cette ancienne exécution en validation d’un moteur V6.
