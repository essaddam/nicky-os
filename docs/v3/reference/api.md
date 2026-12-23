# Surfaces externes : REST, SSE, MCP, CLI (`modules/api/moli-api`, `apps/server/moli-os`)

> Référence fonctionnelle reprise et raccordée à la V3. Les limites de qualification sont conservées.
> État transversal et écarts : [synthèse V3](../synthese.md).

Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.


Référence de tout ce qu'un humain, un script ou un agent peut appeler de l'extérieur.
Sources : `modules/api/moli-api/src/*.rs`, `engine/moli-core/src/event.rs`,
`engine/moli-runtime/src/{hub.rs,guard.rs}`, `apps/server/moli-os/src/{main.rs,config.rs}`.
Les autres composants sont décrits à côté : [automatismes.md](<automatismes.md>),
[moli.md](<moli.md>), [historique-energie.md](<historique-energie.md>), [dashboard.md](<dashboard.md>).

Conventions de ce document : tous les horodatages sont en **millisecondes depuis l'epoch**
(UTC) ; un « point » s'écrit `<device_id>/<clé>` (ex. `z2m:0x00124b0000000001/state`) ; un
`device_id` s'écrit `<instance>:<id natif>` (le `/` y est interdit, remplacé par `_`).

---

## 1. Principes

### 1.1 Un seul routeur, un seul port

`modules/api/moli-api/src/lib.rs` (`router()`) sert **toutes** les surfaces sur le même port
(`[server] listen`, défaut `0.0.0.0:8790`) :

| Préfixe | Surface |
|---|---|
| `/api/*` | REST (JSON) |
| `/api/events`, `/api/automations/live` | flux SSE (server-sent events) |
| `/mcp` | Model Context Protocol, transport « streamable HTTP » (rmcp) |
| tout le reste | dashboard Svelte embarqué dans le binaire (`clients/web/dist`, repli SPA sur `index.html`) ; un chemin `/api/...` inconnu répond `404` sans corps |

Détails transverses :

- HTTP/1.1 uniquement (axum compilé avec la seule fonctionnalité `http1`), compression
  gzip/brotli sur les réponses.
- Pas d'en-têtes CORS. Les routes JSON exigent `content-type: application/json` (sinon
  `415`, rejet natif d'axum) : avec le cookie `SameSite=Strict`, c'est ce qui empêche une
  page web étrangère d'écrire dans la maison (CSRF).
- Taille de corps : **256 Ko** pour tout le JSON ; 4 Mo pour `/api/assistant/listen`
  (voix) et `/api/automations/import` (export HA). Au-delà : `413`.
- Bornes : un point fait au plus 256 caractères, un acteur déclaré 64 (au journal, sans
  caractère de contrôle), un texte de valeur 4 000 (`MAX_TEXT`) ; une commande hors bornes
  est refusée et journalisée sans son contenu.
- **Débit** (`limit.rs`), par appelant et par tranche de 10 s, sur ce qui écrit seulement :
  `POST /api/command` et `PUT /api/labels/*` 30 (100 depuis le dashboard, un curseur envoie
  beaucoup de valeurs), `POST /api/approvals/*` 30, `POST /mcp` 120. Au-delà : `429`.
- Demandes d'autorisation : 50 en attente au plus ; une nouvelle demande pour le même point
  et la même origine remplace l'ancienne (la carte affichée est toujours la dernière).
- À l'arrêt (SIGTERM / Ctrl-C), les flux SSE se ferment : l'arrêt n'attend jamais un
  tableau de bord ouvert.
- Il n'y a **pas d'authentification en lecture** : tout client qui passe la garde `Host`
  lit l'état, le journal, l'historique, l'énergie. Seules certaines écritures exigent un
  humain (voir 1.3). Exception : le statut d'autorisation Netatmo exige aussi une session PIN
  (`GET /api/plugins/netatmo`, § 2.1 ter).

### 1.2 Garde `Host` (anti DNS-rebinding)

`modules/api/moli-api/src/guard.rs`, middleware posé sur **chaque** route (REST, SSE, MCP,
dashboard). Une page web peut faire envoyer des requêtes à ce serveur par un navigateur du
réseau local, mais ne peut pas forger l'en-tête `Host`.

- Acceptés : `localhost`, `127.0.0.1`, `::1`, toute adresse IP écrite telle quelle (le
  rebinding DNS passe par un **nom** que l'attaquant contrôle, jamais par une IP), plus chaque
  entrée de `[server] allowed_hosts` dans `moli.toml`.
- Comparaison insensible à la casse, port retiré des deux côtés (`maison.lan:8790`,
  `[fe80::1]:8790` et `maison.lan` sont équivalents).
- `Host` absent ou inconnu : `403` texte brut `host not allowed (add it to
  server.allowed_hosts)`.
- La validation d'hôte propre à rmcp est désactivée (`disable_allowed_hosts()`) : c'est
  cette garde unique qui protège aussi `/mcp`.

Ce n'est pas une authentification : c'est une protection contre les sites tiers.

### 1.2 bis Qui appelle (`modules/api/moli-api/src/caller.rs`, `access.rs`)

Juste derrière la garde `Host`, le middleware `identify` établit **une fois par requête**
qui est au bout du fil (`Caller`) :

| `via` | Quand | Clé de session (`Caller::key`) |
|---|---|---|
| `local` | client en boucle locale, **sans** en-tête Cloudflare | l'adresse |
| `lan` | adresse privée, lien local ou ULA (IPv4 mappée ramenée en IPv4) | l'adresse |
| `access` | requête venue par le tunnel (en-têtes `cf-ray` / `cf-connecting-ip` **depuis la machine elle-même**) **et** assertion `Cf-Access-Jwt-Assertion` valide : signature RS256 vérifiée contre les clés publiques de l'équipe (`https://<team>.cloudflareaccess.com/cdn-cgi/access/certs`, rafraîchies au plus une fois par minute, gardées si Cloudflare est injoignable), audience = l'application, émetteur = l'équipe, non expirée (60 s de tolérance), e-mail présent | `access:<e-mail>` |
| `outside` | tout le reste : tunnel sans assertion valide, adresse publique, appareil du réseau qui imite Cloudflare. **Refusé (403) sur toutes les routes.** | `cf:<ip>` ou l'adresse réelle |

Le tunnel se termine sur la machine elle-même : sans assertion valide, une requête venue
par Cloudflare est une **inconnue**, jamais `local` ni `cli`. Sans `[server.access]`
dans `moli.toml`, personne n'est reconnu par Cloudflare. Les en-têtes de Cloudflare ne
comptent que venus de la machine elle-même (le tunnel) : un appareil du réseau local qui
en ajoute est une inconnue, refusée, et sa clé reste son adresse réelle (il ne peut pas
s'en choisir une pour échapper au blocage du PIN). Exemple : `maison.example.org`, une
application Access dont la politique n'admet que les e-mails du foyer.

### 1.3 Origine d'une action

Chaque écriture porte une `Origin` (`engine/moli-core/src/event.rs`), décidée **par le
serveur**, jamais déclarée librement :

| Origine | Attribuée quand | Surface |
|---|---|---|
| `ui` | en-tête `x-moli-origin: ui` **et** une session humaine valide (cookie `moli_session` ouvert par PIN, même `Caller::key`, moins de 30 jours) | dashboard |
| `household` | en-tête `x-moli-origin: ui` **sans** session, depuis le foyer (`lan`, `local`, `access`), si `[guard] dashboard = "trusted"` (défaut). N'importe quel programme du réseau peut l'envoyer : la garde le traite comme une personne **sauf** dans une pièce protégée, sur un point `Control` (machine) et pour sortir un appareil d'une pièce protégée, où l'ordre attend le code (202). Les heures calmes ne le retiennent pas | dashboard sans code |
| `cli` | en-tête `x-moli-origin: cli` **et** `via = local` (jamais à travers le tunnel) | scripts sur la machine |
| `api` | tout le reste en REST : pas d'en-tête, valeur inconnue, `ui` sans session, `cli` depuis le réseau, `mcp`… | scripts, applications |
| `mcp` | tout appel d'outil MCP | agents |
| `assistant` | ordres donnés par Moli pendant `POST /api/assistant`, **quel que soit** l'interlocuteur (acteur `Moli`) | conversation du dashboard |
| `automation` | actions d'un automatisme dont un humain a validé cette version exacte (acteur = nom de l'automatisme) | moteur d'automatismes |
| `system` | expiration d'un ordre retenu, opérations internes | cœur |

La fonction `origin()` de `modules/api/moli-api/src/rest.rs` s'applique à
`POST /api/command`, `POST /api/ambiance`, `PUT /api/labels/{id}`, à l'impression et au
lancement d'un automatisme (acteur au journal, pour `ui` et `household` : `tableau de bord
(<e-mail ou adresse>)`, établi par le serveur ; un `actor` envoyé par le client n'est
gardé que pour les autres origines). **Ce qui engage** exige une session humaine (PIN),
même depuis un dashboard de confiance : `POST /api/approvals/{id}` (libérer ce qu'un agent
a demandé), valider / allumer / restaurer / supprimer un automatisme, l'image d'une caméra
de pièce protégée, une pièce protégée ou une machine. Lancer un automatisme validé sans
code n'est permis que si aucune de ses actions n'atteint une pièce protégée ou une
machine. Décision D0 du 3 oct., resserrée le 12 oct. : la famille commande sans code hors
des pièces protégées ; le PIN sert à valider, à autoriser, et pour les chambres. Sur le
tableau de bord Maison, un ordre retenu ouvre la feuille du code ; une fois le code tapé
(session de 30 jours sur ce navigateur), tout passe directement.

**Navigateurs** (`modules/api/moli-api/src/guard.rs`) : une écriture (`POST`, `PUT`, `DELETE`…)
dont l'en-tête `Origin` désigne un autre hôte, ou que le navigateur marque `Sec-Fetch-Site:
cross-site`/`same-site`, est refusée (403). Chaque réponse porte `X-Frame-Options: DENY`,
`Content-Security-Policy: frame-ancestors 'none'`, `X-Content-Type-Options: nosniff` et,
sous `/api/`, `Cache-Control: no-store` quand la route n'en dit pas d'autre.

`GET /api/session` renvoie `human`, `pin_configured`, `locked`, et aussi `trusted` (ce
dashboard commande sans code), `via` et `who` (l'e-mail reconnu par Access).

**Sessions humaines** (`modules/api/moli-api/src/session.rs`) :

- Le code : celui choisi dans le tableau de bord (gardé chiffré, il l'emporte), sinon
  `MOLI_UI_PIN` ou `MOLI_UI_PIN_FILE`, jamais dans un fichier de config. Moins de 4 caractères :
  sessions humaines désactivées (personne n'est humain, les ordres retenus ne peuvent
  qu'expirer).
- Une maison **qui n'a jamais eu de code** (aucun choisi, rien dans l'environnement, aucune
  session jamais gardée), avec un coffre : un code d'installation à usage unique, valable une
  heure, écrit dans les journaux ; `POST /api/session/setup {code, pin}` choisit le code de la
  maison (6 chiffres au moins sans propriétaire Access, 4 sinon) et ouvre la session ; la
  maison en est avertie. Une maison qui a perdu son code ne se rouvre jamais ainsi.
- Changer le code (`PUT /api/session/pin {pin, current?}`) : le propriétaire Access librement ;
  dans une maison sans propriétaire, quiconque prouve le code actuel (mêmes verrous). La
  maison en est avertie, toutes les sessions se ferment.
- Cookie `moli_session` : `HttpOnly; SameSite=Strict; Path=/; Max-Age=2592000` (30 jours),
  lié à la clé de l'appelant qui l'a ouvert : son adresse sur le réseau local, son e-mail
  à travers Access (l'adresse publique d'un téléphone change sans arrêt). Un cookie volé
  est inutile ailleurs.
- Seul le SHA-256 du jeton est conservé, dans le coffre chiffré (`core/ui_sessions`), avec
  une empreinte du PIN : changer le PIN ferme toutes les sessions. 20 sessions au plus
  (la plus ancienne est évincée).
- 5 échecs depuis un même appelant : blocage 15 min, doublé à chaque récidive jusqu'à
  24 h. Le blocage est **par appelant** : un agent ne peut pas deviner le PIN.
- En plus, **20 codes faux en une heure depuis le foyer** (réseau de la maison, cette
  machine, Access) suspendent une heure la connexion par code du foyer, avec un avis (les
  commandes du foyer, elles, marchent toujours) : personne ne devine le code en changeant
  d'adresse. Internet (mots de passe, invitations, personnes connectées de là) a son propre
  budget de 20, avec son avis, et ne suspend jamais le code du foyer. Une session déjà
  ouverte n'est jamais touchée.
- Débits : `/api/session` 10 essais / 10 s par appelant ; Moli (`/api/assistant`) et les
  images de plan 20 / 10 s. Le budget large du tableau de bord (100 commandes / 10 s) ne
  vaut que pour le foyer, pas pour un simple en-tête.

### 1.4 Qui la garde croit

`engine/moli-runtime/src/guard.rs` (`GuardPolicy::check`). La politique vit dans
`[guard]` de `moli.toml`, éditée par des humains seulement : aucune surface ne la modifie.

| Origine | Verdict |
|---|---|
| `ui`, `system`, `automation` | toujours obéi |
| `api`, `mcp`, `cli`, `assistant` | **retenu** (approbation humaine) si l'une des règles ci-dessous s'applique, sinon exécuté |

Règles, dans l'ordre :

1. **Pièce protégée** (`protected_rooms`) : l'appareil, ou un membre s'il s'agit d'un
   groupe, est dans une pièce protégée. Toutes ses pièces comptent : l'étiquette de
   l'utilisateur **et** la pièce native (Hue…). Comparaison insensible à la casse, aux
   espaces multiples et aux accents (« chambre bebe » = « Chambre bébé »).
   Raison affichée : `pièce protégée (<pièce>)`.
2. **Appareil sans pièce** (`protect_unassigned = true`) : raison `appareil sans pièce
   connue`.
3. **Heures calmes** (`quiet_hours` : `from`, `to` en `HH:MM`, `timezone` IANA, `rooms`
   facultatif ; liste vide = toute la maison) : la fenêtre peut passer minuit, `from == to`
   = toute la journée, l'heure d'été est suivie. Raison `heures calmes (21:00 → 07:30)`.

Règles annexes :

- **Étiquettes** : une origine autre que `ui`/`system` ne peut pas changer la **pièce**
  d'un appareil situé dans une pièce protégée, sans pièce (si `protect_unassigned`), ou
  dans une pièce visée par des heures calmes ciblées (sinon un agent renommerait la pièce
  d'une lampe de chambre, puis la commanderait). **Nom** : un agent peut nommer un appareil
  qui n'en a pas encore (onboarding), jamais **renommer** un appareil déjà nommé (la phrase
  qu'un humain valide parle de ce nom). Refus : `403`. Nom et pièce sont nettoyés (pas de
  caractère de contrôle, espaces simples) et bornés à 60 caractères (`MAX_LABEL`).
- **Images** : caméra dans une pièce protégée = image réservée à une session humaine
  (REST) et toujours refusée en MCP. Les heures calmes et `protect_unassigned` ne
  s'appliquent pas aux images (voir § 7).
- **Pièces protégées orphelines** : une pièce protégée qui ne correspond à aucun appareil
  est signalée dans `guard.unmatched_protected_rooms` et dans les logs (protection qui ne
  s'applique plus, après un renommage côté Hue par exemple).

### 1.5 Ordres retenus et approbation humaine

Chemin d'une commande (`Hub::command`, `engine/moli-runtime/src/hub.rs`) :

1. **Validation d'abord** : le point existe, il est inscriptible, la valeur respecte sa
   spécification (type, bornes, valeurs d'énumération ; les nombres sont normalisés en
   flottant). Une valeur invalide est refusée même dans une pièce protégée.
2. **Garde** : si la commande doit être retenue, une demande est créée :
   - `id` unique, jamais réutilisé d'un redémarrage à l'autre (≥ horodatage ms courant) ;
   - `expires` = +10 minutes ;
   - nom de l'appareil, nom natif et pièces **figés au moment de la demande** (renommer
     l'appareil ensuite ne déguise pas ce que l'humain approuve) ;
   - événement `approval_requested`, entrée de journal au résultat `pending`.

   Réponse REST : **`202 Accepted`** `{"ok": false, "pending": <id>, "reason": "..."}`.
   Réponse MCP : succès avec `status: "awaiting_human_approval"` (voir § 4).
3. **Sinon** : envoi au pilote propriétaire, attente de sa réponse (5 s), entrée de
   journal. Le pilote confirme l'**envoi** ; la confirmation d'état arrive par l'événement
   `state` suivant.

Décision humaine : `POST /api/approvals/{id}` avec `x-moli-origin: ui`, le cookie de
session, et le corps `{"approve": true|false, "point": "<point affiché sur la carte>"}`.

| Contrôle | Échec |
|---|---|
| origine `ui` (session valide, même IP) | `403` `only a human, from the dashboard, can decide` |
| la demande existe encore | `410` `unknown or already decided request` |
| le point envoyé est celui de la demande | `409` `this request is about another point than the one shown` |
| la demande n'a pas expiré | `410` `request expired` |
| (approuvée) l'ordre part maintenant | erreurs de commande (`422`, `503`, `504`, `502`…), demande consommée quand même |

Puis événement `approval_resolved` et entrée de journal `approval` (origine `ui`, acteur
`tableau de bord`). Toutes les 15 s, la maintenance expire les demandes échues
(`decision: "expired"`, origine `system`). Les demandes en attente vivent **en mémoire** :
un redémarrage les efface.

### 1.6 Journal

Toute écriture est journalisée, réussie ou non (`JournalEntry`, `engine/moli-core/src/event.rs`) :
**qui** (`origin` + `actor`), **par quelle surface** (`origin`), **quoi** (`action`),
**résultat** (`outcome`), durée.

| Champ | Type | Sens |
|---|---|---|
| `id` | entier | croissant, continu après redémarrage |
| `ts` | ms | fin de l'opération |
| `origin` | `ui` `api` `mcp` `cli` `system` `assistant` `automation` | surface |
| `actor` | texte, facultatif | nom déclaré (corps REST `actor`, paramètre MCP `actor`, `Moli`, nom d'automatisme, `tableau de bord`) |
| `action` | objet, voir ci-dessous | quoi |
| `outcome` | `{"result":"ok"}`, `{"result":"err","error":"…"}`, `{"result":"pending","error":"en attente d'autorisation humaine #<id> : <raison>"}` | résultat |
| `duration_ms` | entier | durée |
| `correlation` | texte, facultatif | identité de la requête ou occurrence source, propagée aux actions du graphe |

`action` (étiqueté par `kind`) :

- `{"kind":"command","point":"…","value":…}`
- `{"kind":"occurrence","point":"…","occurrence":{"source":"<hex32>","sequence":1},"status":"published|replayed|ambiguous"}` : publication, réessai déjà transmis ou résultat non confirmé ; aucun rejeu implicite
- `{"kind":"label","device":"…","label":{"name":"…","room":"…"}}` (label vide si refus)
- `{"kind":"approval","request":<id>,"point":"…","value":…,"decision":"approved|denied|expired"}`

Stockage : `data/journal.jsonl` (ajout seul) + les 500 dernières entrées en mémoire.
Lecture : `GET /api/journal`, outil MCP `get_journal`, événements SSE `journal`.

---

## 2. REST

Base : `http://<hôte>:8790`. Corps et réponses en JSON. Les erreurs émises par les
handlers ont la forme `{"error": "<message>"}` ; les rejets d'extracteurs axum (JSON mal
formé, champ manquant, requête invalide) répondent en **texte brut** (`400`, `415`,
`422`).

