# #174 — E5 : préparation des jetons d’annulation

**Préparation seulement ; aucune sonde, vérification méthodologique ou mesure E5 exécutée.** La carte et le protocole sont préparés pour relecture. Le [plan d’exécution](execution-desactivee.json) reste `enabled: false`.

La [carte réelle](carte.md) distingue le parent R du serveur et son unique enfant C du raccord modules. Facade/Ingress/DriverCtx/DriverShutdown gardent R ; HubMqtt et ses raccords gardent C. Aucun enfant par pilote n’est inventé. Le pont explicite du produit `C.cancel → Actor.close_admission → Ingress.stop_observations → R.cancel` est documenté, sans être exécuté ni attribué à la seule règle parent/enfant de Tokio.

Le [protocole préparé](protocole.md) reprend la méthode E4 pour les IDs et ajoute le suivi des tailles des IDs survivants, nécessaire aux changements de stockage de relations. Les fenêtres pures d’API des jetons, les constructions/drops mixtes et leurs naissances non attribuées sont distingués. Les cohortes numériques ne gardent aucun handle produit ; les carriers et le clone C diagnostique sont déclarés.

Deux séquences finies sont proposées, sans waiter, poll, runtime, tâche, pilote, trafic, ordre ou résultat : annulation de C dans le banc sans Actor (aucune preuve d’isolation du serveur), puis annulation de R avec propagation à C, et drops ordonnés. Le contrôle compare les identités et états par les API publiques. Aucun layout Tokio, coût par clone, maximum chargé, seuil de 1 Mio, B1/B2 ou profil complet n’est déduit.

Les seules commandes de cette étape portent sur le formatage, Clippy, la compilation du runner et `cargo test --no-run --bins`. Les runners et harness sont archivés **en octets** avec leurs origines Cargo, tailles, modes et SHA, sans les lancer. Les deux locks effectifs sont archivés avant tout Cargo ; aucun lock racine ne les remplace.

Le [reçu statique](controle-statique-recu.json) est **code 0, 205,54 s**, avec zéro groupe de tests exécuté. Le formatage des neuf fichiers ciblés, Clippy du runner et les compilations verrouillées des deux variantes sont terminés ; les vérifications de méthode sont uniquement compilées. Les avertissements des anciens helpers instrumentés de la dépendance runtime restent distincts du Clippy ciblé du runner.

Les [quatre artefacts](artefacts.json) sont fournis dans l’archive privée `e5-preparation-outputs-with-binaries.tar` : deux programmes et deux harness réels, avec leurs octets, modes, origines Cargo, tailles de fichiers et SHA. Ces tailles de fichiers ELF ne sont pas des mesures de mémoire du protocole. Aucun exécutable n’a été lancé, même pour `--help` ou `--list`.

Les [7 928 entrées effectives](provenance.json) avant/après compilation concordent et les entrées de chaque variante correspondent aux sources archivées avant Cargo. Les locks de 57 623 octets sont inchangés ; [copie commune](runner-profile.Cargo.lock) et [archive avant compilation](lock-avant-compilation.json). Aucune résolution ni régénération de lock. La [préservation](preservation.json) vérifie huit fichiers partagés et les anciens manifestes/pièces publiques E3/E4.

Gel privé séparé `freeze-memory-native-e5-preparation-20261116`, 31 pièces ; SHA-256 du manifeste : `f9dae262a4fd060584a824fd7b6eaa3e4477b6aa93f02f64e25364c5e93ecf85`. Il contient sources complètes, patchs, protocole, cartes, plan désactivé, locks en octets, reçus et traces statiques, inventaires, archives d’entrée/sortie et quatre binaires effectifs. Les SHA des pièces publiques sont dans `preuves.sha256.json`, qui ne s’inclut pas lui-même.

La [matrice](matrice.csv) distingue code préparé, compilation acquise et classes non couvertes. Les binaires ne lancent le protocole qu’avec l’argument explicite présent dans le plan désactivé ; cette porte a été lue et compilée, sans vérification par exécution. Une relecture et un signal ultérieur du chef restent nécessaires ; cette préparation ne donne aucun GO d’exécution.
 Les anciens résultats E1–E4 et le complément de lock restent acquis ; aucune de leurs mesures n’est reprise. Aucune intégration produit ni clôture #147/#174.

Identifiant exact du contrôle statique : `memory-native-e5-preparation-static-20261116-1794869360124705000`.

Contrôles des pièces publiques : anti-fuite et `git diff --check` ; aucun contrôle de protocole exécuté.
