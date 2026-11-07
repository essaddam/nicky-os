# Étude : deux ha memoire v1

> Étude datée ; recommandations et qualifications restent attribuées à leur source.

Les deux instantanés Home Assistant ont été analysés : états, attributs, registre des entités, registre des équipements et catalogue des services. Les chiffres ci-dessous remplacent l’hypothèse précédente « une action par valeur » pour ces exports.

**Données exportées, pas état en direct.** Les exports privés retrouvés appartiennent au dossier d’étude constitué en octobre 2026. Ils sont déjà expurgés. Aucun identifiant, nom de personne, lieu, appareil, URL ou valeur n’est publié ; seules les statistiques et empreintes des fichiers sont conservées. Les chaînes mesurées peuvent être plus courtes que les originales.

### 1. Ce que contiennent réellement les deux exports

| Mesure | Instance A | Instance B | Somme |
| --- | --- | --- | --- |
| États d’entités actifs | 986 | 1278 | 2264 |
| Entités au registre, actives ou non | 1524 | 1830 | 3354 |
| Registre sans état dans cet export | 547 | 556 | 1103 |
| Entités désactivées au registre | 547 | 556 | 1103 |
| Équipements enregistrés | 206 | 290 | 496 |
| Équipements avec au moins une entité active liée | 162 | 282 | 444 |
| Entités actives sans équipement lié | 37 | 110 | 147 |
| Définitions de services/actions | 336 | 582 | 918 |
| Schémas de service lisibles | 335 | 579 | 914 |
| Schémas expurgés/non objets : non analysables | 1 | 3 | 4 |
| Services avec cible déclarée | 193 | 247 | 440 |
| Champs de premier niveau dans les services | 634 | 1020 | 1654 |
| Entités affichant l’unité % | 54 | 47 | 101 |
| Entités exposant au moins une borne reconnue | 33 | 42 | 75 |

Les 496 équipements précédemment utilisés par le banc sont retrouvés par la somme des deux registres. Une entité peut être virtuelle ou sans équipement lié : elle ne crée pas automatiquement un équipement fictif. Les entités sans état ne sont pas toutes désactivées ; registre, disponibilité et activité sont des notions distinctes.

### 2. Types des valeurs observées

| Type observé | Instance A | Instance B | Somme |
| --- | --- | --- | --- |
| boolean | 69 | 158 | 227 |
| enum_candidate | 112 | 186 | 298 |
| float | 31 | 100 | 131 |
| integer | 107 | 181 | 288 |
| text | 125 | 122 | 247 |
| unknown | 542 | 531 | 1073 |

Les nombres sont reconnus strictement ; integer respecte i64 et float reste fini. boolean est une projection on/off seulement pour les domaines explicitement retenus. enum_candidate signifie état textuel d’un domaine connu : ce n’est pas la liste complète des valeurs admises. unknown regroupe unknown/unavailable ; un état inconnu ne prouve ni lecture seule, ni absence de commande, ni absence de type numérique.

### 3. Les actions : compter les contrats sans inventer les liaisons

Une entrée du catalogue de services devient ici **une définition d’action partagée**. light.turn_on n’est pas dupliquée pour chaque lumière : ses paramètres et sélecteurs appartiennent au contrat. Le catalogue seul ne dit pas combien d’actions concrètes chaque appareil accepte ; les supported_features, modes, cibles et schémas partiellement expurgés exigent une résolution complémentaire. Aucun service n’a été exécuté pour vérifier une capacité.

| Indicateur | A | B |
| --- | --- | --- |
| Sans cible explicite | 142 | 332 |
| Sans champ déclaré (cible éventuelle en plus) | 123 | 174 |
| Schémas illisibles réservés quand même en mémoire | 1 | 3 |

Sans cible déclarée ne veut pas dire sans effet ni sans paramètre : un service peut être global ou décrire une cible dans ses champs. Les services incluent des gestes, des réglages, de la lecture et des opérations d’administration ; les classer tous comme set serait faux. Les entités button et les scripts sont comptées dans les états existants, les services press/run dans les contrats ; aucun nouveau bouton fictif n’est ajouté.

