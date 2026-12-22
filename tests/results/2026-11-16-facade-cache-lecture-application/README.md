# #147 — application limitée du correctif cache relu

Étape intermédiaire autorisée par le chef le 16 novembre à 19:32 UTC. Le patch
relu a été appliqué **sans adaptation** au candidat partagé sur main, sans
branche/worktree ni opération de nettoyage. Aucun commit, push, stash, pull,
fetch, appareil réel, secret ou configuration modifié.

## Contrôle avant écriture

Status et diff des quatre chemins ont été lus. Trois fichiers existaient comme
sources non suivies du candidat #147 ; le nouveau module de régression était
absent. Le diff Git était vide pour ces fichiers non suivis : leurs octets ont
donc été comparés directement aux bases du gel, pas assimilés à HEAD seul.
Les [quatre bases](bases-avant.json) concordaient ; aucune dérive ni travail
voisin n’a été écrasé. Aucune mesure #174 n’était active.

Le patch candidat du gel privé d41bbf71… a été vérifié, testé en dry-run sans
fuzz, puis appliqué strictement. Le [diff reconstruit](application.patch) entre
les bases archivées et les fichiers appliqués est identique au patch relu.
Les [SHA après application](sources-apres.json) puis
[après contrôles](sources-apres-controles.json) concordent exactement aux
sources vertes indépendamment relues.

| Chemin | SHA vert appliqué |
| --- | --- |
| legacy/source.rs | 7b110a247bfaf1527374c742308aed8ed99bb079e2458a6904f006aea1457345 |
| legacy/mod.rs | bb28bc4000e16ebeb916a39558e1534e672217375e2a8a332b1001f2908e483d |
| mqtt/cache_read_tests.rs | b6b29b0801fffc62c5ac71d7051a765a4ff0a7a4b0c865ded271cf4090a35c82 |
| mqtt/facade_repair_tests.rs | fffc27fd3ab23477db72e375300389ce226c98e08364fadb1f1387daacd5baf4 |

Les chemins sont sous engine/moli-runtime/src/mqtt. Le changement produit
reste la seule condition p.access.read dans cache.retain ; les autres ajouts
sont les régressions et helpers cfg(test). Aucun allègement #174, code de
courtier #176 ou instrumentation TCP n’a été appliqué. Les SHA du transport et
du dictionnaire de clés restent ceux de la base.

## Contrôles de l’état intégré

Reçu `shared-cache-read-checks-20261116-1794857629913450000`, code 0,
108,57 s, dans l’image de contrôle musl aarch64, deux CPU/6 Gio et Cargo offline.

```sh
cargo fmt -p moli-runtime -- --check
cargo clippy --locked -p moli-runtime --all-targets -- -D warnings
cargo test --locked -p moli-runtime --lib cache_read_guard_ -- --nocapture --test-threads=1
cargo test --locked -p moli-runtime --lib
```

Six tests ciblés / 21 scénarios et 271 tests de bibliothèque passent ; le total
du reçu est 277 exécutions avec recouvrement. Les sources de la copie de
contrôle sont identiques avant/après et les quatre fichiers partagés gardent
leurs SHA verts. [Reçu](recu-controles.json),
[traces](traces-controles.log). Aucun signal peer_error dans ce run : ce zéro
n’est pas une nouvelle certification de fermeture. Aucun attendu ni délai n’a
été changé. Pas de campagne TCP supplémentaire ni de fullcheck intermédiaire.

Le placement et les limites restent ceux des régressions relues : deux liens
locaux pour Merged, deux vrais liens TCP authentifiés pour Grouped/Isolated,
mais pas de processus Master/Core séparés ni de WebSocket/maison complète.

## Requalification documentaire de la réserve TCP

La [décision séparée](DECISION-TCP.md) entérine l’avis de l’Architecte : la réserve
n’est plus bloquante **pour ce correctif cache seulement**. Les quatre signaux
historiques restent sous-déterminés et ne sont pas déclarés normaux ; le reset
instrumenté n’est pas une preuve sur les autres signaux. Aucun contrat d’ACK,
de drain, de délai ou de gestion des erreurs de peer n’est modifié.

Une erreur en activité, un abandon de travail acquis, une reconnexion ou un
rejeu démontrés rouvriraient une réserve dédiée. Les anciens dossiers,
rapports, rouges et gels restent intacts ; aucun octet de leurs preuves
n’a été réécrit pour décrire cette décision.

Cette application sera vérifiée contre le gel relu par le coordinateur. Elle
ne clôture ni #147 ni #174. B1/B2, profil complet, contrôle final check.sh sur
un target neuf et revue finale #147 restent à satisfaire.
