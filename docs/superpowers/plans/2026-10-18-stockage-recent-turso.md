# Stockage récent Turso : plan d'implémentation C2

> Exécution prévue : `superpowers:executing-plans`, dans le worktree du
> ticket, par son propriétaire. Le service d'archive est développé séparément.

**Actualisation du 21 octobre 2026 :** la validation suit désormais le régime
natif Rust 1.99.1, deux jobs, avec fmt, Clippy du workspace et tests ciblés avant
soumission à Database. Le contrôle complet unique vient après son approbation,
au tour de fusion ; il précède la fusion rapide et le push autorisés par le
propriétaire. Ces décisions remplacent les anciennes contraintes d'exécution
et de remise décrites ci-dessous. Les mesures macOS sont identifiées comme
telles ; elles ne qualifient ni la mémoire anonyme d'un cgroup ni l'image Linux.

**Objectif :** proposer Turso pour le stockage récent de l'historique et de
l'énergie derrière leurs surfaces actuelles, avec un export transactionnel
reprenable et SQLite toujours sélectionné par défaut.

**Architecture :** une crate interne `moli-storage` tient le fichier partagé
`moli.db`, son unique rédacteur, ses connexions de lecture et le journal
d'export. `moli-history` conserve la politique B1 et ses verrous ;
`moli-energy` conserve le calcul des consommations et des tarifs. Les deux
stockages utilisent le même rédacteur quand Turso est sélectionné. Le client
d'archive ne connaît que le contrat HTTP ; il est vérifié contre un faux
service, sans Parquet dans le cœur.

**Références :** [ADR D13](../../ARCHITECTURE.md),
[historique et énergie](../../components/historique-energie.md),
[budgets](../../PERFORMANCE.md), `tools/storage-bench/src/schema.rs` et
`tools/storage-bench/src/journal.rs`, dans leurs versions approuvées.

Le ticket C2 concerne le cœur récent ; C1 concerne le service d'archive,
C3 la migration et D1 les lectures unifiées. La documentation D13 est alignée.

## Contraintes communes

- `turso = "=0.8.3"`, sans fonctionnalités par défaut ; verrou de dépendances
  conservant `roaring 0.11.3` et `uuid 1.26.1`, conformément à D13.
- Tables rowid `STRICT`, clés calculées et limites vérifiées, jamais
  d'ouverture des anciennes bases `WITHOUT ROWID` avec Turso.
- `synchronous = FULL`, `temp_store = MEMORY` sur chaque connexion et dossier
  temporaire créé sur le volume de données avant l'ouverture du moteur.
- Rédacteur unique, regroupements d'au plus 500 opérations ou 100 ms ; une
  intention métier indivisible n'est pas découpée. Un relevé d'énergie de
  745 heures au plus est validé seul. Aucun réseau sous un verrou de base.
- SQLite par défaut ; aucun import automatique, effacement d'ancien fichier,
  changement de production ou réduction de conservation. C3 et E1 restent
  des étapes distinctes.
- Contrats REST/CLI actuels conservés. L'outil agent SQL est remplacé par la
  requête structurée prévue par D13 pour Turso, sans prétendre protéger du
  SQL libre par une connexion seulement déclarée en lecture seule.
- Données, séquences, outbox et contenu immuable sont validés ensemble.
  Un échec garde une erreur explicite ; aucun retour vide ne simule un succès.
- Pas d'allocateur global, de dépendance à Parquet, de secret dans la
  configuration ou les journaux, de nouveau worker, de push ou de déploiement.

## Points à examiner avant le code concerné

1. Arbitrage confirmé par l'architecte et le propriétaire : conserver jusqu'à
   16 changements en décalant les suivants de 1 ms ; `restate` n'essaie que
   son instant, quelle que soit la valeur. Seule l'insertion effective crée
   une séquence ; l'instant exporté est celui écrit, bornes vérifiées.
2. Arbitrage de l'architecte : un relevé après interruption, déjà borné à
   31 jours (745 heures), reste indivisible et validé seul : heures, totaux,
   état du compteur et journal ensemble. Aucun état de reprise supplémentaire.
   Les imports idempotents se découpent en tranches de 500 lignes ; leur
   marqueur `imported_until` avance dans la transaction de chaque tranche.
3. Les DTO catalogue/requêtes de l'archive ne sont pas spécifiés par D13.
   C1 les documente pour la lecture unifiée D1 ; le faux service C2 ne fige
   que `batches` et `status`, déjà spécifiés. Aucun nouveau type d'opération
   n'est ajouté au journal sans accord de contrat.

## Risques que les tests doivent rendre visibles

- Deux versions d'une heure d'énergie : le premier lot garde ses octets
  après correction et réouverture du moteur.
- Accusé perdu : après interrogation de `status`, le client reprend après
  `durable_upto`, sans inventer un lot chevauchant une plage reçue.
- Restauration après vidage de l'outbox et purge d'un import ancien : le
  journal suffit ; sous `replay_floor`, la reprise est refusée explicitement.