Légende « Accès » : **libre** = aucune condition au-delà de la garde `Host` ;
**humain** = session humaine valide (cookie `moli_session` depuis la même IP).

### 2.1 Tableau de toutes les routes

**État, appareils, système**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/health` | libre | aucune | `{name:"moli-os", version, stats, guard, drivers, journal_failures}`, et `recent` = `{selected, available, error, archive}` si le stockage récent Turso est choisi, sans aucun accès à la base | aucune |
| GET | `/api/devices` | libre ; un invité : ses pièces seulement (§ 3.1) | aucune | `Snapshot` : `{devices:[DeviceView], drivers:[DriverView], approvals:[ApprovalRequest], guard}` | aucune |
| GET | `/api/devices/{id}` | libre ; un invité : ses pièces seulement | `id` = device_id | `DeviceView` | `404` unknown device ; `403` invité, hors de ses pièces |
| GET | `/api/devices/{id}/snapshot` | libre ; **humain** si la caméra est dans une pièce protégée | aucune | image brute, `content-type` de la caméra, `cache-control: no-store` | `403` pièce protégée ; `404` appareil inconnu / pas une caméra ; `502` pas d'image en 20 s ou échec |
| GET | `/api/home` | libre | aucune | contenu de `data/home.json` (disposition du dashboard famille), `{}` si absent | `500` JSON invalide |
| GET | `/api/system` | libre | aucune | `{version, stats, drivers, bricks, surfaces, perf, coverage}` (carte du système, § 2.3) | aucune |
| GET | `/api/bench` | libre | aucune | `data/bench.json` tel quel (comparaison avec Home Assistant, écrite par un script côté hôte, hors de ce dépôt) | `404` no comparison available yet |

**Commandes, étiquettes, approbations, journal**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/plugins/netatmo` | **session PIN** | aucune | `{instances:[{instance,status}]}` sans identifiant d'application ni jeton | `403` |
| POST | `/api/plugins/netatmo/{instance}/authorize` | **session PIN**, origine configurée | `{}` (≤ 8 Kio) | `{url,expires_in:600}`, URL de consentement éphémère | `403`, `404`, `409`, `410`, `413`, `422`, `503` |
| GET, HEAD | `/api/plugins/netatmo/{instance}/callback` | retour public statique, garde `Host` conservée | requête ≤ 8192 caractères, jamais reflétée | HTML traduit, `no-store`, `no-referrer`, CSP stricte | `414`, `422` |
| POST | `/api/plugins/netatmo/{instance}/callback` | **même session PIN** que l'autorisation, même origine | `{code,state}` (≤ 8 Kio) | `{connected:true}` après sauvegarde durable du couple de jetons | `403`, `404`, `409`, `410`, `413`, `422`, `429`, `502`, `503` |
| GET, HEAD | `/api/plugins/netatmo/callback.css`, `/api/plugins/netatmo/callback.js` | ressources publiques statiques, garde `Host` conservée | aucune | CSS / JS statiques, `no-store` | aucune |
| GET | `/api/integrations/tuya-cloud` | libre | aucune | `{instances:[{instance, configured}]}` (jamais les clés) | aucune |
| PUT | `/api/integrations/tuya-cloud` | **humain** | `{access_id, access_secret, instance?}` (lettres et chiffres) | `{stored, instance}` ; le pilote redémarre avec elles en moins d'une minute | `403` ; `404` pas de pilote tuya ; `422` pas des clés Tuya ; `500` coffre |
| GET | `/api/ambiances` | libre | aucune | `[{id, name, icon, colors:["#rrggbb"], white (K), brightness (%), effect?}]` (`modules/lighting/moli-ambiance`) | aucune |
| POST | `/api/ambiance` | libre ; chaque ordre passe par la garde comme `/api/command` | `{lights:[id…] (1 → 32, un groupe vaut ses membres), ambiance? \| color? ("#rrggbb") \| white? (1500 → 10000 K), actor?}` | `{done:[id], held:[{device, point, approval, reason}], failed:[{device, error}], skipped:[id]}` | `400` ; `404` ambiance inconnue |
| POST | `/api/command` | libre ; origine via `x-moli-origin` (§ 1.3) | `{point, value, actor?, request_id?}` ; bouton : `value:null` | `200 {ok:true}` ; **`202 {ok:false, pending:<id>, reason}`** si retenu | `404` point inconnu ; `403` lecture seule ; `422` valeur/identité invalide ; `409` identité conflictuelle/ancienne ou appui non confirmé ; `503` pilote/file/capacité ; `500` état d'occurrence illisible/non inscriptible ; `504` délai ; `502` pilote |
| PUT | `/api/labels/{id}` | libre ; changer la pièce d'un appareil gardé exige `ui` | `{name?, room?}` : absent = inchangé, `""` = effacé | `Label` `{name?, room?}` | `404` unknown device ; `403` changement de pièce gardé ; `500` écriture de `labels.toml` |
| GET | `/api/journal` | libre | `?limit=` (défaut 100) | `[JournalEntry]`, plus récent d'abord (500 au plus en mémoire) | `400` requête invalide |
| GET | `/api/approvals` | libre ; un invité : ses pièces seulement | aucune | `[ApprovalRequest]`, plus ancien d'abord | aucune |
| POST | `/api/approvals/{id}` | **humain** + `x-moli-origin: ui` | `{approve: bool, point}` | `{ok:true}` | `403` ; `409` mauvais point ; `410` inconnue / expirée ; erreurs de commande si l'ordre approuvé échoue ; `400` id non numérique |

