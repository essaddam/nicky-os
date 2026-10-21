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