- Hausse certaine, panne de plancher et consentement concurrent : aucun lot
  Turso ne contourne les protections B1, y compris avant leur persistance.
- Changement de jour/mois, heure d'été/hiver et coût partiellement inconnu :
  les totaux gardent le résultat des API actuelles.

## 1. Sélection du moteur et ouverture du fichier partagé

**Fichiers :** `crates/moli-storage/{Cargo.toml,src/lib.rs,src/sql.rs,src/schema.rs}`,
`Cargo.toml`, `Cargo.lock`, `moli-history/src/policy.rs`, `moli-os/src/{config.rs,main.rs}`.

**Interfaces :** `HotBackend::{Sqlite,Turso}` avec défaut `Sqlite` ;
`HotStore::open(path, timezone, limits) -> Result<Arc<HotStore>, StorageError>` ;
connexions et transactions internes communes aux deux consommateurs, sans
exposition aux agents. `StorageConfig::compile` conserve ses priorités actuelles.

- [ ] Ajouter puis observer rouge le test de configuration Turso reconnue,
  défaut SQLite et conservation générale inchangée.
- [ ] Écrire les tests de création/réouverture : identité aléatoire stable,
  version de schéma future refusée, limites de rowid refusées avant écriture,
  seconde connexion ne voyant pas une transaction non validée.
- [ ] Vérifier séparément le lecteur interne : même écriture réussie par le
  rédacteur puis refusée par le lecteur, contenu inchangé et lecture ordinaire
  réussie. Les paramètres d'ouverture seuls ne prouvent pas ce refus.
- [ ] Implémenter l'ouverture, les connexions et le rédacteur partagé ;
  réutiliser les instructions préparées et remonter toutes les conversions
  erronées. Les lectures parcourent leurs curseurs sans copier une table entière.
- [ ] Vérifier les tests sur Turso, puis les tests SQLite existants.

## 2. Historique et garanties B1 sur le moteur sélectionné

**Fichiers :** `moli-history/src/{lib.rs,store.rs,retention.rs,policy.rs}`,
`moli-history/tests/{policy.rs,hot_storage.rs}` et schéma partagé.

**Interfaces :** `History::start` et `History::series` restent les surfaces
existantes ; une ouverture avec le stockage partagé choisit Turso sans changer
la représentation `Series`. Les types de coupes, consentements et observations
gardent leur contrat B1.

- [ ] Paramétrer les scénarios de valeurs, ancre, seaux, comptage et
  réénonciation sur les deux moteurs avant le port des requêtes.
- [ ] Porter les recherches et suppressions sur des plages de rowid, avec
  quota, borne basse, ancre et plancher contrôlés à chaque lot.
- [ ] Faire tourner sur Turso les régressions B1 : première mesure/plancher
  atomiques, rollback du cache d'identifiants, hausse entre lots, panne avant
  restitution du writer, double panne de suspension, run non finalisé,
  consentement après émission et reprise à durée égale.
- [ ] Provoquer les erreurs SQL réelles dans les fixtures du moteur ; ne pas
  activer les triggers expérimentaux ou affaiblir les assertions existantes.
- [ ] Conserver le même ordre des verrous et attendre toutes les tâches à
  l'arrêt. Chaque insertion effective crée son opération dans sa transaction.

## 3. Énergie, imports, corrections et totaux persistants

**Fichiers :** `moli-energy/src/{store.rs,lib.rs,report.rs}`,
`moli-energy/tests/{recorder.rs,hot_storage.rs}`, schéma partagé.

**Interfaces :** `Energy::{summary,report,recent}` et formats d'import restent
inchangés ; la lecture des jours/mois utilise les accumulateurs. Les méthodes
de stockage rendent leurs erreurs et leur progression durable.

- [ ] Observer les différences des deux moteurs sur les mêmes fixtures :
  relevé vivant, référence initiale, import répété, import interdit après la
  référence vivante, ajout du seul coût et correction d'une heure.
- [ ] Écrire heures, totaux civils, état du compteur et opérations d'export
  ensemble ; vérifier les transitions d'heure et les coûts inconnus.
- [ ] Couvrir le relevé de 31 jours : crash avant/après validation, tout ou
  rien ; import de plus de 500 heures : reprise idempotente à chaque tranche,
  marqueur et journal cohérents, aucune opération pour une ligne ignorée.
- [ ] Vérifier les totaux à l'ouverture et journaliser leur réparation
  éventuelle, sans fabriquer un coût connu depuis un coût absent.

## 4. Journal immuable et accusés transactionnels

**Fichiers :** `moli-storage/src/{journal.rs,ack.rs}`, tests d'intégration dédiés.

**Interfaces :** `Journal::batch(after, limits) -> Result<ExportBatch, _>` ;
`Journal::acknowledge(ArchiveStatus, at)` ; `Journal::prune_published(at, limit)`.
Le contenu NDJSON enregistré ne change jamais ; ses métadonnées de publication
peuvent évoluer.

