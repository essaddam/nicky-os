# Historique et énergie

> Référence fonctionnelle reprise et raccordée à la V3. Les limites de qualification sont conservées.
> État transversal et écarts : [synthèse V3](../synthese.md).

Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.


## Historique (`modules/history/moli-history`)

- SQLite `data/history.db`, enregistrement **au changement** (le hub n'émet que les
  changements), `[server] history_days` jours (30 par défaut), affinés par famille et par
  point (ci-dessous), purgé toutes les 6 h. La purge garde, pour
  chaque point, le **dernier échantillon antérieur au seuil** : une courbe qui commence au
  seuil connaît sa valeur de départ, et une valeur stable depuis des mois reste connue.
- Le recorder lit le bus sans jamais l'attendre et passe des lots (2 s ou 1 000 changements)
  à un rédacteur, par une file de 64 lots. **File pleine** : le lot en attente est gardé, dans
  la limite de 4 000 lignes ; au-delà, chaque point n'y garde que son dernier changement
  (`rows_merged`), et s'il reste plus de 2 000 points distincts, les plus anciens sont
  abandonnés (`rows_dropped`). La mémoire reste bornée quoi qu'il arrive. L'énergie a son
  propre abonné au bus : une saturation de l'historique ne la ralentit pas.
- Lecture : `series(point, from, to, max_points)` → valeurs brutes, ou seaux (moyenne, min,
  max, nombre) quand il y en a trop.
- Surfaces : `/api/history` (courbes du dashboard), outil MCP `history` (statistiques +
  série compacte) et **`history_sql`** pour les agents : une seule requête `SELECT`, `ATTACH`,
  `PRAGMA`, `BEGIN` interdits, 2 s et 200 lignes maximum, 64 Ko par valeur, sur la vue
  `history(point, ts, kind, num, txt)`.
- Utilisé par : les courbes, les passages du jour (caméras), « dernier passage » à la porte,
  Moli (questions sur le passé), le nœud d'automatisme… (les automatismes lisent l'état
  courant, pas l'historique).
