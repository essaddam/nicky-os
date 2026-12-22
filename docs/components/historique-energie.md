# Historique et énergie

## Historique (`crates/moli-history`)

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
restent C3. Les durées B1 et leur validation humaine sont identiques ; aucune
rétention courte n’est activée par le choix du moteur.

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
concernés restent arrêtés et le reste du hub peut démarrer.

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
vide l’outbox. Une génération restaurée rejoue le journal, même après purge métier ;
une position sous `replay_floor` est refusée. Les diagnostics exposent les octets
en attente, le plafond, l’alerte à 80 %, les positions et les expurgations à vérifier,
sans valeur métier. Une saturation refuse la transaction ; elle n’efface pas les
opérations non publiées.

Les courbes REST et les commandes CLI conservent leurs formats. Sur Turso, les
agents utilisent `history_query`, fermé et borné ; aucun SQL arbitraire n’est
exécuté. `history_sql` reste disponible sur SQLite. Voir [API](api.md#43-règles-de-history_sql).
`energy import` calcule les prix sur l’import entier avant ses tranches et adresse
le processus vivant quand il possède déjà le fichier. `backup` demande de même au
rédacteur un `VACUUM INTO` neuf, vérifie son intégrité et refuse d’écraser un fichier
existant. Cette copie de `moli.db` ne constitue pas une sauvegarde coordonnée du
service d’archive : ses pins et vérifications appartiennent à D2.

## Politiques de conservation (`[storage]`, `crates/moli-history/src/policy.rs`)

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

**Garde des réductions** (`crates/moli-history/src/retention.rs`). Chaque point a un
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

## Énergie (`crates/moli-energy`)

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
  - `estimate = true` (appareil seulement, sans `integrate` ni `power`) : une **lumière connectée** qui ne mesure rien ; `point` = un point de la lampe ou d'un luminaire `lumieres:…`. Moli estime sa puissance d'après le profil mesuré de son modèle (powercalc, licence MIT, condensé par `scripts/light-profiles.py` dans `crates/moli-energy/src/estimate.rs` : LCA006, LTW001, LWA017, L530) : luminosité, blanc ou couleur, veille éteinte, **0 quand elle est coupée au mur** ; un luminaire = la somme de ses ampoules. Comptée dans le temps comme `integrate`, jamais ajoutée aux totaux, `estimated: true` dans l'API, « ≈ estimé » à l'écran. Modèle inconnu : pas d'estimation (jamais de chiffre inventé).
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
  `tools/home-assistant/ha-energy-export.py … | docker exec -i moli-os /moli-os energy
  import`, relançable sans doublon.
- Surfaces : `/api/energy` (en direct, aujourd'hui, hier, mois + projection, mois dernier,
  part non mesurée), `/api/energy/series?step=hour|day|month`, outil MCP `energy`, page
  Énergie, carte Accueil ; la ligne « Électricité en direct » du prompt de Moli.
- **Brique future : production** (panneaux solaires, injection, batterie).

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

Le [contrat réseau](archive-protocol.md) décrit les trois champs D13, le catalogue
et les lectures. L’[exploitation](exploitation.md#archive-parquet--service-séparé)
décrit le lancement, le déplacement et la distinction entre redémarrage,
déplacement et restauration. Les mesures mémoire/image et la validation finale
sont consignées dans le compte rendu du ticket C1 ; aucune instance habitée n’est
modifiée par les tests.