| Domaine public / autres regroupés | États A | Services A | États B | Services B |
| --- | --- | --- | --- | --- |
| alarm_control_panel | 1 | 7 | 1 | 7 |
| automation | 13 | 5 | 10 | 7 |
| backup | 0 | 1 | 0 | 1 |
| button | 41 | 1 | 88 | 1 |
| calendar | 1 | 2 | 3 | 4 |
| camera | 0 | 7 | 4 | 7 |
| climate | 9 | 10 | 0 | 12 |
| conversation | 0 | 2 | 0 | 2 |
| cover | 1 | 10 | 8 | 12 |
| date | 0 | 1 | 0 | 1 |
| datetime | 0 | 1 | 0 | 1 |
| device_tracker | 20 | 1 | 8 | 1 |
| fan | 0 | 9 | 0 | 9 |
| frontend | 0 | 2 | 0 | 2 |
| hassio | 0 | 15 | 0 | 15 |
| homeassistant | 0 | 13 | 0 | 66 |
| humidifier | 0 | 5 | 0 | 7 |
| image | 1 | 1 | 5 | 1 |
| input_boolean | 0 | 4 | 1 | 6 |
| input_button | 0 | 2 | 0 | 4 |
| input_number | 0 | 4 | 0 | 9 |
| input_select | 2 | 7 | 2 | 13 |
| input_text | 0 | 2 | 2 | 4 |
| light | 33 | 3 | 31 | 9 |
| lock | 1 | 3 | 0 | 3 |
| logbook | 0 | 1 | 0 | 1 |
| media_player | 32 | 24 | 51 | 26 |
| mqtt | 0 | 3 | 0 | 3 |
| notify | 3 | 7 | 3 | 24 |
| number | 19 | 1 | 31 | 5 |
| other_domains | 8 | 115 | 12 | 229 |
| persistent_notification | 0 | 3 | 0 | 3 |
| person | 3 | 1 | 2 | 3 |
| recorder | 0 | 5 | 0 | 6 |
| remote | 0 | 6 | 2 | 6 |
| scene | 0 | 5 | 0 | 5 |
| script | 0 | 4 | 10 | 14 |
| select | 22 | 5 | 55 | 6 |
| sensor | 537 | 0 | 572 | 1 |
| siren | 0 | 3 | 1 | 3 |
| switch | 21 | 3 | 132 | 3 |
| system_log | 0 | 2 | 0 | 2 |
| text | 0 | 1 | 6 | 1 |
| time | 0 | 1 | 0 | 1 |
| timer | 0 | 6 | 0 | 9 |
| tts | 0 | 3 | 0 | 3 |
| update | 59 | 3 | 148 | 3 |
| vacuum | 0 | 9 | 0 | 9 |
| water_heater | 1 | 5 | 1 | 7 |
| weather | 1 | 1 | 1 | 1 |
| zone | 1 | 1 | 1 | 4 |

### 4. Coût des lignes : deux représentations clairement séparées

**Vue principale :** V = un état par entité active, E = tous les équipements du registre, A = toutes les définitions de services, y compris les contrats illisibles réservés. N=V+E+A. Un service est partagé à l’intérieur d’une installation ; les contrats des deux installations ne sont pas dédupliqués entre eux.

**Vue développée :** on ajoute une fiche par nœud d’attribut JSON, y compris les objets/listes et leurs feuilles. Le record racine des attributs de chaque entité est compté. Cette représentation conserve toute la structure ; elle majore un modèle où les métadonnées seraient stockées uniquement dans des descripteurs partagés. Chaque feuille et conteneur n’est compté qu’une fois.

| Scénario | N principal | 64 o principal | 96 o principal | N développé | 64 o développé | 96 o développé |
| --- | --- | --- | --- | --- | --- | --- |
| Instance A | 1528 | 97 792 o · 0.093 Mio | 146 688 o · 0.140 Mio | 5435 | 347 840 o · 0.332 Mio | 521 760 o · 0.498 Mio |
| Instance B | 2150 | 137 600 o · 0.131 Mio | 206 400 o · 0.197 Mio | 6808 | 435 712 o · 0.416 Mio | 653 568 o · 0.623 Mio |
| Somme ×1 | 3678 | 235 392 o · 0.224 Mio | 353 088 o · 0.337 Mio | 12243 | 783 552 o · 0.747 Mio | 1 175 328 o · 1.121 Mio |
| Somme ×10 | 36780 | 2 353 920 o · 2.245 Mio | 3 530 880 o · 3.367 Mio | 122430 | 7 835 520 o · 7.473 Mio | 11 753 280 o · 11.209 Mio |
| Somme ×100 | 367800 | 23 539 200 o · 22.449 Mio | 35 308 800 o · 33.673 Mio | 1224300 | 78 355 200 o · 74.725 Mio | 117 532 800 o · 112.088 Mio |

