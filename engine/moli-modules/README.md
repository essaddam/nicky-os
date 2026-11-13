# Kit de modules V7 — fixtures synthétiques

Le guide [écrire un module V7](GUIDE.md) décrit le trait asynchrone public, le
registre ouvert, les services privés et les issues génériques ajoutés par #146.
Le détail historique ci-dessous décrit la première verticale ; ses anciennes
limites ne remplacent pas le contrat courant du guide et de D-V3-19.

Première verticale synthétique de #115. Les contrats et anciens bancs ne valent
pas qualification de ce raccord. Les familles réelles #126–#131 restent
séparées ; aucun fournisseur, compte ou appareil n’est appelé par ce kit fixture.

`moli-os serve` lit l’option `[modules]`, valide les propriétaires et délègue au
`moli-master` adjacent avant le StorageLease. Le master reste séparé ; seul le
vrai core ouvre le Hub, les stockages métier et le coffre. Ses travailleurs
`moli-module-host` lisent un bootstrap privé par stdin avant toute construction.
Les jetons de liaison sont aléatoires, transmis en mémoire/stdin, jamais dans une
configuration, une ligne de commande, un résultat public ou le Debug des jetons.

| Option | Processus attendus, master compris |
| --- | --- |
| merged |2 : master, core avec courtier et deux instances |
| grouped |4 : master, core, courtier, hôte des deux instances |
| isolated |5 : master, core, courtier, deux hôtes |

Ce sont des plans à contrôler, pas des comptages exécutés. Les exemples
`examples/modules-fixture.*.toml` ont deux identités et deux source_ref
synthétiques distincts. Une instance désactivée n’est ni construite ni reliée.
Le mode synthétique refuse les pilotes fournisseurs et composites physiques ;
un témoin legacy demo peut coexister. Sans `[modules]`, le démarrage reste legacy.
Les automatismes d’une installation et l’assistant fournisseur ne sont pas chargés
dans le mode fixture ; les opérations métier et leur durabilité ne sont pas migrées.

Le modèle/encodeur Ariston existant est inclus comme source pure, sans dépendance
au client cloud et sans cycle `runtime→modules→pilote→runtime`. La table d’enums
et le planificateur sont réutilisés depuis le POC avec leurs provenances ; aucune
preuve POC n’est attribuée aux nouveaux binaires. Les relevés du mode fixture
répètent son instantané synthétique initial ; la commande n’en modifie jamais l’état.

## Frontières du trajet

Le kit publie `in/<module>`, le vrai Hub valide et conserve la Value en RAM,
puis publie `val/<module>`. Les stamps module/génération/catalogue/séquence/
reçu/changé/source/qualité sont des métadonnées, pas une seconde Value. L’Event
historique est la seule sortie de compatibilité de cette même ingestion, sans
miroir `val→in` et sans double propriétaire pour History/Energy.

La socket `/api/modules-fixture/mqtt` parle MQTT4 sur WebSocket avec sous-protocole
`mqtt`. Elle exige une session humaine propriétaire valide et un Origin de même
hôte. Caller, session, principal et permis sont établis côté serveur ; les champs
origin/actor/role déclarés dans une demande sont refusés. Le présent et la santé
sont lus en RAM. La révocation est vérifiée à la socket et dans le permis vivant.

Une requête passe par `req`, le garde Hub et son unique endpoint CommandRequest,
puis `cmd`, l’encodeur fixture et `res`. Le Hub conserve la demande et le permis ;
ni Arc, closure ni Instant n’est sérialisé. L’échéance absolue n’est pas renouvelée.
Les marqueurs `$annule` prennent ici la forme versionnée `cancel` sur le sujet
`control/<module>` ; ils interdisent l’ancien identifiant même si cmd arrive après.
L’issue est **non_envoye/simulation**, sent=false et state_confirmed=false. Le
corps natif reste dans le harnais/encodeur ; aucun ordre n’est pris pour une mesure.
Une approbation retenue n’émet aucun cmd avant sa résolution ; le permis et la
génération sont réévalués lors de la remise. Octets déjà remis non rappelés,
issue acquise préservée, pas de prétention de permis physique distant qualifié.

