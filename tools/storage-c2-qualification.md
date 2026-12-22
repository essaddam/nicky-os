# Préparation C2 : oracle HTTP, Linux natif et D13

Ce lot est une préparation à contre-relire. Aucun lancement de cœur mesuré,
nouveau jeu représentatif, débit D13 ou contrôle complet n'est déclenché ici.
Le produit reste figé au commit `7a6ac22fab3f847af263b194162ff76004198342`,
arbre `9ebb752d3f6a70100cb1787ac1cd94b8b3b8fc1b`. Les nouveaux outils sont
distincts de ce produit ; leurs empreintes doivent accompagner la prochaine
allocation. Aucun résultat historique n'est recalculé ou remplacé.

## Oracle indépendant

`storage-c2-oracle.py` prend explicitement UNE trace d'UN moteur, son dossier de
fixtures et un contrat JSON indépendant. Il n'a ni recherche de campagnes ni
rejeu par défaut. Le contrat est préparé depuis la configuration synthétique
figée, jamais depuis les réponses :

```json
{"fixture_kind":"synthetic-c2-v1","timezone":"Europe/Paris","currency":"€","meters":[{"id":"meter0","name":"Meter0","point":"fixture:meter0/e","role":"total"}]}
```

La véritable fixture comporte les 114 métadonnées attendues. Conserver ensemble
ce JSON, le TOML réellement servi et leurs SHA ; vérifier leur correspondance
avant campagne. Les options live/tarif dynamique/estimation ne sont pas prises
en charge : le schéma du contrat les refuse. La référence utilise SQLite en
lecture seule sur les fichiers SQLite ou Turso arrêtés ; elle ne réutilise pas
les totaux matérialisés pour vérifier leur propre exactitude.

Pour l'historique, le point et le maximum viennent de l'URL ; `to` doit être
un entier dans l'intervalle client enregistré et `from` doit être exactement
`to - durée` après le même bornage de durée que REST. Ce rattachement précède
les lectures SQL. Total, ancres, valeurs, seaux et troncature sont comparés.
Pour l'énergie, pas/compte/défauts/plafonds, heures UTC, jours et mois locaux
proviennent de l'URL, de l'intervalle client et du fuseau attendu. Un passage de
frontière admet seulement les grilles possibles dans cet intervalle. La réponse
ne fournit aucun début de seau de référence. Les quatre périodes du résumé
sont calculées indépendamment. Une projection est requise après 24 h, absente
avant ; tous ses champs doivent s'expliquer par UN même instant entier possible,
les sommes SQL attendues et l'arrondi Rust à trois décimales.

Les valeurs brutes gardent leur type exact : booléen, entier, flottant, texte,
null. Horodatages et comptes restent entiers. Seule la moyenne des seaux admet
`abs=1e-9, rel=1e-10` ; min/max et montants DTO sont des nombres JSON de valeur
exacte, sans cette tolérance. L'arrondi des montants est contrôlé. Un champ
inconnu ou manquant, une erreur HTTP et une trace vide sont refusés.

```sh
python3 -B -m unittest discover -s tools -p 'test_storage_c2*.py' -v
python3 -B tools/storage-c2-oracle.py \
  --trace "$LOT/trace-turso.jsonl" --fixture "$LOT/turso" --backend turso \
  --expected-config "$LOT/expected-energy.json" --output "$LOT/oracle-turso"
```

La seconde commande est pour une prochaine trace autorisée, après arrêt des
rédacteurs. Le code zéro signifie valeurs ET fenêtres vérifiées dans ce périmètre,
sans admission de performance. Les anciennes 19 344 équivalences restent des
preuves de valeurs aux fenêtres déclarées ; leur adéquation aux URL n'est pas
acquise. Leurs comparaisons int/float uniformes et leur enveloppe INCOMPLETE
restent inchangées.

## Invariants de lecture et auxiliaires

Une fois serveurs et générateurs arrêtés, avant la référence : empreinter les
bases principales, WAL, traces originales et contrat attendu. Les mêmes octets
et la même présence sont exigés après fermeture des lecteurs. Toute différence
persistante rend le nouveau résultat INCOMPLETE. Les sorties vont exclusivement
dans un dossier neuf.

SHM et leases sont des diagnostics séparés. Pour une FUTURE lecture, capturer
les métadonnées/empreintes et les petits SHM avant et après ; ne pas les
confondre avec les invariants DB/WAL. Une dérive SHM ne prouve pas une mutation
métier. Les leases du processus et leur fin sont relevés par le contrôleur,
sans créer ni retirer manuellement un verrou. La dérive historique SHM reste
indéterminée : absence d'octets « avant », aucune causalité ou reconstruction
rétrospective, aucun reçu historique réécrit.

