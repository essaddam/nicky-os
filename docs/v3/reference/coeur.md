# Le cœur : `moli-core` et `moli-runtime`

> Référence fonctionnelle reprise et raccordée à la V3. Les limites de qualification sont conservées.
> État transversal et écarts : [synthèse V3](../synthese.md).

Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.


Tout passe par le cœur. Il tient l'état de la maison en mémoire, vérifie chaque ordre, le
route vers le bon pilote, l'inscrit au journal et diffuse chaque changement. Il ne contient
aucune logique d'appareil (c'est le rôle des [pilotes](<pilotes.md>)) et aucun LLM.

## `moli-core` : le vocabulaire (aucune entrée/sortie)

| Type | Rôle |
|---|---|
| `InstanceId` | une instance de pilote (`hue`, `tuya`, `clim-salon`…) |
| `DeviceId` | `<instance>:<identifiant natif stable>` (`z2m:0x00158d…`, `hue:<uuid>`, `tuya:<devid>`). **Jamais dérivé d'un nom.** |
| `PointId` | `<device>/<clé>` (`hue:<uuid>/on`) : une valeur d'un appareil |
| `Device` | nom natif, fabricant, modèle, pièce native, membres (groupes Hue), `points` |
| `PointSpec` | clé, libellé, `kind` (`binary` / `numeric{min,max,step}` / `enum{values}` / `enum_code{catalogue,version,codes}` / `text`), accès lecture/écriture, unité, sémantique (`on_off`, `brightness`, `power`…) |
| `Value` | `Null`, `Bool`, `Int`, `Float`, `Text`, `EnumCode(u8)` ; `validate(kind, value)` refuse ce qui ne colle pas |
| `Label` | nom et pièce choisis par l'humain : **une étiquette ne change jamais une identité** |
| `Event` | `device_upserted`, `device_removed`, `state`, `availability`, `driver_status`, `label_changed`, `journal`, `approval_requested`, `approval_resolved`, `notice` |
| `Origin` | `ui`, `api`, `mcp`, `cli`, `system`, `assistant`, `automation` : par où arrive une action |

La sémantique explicite `diagnostic` décrit la santé technique de l'équipement lui-même :
charge, mémoire, durée de fonctionnement, trafic ou température de puce. Une mesure
ambiante garde sa sémantique physique (`temperature`, `humidity`…), même si elle provient
d'un équipement réseau. `diagnostic` ne se déduit jamais d'une clé ou d'une unité ; le
pilote ou le profil doit la déclarer. Les symboles de trafic `B`, `B/s`, `Mbit/s` restent
des `Unit::Other` et ne sont jamais des compteurs d'énergie.

### Sélections énumérées codées

`Kind::EnumCode` porte une référence de catalogue, sa version et un masque de
256 codes autorisés (32 octets fixes, sans allocation). `Value::EnumCode(u8)`
conserve la sélection sans chaîne et sans vue numérique : `as_f64()` retourne
`None`. Les catalogues natifs et leurs libellés restent à la frontière du
système, dans l’adaptateur et la description initiale. `Kind::Enum` demeure
compatible avec les pilotes historiques qui utilisent des valeurs textuelles.

Le code est sérialisé comme un entier JSON. Le lecteur générique garde cet
entier comme `Int` ; seule la validation contre un schéma `EnumCode` peut le
convertir en sélection typée. Une chaîne « 1 » n’est jamais convertie en code
par le cœur. Les anciens états mis en cache sans référence de catalogue ne
sont pas restaurés pour ce type. Un changement de référence ou de masque
invalide la sélection courante jusqu’au prochain état validé.

L’enveloppe `Value` reste de 24 octets et `Sample` de 32 octets sur la plateforme
64 bits mesurée : le code utilise un octet, sans prétendre ramener tout le
sample à un octet. L’historique utilise une catégorie distincte pour les codes ;
ils sont exclus des moyennes, extrema et autres calculs numériques.

## `moli-runtime` : le hub

`Hub` est un handle clonable (`Arc`) partagé par tout le monde.

- **Modèle** : appareils, états (`Sample { value, ts }`), étiquettes, sources d'images des
  caméras. Lu sous `RwLock` ; ⚠️ ne jamais reprendre le verrou qu'on tient déjà en lecture
  (blocage total déjà vécu).
- **Bus** : `broadcast` d'`Event`. Un état n'est émis **que s'il change**. Un abonné trop lent
  reçoit un nouvel instantané au lieu de bloquer les autres (SSE). Les consommateurs qui
  ordonnent un consentement face aux événements retardés utilisent
  `subscribe_with_position()` et `event_position()` : émission et abonnement partagent un
  compteur local au hub ; le lecteur avance d’un par événement et de `n` sur `Lagged(n)`.
  Les messages d’`Event` et les flux REST/SSE restent identiques.