**Session humaine**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/session` | libre | cookie éventuel | `{human, pin_configured, locked}` (`locked` = cette IP est bloquée) | aucune |
| POST | `/api/session` | libre | `{pin}` | `{human:true}` + `Set-Cookie: moli_session=…` | `401` code incorrect ; `429` trop d'essais depuis cet appareil ; `503` aucun PIN configuré |
| DELETE | `/api/session` | libre | cookie | `{human:false}` + cookie effacé (`Max-Age=0`) | aucune |

**Historique et énergie**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/history` | libre ; un invité : les points de ses pièces | `?point=` (obligatoire), `hours` (défaut 24, borné 1 min → 366 j), `points` (défaut 300, borné 10 → 2 000) | `Series` (§ 2.3) | `404` history is disabled ; `400` requête ; `403` invité, hors de ses pièces ; `500` |
| GET | `/api/history/retention` | foyer (pas les invités) | — | `{filter, configured, last_validation, reduction}` : la politique configurée, la dernière réduction validée (quand, qui, points, lignes) et celle qui attend une personne (`rows`, `points`, `from`, `to`, `top`), comptée maintenant (`resume` signale une reprise après suspension, notamment après arrêt brutal) : ce plan est le seul qu'une validation applique | `404` history is disabled ; `500` |
| POST | `/api/history/retention/validate` | **session PIN** (même tableau de confiance) ; refusé aux invités | `{at, fingerprint}` de la réduction affichée | `{ok, removed}` : le plan affiché est appliqué, rien de plus | `403` sans code ; `409` aucune réduction, décompte remplacé, plancher ou génération de suspension changés ; `410` décompte de plus de 15 min ; `404` history is disabled |
| GET | `/api/energy` | libre | aucune | `Summary` : puissance instantanée, aujourd'hui, hier, mois, projection, mois dernier, par compteur | `404` no [energy] meters configured ; `500` |
| GET | `/api/energy/series` | libre | `?step=hour\|day\|month` (obligatoire), `count` (défaut 24 / 30 / 12 ; borné 1 → 8 784 / 3 660 / 600) | `Report` `{step, from, to, currency, timezone, meters, buckets:[{start, meters:{<id>:{kwh, cost?}}}]}` | `400` pas invalide ; `404` ; `500` |
| GET | `/api/weather/forecast` | libre | aucune | Prévisions Open-Meteo (gardées 15 min) : `{timezone, utc_offset_seconds, hourly:{time, temperature_2m, weather_code, precipitation_probability, precipitation, cloud_cover, wind_speed_10m, is_day}, daily:{time, weather_code, temperature_2m_max/min, precipitation_sum, precipitation_probability_max, wind_speed_10m_max, sunrise, sunset}}` : 25 heures, 7 jours | `404` maison sans position ; `502` |
| GET | `/api/weather/map` | libre | aucune | Carte météo, 400 × 300 km autour de la maison (centre arrondi au dixième de degré) : `{area:{south, west, north, east}, house:[x, y] (0..1), km:[400, 300], weather:{grid:[12, 9], hours, utc_offset_seconds, u, v, cloud, rain}, land:{z, x0, y0, x1, y1}\|null}`. Vent (km/h, est/nord), nuages (%), pluie (mm) en tableaux plats `[heure × points + point]` sur 24 h (Open-Meteo, une requête, gardée 1 h) ; `land` = tuiles d'altitude à lire (null tant qu'elles ne sont pas là) | `404` maison sans position ; `502` |
| GET | `/api/weather/land/{z}/{x}/{y}.png` | libre | aucune | Une tuile d'altitude (Terrain Tiles, Terrarium : altitude = R·256 + G + B/256 − 32768), seulement celles de la maison, demandées une fois et gardées dans `data/weather-land/` | `404` |