- Ordre de grandeur : ~2,5 Mo pour environ 70 appareils sur 30 jours.
- Résumés horaires (`rollup.rs`, calcul pur, pas encore branché) : une heure UTC par
  statistique, selon l'opération choisie pour le point (moyenne pondérée par la durée avec
  min et max, somme de consommations, comptage, durée par état), avec `covered_ms`, le
  nombre de changements, la dernière valeur (ancrage de l'heure suivante), la qualité et
  l'origine ; regroupement en jours et mois locaux (journées de 23 ou 25 h). `Null` = non
  couvert, une valeur n'est crue que pendant une fraîcheur réglable, une heure vide n'a pas
  d'agrégat (≠ zéro). Fuseaux dont minuit ne tombe pas sur une heure UTC pleine : refusés.

## Récent partagé Turso (C2)

`[storage] hot_backend = "sqlite"` reste le défaut. Le choix explicite `"turso"`
ouvre `data/moli.db` pour l’historique et l’énergie, avec un seul rédacteur.
Il ne copie ni ne remplace les anciennes bases : migration et retour arrière
restent C3. Les durées B1 et leur validation humaine sont les mêmes, mais la purge
n’efface que des relevés déjà publiés par l’archive ; aucune rétention courte n’est
activée par le choix du moteur. Ce que ce choix ne couvre pas encore est listé
[plus bas](#limites-du-récent-turso).

Le moteur Turso n’est pas dans l’image livrée, qu’il alourdirait d’un tiers
([mesure](../tests/budget-performance.md#taille-de-limage--mesure-du-23-décembre-2026)) :
c’est une [option de construction](../exploitation/operations.md#construire-limage). Sans elle,
`"turso"` est refusé à la vérification de la configuration, avant tout démarrage. Les
tests du dépôt s’exécutent toujours avec le moteur.

Avant Tokio et l’ouverture du moteur, le binaire prépare `data/tmp` puis se
réexécute avec `TURSO_TMPDIR` désignant ce dossier. Toutes les connexions utilisent
`temp_store=MEMORY`, `synchronous=FULL` et un cache de pages de 1 Mio par connexion.
Les seaux numériques sont accumulés dans l’ordre des rowid, sans table de tri
temporaire ; leur moyenne, minimum, maximum et nombre gardent le contrat SQLite.
La moyenne du flux Turso utilise la sommation compensée des entrées `REAL`,
vérifiée contre le SQLite embarqué 3.53.2, pour conserver les petits termes
lors d'une forte annulation. Ce calcul ne promet pas une moyenne mathématique
exacte pour toute entrée finie : il conserve aussi les débordements intermédiaires
du référentiel SQLite. Les régressions comparent les réponses complètes des deux
façades ; une évolution du SQLite embarqué doit revalider cette parité.
Le contrôle des totaux d’énergie parcourt les heures sans tri intermédiaire.
Chaque courbe Turso utilise une transaction de lecture commune au catalogue,
au compte SQL unique, aux ancres et aux valeurs. Un commit concurrent ne peut
pas mélanger deux états dans la même réponse ; la lecture suivante voit le
nouvel état. Succès, retours anticipés et erreurs ferment cette transaction.
Le parcours d’un curseur réutilise son waker sur le même thread, sans allocation
de ce waker à chaque ligne. Arrêt anticipé et erreur libèrent le curseur et
réinitialisent l’instruction avant réutilisation de la connexion.
Une panne d’ouverture ou de réparation
reste visible dans `/api/health` et `/api/system` ; les services de stockage
concernés restent arrêtés et le reste du hub peut démarrer. Si une autre commande de Moli
tient encore le fichier, un import par exemple, le démarrage l’attend cinq secondes ; au-delà,
relancer Moli quand elle est finie.

Une transaction contient ensemble le relevé ou l’heure d’énergie, ses totaux,
sa séquence, son opération d’outbox et les octets immuables du journal d’export.
Les lots ordinaires sont bornés à 500 opérations ou 100 ms. Un relevé d’énergie
couvrant au plus 745 heures reste une intention indivisible. Les imports se
reprennent par tranches de 500, leur progression étant validée avec les données.
Les accumulateurs de jours/mois sont vérifiés et leur réparation est reprenable.

Le client est optionnel : sans `[archive]`, aucune tâche réseau d’export n’est
créée. Présent, le bloc contient `url` (défaut `http://127.0.0.1:8791`),
`token_secret` (défaut `token`, dans l’instance de coffre `archive`) et
`max_pending_bytes` (défaut 512 Mio, 1 octet à 1 Tio). Aucune valeur de jeton ne
figure dans le TOML ni les diagnostics. HTTP est limité aux adresses privées ou
bouclage, TLS utilise les autorités habituelles ; les redirections sont refusées.

Un lot part à 5 000 opérations ou cinq minutes d’attente de la plus ancienne,
avec bornes de taille D13, un seul lot en vol et reprise exponentielle de 1 s à
5 min. Le statut reçu et le statut publié sont distincts : seule la publication
vide l’outbox. Le journal garde ensuite chaque opération au moins sept jours, comptés en
temps de marche de Moli : une horloge fausse ou remise à l’heure ne les abrège pas. Une
génération restaurée rejoue le journal, même après purge métier ;
une position sous `replay_floor` est refusée. Une archive **en avance** sur le fichier
l’est aussi : `moli.db` est alors une copie plus ancienne, et ses prochaines séquences
porteraient des numéros déjà reçus. À chaque ouverture, la table `archive_fence` retient
donc la dernière séquence du fichier jusqu’à la réponse de l’archive : une sauvegarde
restaurée comme l’instantané d’un volume ou d’une machine virtuelle est reconnu dès que
Moli démarre dessus, quoi qu’il ait enregistré entre-temps. Le refus est durable ; il ne
cesse que devant une archive qui ne dépasse pas la copie, jamais parce que les séquences
locales l’ont rattrapée. Les diagnostics exposent l’identité d’installation à donner au
service d’archive, les octets en attente, le plafond, l’alerte à 80 %, les positions et
les expurgations à vérifier, sans valeur métier. La page Système montre ce qui arrête
l’export et le remplissage du tampon ; le journal du serveur le dit aussi, une fois par
cause. Une archive occupée à publier est redemandée sans bruit ; elle n’est signalée que si
cela dure une minute. Une saturation refuse la transaction ; elle n’efface pas les
opérations non publiées.

Les courbes REST et les commandes CLI conservent leurs formats. Sur Turso, les
agents utilisent `history_query`, fermé et borné ; aucun SQL arbitraire n’est
exécuté. `history_sql` reste disponible sur SQLite. Voir [API](api.md#43-règles-de-history_sql).
`energy import` calcule les prix sur l’import entier avant ses tranches et adresse
le processus vivant quand il possède déjà le fichier. `backup` garde sa règle :
Moli arrêté, `moli.db` et ce que son WAL contient encore sont copiés puis vérifiés
comme les deux autres bases ([exploitation](../exploitation/operations.md#sauvegarder-et-restaurer)).
Cette copie ne constitue pas une sauvegarde coordonnée du service d’archive :
ses pins et vérifications appartiennent à D2.

### Limites du récent Turso

Constat du 22 décembre 2026, à la reprise de C2 dans l’organisation actuelle du dépôt :

- **Maison neuve seulement.** `history.db` et `energy.db` ne sont ni lus ni copiés. Tant
  que l’un d’eux est présent sans `moli.db`, `"turso"` est refusé au démarrage : la
  migration (C3) reconnaîtra une maison à reprendre à l’absence de `moli.db`. Ranger ces
  fichiers hors du dossier de données fait repartir courbes et totaux de zéro. Revenir à
  `"sqlite"` rouvre les anciens fichiers, sans ce que `moli.db` a reçu entre-temps ; la
  section `[archive]` est alors refusée, il faut la retirer aussi.
- **Compteurs périodiques refusés.** Une configuration qui contient `[[energy.periodic]]`
  avec `"turso"` est refusée à la vérification, avant tout démarrage : leurs tables
  n’existent que dans `energy.db`.
- **Journal d’export sans archive.** Chaque relevé alimente le journal, même sans
  `[archive]`, et rien d’autre qu’une publication ne le vide ni n’autorise la purge B1 :
  `moli.db` grossit sans rien effacer. Une fois `max_pending_bytes` atteint, les écritures
  d’historique et d’énergie sont refusées (`archive_buffer_full`), import compris ; un
  avertissement le rappelle au démarrage.
- **Restauration sans l’archive.** Restaurer un `moli.db` plus ancien que son archive
  arrête l’export, sans rien purger ni perdre en silence. Aucun outil ne fusionne encore
  les deux suites d’opérations : restaurer aussi l’archive à une position compatible (#118).
  Une archive neuve n’est acceptée que si `replay_floor` vaut zéro, donc avant la première
  purge du journal : au moins sept jours de marche de Moli après la première publication,
  davantage si l’export est arrêté. Ensuite, aucune commande n’en relie une autre. Deux
  machines qui écriraient en même temps à partir du même `moli.db` ne sont pas toujours
  distinguées : n’en garder qu’une en marche.
- **Retour en arrière sans redémarrage.** Une machine virtuelle ramenée à un instantané qui
  contient sa mémoire reprend Moli en marche : le fichier a reculé, mais rien ne l’a rouvert.
  Si Moli enregistre plus que l’écart avant son prochain échange, l’archive garde les
  opérations effacées et ne reçoit jamais les nouvelles qui portent les mêmes numéros.
  Redémarrer Moli aussitôt après un tel retour.
- **Archive remplacée et plafond bas.** Le journal garde une semaine d’opérations publiées.
  Une archive neuve ou restaurée fait compter à nouveau dans `max_pending_bytes` tout ce qui
  lui manque : si le plafond est plus petit, les écritures sont refusées jusqu’à ce qu’elle
  l’ait repris.
- **Lot annulé.** Un disque ou un journal plein annule le lot en cours, au plus 500 relevés
  d’historique, sans emporter les lots suivants. Une valeur que le fichier ne peut pas tenir
  (nombre non fini, texte de plus de 4 Mio, nom de point vide, trop long ou avec un caractère
  de contrôle) est laissée de côté seule ; le journal du serveur nomme alors son point.
- **Énergie calculée par Moli.** Un compteur `integrate` ou `estimate` ne vit qu’en mémoire
  tant que son relevé est refusé : si le journal d’export est plein et que Moli redémarre,
  cette énergie est perdue. Un compteur qui compte lui-même la rattrape au relevé suivant.
- **Import pendant que Moli tourne.** `energy import` passe alors par l’adresse de
  `[server] listen`. Si elle nomme une adresse du réseau local (ni `127.0.0.1` ni `0.0.0.0`),
  ou dans une maison de démonstration, le serveur refuse : arrêter Moli, puis importer.
- **Archive sans catalogue.** Le cœur n’envoie encore ni familles, ni unités, ni règles
  d’agrégation : l’archive range tous les relevés d’historique dans le groupe `other` et n’en
  calcule aucun résumé. Seuls les totaux d’énergie sont résumés, marqués estimés.
- **Textes longs.** Un texte de plus de 4 000 caractères reste entier dans `moli.db`, mais
  l’archive n’en reçoit que le début ; la fin disparaît avec la purge locale.
- **Écritures plus fréquentes.** Chaque lot est validé sur le disque (`synchronous = FULL`),
  jusqu’à dix fois par seconde, contre une fois toutes les deux secondes et en `NORMAL` avec
  SQLite. L’usure d’une carte SD ou d’un disque flash n’a pas été mesurée.
- **Non qualifié.** Les [mesures natives](../tests/budget-performance.md#cœur-récent-c2--comparaison-native-du-21-octobre-2026)
  dépassent le budget de lecture sur trente jours, et les
  [critères de fin](../tests/budget-performance.md#critères-de-fin-de-c2) ne sont pas tous
  remplis. Ne pas basculer une maison habitée avant.

<a id="politiques-de-conservation-storage-cratesmoli-historysrcpolicyrs"></a>

## Politiques de conservation (`[storage]`, `modules/history/moli-history/src/policy.rs`)

Sans section `[storage]`, tout est écrit et gardé `history_days` jours
(test `without_a_new_configuration_the_purge_is_the_one_before`, qui compare à l'ancienne
requête).

**Familles.** Chaque point appartient à une famille, déduite de sa sémantique puis de son
unité (`policy::family`), jamais du seul type : le type ne départage que les points sans
sémantique ni unité (un bouton, un texte → états ; un nombre → autre).

| Famille | Contient |
|---|---|
| `power` | puissance, puissance apparente, courant, tension secteur (V) |
| `climate` | température, humidité, pression, luminosité, ppm |
| `energy` | compteurs (kWh, Wh) ; leurs heures vivent aussi dans `energy.db` |
| `states` | marche/arrêt, contacts, serrures et ouvre-portes, présence, fuites, fumée, luminosité et couleur d'une lampe, boutons, textes |
| `diagnostic` | santé technique explicitement déclarée `diagnostic` (charge, mémoire, durée, trafic, température de puce), signal, link quality, batterie, tension de pile (`voltage` en mV d'un appareil sur pile, ou un nom de batterie) |
| `other` | le reste : un pourcentage sans sémantique, une mesure en mV qui n'est pas une pile (ORP d'une piscine) |

La sémantique explicite `diagnostic` prime sur l'unité : la température d'une puce peut
être du diagnostic, tandis qu'une température ambiante reste du climat. Les unités `B`,
`B/s`, `Mbit/s` seules ne reclassent aucun point. Les points existants et la règle de
tension de pile conservent leur classement. Une reclassification ne réduit jamais un
plancher de conservation sans la validation humaine décrite plus bas.

L'association famille → agrégation (moyenne pondérée, somme, durées, comptage) n'est pas
faite ici : le module de résumés n'est pas encore fusionné, elle revient à son ticket.

**Priorité** : la règle du point (`[[storage.point]]`, la première qui correspond), puis sa
famille (`[storage.policy.<famille>]`), puis `history_days`. Un motif est un identifiant de
point où `*` remplace n'importe quelle suite de caractères (`z2m:*/linkquality`).

```toml
[storage.history]
exclude = ["z2m:*/linkquality", "tapo:*/rssi"]   # plus jamais écrits
include = ["z2m:bureau_routeur/linkquality"]     # écrit même s'il est exclu

[storage.policy.climate]
days = 90

[storage.policy.diagnostic]
days = 7

[[storage.point]]
match = "z2m:cave_thermometre/temperature"
days = 365
```

Validation au démarrage, messages dans la langue de la maison : famille inconnue, durée hors
de 1 à 36 500 jours, motif vide, clé inconnue.

**Exclure n'est pas purger.** Un point exclu n'est plus écrit ; ce qui est déjà enregistré reste
et suit sa durée. L'énergie a son propre abonné au bus : un compteur exclu de l'historique
reste compté exactement (test `an_excluded_point_is_not_written_and_its_energy_stays_exact`).

**Purge par lots.** Point par point, au plus 5 000 lignes par requête, le rédacteur relâché
entre deux lots (2 ms). Chaque lot vérifie, dans sa propre requête, que le plancher du point
n'a pas été relevé au-dessus de celui qui a décidé la coupe, que les purges ne sont pas
suspendues et que la génération de garde est inchangée. Il consulte aussi les maxima
**déjà admis mais pas encore persistés**, sous le même verrou que leur admission : une
hausse reçue entre deux lots protège dès le lot suivant, sans attendre son worker.
Sinon, plus rien ne part : les lots
du recorder passent entre deux (test
`pruning_goes_by_lots_and_writes_pass_in_between`). SQL portable (pas de `DELETE … LIMIT`),
toujours par la clé primaire, ancrage conservé.

**Garde des réductions** (`modules/history/moli-history/src/retention.rs`). Chaque point a un
**plancher** dans `history.db` (table `retention`) : la durée pendant laquelle il est gardé
jusqu'ici. Au premier démarrage, tous les points déjà enregistrés reçoivent `history_days`
(Moli avant toute politique) ; un point apparu ensuite reçoit sa durée configurée **avec sa
première ligne, dans la même transaction** (la plus longue possible si son appareil est encore
inconnu) : un arrêt avant la passe suivante ne le laisse jamais sans plancher. Une passe garde
chaque point la plus longue de son plancher et de sa durée configurée :

- une durée **plus longue** s'applique tout de suite et **relève le plancher** aussitôt, même si
  une autre réduction attend : la ramener ensuite est une réduction comme une autre. Le
  plancher est relevé **dès la publication de son appareil** (`DeviceUpserted` sur le bus,
  et relecture de toutes les descriptions du hub au démarrage et après une perte d'événements,
  points exclus compris), **à chaque écriture du point**, dans la transaction de ses lignes, et
  par chaque passe. Les publications mettent en file les points concernés (une entrée par
  point), écrite par une seule tâche et vidée avant l'arrêt. Elles conservent le maximum
  des durées certaines observées, associé à une **génération de consentement par point**
  (`retention_consent`). Dans la transaction d'écriture, ce maximum s'applique seulement si
  aucun consentement plus récent ne l'a remplacé ; la durée certaine actuelle s'applique
  toujours. Une ancienne publication ne défait donc pas une réduction validée depuis, même
  si son lot était déjà sorti de la file. La validation capture aussi la **position d’émission
  du bus** : les anciennes descriptions encore dans le récepteur ne reçoivent pas la
  génération nouvelle au seul motif qu’elles sont consommées plus tard. Une publication
  émise après cette borne reste nouvelle. Les positions tiennent compte des événements
  perdus (`Lagged`), et la capture d’un instantané et son admission prennent ensemble le
  verrou de consentement. Une reprise remplace aussi les observations antérieures quand
  sa durée validée est identique au plancher (30 → 30).
  Toute hausse de plancher échouée **bloque les suppressions avant de rendre le verrou
  SQL**, puis **suspend les purges, durablement**
  (`retention_guard` et `retention_log`) : plus rien n'est supprimé tant qu'une personne
  n'a pas vu ce que la reprise supprimerait, point par point (`reduction.resume`), et
  validé avec son code. Le worker retente ses hausses au plus trois fois et garde son
  erreur terminale. Le plancher n'est jamais abaissé que par une validation. Appareil inconnu : seule la hausse certaine relève le
  plancher (la plus courte durée que pourrait lui donner une famille, donc toute règle propre
  au point), jamais une simple ambiguïté ;
- une durée **plus courte** n'efface rien. `GET /api/history/retention` compte, point par point,
  ce qu'elle supprimerait (`reduction.rows`, `points`, période `from`–`to`, points les plus
  touchés) et **garde ce plan** : points, familles, planchers, ancre et nombre de lignes de
  chacun. La page Système l'affiche dans « Stockage ». Une personne le valide avec son code :
  `POST /api/history/retention/validate` `{ "at", "fingerprint" }` (session PIN exigée, 403 sinon,
  même depuis un tableau de bord de confiance). La validation applique **ce plan seul** : elle
  revérifie chaque point (plancher, famille, durée configurée), abaisse leurs planchers **seulement
  s'ils valent encore ce qui a été compté** (tout ou rien, dans une transaction) et
  supprime leurs lignes **dans la période annoncée** (de la plus ancienne comptée jusqu'à
  l'ancre), **jamais plus que le nombre annoncé** : une écriture arrivée entre-temps n'élargit
  rien. Les autres points attendent leur passe ordinaire. Un décompte plus récent remplace
  celui affiché ; un point dont le plancher, la famille ou la durée a changé refuse la
  validation (409), un décompte de plus de 15 min aussi (410) : la page montre alors la
  nouvelle proposition et demande un nouveau clic ;
- validation et passes prennent le même verrou, tenu du contrôle du plan jusqu'à la dernière
  ligne supprimée : aucune passe ne s'intercale ;
- un agent (`api`, `mcp`, `cli`, `assistant`) ne valide jamais : `History::validate` refuse
  toute origine autre qu'une personne avec code, et aucun outil MCP ne l'expose ;
- un point dont l'appareil n'est pas (encore) publié, juste après un démarrage par exemple,
  est gardé la plus longue durée de toutes les familles et n'entre dans aucun plan de
  réduction ; une reprise le garde au moins aussi longtemps ;
- chaque validation est journalisée (`retention_log` : quand, qui, points, lignes) ; la
  dernière est rendue par `GET /api/history/retention` (`last_validation`).

**Suspension et redémarrage.** Le démarrage du recorder inscrit un run non finalisé dans
`retention_guard` avant tout travail. Seul son arrêt ordonné, après vidage réussi des files
et fin de la purge en cours, le finalise. Les erreurs du rédacteur, du worker de hausses
**et de la boucle de purge** remontent au handle du recorder : aucun de ces échecs ne
peut déclarer le run propre. Un échec d’écriture de lot suspend aussi les purges, car le
plancher écrit avec les mesures a pu échouer lui aussi. Après un **arrêt brutal**, le démarrage suivant
suspend donc les purges jusqu'à validation humaine de reprise, même sans changement de
configuration. Cela protège aussi d'une panne qui empêcherait d'écrire le journal de
suspension après l'échec d'une hausse. Si ce marqueur échoue, les suppressions du processus
sont bloquées et la reprise nécessite un redémarrage après réparation du stockage.
Une ouverture de lecture (`History::from_store`) ne démarre ni ne finalise de run.

L'état de suspension et sa génération font foi en base. Chaque lot SQL les revérifie ; une
nouvelle suspension invalide les plans précédents, y compris une ancienne reprise. La
transaction de reprise vérifie cette génération et persiste **toutes les hausses certaines**
du plan avant de lever la suspension. Si l'une échoue, rien n'est validé et la suspension
reste active. La simple ambiguïté d'une famille inconnue ne relève pas son plancher.

**Échantillonnage des courbes bavardes : non fait.** Il n'est prévu que si le relevé de la
maison montre des points à plus d'un changement par seconde. Ce relevé (mesure réelle après
déploiement) n'existe pas encore ; `top_24h` sur la page Système le donnera.

## Croissance visible (`/api/system`, page Système)

Les briques `history` et `energy` de `/api/system` donnent, dans `facts` :

- `db_bytes`, `wal_bytes` (journal), `free_bytes` (espace libre du dossier de données) ;
- `rows_24h` : lignes écrites sur 24 h (énergie : heures de compteur touchées) et `query_ms`,
  le coût de ce comptage ;
- historique : `top_24h` (les 10 points les plus bavards sur 24 h, `[point, lignes]`),
  `last_prune` (`at`, `ms`, `rows`), `batches_written` / `batches_failed`, `rows_merged` /
  `rows_dropped` (saturation, ci-dessus), `last_error` (`[ms, message]`) ;
- énergie : `writes_ok` / `writes_failed`, `last_error`.

Tout est calculé à la demande, sans minuterie. Les compteurs sont en mémoire depuis le
démarrage et toujours renvoyés. Si le comptage sur 24 h échoue, `rows_24h` (et ce qui
l'accompagne) est **absent** et `volume_error` dit pourquoi : la page affiche « indisponible »,
jamais zéro.

- Historique : le volume sur 24 h est recompté au plus une fois par minute, **un comptage à
  la fois** (les appels qui arrivent pendant un comptage l'attendent et le reprennent ; un
  échec n'est pas gardé). Une plage de clé primaire par point, jamais un parcours de toute la
  table : ~2 ms pour 100 000 lignes sur 24 h dans une base de 3 millions (mesure locale, à
  confirmer sur la maison avec `query_ms`). `counted_at` dit quand il a été compté.
- Énergie : pas de cache, le comptage passe par l'index `hour` sur quelques centaines de
  lignes (compteurs × 24 h) ; son coût est mesuré à chaque appel (`query_ms`).

La page Système les montre dans « Stockage ».

## Énergie (`modules/energy/moli-energy`)

Les compteurs cumulés deviennent des **kWh et des euros heure par heure**, gardés à vie dans
`data/energy.db`.

- Configuration `[energy]` de `moli.toml` : tarif (période courante lue sur un point, prix
  par période : par exemple HC 0,14 €, HP 0,17 €), et `[[energy.meter]]` avec un rôle :
  - `grid` : ce que le fournisseur facture (index Linky HC / HP, au kWh près) ;
  - `total` : toute la maison mesurée finement (par exemple un compteur EM06 sur l'arrivée
    générale, au Wh) ;
  - `circuit` : un circuit du tableau (par exemple « Chauffe-eau »).
  - `appliance` : un **appareil** mesuré à sa prise (par exemple la télé) : affiché
    **dans** son circuit (`within = "<id du circuit>"`) ou dans « le reste de la maison »
    (sans `within`), jamais ajouté au total ni retranché du reste (pas de double compte).
  - `integrate = true` : `point` est une **puissance** (W) ; Moli en fait l'énergie
    (puissance tenue × temps, au plus 15 min d'un coup, un tic toutes les 5 min, rien de
    compté hors ligne ni pendant un arrêt de Moli). Pour les prises Tuya, dont `add_ele`
    repart de zéro à chaque envoi et n'est pas un compteur fiable.
  - `estimate = true` (appareil seulement, sans `integrate` ni `power`) : une **lumière connectée** qui ne mesure rien ; `point` = un point de la lampe ou d'un luminaire `lumieres:…`. Moli estime sa puissance d'après le profil mesuré de son modèle (powercalc, licence MIT, condensé par `scripts/light-profiles.py` dans `modules/energy/moli-energy/src/estimate.rs` : LCA006, LTW001, LWA017, L530) : luminosité, blanc ou couleur, veille éteinte, **0 quand elle est coupée au mur** ; un luminaire = la somme de ses ampoules. Comptée dans le temps comme `integrate`, jamais ajoutée aux totaux, `estimated: true` dans l'API, « ≈ estimé » à l'écran. Modèle inconnu : pas d'estimation (jamais de chiffre inventé).
  - Pas repris de HA : ses capteurs « powercalc » (estimations, pas des mesures).
  - `feeds = ["<device id>"]` : les appareils qu'un compteur alimente (par exemple le
    circuit d'une clim → cette clim) : leur carte montre sa puissance (« circuit partagé »
    s'il alimente autre chose). Les adaptateurs Daikin BRP069 vérifiés ne mesurent **pas**
    leur conso (`get_day_power_ex` / `get_year_power_ex` à 0 même clim en marche,
    `cmpfreq=999`) : seul le tableau la donne.
  - `[energy.live]` (optionnel) : `power` = le point de puissance instantanée du compteur du
    fournisseur (Linky PAPP, en VA), `max` = l'abonnement dans la même unité (par
    exemple 9 000 pour un abonnement de 9 kVA), `warn` = à partir d'où la conso est
    « soutenue » (par exemple 2 000 ; défaut un quart de `max`) : la jauge vire à l'orange,
    puis au rouge au double. Sert la jauge « en direct » et la ligne du prompt de Moli.
  - `monthly_fee` (optionnel) : l'abonnement par mois TTC (par exemple 20 €) : la facture
    estimée = kWh du mois au rythme actuel + abonnement, comme le « Projection facture fin de
    mois » de HA. `budget` (optionnel) : le point qui tient le budget mensuel (par exemple
    une aide `maison:budget_elec_mensuel/value`).
- **Appareil « Énergie »** (`energie:maison`, `points.rs`) : Moli le fait tourner tout seul
  dès que `[energy]` existe (l'id de pilote `energie` est réservé). Points en lecture seule,
  recalculés toutes les 5 min : `today_kwh/_cost`, `yesterday_kwh/_cost`, `month_kwh/_cost`
  (kWh seulement), `projection_kwh`, `bill_projection` (abonnement compris, absent le premier
  jour du mois), `over_budget` (si `budget` : facture estimée > budget, jamais avant 5 jours
  écoulés, comme HA qui attendait le 6). Sémantique `other`, jamais `energy` : ce sont des
  résumés, pas des compteurs à additionner. Sert les automatismes (par exemple une alerte de
  budget mensuel) et les agents.
- Robustesse : saut impossible (> 36 kW) ou baisse = suspect ; remise à zéro comptée une fois
  confirmée ; nouveau socle après 3 relevés cohérents ; chaque heure au prix de sa période
  (l'index HC n'est étalé que sur du temps HC).
- Chiffre principal = la plus complète des deux mesures (`grid` et `total`, par exemple Linky
  et EM06).
- **Historique repris de HA** (statistiques long terme, lecture seule) :
  `plugins/home-assistant/tools/ha-energy-export.py … | docker exec -i moli-os /moli-os energy
  import`, relançable sans doublon.
- Surfaces : `/api/energy` (en direct, aujourd'hui, hier, mois + projection, mois dernier,
  part non mesurée), `/api/energy/series?step=hour|day|month`, outil MCP `energy`, page
  Énergie, carte Accueil ; la ligne « Électricité en direct » du prompt de Moli.
- **Brique future : production** (panneaux solaires, injection, batterie).

### Compteurs périodiques jour/mois — candidat de raccord du 29 octobre 2026

Le candidat ajoute une configuration optionnelle, l'ingestion sous le recorder énergie
et une lecture dans `Summary.periodic`, donc dans GET `/api/energy`, MCP `energy` sans
`step` et une section en lecture seule de la page Énergie. Les preuves du lot
rapportent séparément les contrôles exécutés et leurs limites ; cette description
du candidat ne vaut ni livraison ni clôture de #42.

```toml
[[energy.periodic]]
id = "main_day"
name = "Daily counter"
meter = "main_index"
cycle = "day" # ou "month"
```

`meter` référence un `[[energy.meter]]` cumulatif mesuré existant, avec `reset = "never"`,
sans `period`, `integrate` ou `estimate`. Le descripteur doit être numérique, lisible,
non inscriptible, de sémantique énergie, en Wh/kWh ; les points calculés sont refusés.
Cette admissibilité repose sur le contrat du pilote qui publie la mesure ; elle ne
transforme pas une estimation externe mal déclarée en preuve physique.

L'activation est persistée une seule fois. Le premier relevé valide strictement
postérieur devient l'ancre ; aucune donnée antérieure n'est importée. Cette première
période est partielle. Une ancre seule ne donne aucune quantité ; une seconde observation
valide égale peut donner un vrai zéro. Une source indisponible reste distincte de zéro,
sans effacer ses consommations acquises. Les fenêtres courante et précédente sont
calculées côté serveur au fuseau IANA de la liaison, avec les jours de 23/25 heures.

Liaison (source, provenance, unité/facteur, normalisation, cycle/fuseau), activation,
normaliseur/suspect, dernier relevé vu, séquence, état et balances partagent une
transaction FULL sous le même verrou. L'ingestion périodique est indépendante des
prix inconnus et du commit horaire. Chaque essai relit le durable : un refus SQL/COMMIT
n'avance pas le checkpoint ; un échec de restauration PRAGMA après un commit peut
laisser un état durable avancé malgré l'erreur, sans garantir le retour à NORMAL.

Doublons, conflits à timestamp identique, désordre et futur sont filtrés avant le
normaliseur. Les baisses suspectes restent confirmables (100→99→101 peut reprendre).
Un index plus bas de ses seuls derniers chiffres (au plus quatre epsilons `f64`) est le
même index : une version antérieure relisait parfois un peu trop haut celui qu’elle avait
gardé.
Un Rebase confirmé ou une liaison remplacée suspend ce compteur sans Reset implicite,
sans perte de ses balances et sans mécanisme de réinitialisation dans la tranche C8.
Le raccord explicite post-C8 préparé est décrit plus bas, avec contrôles NOT_RUN.
Le bus ne garantit pas les deltas exactement une fois ; une remise à zéro cachée pendant
une absence ne peut être déduite d'un index resté croissant au retour.

Au plus 128 identités durables, dormantes comprises ; aucun identifiant lié n'accepte
une mutation manuelle par l'entrée bibliothèque. Les identités autonomes restent
utilisables séparément. Un rattrapage dépassant 512 fragments reste refusé explicitement.
Les quantités de ces vues ne sont ajoutées ni aux totaux mesurés, ni au reste, ni aux
estimations Powercalc. Leur répartition temporelle peut différer du lissage horaire.
Les prix variables, CLI et publication de points Hub restent hors de ce raccord.
Delta/reset/correction et le reliage de descripteur explicite sont préparés dans
l’incrément post-C8 ci-dessous ; aucun contrôle n’est déduit de cette préparation.

<a id="periodic-fixed-costs"></a>

### Coûts périodiques fixes

Le raccord Rust/API du prix fixe est accepté **de phase** le 7 novembre 2026
(candidat `78254935`, 40 tests ciblés et contre-revue indépendante). Il relie le
`price` optionnel déjà présent sur le `[[energy.meter]]` référencé au compteur
périodique, sans nouveau champ TOML, moteur de prix ou route. Son affichage web et
sa livraison intégrée ont leurs contrôles distincts ; cette description ne clôture
pas #42 et ne qualifie ni navigateur vivant, ni Linux/#119, ni binaire portant un
bundle reconstruit plus tard.

Un prix absent laisse la quantité connue et le coût inconnu ; un prix explicitement
égal à zéro est valide. La table globale HC/HP n'est pas raccordée à ces coûts
périodiques : aucun prix courant, voisin, moyen ou horaire n'est utilisé en repli.
L'abonnement mensuel n'est pas ventilé dans ces fenêtres. Il s'agit d'un coût calculé
sur la consommation observée, pas d'une facture fournisseur certifiée.

**Effet après le prochain relevé.** Une première configuration, révision, suppression
ou remise d'un prix arme une intention durable, séparée de la liaison physique.
Le segment encore ouvert n'a pas de prix prouvé. Le prochain Sample admissible
strictement postérieur à l'armement compte ce segment au coût inconnu, puis installe
le nouveau prix pour les intervalles suivants. Exemple : index 100 à 10 h, prix révisé
à 11 h, index 102 à 12 h puis 103 à 13 h : 2 kWh inconnus, puis 1 kWh au nouveau prix.
Les montants déjà acquis avant 10 h ne changent pas.

Le point de départ du pont est le `State.snapshot.ts` durable, même après un index
égal dont le normaliseur a conservé une date plus ancienne. Un Sample admissible
antérieur ou égal à l'armement peut encore compter son énergie dans l'inconnu, mais
ne promeut pas le prix. Doublon, rejet ou suspect n'activent pas l'intention.
P0→P1→P0 sans observation conserve le pont inconnu ; le retour à P0 ne prouve pas
le prix du segment ouvert. Une requête identique après redémarrage ne réarme pas
la date. Le prix fixe n'a pas de TTL de capteur inventé ; un tick ne redâte ni prix
ni relevé. Les configurations intermédiaires jamais vues restent non prouvables.

Intention, version monétaire, normaliseur/Tracker, séquences, Inputs et balances
partagent la transaction FULL et sa connexion empruntée. Une activation SQL échouée
est resynchronisée avant ingestion avec la requête explicite de la configuration.
Une erreur SQL/COMMIT garde le refus/retry ; une erreur de restauration PRAGMA après
COMMIT peut laisser le durable avancé malgré Err : relire avant réessai, sans promettre
un rollback universel ou le retour à NORMAL.

La valorisation prépare les vrais fragments du réducteur avant écriture. Un produit
ou une addition monétaire nouvellement non finis seuls permettent un repli de tout
le nouvel intervalle dans le compartiment inconnu, sans perdre ses kWh ni les coûts
acquis. La requête fautive reste bloquée monétairement après redémarrage jusqu'à
révision. Une vraie panne SQL, une limite, une quantité non finie ou un coût acquis
corrompu ne deviennent pas ce repli ; leur erreur est conservée.

Deux compartiments owned sont admis : nom vide pour l'inconnu, `configured` pour
les coûts calculés dans la monnaie durable. Les changements de coefficient additionnent
les coûts calculés sans réévaluer les anciennes quantités. La lecture de chaque
fenêtre cherche trois lignes sentinelles sans filtre de noms ; troisième ligne ou
nom étranger rend la fenêtre invalide, jamais une somme partielle affichée comme
complète. Une ancienne ligne inconnue reste inconnue même si un delta nul y porte
Some(0) dans la bibliothèque. Une ancre sans balance reste une absence de quantité.

La monnaie du registre est durable. Une nouvelle monnaie incompatible ne convertit
ni ne réétiquette les anciens chiffres et n'arrête pas l'énergie : seule la nouvelle
valorisation devient indisponible. Le DTO donne cette monnaie historique et distingue
prix configuré, dernier prix appliqué/date, intention pendante et état monétaire.
Il n'expose pas une monnaie désirée séparée : le client ne peut pas affecter la monnaie
historique à un nouveau coefficient incompatible. Le schéma exact est dans
[Summary.periodic](api.md#periodic-summary).

`cost_status` distingue absent, inconnu, connu et invalide. Un coût connu peut porter
sur une quantité partielle ; `partial` et `allocation_estimated` restent deux faits
indépendants. Les fenêtres serveur courante/précédente sont conservées au fuseau
du compteur. Aucune somme ou part de ces vues n'est ajoutée aux totaux mesurés,
au reste ou aux estimations. Ancien DTO sans coût/pricing : quantité conservée,
coût présenté inconnu, sans multiplication client prix×kWh ni repli sur le cache Hub.

Le checkpoint ancien sans champ monétaire est lu comme historique non valorisé,
jamais revalorisé au prix actuel. Le nouveau writer conserve `pricing.version=1`
même après retrait du prix ; l'ancien writer strict refuse alors le checkpoint
avant mutation. Version future, champ présent nul/invalide ou état incohérent : refus
fermé, sans effacement ni réinitialisation. La monnaie n'est pas réétiquetée au retour
d'une ancienne configuration. Les identifiants owned refusent les mutations manuelles.

Plafonds conservés : 128 identités durables/dormantes/standalone, 128 tarifs pendants ancre
comprise, 512 fragments, checkpoint 8 Kio et State 128 Kio. Les preuves de legacy et de
résultat perdu après COMMIT sont des simulations, pas un ancien binaire exécuté ou
une panne PRAGMA injectée. La traversée DST est prouvée au Store, pas par un essai
physique du Recorder. Les profils privés insuffisants et autres suites de #42 restent
indépendants de ce raccord fixe.

<a id="periodic-owned-operations"></a>

### Delta, resets et corrections explicites — préparation post-C8

Les sept phases sont intégrées localement en C8 (8d697907, arbre9ce10651), avec
R2 canonique29a18d30 et G8 acceptés ; ces acquis ne sont pas repris. L’incrément
ci-dessous est du **code préparé, non compilé/non exécuté** à ce stade. #42 reste
ouvert jusqu’aux contrôles/revue de cet incrément. Aucun navigateur ou terrain
n’est qualifié par ce texte.

`[[energy.periodic]]` choisit exactement un `meter` cumulatif existant OU un
flux delta explicite, sans faux meter horaire :

```toml
[[energy.periodic]]
id = "delta_day"
name = "Daily delta inputs"
cycle = "day"
delta = { producer = "synthetic_source", price = 0.20 } # prix fixe facultatif
```

Les anciens TOML restent valides. Le client propriétaire pousse ses kWh, date et
séquence par la [ressource REST owned](api.md#periodic-operations), garde son outbox
et réessaie à l’identique après réponse perdue. Un Gap est explicite ; le silence
seul ne permet ni quantité0 ni détection de perte amont. Ce n’est pas une alimentation
automatique par pilote ni un contrat exactement-une-fois du bus. Le premier delta
compte en entier, au cycle de son instant ; il n’est pas une ancre cumulative.

Reset est une opération propriétaire, sur candidat R1 recapturé puis comparé
au durable : nouveau Tracker/ancrage au vrai Sample.ts, suspect/arrêt levés, pas
de consommation inventée. Un descripteur nouveau exige accord explicite ; pas de
migration de point/meter/cycle/fuseau. Le segment non prouvé est marqué partiel
sur les cycles observés concernés, sans fabriquer une ligne0. Les vieux Events
restent de simples réveils ; aucune garantie « dernière valeur physique au COMMIT »
n’est introduite. Un paquet que le pilote redaterait à tort reste indétectable.

Correction± vise un compartiment d’un cycle déjà observé ; consommé brut et
correction restent séparés, le net est exposé. Input.ts reste la borne durable,
pas now : la prochaine observation en transit n’est pas dépassée artificiellement.
Coût signé explicite et monnaie du registre, ou coût absent=inconnu. Une correction
n’utilise jamais le prix courant pour revaloriser l’ancien. Le zéro explicite
conserve sa signification ; un coût déjà inconnu ne redevient pas connu par simple
delta ultérieur. Net et coût final connus>=0 sont les limites de ce registre de
consommation, pas un registre d’export/crédit négatif.

Les deux derniers reçus distincts livraison/contrôle, leurs séquences/révisions,
operations.version1 permanente, State, balances et qualité partagent la transaction
FULL existante. Pas de journal exhaustif nouveau. Récupération du tuple original
avant contrôles mutables ; refus des anciens rejoués au-delà du reçu conservé.
L’ancienne entrée bibliothèque continue à refuser owned. Un ancien writer C8
strict refuse operations avant mutation ; null/version future/corruption ne sont
pas des historiques à réinitialiser. Err postCOMMIT peut néanmoins avoir écrit ;
les bornes et l’incertitude PRAGMA restent celles du contrat acquis.

La migration additive locale ajoute quality, entier0 par défaut : bit1 ajustement,
bit2 couverture partielle, aucune autre valeur admise. La ligne est validée sous
ses anciens flags/version **avant** de lever le bit d’ajustement : un ancien coût
configuredNULL/correction sans marqueur n’est jamais blanchi, même sur un autre
cycle. Un type interne porte la qualité sans changer Balance/Input/Change publics.
Le lecteur conserve deux noms et trois lignes sentinelles. Les inconnus volontaires
restent inconnus après de nouveaux Samples ; les sommes consumed/correction/net et
coûts connus sont contrôlées séparément par ligne et agrégat. Seul un nouvel overflow
monétaire sélectionne le repli acquis, jamais quantité/SQL/Limit.

Gap ouvert borné, puis qualité persistée sur512cycles observés au plus, sans
parcours des jours vides ni limite arbitraire de toute l’histoire SQL. 4096 reste
la borne du lecteur existant. Checkpoint8Kio, State128Kio et128identités restent
inchangés ; pas d’éviction muette pour faire tenir un reçu. La page existante reste
en lecture : observation index/delta, net et badge ajusté, partiel/allocation/coût
inconnu séparés. Aucun formulaire, CLI, MCP écrivain, nouveau worker/point Hub ou
ajout aux totaux/reste/estimations. Les17profils insuffisants restent indépendants.

## Service d’archive indépendant (C1)

`moli-archive` reçoit le journal immuable par HTTP, même sur la même machine. Il ne
monte jamais le volume du cœur. Son volume contient les lots encore non publiés,
un index de reçus borné et les données Parquet ; il n’embarque ni SQLite, ni Turso,
ni la runtime des commandes. Le récent et le client restent C2 ; la fusion des
lectures et le branchement réel restent D1.

Le journal fait foi pour `durable_upto`. Le manifeste courant, publié seulement
après synchronisation et relecture des fichiers, fait foi pour `published_upto`.
Les reçus d’un lot publié restent vérifiables au plus sept jours, ou moins si son
quota doit faire de la place ; un reçu non publié n’est jamais évincé. Un doublon
rend le statut courant. Un trou, une plage différente ou un reçu expiré rend un
conflit explicite avec le statut. Une erreur de stockage arrête les mutations
jusqu’à réouverture ; les opérations reçues restent rejouables côté cœur.

Les relevés bruts sont des ajouts identifiés par séquence ; deux événements au
même instant restent distincts. Les heures d’énergie sont des états absolus :
la séquence la plus récente remplace les kWh **et** le coût de la même heure.
Le calcul résout ces versions avant toute somme. Un coût inconnu reste inconnu.
Une heure d’énergie ne prouve pas, à elle seule, la durée de couverture : ses
résumés indiquent explicitement une couverture inconnue, avec heures observées,
heures au coût connu et somme des coûts connus.

Le calcul A3 est extrait sans couplage au stockage dans `moli-rollup`, réexporté
par `moli_history::rollup`. Les résumés horaires reconstruisent les fenêtres
modifiées et leurs ancres, puis les jours sont calculés depuis les heures et les
mois depuis les jours, au fuseau du catalogue. Le calcul se fait en flux, avec
une borne de cardinalité des états. Les moyennes utilisent les durées couvertes ;
un trou ne devient jamais un zéro. Le catalogue tardif ou une règle changée
produisent une nouvelle version cohérente des résumés, sans changer le journal
reçu. Sans règle connue, le brut reste publiable dans la famille `other` et le
résumé est inconnu. La durée B1 par défaut reste 30 jours ; son application par
purge relève d’E1.

Les lectures épinglent un manifeste. Le compactage fusionne par famille/mois avec
quatre lecteurs au plus ; les fichiers d’un lecteur ou d’un pin de sauvegarde
persistent jusqu’à sa libération. La collecte supprime uniquement les générations
et fichiers sans référence, jamais le détail au nom d’une politique de durée.
Le catalogue accepte 4 096 points dans 2 Mio. Les écritures par mois passent par de petits tampons disque puis un seul encodeur Parquet à la fois ; les fragments sont limités à 32 Mio logiques ou 65 536 lignes. L’index de reçus est borné à 8 Mio, le journal non publié à 64 Mio, un corps à
1 Mio gzip / 8 Mio décompressés ; une réponse contient au plus 5 000 valeurs et
1 Mio JSON. Le cache de vérification des fichiers immuables est fini et invalidé
sur changement de taille ou de date de modification.

Le [contrat réseau](<archive-protocol.md>) décrit les trois champs D13, le catalogue
et les lectures. L’[exploitation](<../exploitation/operations.md#archive-parquet--service-séparé>)
décrit le lancement, le déplacement et la distinction entre redémarrage,
déplacement et restauration. Les mesures mémoire/image et la validation finale
sont consignées dans le compte rendu du ticket C1 ; aucune instance habitée n’est
modifiée par les tests.
