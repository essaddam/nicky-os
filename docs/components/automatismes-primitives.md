# Automatismes : cadrage des primitives et des calculs

Statut : proposition à relire avant implémentation. Le présent lot livre l'audit et le
découpage ; aucune primitive ci-dessous n'est ajoutée par ce document. Les sous-tickets
du backlog portent chacun une tranche complète, vérifiable sans appareil physique.

## Objectif et périmètre

Représenter les usages utiles de HA en aides, scènes, graphes ou points calculés
déterministes. Chaque résultat d'agent ou d'import reste un brouillon désactivé jusqu'à
validation humaine de sa version exacte. HA garde la commande de chaque usage tant que
sa relève n'est pas qualifiée et validée ; deux moteurs ne possèdent jamais simultanément
le même usage.

Cette extension ne dépend pas du remplacement du stockage d'historique. Elle ne porte
ni migration Recorder, ni services scolaires, alarme, shell arbitraire ou orchestration
externe. La capture privée reste en lecture seule ; sources, noms, identifiants et
correspondances de reprise ne vont jamais dans le dépôt public.

## État vérifié dans le code

| Composant | Existant | Limite pour cette extension |
|---|---|---|
| `moli-helpers` | `HelperKind::{Select, Switch, Number, Text}`, un point inscriptible par aide | Pas de minuteur, incrément atomique, date/heure, bouton ou planning |
| Cache du hub | Derniers échantillons avec leur horodatage ; sauvegarde périodique et à l'arrêt | Ce cache ne garantit pas la durabilité de chaque commande acquittée ; un cache illisible est abandonné |
| Bus | `DriverCtx::pulse_state` diffuse aussi deux valeurs égales | `engine::on_state` ignore les valeurs identiques ; un bouton ne peut pas se limiter à cette méthode |
| Graphes | États, seuils, horaires, attentes, notifications ; modes `restart`, `single`, `queued` | Pas de scène ni de déclencheur d'occurrence ; attentes et files en mémoire |
| Horloge du moteur | Minute courante marquée au démarrage pour éviter un second déclenchement | Ce mécanisme n'est pas une reprise persistante des minuteurs et ne rattrape pas les horaires manqués |
| `moli-energy` | Suivi de compteur avec reset, intégration de puissance, prix par période et profils lumineux | Pas un moteur générique de points calculés ou de compteurs à cycles ; la couverture des modèles doit être vérifiée |
| Import HA | Traduction en brouillons, empreinte humaine, provenance dans une note | Pas de correspondance privée structurée durable ni de preuve automatique d'équivalence |

Points de lecture : `crates/moli-helpers/src/lib.rs`, `moli-runtime/src/{driver,hub,state_cache}.rs`,
`moli-automation/src/{engine,model,run,store}.rs` et `moli-energy/src/{config,meter,estimate}.rs`
(tous sous `crates/`).

## Contrats communs proposés

### Définition, validation et commande

- Garder les configurations des quatre aides existantes compatibles. Ajouter des types
  explicites plutôt que déguiser un événement en texte ou un incrément en affectation.
- Séparer définition, version validée et état d'exécution. L'empreinte couvre aussi les
  dépendances exécutables : planning, scène ou calcul modifié par un agent ne doit pas
  changer silencieusement le comportement d'un graphe déjà validé. Le lot concerné doit
  prouver l'invalidation ou l'utilisation de la version figée.
- Toute commande passe par le hub, sa garde, ses échéances et son journal ; aucune
  nouvelle route ne permet à un appelant de choisir `Origin::Automation` ou `System`.
  L'origine et l'acteur suivent les commandes dérivées. Une cible retenue par la garde
  reste en attente, jamais présentée comme appliquée.
- Distinguer commande acceptée, état confirmé et résultat partiel. Les scènes et
  occurrences portent un identifiant de corrélation ; les mutations et leurs échecs
  ont une trace exploitable au journal. Les changements de définition sont aussi tracés.
- Exposer les opérations par REST, MCP et CLI avec les mêmes règles. Documenter leurs
  schémas, erreurs et limites dans la documentation d'API. Toute interface ajoutée
  affiche brouillon, validation et erreurs ; chaque texte visible existe en français
  et en anglais dès son écriture.