- **Commandes** : `hub.command(point, value, origin, actor)` → validation contre le
  `PointSpec` (lecture seule, valeur invalide : refus) → **garde** → envoi au pilote
  (délai 5 s) → journal. La confirmation arrive ensuite comme un événement `state`. Un appelant
  qui abandonne (client parti, tâche annulée) : si l'ordre attendait encore dans la file du
  pilote, il est abandonné avec lui et ne s'exécute jamais ; si le pilote l'avait déjà pris,
  `CommandRequest::abandoned()` le lui dit jusqu'à l'envoi (un ordre pas encore parti ne part
  plus), et la réponse est attendue quand même et journalisée. Si cette attente est elle-même
  interrompue (arrêt du runtime), la ligne est écrite à sa destruction : la réponse si elle est
  arrivée, sinon « résultat inconnu ». Toujours une seule ligne (commande directe comme demande
  libérée par un humain). Prise et abandon sont tranchés de façon atomique
  (`CommandRequest::claim`).
- **Superviseur** : chaque pilote tourne dans sa tâche ; à chaque échec, sa file de commandes
  est vidée et ses appareils passent hors ligne ; un `panic` est capturé, relance avec
  attente croissante, statut exposé (`starting`, `running`, `waiting{reason}`, `backoff`,
  `stopped`). Une panne de pilote n'emporte jamais le cœur.
- **Journal** : chaque écriture (commande, étiquette, décision d'approbation, appareil
  retrouvé à une autre adresse) avec origine,
  acteur déclaré (borné à 64 caractères) et résultat ; persistant (`data/journal.jsonl`,
  réécrit avec ses 2 000 dernières lignes au-delà de 8 Mio) ; les échecs d'écriture sur
  disque sont comptés et visibles dans `/api/health` (`journal_failures`).
