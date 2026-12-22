# Qualification de la façade V7 — plan de reprise

> Pour l’exécution : suivre `superpowers:executing-plans`, tâche par tâche. Les lectures parallèles ne donnent aucun droit d’écriture aux autres intervenants.

**But :** prouver les propriétés de façade P1/P2/P3 et les bornes/progressions B1/B2 de #147, selon la décision du propriétaire du 14 novembre.

**Architecture :** garder les pilotes Demo inchangés et leur référence de fixture indépendante. Une capture réservée aux tests observe l’entrée native, l’affectation des identités MQTT, les admissions métier et les décisions d’export. La complétude sous rafale reste un résultat distinct, explicitement reporté à #148 lorsqu’elle échoue.

**Technologies :** Rust, Tokio, courtier et liens V7 existants, tests Cargo en conteneur hors réseau.

**Spécification :** critères de l’Architecte consignés dans #147 le 14 novembre à 17:59–18:01 UTC ; `docs/v3/decisions/contrat-mqtt-v7-v1.md` ; décision A+B du propriétaire.

## Contraintes communes

- Main partagé, auteur unique, sans branche ni worktree. Aucun commit, push, pull, fetch ou stash global.
- Aucun appareil, compte ou Home Assistant réel. Aucun changement du protocole des pilotes Demo.
- Garder exactement les 489 clés non nulles des vingt fixtures ; garder le champ nul inconnu.
- Trois topologies, chacune sur un puis deux workers. Les pilotes natifs restent dans le core ; groupé et isolé partagent donc le même trajet natif core→courtier TCP, contrairement aux hôtes des modules déjà portés.
- Aucun attendu déduit du REST ou du présent du Hub testé. Aucun échantillon ancien, ordre ou occurrence rejoué pour rendre une preuve verte.
- Aucune hausse de capacité, de délai ou de rétention. Toute modification de ressources et du quantum est coordonnée avant édition.
- Le gel 2 et les anciens rouges restent immuables. Un résultat incomplet n’est jamais déclaré complet.
- Les photos et comptages sont arrêtés avant Stop ; les erreurs de lecture, de tâche et de capture restent des échecs distincts.

## Points à faire relire

1. Une capture perdue ou un reçu sans référence invalide le scénario, même si les autres valeurs semblent correctes.
2. Les répétitions de valeur et les valeurs dynamiques doivent conserver leur identité ; une séquence plus récente ne prouve pas la livraison de la précédente.
3. Une description absente ou incomplète doit conserver son attribution précise et ses données manquantes ; aucun timeout accepté ne tient lieu de réparation.
4. Un changement d’inventaire ou Stop doit annuler les données non présentées sans abandonner un résultat ou transport acquis.
5. Les textes, descripteurs et clés natifs avant validation peuvent dépasser les limites du fil ; une capacité en objets ne borne pas leurs octets.

## Tâche 1 — Capture passive réservée au banc

**Fichiers :** `engine/moli-runtime/Cargo.toml`, `apps/server/moli-os/Cargo.toml`, nouveau `engine/moli-runtime/src/mqtt/probe.rs`, points d’observation dans `driver.rs`, `hub.rs`, `mqtt/legacy/{mod,source,actor}.rs`, `mqtt/{mod,health,requests}.rs`.

**Interface envisagée :** une feature de test `facade-contract-test`, activée uniquement par la dépendance de développement de `moli-os`. `mqtt::probe::Capture` réserve une capture à la fois dans le processus de test, avec un ensemble de `source_ref` uniques. Son récepteur appartient au banc ; aucune file supplémentaire n’est ajoutée au chemin d’admission de production. Le dépôt sans cette feature ne contient pas cette instrumentation.

Les événements sont typés : lecture native avant transformation, acceptation/refus de l’entrée, trame préparée avec contact et révision d’origine, présentation au lien et sa décision, écriture métier réelle, export et décision exacte. Les références par source/génération distinguent les autres tests parallèles. Le banc conserve séparément les messages effectivement reçus par son `ObserverSession`.

- [ ] Écrire le témoin de capture : aucune trace sans activation, pas de valeur étrangère, événement perdu détecté, fermeture explicite et photographie avant Stop.
- [ ] Constater son rouge, puis implémenter le collecteur de diagnostic borné, sans `await` dans les points observés. Débordement ou capture fermée prématurément invalide la preuve ; jamais de réessai de données pour la capture.
- [ ] Relier le contact natif et la révision capturée avec le schéma à la génération/catalogue/séquence préparée. Ne pas utiliser `source_ms` seul comme identifiant.
- [ ] Compter les écritures métier effectives même si aucun `Event::State` n’est émis pour une valeur identique. Distinguer admission MQTT, ancien chemin et export privé.
- [ ] Observer `Publication::{Admitted, Refused, Closed}` sans modifier cette décision ni sa gestion. Préserver les détails que `publish_ranked` masque volontairement dans son résultat public.
- [ ] Vérifier formatage, Clippy et tests de capture. Documenter le coût du diagnostic séparément de la mémoire de production.

La capture doit rester en amont des transformations qu’elle contrôle. Un simple enregistrement du cache de `Source` ne constitue pas une référence native indépendante. Le point exact à l’entrée `DriverCtx` doit être explicitement corrélé à l’entrée de façade.

## Tâche 2 — Matrice P1/P2 et rapport de complétude