### Persistance et temps

- Une mutation annoncée durable n'est acquittée qu'après écriture de son état métier.
  Le cache périodique du hub ne constitue pas cet acquittement. Une erreur de stockage
  doit être visible et ne doit pas créer un succès ni une réinitialisation silencieuse.
- Chaque lot persistant fournit un état versionné borné, une restauration validée et
  un test de coupure avant/après écriture. Le choix du support respecte D13 sans attendre
  la migration de l'historique ni créer une seconde base historique ; préciser ce choix
  dans le sous-ticket avant implémentation.
- En exécution, les durées utilisent une horloge monotone ; une échéance persistée est
  un instant absolu. Tester le calcul du restant après redémarrage, les sauts d'horloge
  et les dépassements arithmétiques. Les calendriers utilisent le fuseau configuré.
- Chaque occurrence durable a une identité stable et une politique de consommation
  persistée. Rejouer un événement du bus ou restaurer l'état ne doit pas déclencher
  deux fois un usage. Une interruption entre effet physique et confirmation reste
  ambiguë : la signaler, sans promettre une transaction entre appareils ni rejouer
  aveuglément une commande.
- Une perte du bus peut se réparer par relecture pour un **état** ; elle ne reconstitue
  pas des **occurrences**. Boutons et expirations doivent définir la livraison, le
  rattrapage et la déduplication côté moteur, avec tests de retard du consommateur.

### Bornes et coût

Chaque lot fixe et teste ses plafonds avant livraison : nombre de définitions, sources,
créneaux ou cibles, taille d'état, plage de durée, concurrence et file. Aucune allocation
ou tâche par entrée non bornée. Réutiliser les limites des graphes lorsqu'elles
s'appliquent ; les nouvelles limites doivent être documentées dans l'API.

Les calculs ont un index de dépendances, un ordre stable, une détection de cycles et
un budget de propagation. Aucun balayage global à chaque événement ; aucun travail
si la brique n'est pas configurée. Mesurer les chemins actifs contre
[PERFORMANCE.md](../PERFORMANCE.md), sur sources simulées.

## Lots verticaux

Chaque lot inclut modèle, validation, exécution, persistance nécessaire, surfaces de
configuration/lecture/commande, documentation, traductions et tests. Les estimations
ci-dessous sont des jours de développement, hors qualification physique et revue.

| Lot | Livrable | Effort | Prérequis |
|---|---|---|---|
| H1 | Minuteur durable : démarrer, annuler, restant, expiration et reprise | 3–5 j | Aucun |
| H2 | Compteur : incrément atomique et remise à zéro durables | 1–3 j | Aucun |
| H3 | Aides date, heure et date-heure validées | 1–2 j | Aucun |
| H4 | Bouton : occurrence distincte par appui et déclencheur de graphe | 2–3 j | Aucun |
| H5 | Planning hebdomadaire éditable, versionné et validé | 2–4 j | Aucun |
| S1 | Scène d'état voulu, confirmation et concurrence bornée | 3–5 j | Aucun |
| C1 | Points calculés : min, max, moyenne avec fraîcheur | 2–4 j | Aucun |
| C2 | Compteur périodique : cycle, reset, correction et tarif | 3–5 j | C1 |
| C3 | Temps passé dans un état avec couverture connue | 2–4 j | C1 |
| C4 | Estimation par profils des seuls modèles requis | 2–5 j | Aucun |
| R1 | Gabarits utiles traduits en calculs ou graphes, brouillons | 2–5 j | H1–H5, C1–C4 |
| R2 | Scripts utiles traduits en graphes, brouillons | 2–3 j | H1–H5, S1, R1 |

Les prérequis de reprise sont conservateurs : ils évitent de lancer une conversion
avant que ses primitives existent. Ils pourront être réduits, preuves à l'appui, lors
du tri privé des usages. Aucun lot n'attend le chantier de stockage historique.

### H1 — Minuteur