- **Persistance** : `data/labels.toml` (étiquettes), `data/state.json` (dernières valeurs,
  rejouées au démarrage avec leur horodatage d'origine), écritures périodiques ;
  `data/addresses.json` (où chaque pilote a joint son appareil, sa MAC, son identité : de quoi
  le retrouver si la box lui donne une autre adresse ; seulement appris : hors des sauvegardes,
  perdu il se réapprend).
  `DriverCtx::known_address`, `remember_address`, `moved` (journal), `known_devices`
  (appareils publiés avant un redémarrage).
- **Notices** : `hub.notice(...)` diffuse un message pour la maison (automatismes) : toast
  dans le dashboard.
- **Statistiques** : appareils, valeurs, pilotes, `rss_bytes` (lu dans `/proc/self/status`),
  uptime.

## La garde (`moli-runtime/src/guard.rs`)

Règle posée dès le premier jour : **là où dort un enfant, aucun agent ne touche à rien sans
un humain.**

- `protected_rooms` (dans `[guard]` de `moli.toml`) : par exemple « Chambre des enfants »,
  plus les autres noms que Hue ou HA donnent à la même pièce. Comparaison sans accents ni
  casse ; un appareil est protégé si **l'une** de ses pièces (étiquette ou pièce native,
  ou celles des membres d'un groupe) l'est.
- `quiet_hours` : une plage horaire (par exemple 21 h → 7 h 30, fuseau de la config), pour
  toutes les pièces ou celles listées dans `rooms`.
- **Commandes de machine** (sémantique `control` : mettre en pause ou annuler une impression
  3D) : retenues pour un humain **quelle que soit la pièce** dès que l'origine n'est pas de
  confiance (`hub.rs`, `sensitive`). Une impression ratée ou un plateau abîmé ne se rattrape
  pas : un agent propose, un humain décide.
- **Ouvrir une porte** (sémantique `lock` : déverrouiller une serrure, tirer son pêne) : retenu
  pour un humain **quelle que soit la pièce**, avec les mêmes origines que les machines
  (`hub.rs`, `sensitive`). Verrouiller passe. Un point `lock` lisible est le pêne (`true` =
  verrouillé : écrire `true` verrouille, toute autre valeur ouvre) ; un point `lock` en écriture
  seule ouvre à chaque écriture (gâche, ouvre-porte). Un automatisme validé par un humain peut
  ouvrir : c'est l'intention de cet humain.
- Origines de confiance (jamais retenues) : `ui` (le dashboard avec une session PIN),
  `system`, `automation` (un automatisme validé par un humain = son intention).
- `household` (le dashboard du foyer **sans** code, mode `dashboard = "trusted"` : réseau
  local ou personne reconnue par Cloudflare Access) : obéi partout, heures calmes comprises,
  **sauf** dans une pièce protégée, sur une machine (`control`) et pour sortir un appareil
  d'une pièce protégée, où il est retenu comme un agent. N'importe quel programme du réseau
  peut se dire « dashboard » : seul le code le prouve. Le dashboard Maison ouvre alors la
  feuille du code, puis libère l'ordre.
- Les autres (`api`, `mcp`, `cli`, `assistant`) dans une pièce protégée ou en heures calmes :
  l'ordre **n'est pas exécuté**, il devient une **demande d'approbation** (202 + id), qui
  expire en 10 min. Seul un humain la libère (`/api/approvals/{id}`, en nommant le point).
- Une pièce protégée qui ne correspond plus à aucun appareil (renommée) est **signalée**
  (dashboard, santé, MCP, log) : une protection qui ne s'applique plus ne doit pas passer
  inaperçue.
- Un agent ne peut pas sortir un appareil d'une pièce protégée en changeant son étiquette,
  ni renommer un appareil déjà nommé (il peut nommer un appareil sans nom). Avant de valider
  un automatisme, l'éditeur montre pour chaque appareil renommé son nom d'origine et son
  identifiant.

## Sessions humaines (`moli-api/src/session.rs`)

La famille commande sans code depuis le dashboard (décision D0), hors des pièces protégées
et des machines (resserré le 12 oct.). « Humain » au sens fort (valider un automatisme,
libérer ce qu'un agent a demandé, commander une chambre, voir sa caméra) = un
cookie de session obtenu avec le code **`MOLI_UI_PIN`** (ou `MOLI_UI_PIN_FILE` : de
préférence un fichier tmpfs livré par un gestionnaire de secrets). Lié à l'appelant
(adresse sur le réseau local, e-mail via Cloudflare Access), valable 30 jours, tous invalidés si le PIN change. Échecs comptés
par appelant : verrouillage 15 min qui double jusqu'à 24 h. Sans PIN configuré, personne
n'est humain (sûr par défaut), sauf l'installation d'une maison neuve (code d'installation dans
les journaux, voir [installation.md](<../exploitation/installation.md>)). Détail : [api.md § 1.2 bis et 1.3](<api.md>).

## Le coffre des secrets (`moli-runtime/src/secrets.rs`)

- `data/secrets.enc`, chiffré (ChaCha20-Poly1305 via `ring`), espace de noms par instance
  (`hue/app_key`, `tuya/<devid>`, `assistant/api_key`, `automations/telegram_webhook`…).
- Clé maître (64 chiffres hexadécimaux) : lue dans le fichier nommé par
  `MOLI_MASTER_KEY_FILE` (de préférence un fichier tmpfs, monté en lecture seule dans le
  conteneur), sinon dans `MOLI_MASTER_KEY`. Elle vit dans un gestionnaire de secrets, jamais
  sur le disque de Moli (voir [exploitation.md](<../exploitation/operations.md>)). ⚠️ **Ne jamais la
  régénérer** : le coffre deviendrait illisible.
- Écriture : `… | docker exec -i moli-os /moli-os secrets set <instance> <nom>` : **toujours
  par un tube**, jamais au clavier (refusé), jamais affiché. Le coffre relit le fichier avant
  d'écrire (Moli peut tourner pendant l'écriture) ; la valeur est prise en compte au
  redémarrage.
- Le helper atomique partagé synchronise le fichier temporaire avant le renommage,
  puis son répertoire. Toute erreur, y compris la synchronisation du répertoire
  après renommage, est propagée : le coffre n'active pas la nouvelle valeur en mémoire.
  Après une telle erreur, le fichier peut déjà contenir la nouvelle version ; le
  succès de la sauvegarde n'est pas acquis et le pilote doit attendre une intervention.
- Les secrets repris d'une installation Home Assistant passent de la même façon : par tube,
  sans jamais apparaître.

## Images des caméras (`moli-runtime/src/media.rs`)

Un pilote fournit une `SnapshotSource` par caméra (`ctx.provide_snapshots`). `hub.camera_image`
l'appelle (20 s maxi) sans tenir de verrou. Une caméra d'une pièce protégée n'est montrée
**qu'à une session humaine** ; l'outil MCP la refuse toujours ; l'assistant ne voit jamais
d'images.

## Tests

`engine/moli-runtime/tests/hub.rs` : pilote factice (prise), aller-retour de commande, panic
capturé, étiquettes persistantes, cache d'état, garde (pièces, heures calmes, approbations).
