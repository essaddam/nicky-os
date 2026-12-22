# Coffre Netatmo : compléments A1-001 et A1-002 proposés

Document de préparation uniquement, après lecture intégrale des rapports
`37ae2f97` et `a3e7973c`. Aucun code partagé, hook, contrôle ou test exécuté.
Les corrections NET-001/003/004 restent favorables statiquement seulement.

Ce complément se lit avec la proposition A1
[`2026-10-20-netatmo-revision.md`](2026-10-20-netatmo-revision.md),
SHA-256 `639f6c656dbd8424d0ae26ea6cc2cddf45f37b79e6ef363b22fe2f4f2cb27a7a`,
qui reste inchangée. Les clauses suivantes remplacent ses passages incomplets sur
collecte autonome, confidentialité des paniques, mutex, ouverture et coût.
Les garanties de synchronisation et l'espace de noms du coffre restent ceux d'A1.
La proposition composée n'est pas une autorisation d'édition.

## A1-001 : collecter pendant Open, même sans demandeur

### Propriété et enregistrement avant E/S

Le modèle concret proposé comporte **deux threads par SecretStore** :
un worker de stockage et un collecteur autonome. C'est un coût supplémentaire par
rapport au premier cadrage ; il doit être arbitré. Ce choix garde `open` synchrone
et la collecte indépendante d'un exécuteur Tokio, des demandeurs et de l'arrêt global.
Un collecteur mutualisé n'est pas revendiqué dans ce contrat : attendre un worker
en E/S ne doit pas empêcher de collecter la panne d'un autre magasin.

Les objets sont distincts :

| Objet | Possède | Ne possède pas |
|---|---|---|
| Façade `SecretStore / VaultOwner` | enregistrement stable, handle du collecteur, attenteurs de fermeture | aucune responsabilité confiée à une future de demandeur |
| `WorkerRecord` | slot unique du JoinHandle worker, stade, résultat de collecte, duplicata de contrôle du flock | ni façade portant le handle du collecteur, ni clé |
| `WorkerContext` | clé, réception des travaux, cache/registre de résultats partagé, signal de fin | aucun JoinHandle ni Arc vers son propriétaire |
| `CollectorContext` | accès au WorkerRecord et aux résultats, garde de nettoyage, réveil | ni façade/handle de son propre thread, ni dépendance à un demandeur |

Les cinq slots de résultats sont centraux : le destinataire de réponse reste dans
le registre, pas uniquement dans la pile du worker. Les travaux transportent un
identifiant et leur charge bornée. Une panique ne peut donc pas emporter le seul
destinataire des travaux en file. La collecte normale retire chaque résultat terminal,
comptabilise les erreurs expurgées même sans destinataire, rend les réservations puis
envoie la réponse hors mutex. Une seule réponse terminale par identifiant.

Ordre de construction obligatoire :

1. Créer l'enregistrement `Starting`, le slot zéro d'initialisation et le signal de fin
   avant toute E/S du coffre. Un garde de construction reste propriétaire des handles.
2. Créer le worker retenu derrière une barrière de départ ; enregistrer son JoinHandle
   dans WorkerRecord. Il n'a encore effectué aucune E/S.
3. Créer et enregistrer le collecteur. Sa garde de nettoyage est armée avant son accusé
   de disponibilité. Le garde de construction enregistre aussi le handle du collecteur.
4. Libérer le worker seulement après cet accusé et l'enregistrement des deux handles.
   L'initialisation numéro zéro peut alors ouvrir/identifier le parent et le lockfile,
   contrôler le registre d'ouverture puis lire le coffre sous verrou système.
5. Si un spawn ou une initialisation échoue : annuler le départ, fermer l'admission,
   collecter et joindre les threads effectivement créés, puis rendre l'erreur.
   Une fermeture de canal n'est pas interprétée comme un join.

Un échec de spawn ne doit pas consommer le seul handle dans une closure ensuite jetée :
le slot WorkerRecord demeure possédé par le garde de construction. Ni worker ni
collecteur ne peut joindre son propre thread ou détruire l'objet qui porte ce handle.