**Assistant (Moli)**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/assistant` | libre | aucune | `{ready, model, listen}` ; non configuré : `{ready:false, listen:false, configured:false}` | aucune |
| POST | `/api/assistant` | libre ; Moli agit en origine `assistant` | `Turn` : `{messages:[{role:"user"\|"assistant", content}], surface?: "bubble"\|"page"}`, dernier message = utilisateur | `Reply` : `{reply, cards:[…], actions:[{point, device, value, status:"done"\|"held"\|"failed", request?, reason?, error?}], model, usage:{prompt_tokens, completion_tokens, steps}}` | `400` ; `429` occupé (2 tours simultanés, 60 tours / 10 min tous clients confondus) ; `502` fournisseur du modèle ; `503` non configuré / pas de clé |
| POST | `/api/assistant/listen` | libre | corps = audio brut, `content-type: audio/*`, ≥ 200 octets | `{text}` (transcription) | `400` pas de l'audio / trop court ; `429` ; `502` ; `503` voix désactivée |
| PUT | `/api/assistant/recording` | **humain** | `{days}` (7 au plus, 0 = arrêt) | `{recording_until}` : ce qu'entendent les boîtiers est gardé jusque-là | `403` ; `503` |
| GET | `/api/assistant/recordings/{name}` | **humain** | aucune | le WAV d'un boîtier (gardé 7 jours) | `403` ; `404` |

Limites de `Turn` : 14 derniers messages renvoyés au modèle, 2 000 caractères chacun,
6 allers-retours modèle par tour, 8 cartes au plus (types `device`, `room`, `energy`,
`weather`, `remote`, `cameras`, `history`). Détails : [moli.md](<moli.md>).

**Automatismes** (règles complètes : [automatismes.md](<automatismes.md>))

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/automations` | libre | aucune | `{automations:[Vue], abilities:{telegram, writer}}`, plus récemment modifié d'abord | `503` |
| POST | `/api/automations` | libre ; sans session = brouillon d'auteur `agent` | `Automation` : `name`, `graph`, `mode?` ; `id` facultatif (donné par Moli depuis le nom) | `Vue` (jamais validé, jamais allumé) | `422` nom vide, > 60 nœuds, > 120 liens, > 400 automatismes, JSON invalide ; `500` écriture ; `503` |
| GET | `/api/automations/{id}` | libre | aucune | `Vue` + `runs` (20 dernières exécutions) | `404` |
| PUT | `/api/automations/{id}` | libre ; sans session, ne peut pas allumer | `Automation` (`id` du corps ignoré) | `Vue` ; un changement de logique fait perdre la validation | `404` ; `422` ; `500` |
| DELETE | `/api/automations/{id}` | **humain** | aucune | `{ok:true}` | `403` ; `404` |
| POST | `/api/automations/{id}/approve` | **humain** | `{fingerprint}` = empreinte de la version affichée | `Vue` (validée et allumée) | `403` ; `404` ; **`409`** empreinte différente (relire) ; `422` problèmes à corriger |
| POST | `/api/automations/{id}/enabled` | éteindre : libre ; allumer : **humain** | `{on, fingerprint?}` (empreinte obligatoire pour `on:true`, qui équivaut à `approve`) | `Vue` | `403` ; `404` ; `409` ; `422` |
| POST | `/api/automations/{id}/restore` | **humain** | aucune | `Vue` revenue à la dernière version validée | `403` ; `404` ; `422` pas de version validée |
| POST | `/api/automations/{id}/run` | **humain**, ou le tableau de bord de la maison sans code (`household`, même règle qu'une commande : une routine validée se lance sans code si aucune de ses actions n'atteint une pièce protégée ou une machine) | `{fingerprint}` | `Run` démarrée (`status:"running"`, `steps:[]`) ; suivi par `/api/automations/live` | `403` ; `404` ; `409` ; `422` non validée / problèmes / pas de déclencheur |
| POST | `/api/automations/{id}/test` | libre | aucune | `Run` à blanc, terminée (`dry:true`) : conditions lues pour de vrai, aucune action, aucune attente | `404` ; `422` pas de déclencheur |
| POST | `/api/automations/check` | libre | `{graph}` | `Check` : `{summary (phrase française), problems:[{node?, level:"error"\|"warning", message}], protected:[pièces protégées touchées]}` | `422` ; `503` |
| POST | `/api/automations/draft` | libre | `{request, current?: Automation}` (`request` coupée à 2 000 caractères ; `current` borné comme à l'enregistrement) | `{name, mode, graph, check, note}` ; **rien n'est enregistré** | `400` (dont `current` > 60 nœuds ou > 120 liens) ; `429` ; `502` ; `503` Moli non configuré |
| POST | `/api/automations/import` | **humain** (vérifié avant le corps) | `{automations:[{alias, description?, mode?, yaml, entities?, ha_id?}]}` (150 au plus) | **`202 {started:<n>}`** : traduction en tâche de fond, chaque traduction par le sas de Moli, brouillons d'auteur `import` dont la note cite l'automatisation HA (`ha_id`) à désactiver ; déjà importés (par nom enregistré ou SHA-256 du YAML) ignorés | `403` sans session ; `400` > 150, ou existants + à traduire > 400 ; `429` import déjà en cours ; `503` |
| GET | `/api/automations/runs` | libre | `?automation=<id>&limit=` (défaut 50, max 500) | `[Run]`, plus récente d'abord | `503` |
| GET | `/api/automations/live` | libre | aucune | flux SSE (§ 3.2) | `503` (dont trop de flux ouverts, § 3.1) |

**Flux et MCP**

| Méthode | Chemin | Accès | Entrée | Réponse | Erreurs |
|---|---|---|---|---|---|
| GET | `/api/events` | libre ; un invité : ses pièces seulement | aucune | flux SSE : `snapshot` puis `event` (§ 3.1) | `503` trop de flux ouverts |
| POST (GET, DELETE selon le client) | `/mcp` | libre ; origine `mcp` | JSON-RPC 2.0 | voir § 4 | `403` hôte |

`503` sur les routes d'automatismes = `automations are not running` ; en pratique
`moli-os serve` démarre toujours le moteur.

### 2.1 bis Le plan vivant (`modules/api/moli-api/src/plan.rs`)

| Méthode | Route | Accès | Détail |
|---|---|---|---|
| GET | `/api/plan` | libre | `{ skin?, floors: [...] }`. Étage **image** : `{ id, name, image, devices: [{ id, x, y }] }`, coordonnées 0–1 sur l'image. Étage **dessiné** : `{ id, name, size: [l, h], elevation?, offset?: [x, y], height?, roof?: { ridge: "x"|"y", rise }, walls: [{ x, y, w, h, r?, height? }], rooms: [{ id, name, kind, room?, poly: [[x, y]…] }], openings: [{ kind, x, y, w, h }], items: [{ kind, x, y, w, h, r?, height?, label? }], devices: [{ id, x, y }] }`, tout en **cm** (`room` = la pièce Moli, pour le halo des lumières et « poser par pièce » ; `height` d'étage = ses murs en 3D, 250 par défaut ; `height` d'un mur ou d'un élément = sa hauteur (muret, garde-corps) ; `r` = rotation en degrés autour du centre, un mur peut être de biais ; `roof` = toit à deux pans au-dessus des murs de l'étage, faîtage le long de x ou y, `rise` cm au-dessus des égouts : regarder cet étage en 3D montre la maison de dehors ; un élément a son dos (tête de lit, dossier, écran) sur son bord haut) |
| PUT | `/api/plan` | **session humaine** | même forme ; 8 étages, 400 appareils, 400 murs/ouvertures/éléments, 100 pièces (3 à 64 points) par étage au plus ; tout dans l'étage (100 cm de marge), 100 m de côté au plus ; types connus (`skin` : plan, blueprint, nuit, aquarelle ; `kind` de pièce, d'ouverture, d'élément : listes de `plan.rs`) ; ids `[a-z0-9-]`, noms ≤ 60 ; image connue ; écriture atomique (nom temporaire unique) de `data/plan.json` |
| POST | `/api/clients/shared/mobile/register` | **le foyer** (LAN, ou Cloudflare Access : la vue web de l'appli), jamais un invité | appairage d'un téléphone (`{ name, platform: ios|android, model, push_token? }`) → `{ id, token, home }` ; le jeton n'est montré qu'ici, Moli n'en garde que le SHA-256 (`data/phones.json`) ; 20 téléphones au plus |
| POST | `/api/phones/{id}/report` | **jeton du téléphone** (`Authorization: Bearer`) ; seule route joignable sans réseau de la maison ni Access (`Via::Phone`, application Access « bypass » sur `/api/phones`) | `{ battery?, charging?, latitude?, longitude?, accuracy?, wifi?, app?, reason?, push_token? }` bornés → `{ home }` (la maison, apprise sur son Wi-Fi) ; 401 = jeton refusé, l'appli se réappaire ; 403 = sa personne n'est plus de la maison (retirée, séjour d'invité terminé), qui ne lui envoie plus de notification non plus. Retirer une personne oublie ses téléphones |
| DELETE | `/api/phones/{id}` | **session humaine** | oublie un téléphone (perdu, vendu) : son jeton cesse de marcher |
| POST | `/api/plan/images` | **session humaine** | corps = l'image (PNG, JPEG, WebP, SVG ; 8 Mo au plus) ; réponse `{ image: "<16 hex>.<ext>" }` (nom tiré du contenu) |
| GET | `/api/plan/images/{name}` | libre | l'image, `immutable`, avec une CSP `sandbox` (un SVG ouvert seul ne peut rien exécuter) |

Notifier un téléphone : `POST /api/command` sur `telephones:<id>/push` (texte : une ligne de titre, puis le message), ou le canal « telephone » d'un automatisme. Envoi par le service push d'Expo (jeton de l'appli), qui relaie vers Apple ou Google.

### 2.1 ter Netatmo météo

Les instances activées par le binaire fournissent leur passerelle au routeur. Le statut
ne révèle que leurs identifiants Moli et l'un des états `needs_credentials`,
`needs_authorization`, `authorizing`, `connected`, `unavailable`. La carte de connexion
ne s'affiche que pour ces instances ; elle ne reçoit aucun secret d'application.

Le POST d'autorisation construit l'URL du fournisseur fixe sans contacter Netatmo.
Le navigateur vérifie fournisseur, chemin, périmètre `read_station` et retour exact
sur son origine actuelle. Une autre origine, même admise dans `allowed_hosts`, est refusée.
Une nouvelle tentative remplace la précédente. L'état aléatoire à usage unique expire
après dix minutes et est lié au cookie PIN validé, pas uniquement à l'adresse du client.

Le GET de retour est une exception publique explicite de `caller::public`, pour que le
cookie `SameSite=Strict` conserve sa protection lors du retour externe. Il ne recherche
pas l'instance et n'embarque aucune valeur de requête. Son script enlève les paramètres
de l'adresse affichée, puis POSTe code et état de même origine. Le POST reste privé,
limité à 8 Kio après preuve humaine ; le code fait au plus 2048 caractères ASCII visibles,
l'état 64 chiffres hexadécimaux. Déconnexion, changement de PIN et expiration invalident
le lien à la session. Aucun cookie ni contrôle intersite existant n'est affaibli.

Les jetons ne figurent dans aucune réponse. Les erreurs sont des textes traduits sûrs,
sans contenu fournisseur. La file de contrôle fait quatre entrées, attente vingt secondes ;
`409` signale l'occupation et `429` impose `Retry-After` borné à 60–900 secondes.
Le renouvellement ambigu ou le refus de stockage impose de reconnecter le service.
Une réponse `{connected:true}` confirme la conservation durable de l'autorisation ;
la fraîcheur des mesures est qualifiée séparément par le pilote.

Contrat complet : [OpenAPI Netatmo](<../../../plugins/netatmo/openapi.yaml>).
Installation et limites : [paquet Netatmo](<../../../plugins/netatmo/README.md>).

### 2.2 Formes JSON principales

**`DeviceView`** (`GET /api/devices/{id}`, éléments de `Snapshot.devices`) : l'appareil
« aplati » plus son état.

| Champ | Type | Sens |
|---|---|---|
| `id` | texte | `device_id`, stable, jamais dérivé d'un nom |
| `instance` | texte | instance de pilote propriétaire |
| `native_name` | texte | nom dans le système source (peut changer) |
| `manufacturer`, `model`, `description`, `native_room` | texte, facultatifs | |
| `members` | `[device_id]`, facultatif | pour un groupe : appareils atteints (la garde vérifie leurs pièces) |
| `points` | `[PointSpec]` | |
| `label` | `{name?, room?}` | étiquettes de l'utilisateur (priment sur le natif) |
| `online` | booléen ou `null` | `null` = disponibilité inconnue |
| `state` | `{<clé>: {value, ts}}` | dernière valeur par point |
| `camera` | `true`, présent seulement pour une caméra | image via `/snapshot` |

**`PointSpec`** : `{key, label, kind, access:{read, write}, unit?, semantic}`.

- `kind` : `{"type":"binary"}`, `{"type":"numeric","min"?,"max"?,"step"?}`,
  `{"type":"enum","values":[…]}`, `{"type":"enum_code","catalogue":1,"version":1,"codes":[0,2]}`, `{"type":"text"}`.
  Pour `enum_code`, la valeur JSON est un entier de 0 à 255 présent dans `codes`.
  Son interprétation vient du catalogue versionné de la description initiale,
  jamais de sa position dans une liste ni d’une conversion de texte en nombre.
- `unit` : symbole (`W`, `kWh`, `Wh`, `VA`, `V`, `mV`, `A`, `°C`, `%`, `lx`, `hPa`, `dB`,
  `ppm`, `s`, `min`, `h`, ou tout autre texte).
- `semantic` : `on_off`, `brightness`, `color_temp`, `color`, `power`, `apparent_power`,
  `energy`, `voltage`, `current`, `temperature`, `humidity`, `pressure`, `illuminance`,
  `battery`, `battery_low`, `signal_strength`, `contact`, `occupancy`, `water_leak`,
  `smoke`, `tamper`, `config`, `other`.
- `value` : scalaire JSON (`true`, `42`, `21.5`, `"auto"`, `null`). Binaire → booléen,
  numérique → nombre, énumération → texte exact.

**`DriverView`** : `{instance, kind, integration, status}` (`integration` : voir § 2.3) avec `status` = `{"state":"starting"}`,
`{"state":"running"}`, `{"state":"backoff","error","retry_in_ms"}`,
`{"state":"waiting","reason"}` (attend un geste humain, ex. bouton d'appairage),
`{"state":"stopped"}`.

**`guard`** (`GuardStatus`) : `{protected_rooms:[…], unmatched_protected_rooms?:[…],
protect_unassigned, quiet_hours?:{from, to, timezone, rooms, active}}`.

**`stats`** : `{uptime_ms, devices, points, drivers, drivers_running, rss_bytes}`
(`rss_bytes` : Linux seulement, sinon `null`).

**`ApprovalRequest`** : `{id, ts, expires, point, value, origin, actor?, reason,
device_name, native_name, rooms}`.

**`Series`** (`/api/history`) : `{point, from, to, total (changements dans la fenêtre),
before:[ts, valeur]|null, first:[ts, valeur]|null, last:[ts, valeur]|null,
raw:[[ts, valeur]…], buckets:[{ts, avg, min, max, count}], truncated}`. `raw` si les
changements tiennent dans `points`, sinon `buckets` pour un point numérique (ou les
changements les plus récents et `truncated:true` pour un point non numérique).

<a id="periodic-summary"></a>

**`Summary`** (`/api/energy`) : `{currency, timezone, since?, period?, price_now?, period_point?,
meters:[{id, name, role:"grid"|"total"|"circuit", point, power?, power_w?, power_ts?}],
periodic?:[PeriodicInfo], live?:{point, max, warn, unit?, value?, ts?}, today, yesterday, month, last_month, month_projection?, monthly_fee?, budget_point?}` ; chaque période =
`{from, to, total:{kwh, cost?}, meters:{<id>:{kwh, cost?}}, unmeasured?}`.

`periodic` est omis sans compteur périodique déclaré. Ces vues périodiques ne sont
ajoutées ni à `total`, ni à `unmeasured`, ni aux estimations. GET `/api/energy` et MCP
`energy` sans `step` sérialisent le même DTO, sous les droits existants ; aucune
mutation de tarif n'est ajoutée par ces lectures. Le raccord owned post-C8 ci-dessous
reste du code préparé, sans contrôles exécutés dans cette tranche.

**`PeriodicInfo`** (jour/mois mesuré ; C8 cumulatif intégré, extension delta/contrôle
post-C8 préparée et non exécutée) :

```text
{id, name, meter:string|null, point:string|null, source:"cumulative"|"delta",
 producer:string|null, delivery_sequence:u64|null, last_delta_kwh:number|null,
 cycle:"day"|"month", timezone, basis:"measured",
 status, source_available, activated_at:u64|null, sequence:u64,
 consumed_at:u64|null, source_kwh:number|null,
 pricing:{currency:string|null, configured_price:number|null,
          applied_price:number|null, applied_at:u64|null, armed_at:u64|null,
          pending:boolean, status, source:"config"},
 current:PeriodicWindow|null, previous:PeriodicWindow|null}
```

Les timestamps sont des millisecondes UTC. `timezone` est le fuseau IANA durable du
compteur ; les bornes de fenêtres viennent du serveur. `sequence` compte tous les
Inputs, transitions tarifaires comprises : ce n'est pas le nombre de publications
du capteur. `consumed_at` est la date durable du réducteur, pas l'heure du dernier GET.
`status` et `source_available` sont séparés de `pricing`. Pour Delta, ils décrivent
le dernier Sample/Gap explicite et non la santé physique du producteur. meter/point
et source_kwh sont nuls ; last_delta_kwh est nul après Gap. Pour Cumulative,
les chaînes meter/point et le dernier index gardent leur contrat C8.

**`PeriodicWindow`** :

```text
{from:u64, to:u64, kwh:number|null, consumed_kwh:number|null,
 correction_kwh:number|null, adjusted:boolean, cost:number|null,
 cost_status:"absent"|"unknown"|"known"|"invalid",
 partial:boolean, allocation_estimated:boolean}
```

| Champ ou état | Contrat de lecture |
|---|---|
| `kwh:null` | Pas de quantité prouvée pour cette fenêtre, notamment une ancre seule ; jamais un zéro implicite |
| `cost_status:"absent"` | Aucune balance observée ; `cost:null` |
| `cost_status:"unknown"` | Quantité observée mais coût non prouvé pour toute cette quantité ; `cost:null`, même si une part possède un montant connu |
| `cost_status:"known"` | Coût calculé fini de toute la quantité observée, dans `pricing.currency` ; zéro est une valeur valide |
| `cost_status:"invalid"` | Fenêtre ou montant incohérent ; aucun coût publié. Une anomalie physique/structurelle rend aussi `kwh:null` ; une anomalie monétaire seule peut laisser les kWh connus |
| `partial` | Activation partielle ou trou explicite/reset ; un coût connu ne certifie pas la couverture du cycle entier |
| `consumed_kwh`, `correction_kwh`, `adjusted` | Mesures originales, ajustement signé et présence durable d’un ajustement ; kwh est leur net, sans addition aux totaux horaires |
| `allocation_estimated` | Répartition temporelle approximative de l'index cumulatif ; ce n'est ni une énergie Powercalc ni un prix estimé par le client |

`pricing.currency` est la monnaie conservée du registre, distincte de
`Summary.currency` actuelle. Le client ne multiplie jamais le prix courant par les
kWh de la fenêtre, ne transforme pas un montant `null` en zéro et ne remplace pas
la monnaie d'une entrée par celle du résumé.

| `pricing.status` | Sens |
|---|---|
| `ready` | Prix fixe installé pour les intervalles suivants ; ne rend pas connus les segments anciens sans prix |
| `pending` | Changement armé, en attente d'un relevé admissible strictement postérieur ; le pont encore ouvert reste au coût inconnu |
| `unconfigured` | Aucun prix fixe désiré ; les montants acquis restent lisibles |
| `invalid_currency` | Monnaie configurée absente/invalide pour la valorisation ; énergie indépendante |
| `currency_mismatch` | Monnaie actuelle incompatible avec le registre ; pas de conversion/réétiquette des anciens montants, nouvelle valorisation indisponible |
| `overflow` | Nouveau calcul monétaire non représentable ; segment enregistré dans l'inconnu, coûts acquis conservés, requête verrouillée jusqu'à révision |
| `integrity_error` | Données de coût ou compartiments incohérents dans une fenêtre ; pas de total partiel présenté comme complet |
| `storage_error` | Lecture durable indisponible ; ne pas fabriquer de montant de repli |

`pending` est un booléen distinct : une incompatibilité monétaire peut être prioritaire
dans le statut tout en gardant un pont en attente. `configured_price` est le coefficient
désiré, `applied_price` le dernier régime effectivement installé. `applied_at` peut
aussi être la borne d'un passage au régime inconnu lorsque `applied_price:null` ; il
ne désigne pas une mesure de prix fournisseur. `armed_at` est durable et ne se renouvelle
pas au tick ou au redémarrage avec la même requête.

Le DTO ne porte pas la monnaie désirée séparément : en cas `currency_mismatch` ou
`invalid_currency`, ne pas étiqueter `configured_price` avec `pricing.currency`.
Les fenêtres anciennes encore `known` conservent leur propre montant/monnaie,
même lorsque la nouvelle valorisation est indisponible.

Un ancien serveur peut omettre `pricing`, `cost` ou `cost_status` : le client conserve
la quantité disponible et présente le coût comme inconnu, sans prix ou monnaie devinés.
Les limites, la frontière « après le prochain relevé » et la compatibilité durable
sont détaillées dans [historique et énergie](historique-energie.md#periodic-fixed-costs).

<a id="periodic-operations"></a>

### Opérations périodiques owned — code post-C8 préparé, contrôles NOT_RUN

Une seule ressource `GET|POST /api/energy/periodic/{id}` ; le compteur doit être
configuré. Droit propriétaire existant (People/Access, ou session PIN de la maison
sans propriétaire) vérifié avant le corps JSON. LAN/loopback ou header ui seuls ne
suffisent pas ; invités, visiteurs, étrangers et cross-site restent refusés.
Aucun formulaire, CLI, outil MCP écrivain ou commande physique n’est ajouté.
Corps8192octets, classe de30écritures/10s par Caller sans majoration dashboard.

GET est sans écriture : `{id,source,activated_at,halted,control_revision,
delivery_sequence,next_delivery_sequence,last_delivery,last_control,state,
currency,reset_candidate,balances}`. Les deux derniers reçus comprennent requête
canonique et résultat ; aucune liste historique exhaustive. `?cycle_start=<ms>`
donne les deux compartiments au plus d’un cycle observé, avec consumed_kwh,
correction_kwh/net kwh, coût nullable et qualité. Le candidat reset est capturé
par une DeviceView cohérente ; GET ne fige pas le capteur.

POST reçoit un objet strict, sans Definition/Tariff/acteur/rôle arbitraire :

| kind | Données |
| --- | --- |
| delta_sample | producer configuré, delivery_sequence entière>=1, ts UTCms, kwh fini>=0 |
| delta_gap | Même identité/séquence/date, sans quantité ; absence explicite, pas zéro |
| reset | request_id, expected_revision, candidate:{descriptor,ts,kwh}, accept_replacement explicite si le descripteur a changé |
| correction | request_id, expected_revision, cycle_start exact, bucket:unpriced/configured, delta_kwh signé, delta_cost signé ou null/omis, currency si montant explicite |

Delta est livré directement à l’application : client propriétaire responsable de
l’outbox, d’un envoi en vol par compteur et du retry identique. Numéro attendu
strictement contigu ; dernier doublon exact rend le reçu original. Conflit de
contenu, trou ou ancien rejeu hors reçu conservé refusent sans nouveau comptage.
La première quantité entière compte ; aucun delta n’est déduit du bus/cache.
Jour/mois sont deux livraisons indépendantes. Le producteur n’est pas un jeton
et Measured reste une provenance déclarée, pas une certification de mesure.

Les contrôles ont leur propre révision/reçu. Le tuple attendu est retrouvé avant
horloge/candidat mutable, même si une observation a suivi ou si l’horloge a reculé.
Un autre contrôle rend l’ancienne révision périmée. Reset compare au snapshot
recapturé hors SQL, ré-ancre au Sample.ts sans consommation ; il ne migre ni
point/meter/Definition/fuseau. Correction porte sur une balance existante à
State.snapshot.ts, sans changer l’ancre. Quantités/coûts connus doivent rester
finis et nets>=0, par compartiment et agrégat. Une monnaie différente du registre
ne convertit rien. Coût omis signifie inconnu, zéro monétaire explicite est distinct ;
une fois inconnu, un delta monétaire ultérieur ne reconstitue pas le total.

Le succès200 suit le commit durable et sa restauration de politique. 409 indique
conflit/trou/périmé et peut fournir curseur/révision ;422 entrée invalide,403 droits,
413 corps trop grand,429 débit,503 Busy,500 résultat d’écriture incertain. Un Err
postCOMMIT peut avoir écrit : relire ou retry du même tuple, pas de rollback promis.
Après échec d’activation initiale, un POST peut seulement rétablir la borne de
configuration et rendre409 sans ACK de quantité ; GET permet de reprendre avec
une nouvelle observation postactivation, sans backfill. GET lui-même n’active rien.

Prix optionA conservé : seul un prochain Sample admissible postarmement promeut
le prix après son propre comptage inconnu. Reset/Correction/Gap ne le font pas.
Les garanties, qualité/version et limites sont détaillées dans
[le raccord post-C8](historique-energie.md#periodic-owned-operations).

L'acceptation Rust/API ne constitue pas une validation du rendu web, d'un bundle
reconstruit ultérieurement ou d'une livraison intégrée.

**Vue d'automatisme** (réponses de `/api/automations*`) :

| Champ | Sens |
|---|---|
| `automation` | l'objet `Automation` : `{id, name, enabled, mode:"restart"\|"single"\|"queued", graph:{nodes, edges}, author:"human"\|"assistant"\|"agent"\|"import", approved?, approved_version?, note?, created, updated}` |
| `summary`, `problems`, `protected` | verdict du vérificateur (`Check`) |
| `approved` | la version actuelle est celle qu'un humain a validée |
| `live` | `enabled` **et** `approved` : tournera au prochain déclenchement |
| `fingerprint` | SHA-256 (hex complet) du mode, des nœuds (id + étape) et des liens ; ni le nom ni la position sur le canevas n'en font partie |
| `can_restore` | une version validée existe et diffère de l'actuelle |
| `last_run` | `{id, status, started, why, dry}` ou `null` |

Nœuds du graphe (`type` + paramètres, `x`/`y` pour le canevas) : déclencheurs
`when_occurrence` (`point`, `value?` : filtre facultatif, aucune valeur d'état pour un bouton), `when_state`
(`point`, `to?`, `from?`, `for_s`), `when_threshold` (`point`, `above?`, `below?`,
`for_s`), `at_time` (`at` « HH:MM », `days` 1 = lundi … 7), `at_sun` (`event`
`rise|set`, `offset_min`, `days`), `every` (`minutes`), `on_start`, `manual` ; logique
`if` (`rules`, `all`, ports `yes`/`no`) ; actions `set` (`point`, `value`), `toggle`
(`point`), `wait` (`seconds`), `wait_for` (`rule`, `timeout_s`, ports `ok`/`timeout`),
`notify` (`title?`, `message`, `channels` `maison|telegram`), `write` (`prompt`). Règles :
`{kind:"state", point, op:"eq|ne|gt|ge|lt|le", value}`, `{kind:"time", after?, before?,
days}`, `{kind:"sun", is:"day|night"}`. Liens : `{from, port (défaut "out"), to}`.

**`Run`** : `{id, automation, name, trigger, why, started, ended?, occurrence?, correlation?,
status:"running"|"done"|"failed"|"cancelled", dry, steps:[{node, at,
status:"done"|"failed"|"simulated"|"yes"|"no"|"timeout"|"waiting", detail?}]}`.

### 2.2 bis Appuyer sur un bouton (AUTO-H4)

REST et MCP utilisent la commande existante, par exemple
`{"point":"aides:depart/press","value":null,"request_id":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:1"}`.
L'identité facultative est un espace client aléatoire de 32 hexadécimaux et un
entier positif `u64` en texte. Une nouvelle intention incrémente la séquence ; un
réessai conserve exactement la même identité et le même point. Un reçu publié
répond `200` sans nouvelle occurrence. Une réservation dont la publication n'est
pas confirmée répond `409` ; elle ne doit pas être remplacée automatiquement par
une identité neuve. Une demande retenue répond `202` et attend l'humain habituel.
Une réponse de publication ne confirme pas les effets physiques d'un graphe.

CLI : `moli-os press aides:depart/press --request-id aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa:1`
contacte l'API de l'instance locale configurée, sans lancer les pilotes ni
revendiquer une origine humaine. La réponse JSON et les demandes retenues restent
visibles. Le bouton de l'Atelier et la carte Maison envoient `null`, mettent les
clics rapides en file et proposent de réessayer la même requête si la réponse manque.

Fragment OpenAPI 3.1 de la commande (les règles d'accès des sections 1.2 à 1.5
s'appliquent aussi à l'appui) :

```yaml
openapi: 3.1.0
info: {title: Moli command, version: 1.0.0}
paths:
  /api/command:
    post:
      operationId: sendCommand
      requestBody:
        required: true
        content:
          application/json:
            schema:
              type: object
              required: [point, value]
              properties:
                point: {type: string, maxLength: 256}
                value: {description: "Pour un bouton, uniquement null."}
                actor: {type: [string, 'null']}
                request_id:
                  type: [string, 'null']
                  maxLength: 53
                  pattern: '^[0-9a-fA-F]{32}:[1-9][0-9]{0,19}$'
                  description: "Bouton uniquement ; séquence positive au plus u64::MAX."
      responses:
        '200': {description: "Commande transmise ; un réessai publié n'émet rien de nouveau."}
        '202': {description: "Retenue par la garde ; décision humaine nécessaire."}
        '403': {description: "Accès ou écriture refusés."}
        '404': {description: "Point inconnu."}
        '409': {description: "Identité conflictuelle, trop ancienne ou résultat non confirmé."}
        '422': {description: "Valeur, identité ou source invalide."}
        '500': {description: "État métier illisible ou non inscriptible."}
        '502': {description: "Erreur du pilote."}
        '503': {description: "Pilote, file, compteur ou capacité indisponible."}
        '504': {description: "Le pilote n'a pas répondu à temps ; ne pas créer une nouvelle identité."}
```

### 2.3 `/api/system`

Description du système tel qu'il tourne (rien n'est écrit à la main) :

- `drivers` : `[{instance, kind, integration, status, devices, points, offline, cameras}]` ;
  `integration` = le paquet du catalogue qu'il exécute (`plugins/<id>/`) : le `kind`
  d'un pilote natif, l'id du profil intégré, `profile` pour un profil fichier ;
- `bricks` : `guard` (pièces protégées, heures calmes, demandes en attente), `history`
  (taille de `history.db`), `energy` (compteurs, kWh du jour, taille de `energy.db`),
  `automations` (`live`, `drafts`, `total`, `runs_24h`), `assistant` (statut de Moli),
  `cameras`, et `recent` si le stockage récent Turso est choisi (identité d’installation,
  état et tampon de l’export ; `history` et `energy` donnent alors la taille de `moli.db`) ;
  chacune `{id, name, active, facts}` ;
- `surfaces` : liste fixe (`maison`, `atelier`, `mcp`, `rest`) ;
- `perf` : 20 dernières lignes de `data/perf.jsonl` ; `coverage` : couverture lue dans
  `bench.json` ou `null`.

### 2.4 Exemples `curl`

L'en-tête `Host` est celui de l'URL : utiliser un nom présent dans `allowed_hosts` (ou
`localhost` sur la machine).

**1. Lire toute la maison**

```sh
curl -s http://localhost:8790/api/devices | jq '.devices[] | {id, name: (.label.name // .native_name), online}'
```

**2. Donner un ordre (script, origine `api`)**

```sh
curl -s -X POST http://localhost:8790/api/command \
  -H 'content-type: application/json' \
  -d '{"point": "z2m:0x00124b0000000001/state", "value": true, "actor": "script-arrosage"}'
# 200 {"ok":true}
# 202 {"ok":false,"pending":1759500000123,"reason":"pièce protégée (Chambre des enfants)"}
```

**3. Approuver un ordre retenu (humain, depuis la machine qui a ouvert la session)**

```sh
read -rs PIN                                   # saisi sans écho, hors historique
printf '{"pin":"%s"}' "$PIN" | curl -s -c /tmp/moli.cookies \
  -H 'content-type: application/json' --data @- http://localhost:8790/api/session
unset PIN
curl -s -b /tmp/moli.cookies -X POST http://localhost:8790/api/approvals/1759500000123 \
  -H 'x-moli-origin: ui' -H 'content-type: application/json' \
  -d '{"approve": true, "point": "z2m:0x00124b0000000001/state"}'
curl -s -b /tmp/moli.cookies -X DELETE http://localhost:8790/api/session; rm /tmp/moli.cookies
```

**4. Historique d'un point sur 48 h**

```sh
curl -s 'http://localhost:8790/api/history?point=z2m:0x00124b0000000002/temperature&hours=48&points=200' \
  | jq '{total, last, n: (.raw | length), buckets: (.buckets | length)}'
```

**5. Suivre la maison en direct**

```sh
curl -sN http://localhost:8790/api/events
# event: snapshot
# data: {"devices":[…],"drivers":[…],"approvals":[],"guard":{…}}
# event: event
# data: {"type":"state","point":"z2m:0x00124b0000000001/state","value":true,"ts":1759500001234}
```

---

## 3. SSE

### 3.1 `GET /api/events`

`modules/api/moli-api/src/sse.rs`. Abonnement au bus **avant** la photo : rien ne tombe entre
les deux.

| Nom d'événement SSE | `data` | Quand |
|---|---|---|
| `snapshot` | `Snapshot` complet (comme `GET /api/devices`) | à la connexion ; de nouveau si l'abonné a pris trop de retard (bus de 1 024 événements) : il reçoit une photo fraîche au lieu des événements perdus |
| `event` | un `Event` (ci-dessous) | à chaque changement |
| `error` | aucun | la photo n'a pas pu être sérialisée (ne devrait pas arriver) |

Commentaires keep-alive périodiques (valeur par défaut d'axum). Le flux se ferme à l'arrêt
du serveur. Depuis un navigateur : `new EventSource('/api/events')` avec
`addEventListener('snapshot' | 'event', …)`.

Un **invité** ne suit que ses pièces : la photo ne garde que les appareils dont toutes les
pièces sont les siennes (jamais un téléphone, une personne ni une présence) et les demandes
qui les concernent ; les événements de ces appareils seulement, jamais `journal` ni
`notice`. Un appareil qui entre dans ses pièces ou en sort lui vaut une photo fraîche.

Flux comptés (celui-ci et `/api/automations/live` ensemble) : 8 ouverts au plus par
appelant (`Caller::key`), 64 en tout ; au-delà, `503` avec un message. Un flux qui se ferme
rend sa place.

`Event` est étiqueté par `type` (snake_case) :

| `type` | Champs | Sens |
|---|---|---|
| `device_upserted` | `device` : l'appareil (`id`, `instance`, `native_name`, `manufacturer?`, `model?`, `description?`, `native_room?`, `members?`, `points`) | appareil publié ou redéfini par son pilote |
| `device_removed` | `device` : device_id | appareil retiré |
| `state` | `point`, `value`, `ts` | nouvelle valeur ; aussi à la restauration du cache. Les anciens points à impulsion gardent cet événement pour compatibilité. Un point de type `button` n'en émet pas. |
| `occurrence` | `occurrence:{id:{source,sequence},stream,position,point,value,ts,durable,correlation?}` | événement en direct, identité indépendante de `ts` ; jamais dans un instantané ou restauré depuis le cache. `durable` concerne l'identité/reçu, pas une garantie de livraison après panne. |
| `availability` | `device`, `online` (booléen) | joignable / injoignable |
| `driver_status` | `instance`, `status` (`DriverStatus`, § 2.2) | état d'un pilote |
| `label_changed` | `device`, `label` `{name?, room?}` | étiquette modifiée (label complet après fusion) |
| `journal` | `entry` : `JournalEntry` (§ 1.6) | toute écriture journalisée |
| `approval_requested` | `request` : `ApprovalRequest` (`id`, `ts`, `expires`, `point`, `value`, `origin`, `actor?`, `reason`, `device_name`, `native_name`, `rooms`, `request_id?`, `correlation?`) | un ordre attend un humain ; deux appuis distincts gardent deux demandes, un réessai explicite garde sa demande |
| `approval_resolved` | `id`, `decision` : `approved` \| `denied` \| `expired` | décision ou expiration |
| `notice` | `notice` : `{title?, message, from?, ts}` (`from` = nom de l'automatisme) | message pour la maison (nœud `notify`, canal `maison`) |

Exemple :

```json
{"type":"approval_requested","request":{"id":1759500000123,"ts":1759500000122,"expires":1759500600122,"point":"hue:12/on","value":true,"origin":"mcp","actor":"claude-code","reason":"pièce protégée (Chambre des enfants)","device_name":"Veilleuse","native_name":"Hue go 1","rooms":["Chambre des enfants"]}}
```

### 3.2 `GET /api/automations/live`

`modules/api/moli-api/src/automations.rs` (`live`). Aucune photo initiale : relire
`GET /api/automations` à la connexion. Nom d'événement SSE : `live`. `data` étiqueté
par `type` :

| `type` | Champs | Sens |
|---|---|---|
| `run_started` | `run` : `Run` | une exécution démarre (réelle ou à blanc) |
| `step` | `run` (id), `automation` (id), `step` : `{node, at, status, detail?}` | une étape (l'éditeur allume le nœud) |
| `run_ended` | `run` : `Run` complet | fin (`done`, `failed`, `cancelled`) |
| `changed` | `automation` (id) | automatisme enregistré, validé, allumé/éteint, restauré ou supprimé : relire |

Canal de 256 messages ; un abonné en retard **perd silencieusement** les messages manqués
(pas de resynchronisation, contrairement à `/api/events`).

---

## 4. MCP

### 4.1 Point d'entrée

`http://<hôte>:8790/mcp`, transport « streamable HTTP » (`rmcp` 3.5,
`modules/api/moli-api/src/mcp.rs`) :

- `StreamableHttpService` avec `LocalSessionManager` (sessions en mémoire),
  `json_response(true)` : les réponses arrivent en `application/json` plutôt qu'en flux ;
  `with_legacy_session_mode(false)` (sens exact à vérifier dans rmcp). Les tests
  (`modules/api/moli-api/tests/http.rs`) appellent `tools/list` et `tools/call` en POST isolés,
  sans `initialize` préalable ni en-tête de session : ça fonctionne.
- Le client envoie `content-type: application/json` et
  `accept: application/json, text/event-stream`.
- Garde `Host` comme partout, aucune authentification. Toute écriture a l'origine `mcp`
  et passe par la garde (§ 1.4).
- Nom du serveur : `moli-os`. Instructions envoyées au client, telles quelles :

> Moli OS controls a real home. Point ids look like `<device_id>/<key>`. Call
> list_devices first; only points marked writable accept send_command. Every write is
> journaled with your actor name. Prefer harmless points when testing and restore the
> previous value.

Résultats : un succès est **un bloc texte contenant du JSON compact** ; un échec métier
est un résultat `isError: true` avec un message texte (pas une erreur JSON-RPC). Seule
exception : `camera_snapshot` renvoie un bloc image (base64 + type MIME).

Brancher un client : `claude mcp add --transport http moli http://<hôte>:8790/mcp`
(Claude Code), ou l'équivalent « serveur MCP HTTP » de tout autre agent.

### 4.2 Les principaux outils

| Outil | Paramètres | Renvoie | Notes |
|---|---|---|---|
| `system_status` | aucun | `{stats, drivers, guard, pending_approvals, comparison_with_home_assistant:{coverage, ha_memory_bytes, moli_memory_bytes, measured_at}\|null}` | dit d'avance à l'agent où et quand il lui faudra un humain |
| `list_devices` | `room?` (insensible à la casse ; pièce de l'étiquette, sinon native), `search?` (sous-chaîne de l'id, du nom natif, du nom d'étiquette ou du modèle) | `{count, devices:[{id, name, room, model, description, online, points:[{key, value, unit?, writable?}]}]}` | `writable: true` seulement sur les points inscriptibles |
| `get_device` | `device` (device_id) | `DeviceView` complet (spécifications, bornes, valeurs permises, état) | `unknown device` |
| `camera_snapshot` | `device` | bloc image (base64, type MIME de la caméra) | **refusé** pour une pièce protégée : `protected room « … »: images are for humans in the dashboard only` ; délai 20 s |
| `send_command` | `point`, `value` (bouton : `null` ; sinon booléen, nombre ou texte d'énumération ; objet/tableau → texte JSON), `actor?`, `request_id?` | `{ok:true, point}` ; retenu : `{ok:false, status:"awaiting_human_approval", request:<id>, reason, message:"Not executed. A human must approve this request from the Moli OS dashboard (it expires in 10 minutes). Do not retry; tell the user."}` | Une identité de requête n'est acceptée que pour un bouton. L'ordre retenu doit être relayé à l'humain. Un réessai de transport conserve exactement `request_id`. |
| `set_label` | `device`, `name?`, `room?` (`""` efface), `actor?` | `{ok:true, device, label}` | changer la pièce d'un appareil gardé est refusé (`seul un humain peut changer la pièce de cet appareil (…)`) |
| `get_journal` | `limit?` (défaut 20) | `[JournalEntry]`, plus récent d'abord | |
| `history` | `point`, `hours?` (défaut 24, borné 1 min → 366 j) | `{point, from, to, changes, value_before_window, stats:{min, max, avg}\|null, first, last, series (≤ 60 points, brut ou seaux), truncated}` | moyenne pondérée (seaux pesés par leur nombre d'échantillons, valeur d'avant la fenêtre incluse) ; `history is disabled on this instance` |
| `energy` | `step?` (`hour`/`day`/`month`), `count?` (défaut 24 / 30 / 12) | sans `step` : `Summary` ; avec : `Report` | jours et mois en heure locale ; `no energy meters are configured on this instance` |
| `history_query` | `query` : sélecteur point/motif, `from`, `to`, opération fermée, `max_rows?` | `{columns, rows, truncated}` | SQLite et Turso ; bornes ci-dessous |
| `history_sql` | `sql` : **une** requête SQLite en lecture seule | `{columns, rows, truncated}` | voir 4.3 |
| `list_automations` | aucun | `{automations:[{id, name, summary, enabled, approved, live, author}]}` | `live` = allumé **et** validé par une personne |
| `get_automation` | `id` | `{automation, check, runs (5 dernières, étape par étape)}` | `unknown automation` |
| `save_automation_draft` | `automation` : objet comme `get_automation` le renvoie (`name`, `mode`, `graph` ; `id` pour retravailler un existant ; `id` et `enabled` complétés par défaut) | `{id, status:"draft: a person must approve it in the dashboard", check}` | toujours un **brouillon** d'auteur `agent` ; modifier la logique d'un automatisme validé lui fait perdre sa validation ; ne peut pas allumer |
| `test_automation` | `id` | `Run` à blanc (chemin suivi, étape par étape) | conditions lues pour de vrai, rien n'agit, rien n'attend |

Il n'existe volontairement **aucun** outil MCP pour approuver un ordre, valider, allumer,
lancer pour de vrai, restaurer ou supprimer un automatisme : c'est réservé à l'humain du
dashboard.

### 4.3 Règles de `history_sql`

Vue interrogeable : `history(point TEXT, ts INTEGER /* ms */, kind TEXT /* b i f e t z */,
num REAL /* booléen 0/1, entier, flottant, code d’énumération */, txt TEXT)`. Un code (`e`)
désigne un état du catalogue : le compter ou le filtrer, jamais le moyenner. Outil réservé
à SQLite : avec le stockage récent Turso, il répond par un refus qui renvoie à
`history_query`.

- Connexion SQLite dédiée, ouverte en **lecture seule** + `PRAGMA query_only`.
- Une seule instruction ; elle doit être en lecture seule (`stmt.readonly()`), sinon
  `only a single read-only statement is accepted`.
- Un « authorizer » refuse `ATTACH`, `DETACH`, `PRAGMA`, transactions et savepoints.
- Budget : 2 s par requête (`query took longer than 2s`), 200 lignes, environ 1 Mo de
  réponse (`truncated: true` au-delà), 64 Kio maximum pour toute chaîne ou blob construit.
- Les blobs sont rendus `"<N bytes>"`.

Exemple de la description de l'outil : `SELECT COUNT(*) FROM history WHERE point LIKE
'%/contact' AND num = 0 AND ts > strftime('%s','now','-7 days') * 1000`.

### Requête structurée `history_query`

Sur les deux moteurs, `query` accepte exactement :

```json
{"selector":{"pattern":"fixture:*/reading"},"from":1000,"to":3000,"operation":{"type":"numeric_buckets","width_ms":1000},"max_rows":200}
```

`selector` est `{"point":"instance:appareil/clé"}` ou `{"pattern":"instance:*/clé"}`.
Seul `*` est un caractère de motif. `from` et `to` sont des millisecondes Unix
inclusives ; aucun SQL ou nom de fonction n’est transmis au moteur. Opérations :

- `{"type":"values"}` : colonnes `point, ts, value`, avec `truncated=true` si la limite de sortie coupe les valeurs.
- `{"type":"numeric_buckets","width_ms":1000}` : `point, ts, mean, min, max, count`, seaux ancrés à `from`, valeurs numériques uniquement.
- `{"type":"counts"}` : `point, value, count`, comptage des changements enregistrés par valeur et type.
- `{"type":"first_last"}` : `point, first_ts, first, last_ts, last`, premières et dernières valeurs dans la fenêtre.

Un code d’énumération se lit `enum_code:N` : il ne se confond ni avec l’entier `N` ni avec
un texte, et n’entre dans aucun seau numérique.

Bornes : `max_rows` de 1 à 200 (défaut 200), 128 points sélectionnés,
4 096 entrées de catalogue examinées pour un motif, 100 000 relevés examinés,
deux secondes de travail, 64 Kio par texte et 1 Mio par réponse. Un agrégat ou
un texte dépassant une borne produit une erreur explicite ; aucun agrégat partiel
ni remplacement silencieux par `null`. Le SQL libre sur Turso est refusé, même
sur une connexion interne `query_only`.

### Maintenance locale du stockage récent

`POST /api/storage/energy-import` (`{"database":"/source/canonique/moli.db","rows":[...]}`,
au plus 500 heures pré-tarifées) sert à la commande `moli-os energy import` quand un
serveur possède déjà le fichier. Seul un appel issu de cette machine, sans relais,
est accepté ; le LAN, les invités et les proxys ne reçoivent pas ce droit.
Une base attendue différente de celle du processus est refusée avant toute écriture (409).
Cette route n’est pas un outil agent et n’ouvre aucune exécution SQL. Il n’existe pas de
route de sauvegarde à chaud : `backup` reste une commande, Moli arrêté.

### 4.4 Exemple `curl`

```sh
curl -s http://localhost:8790/mcp \
  -H 'content-type: application/json' -H 'accept: application/json, text/event-stream' \
  -d '{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"send_command","arguments":{"point":"z2m:0x00124b0000000001/state","value":true,"actor":"mon-agent"}}}'
