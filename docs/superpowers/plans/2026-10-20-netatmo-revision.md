# Netatmo : corrections de revue et prérequis du coffre

Préparation sur le candidat `074a1cb`, parent `34b03b2`.
Les corrections locales et les régressions ci-dessous ne sont pas encore exécutées.
Les anciens contrôles R9/R4 restent des preuves historiques du candidat initial.
NET-002 est un prérequis à l'approbation OAuth ; sa proposition ne vaut pas autorisation
d'éditer les services partagés. Aucune fusion, publication ou qualification matérielle.

## Delta local préparé

| Constat | Correction | Régressions préparées |
|---|---|---|
| NET-001 : appelant abandonné pendant DNS/TCP/TLS | `web_once_guarded` vérifie une permission synchrone après connexion et handshake HTTP, immédiatement avant `send_request`. La signature existante de `web_once` est conservée. La permission de l'échange OAuth consulte la fermeture du canal et son échéance ; seul un échec avant envoi peut devenir `Expired`. | Connexion suspendue, puis abandon ou expiration : aucun octet POST ; témoin vivant : un POST. Même matrice via l'acteur, puis abandon après POST : acquisition et sauvegarde continuent, sans rejeu. |
| NET-003 : expiration bloquée pendant la sauvegarde | La même future de sauvegarde reste épinglée pendant un `select` avec la prochaine expiration observée. Aucun rédacteur ni tâche de sauvegarde n'est détaché ; activation après son seul résultat réussi. | Dernier relevé à t300, refresh à t360, `SaveGate` retenu : à t601, valeur `Null` et module hors ligne avant libération ; aucune nouvelle lecture avant libération, puis reprise. |
| NET-004 : différence entre origine configurée et navigateur | Pilote et endpoint API utilisent `Config::origin` : DNS minuscule, IP normalisée, port par défaut retiré. Le contrôle JS conserve son égalité stricte du callback, avec le chemin et l'instance exacts. | HTTPS :443, hôte majuscule, port explicite non standard, HTTP loopback :80 et IPv6 ; origine différente, userinfo, chemin modifié, query et fragment toujours refusés. L'API URL native est un oracle dans les tests web préparés. |

Le seam fournisseur de test reçoit maintenant la même permission que le transport.
Le transport utilise une connexion suspendable dans ses tests pour observer les octets
HTTP sur un flux duplex ; aucune connexion fournisseur n'est nécessaire.
`moli-net` déclare `test-util` uniquement comme dépendance de développement Tokio.

**DriverCtx : aucun changement proposé.** `store_secret(&self, ...)` et
`Observed::expire(..., &DriverCtx, ...)` permettent déjà la concurrence nécessaire
entre sauvegarde et expiration. Pendant cette phase, les commandes/contrôles restent
dans leurs files bornées ; ce delta ne promet pas leur traitement pendant une sauvegarde.

La normalisation du callback doit aussi être utilisée pour l'enregistrement chez Netatmo ;
l'onboarding le précise. Aucun chemin REST, statut HTTP ou format de jeton n'est ajouté.

### Complément NET-004a / NET-004b

Les rapports indépendants `0b3d9b08` et `021ee63f` sont lus intégralement.
NET-001/003 sont favorables par lecture seule ; aucune exécution ou approbation acquise.
Deux corrections locales complètent NET-004 :

- L'API refuse `#` dans l'en-tête Origin **brut**, avant `Uri::parse`, qui tronque
  cette partie. L'assertion existante sur `https://example.com/#fragment` est conservée ;
  chaque origine de la matrice ajoute les variantes `#fragment`, `/#fragment` et `/#`.
- Les segments `[0,0,0,0,0,ffff,haut,bas]` d'une IPv6 mapped sont écrits en hexadécimal
  minuscule sous crochets, sans convertir l'hôte en IPv4. Les entrées
  `https://[::ffff:192.0.2.1]:443` et `https://[::FFFF:C000:0201]` donnent
  `https://[::ffff:c000:201]` dans les matrices config/API/web préparées.
  Le callback vers `https://192.0.2.1` est explicitement refusé.