- [ ] Tester rollback avant/après insertion métier et avant validation :
  pas de séquence consommée ni d'opération orpheline.
- [ ] Tester les octets d'un lot d'énergie après modification et réouverture.
- [ ] Distinguer reçu et publié ; vider l'outbox seulement après publication.
  Traiter les grands accusés et changements de génération par étapes bornées
  dont l'état de reprise interdit une purge prématurée.
- [ ] Tester restauration, trous, accusés hors plage et rétrogrades ; à une
  nouvelle génération, réinitialiser la date des opérations à republier.
- [ ] Purger seulement un préfixe contigu publié depuis sept jours et avancer
  `replay_floor` dans la même transaction ; tester recul d'horloge et import ancien.
- [ ] Tester le quota de tampon : alerte avant saturation, refus transactionnel
  explicite au plafond, conservation des opérations non publiées.

## 5. Client d'archive et faux service HTTP

**Fichiers :** `moli-storage/src/{archive.rs,transport.rs}`,
`moli-storage/tests/archive_http.rs`, raccord dans `moli-os/src/main.rs`.

**Interfaces :** statut D13 `{ durable_upto, published_upto, generation }` ;
client configuré par URL et nom de jeton dans le coffre ; une tâche annulable,
un seul lot en vol. Aucun secret n'implémente une représentation de diagnostic.

- [ ] Faux service loopback : réponses perdues, réception sans publication,
  générations, 409 et redémarrage du client.
- [ ] Gzip : 5 000 opérations au plus, 1 Mio compressé, 8 Mio décompressé ;
  SHA-256 sur NDJSON décompressé, jamais sur l'enveloppe gzip.
- [ ] Départ à 5 000 opérations ou cinq minutes d'attente de la plus ancienne ;
  doublon exact : statut courant ; 409 : relire status avant toute reprise.
- [ ] Texte journalisé borné à MAX_TEXT caractères, texte local entier : test
  de 5 000 caractères multioctets, export de 4 000, lot borné.
- [ ] Bornes de connexion 5 s, lot 30 s, réponse plafonnée ; reprise de 1 s
  à 5 min avec gigue. Pas de redirection portant le jeton vers un autre hôte.
- [ ] HTTP hors adresse privée refusé, HTTPS validé ; configuration absente
  sans tâche ni minuterie. Aucune modification du vrai service C1.

## 6. Requêtes structurées pour les agents et raccord des surfaces

**Fichiers :** `moli-history/src/query.rs`, `moli-api/src/mcp.rs`,
`moli-assistant/src/lib.rs`, tests API/assistant et catalogues fr/en concernés.

**Interfaces :** requête typée `{ point|pattern, from, to, operation, max_rows }` ;
opérations fermées : valeurs, seaux moyenne/min/max/nombre, comptes par valeur,
première et dernière. Au plus 200 lignes, champs et réponse bornés.

- [ ] Tester chaque opération et les anciennes protections de localisation
  et d'accès des surfaces de l'assistant.
- [ ] Refuser opération inconnue, motifs/trop de points, période inversée,
  dépassement de taille et toute entrée SQL ; ne pas émuler un autorisateur
  avec une liste de mots interdits.
- [ ] Conserver les réponses REST et CLI actuelles, les sessions PIN de
  conservation et l'absence d'outil agent de validation de purge.
- [ ] L'assemblage des lectures avec le vrai service reste à D1.

## 7. Validation finale et remise à la relecture

**Fichiers :** documentation historique/énergie, exemple de configuration,
tests de crash et scripts de mesure isolés nécessaires à ce changement.

- [ ] Sous Linux, simuler un arrêt brutal aux frontières de transaction,
  d'envoi et d'accusé, puis vérifier données, journal, séquences, reprise
  d'énergie et état B1. Propager les erreurs des tests jusqu'au code de sortie.
- [ ] Rejouer les scénarios de tableaux de bord sur les deux moteurs, dont
  Sécurité sur 30 jours pleins, énergie 168 h et imports aux limites de rétention.
- [ ] Mesurer le cœur intégré, en série et dans les mêmes conditions :
  mémoire anonyme du cgroup ≤ 32 Mio, démarrage ≤ 2 s, API p95 ≤ 25 ms
  (santé ≤ 5 ms), variation ≤ 20 %, repos CPU ≤ 0,5 %, image réelle ≤ 40 Mo.
  Le RSS du banc de faisabilité ne constitue pas cette preuve.
- [ ] Corriger tout dépassement avant la remise ; conserver sources avant/après,
  commandes, codes de sortie, journaux et empreintes hors des données personnelles.
- [ ] `sh scripts/check.sh` complet dans l'image, puis build web/tests/i18n
  si les surfaces changent ; revue du diff et anti-fuite avant chaque commit.
- [ ] Commits neutres sur la seule branche du ticket, puis soumission à
  l'architecte. Ni fusion dans main, ni publication, ni déploiement par l'auteur.