G18 est préservé : les aides du Hub conservent leur application métier locale et
leurs commits, sans adaptateur externe fictif. Cette première socket ne leur ouvre
pas de nouvelle portée ; leurs routes existantes restent sous les droits et la
garde. Coffre, saisie privée, fenêtres ICS, médias et bibliothèques pures restent
hors du transport de valeurs. Une famille future doit qualifier sa propre émission.

## Bornes, reprise et arrêt

Topics stables : `moli/v1/{in,val,meta,cmd,control,res}/<module>` ; observateurs sur
32slots fixes `req/res/$observer_N`, avec époque aléatoire dans la charge. Réutiliser
un slot ne permet pas à une ancienne demande ou issue de changer de principal.
Tous les flux officiels sont non retained ; sessions propres, pas de reconnect ou
resubscribe automatique des commandes. Le présent est rechargé au Hub après
abonnement, jamais reconstruit à partir de retained du courtier.

Modules32, groupes8, observateurs32, demandes/réponses en vol64 ; file driver64
acquise, paquets courts4Kio, commandes fixture1Kio au plus,128identifiants
admis/révoqués par génération. L’épuisement refuse plutôt que d’évincer une fence.
Identités fixture fixes dans une vie du core, sans croissance par redémarrage ;
le retrait/remplacement général reste séparé. Descriptions froides64Kio au plus par module, blocs2048octets, huit observations
au plus attendent le bon catalogue. Pertes/queues pleines sont refus ou rupture,
aucun succès silencieux. Les générations et catalogues sont vérifiés avant usage.

Une liaison/hôte perdu rend uniquement ses points indisponibles et garde la
valeur passée et ses stamps. Un nouvel hôte doit annoncer une nouvelle incarnation ;
les observations et demandes de l’ancienne sont refusées sans arrêter le nouveau.
Une panne du courtier ferme V7 ; les pilotes legacy indépendants gardent leur vie.
Le master n’effectue aucun redémarrage/rejeu autonome. À l’arrêt : hôtes récoltés,
core durable attendu, courtier récolté ensuite. Un délai dépassé reste
StopIncomplete, pas Stopped ; aucun SIGKILL du core pour tenir le budget.
L’assemblage de processus exige actuellement Unix ; aucun support Windows qualifié.

## Validation

Les tests produit T01–T15 sont déclarés dans courtier, kit, runtime, API, master
et les trois cibles `modules_{vertical,topologies,compatibility}` de moli-os.
Le témoin de collecte `moli-v7-stop-fixture` exige la feature `contract-test` et
n’est pas un service livré. Les harnais exigent les exécutables du nouveau build,
leurs chemins/hashes/compiler-artifact JSON ; aucun vieux binaire POC par défaut.

Les verrous Cargo et npm sont résolus au dépôt. `sh scripts/check.sh` construit
les trois exécutables courants avant les essais d'assemblage, compile les cibles
optionnelles sous Clippy et exécute le témoin StateFile du master. Le contrôle
doit réussir hors réseau dans l'image de développement ; les tests et le build
web, ainsi que le contrôle i18n, restent des commandes distinctes.

Le témoin `modules_core_durable`, activé par `v7-image-contract`, exige une image
portant les vrais binaires à sa racine, une attestation vérifiée par le contrôleur
et un répertoire de preuves persistant. Son succès ne se déduit pas du garde-fou
ordinaire. Les mesures RSS/CPU et budgets du vrai produit assemblé, le navigateur
et les appareils réels restent à qualifier séparément.
La page technique `#/modules-fixture` est disponible seulement si le serveur annonce
le mode ; elle n’est ni le design26 ni une qualification de navigateur ou d’appareil.