Ces produits sont exacts pour les nombres de fiches et layouts retenus. Ils ne sont ni le RSS des Home Assistant ni celui de Moli. Lire un ancien état ne donne pas le nombre de changements par seconde, le maximum de chaînes ni le nombre d’invocations simultanées.

Vérification complémentaire sous Linux ARM64 : des tableaux de 3 678 puis 12 243 fiches ont été alloués par le banc Rust. Leurs contenus demandés correspondent exactement aux totaux 64/96 o ci-dessus. [Résultats bruts](../preuves/documents/proposition/analyse/layout-deux-ha-linux.jsonl). Il s’agit des octets de contenu des tableaux ; pas du RSS ni des payloads externes.

### 5. Que pèsent les attributs et les données annexes ?

| Nœuds d’attributs | A | B | Somme |
| --- | --- | --- | --- |
| boolean | 403 | 120 | 523 |
| float | 50 | 74 | 124 |
| integer | 518 | 381 | 899 |
| list | 73 | 98 | 171 |
| object | 986 | 1278 | 2264 |
| text | 1877 | 2707 | 4584 |

Une estimation supplémentaire réutilise les longueurs UTF-8 mesurées sur ces exports expurgés : identités et libellés, textes observés, codes enum candidats, clés d’attributs uniques par installation, contrats de service sous forme JSON compacte ; plus 12 o de répertoire par fiche et 16 o par en-tête composite + 8 o par lien enfant. En format 64, Numeric32 est ajouté pour chaque nombre effectivement observé ; les pourcentages ont une réserve de 32 o. En format 96, Numeric32 est déjà inline. Un état unknown d’un capteur numérique ne permet pas d’en déduire le descripteur : les extensions manquantes restent à inventorier.

| Scénario | 64 o principal + modèle | 96 o principal + modèle | 64 o développé + modèle | 96 o développé + modèle |
| --- | --- | --- | --- | --- |
| Instance A | 318 757 o · 0.304 Mio | 363 237 o · 0.346 Mio | 710 842 o · 0.678 Mio | 862 170 o · 0.822 Mio |
| Instance B | 503 276 o · 0.480 Mio | 563 084 o · 0.537 Mio | 966 615 o · 0.922 Mio | 1 160 919 o · 1.107 Mio |
| Somme ×1 | 822 033 o · 0.784 Mio | 926 321 o · 0.883 Mio | 1 677 457 o · 1.600 Mio | 2 023 089 o · 1.929 Mio |
| Somme ×10 | 8 220 330 o · 7.840 Mio | 9 263 210 o · 8.834 Mio | 16 774 570 o · 15.997 Mio | 20 230 890 o · 19.294 Mio |

**Modèle partiel, non borne maximale :** pas de table de hachage réelle mesurée, pas de padding/allocateur, pas de réserve de capacité, pas d’historique, d’outbox, de fichiers/images, de moteur de workflows ni de file d’invocations. Les attributs ne sont pas inclus dans la vue principale ; ils le sont dans la vue développée. Les contrats JSON servent ici de budget reproductible, pas de promesse de taille d’un futur schéma compilé. Un contrat absent/expurgé est réservé en ligne mais sa description complète est inconnue.

### 6. Ce qui manque pour dimensionner exactement les actions par équipement

- Résoudre chaque service vers les cibles et supported_features réels, sans exécution ; conserver une liste explicite des correspondances non prouvées.

- Choisir : un contrat partagé + liens compacts par cible, ou une fiche de 64/96 o par action concrète. La seconde représentation peut coûter bien davantage que le nombre de services.

- Pour K liaisons supplémentaires : ajouter 4K o pour des références u32 seules (index et portée en plus), ou 64K / 96K o si chaque liaison devient une fiche autonome. K n’est pas inventé ici.

- Ajouter les entités désactivées si elles doivent être préchargées, les types autorisés mais non observés, les maxima des champs texte et les quotas de composites.

- Comparer sous Linux les allocations de la représentation complète, le RSS anonyme, les lectures et mutations à ×1/×10. Le banc de layout déjà exécuté prouve 64/96 o, pas le coût complet de ces exports.

Reproduction : [analyseur hors ligne](../preuves/documents/proposition/analyse/inventorier-ha-memoire.py) ; [agrégats et empreintes des entrées](../preuves/documents/proposition/analyse/inventaire-ha-memoire-v1.json). La racine des exports reste privée et est fournie en argument ; elle n’est pas inscrite dans le rapport.