Définir les états inactif, actif, annulé et terminé, les commandes de démarrage et
d'annulation, et le restant en secondes, borné à zéro. Redémarrer un minuteur remplace
sa génération ; annuler invalide l'ancienne expiration. Restaurer une échéance passée
termine une fois la génération, avec une occurrence identifiable, sans rafale de
rattrapage. Le protocole de livraison durable au moteur doit être établi dans ce lot.

Preuves : limites de durée, annulation à l'échéance, démarrages concurrents, coupure
avant/après expiration et consommation, plusieurs redémarrages après échéance, échec
d'écriture et retard du bus. Aucun graphe en brouillon ne reçoit un droit d'exécution.

### H2 — Compteur

Un incrément est une opération sérialisée par compteur, jamais une lecture puis une
affectation côté client. Définir la valeur initiale, le pas entier, les bornes et le
refus de dépassement ; la remise à zéro revient à la valeur initiale définie. Distinguer
la répétition volontaire d'un incrément du rejeu d'une même requête identifiée.

Preuves : incréments simultanés sans perte, ordre incrément/reset, overflow, bornes,
rejet sans mutation, état restauré, échec d'écriture et requête répétée après reconnexion.

### H3 — Date et heure

Types explicites pour date seule, heure seule et date-heure. Valider calendrier et
format ; refuser les dates impossibles. Définir comment une date-heure locale ambiguë
ou inexistante est rejetée ou désambiguïsée, et restituer le fuseau. Une simple aide
de saisie ne déclenche pas à elle seule un automatisme.

Preuves : année bissextile, changement de jour, heure d'été/hiver, sérialisation et
restauration, configuration antérieure toujours lisible, erreurs localisées.

### H4 — Bouton

Chaque commande d'appui produit une occurrence distincte, y compris deux appuis de
même contenu dans la même milliseconde. Fournir un déclencheur d'occurrence qui ne
repasse pas par la déduplication des états ; l'initialisation d'un pilote ou la
restauration de son dernier état n'est jamais un appui. Définir explicitement la
politique de coupure, de livraison et de déduplication d'une requête rejouée.

Preuves : deux appuis identiques déclenchent deux fois un graphe validé, aucun au
redémarrage, aucun en brouillon, garde respectée, perte du bus traitée sans inventer
une occurrence et compteur de séquence sans collision.

### H5 — Planning

Créneaux hebdomadaires dans le fuseau de configuration ; jours 1 à 7 et intervalles
semi-ouverts `[début, fin)`. Découper explicitement un créneau traversant minuit ;
refuser les chevauchements. Édition avec contrôle de version : une écriture périmée
renvoie un conflit. Une modification par agent reste un brouillon et n'affecte pas
les graphes validés avant validation humaine de leur nouvelle dépendance.

Preuves : dimanche/lundi, minuit, limites et chevauchements, heure sautée/doublée,
édition concurrente, restauration de la bonne version et transition sans doublon.

### S1 — Scène

La scène décrit des valeurs cibles typées, pas des bascules. Prévalider toutes les
cibles, refuser les doublons contradictoires et montrer la portée réelle à l'humain.
Exécuter avec une concurrence plafonnée et des échéances, en conservant l'ordre pour
des commandes visant le même appareil. Rendre par cible : retenue, confirmée, échouée
ou confirmation expirée. Un acquittement de pilote ne prouve pas toujours l'état voulu.

Preuves : cible déjà conforme, cible absente ou hors ligne, garde sur un membre,
confirmation ancienne, commande concurrente extérieure, annulation, panne partielle
et reprise sans rejouer une commande physique. Pas de rollback physique automatique.

### C1 — Min, max et moyenne

Créer une définition déclarative bornée avec sources numériques compatibles, unité,
durée de fraîcheur et publication en lecture seule. Exclure absences, valeurs nulles,
non finies, périmées et sources hors ligne ; une liste vide produit indisponible,
jamais zéro. Une expiration de fraîcheur recalcule même sans nouvel événement.
Garder l'horodatage des données sources lors d'une restauration.