## Image Linux : essai clos en échec

UNE construction du produit figé a été tentée sur Linux/arm64 natif, VM Colima
Virtualization.Framework, 4 CPU / 8 309 014 528 octets, cgroup v2. Builders :

- Node 24.22 : `node@sha256:44fce696f38ba8c987c4db89954051000bbd05ffd8d8659ba15ed4a8602e937f`.
- Rust 1.99.1 : `rust@sha256:557a94c82b485a14b569120e00867267108c734efe33f10cc31ca0cd5dd1eca9`.

Les étapes du Dockerfile ont été exécutées dans des conteneurs nommés isolés
(buildx absent, aucun plugin installé). Le dashboard a construit. Le constructeur
Rust, jobs2/2 CPU/6 Gio, a terminé Cargo101 avec rustc SIGKILL et
`State.OOMKilled=true`. Durée 457,555 s sur 2100 ; collecte 0,741 s sur 60 ; aucun
arrêt forcé par le contrôleur. Tous les conteneurs propres sont arrêtés, PID0,
récoltés puis retirés ; caches privés conservés. Aucun service tiers modifié.

Preuves hors dépôt : `moli-c2-linux-build-mhr8oijo/{identity,completion}.json`,
`rust.log`, `events.jsonl` dans le temporaire de l'auteur. Aucune image de livraison
ni taille/digest d'image n'a été produite. Aucun réessai, augmentation mémoire,
changement de VM/dépendances ou émulation n'est autorisé par cette préparation.
Ce blocage doit être levé par un nouveau mandat avant toute qualification Linux.

## Commandes proposées après levée du blocage et allocation

Un contrôleur borné doit figer les chemins, commandes, empreintes et identités
avant exécution. Proposition : génération fraîche et trois tours HTTP dans
1200 s, puis arrêt/récolte en 60 s ; dépassement ou erreur arrête le lot sans
réessai. Un nouveau début d'heure pendant les trois tours invalide la fraîcheur.
La borne et la construction du générateur Linux restent à allouer : le générateur
Mach-O existant ne remplace pas un exécutable Linux natif.

L'image doit conserver scratch, utilisateur 1000:1000, dashboard embarqué, profil
release du dépôt, seccomp par défaut, fsync FULL et répertoire temporaire Turso
sur son volume de données. Relever son ID/digest, sa taille réelle et le SHA de
l'ELF arm64. Aucun cache système n'est purgé. Utiliser des volumes/dossiers neufs
propres au lot ; aucun volume de service existant. La forme privée reste sur
l'hôte : seule sa synthèse fictive entre dans les fixtures.

Le TOML synthétique servi est préparé pour l'espace du conteneur :
`listen="0.0.0.0:8790"`, `data_dir="/data"`,
`fixture="/data/devices.json"`, `worker_threads=1`, tick demo=86400,
history_days=31 et même configuration d'énergie que le contrat JSON. Aucun
coffre, pilote physique ou configuration d'installation réelle.

Les variables suivantes sont résolues par le futur contrôleur, après vérification
de l'image et du dossier neuf, pas par une sélection implicite de tag :

```sh
docker create --name "$CORE" --platform linux/arm64 \
  --cpus=1 --memory=128m --memory-swap=128m \
  --mount "type=bind,source=$FIXTURE,target=/data" \
  --env TURSO_TMPDIR=/data/tmp \
  --publish 127.0.0.1:18790:8790 "$IMAGE_ID" serve
docker start "$CORE"
docker inspect "$CORE" > "$LOT/core-start.json"
```

`FIXTURE` est rendu accessible à l'UID1000 avant démarrage. L'ID d'image vient
du reçu de construction contrôlé. Le PID utilisé ci-dessous est le PID dans
la VM du démon Docker, obtenu de State.Pid, jamais un PID macOS. Le collecteur
est hors du cgroup mesuré, en réseau désactivé, avec les seuls montages de
lecture cgroup/source et son dossier de sortie :

```sh
docker run --name "$COLLECTOR" --platform linux/arm64 --network none \
  --pid=host --cgroupns=host --read-only \
  --mount type=bind,source=/sys/fs/cgroup,target=/host-cgroup,readonly \
  --mount "type=bind,source=$TOOLS,target=/tools,readonly" \
  --mount "type=bind,source=$LOT,target=/out" \
  node@sha256:44fce696f38ba8c987c4db89954051000bbd05ffd8d8659ba15ed4a8602e937f \
  node /tools/storage-c2-cgroup.mjs "$VM_PID" 600 /out/cgroup.jsonl
```