### Signal de fin et boucle autonome

Une garde de sortie est déplacée dans la racine du worker **avant son démarrage**,
hors de la capture des transactions. Son Drop couvre retour normal, erreur et
déroulement d'une panique racine. Il pose un drapeau atomique persistant `Exited`
avec publication Release et réveille le collecteur. La cible de réveil est enregistrée
avant la barrière de départ, dans une cellule initialisée une seule fois.
La garde n'alloue, ne formate et n'attend pas ; elle ne prend aucun mutex métier.
Le drapeau est l'information durable en mémoire ; le réveil n'est qu'une notification.

Le collecteur tourne dès `Starting`, puis pendant `Open`. Il vérifie le registre
des résultats et le drapeau avec Acquire avant de se garer, puis les revérifie au réveil.
Les publications normales de résultats le réveillent aussi. Un réveil précédant le
parking ne doit pas se perdre ; pas de polling à 10 ms pendant Open.
Le réveil de sortie précède éventuellement la fin des destructeurs TLS :
**seul join établit la fin réelle**, pas ce drapeau.

Sur `Exited` inattendu pendant Starting/Open, le collecteur :

1. Marque le propriétaire `Failed`, ferme l'admission et révoque les travaux non partis
   par une courte transition d'état ; les nouveaux appels échouent sans nouvelle E/S.
2. Sort de tous les mutex, prend la permission unique de join du worker, puis le joint.
   Il peut attendre la fin réelle du worker : c'est son propre thread, pas le runtime.
3. Collecte le retour ou la panique racine, sans formater le payload. Préserve les
   résultats terminaux déjà enregistrés ; termine chaque slot restant par une erreur
   générique de stockage, rend ses réservations et règle les réponses hors mutex.
   Le cache ne sert pas à déclarer ce magasin sain.
4. Seulement après join et enregistrement du résultat final, libère explicitement
   le flock de contrôle, puis ferme **tous** les duplicatas de sa description ouverte.
   Joindre le worker seul ne suffit pas puisque le duplicata pouvait retenir le verrou.
5. Enregistre `Failed + Collected`, réveille les attentes d'état et retire la barrière
   d'ouverture lorsque les autres membres/initialisateurs concernés le permettent.
   Aucune étape ne dépend d'un nouvel appel, d'un client vivant ou de shutdown.

Une sortie normale Closing prend le même chemin de collecte, avec les résultats
du drain admis et un état final Closed au lieu de Failed. Le collecteur n'emporte
ni travail restant ni descripteur verrouillé lorsqu'il termine. Son propre handle
reste dans VaultOwner jusqu'à `finish_shutdown` ou Drop ; il ne retient plus de
demande ni verrou après sa publication terminale.

La garde racine du collecteur ferme aussi l'admission et possède le chemin de secours
de collecte du worker si le collecteur lui-même se déroule sur une panique. Elle prend
le handle restant hors mutex, joint le worker, termine les slots et libère les
duplicatas avant de signaler sa fin. Le garde de construction couvre les erreurs
avant que cette garde soit armée. Aucun handle capturé n'est simplement abandonné.
Une seconde panique dans ce dernier nettoyage, abort, OOM fatal, signal de destruction
ou crash du processus n'a pas de garantie de reprise locale ; aucun succès n'en est
déduit. La libération noyau à la mort d'un processus ne prouve pas une écriture durable.

## A1-002 : confidentialité du panic hook

