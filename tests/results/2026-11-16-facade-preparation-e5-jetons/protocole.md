# #174 — E5, préparation seulement : jetons R/C partagés

Aucune sonde, mesure ni vérification méthodologique n’est exécutée par cette préparation. E1–E4 et le complément de lock restent acquis et intacts. Le protocole ci-dessous et son code doivent être relus avant tout signal d’exécution du chef. Aucun chiffre E5 n’est attendu dans la remise de préparation.

## Graphe réel et sous-ensemble préparé

R est créé dans serve (main.rs:533). modules::start crée UN enfant C=R.child_token (modules.rs:206). La façade reçoit R.clone (:225), puis chaque Ingress conserve R ; les DriverCtx/DriverShutdown/superviseurs natifs reçoivent aussi R. Aucun enfant par pilote n’est créé. HubMqtt et ses raccords (Gateway, Endpoint, Hub.owned_output, services, hôte) conservent des clones de C. Les détails et racines indépendantes sont dans carte.md.

Le micro-protocole reproduit les appels new/child/clone synchrones et appelle réellement Facade::prepare, Hub::register_driver, DriverCtx::new, shutdown_signal et Hub::hub_output. Il n’appelle pas serve/modules::start/HubMqtt::start/spawn_driver et ne construit aucun futur. Les carriers R et conteneurs de contextes/signaux sont des propriétaires diagnostiques actifs qui modélisent les handles précédant la mise en tâche du superviseur, pas des superviseurs effectivement lancés. Un clone C diagnostique supplémentaire est déclaré pour le témoin dernier propriétaire ; ce n’est pas un nouvel enfant.

Le pont PRODUIT C.cancel → Actor.close_admission → Ingress.stop_observations → R.cancel est une action du code, pas une propagation enfant-vers-parent de Tokio. Aucun Actor n’étant construit ici, ce pont reste inventorié statiquement et exclu du protocole. Le scénario C.cancel où R reste non annulé ne prouve aucune isolation dans le serveur complet.

Le Hub reçoit effectivement un clone de C dans son vrai champ owned_output via hub_output. Le receiver de ce canal est conservé sans poll/envoi, puis détruit séparément. Les canaux natifs et les objets ShutdownProgress sont aussi construits pour ces véritables contextes mais ne deviennent pas des allocations de jeton. Le hook de mesure E4 autour de leur constructeur est retiré : pas de répétition E4. Les sources avant/après gardent les trois allègements privés, correction read147 commune, courtier176 absent.

## Méthode et limites de l’attribution

Allocateur/ledger E4 inchangé. Une seule thread OS vérifiée ; pas de runtime, thread secondaire, waiter, future cancelled, poll, tâche, pilote, trafic/ordre/résultat, IPC/reprise ou appareil réel. Snapshot avant validé, puis seule opération sous tag distinct, puis snapshot après validé. Aucun verrou/gel conservé à travers l’opération ou un await. Métadonnées et Spec d’entrée sous PROFILER ; cohorte globale = nombres/chaînes seulement, aucun handle/closure produit mémorisé.

Comparer les IDs locaux au processus : naissances encore vivantes, disparitions et changements de taille des IDs survivants, avec compteurs d’appels. Le ledger garde ID/tag lors d’un realloc : ignorer les resizes serait faux pour les relations parent/enfant et certains drops. Les nouveaux IDs de tag inattendu sont refusés ; les tags anciens des survivants sont légitimes. Les classes new/child exigent une naissance non vide ; clone/cancel/drop peuvent en avoir zéro. Ce zéro ne signifie ni stockage partagé gratuit, ni absence de transitoires ou maximum nul.

Fenêtres pures : new R, child C, vrais clone R/C, cancel R/C et drops directs de tokens. La cohorte « appel child_token » peut contenir stockage du nouveau nœud ET relations du parent : elle n’est pas le coût exclusif d’un enfant. Les identités/états des handles sont contrôlés par PartialEq/is_cancelled publics, sans layout, Debug interne ou adresse supposée.

