# Services de la famille : Pronote et Qustodio

> Cadrage du 18 octobre 2026. Le périmètre est choisi par le propriétaire ; les
> contrats ci-dessous restent à implémenter et à relire dans leurs sous-lots.
> Aucun connecteur, paquet de catalogue ni nouvelle route n'est livré ici.
> L'arbitrage [A5](../decisions/a-trancher.md#a5--données-privées-et-connecteurs-de-la-famille)
> reste ouvert et bloque les connecteurs. État transversal : [synthèse V3](../synthese.md).

Le contenu est celui du 18 octobre. Sa reprise dans la V3, le 22 décembre 2026, n'a mis à jour
que les chemins du dépôt, les commandes et la règle de travail ; ce qui a changé depuis est
listé dans les [écarts constatés](#écarts-constatés-à-la-reprise).

## Périmètre retenu

| Service | Première version | Limites |
|---|---|---|
| Pronote | emploi du temps et devoirs à venir, en lecture seule | Moli seul, sans Python ni compagnon ; réutiliser un client Rust existant après qualification |
| Qustodio | temps utilisé/restant, protection active, pause/reprise Internet | profils sélectionnés, toute commande via le hub et la garde |

Courses, suivi des piles, WhatsApp et présence avancée iCloud3 restent externes.
Ce choix n'autorise aucun envoi à un tiers. Les notes scolaires, la vie scolaire,
la messagerie et les pièces jointes ne font pas partie du raccordement Pronote.
Qustodio ne reprend ni GPS, ni détail des applications ou sites, ni bonus de temps,
ni modification de routine.

Le chantier est indépendant du stockage : pas de migration, de nouveau schéma
d'historique ni d'archive scolaire. HA conserve chaque usage jusqu'à son acceptation
humaine ; une seule autorité l'exécute après la bascule. Le choix des fonctions ne
vaut pas qualification sur un compte réel : celle-ci attend le jalon humain H1.

## Sous-lots et dépendances

| Lot | Livrable | Préalable |
|---|---|---|
| F0 | frontières de confidentialité et accès humain local | contrat relu avant implémentation |
| F1 | client Pronote réutilisé, adaptateur natif et vue privée | F0 ; client admissible, sans runtime supplémentaire |
| F2 | client cloud Qustodio, vue privée et pause/reprise gardées | F0 ; authentification autorisée |
| F3 | qualification accompagnée et décision de bascule par usage | H1 et livraison/revue de F0, F1 et F2 |

Les quatre sous-tickets sont liés au ticket de cadrage. F1 et F2 ne doivent pas
attendre H1 pour leurs tests de contrat hors ligne. F3 ne se termine pas sur la
seule réussite de ces tests. Un lot bloqué reste explicitement non livré ; le
cadrage ne doit pas être présenté comme une intégration fonctionnelle.

## F0 : les données privées ne sont pas des états ordinaires

Le hub courant conserve les états et les diffuse sur son bus ; SSE, historique et
assistant en sont des consommateurs. `PointSpec` ne porte pas de politique de
confidentialité. L'assistant exclut certaines clés de localisation/Wi-Fi dans
`house::PRIVATE_POINTS`, ce qui ne protège pas de futurs contenus scolaires.
Les lectures ordinaires n'exigent pas toutes une session humaine : voir
[api.md](api.md#1-principes). Une pièce protégée et une garde d'écriture ne sont
donc pas une autorisation de lecture des données d'un enfant.

La cible proposée est une surface familiale dédiée, avec cache local borné en
mémoire, accessible uniquement à une session humaine autorisée. Les contenus et
métadonnées privés ne passent pas par les projections générales du hub. F0 doit
définir et tester les cibles de commandes privées du hub, leurs projections et
leurs approbations avant qu'un connecteur puisse les enregistrer. Il ne suffit pas
de masquer une carte dans le navigateur ou de cacher seulement une valeur.

Le contrat à tenir :

- refuser par défaut la lecture aux invités, à l'assistant/LLM, aux outils MCP et
  CLI ordinaires, au SSE général, à l'historique, à la génération d'automatismes,
  à la recherche, aux notifications et aux exports/diagnostics génériques ;
- appliquer cette séparation aux identités, noms, descriptions, libellés, erreurs,
  approbations et journaux, pas seulement aux contenus ; le point de commande
  interne doit conserver une identité stable sans la publier dans un inventaire ;
- conserver une lecture locale explicite pour l'humain authentifié ; un simple
  en-tête `ui`, une adresse LAN ou la garde `Host` ne suffit pas ; documenter les
  limites d'un PIN partagé, sans prétendre fournir des droits distincts par parent ;
- ne persister aucun contenu familial dans `state.json`, les étiquettes,
  l'historique, les archives ou les sauvegardes ordinaires ; relire les contenus
  après redémarrage ; si une persistance devient nécessaire, son chiffrement,
  sa rétention et sa restauration demandent un contrat distinct ;
- rendre l'indisponibilité et la fraîcheur explicites ; un cache expiré ou une
  réponse partielle ne signifie jamais zéro devoir, zéro minute ou protection
  active ; retirer les données dès désélection, suppression ou arrêt de l'instance ;
- journaliser l'opération et son résultat sous forme générique, sans contenu
  scolaire, profil nominatif, identifiant distant, réponse brute ou jeton.

Les nouvelles routes resteront dans le routeur Moli, avec contrôle de session,
réponses `no-store`, corps et débit bornés, et spécification OpenAPI. Aucun chemin
de route n'est annoncé comme disponible par ce cadrage. Une route familiale de
commande doit utiliser `hub.command`, avec l'origine établie par le serveur ;
elle ne peut pas appeler le client cloud directement.

## F1 : réutiliser Pronote sans compagnon

La piste Python Pronotepy est écartée de l'exécution. Aucun autre interpréteur,
service Node, navigateur automatisé ou pont HA ne la remplace implicitement.
Les sources publiques suivantes ont été examinées sans compte scolaire :

| Candidat figé | Ce qui est établi | Ce qui empêche une adoption directe |
|---|---|---|
| `libellule` 0.1.4, révision `70f204eaab85b48a246f2d82a8a8aa2f7229ef09` | client Rust, authentification, `timetable` et `homework` ; Rust minimal déclaré 1.95 | GPL-3.0-or-later ; transport et parseurs à adapter aux bornes de Moli |
| `pronote` 0.0.0-alpha.2, révision `da18b55728583f830e036ec8bac5069e74ef89c3` | bibliothèque Rust de sélection/recherche d'instances | la version publiée ne livre pas le client authentifié ni les deux lectures ; GPL-3.0-or-later et TLS natif |

Dans la version publiée de `libellule` étudiée, le client HTTP est construit en
interne ; les corps sont collectés avec `text()` sans plafond explicite et une
réponse JSON de session est décodée avec `unwrap()`. `Session` dérive aussi `Debug`
avec ses champs de clé et de session. Le délai HTTP existant ne borne ni le corps
ni les contenus affichables. Un simple adaptateur autour de l'API publique ne
corrige pas ces frontières avant allocation ou décodage.

Ces observations portent sur les versions figées, pas sur toutes les versions
futures. La branche amont peut avoir changé. Aucune dépendance n'est ajoutée ici.
Moli déclare Apache-2.0 ; l'adoption d'un candidat GPL demande une décision explicite
sur les conditions de distribution avant toute incorporation. Ce document ne
change pas la licence du projet. Une absence de candidat admissible laisse F1 en
attente ; elle n'autorise ni réécriture du protocole ni retour à Python.

Le lot doit prouver, avec un transport simulé et sans élève réel :

- authentification compatible avec le mode choisi par l'humain, sélection explicite
  d'une identité scolaire stable, aucune publication automatique de tous les élèves ;
- destination scolaire fournie par l'humain, jamais par l'agent ; HTTPS vérifié,
  aucun suivi libre d'URL ou redirection, aucun téléchargement de pièce jointe ;
- seules les dates, matières, horaires/annulations et consignes de devoirs retenues
  sont transformées en texte simple échappé ; aucun appel de modification, y compris
  « devoir fait », ni récupération opportuniste des notes ou messages ;
- refus sûr d'une connexion, d'un ENT ou d'un challenge non supporté ; pas d'essai
  automatique d'autres destinations ni de boucle de connexion ;
- client sans panic sur réponse hostile, bornes avant collecte/décodage, absence
  de secrets en `Debug`, et compilation statique musl sur la cible de Moli.

Les identifiants/jetons sont saisis par l'humain dans le coffre. Ni les arguments
de processus, ni le TOML, ni les fixtures ne portent leur valeur. La procédure
d'onboarding doit préciser le mode effectivement supporté plutôt que promettre
que tous les ENT ou comptes parentaux fonctionnent.

## F2 : Qustodio, lectures minimales et pause/reprise

Source de protocole étudiée : le client de
[`home-assistant-qustodio`](https://github.com/matt-richardson/home-assistant-qustodio/tree/f621a1fc1fc1bca6980618aa8dddb73fef1b8d30),
révision `f621a1fc1fc1bca6980618aa8dddb73fef1b8d30`, sous MIT. Il utilise une API
cloud rétroconçue ; ce n'est pas un engagement de compatibilité du fournisseur.
Le code embarque des identifiants d'application : ils ne sont pas repris. F2 doit
établir un mode d'authentification autorisé, fournir ses secrets par le coffre et
préserver les mentions de licence pour les éléments effectivement réutilisés.
Sans ce prérequis, l'usage reste externe ; aucun repli silencieux.

La session et les écritures justifient une crate native `moli-qustodio`, avec le
transport HTTPS borné de Moli. Seuls les profils sélectionnés par l'humain sont
lus/commandables. Le temps consommé, le quota de base, le bonus déjà existant chez
le fournisseur et le temps restant effectif doivent rester distincts ; lire un
bonus nécessaire au calcul ne donne pas le droit de le modifier. Préciser les
unités, le fuseau et la journée de référence. Les métadonnées restent dans F0.

Le contrat de commande proposé :

- pause pour une durée entière bornée ; reprise d'une pause active sur **un seul**
  profil sélectionné ; aucun ciblage libre ni commande groupée implicite ;
- activation humaine explicite des écritures, désactivées par défaut ; absence de
  capacité prouvée = absence de commande, pas une route approximative ;
- points de commande avec sémantique `Control` et passage exclusif par le hub ;
  pour `api`, `mcp`, `cli`, `assistant` et `household`, la commande est retenue pour
  un humain même en pièce neutre ; `Ui` authentifié et les origines de confiance
  suivent les règles du cœur, sans promotion d'origine dans l'adaptateur ;
- conserver l'instance, le profil, le type et l'identité de restriction associés
  à la commande/approbation ; désélection ou changement de cible invalide la demande ;
- reprise limitée à la restriction de pause prouvée sur ce profil ; si plusieurs
  restrictions ou une réponse partielle rendent le résultat ambigu, refuser ;
  ne pas supprimer des règles, routines, bonus ou restrictions d'un autre profil ;
- ne jamais remplacer le document complet des règles pour simuler pause/reprise ;
  la source consultée utilise les restrictions calendaires v2, à confirmer par
  fixtures ; ne pas accepter une URL ou un corps de règle libre de l'appelant ;
- FIFO, un seul envoi en vol, file bornée ; échéance absolue du hub propagée jusqu'à
  l'émission, vérifiée après toute attente ; annulation avant émission = aucun envoi ;
- aucune répétition de POST/DELETE après timeout, 401, 429 ou reconnexion ; après
  émission, conserver le résultat ou « inconnu » et relire l'état sans répéter
  l'action ; un acquittement HTTP ne suffit pas à déclarer le nouvel état confirmé.

La source amont sélectionne la restriction active la plus récente et peut inclure
un corps distant dans ses exceptions. Ces comportements ne constituent pas une
preuve de reprise non ambiguë ou d'erreur publiable dans Moli. Les fixtures doivent
couvrir plusieurs pauses, disparition de restriction et réponses d'erreur hostiles.

## Bornes proposées pour F1 et F2

Ces nombres sont des plafonds à implémenter et tester, pas des limites déjà
garanties par les clients étudiés. Tout dépassement invalide le relevé entier,
sans troncature interprétée comme suppression d'un devoir ou déconnexion.

| Ressource | Proposition de première version |
|---|---|
| Sélection | au plus 8 élèves ou profils par instance ; vide par défaut |
| Corps distant | 1 Mio avant décodage ; plafond aussi après décompression |
| Contenu scolaire | fenêtre de 14 jours ; 256 cours et 128 devoirs par instance ; texte 2 Kio par champ |
| Cache privé | 2 Mio au plus par instance, remplacé atomiquement après un relevé complet |
| Réseau | cycle de lecture 30 s au plus, 32 échanges au plus, authentification et pagination comprises |
| Actualisation | Pronote 15 min, Qustodio 5 min ; aucun rattrapage après une pause |
| Fraîcheur | expiration Pronote 30 min, Qustodio 15 min après le dernier relevé complet réussi |
| Commandes Qustodio | pause de 1 à 1 440 min ; 4 commandes en attente au plus, un envoi en vol ; échéance du hub conservée |

Les jetons restent locaux, ne deviennent pas des points et ne sont jamais formatés
dans une erreur. Rotation par génération et renouvellement unique concurrent ;
authentification refusée/challenge = attente d'un humain. Backoff et `Retry-After`
plafonnés, aucun rejeu d'écriture. Aucune tâche ni minuterie sans instance active ;
arrêt annulable et vidage des files conformément au [contrat des pilotes](pilotes.md).
Le cache et les clients doivent tenir les [budgets de Moli](../tests/budget-performance.md).

## Livraison et preuves

F1 et F2 livrent chacun un paquet `plugins/<id>/` complet : manifeste,
crate native réelle, fixtures anonymisées/synthétiques, `onboarding.md`,
`README.md` distinguant repris, deviné et restant, `SOURCES.md` et son entrée dans
`plugins/sources.json`. Ne pas créer de paquet provisoire
pointant vers une crate absente. `KINDS`, `build_driver`, membres du workspace et
listes documentaires restent alphabétiques. Les textes d'interface et messages
sont écrits en fr/en dès leur ajout.

Avant compte réel : tests de contrat hors ligne des transports, sélection, bornes,
authentification, fraîcheur et arrêt. F0 vérifie avec des marqueurs fictifs qu'aucun
contenu ni identifiant privé n'atteint les sorties générales, même en rattrapage
SSE, sur erreur ou après redémarrage. F2 prouve avec le vrai hub que `202` n'émet
rien, qu'une approbation ne change pas de cible et qu'une commande annulée/expirée
n'est pas envoyée. Vérifier aussi file pleine, réponse perdue et absence de rejeu.

Chaque sous-lot passe `sh scripts/check.sh`, qui comprend `moli-os catalogue check
plugins`, et `python3 scripts/check-layout.py` ; si le web change : `npm --prefix
clients/web ci`, `npm --prefix clients/web run build`, puis `node scripts/i18n-check.mjs`,
depuis la racine. Le diff du lot est relu par un autre agent avant la clôture du ticket,
jamais par son auteur. Aucun test live du client amont ni interrogation d'un service de
démo n'est nécessaire pour une preuve de contrat.

Après H1, F3 compare les seules données retenues avec le propriétaire. Toute
commande réelle exige un scénario accepté, une cible neutre, l'humain présent et
le rétablissement de l'état initial ; jamais de pièce protégée. Sans cible neutre,
la commande reste non qualifiée. Le compte rendu réel, les correspondances
d'identités et les accords de bascule restent privés, hors dépôt.

## Écarts constatés à la reprise

Au 22 décembre 2026, trois points du dépôt ont avancé sans ce cadrage. Ils sont à reprendre
dans F0 et n'autorisent rien de plus.

- **Lecteurs.** F0 raisonne avec un PIN partagé. Les
  [droits retenus depuis](../architecture/ordres-droits.md#22-les-choix) donnent à chacun une
  session personnelle, et un profil nominatif à chaque enfant : le contrat de lecture doit
  s'appuyer sur la personne, pas sur l'écran.
- **MQTT.** [Ce qui reste hors MQTT](../architecture/mqtt-modules.md#16-ce-qui-reste-hors-mqtt)
  laisse encore passer un événement « nouveau devoir » et une note chiffrée, alors que F0
  interdit de publier ces métadonnées et que les notes sont hors périmètre. Le
  [chemin de compatibilité V7](pilotes.md#chemin-mqtt-de-compatibilité-v7) est aussi
  postérieur au cadrage. À trancher avec A5, avant F1.
- **Commandes privées.** L'audit ne masque aujourd'hui que les points `sign_in`
  (`engine/moli-core/src/privacy.rs`) : les commandes Qustodio n'ont pas encore la protection
  que F0 exige avant F2.

## Sources publiques figées

- [`libellule` 0.1.4 : API](https://docs.rs/libellule/0.1.4/libellule/struct.Client.html),
  [sources publiées](https://docs.rs/crate/libellule/0.1.4/source/),
  [manifeste](https://docs.rs/crate/libellule/0.1.4/source/Cargo.toml).
- [`pronote` 0.0.0-alpha.2 : sources et manifeste](https://docs.rs/crate/pronote/0.0.0-alpha.2/source/).
- Qustodio : [commandes](https://github.com/matt-richardson/home-assistant-qustodio/blob/f621a1fc1fc1bca6980618aa8dddb73fef1b8d30/custom_components/qustodio/services.py),
  [restrictions](https://github.com/matt-richardson/home-assistant-qustodio/blob/f621a1fc1fc1bca6980618aa8dddb73fef1b8d30/custom_components/qustodio/qustodioapi_routines.py),
  [client](https://github.com/matt-richardson/home-assistant-qustodio/blob/f621a1fc1fc1bca6980618aa8dddb73fef1b8d30/custom_components/qustodio/qustodioapi.py),
  [licence](https://github.com/matt-richardson/home-assistant-qustodio/blob/f621a1fc1fc1bca6980618aa8dddb73fef1b8d30/LICENSE).

Les inventaires, captures, destinations et configurations privées ne sont pas
repris ici. L'étude publique ne prouve ni compatibilité avec un compte particulier,
ni qualification de l'authentification ou de la commande réelle.
