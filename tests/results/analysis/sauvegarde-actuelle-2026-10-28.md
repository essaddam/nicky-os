# #9 — sauvegarde actuelle : candidat du 28 octobre 2026

**État : candidat implémenté, non intégrable et non livré.** Base `main`
`46465bf64b4cb7cb97f6379b701c57531f60412c` ; la restructuration #119 n’est
pas encore enregistrée et le garde-fou Linux requis n’a pas été exécuté.
Aucun commit, push, envoi distant, service réel ou essai physique.
La validation documentaire isolée est passée ; la relecture indépendante du
candidat corrigé r2 reste en attente. Le premier candidat a été refusé.

## Delta propre au ticket

Treize fichiers produit, plus ce compte rendu, sont listés dans
`target/task-9/candidate-r2/manifest.json` ; copie figée dans `candidate-r2/files/`,
patch complet dans `candidate-r2/product.patch` et correction depuis r1 dans
`candidate-r2/delta-r1-r2.patch`. Les empreintes exactes sont dans le manifeste.
Le premier candidat r1, patch `e53f74c545d6bee3b92ff46fd7a174e32d3a44dcfb9b92b0a39e6d0151d9af40`,
reste figé avec son avis défavorable.
Les baselines de `backup.rs`, `main.rs` et du manifeste du package sont identiques
aux blobs du candidat structure `48166211`, vérifiés par lecture Git ; reçu dans
`target/task-9/preparation/structure-comparison.json`. Aucun travail #84/#85/#88
n’est incorporé au patch. Aucun fichier central runtime/core/API, manifeste
Cargo racine ou support de tests commun n’a été modifié.

`Cargo.lock` ne change que les deux liens `ring`/`rustix` de `moli-os` : comparaison
sémantique de l’ensemble des packages, versions, sources et checksums identiques.
Le verrou est partagé entre le serveur et les commandes CLI écrivaines ; la
maintenance est exclusive. Le fichier de verrou garde son inode lors du retour.
Les écrivains externes/anciens binaires doivent aussi être arrêtés : le protocole
reste coopératif et ne prétend pas arrêter un programme qui l’ignore.

Le manifeste format 2 comporte version du binaire, date, tailles, SHA-256,
attestation du verrou exclusif et inventaire explicite des absences. Les formats
métier ne sont pas migrés. Le coffre reste chiffré ; la clé n’est ni collectée ni
remplacée. Les cinq omissions sont corrigées. Le réglage temporaire d’enregistrement
et les WAV restent exclus ; la restauration repart avec l’enregistrement arrêté.
`addresses.json` reste un cache exclu. L’inventaire complet et les procédures sont
préparés dans `docs/v3/exploitation/operations.md`, avec réserve de non-livraison.

La restauration prépare et contrôle ses copies avant publication dans le même
volume. Le marqueur durable empêche le redémarrage et les outils écrivains si la
publication ou son retour arrière restent incomplets. Les autorités absentes de la
prise ne sont pas mélangées aux autorités locales ; anciens WAL/SHM et copies de
repli sont retirés du jeu restauré. Les fichiers locaux hors périmètre, dont une
clé maître préexistante, restent en place.

## Preuves ciblées

Environnement : macOS arm64, toolchain native `1.99.1`, deux jobs Cargo,
`CARGO_TARGET_DIR=target/mqtt-live-probe`, réseau Cargo désactivé et `--locked`.
Un seul créneau Cargo, après FIN explicite de #85 ; FIN rendue après contrôle.
Les commandes et SHA avant/après figurent dans les `result.json` des runs.

| Contrôle | Résultat et portée |
| --- | --- |
| Rouge sur le code initial, `cargo test --offline --locked -p moli-os backup::storage_tests:: -- --nocapture` | Run `20261028T212237Z` : 1 succès, **7 échecs attendus**. Omissions, corruption à taille égale, doublons/manifeste, liens, fichiers inattendus et mélange des générations reproduits. |
| `cargo test --offline --locked -p moli-os backup -- --nocapture` | Run final `20261028T220123Z` : **32 succès, 0 échec** ; deux helpers ignorés par défaut sont invoqués dans des sous-processus par les tests de verrou et de démo. |
| `cargo test --offline --locked -p moli-api --test http private_commands::private_ -- --nocapture` | Même run : **3 succès, 0 échec**, un contrôle de maintenance natif ignoré par défaut non rejoué dans ce lot. L’import du vrai `backup.rs` et la sauvegarde imbriquée de #85 restent compatibles. Les reçus historiques de #85 ne sont pas requalifiés. |
| `cargo clippy --offline --locked -p moli-os --all-targets -- -D warnings` | Code 0. Aucun assouplissement de lint. |
| `cargo build --offline --locked -p moli-os --bin moli-os` | Code 0 ; binaire utilisé par l’exercice CLI suivant. |
| `python3 target/task-9/cli_smoke.py` | **14 vérifications réussies**, fichiers fictifs et dossiers temporaires. Vérification sans config ni écriture, activité refusée, absence de `--force`, vraie paire WAL/SHM périmée, clé séparée conservée, marqueur bloquant serveur/outils et création de configuration initiale. Aucune écoute réseau ni serveur n’a été lancé : les démarrages avec marqueur sont refusés avant ce stade. |
| `rustfmt --edition 2024 --check` sur les quatre sources d’entrée modifiées, modules inclus | Code 0. Aucun formatage global. |
| `node scripts/i18n-check.mjs` | Code 0, 3 911 clés, français/anglais. |
| `sh scripts/leak-check.sh` | Code 0 sur r1 ; journal `target/task-9/leak-check.log`. Le garde-fou Linux final devra également reprendre le delta r2. Le contrôle ne constitue pas une autorisation d’incorporer les fichiers d’autres auteurs. |
| `python3 …/docs/v3/valider.py` | Un seul passage autorisé, run `20261028T215612Z` : code 0, PASS, 0 erreur, 717 avertissements historiques. Copie autonome hors checkout ; 1 789 entrées publiques manifestées, aucun lien, sources hors V3 non inscriptibles. |