Preuves : moyenne sur les seules sources valides, unité incompatible, échéance exacte
de fraîcheur, disparition/retour d'une source, cycle de dépendances, propagation
déterministe et limites de coût. Ce lot fournit le socle de publication utilisé par C2/C3.

### C2 — Compteurs périodiques

Définir les cycles calendaires, leur fuseau et les frontières, la source cumulative
ou delta, les resets de source, les corrections signées explicites et la ventilation
par tarif. Réutiliser le suivi de compteur énergétique là où son contrat convient ;
ne pas confondre une correction avec une consommation nouvelle ou un reset.
Conserver la dernière lecture consommée, le cycle, le tarif et les corrections durables.

Preuves : changement de cycle et tarif, baisse de source, lecture dupliquée ou en
retard, correction, trou de disponibilité, jours de 23/25 heures, redémarrages autour
de la frontière et absence de double comptage. Pas d'import de l'historique dans ce lot.

### C3 — Temps dans un état

Accumuler sur des intervalles connus et bornés, avec instant d'entrée, durée acquise
et couverture. Un état absent, périmé ou hors ligne termine la couverture connue ;
une période d'arrêt ne doit pas devenir du temps observé. Reconstituer la durée sans
compter deux fois l'intervalle ouvert lors d'un redémarrage.

Preuves : événements égaux ou désordonnés, changement à la frontière, panne et reprise,
trou de télémétrie, horloge reculée et écriture échouée. La durée et les périodes
inconnues restent distinguables pour l'utilisateur.

### C4 — Profils d'estimation

Établir hors dépôt la correspondance des entités utiles et de leurs modèles ; seules
les courbes ou règles publiques de modèles effectivement requis entrent au catalogue.
Vérifier les profils déjà présents avant tout ajout. Conserver source publique,
version et licence des données ; aucune récupération dynamique ni estimation LLM.
Un modèle inconnu reste non couvert, sans profil voisin choisi implicitement.

Preuves : veille, extinction, luminosité, mode blanc/couleur et entrée manquante ;
une absence de télémétrie n'est pas à elle seule une mesure de zéro watt. Marquage
explicite « estimation », unités correctes et absence d'addition aux totaux mesurés.

### R1 et R2 — Reprise utile en brouillons

Trier chaque source privée : utile et représentable, dépendance manquante, service
externe à conserver ou décision humaine nécessaire. Le relevé exhaustif et la
correspondance source/version/empreinte/cible restent dans un espace privé inscriptible
distinct de la capture en lecture seule ; rien n'est écrit dans cette capture.

Traduire les gabarits vers des expressions déclaratives bornées ou des graphes : pas
d'interpréteur Jinja général, `eval`, shell ou appel distant arbitraire à l'exécution.
Traduire les scripts en conservant ordre, attentes, annulations, conditions, modes
et effets indirects. Une logique non représentable est signalée et reste chez HA.

Preuves : fixtures synthétiques publiques, comparaison privée sur entrées identiques,
import répété sans doublon, graphe modifié redevenu brouillon, dépendance manquante
visible. Aucun original privé ne devient fixture publique, même simplement renommé.
La qualification réelle et la bascule ont lieu seulement après validation humaine :
désactiver l'usage HA, vérifier son arrêt, puis autoriser sa version Moli. Le retour
arrière éteint et annule Moli avant de réactiver HA. Conserver la preuve du propriétaire
unique et du résultat, sans inclure de données privées dans le dépôt.

## Validation d'une livraison

Chaque sous-ticket doit établir ses tests de contrat avant son implémentation, puis
livrer un commit relisible sur sa branche. Le garde-fou reste `sh scripts/check.sh`
dans l'image de développement, sans modifier les sources pendant son exécution.
Si l'interface change : `cd web && npm ci && npm run build`, puis
`node scripts/i18n-check.mjs` à la racine. Un contrôle ciblé ne remplace pas le garde-fou.

La revue vérifie aussi les délais et les plafonds, la reprise après coupure, le retard
du bus, l'invalidation de la version humaine, la confidentialité et le budget de
performance. Elle distingue livraison des primitives, conversion privée et autorisation
d'exécuter : aucune de ces étapes ne vaut automatiquement pour les suivantes.