```

---

## 5. CLI `moli-os`

Définition : `apps/server/moli-os/src/main.rs` (clap ; les sous-commandes s'écrivent en
kebab-case).

```
moli-os [-c|--config <fichier>] [COMMANDE]
```

| Option / variable | Rôle |
|---|---|
| `-c`, `--config` (env `MOLI_CONFIG`, défaut `moli.toml`) | fichier de configuration, global à toutes les sous-commandes |
| `--version`, `--help` | standard clap |
| `MOLI_MASTER_KEY_FILE` (préféré : fichier tmpfs) ou `MOLI_MASTER_KEY` | clé maître du coffre `data/secrets.enc` (64 chiffres hexadécimaux) |
| `MOLI_UI_PIN_FILE` ou `MOLI_UI_PIN` | PIN du dashboard (≥ 4 caractères) |
| `RUST_LOG` | filtre de logs (défaut `info,rumqttc=warn,rmcp=warn`). Un filtre plus strict écarte aussi le texte complet des erreurs de commande coupées par la façade ; pour le garder : `RUST_LOG=error,moli_facade_detail=warn` |

La configuration est chargée et validée pour toutes les commandes **sauf** `profile` :
`moli.toml` doit exister et être valide même pour `secrets` ou `energy import`.

| Commande | Arguments | Effet |
|---|---|---|
| *(aucune)* ou `serve` | aucun | lance le hub, les pilotes, l'historique, l'énergie, les automatismes, Moli et toutes les surfaces |
| `check-config` | aucun | valide la configuration et chaque pilote, affiche `configuration OK (N driver(s))` |
| `secrets set <instance> <name>` | instance de pilote (ou `assistant`, `automations`, `archive`), nom du secret | lit la valeur sur **l'entrée standard**, refuse un terminal interactif et une valeur vide, chiffre dans `data/secrets.enc`, n'affiche que la longueur |
| `secrets forget <instance> <name>` | idem | supprime le secret, affiche `forgotten` ou `not found` ; redémarrer ensuite |
| `profile check <profile>` | fichier de profil ou id intégré | valide un profil déclaratif et affiche variables, requêtes et points (la porte que tout profil écrit par un agent doit passer) ; sans configuration |
| `profile list` | aucun | liste les profils intégrés ; sans configuration |
| `energy import` | aucun | importe un historique horaire depuis l'entrée standard (lignes JSON `{"meter", "hour" (ms, début d'heure UTC), "kwh"}`) ; seules les heures antérieures à l'enregistrement de Moli sont prises ; rejouable, possible pendant que `serve` tourne ; exige `[energy]` |
| `tuya import` | `--instance <id>` (défaut `tuya`), `--devices-file <chemin>` (défaut `data/tuya.json`) | lit l'export JSON de `plugins/home-assistant/tools/tuya-export.py` sur l'entrée standard (refuse un terminal) : clés locales dans le coffre chiffré, le reste dans le fichier d'appareils ; redémarrer ensuite |

**Les secrets passent toujours par un tube, jamais par la ligne de commande ni le
clavier** (sinon ils restent à l'écran, dans l'historique du shell ou la liste des
processus). Secrets nommés connus : `assistant/api_key` (clé du modèle de Moli),
`automations/telegram_webhook` (canal Telegram), `core/ui_sessions` (interne, ne pas
toucher). Les identifiants de pilote `core`, `assistant` et `automations` sont réservés.

Exemples :

```sh
# Clé de l'assistant : saisie sans écho, puis passée par un tube
read -rs V; printf %s "$V" | moli-os secrets set assistant api_key; unset V

# Oublier la clé d'application d'un pont Hue remplacé (secrets du pilote Hue :
# app_key, client_key, cert_sha256), puis redémarrer
moli-os secrets forget hue app_key

# Valider la configuration d'une autre instance
moli-os -c /data/moli.toml check-config

# Vérifier un profil (fichier ou id intégré) avant de l'utiliser
moli-os profile check plugins/daikin-brp069/profile.toml
moli-os profile list

# Vérifier tout le catalogue (manifestes, profils, fixtures rejouées)
moli-os catalogue check plugins

# Importer l'historique d'énergie de Home Assistant
# (usage du script : ha-energy-export.py <meter id>=<statistic id> ...)
python3 plugins/home-assistant/tools/ha-energy-export.py <compteur>=<statistique HA> > rows.jsonl
moli-os energy import < rows.jsonl

# Importer les appareils Tuya (clés locales comprises, jamais affichées) :
# l'export tourne dans le conteneur Home Assistant, l'import dans celui de moli-os
docker exec -i homeassistant python3 - < plugins/home-assistant/tools/tuya-export.py \
  | docker exec -i moli-os /moli-os tuya import
```

Le mode d'emploi exact de chaque script est dans son en-tête : `ha-energy-export.py` lit
la base de Home Assistant en lecture seule, `tuya-export.py` passe par le compte Tuya déjà
lié à Home Assistant.

---

## 6. Codes d'erreur

| Code | Sens dans Moli OS | Où |
|---|---|---|
| `200` | succès | partout |
| `202` | accepté mais **pas exécuté** : ordre retenu par la garde (`pending`), ou import d'automatismes lancé en tâche de fond | `/api/command`, `/api/automations/import` |
| `400` | requête mal formée : JSON syntaxiquement invalide, paramètre de requête manquant ou invalide (`point`, `step`…), id d'approbation non numérique, demande refusée par Moli (dernier message non utilisateur, audio absent ou trop court, demande vide, plus de 150 imports), plage d'énergie invalide | rejets axum, `/api/assistant*`, `/api/automations/draft` et `/import`, `/api/energy/series` |
| `401` | PIN incorrect | `POST /api/session` |
| `403` | refusé : hôte non autorisé (garde `Host`, texte brut) ; point en lecture seule ; décision d'approbation sans origine `ui` ; changement de pièce gardé ; image d'une pièce protégée sans session ; action d'automatisme réservée à une personne | partout |
| `404` | inconnu : appareil, point, caméra, automatisme ; brique non activée (historique désactivé, pas de `[energy]`, pas de `bench.json`) ; chemin `/api/...` inexistant | |
| `405` | méthode non prise en charge sur un chemin existant (axum) | |
| `409` | conflit : **empreinte d'automatisme différente** de la version actuelle (quelqu'un l'a modifiée depuis : relire), ou point d'une décision d'approbation différent de celui de la demande | `/api/automations/{id}/approve`, `/enabled`, `/run`, `/api/approvals/{id}` |
| `410` | demande d'approbation inconnue, déjà décidée ou expirée | `/api/approvals/{id}` |
| `413` | corps au-delà de la limite par défaut d'axum (2 Mo) (à vérifier) | `/api/assistant/listen` surtout |
| `415` | `content-type: application/json` manquant sur une route JSON | rejet axum |
| `422` | contenu invalide : valeur hors spécification d'un point (type, bornes, énumération), JSON bien formé mais de mauvaise forme (champ manquant…), automatisme invalide (nom vide, trop de nœuds ou de liens, problèmes à corriger, pas de version validée, pas de déclencheur) | `/api/command`, `/api/automations*`, rejets axum |
| `429` | trop de requêtes : PIN bloqué pour cette IP, Moli occupé (2 tours simultanés, 60 tours / 10 min), import déjà en cours | `/api/session`, `/api/assistant*`, `/api/automations/draft` et `/import` |
| `500` | erreur interne : écriture des étiquettes ou des automatismes, base d'historique ou d'énergie, `home.json` illisible | |
| `502` | amont en échec : erreur rapportée par le pilote, caméra sans image (échec ou 20 s), fournisseur du modèle de Moli | `/api/command`, `/api/approvals/{id}`, `/snapshot`, `/api/assistant*` |
| `503` | indisponible : pilote absent ou arrêté, file de commandes du pilote pleine (64), Moli non configuré (pas de `[assistant]`, pas de clé, voix désactivée), automatismes arrêtés, aucun PIN configuré | |
| `504` | le pilote n'a pas répondu dans les 5 s | `/api/command`, `/api/approvals/{id}` |

Côté MCP, ces cas ne sont pas des codes HTTP : l'appel répond `200` et l'outil renvoie un
résultat `isError: true` avec le message (ordre retenu = succès avec
`awaiting_human_approval`).

---

## 7. Points relevés en écrivant cette référence

Corrigés le 3 octobre (même jour) :
- le commentaire de module de `automations.rs` disait qu'enregistrer validait (faux) ;
- `POST /api/automations/{id}/run` sur un automatisme validé mais **éteint** répondait
  « running » sans rien lancer : refusé désormais (`422`, « switch it on first ») ;
- avec `protect_unassigned = true`, l'image d'une caméra **sans pièce** était servie aux
  agents : `Hub::protected_room` la protège maintenant comme la garde le fait pour les
  commandes ;
- les ids `check`, `draft`, `import`, `runs`, `live` sont réservés (un automatisme nommé
  « Live » reçoit `live-2`) ;
- `POST /api/automations` n'exige plus de champ `id` ;
- l'aide de `moli-os secrets set` ne demande plus d'arrêter Moli (il faut seulement
  redémarrer **après**) ;
- `AGENTS.md` renvoie à cette doc pour la liste des outils MCP.

Restent ouverts (non urgents) :
- `/api/automations/live` perd silencieusement les messages en retard (pas de
  resynchronisation) ;
- `GET /api/assistant` : `configured` n'apparaît que lorsqu'il vaut `false` ;
- l'origine `cli` repose sur l'IP de boucle locale et les sessions sont liées à l'IP :
  derrière un proxy inverse local, tous les clients deviendraient `127.0.0.1` (`cli`
  revendicable par tous, blocage PIN partagé). Sans effet sur la garde (`cli` n'y est pas
  de confiance) et sans objet avec le déploiement actuel en `--network host` ;
- lectures et coûts ouverts sans session, par conception (réseau local + garde `Host`) :
  état, journal, historique, énergie, images des pièces non protégées, et les routes qui
  consomment le modèle de Moli (`/api/assistant`, `/draft`, `/import`), bornées par les
  limites de débit. À revoir avant toute exposition hors du réseau local ;
- le commentaire de `modules/api/moli-api/src/lib.rs` ne liste ni `/api/system`, ni
  `/api/home`, `/api/bench`, `/api/history`, `/api/devices/{id}/snapshot` ; la plupart des
  handlers de `rest.rs` et `automations.rs` n'ont pas de commentaire de documentation.

## Appairage Android TV

Le contrat versionné est dans
[`plugins/androidtv/openapi.json`](<../../../plugins/androidtv/openapi.json>).
Les seules passerelles accessibles appartiennent aux instances `androidtv`
activées. Le constructeur et GET ne lancent aucun échange d’appairage.

| Route | Fonction |
|---|---|
| `GET /api/plugins/androidtv/{instance}/pairing` | État public : phase, génération, échéance Unix en ms, code d’erreur et message traduit ; aucune identité ni saisie. |
| `POST …/pairing`, corps `{}` | Geste humain : préparer l’identité et demander le code sur la télévision ; 202. Tentative active ou identité déjà enregistrée : 409. |
| `PUT …/pairing`, corps `{generation, code}` | Soumettre les six caractères hexadécimaux. 200 après accusé de la télévision et enregistrement durable au coffre. |
| `DELETE …/pairing`, corps `{generation}` | Annuler la tentative active ; 204. Une identité durable n’est jamais effacée par cette route. |

Les écritures exigent une session humaine PIN et refusent invités et démos.
Les gardes Host, origine et foyer restent communes au routeur. Le corps JSON
est limité à 1024 octets ; les champs inconnus sont refusés, sans réafficher
leur valeur. Instance absente ou désactivée : 404 ; tentative périmée ou
occupée : 409 ; code invalide ou refus : 422 ; erreur de protocole/connexion :
502 ; coffre ou pilote indisponible : 503 ; délai dépassé : 504. Les erreurs
portent un message traduit contrôlé, jamais le code entré ou une erreur TLS
brute. L’audit structuré identifie l’acteur, l’instance, l’opération, son identifiant
de corrélation et le résultat sans sérialiser le corps, les certificats, la clé ou la preuve.

Une annulation acceptée invalide la génération et ferme la session possédée.
Après le début de l’enregistrement atomique, la passerelle refuse l’annulation
avec 409 : elle n’annonce jamais une annulation suivie d’un enregistrement
caché. Échec de persistance : aucune nouvelle identité utilisable et ancienne
entrée durable conservée. Le code de télévision et le PIN Moli sont distincts.

Les contenus passent par `POST /api/command` et le point texte
`<instance>:tv/play_media`, donc par la garde habituelle. La valeur est le
JSON `{service,kind,target}` du contrat `moli-media-target` : 4096 octets au
maximum, cible de 2048 octets. Aucun lancement direct depuis ces routes
HTTP d’appairage. Une transmission réussie ne confirme pas le programme en
lecture ; seules les observations reçues alimentent les métadonnées.

## Compteurs AUTO-H2

Le [contrat des compteurs](<compteurs.md>) détaille les valeurs, commandes, identités,
limites et garanties de reprise. Le schéma [OpenAPI des commandes](<../preuves/documents/api/counter-command.openapi.yaml>)
complète `POST /api/command` : `value` en lecture seule, `increment` et `reset` à `null`,
`request_id` conservé lors d’un retry. MCP `command` porte les mêmes champs.

## Invités liés à une réservation

La création et modification humaines des personnes acceptent le champ optionnel
`reservation: { "instance": "sejours", "id": "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa" }`.
À la création, le champ absent signifie sans liaison. À la modification, un champ absent
préserve la liaison existante ; seul `null` la retire explicitement. Une liaison
valide ferme l’accès hors de sa fenêtre, si la source est hors ligne/annulée/expirée,
y compris pour une session et un SSE déjà ouverts. Les commandes gardent le contrôle
jusqu’à leur émission. Les comptes membre/propriétaire ne conservent pas cette liaison.
Voir le [contrat des réservations](<reservations.md>), notamment la fraîcheur et les limites.

## Commandes de minuteur (AUTO-H1)

Le transport `/api/command` et l'outil MCP `command` acceptent `start` (secondes
entières de 1 à 604800) et `cancel` (null), avec le `request_id` commun. Le démarrage
capture les activations validées à cet instant ; les retries ne réarment pas le minuteur.
`state`, `remaining`, `generation`, `deadline` sont en lecture seule et `finished` est
une occurrence interne, jamais une commande client. Une retenue 202 n'est pas un succès
d'exécution. Schémas et erreurs : [OpenAPI](<../preuves/documents/api/timer-command.openapi.yaml>) ;
persistance et reprise : [minuteurs](<minuteurs.md>).


## Invitations datées et vue invitée

Un propriétaire (ou le code de la maison tant qu'aucun propriétaire n'existe) gère
les personnes. Les limites de compte sont indépendantes d'une éventuelle réservation.
Toutes les dates sont des millisecondes Unix UTC ; le compte invité est actif dans
`[starts, expires)` (une borne absente laisse ce côté ouvert). `starts < expires`
est exigé quand les deux sont renseignés. Le serveur refuse les dates non représentables.
Un membre/propriétaire ne conserve ni ces bornes ni les restrictions de réservation.

| Méthode | Route | Entrée / résultat |
|---|---|---|
| GET | `/api/people` | Propriétaire : personnes avec `starts`, `expires`, `reservation`, `has_password` ; jamais de mot de passe ni de code d'invitation. Invité : sa propre référence seulement, pas les allées et venues du foyer. |
| POST | `/api/people` | Corps humain : `name`, `role`, `rooms?`, `starts?`, `expires?`, `reservation?` ; `201`, ou `422` si invalide. |
| PUT | `/api/people/{id}` | Même corps ; pour `starts`, `expires`, `reservation`, champ absent = conserver, `null` = retirer explicitement. Une période invalide ne modifie pas la personne. |
| POST | `/api/people/{id}/invite` | Propriétaire : nouveau code existant à usage unique et son expiration (sept jours). Remplace l'invitation précédente. |
| POST | `/api/invitation` | `{code, password}` : choisit le mot de passe et ouvre le cookie personnel ; `401` avant `starts`, après `expires`, code consommé/invalide. Un refus avant le début ne consomme pas l'invitation. |
| POST | `/api/session` | `{login, password}` : `401` si le compte n'est pas encore ou plus actif ; le code PIN du foyer reste un mécanisme distinct. |

Le lien `https://moli.example.org/#invite=ABCDEFGH` porte seulement le code existant.
Son QR est calculé localement dans le navigateur (module chargé à la demande, aucun
service tiers). Le fragment n'entre pas dans la requête HTTP et est retiré de l'entrée
d'historique avant l'affichage du formulaire. Aucun code n'est ajouté à `people.json`,
au stockage web ou aux journaux ; seul le HMAC existant persiste. Le lien reste une
invitation secrète à remettre par le propriétaire ; Moli ne l'envoie à personne.
L'adresse est celle de l'origine courante : elle doit être joignable par son destinataire.
Une invitation créée plus de sept jours avant le début doit être renouvelée si elle expire.

Le rachat réserve l'usage sous le verrou d'écriture du livre et sauvegarde le retrait
du code avant toute mutation asynchrone du mot de passe. Le concurrent est refusé
avant de modifier le coffre ou les sessions. Un échec après cette admission ne
réactive pas le code : le propriétaire renouvelle l'invitation. Un refus avant le
début ou un mot de passe invalide ne consomme rien.

Le formulaire Personnes affiche les dates dans le fuseau du navigateur. Une édition
sans changement préserve la milliseconde initiale, même pendant le repli d'heure ; une
nouvelle heure locale ambiguë ou inexistante est refusée. La fin est exclusive.

Les bornes sont recontrôlées sur chaque requête, pendant le SSE et avant l'émission d'un
ordre déjà pris par un pilote ou retenu en approbation. Un compte hors période perd donc
aussi l'accès par ses cookies existants. Les limites existantes suffisent : dix sessions
actives au plus par personne, durée de trente jours, toujours interrompue par la période
du compte et, si liée, celle de la réservation. Aucun quota cumulatif de visites ajouté.

La vue web invitée ne propose que les pièces autorisées, le mot de passe personnel et
la déconnexion, y compris si le fragment demande l'Atelier ou une autre page du foyer.
`GET /api/home` renvoie `{}`, `GET /api/plan` un plan vide, les images du plan sont
refusées. Les appareils/états/commandes restent filtrés côté serveur. La serrure garde
la politique existante : un mot de passe d'invité n'est pas le PIN humain. Une ouverture
demandée attend `202` ; l'invité ne peut pas l'approuver lui-même. La validation humaine
recontrôle ses droits avant toute émission. Aucun appareil réel n'a servi aux tests.

### Affectations temporelles AUTO-H3

`command` (REST/MCP) accepte les chaînes des points `temporal` : date `YYYY-MM-DD`,
heure `HH:MM:SS`, date-heure avec fuseau déclaré dans `kind.spec.timezone`. La valeur
canonique d'un instant est UTC avec suffixe Z ; les heures locales sautées ou
ambiguës sans choix sont refusées (422). Succès après durabilité, garde et journal
communs. CLI : `moli-os temporal <appareil> <valeur>`. Formats, refus et limites :
[contrat](<dates-heures.md>), [OpenAPI](<../preuves/documents/api/temporal-command.openapi.yaml>).


### Dépendances exécutables et plannings

`/api/dependencies` liste les définitions configurées ;
`/api/dependencies/schedule/{device}` lit les deux versions (GET) ou prépare un brouillon
(PUT avec `expected`, `definition`). `/preview` renvoie l’aperçu des versions et graphes
concernés ; `/approve` le publie seulement avec une session PIN vérifiée. UI sans PIN,
MCP et CLI ne peuvent pas valider. Éditions et validations périmées renvoient 409.
Voir [le contrat](<plannings.md>) et [OpenAPI](<../preuves/documents/api/dependencies.openapi.yaml>) pour les
schémas, erreurs, bornes et garanties de persistance. MCP : `list_dependencies`,
`get_dependency`, `save_dependency_draft`. CLI : `moli-os dependency list|get|preview|draft`.


Pour les points calculés AUTO-K1, les mêmes routes prennent `kind=computed` et une
définition `aggregate`. L’aperçu ajoute `related` (sources courantes liées et calculs
affectés), vérifié à nouveau avant publication. La confirmation est bornée à 512 Kio.
Les événements `state` peuvent porter `source_ts` : `ts` date la publication, tandis
que `source_ts` conserve l’âge de la donnée dérivée ; son absence garde le protocole
habituel. Voir [calculs.md](<calculs.md>) et le schéma OpenAPI commun.
### Scènes d’état voulu

`GET /api/scenes/{id}/preview` lit le courant validé et sa portée réelle ;
`POST /api/scenes/{id}/run` accepte cet aperçu exact (202, aucune autorité dans le
corps). `GET /api/scene-runs/{id}` expose les résultats par cible ;
`POST /api/scene-runs/{id}/cancel` révoque ce qui n’est pas émis. Les résultats
sont éphémères, sans rejeu après redémarrage. L’origine du client est conservée
et chaque commande passe par la garde ; acquittement et confirmation sont distincts.

Publication : les routes communes `/api/dependencies/scene/{id}` manipulent
brouillon, CAS, aperçu des graphes/portée et validation humaine PIN. La publication
d’un aperçu est bornée à 512 Kio ; les autres corps JSON restent bornés à 256 Kio.
MCP : `preview_scene`, `run_scene`, `get_scene_run`, `cancel_scene_run` ;
`get_dependency` et `save_dependency_draft` acceptent `kind` (`schedule` par défaut,
`scene` ajouté), sans faculté de publier. CLI : `dependency … --kind scene` et
`scene preview|run|status|cancel`, uniquement vers le serveur lancé.

[Contrats et limites](<scenes.md>) ; [OpenAPI des scènes](<../preuves/documents/api/scenes.openapi.yaml>)
et [définitions communes](<../preuves/documents/api/dependencies.openapi.yaml>). Aucun accès invité
ni mutation de démonstration sur ces opérations.

## Activation explicite Google Cast

Contrat : [`plugins/cast/openapi.json`](<../../../plugins/cast/openapi.json>).
Seules les instances `cast` activées dans la configuration ont une passerelle.

| Route | Effet |
|---|---|
| `GET /api/plugins/cast/{instance}` | Phase, génération, candidats et erreur traduite ; aucun scan, pin ou identifiant de coffre. |
| `POST /api/plugins/cast/{instance}/discovery` | Corps `{}` ; recherche bornée de candidats, aucune activation. |
| `PUT /api/plugins/cast/{instance}/activation` | `{generation,candidate,exclusive:true}` ; cible issue de la génération exacte, confirmation de propriété et persistance préalable. |
| `DELETE /api/plugins/cast/{instance}/activation` | `{generation}` ; retrait et invalidation immédiats, succès après persistance. |

Lecture réservée au foyer, invités refusés ; mutations liées à la session PIN
humaine, démo refusée. Corps JSON fermés de 1 Kio. Aucun hôte, URL, pin ou
certificat n’est accepté comme cible par HTTP. Une ancienne génération donne
409, une cible invalide 422, un conflit de propriété 409 et un coffre
indisponible 503. Les mutations sont auditées avec instance, acteur, opération
et résultat, sans contenu sensible.

AUTO-K3 : `GET /api/durations/{id}` expose le dernier bilan durable en millisecondes
(acquis, connu, inconnu, fenêtre, entrée et checkpoint). Définitions `duration` sous
`kind=computed`, même validation humaine. MCP `get_duration` et CLI `dependency duration`.
Voir [durées](<durees.md>) et [OpenAPI](<../preuves/documents/api/dependencies.openapi.yaml>).