**Fichiers :** `tests/integration/modules/demo_facade.rs`, modules de support proches du banc, archive datée dans `tests/results/`.

- [ ] Archiver les octets du banc initial et les références de ses rouges ; ne pas modifier les preuves historiques.
- [ ] Construire K à partir des fichiers de fixture : cardinalité 489, identités natives, types/unités et correspondance attendue indépendante. Détecter collision et clé étrangère ; conserver aussi les descripteurs et le champ nul.
- [ ] Pour P1, comparer chaque première lecture native et son entrée à la fixture, puis vérifier chaque admission observée avec l’échantillon d’origine et une seule écriture métier.
- [ ] Pour P2, comparer chaque reçu au même échantillon identifié. Garder les répétitions ; résoudre les références reçues avant consommation de leurs traces ; échouer si une référence manque après fermeture de la capture.
- [ ] Exécuter merged/grouped/isolated × 1/2 workers, avec les délais existants. Prendre les photos avant Stop ; joindre les acteurs et propager leurs erreurs.
- [ ] Produire les ensembles exacts natif/accepté/préparé/admis/exporté/reçu et leurs écarts par case. Une clé jamais entrée ou mal mappée échoue dans #147 ; une perte documentée sous rafale reste manquante dans le rapport destiné à #148.
- [ ] Remplacer l’assertion initiale de complétude par les assertions de propriétés approuvées, sans convertir le résultat de complétude en succès. La campagne de maison entière conserve ses rouges pour #148.

## Tâche 3 — Réparation fonctionnelle ciblée P3

**Fichiers :** nouveau témoin interne proche de `mqtt/discontinuity_tests.rs`, réutilisant son accès privé à `Actor`, la saturation réelle de `Pressure` et les liens existants ; aucune modification de la logique de #168.

- [ ] Déclarer une source de façade contrôlée et une description installée. Référence détenue par le producteur synthétique, distincte du Hub.
- [ ] Provoquer et identifier un refus d’export après admission, avec rang et identité de l’échantillon. Vérifier que le propriétaire n’est pas reclassé invalide.
- [ ] Avec un identifiant neuf, exercer la demande `Snapshot` existante ; vérifier les valeurs du présent réellement reçues, leur référence, les dates et contacts inchangés, ainsi que zéro nouvelle admission métier et zéro ordre/occurrence rejoué.
- [ ] Reprendre ce scénario dans les trois trajets de transport correspondant aux topologies. Garder les bornes originales ; si une tentative fonctionnelle ne réussit pas, remonter au chef avec son reçu.

## Tâche 4 — B1/B2 : cadrage puis correction relue

Constats de lecture : `Inbox=16384` peut coexister avec le lot extrait et les sorties produites ; `owned_output` et `owned_waiting` ont chacun 16384 éléments. La sortie de source n’a pas de plafond explicite et reçoit des `Seen` même occupée. Les textes/descripteurs/clés natifs ne sont pas bornés en octets avant leur retenue. Les sorties, clones et pointeurs partagés doivent être comptés sans double comptage fictif.

**Proposition à coordonner avant implémentation :**

- Refuser les entrées hors budgets avant copie/retention et utiliser une sérialisation plafonnée ; préciser au chef les budgets natifs manquants au lieu d’en inventer un.
- Empêcher l’accumulation de témoins identiques en queue, sans déplacer un témoin au-delà de la séquence qu’il atteste ni fusionner des occurrences.
- Suivre la contre-pression par source sous l’échéance existante de deux secondes, sans réarmement par la progression d’une autre source.
- Réutiliser la révision d’inventaire déjà détenue pour éviter les copies répétées de descripteurs dans la file. Conserver l’identité de schéma capturée et la politique des anciennes données.
- Traiter un lot borné par tour et rendre la main entre tours ; préserver l’ordre des données, la progression des contrôles pendant l’attente de schéma et l’échéance originale des reprises. La valeur du quantum et ses exclusions doivent être écrites et relues.

- [ ] Obtenir le cadrage des ressources effectivement modifiées ; aucune hausse de limites ni nouvelle file.
- [ ] Écrire les témoins rouges des maxima, de la libération des retenues et de la progression sur un worker avec source bloquée, source indépendante, producteurs et entrants actifs.
- [ ] Implémenter le minimum coordonné ; relever les opérations/tours et durées synchrones, puis vérifier les échéances et les résultats acquis.
- [ ] Fournir la borne agrégée en objets et octets, par source et globale, distinguée du maximum effectivement mesuré. Exposer toute dépendance à la progression ou au producteur natif coopératif.

## Tâche 5 — Qualification et remise

- [ ] Rattacher les autres témoins de garde, issues, révocation, rollback, assistant/helpers/lumières et persistance aux mêmes sources figées.
- [ ] Exécuter `sh scripts/check.sh` complet et les contrôles documentaires pertinents dans le conteneur figé. Aucun succès anticipé à partir des seuls contrôles ciblés.
- [ ] Constituer un nouveau gel rejouable avec matrice P1/P2/P3, borne B1, progression B2 et rapport des limites #148 ; faire relire par l’Architecte.
- [ ] Soumettre #147 à la revue finale seulement quand ces portes sont acquises. Le chef coordonne ensuite un éventuel enregistrement autorisé. Aucun commit ni push dans ce plan.
