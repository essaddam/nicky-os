# Comparaison native du cœur récent C2

Ce banc utilise le vrai binaire Moli, le même programme pour SQLite et Turso,
et la forme anonymisée privée D13. Les noms, valeurs, appareils et consommations
écrits sont fictifs. La forme est lue à son emplacement d’origine et son
empreinte est vérifiée avant et après chaque génération ; elle n’est jamais
copiée dans le dépôt.

```sh
npm --prefix web ci
npm --prefix web run build
RUSTUP_TOOLCHAIN=1.99.1 CARGO_TARGET_DIR="$PWD/target" cargo build --locked --release -j 2 -p moli-os -p moli-api --bins --example storage_seed
python3 tools/storage-native-c2.py \
  --shape /chemin/prive/dashboard-workload-shape.json \
  --binary target/release/moli-os \
  --seed target/release/examples/storage_seed
```

Le dossier de sortie est créé dans le temporaire système. Le banc refuse de
remplacer un dossier de données existant. Il contient les bases synthétiques,
les journaux des processus et le résultat JSON. `--reuse DOSSIER` réutilise
uniquement un jeu de ce banc dont l’empreinte de forme correspond. Les résultats
de chaque passage vont dans un sous-dossier daté distinct ; aucun résultat
précédent n’est remplacé.

Le générateur passe par les vrais stores d’historique et l’import d’énergie,
avec transactions de 500 pour Turso et les protections B1. La forme complète
porte 3 024 points, 2 322 732 relevés et 127 452 heures pour 114 compteurs.
Des heures fictives supplémentaires ancrent les anciens mois pour exercer les
douze totaux mensuels. Les deux moteurs reçoivent la même borne temporelle.
Pour remplir la fenêtre Sécurité de 720 heures, le mode
`storage_seed FORME DOSSIER sqlite|turso 0 --extend-events-30d` prolonge uniquement
la série événementielle la plus active en répétant sa distribution horaire
synthétique jusqu'à 31 jours. Il refuse un chevauchement ou une seconde extension,
vérifie le nombre ajouté et l'inscrit dans les métadonnées. Le banc conserve
31 jours, ce qui couvre la fenêtre glissante sans activer de rétention courte.

Moli démarre avec des appareils de démonstration et un pas de simulation d’un
jour : après l’initialisation, aucun simulateur ne dérive pendant la mesure.
Les ports sont réservés sur le bouclage ; aucun pilote physique, assistant ou
client d’archive n’est configuré. L’environnement du processus est vidé et ne
reprend ni la configuration ni les clés d’une installation réelle. Chaque
processus est attendu à l’arrêt ; un arrêt non nul ou forcé rend le banc non nul.

Les trois tours mesurent :

- le temps jusqu’à une réponse de santé et au moins 3 024 appareils publiés ;
- trente secondes de CPU au repos, exprimé en pourcentage d’un cœur ;
- le RSS, puis les relevés `vmmap`/`footprint` sur macOS ou `RssAnon`/swap sur Linux ;
- 101 réponses par cas après trois passages de chauffe, en alternant l’ordre des moteurs ;
- les courbes D13, vingt mini-courbes successives, l’énergie horaire/journalière/mensuelle et son résumé.

Les temps HTTP comprennent connexion et lecture complète du corps ; le décodage
JSON client reste hors chronomètre. Les vingt mini-courbes sont un parcours de
vingt requêtes successives, à distinguer d’une requête unique. Les caches du
système ne sont pas purgés. La compilation optimisée conserve le profil du dépôt.

Le JSON est un relevé de mesures : son code zéro ne prononce pas à lui seul
l’admission des budgets. Le rapport confronte séparément démarrage, CPU,
latences absolues et comparaison avec SQLite. Un RSS ou une empreinte macOS
ne devient jamais une mesure de mémoire anonyme de cgroup, et la taille d’un
Mach-O ne devient jamais une taille d’image Linux. Les essais matériels,
l’image cible et les coupures d’alimentation restent des preuves distinctes.

## Préparation de la qualification après K3 et Alarme3

Le candidat de courbes retient un `COUNT` SQL unique et un snapshot commun.
Le comptage fusionné expérimental est retiré ; aucun de ses chiffres ne qualifie
ce candidat. La contre-relecture fonctionnelle ne prononce pas les budgets.
La campagne ci-dessous doit être coordonnée isolément avant son exécution ;
elle ne fait partie ni des tests ciblés ni du contrôle complet de fusion.

Avant la campagne, conserver dans un dossier neuf le commit/arbre intégré,
les versions de Rust et du système, l’architecture, le profil de compilation,
les SHA-256 du binaire, du générateur, du banc et de la forme privée. Le même
binaire sert les deux moteurs. Un Mach-O sert au diagnostic natif ; le budget
Linux exige le vrai binaire musl de l’image de livraison, sur Linux/arm64 natif,
avec le dashboard embarqué. Une exécution sous émulation ne qualifie pas la cible.