Fenêtres mixtes séparées : shutdown_signal dérivé clone aussi ShutdownProgress ; drops Facade/DriverCtx/Hub/receiver owned_output détruisent d’autres objets. Leurs nouvelles naissances sont déclarées non attribuées aux seuls jetons et suivies à part. Les changements/disparitions d’anciens IDs sont conservés dans le delta. L’union token_operation_union est l’union des naissances des fenêtres pures encore vivantes à la photo, pas le graphe Tokio complet. Aucune multiplication du coût par clone/Source ; les sources peuvent partager R/C.

Les vues de propriétaires ne retiennent que des références locales jusqu’à construction du JSON ; Arc Ingress temporaire détruit avant la photo. Même thread et aucune mutation SUT entre vues et photo. WAKE du profileur est repéré à part, pas un token ni une fuite produit. Taille demandée Rust ≠ RSS, pile, fragmentation ou allocation C. Temporaires internes déjà libérés, réalloc transitoire, graphes hors cohorte, waiters/tâches/charge restent non couverts. Disparition des IDs suivis ≠ libération globale ; aucun majorant/plafond/B1/B2 déduit, aucune conversion61visites→61allocations.

## Deux séquences finies, mêmes paramètres des deux variantes

Chaque scénario prépare vingt identités Demo, R neuf, l’unique enfant C réel, clone C diagnostique, vraie Facade avec R, vrai Hub.owned_output avec C, vingt receivers natifs réellement pris dans Ingress, vingt DriverCtx et leurs vrais shutdown_signal, carriers R déclarés. Aucun protocole Demo ne s’exécute. Les capacités/longueurs nulles sont contrôlées, sans réservation ni poll.

A : C.cancel seulement. Vérifier R non annulé, C et son clone annulés. Cette assertion est locale au banc sans Actor ; le pont produit est absent.
B : R.cancel. Vérifier R, tous ses clones et C/clone annulés. Annulation logique ne vaut jamais collecte.

Dans chacun : photo après préparation ; après annulation ; après drop Facade (Hub conserve Ingress R) ; après drop des signaux ; après dix contextes ; après les autres contextes et carriers ; après drop Rx owned_output puis C local (Hub conserve C) ; après dernier Hub ; après R local alors que C diagnostique vit ; après dernier C diagnostique. Aucune hypothèse sur le moment exact de libération des relations internes : chaque photo/delta fait foi. Les cohortes des fenêtres pures doivent avoir disparu après tous leurs propriétaires déclarés ; sinon signaler l’obstacle et conserver les traces, sans transformer ce reste en zéro.

Les deux vérifications de méthode préparées utilisent uniquement des Allocation synthétiques pour vérifier resize d’un ID survivant et réutilisation d’adresse avec nouvel ID. Elles seront COMPILÉES dans le harness mais PAS EXÉCUTÉES dans cette préparation. Elles ne constituent aucun résultat mémoire E5.

## Porte et reproduction

Plan JSON enabled=false, aucun lanceur de mesure enregistré. Le binaire ne lance aucun protocole sans l’argument --execute-reviewed-e5-protocol ; aucun appel de binaire, même --help/--list, n’est fait ici. Le futur lancement demandera une nouvelle relecture et le signal explicite du chef, avec un nouveau manifeste d’autorisation lié au gel plutôt qu’une réécriture de ce plan.

Avant tout Cargo : archiver les deux locks effectifs exacts en octets (57 623/d6a28c55), sources et manifests. Même dépendances et packages que E4, seuls chemins privés changés : aucune résolution nouvelle prévue. Tout refus --locked stoppe la préparation avant une résolution éventuelle cadrée séparément. Compilation --offline --locked, fmt ciblé, Clippy du runner et compilation --no-run --bins du harness seulement. Aucun fullcheck ni exécution.

Les VRAIS octets du runner et du harness produits par Cargo seront copiés/exportés avec taille/mode/SHA et origine compiler-artifact, pour chaque variante. Pas seulement leurs SHA. Inventaires sources avant/après, image/toolchain/target/options, reçus et traces statiques seront scellés avec archives d’entrée/sortie, code, cartes et plan désactivé. Tous les anciens gels et le candidat partagé restent inchangés. La porte R2#176 reste séparée.