Ces modifications ne changent ni NET-001/003 ni le helper JS produit.
Références lues : [troncature dans http 1.5.0](https://raw.githubusercontent.com/hyperium/http/v1.5.0/src/uri/path.rs),
[Display IPv6 Rust 1.99.1](https://raw.githubusercontent.com/rust-lang/rust/1.99.1/library/core/src/net/ip_addr.rs)
et [sérialiseur IPv6 WHATWG](https://url.spec.whatwg.org/#concept-ipv6-serializer).
Toutes ces assertions restent non exécutées.

## NET-002 : chemin actuel et portée

Chemin exact : `actor::persist` → `DriverCtx::store_secret`
(`crates/moli-runtime/src/driver.rs`) → `Hub::store_secret`
(`hub.rs`) → `SecretStore::set` → `SecretStore::commit`
(`secrets.rs`) → `labels::write_atomic` (`labels.rs`).
Ce dernier écrit puis renomme, sans synchronisation du fichier ni du répertoire.

Le magasin chiffre un unique document `MOLISEC1` et n'actualise ses valeurs en mémoire
qu'après l'écriture. Cela garantit certaines propriétés d'atomicité mais ne démontre pas
la durabilité après panne hôte : `sync_all` vise contenu et métadonnées du fichier,
et Linux exige aussi la synchronisation du répertoire pour son entrée.
Références : [Rust File::sync_all](https://doc.rust-lang.org/std/fs/struct.File.html#method.sync_all)
et [Linux fsync(2)](https://man7.org/linux/man-pages/man2/fsync.2.html).

| Option à relire avant édition | Fichiers / appelants | Coût et portée |
|---|---|---|
| A — chemin durable réservé au coffre, retenu pour préparer une proposition au propriétaire | Mutations publiques et DriverCtx inchangés ; propriétaire, admission et arrêt du coffre à ajouter explicitement dans runtime et moli-os selon A1 ci-dessous. | Synchronisations seulement aux écritures/suppressions de secrets. Les autres fichiers conservent leur contrat actuel. Nouveau cycle de vie soumis à décision, aucune édition autorisée. |
| B — rendre `labels::write_atomic` durable partout | `labels.rs`, `secrets.rs`, `addresses.rs`, `state_cache.rs`, tests et docs des quatre usages. | Synchronisations supplémentaires aux sauvegardes périodiques d'états, d'adresses et d'étiquettes ; budget disque/latence plus large, coordination avec les travaux récents du runtime. |

Les appelants du coffre concernés par A sont les pilotes Alexa, Bambu, ESPHome, Hue,
Netatmo, Overkiz, Philips, Reolink, Sonos, ainsi que les paramètres de l'assistant,
l'API d'intégrations, les secrets internes du hub et les outils CLI
`set_secret`/`forget_secret`. La nouvelle erreur de synchronisation doit leur être
rendue ; aucune réussite ne doit être fabriquée. Les certificats épinglés et
appariements peuvent donc être refusés si le disque ne tient pas la garantie.

Le main récent possède aussi `private_files::replace` pour réparer des fichiers publics
au démarrage. Il synchronise fichier et parent, mais son temporaire et ses permissions
ne constituent pas un contrat de coffre et son exécution synchrone ne doit pas bloquer
l'acteur Netatmo. Aucun branchement implicite sur ce helper n'est proposé.

## Transaction durable proposée pour A

1. Sérialiser toute la transaction dans le coffre, de la relecture du document actuel
   jusqu'à sa synchronisation et sa publication en mémoire. Conserver la clé, le format,
   le nom du coffre et l'espace de noms existants.
2. Résoudre le parent (chemin relatif simple : répertoire courant). Si des répertoires
   doivent être créés, assurer aussi la persistance de chaque nouvelle entrée de répertoire
   dans son parent ; ne pas confondre `create_dir_all` réussi et répertoire durable.
3. Créer exclusivement un temporaire privé dans le même répertoire et sur le même
   système de fichiers. Poser les permissions privées avant d'écrire, et propager leur
   échec ; le `set_owner_only` best effort actuel après renommage ne suffit pas.
   Aucun contenu en clair, marqueur de reprise ni second coffre.
4. Écrire entièrement le document chiffré, puis synchroniser le fichier temporaire
   (contenu et métadonnées), en attendant chaque résultat.
5. Remplacer atomiquement le coffre par renommage, puis synchroniser le répertoire
   parent. Aucune mise à jour des valeurs partagées ni réponse réussie avant cette fin.
6. Publier la nouvelle carte de secrets en mémoire seulement après toutes ces étapes.
   Les résultats remontent sans perte par `io::Result` jusqu'au pilote ; celui-ci
   transforme l'échec en `Error::Storage`, invalide ses mesures et attend l'humain.
   Le callback ne devient 200 et le nouveau couple ne s'active qu'après réussite.

Avant remplacement, un échec laisse le coffre précédent comme autorité ; le nettoyage
du temporaire ne masque jamais l'erreur principale. Après remplacement mais avant
confirmation de synchronisation du parent, la conservation est **incertaine** : rendre
une erreur, ne pas réinstaller l'ancien couple en mémoire ou sur disque, ne pas rejouer
une rotation Netatmo et ne pas promettre que l'ancien jeton fonctionne encore.

**Annulation :** le contrat concret A1 ci-dessous remplace le cadrage initial.
Avant admission, aucun effet. Après admission, le coffre possède le travail jusqu'à
sa collecte ; la disparition du demandeur ne libère ni propriété ni verrou.

Coût attendu, à mesurer : une écriture chiffrée du coffre complet, une synchronisation
fichier et une synchronisation de répertoire par mutation, plus celles des répertoires
créés. Une seule opération de stockage en vol ; aucune minuterie ni interrogation
supplémentaire en période inactive. Une synchronisation peut être lente ou échouer :
aucune latence maximale n'est annoncée sans mesure. Une plateforme/système de fichiers
qui ne fournit pas ces garanties doit échouer explicitement ; pas de repli silencieux.

## A1 : propriétaire, admission et arrêt proposés au propriétaire

Ce contrat est une **proposition de nouveau cycle de vie**, sans code partagé préparé.
Il conserve les commandes CLI `set`/`forget` pendant le fonctionnement du serveur,
à condition que tous les écrivains utilisent le nouveau protocole.

### Propriétaire stable et collecte

`SecretStore`, détenu par `Hub::Inner`, possède un `VaultOwner` et son unique
`std::thread::JoinHandle`. Le thread reçoit un contexte possédé (clé, chemin,
cache partagé et réception de travaux), jamais une référence à DriverCtx ni la future
du demandeur. Il exécute des transactions synchrones complètes ; il n'utilise pas
de tâches Tokio détachées. Le handle reste dans le propriétaire jusqu'au `join`.
Un propriétaire temporaire de construction possède déjà le handle pendant l'initialisation ;
un échec d'ouverture ferme son admission et joint son thread avant de rendre l'erreur.

L'initialisation elle-même est le travail enregistré numéro zéro, avant ouverture de
répertoire, lockfile, lecture ou écriture du coffre. `SecretStore::open` reste synchrone :
il attend ce résultat initial. Cela peut attendre un verrou externe ; aucune borne de
démarrage disque n'est promise. Le comportement actuel de `Hub::new` reste conservé :
un coffre illisible devient indisponible, sans faire tomber toute la maison.

L'état du propriétaire contient `Starting / Open / Closing / Closed / Failed`,
les identifiants de travaux et leurs stades sans données sensibles. Propositions de bornes :
une transaction en cours et quatre en file, cinq enregistrements au maximum.
Sous le même verrou d'admission : vérifier `Open`, réserver à la fois une case
d'enregistrement et une des quatre places de file (compteur partagé avec le worker),
enregistrer l'identifiant et le destinataire, copier la requête puis l'insérer dans
une `sync_channel(4)` par `try_send`. Un échec d'insertion annule les réservations.
Le thread ne commence les E/S qu'après cet enregistrement.
Pas de file de futures attendant une place ; saturation = `io::ErrorKind::WouldBlock`
avant copie de la valeur et avant E/S, fermeture = `BrokenPipe`.

Une place de file ne suffit pas à borner les octets. Proposition **à approuver
explicitement** : nom complet ≤ 256 octets, valeur ≤ 64 Kio avant allocation possédée.
La CLI actuelle lit stdin sans limite ; borner sa lecture à 64 Kio + 1 puis refuser
le dépassement serait un changement de contrat visible. Si cette limite est refusée,
choisir un autre budget explicite de bytes ; ne pas appeler la file « bornée en mémoire »
avec des valeurs arbitraires.

Chaque travail admis possède sa requête et sa réponse jusqu'à son résultat terminal,
même si le demandeur abandonne. Il est traité en FIFO locale ; aucun snapshot du coffre
n'est précalculé dans la file. Le worker :

1. acquiert le verrou interprocessus décrit ci-dessous ;
2. relit et déchiffre le coffre courant sous ce verrou, applique la mutation,
   écrit/synchronise/remplace/synchronise selon la transaction durable ;
3. publie le cache seulement après réussite, enregistre le résultat terminal,
   puis le remet au demandeur s'il existe encore ;
4. collecte la case dans tous les cas. Si le destinataire a disparu, le résultat n'est
   pas perdu : compteur succès/échecs et première erreur expurgée depuis le dernier
   relevé, sans liste croissante de travaux achevés. La synchronisation finale échouée
   n'est jamais changée en succès du seul fait que personne n'attend plus.

Le verrou reste détenu de la relecture jusqu'à publication et enregistrement terminal ;
aucun arrêt/timeout du demandeur n'en est propriétaire. Une erreur de mutation est
transmise avec sa catégorie E/S, sans secrets. Une panique de transaction est capturée
avec un résultat générique expurgé, place le propriétaire en `Failed`, refuse toute
nouvelle admission et termine les travaux en file sans E/S. Le payload de panique
n'est ni journalisé ni envoyé. La collecte du `JoinHandle::join` reste obligatoire
pour une panique extérieure à cette capture : elle invalide aussi le propriétaire
et toutes les réponses encore pendantes. Pas de réutilisation du cache pour réactiver
Netatmo après résultat incertain.

### Arrêt effectif et destruction

`begin_shutdown` ferme atomiquement l'admission et le canal émetteur ; les travaux
déjà admis sont drainés et leur résultat collecté. L'opération active ne s'interrompt
pas au milieu d'une écriture. Le thread finit sa boucle après vidage du canal.
`finish_shutdown` attend la fin réelle du thread puis prend et joint son handle une
seule fois ; il collecte le bilan d'erreurs/panique et le mémorise pour des appels
d'arrêt idempotents. Pour ne pas bloquer un worker Tokio pendant cette attente :
notification de progression et vérification de `JoinHandle::is_finished` avec un
réveil d'arrêt à 10 ms si nécessaire, puis `join` une fois terminé. Ce réveil existe
seulement pendant l'arrêt, pas pendant l'inactivité du coffre.

Si la future d'arrêt est abandonnée, le propriétaire reste `Closing` avec son handle :
une nouvelle attente peut reprendre. En dernier recours, `Drop` ferme l'admission et
joint **synchroniquement** le thread, hors verrou d'état. Ce repli peut bloquer le
thread appelant : c'est un coût explicite de sécurité, pas un arrêt borné.
Le parcours normal et tous les retours d'erreur de moli-os doivent donc passer par
l'arrêt asynchrone explicite avant destruction. Aucune utilisation de `abort`,
`shutdown_timeout` ou oubli de handle ne vaut drain.
Référence : [contrat Tokio des travaux bloquants](https://docs.rs/tokio/1.53.1/tokio/task/fn.spawn_blocking.html).

Un registre de barrières d'ouverture dans le processus interdit une nouvelle
initialisation du même chemin pendant `Closing`, jusqu'à la collecte et au join.
Son identité est le répertoire parent résolu (identité système du répertoire) et le
nom du coffre, pas l'inode remplacé. Les alias du parent doivent aboutir à la même
barrière. Les accès préexistants d'autres magasins restent sérialisés par le verrou
système. Le registre ne possède aucun secret ni handle de travail ; ses entrées
sont retirées après fermeture réelle, sans accumulateur permanent.
Le worker et le contrôleur conservent deux descripteurs de la même description
ouverte du lockfile (duplication lors de l'initialisation). En fonctionnement normal,
le worker déverrouille après résultat enregistré. La décision de déverrouiller et le
passage en `Closing` partagent le verrou d'état : pendant le drain, le worker ne
déverrouille plus ; le contrôleur ne le fait qu'après collecte/join, puis ferme ses
descripteurs. Si le worker était inactif, il acquiert cette barrière de fermeture
avant sa sortie ; il attend une transaction extérieure déjà en cours si nécessaire.
Ainsi le verrou système reste détenu pendant le drain ; une initialisation
d'un autre processus attend donc cette frontière lorsqu'elle rencontre ce drain.
Une acquisition extérieure déjà gagnée auparavant précède le drain ; elle n'est
pas annulée ni déclarée terminée par le serveur.

### CLI et autres magasins : exclusion survivant au renommage

Verrou recommandé : fichier compagnon persistant `<coffre>.lock`, **vide**, privé,
sans jeton, clé, valeur, nom de secret, PID ou marqueur de reprise dans son contenu.
Il ne contient aucun second stockage. Tous les magasins/CLI ouvrent ce même fichier
dans le parent résolu, puis utilisent un verrou exclusif advisory
`rustix::fs::flock` sur une description de fichier ouverte indépendante.
`rustix` est déjà déclaré au workspace ; ajout de dépendance directe du runtime
à soumettre, sans relever le MSRV pour `std::fs::File::lock`.
Sur une plateforme ne fournissant pas cette primitive et la synchronisation des
répertoires, rendre explicitement l'indisponibilité ; ne pas revenir au mutex seul.

Le lockfile n'est **jamais** renommé ni supprimé à la fin d'une transaction ou après
un crash. Son inode reste l'identité partagée quand le coffre chiffré change d'inode.
Les permissions, le type régulier et le refus d'un lien symbolique sont vérifiés
avant utilisation ; les descripteurs ne sont pas hérités par les enfants.
L'ouverture initiale, la lecture du coffre et chaque `set`/`remove` utilisent ce
protocole. Un crash libère le verrou noyau ; la présence du fichier vide ne prouve
aucun travail en cours.
Références : [flock Linux](https://man7.org/linux/man-pages/man2/flock.2.html) et
[API rustix](https://docs.rs/rustix/latest/rustix/fs/fn.flock.html).

La CLI peut attendre le verrou le temps de la transaction serveur, puis relit le
document et fusionne sa mutation ; le serveur fait de même à la mutation suivante.
Deux CLI, deux `SecretStore` du même processus et les alias du même parent ne doivent
jamais produire deux transactions simultanées. Pas de promesse d'équité ou de délai
maximal d'acquisition. Le cache du serveur garde le contrat existant : une saisie CLI
devient lisible après sa prochaine mutation réussie ou son redémarrage, pas une
notification immédiate aux pilotes.

Tous les écrivains doivent être mis à jour ensemble. Une ancienne CLI ignore ce
verrou advisory : compatibilité mixte exclue, à annoncer lors du déploiement.
Sauvegarde/restauration et nettoyage ne doivent jamais remplacer/supprimer le lockfile
ou son parent pendant que des magasins sont ouverts. Si cette identité ne peut pas
être garantie sur le système de fichiers visé, A1 n'est pas approuvable en l'état.

### Fichiers, signatures et points d'appel à décider

| Chemin proposé | Delta à préparer seulement après décision |
|---|---|
| `crates/moli-runtime/src/secrets.rs` | Façade propriétaire ; conserver `open(PathBuf, &[u8;32]) -> io::Result<Self>`, `get(&str) -> Option<String>`, `set(&str,&str).await -> io::Result<()>`, `remove(&str).await -> io::Result<bool>` ; ajouter `begin_shutdown(&self)`, `finish_shutdown(&self).await -> io::Result<()>` et Drop avec join de dernier recours. |
| `crates/moli-runtime/src/secrets/owner.rs` (nouveau) | Admission 4+1, enregistrement avant E/S, contexte/thread possédé, résultats, capture des panics, barrières d'ouverture et collecte/join. Aucune tâche dépendant de la vie d'un demandeur. |
| `crates/moli-runtime/src/secrets/durable.rs` (nouveau) | Transaction synchrone privée, descripteurs de verrou et temporaire, permissions, sync fichier/répertoires, stages d'échec. Ne touche pas `labels::write_atomic` ni `private_files::replace`. |
| `crates/moli-runtime/src/hub.rs` | Ajouter `pub fn begin_secret_shutdown(&self)` et `pub async fn finish_secret_shutdown(&self) -> io::Result<()>`, délégués au coffre ou no-op sans coffre ; garder toutes les mutations et DriverCtx inchangés. Les clones partagent la fermeture d'admission. |
| `crates/moli-runtime/src/secrets.rs`, outils publics | `set_secret`/`forget_secret` gardent leurs signatures ; après opération, collecter la fermeture du magasin temporaire même sur erreur. Préserver l'erreur initiale et enregistrer une erreur de drain additionnelle ; ne pas afficher de valeur. |
| `crates/moli-os/src/main.rs` | Au signal : `hub.begin_secret_shutdown()` avant `cancel.cancel()` ; après arrêt des pilotes/surfaces, `hub.finish_secret_shutdown().await` avant destruction du hub/runtime. Encapsuler les démarrages et `axum::serve` dans un corps dont chaque succès/erreur rejoint un finaliseur commun ; aucun `?` après création du hub ne contourne le drain. Le finaliseur ferme admission, annule/joint ressources déjà créées, collecte coffre et conserve les erreurs. CLI et import Tuya passent par les wrappers drainés. |
| `crates/moli-runtime/Cargo.toml`, `Cargo.lock` | Dépendance runtime directe à `rustix.workspace` pour les cibles Unix prises en charge ; pas de nouvelle bibliothèque de coffre ni changement de clé/format. |
| tests runtime/CLI et `docs/components/coeur.md`, `exploitation.md` | Démontrer collecte, fermeture et exclusion avec processus séparés ; documenter lockfile vide, versions d'écrivains et nouveaux refus de saturation/taille. Les tests qui rouvrent un chemin doivent fermer/join le premier magasin. |

### Options et coût à soumettre

- **A1 recommandée :** mutex d'admission + worker possédé + verrou interprocessus
  par transaction, avec drain explicite. Conserve CLI à chaud. Coût : un thread par
  coffre configuré, sa pile et sa mémoire à mesurer, cinq travaux au maximum,
  verrou noyau, relecture/chiffrement du document entier et syncs par mutation.
  Un thread attendant sa file ne poll pas ; sans coffre configuré, aucun worker.
  Les limites de valeur et le repli Drop bloquant sont des changements à approuver.
- **A2 si A1 est refusée :** verrou exclusif sur toute la durée d'ouverture du serveur,
  CLI set/forget refusés pendant ce temps, écriture lors d'un arrêt humain.
  Plus simple, mais **rompt le contrat CLI actuel** : option explicite au propriétaire,
  jamais un repli implicite. Ne résout pas à elle seule propriété/collecte/drain.
- **B non recommandée :** durabilité du helper général, coût périodique supplémentaire ;
  elle ne résout pas non plus propriété/collecte ou concurrence interprocessus.

## Contrôles à allouer après revue

- Reproduction sur `074a1cb` avec adaptations de seam seules : échecs fonctionnels attendus
  pour abandon après attente, expiration pendant sauvegarde et origine canonique.
  Une erreur de compilation ou un simple test de l'ancien défaut ne compte pas comme rouge.
- Passage corrigé de la matrice transport/acteur/API/web. Conserver les anciens tests
  de réponse ambiguë, refus OAuth, stockage refusé, suppression et reprise sans boucle.
- NET-002 après approbation de son delta : injecter l'échec et l'attente à chaque étape
  write/sync/rename/sync-parent, vérifier la propagation et l'absence d'activation/200
  prématurés ; interruption suivie d'une écriture concurrente sans retour tardif de l'ancien.
  Vérifier permissions du temporaire, création de parent et chemin relatif.
- A1 : saturer 4+1 et abandonner les destinataires sans créer d'attenteurs cachés ;
  vérifier enregistrement avant premier open/read/write, résultat collecté sans
  destinataire, panic expurgé et aucun handle oublié. Fermer pendant chaque stade,
  refuser nouvelles admissions et nouvelles ouvertures jusqu'à collecte/join ;
  les erreurs de démarrage et de serveur doivent prendre le même finaliseur.
- A1 interprocessus : serveur + deux CLI set/forget + deux magasins ; chaque mutation
  relit sous le verrou stable, toutes les modifications distinctes survivent.
  Retenir une transaction autour du rename et tenter une écriture par un autre processus :
  jamais deux sections critiques. Vérifier inode constant du lockfile malgré changements
  du coffre, alias de parent, permissions/symlinks, crash du détenteur puis reprise
  sans supprimer le lockfile. Tester les tailles admises/refusées et leur remontée CLI.
- Observer l'ordre des opérations système et les points de panne sur Linux. La simple
  relecture de l'ancien ou du nouveau couple prouve au mieux l'atomicité ; une affirmation
  de résistance à une panne hôte requiert un banc de panne adapté au système de fichiers.
- Enfin, sur les mêmes sources figées : garde-fou Linux complet, tests/build web et i18n,
  avant un éventuel commit et une nouvelle soumission au relecteur indépendant.

La branche candidate reste distincte du main récent. Le répertoire d'entrée
`integ-capteurs` a avancé par fast-forward de `34b03b2` à `892ccbb` ;
`integ-capteurs-netatmo` reste sur `074a1cb`, sans upstream configuré, et son
`git pull --ff-only` a échoué sans mutation. Les écarts du main incluent notamment
`driver.rs`, `hub.rs`, `state_cache.rs`, `private_files.rs`, `moli-net/src/lib.rs`
et `moli-os/src/main.rs`. Aucune fusion ou rebase n'a été appliquée au candidat.