Les jeux des anciennes campagnes restent intacts. Leurs bornes vieillissent :
les routes HTTP utilisent l’horloge réelle. Préparer une nouvelle paire de
fixtures synthétiques au **même début d’heure UTC**, après compilation et avant
le créneau de mesure. Le générateur accepte cet instant par `ANCHOR_MS` ; lancer
une fois chaque moteur, puis une seule extension événementielle de trente jours
pour chacun, dans des dossiers neufs. Vérifier les empreintes de forme, les
comptes, les bornes brutes/énergie, les 114 compteurs et l’extension de 744 h.
Ne pas recopier une configuration ou un coffre de maison. Conserver les bases,
les métadonnées et les reçus de génération distincts des résultats de mesure.

Le jeu doit couvrir les 167 heures terminées de la réponse énergie 168 h ;
l’heure courante, partielle, n’est pas artificiellement remplie. Le rapport
doit préciser son contenu réel : 168 seaux demandés ne signifient pas 168 heures
non vides. La série Sécurité couvre les trente jours de la fenêtre réelle,
avec un motif fictif étendu et documenté, sans rétention raccourcie.

Pour une paire fraîche, le passage HTTP représentatif reprend les trois tours,
101 réponses après trois chauffes, et 30 s de repos par tour :

```sh
python3 tools/storage-native-c2.py \
  --shape /chemin/prive/dashboard-workload-shape.json \
  --binary /chemin/du/binaire-integre \
  --seed /chemin/du/generateur-correspondant \
  --reuse /chemin/des/nouvelles-fixtures \
  --repetitions 3 --requests 101 --idle-seconds 30 \
  --trace-responses --require-fresh-fixtures
```

Le contrôle de fraîcheur précède chaque tour. Un changement d’heure ou un
jeu périmé arrête le passage ; aucun réessai ni décalage des données n’est
automatique. Chaque trace conserve après chronométrage le corps JSON complet,
les bornes `from/to` renvoyées, le chemin, le tour, la chauffe ou l’échantillon,
les instants client de demande/réception et les octets HTTP. Les vingt
mini-courbes gardent vingt réponses distinctes. L’empreinte de chaque trace
figure dans le résultat ; son écriture côté client reste hors temps HTTP mais
sa charge doit être signalée, de même que les caches et toute charge concurrente.

Le [complément de préparation et l'oracle indépendant](storage-c2-qualification.md)
précisent désormais le rattachement des fenêtres à l'URL et aux horloges.
Avant toute admission, vérifier d'abord ce rattachement, puis les réponses complètes et leur couverture.
Pour une courbe, comparer aux lectures de référence SQLite **aux mêmes bornes
effectivement renvoyées ET préalablement validées contre la requête**, y compris total, ancres, valeurs, seaux et troncature.
Ne pas comparer aveuglément deux fenêtres glissantes différentes. Pour l’énergie,
comparer les compteurs, unités, fuseau, bornes et chaque seau 168 h ; si les
bornes diffèrent à la frontière d’heure, le couple n’est pas comparable. Garder
le nombre d’heures et les sommes de référence, et expliciter toute tolérance
numérique limitée aux flottants. Une réponse non vide ne suffit pas. Le banc
enregistre ces données ; il ne rend pas lui-même un verdict d’équivalence.

Sur Linux, isoler le cœur mesuré dans un cgroup dédié : un CPU, plafond 128 Mio,
aucun autre service ni client pendant le repos, seccomp de livraison et fsync
FULL inchangés. Le générateur, le client HTTP et les références restent hors
de ce cgroup. Relever `memory.stat` (`anon`, et `file` séparé),
`memory.current`, `memory.swap.current`, `memory.events` et `cpu.stat` avant
lecture, pendant les cas lourds et après lecture. Conserver les séries brutes
datées et le chemin exact du cgroup ; le RSS et `RssAnon` du processus sont
complémentaires. Échantillonner le pic anonyme pendant Sécurité 720 h et
énergie 168 h, pas seulement avant/après. Noter tout événement OOM ou swap.
Conserver aussi l’ID/digest et la taille réelle en octets de l’image de livraison.

Critères inchangés de `docs/PERFORMANCE.md` : mémoire anonyme **≤ 32 Mio**,
image réelle **≤ 40 Mo**, repos **≤ 0,5 %** d’un cœur sur 30 s, démarrage
**≤ 2 s**, santé **p95 ≤ 5 ms**, listes/courbes/énergie **p95 ≤ 25 ms**,
et absence de régression supérieure à 20 % face à SQLite sur les parcours
retenus. Une meilleure latence que SQLite ne dispense pas du plafond absolu.
Le débit D13 requis reste à établir aussi : ce banc HTTP séquentiel ne prouve
pas la rafale d’écriture ni les cinq lecteurs concurrents. Conserver un échec
ou une preuve manquante comme tel, avec les chiffres contrastés des trois tours.

L’enveloppe d’exécution doit nommer les commandes et leurs bornes, identifier
chaque processus/conteneur et prévoir arrêt puis récolte à l’échéance. À la fin,
enregistrer les codes et la fin des descendants ; un arrêt forcé, une absence
de résultat ou une référence non comparable laisse la qualification refusée
ou incomplète. Aucun nouveau complet, soumission globale, fusion ou push n’est
déclenché par ce document.