`catch_unwind` s'exécute **après** le hook ; le hook standard peut déjà avoir imprimé
le payload sur stderr. L'erreur générique d'A1 ne protège donc pas cette sortie.
Le profil release conserve intentionnellement unwind (`Cargo.toml`) ; la collecte
ci-dessus vise ces paniques déroulées, pas un profil panic=abort.
Références : [catch_unwind](https://doc.rust-lang.org/std/panic/fn.catch_unwind.html)
et [set_hook](https://doc.rust-lang.org/std/panic/fn.set_hook.html).

**Solution proposée de portée minimale, mais globale et à autoriser explicitement :**
installer une seule fois, au démarrage de moli-os avant création de threads de coffre,
un hook répartiteur permanent. Il garde le hook antérieur pour les autres contextes.
Pour une racine worker/collecteur de coffre marquée sensible par une cellule TLS
sans allocation, il ne consulte ni n'affiche payload, emplacement, backtrace ou données
d'erreur ; il ne délègue pas au hook antérieur et n'utilise pas tracing/formatage.
Le bilan générique est produit par le collecteur, pas par le hook.

Le marquage couvre toute la racine worker/collecteur, y compris initialisation,
nettoyage et destruction des payloads, pas seulement la closure de transaction.
Il est installé avant libération des barrières de départ et reste posé jusqu'à la
sortie du thread. Des noms de threads fixes réservés, sans donnée d'installation,
servent au refus d'affichage conservateur si la TLS n'est plus accessible pendant
la destruction du thread ; ils ne remplacent pas le marquage normal.
Une erreur de lecture de ce marqueur pour un thread de coffre doit supprimer la
sortie sensible, jamais déléguer par défaut. Le hook ne prend aucun mutex du coffre.
La collecte finale du handle du collecteur, y compris dans Drop, peut aussi remettre
un payload au thread appelant. Son join et la destruction de ce résultat doivent
être entourés d'une portée sensible **synchrone**, sans await/yield, puis restaurer
le marqueur précédent. Aucun payload n'est déplacé vers une réponse ou un formateur
hors de ces contextes protégés.

Le hook est installé au point d'entrée du processus, jamais temporairement autour
d'une transaction, jamais par alternance `take_hook/set_hook` pendant l'activité.
Les processus CLI set/forget doivent installer la même politique avant d'ouvrir un
magasin. L'installation requiert une phase de démarrage maîtrisée sans transactions
concurrentes ; les consommateurs de bibliothèque ne reçoivent pas un remplacement
silencieux de leur hook. Leur initialisation du service exige une politique fournie
explicitement par l'application/harness, faute de quoi ce mode de coffre est indisponible.

Limites à présenter : le hook demeure une ressource **globale** ; aucun code ne doit
le remplacer après installation sans rétablir ce contrat. Il ne prétend pas expurger
des logs ordinaires, un panic sur un thread non marqué, du code natif écrivant lui-même
sur stderr ou des dumps du processus. Aucun test de payload synthétique ne prouve une
confidentialité universelle. Les payloads custom peuvent aussi paniquer pendant Drop :
ils sont détruits dans le contexte marqué et aucun déroulement secondaire ne doit
être interprété comme un succès ; une double panique abortante reste hors reprise.

Si cette modification globale est refusée, A1 n'a **pas** acquis la confidentialité
promise pour ces paniques. Une erreur expurgée ou la discipline des seuls `panic!`
locaux ne suffit pas face aux dépendances. Un processus de stockage isolé avec canal
stderr privé serait une autre architecture à étudier et autoriser séparément, sans
l'implémenter ici. Pas de redirection temporaire du descripteur stderr du processus.

## Conditions de concurrence et fermeture qui remplacent A1 initial

- Aucun `flock` (même acquisition/déverrouillage), join, attente de réponse ou de
  disponibilité ne s'exécute sous mutex d'admission, d'état ou du registre. Sous ces
  mutex : réservations et transitions en mémoire seulement. Prendre les handles/actions,
  relâcher les mutex, faire l'opération système, puis enregistrer le résultat.
  Le collecteur est l'unique collecteur du worker ; les demandeurs de fermeture
  attendent un résultat partagé et ne rivalisent pas pour prendre son handle.
- Pour passer la responsabilité du flock en Closing sans faire un déverrouillage sous
  mutex, le worker enregistre d'abord un stade `Releasing` ou `RetainedForClose`.
  Un déverrouillage déjà engagé hors mutex est autorisé à finir ; aucune E/S ultérieure
  n'utilise cet ancien droit. Si Closing le croise, le worker reprend le verrou hors
  mutex avant le drain, en relisant tout document qu'il doit encore modifier.
  Le collecteur n'acquiert jamais un LOCK_EX indépendant pour un verrou détenu par
  son worker : son contrôle utilise dup de la **même** description ouverte.
- `begin_shutdown` ferme l'admission de ce magasin sous la transition commune
  d'état/registre, sans attendre une E/S ou un join. `finish_shutdown` attend le
  collecteur déjà enregistré, puis joint son propre handle hors mutex et mémorise
  le bilan. Il est idempotent ; l'abandon d'un attenteur ne supprime ni collecteur,
  handle ou état. La prise finale de ce handle utilise un état Joining partagé ;
  aucun await n'est placé entre la prise et son join final.
- Le registre indexe l'identité du parent résolu et le nom du coffre, référence
  **tous** les magasins vivants et tickets d'initialisation, et compte ceux en Closing.
  Une ouverture/alias dont le contrôle trouve Closing est refusée par WouldBlock
  **sans attendre la collecte, le flock ou le join**. Un simple `open` synchrone
  n'attend jamais la réouverture de ce groupe.
- Le ticket zéro est enregistré avant E/S sous une identité de réservation de chemin.
  Après résolution du parent, sa liaison à l'identité canonique se linéarise sous le
  registre, avant lecture du coffre. Les alias sont réunis à cette étape.
  Un Closing déjà présent refuse le ticket, sans commencer une attente de flock.
  Une résolution de parent déjà engagée peut prendre du temps ; cela ne devient pas
  une promesse de durée des appels système.
- Pour une initialisation liée **avant** Closing : le passage en Closing révoque son
  ticket sous le même registre et réveille son worker/collecteur. L'initialisation
  utilise une acquisition flock non bloquante avec attentes réveillables hors mutex,
  et recontrôle la révocation après acquisition avant de lire/publier le coffre.
  Une E/S déjà engagée peut finir, mais n'autorise plus un nouveau magasin Open :
  sa construction est annulée, collectée et jointe. Aucun initialisateur révoqué
  n'attend que le groupe redevienne Open pour se terminer.
- La barrière Closing ne disparaît qu'après collecte/join et libération des duplicatas
  de tous les membres fermants et initialisateurs révoqués de cette génération.
  Les magasins préexistants restés Open sont recensés et continuent sous le flock
  interprocessus, sans être oubliés au retrait d'une entrée. Le travail de collecte
  est autonome, donc la résolution de cette barrière ne dépend pas d'un appelant
  bloqué dans `open`. Une nouvelle génération ne reprend aucun handle ancien.

Les opérations système en cours ne sont pas préemptées par ces transitions. Aucun
délai disque, verrou, join ou arrêt n'est garanti. Drop bloquant reste un dernier
recours explicite, hors tout mutex, pas une preuve d'arrêt normal réussi.
Le finaliseur commun de moli-os et les wrappers CLI d'A1 restent obligatoires.

## Delta partagé exact qui serait à autoriser

En plus des fichiers d'A1, la proposition ajoute :

| Fichier futur | Complément de responsabilité / contrat |
|---|---|
| `secrets/owner.rs` | Séparation VaultOwner/WorkerRecord/WorkerContext/CollectorContext, signal racine et registres bornés ; `begin_shutdown` reste non bloquant. |
| `secrets/collector.rs` (nouveau) | Collecte active Starting/Open/Closing/Failed, root guard, join du worker puis libération de tous duplicatas, état final partagé ; aucun exécuteur Tokio requis pour collecter un worker mort. |
| `secrets/panic_policy.rs` (nouveau, décision globale distincte) | Politique TLS et hook répartiteur permanent ; API explicite `install_secret_panic_policy() -> io::Result<SecretPanicPolicy>` au démarrage, pas dans `SecretStore::open`. Le token signifie application du contrat par l'hôte, pas preuve qu'un tiers ne changera jamais son hook. |
| `secrets.rs`, `hub.rs` | Initialisation explicite avec politique `SecretPanicPolicy`/handle de service ; conserver signatures des mutations et DriverCtx. L'option de politique du service dans HubOptions, absente par défaut, est nécessaire au coffre configuré ; sans elle, coffre indisponible avec raison sûre. Le hook ne s'installe jamais implicitement dans Hub::new. |
| `moli-os/src/main.rs` | Installation unique avant ouverture du coffre pour serveur, CLI et import ; policy transmise au hub/wrappers, finaliseur commun déjà décrit. |
| consommateurs de bibliothèque / tests runtime, API, binaire | Initialisation du harness/processus une seule fois, policy explicite ; aucune installation de hook par test concurrent. Ce changement de construction est à approuver avec le hook global. |
| docs cœur/exploitation/performance et tests de processus | Portée/limites du hook, thread de collecte supplémentaire, versions d'écrivains, bilan des mesures et scénarios ci-dessous. |

Les noms de fichiers sont relatifs à `crates/moli-runtime/src/` sauf indication.
La signature privée d'open devra recevoir la policy explicitement
(`open(path, key, &SecretPanicPolicy) -> io::Result<Self>`) ; la première version
sans ce paramètre n'est donc plus le contrat de construction proposé.
L'adaptation des wrappers publics CLI doit être choisie : variante explicite
`set_secret_with_policy`/`forget_secret_with_policy` utilisée par moli-os, les
anciennes fonctions exigeant une politique déjà enregistrée ou rendant Unsupported.
Aucune fonction de bibliothèque ne modifie le hook global à l'insu de son appelant.
Les API exactes de mutations, le format MOLISEC1, la clé et le seul coffre ne changent pas.

## Coût, minimum à mesurer et décisions restantes

- **Par SecretStore vivant** : deux threads OS, deux piles et leurs gardes/TLS,
  ledger de cinq entrées, files/réveils et descripteurs dont le duplicata flock.
  Sans coffre ouvert, aucun de ces threads. Un coffre ouvert mais sans mutation
  conserve ce coût mémoire même si les deux threads se garent sans polling :
  l'empreinte inactive n'est pas zéro et ne doit pas être attribuée à une brique dormante.
- La charge maximale des cinq noms de 256 octets et cinq valeurs de 64 Kio vaut
  **328 960 octets = 321,25 Kio**, hors structures et éventuelles copies transitoires.
  Le cache, le document complet, son déchiffrement/sérialisation, le tampon chiffré,
  les piles et les autres magasins ne sont pas bornés par 4+1.
  Réserver une case ET une place de file avant copie ; pas de file cachée d'attenteurs.
- Noms256o, valeurs64Kio, stdin lu au plus64Kio+1 avant refus, WouldBlock/BrokenPipe,
  dépendance directe rustix fs/std, lockfile vide privé persistant et déploiement de
  toutes les versions écrivaines restent des choix de contrat à soumettre.
  Conserver set/forget pendant fonctionnement avec attente/réessai bornés en admission,
  sans promesse d'équité ou de durée du verrou. Les anciens écrivains non coopératifs
  ne sont pas déclarés compatibles.
- Minimum de cette proposition : worker + collecteur possédés, événement persistant
  et réveils seulement sur travail/fin, pas de service réseau ni polling périodique
  Open. Les tailles de pile de production ne sont pas inventées : mesurer séparément
  réservations virtuelles et mémoire anonyme/RSS réellement engagée. Des paliers de
  piles plus petits peuvent être étudiés après mesure de profondeur/charge, jamais
  fixés sans preuve ni en assimilant un stack overflow à une panique récupérable.
- Mesures futures sur sources figées : zéro coffre, un coffre Open inactif après
  stabilisation, saturation4+1, document complet et plusieurs SecretStore distincts ;
  compte de threads/descripteurs, CPU repos30s, piles et delta RSS/anonyme par magasin.
  Puis panique/collecte sans demandeur, arrêt et reprise de CLI. Pas de chiffre mesuré ici.
  Le budget [PERFORMANCE.md](../../PERFORMANCE.md) reste ≤32Mio anonymes, ≤0,5%CPU repos,
  p95 santé5ms/listes25ms, démarrage sain2s ; une dégradation >20% exige correction
  ou explication explicite. Un verrou disque lent n'est pas déclaré conforme au budget
  de démarrage par simple timeout qui laisserait le travail continuer.
- Si ce coût échoue au budget, ne pas retirer la collecte autonome pour annoncer A1
  compatible. Réexaminer l'architecture avec décision du propriétaire ; le collecteur
  mutualisé et le stockage en processus isolé ne sont pas des travaux autorisés ici.

Choix à soumettre ensemble : nouveau cycle de vie et collecteur autonome, **hook global
filtré et protocole des hôtes de bibliothèque**, coûts par magasin/piles, limites de
charge et CLI, verrou stable/rustix/versions, Drop bloquant. A2 (CLI refusée serveur
ouvert) et B (helper général) ne réparent pas la confidentialité ou la collecte
à elles seules. Aucun de ces choix n'est présumé accepté.

## Contrats de tests mécaniques futurs, tous non exécutés

1. Sans demandeur vivant et sans begin/finish global : retenir le worker après
   acquisition du flock, injecter une panique **hors capture transaction**, y compris
   après réception d'un travail et pendant la racine ; attendre le signal autonome,
   Failed, fermeture admission, résultats de tous slots, join et libération du dup.
   Un processus CLI neutre doit ensuite acquérir le même verrou sans shutdown du hub.
   Compter admissions/terminaisons et vérifier absence de tâches/handles orphelins.
2. Même scénario sur retour racine normal inattendu, erreur d'initialisation, erreur
   de spawn et panne du collecteur avant/après son accusé. Vérifier que la barrière
   de départ interdit les E/S sans collecteur enregistré et qu'aucun chemin ne self-join.
   Séparer join du worker et join final du collecteur dans les preuves.
3. Installer la politique une fois dans un **sous-processus de test** ; générer en mémoire
   un payload sensible synthétique, le faire paniquer dans transaction, hors capture,
   initialisation et collecteur. Capturer stdout/stderr/logs/réponses : aucune occurrence
   du payload ni backtrace sensible ; bilan générique présent. Un thread non marqué,
   avec marqueur public inoffensif, confirme la délégation au hook antérieur.
   Tests concurrents marqués/non marqués, TLS de destruction et hook absent.
   Jamais de changement temporaire de hook dans le processus partagé du test runner.
4. Interleavings à barrières : nouvelle ouverture et alias après Closing → refus
   immédiat sans attente de join ; initialisation liée juste avant Closing et attendant
   le verrou → révocation, aucune publication Open, collecte effective ; initialisation
   ayant déjà commencé une E/S → pas de faux arrêt, nettoyage/join avant levée de barrière.
   Ajouter deux magasins vivants, fermeture de l'un et alias d'un troisième.
5. Instrumenter les régions critiques : aucune acquisition flock/libération, attente
   ou join sous mutex état/admission/registre. Croiser Releasing avec Closing ; aucun
   usage d'un ancien droit de verrou, aucune acquisition indépendante par le collecteur.
   Vérifier inode stable et libération de tous descripteurs héritant de la description.
6. Plusieurs finish concurrents, abandon d'un attenteur puis reprise : une seule
   collecte par handle, bilan idempotent, pas de perte de propriété. Finaliseur sur
   chaque erreur de démarrage/serveur, et Drop de dernier recours dans un sous-processus
   avec E/S contrôlée, sans l'appeler preuve d'arrêt normal.
7. Saturation4+1, octets limites, stdin64Kio+1, demandeurs partis, collecte Open de tous
   succès/erreurs ; aucune croissance de résultats achevés. Garder les tests durabilité
   sync/rename/parents, CLI/plusieurs processus et absence d'activation/200 prématurés d'A1.

Références de cycle de vie :
[JoinHandle::join/is_finished](https://doc.rust-lang.org/std/thread/struct.JoinHandle.html).
Les preuves mécaniques ne remplacent ni mesure de budget ni qualification de panne hôte.