Les tests portent notamment sur les personnes/invitations, les profils/état
partagé d’alarme et le coffre conservés ensemble, les réglages et préférences,
les reçus d’automatismes, les permissions 0700/0600, le retour du vrai schéma
historique avec plancher 365 jours et suspension de purge, et des totaux du vrai
schéma énergie (50 kWh, coût 12,5). Le coffre se rouvre avec la même clé fictive :
clé d’invitation, sessions et vérificateur de compte sont relus sans régénération.
Cette preuve conserve les octets ; elle ne constitue pas une qualification de
connexion d’une personne réelle ni du futur raccordement d’alarme #60.

Des erreurs sont injectées avant écriture, après déplacement, au milieu de la
publication, pendant synchronisation et avant validation. Une erreur réelle de
création de fichier est aussi provoquée dans la préparation. Les anciens fichiers
restent ou reviennent ensemble. Le double échec publication/retour arrière laisse
le marqueur et les données précédentes, avec refus de tous les écrivains concernés.
Le test inter-processus vérifie le vrai verrou, sans dépendre d’un PID ou d’un port.
Les copies et rotations sont simulées dans des dossiers locaux : seule une nouvelle
génération vérifiée autorise le retrait de l’ancienne ; une copie altérée ne remplace
pas la dernière génération valide.

Le premier renforcement sur les vrais stores a détecté un WAL vide créé par la
lecture SQLite. Le candidat conserve les connexions jusqu’au contrôle final et
ignore seulement les WAL vides, sans ignorer leurs pages écrites. Les échecs de
compilation/lint intermédiaires restent dans leurs runs distincts et ne sont pas
présentés comme des résultats fonctionnels.

## Relecture r1 et correction r2

La relecture distincte a refusé r1 pour R1/P1 : `demo_fresh` considérait le fichier
de verrou créé avant `serve` comme une donnée étrangère, puis le supprimait lors
du reset d’une démo déjà initialisée. La maintenance pouvait alors prendre un
nouvel inode tandis que le serveur conservait le descripteur de l’ancien verrou.

Les régressions `backup_demo_tests` ont reproduit trois échecs sur r1 au run
`20261028T220014Z` ; le refus d’un vrai dossier étranger passait déjà. r2 ignore
le seul nom de contrôle dans l’évaluation de vide, conserve ce fichier lors du
reset et empêche le seed de le remplacer. Sous une vraie lease, les cas neuf,
existant et seed hostile passent ; l’inode reste identique et un processus enfant
ne peut toujours pas prendre l’exclusif. Aucun serveur ni réseau n’est lancé.
Le refus d’un dossier non démo reste couvert. La passe finale r2 précitée est verte.

La validation documentaire ne concerne que le snapshot décrit dans
`target/task-9/doc-validation/physical-inputs.json`, avec un reçu propre dans
`receipt.json` et les empreintes de toutes les sorties dans `outputs.json`. Les
seules sorties retenues sous `retained/` sont `operations.html`, la recherche
JS/JSON et le nouveau résultat de vérification. Rien n’a été promu dans V3/#119 ;
les sources partagées sont restées inchangées pendant le passage. Le Markdown
`operations.md` est identique dans r1 et r2 ; le PASS documentaire ne qualifie
ni le code r2 ni les anciens reçus. La première préparation avec liens, jamais
exécutée, n’est pas utilisée comme preuve.

## Conditions restantes

- Référence #119 relue et enregistrée par ses auteurs, sans incorporer ce lot au leur.
- `sh scripts/check.sh` sous Linux, obligatoire avant commit ; aucune VM créée ou démarrée.
- Consolidation documentaire ultérieure explicitement allouée : sorties validées hors
  checkout non rapatriées dans V3/#119 par ce lot.
- Avis du relecteur désigné, puis intégration coordonnée. L’auteur ne clôture pas le ticket.
- Aucune preuve de sauvegarde distante réelle, de disponibilité du gestionnaire de clés,
  de coupure électrique, de Turso ou d’un appareil physique n’est déduite de ces tests.