Le contrôleur lance ce collecteur via la commande Dev enregistrée avec une
récolte explicite ; la ligne n'est pas un lancement détaché de terminal.
Le collecteur vérifie 1 CPU, 128 Mio et zéro swap. Il relève chaque 100 ms
anon/file/current/swap/events/cpu et `memory.peak`. Ce dernier est le pic TOTAL
du noyau ; le maximum anonyme est échantillonné, aucun pic anonyme exact n'est
inventé. Une fin de collecte ne prouve pas la fin du cœur. Toute disparition
du cgroup/PID ou donnée manquante garde un diagnostic incomplet.

Le client HTTP, hors cgroup, conserve trois chauffes puis 101 réponses par cas
sur trois tours contrebalancés, et 30 s sans client par tour. Il enregistre les
corps après chronométrage. Les valeurs et grilles sont contrôlées ensuite par
l'oracle corrigé. La collecte dure 600 s au maximum dans la borne globale ; le
contrôleur doit conserver tous ses codes, EOF et State.Pid/Running/OOMKilled,
arrêter puis récolter le cœur et le collecteur avant la validation hors ligne.
Un arrêt forcé reste explicitement incomplet. Ces commandes ne fournissent
pas encore un contrôleur HTTP Docker exécutable : son raccordement au client
natif reste une préparation à terminer avant la campagne, après image disponible.

## Porteur D13 réel

`crates/moli-api/examples/storage_d13` est exécutable en mode fonctionnel borné :

```sh
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR="$PWD/target" \
  cargo test --locked -j 2 -p moli-api --example storage_d13
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR="$PWD/target" \
  cargo build --locked -j 2 -p moli-api --example storage_d13
# Commande fonctionnelle future, dossier encore inexistant :
target/debug/examples/storage_d13 functional "$LOT/d13-new" 20 2
```

Les neuf intentions de relevé sur dix passent par `moli_history::Store::insert`.
La dixième incrémente de 1 Wh le faux compteur du Hub, puis attend la lecture
durable `meter_state` du vrai `Energy::start_hot`. La référence initiale zéro
est installée avant la charge. Heures, jours/mois, séquence, outbox et journal
sont écrits par le produit, jamais par du SQL du porteur. Les valeurs et l'ordre
sont déterministes ; les horodatages énergie sont ceux du Hub réel. Une frontière
d'heure peut scinder une intention énergie en plusieurs opérations persistées.

Cinq threads ouvrent chacun la vraie façade d'historique sur le même HotStore,
lisent une fenêtre fixe/max300, avec 50 ms entre lectures, puis sont tous joints.
Le runner collecte aussi les deux tâches Hub/énergie, même en cas d'erreur. Le
mode fonctionnel est limité à 1000 intentions, 100 lectures par lecteur, délai
de production 60 s ; aucune cadence ou admission de débit n'est exposée.

Différences explicites avec `storage-bench::burst` : transactions publiques
séparées pour historique et recorder, une intention énergie peut produire deux
heures, attente de persistance et journal du produit réel. Le prototype groupait
son mélange SQL dans une seule transaction par tick. Son débit ne se transfère
pas au porteur. Avant toute proposition de mesure 4/974 op/s, faire relire le
porteur et fixer intention logique vs opération durable, cadence, frontières de
transaction et rythme des cinq lecteurs. Aucun seuil ou protocole nouveau n'est
déduit silencieusement de ces tests.

## Décomposer le vrai chemin 720 h

Les trois p95 natifs connus dépassent 25 ms ; aucune mesure nouvelle n'est
nécessaire pour constater cet obstacle. Prochaine préparation proposée : spans
diagnostiques séparés dans le vrai chemin REST → blocage → Store::series →
snapshot/COUNT/ancres/balayage/réduction → sérialisation → transfert complet.
Conserver point/fenêtre/max, nombre de lignes et taille JSON, sans valeurs ni
identités privées. Échantillonner aussi allocations et cgroup pendant ce cas.

Ces spans servent à attribuer le coût ; ils ne qualifient pas le budget du
binaire de livraison. Celui-ci doit être mesuré sans instrumentation, à sources,
profil, données, caches déclarés et requêtes comparables. Avant une optimisation,
conserver les contrats raw/text/bool/null, AVG arithmétique, ancres, troncature et
snapshot commun. La proposition SQL par plages exactes de chaque seau reste
une hypothèse à tester ; ni schéma de préagrégation, ni gain, ni seuil de densité
ne sont acquis.
