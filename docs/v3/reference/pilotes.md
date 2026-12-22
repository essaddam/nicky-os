# Les pilotes

> Référence fonctionnelle reprise et raccordée à la V3. Les limites de qualification sont conservées.
> État transversal et écarts : [synthèse V3](../synthese.md).

Les mécanismes détaillés ci-dessous sont organisés avec leurs restrictions d’origine. Les décisions de conception et les résultats de banc restent attribués à leur version ; aucun déploiement n’est déduit d’un test.


Un pilote relie un système extérieur (pont Zigbee, box, caméra, télé…) au hub. Chaque
pilote natif appartient à `plugins/<kind>/` avec son paquet du catalogue
(manifeste, onboarding, fixtures : voir [profils.md](<profils.md#le-catalogue-dintégrations>)).
Les appareils HTTP simples n'ont pas besoin de pilote : ils passent par un
[profil déclaratif](<profils.md>).

## Comment un pilote marche

### Chemin MQTT de compatibilité V7

Avec `[modules]`, tous les pilotes et profils actuels utilisent la façade commune
de `DriverCtx` : observations sur `in/`, admission unique par le Hub, puis `val/`
ou `evt/` ; commandes gardées sur `cmd/`, issues sur `res/`. Le transport démarre
avant les pilotes. Les services privés et les propriétaires métier du Hub sont
conservés. L’assistant, les automatismes persistants et les compositions restent
actifs dans les trois topologies.

La façade conserve les protocoles dans le core pendant leur portage. L’arrêt puis
le retrait de `[modules]` rétablit le chemin historique ; le cache reste écrit
dans les clés natives. Les clés MQTT hors grammaire ont une correspondance
injective vérifiée. Le rythme peut être déclaré par instance (`driver.health`)
ou par appareil (`driver.health_devices`) ; sans déclaration, le repli de
compatibilité est explicitement événementiel.

L’inventaire du raccord et des adaptations de portage, conservé dans
`docs/reports/2026-11-14-facade-pilotes-v7.md`,
distingue les 37 pilotes natifs, les huit profils, les services privés, les preuves
fournisseur encore nécessaires et les bornes. Ces raccords simulés ne qualifient
ni une maison réelle ni sa charge, vérifiée séparément par #148.

### Le contrat (`engine/moli-runtime/src/driver.rs`)

```rust
pub trait Driver: Send + Sync + 'static {
    fn kind(&self) -> &'static str;
    fn run<'a>(&'a self, ctx: &'a mut DriverCtx) -> BoxFuture<'a, anyhow::Result<()>>;
}
```

`run` est censé tourner pour toujours. S'il rend la main (`Ok` ou `Err`) ou panique, le
superviseur (`engine/moli-runtime/src/supervisor.rs`) le relance :

- attente de 1 s, doublée à chaque échec, plafonnée à 60 s ;
- remise à 1 s si l'exécution précédente a duré au moins 60 s ;
- statut public : `starting`, `running`, `waiting{reason}`, `backoff{error, retry_in_ms}`, `stopped` ;
- à chaque échec, la file de commandes est **vidée** (chaque ordre en attente reçoit le refus
  `driver restarting`) et les appareils de l'instance passent **hors ligne** : rien ne part
  plus tard par surprise, et un automatisme ne raisonne pas sur des valeurs périmées.

### `DriverCtx` : ce qu'un pilote peut faire

Le contexte est limité à **sa** instance : un appareil d'une autre instance est refusé.

| Méthode | Rôle |
|---|---|
| `instance()`, `device_id(native)` | identité de l'instance, fabrique `<instance>:<native>` |
| `upsert_device(Device)` / `remove_device(id)` / `devices()` | publier, retirer, lister ses appareils |
| `known_devices()` / `known_point_keys(device)` | retrouver les identités et clés déclarées ou mises en cache de sa seule instance, sans en déduire leur fraîcheur |
| `set_state(device, key, value)` | enregistrer une valeur ; diffusée seulement si elle change ; clé inconnue ignorée |
| `pulse_state(...)` | idem mais toujours diffusée (appui de bouton : deux appuis = deux événements) |
| `set_availability(device, online)` | en ligne / hors ligne |
| `next_command()` | prochaine commande (annulable) ; `None` à l'arrêt |
| `ready()` / `wait_for(reason)` | « opérationnel » / « bloqué sur une action humaine » (affiché partout) |
| `secret(name)`, `store_secret`, `forget_secret`, `can_store_secrets()`, `secrets_problem()` | coffre chiffré, rangé par instance |
| `scoped_secrets()` | même espace de coffre, possédé par une tâche de fond ; aucune autre instance accessible |
| `provide_snapshots(device, source)` | l'appareil sait produire une image à la demande (caméras) |
| `cancelled()` | se résout à l'arrêt du système |

**Commandes.** Le hub valide avant le pilote : point existant, `access.write`, valeur
conforme au `kind`. Puis il pose un `CommandRequest { point, device, key, value }` dans une
file de 64 par instance (pleine : `Busy`). Le pilote répond `reply(Ok|Err)` dès que l'ordre
est remis à l'appareil. Le hub attend 5 s au plus ; chaque ordre porte cette **échéance**
(`CommandRequest::deadline`) : `next_command()` refuse lui-même (`expired`) un ordre que
personne n'attend plus, il n'atteint jamais le pilote (une lampe de chambre allumée des
heures après « échec », c'est pire qu'un refus). Un pilote dont l'envoi peut attendre
(connexion, file d'un pont) vérifie `CommandRequest::abandoned()` juste avant chaque étape qui
envoie : échéance passée **ou appelant parti** = l'ordre ne part plus. Une fois parti, sa
réponse est attendue et gardée (absence de réponse = non confirmé, pas « non envoyé »), sans
rejeu. En HTTP : `moli_net::plain_if` (exemple : `moli-nuki`). Derrière un cloud (une connexion par requête, des
secondes de latence), `moli_runtime::orders` tient la discipline commune : `OrderLine` (un
ordre en vol, dans l'ordre reçu, file bornée, instant limite absolu, au moins une seconde
devant soi pour partir, « non envoyé » / « peut-être parti, jamais renvoyé ») et
`Confirmations` (la valeur demandée doit se relire avant une limite, sinon la maison est
prévenue) ; le pilote ne fait que le réseau, à côté de sa boucle (`moli-ariston`,
`moli-voltalis`). La confirmation arrive ensuite comme une
mise à jour d'état normale (Sonos et Tapo publient la valeur dès le succès).

**Images.** Une caméra déclare une `SnapshotSource` (`engine/moli-runtime/src/media.rs`).
Le hub l'appelle quand une surface demande une image : rien n'est récupéré pour rien.

### Identité et étiquettes

- `DeviceId` = `<instance>:<identifiant natif stable>` (adresse IEEE, UUID, numéro de série,
  MAC…). **Jamais dérivé d'un nom.** Un `/` dans l'identifiant natif devient `_`
  (`/` sépare l'appareil de la clé dans un `PointId` = `<device>/<clé>`).
- L'id d'instance (`[[driver]] id`) préfixe tous ses appareils **et** range ses secrets
  (`<instance>/<nom>`) : ne jamais le renommer.
- `native_name` et `native_room` sont des suggestions du système d'origine. Le nom et la
  pièce choisis par l'humain sont des **étiquettes** (`data/labels.toml`), qui gagnent
  toujours et ne changent jamais une identité.

### Déclarer un pilote (`apps/server/moli-os/src/config.rs`, `main.rs`)

```toml
[[driver]]
id = "enceinte"         # non vide, sans ':' ni '/', unique ; réservés : core, assistant, automations
kind = "sonos"          # z2m, hue, tuya, reolink, sonos, philips, frigate, bambu, tapo, igd, nuki, helpers, profile
# enabled = false       # désactive l'instance sans la supprimer

[driver.options]        # s'applique au [[driver]] qui précède ; clés inconnues refusées
host = "192.168.1.x"
```

`moli-os check-config` construit chaque pilote (donc valide ses options) sans le lancer.
Les `kind` connus sont la liste `KINDS` à côté de `build_driver` (`apps/server/moli-os/src/main.rs`) :
un `kind` absent de la liste est inconnu, et un test vérifie que chacun est bien construit.
Ajouter un pilote = une crate, une branche du `match`, une entrée de `KINDS` et un paquet
`plugins/<kind>/` (le test `the_catalogue_describes_every_driver_and_built_in_profile`
l'exige).

### Secrets

- Coffre chiffré `data/secrets.enc` (ChaCha20-Poly1305). La clé maître vient uniquement de
  l'environnement : `MOLI_MASTER_KEY_FILE` (de préférence) ou `MOLI_MASTER_KEY`
  (fournie par un gestionnaire de secrets). Détails : [coeur.md](<coeur.md>).
- Un humain y range une valeur par un tube, jamais au clavier :
  `printf %s "$V" | moli-os secrets set <instance> <nom>` ; `moli-os secrets forget <instance> <nom>`.
  Redémarrer moli-os ensuite (les pilotes lisent leurs secrets au démarrage).
- Seuls `z2m` (`password_env`) et, en option, `hue` (`app_key_env`) lisent un secret dans une
  variable d'environnement ; la config ne contient que le **nom** de la variable.
- Aucune surface ne sert jamais un secret.

## Briques réseau partagées : `moli-net`

`shared/rust/moli-net/src/lib.rs`, `upnp.rs`, `legacy.rs`.

| Brique | Usage |
|---|---|
| `PinnedHttps` | HTTPS vers un appareil du LAN au certificat auto-signé : empreinte SHA-256 **épinglée au premier contact** (TOFU), puis exigée. Construit sans empreinte, l'objet adopte celle de la première poignée de main (sous un seul verrou) et refuse ensuite toute autre (`PIN_MISMATCH`) ; une empreinte fournie est normalisée (minuscules, sans `:`) ; `pinned_fingerprint()` la donne. Délai 4 s par étape, keepalive TCP (60 s / 15 s), une connexion réutilisée avec un seul nouvel essai pour les requêtes rejouables. `send_once` (connexion, appui de touche : jamais rejoué), `send_slow` (caméra sur batterie), `stream` (SSE), `handshake` (épingle avant tout envoi de secret : le pilote stocke l'empreinte, puis construit l'objet qui porte le secret). En-tête `Host` **avec le port** sauf 443. **Corps bornés** : 4 Mio (`MAX_BODY`), 16 Mio pour `send_slow` (`MAX_SLOW_BODY`, images) ; au-delà, erreur `body too large`, jamais rejouée. `stream` n'a pas de fin par nature : l'appelant borne ce qu'il accumule. |
| `PinnedTls` | même épinglage pour un autre transport TLS (MQTT de Bambu) |
| `legacy.rs` | webpki ne sait pas lire un certificat **X.509 v1** (station Reolink). Le certificat est accepté sur son empreinte ; la signature de la poignée de main est vérifiée à la main avec la clé RSA, P-256 ou P-384 extraite du DER. |
| `public_tls()` | TLS vérifié contre les autorités publiques (liste Mozilla embarquée : l'image n'a pas de magasin système) |
| `plain()` / `plain_with_headers()` | HTTP en clair, une connexion par requête (UPnP, API JSON locales), corps borné à 4 Mio |
| `plain_if(…, wanted)` + `NotSent` | comme `plain`, pour un ordre : `wanted` est demandé avant de se connecter, une fois connecté et avant d'écrire ; non voulu = `NotSent` (rien n'est parti). Après l'écriture, la réponse est attendue quoi que dise `wanted` |
| `web(host, port, tls, req, limit, max_body)` + `WebUrl::parse` | une requête vers une API web, délai global et taille de réponse bornés ; `WebUrl` n'accepte que `http(s)://` et refuse `user@host`. Utilisé par l'assistant et les webhooks des automatismes. |
| `web_once(host, port, tls, req, limit, max_body)` | un seul envoi sans redirection ni retry, délai global et corps bornés ; `OnceError::BeforeSend` garantit que rien n'a été remis à HTTP, `AfterSend` est ambigu. Le pilote décide du retour à l'humain pour un renouvellement OAuth ambigu. La tâche de connexion est abandonnée avec la requête. |
| `upnp` | `discover` (SSDP `M-SEARCH` vers 239.255.255.250:1900), `fetch` (description), `soap` (action), `control_url`, lecture XML minimale par nom de balise |

En cas d'empreinte différente, l'erreur contient `PIN_MISMATCH` : les pilotes passent alors
en `waiting` avec la commande `moli-os secrets forget <instance> cert` (ou `cert_sha256`).

## `wyoming` : supervision des services vocaux locaux (`plugins/wyoming`)

- **Périmètre** : surveiller Piper, Whisper et openWakeWord, sans posséder le
  pipeline voix. L'assistant et les annonces Sonos gardent `moli-net::wyoming` ;
  HA conserve l'usage voix jusqu'à validation.
- **Configuration** : une instance par service, `host` et `port` obligatoires
  fournis par le propriétaire (D5) ; `every = 60` secondes (10–3600),
  `timeout = 4` secondes (1–10). Aucun secret ni découverte automatique.
- **Identité** : `<instance>:service`, indépendante de l'adresse, du port et
  du programme annoncé.
- **Protocole** : une requête `describe`, une réponse `info`, fermeture ;
  en-tête et bloc JSON limités à 64 Kio chacun, longueurs typées, objets exigés,
  aucune charge binaire acceptée. Délai global et annulation de la sonde.
- **Points RO** : `available` (OnOff), `last_error` (message local traduit et
  expurgé), `models`, `program`, `version`, `voices` (textes bornés). Les listes
  sont triées et dédupliquées. Disponibilité de l'appareil = résultat valide
  de la sonde ; après échec ou arrêt, hors ligne et métadonnées effacées.
- **Rythme** : première sonde immédiate, puis période complète après chaque
  résultat ; aucun nouvel essai immédiat ni rafale de rattrapage.
- **Tests et état** : [contrat Wyoming](<wyoming.md>), fixtures synthétiques et
  faux serveur TCP. Garde-fou complet réussi (735 tests, formatage, Clippy,
  catalogue et fuites génériques) ; aucune qualification réelle avant H1.

## `z2m` : Zigbee via Zigbee2MQTT (`plugins/z2m`)

- **Couvre** : tous les appareils Zigbee que Zigbee2MQTT sait décrire (~4 000), sans code par marque.
- **Protocole** : MQTT local (1883 par défaut), abonnement à `{base}/#`. Commandes publiées sur `{base}/{friendly_name}/set`.
- **Configuration** :

```toml
[[driver]]
id = "z2m"
kind = "z2m"
[driver.options]
host = "127.0.0.1"          # défaut
port = 1883                 # défaut
base_topic = "zigbee2mqtt"  # défaut
# username = "moli-os"
# password_env = "MOLI_Z2M_PASSWORD"   # NOM de la variable, jamais le mot de passe
# client_id = "…"                      # défaut : moli-os-<instance>
```

- **Secrets** : mot de passe MQTT éventuel dans la variable d'environnement nommée par `password_env`.
- **Points** : construits depuis les `exposes` du message retenu `bridge/devices` (`src/catalog.rs`). Clé = propriété Z2M ; les composites sont aplatis (`color.x`). Écriture si le bit `set` de Z2M est présent, **sauf** membres d'un composite (Z2M refuse un membre seul). Une exposition de catégorie `config` a la sémantique `config`. Les énumérations numériques sont exposées en texte et reconverties en nombre à l'envoi.
- **Identité** : adresse IEEE. Le `friendly_name` ne sert qu'au routage des sujets.
- **Découverte** : chaque nouveau `bridge/devices` recharge le catalogue (appareils disparus retirés ; coordinateur et appareils désactivés exclus). Disponibilité via `<nom>/availability` (`{"state":"online"}` ou `online`).
- **Pièges** : Z2M ne rejoue pas les états aux nouveaux abonnés. Les appareils sur secteur (routeurs) sont donc interrogés une fois par exécution via `/get`, un toutes les 500 ms pour ne pas saturer le réseau ; les appareils endormis restent couverts par le cache d'état du hub. Taille de paquet portée à 4 Mio (`bridge/devices` grossit avec le réseau). Les propres `/set` et `/get` de Moli reviennent par `#` : ignorés. Une commande reçue avant que le broker ait accepté la connexion (`ConnAck`) est **refusée** (`broker injoignable`) au lieu d'être acquittée puis perdue ; toute erreur de connexion termine l'exécution (le superviseur vide la file et reconnecte).
- **Tests** : `src/catalog.rs` sur des fixtures réelles `plugins/z2m/fixtures/bridge_devices.json` (7 appareils) et `state.json` : typage, décodage, encodage des commandes, composites, lectures à la demande.

## `huawei-lte` : lecture HiLink (`plugins/huawei-lte`)

Client XML natif à routes fixes, sessions/jetons bornés, seul POST de login type4
explicitement choisi. TLS épinglé avant secrets ; pas d'autre variante tentée,
administration, SMS ou présence. Au plus11 points RO, tous en famille Diagnostic
(B1), signaux dBm/dB, compteurs B/débits B/s et durée s, grands entiers protégés.
Corps1 Mio, échange5 s/cycle30 s/16 requêtes, un rétablissement. La SIM absente et
la connexion non prouvée ne produisent pas de trafic frais. [Contrat et limites](<../../../plugins/huawei-lte/README.md>),
[onboarding](<../../../plugins/huawei-lte/onboarding.md>). Qualification réelle après H1.

## `hue` : Philips Hue (`plugins/hue`)

- **Couvre** : lumières, interrupteurs (boutons), détecteurs (mouvement, température, luminosité, contact), batteries, pièces et zones Hue.
- **Protocole** : HTTPS CLIP v2 local (443), certificat épinglé. Chargement complet `GET /clip/v2/resource`, puis flux d'événements SSE `/eventstream/clip/v2`. Commandes en `PUT /clip/v2/resource/light/<id>` (ou `grouped_light/<id>`).
- **Configuration** :

```toml
[[driver]]
id = "hue"
kind = "hue"
[driver.options]
host = "192.168.1.x"
# app_key_env = "MOLI_HUE_KEY"   # optionnel : clé fournie par l'environnement au lieu de l'appairage
# cert_sha256 = "…"              # optionnel : empreinte du pont si le coffre est indisponible
```

- **Secrets** (instance) : `app_key`, `client_key`, `cert_sha256`, écrits par le pilote lui-même lors de l'appairage. Il faut donc une clé maître.
- **Appairage** : statut `waiting` « Appuie sur le bouton du pont Hue » ; le pilote redemande toutes les 2 s (erreur Hue 101) jusqu'à l'appui. L'empreinte est stockée **avant** la clé, sur tous les chemins : sans empreinte connue (ni coffre, ni `cert_sha256`), poignée de main nue et `cert_sha256` stocké avant l'appairage comme avant l'usage d'une clé `app_key_env`. Clé révoquée (401/403) : la clé est oubliée et l'appairage recommence (sauf clé venue de `app_key_env` : `waiting`).
- **Points** : appareil Moli = `device` Hue, points issus de ses services. Lumière : `on`, `brightness` (%), `color_temp` (mired), `color` (« #rrggbb », envoyé au pont en CIE xy, `moli_core::color`) **écrivables** ; `color.x`, `color.y` en lecture (historique). En mode couleur le pont rend `mirek: null` : `color_temp` vaut alors `null`. `effect` (enum, écrivable) sur les ampoules qui ont des animations (gen 3 : `fire`, `candle`, `prism`, `sparkle`, `underwater`, `cosmos`…, `no_effect` pour arrêter). `button<N>` (enum des événements, en `pulse`), `battery`, `motion`, `temperature`, `illuminance` (lux, converti depuis `10000·log10(lux)+1`), `contact`. Un second service du même type est préfixé (`light2.on`). Disponibilité via `zigbee_connectivity`.
- **Pièces et zones** : publiées comme appareils avec `on` et `brightness`. **Pièces écrivables**, **zones en lecture seule** (une zone peut chevaucher une chambre protégée). Les `members` permettent à la garde de vérifier la pièce de chaque lampe.
- **Identité** : UUID du `device` Hue (ou de la pièce/zone). Le pont lui-même n'est pas publié.
- **Pièges** : un renommage ou un changement de pièce/zone déclenche un rechargement complet. Flux muet 10 min : réouverture et rechargement. Un message SSE (ou une ligne) qui dépasse 1 Mio sans fin : flux fermé, rouvert et rechargement complet. Les commandes tournent à côté du flux avec un budget de 4,5 s (sous les 5 s du hub). Le message « certificat changé » donne la commande `secrets forget <instance> cert_sha256` avec l'identifiant réel de l'instance. `Bridge` n'affiche jamais la clé en `Debug`.
- **Tests** : `src/model.rs` sur `plugins/hue/fixtures/resources.json` (pont réel) : pièces commandables, zones jamais, boutons, capteurs, événements partiels, encodage ; `src/bridge.rs` : parseur SSE découpé en morceaux, plafond de 1 Mio (ligne sans fin, `data:` sans ligne vide).

## `tuya` : Tuya Wi-Fi en local (`plugins/tuya`)

- **Couvre** : interrupteurs, prises, volets et tout appareil Tuya Wi-Fi joignable directement. **Par le cloud** (`src/cloud.rs`, lecture seule), quand les clés du projet cloud du foyer sont là : les capteurs **sur pile** sans adresse (catégories `mcs` porte, `sj` fuite, `ywbj` fumée, `pir`, `wsdcg`, `rqbj`, `cobj`, `sos`), qui ne parlent jamais sur le réseau local, et les **sous-appareils derrière une passerelle** Tuya. Mêmes identifiants Moli qu'en local (historique, étiquettes, portes de l'Accueil inchangés).
- **Cloud** : clés dans `/run/secrets/tuya-cloud` (Access ID puis Access Secret, une ligne chacun ; écrit par le lanceur du conteneur depuis un gestionnaire de secrets ; vide = pas de cloud), **ou** données par une personne dans Système → « Cloud Tuya » (code demandé, `PUT /api/integrations/tuya-cloud`), rangées chiffrées dans le coffre de Moli (`tuya/cloud_access_id`, `tuya/cloud_access_secret`), jamais renvoyées ; sans clés au démarrage, le pilote regarde toutes les 20 s et redémarre quand elles arrivent. Mise en place conseillée : un projet cloud Tuya, les appareils liés **un par un** en lecture (capteurs sur pile, sous-appareils des passerelles, passerelles), les prises restant locales (quota de messages) ; règle de messages de production : `devicePropertyMessage`, `deviceOnline`, `deviceOffline`, chiffrement AES-GCM. Région `cloud_region` (`eu` = Central Europe, défaut ; `eu-west`, `us`, `us-east`, `in`, `cn`). OpenAPI signée (HMAC-SHA256 : `client_id` + jeton + `t` + `nonce` + méthode, empreinte du corps, chemin) : jeton renouvelé 5 min avant ses 2 h, états `iot-03/devices/status` (20 par appel) et présence au démarrage puis **toutes les 30 min**. En direct : **service de messages** (Pulsar sur websocket `wss://mqe…:8285`, mot de passe `md5(id + md5(secret))[8..24]`, chaque message acquitté), contenu chiffré avec `secret[8..24]` (AES-128-ECB, ou AES-128-GCM quand la propriété `em` vaut `aes_gcm`), messages d'état (`devId` + `status`) et métier (`bizCode` `online` / `offline` / propriétés). Quota de l'essai gratuit : ~1 500 appels par mois sur 26 000. Commandes refusées (« lecture seule : vu par le cloud »).
- **Protocole** : 100 % local après import. TCP **6668** par appareil, connexion gardée ouverte. Versions **3.3** (trames `0x55AA`, CRC32, AES-128-ECB), **3.4** (HMAC-SHA256, clé de session négociée), **3.5** (trames `0x6699`, AES-128-GCM, même négociation). « 3.2 » est traité comme 3.3 ; **3.1 n'est pas géré**.
- **Configuration** :

```toml
[[driver]]
id = "tuya"
kind = "tuya"
[driver.options]
devices_file = "/data/tuya.json"   # défaut : data/tuya.json
# discovery = true                 # défaut : écoute des diffusions UDP
```

- **Secrets** : une clé locale par appareil, `key-<device_id>` (16 caractères), rangée par l'import.
- **Import** (une fois, puis à chaque nouvel appareil) : `plugins/home-assistant/tools/tuya-export.py` tourne **dans le conteneur Home Assistant** et lit, via le compte Tuya déjà lié à HA, la liste des appareils, leurs DP et leurs clés locales.

```sh
docker exec -i homeassistant python3 - --summary < tuya-export.py      # contrôle, sans secret
docker exec -i homeassistant python3 - < tuya-export.py \
  | docker exec -i moli-os /moli-os tuya import                        # clés jamais affichées
```

  Le script ne rafraîchit jamais le jeton de HA (cela révoquerait celui de HA) et refuse de tourner s'il expire dans moins de 15 min. `moli-os tuya import [--instance tuya] [--devices-file …]` refuse un terminal, range les clés dans le coffre et écrit `tuya.json` **sans clé**. Les champs `ip`, `version` et `room` modifiés à la main sont conservés. Redémarrer ensuite.
- **`tuya.json`** : `id`, `name`, `category`, `product`, `ip`, `version` (`"3.3"`, `"3.4"`, `"3.5"`), `room`, `gateway`, `dps[]` (`id`, `code`, `type`, `writable`, `unit`, `scale`, `min`, `max`, `step`, `range`).
- **Points** : clé = code du DP (`switch_1`, `cur_power`). Booléen → binaire ; entier → numérique divisé par `10^scale` ; enum → enum ; texte → texte ; `Json`, `Raw`, `Bitmap` ignorés. Unités : `mA` affiché en A, `℃` en °C, `度` en kWh. Écrivable si `writable` **et** type booléen, entier ou enum (jamais le texte libre). À l'envoi, un entier est arrondi au pas de l'appareil (si `step` > 1).
- **Découverte** : écoute UDP **6666, 6667** (jusqu'à 3.3) et **7000** (3.4+), sockets partagées (`SO_REUSEPORT`) avec localtuya de HA. L'adresse retenue est celle d'où vient la diffusion. Un appareil avec `ip` **et** `version` dans le fichier n'est pas modifié par la découverte. Sans `ip`, version par défaut 3.3. Une diffusion (n'importe qui peut en envoyer) ne fait jamais redescendre la version : quand le fichier dit 3.4/3.5, ou après une session 3.4/3.5 négociée (preuve que l'appareil a sa clé, gardée en mémoire jusqu'au redémarrage), seule l'adresse suit, et une version plus ancienne annoncée est dite une fois dans le journal.
- **Recherche par clé** (`src/seek.rs`, `seek = true` par défaut) : quand HA tourne sur la même machine, il tient 6666/6667 sous un autre utilisateur, donc `SO_REUSEPORT` ne partage rien et la découverte n'entend rien. Pour chaque appareil sans `ip`, Moli cherche qui écoute sur 6668 dans le /24 des appareils connus (adresses déjà prises exclues), puis demande à chaque adresse, avec la clé de l'appareil : en 3.3 un état chiffré par cette clé (`dps` lisible), en 3.4/3.5 la preuve de la négociation. Seule la bonne clé ouvre la conversation : aucune adresse n'est devinée. Au démarrage puis toutes les 15 min pour ceux qui manquent ; une paire adresse/appareil déjà essayée n'est jamais redemandée. Les capteurs Wi-Fi sur pile (portes `mcs`) n'écoutent jamais : jamais trouvés, c'est normal (ils ne parlent qu'au cloud).
- **Pièges** : heartbeat toutes les 10 s, connexion jugée morte après 35 s de silence, reconnexion avec attente jusqu'à 5 min. Les prises ne publient la puissance que sur demande : DP 18/19/20 redemandés toutes les 30 s. Un ordre de plus de 5 s n'est jamais envoyé (« un radiateur allumé des heures plus tard est pire qu'un refus ») ; un ordre non acquitté en 5 s est signalé. Appareil sans clé : ignoré avec un avertissement (relancer l'import).
- **Tests** : `src/protocol.rs` vérifié **octet par octet** contre pytuya (localtuya) pour les trois versions, négociation contre un appareil simulé, trames tronquées ou altérées ; `src/model.rs` (unités, échelle, écriture) ; `src/lib.rs` (fusion d'import sans clé dans le fichier) ; `src/device.rs` (jamais une version plus ancienne que celle prouvée ou que celle du fichier).

## `reolink` : caméras Reolink (`plugins/reolink`)

- **Couvre** : caméras et sonnette derrière un Home Hub (ou une caméra / un NVR seul). **Lecture seule** + images. Un canal hors ligne est gardé s'il a un nom **ou** l'identifiant d'une caméra (une caméra sur pile endormie) ; seul un emplacement vide est ignoré. Au premier inventaire, chaque canal est décrit dans le journal (`reolink channel` : en ligne, endormi, nommé, caméra), pour expliquer une caméra absente.
- **Protocole** : API HTTPS locale (443 par défaut), `POST /api.cgi?cmd=…` en lots JSON. Événements interrogés **chaque seconde** sur une connexion gardée ; liste des canaux rafraîchie toutes les 5 min.
- **Configuration** :

```toml
[[driver]]
id = "reolink"
kind = "reolink"
[driver.options]
host = "192.168.1.x"
# port = 443
```

- **Secrets** : `username`, `password` posés par l'humain (`moli-os secrets set reolink username`, puis `password`), et `cert` (empreinte) écrit par le pilote.
- **Points** (binaires, par canal, selon ce que le canal annonce) : `motion`, `person`, `vehicle`, `animal`, `package`, `doorbell`. Images JPEG via `cmd=Snap`.
- **Identité** : UID de la caméra (stable même si elle change de canal) ; à défaut `ch<N>` (numéro de canal, moins stable).
- **Pièges** : le certificat est épinglé par une poignée de main nue **avant** tout envoi d'identifiants ; c'est un **X.509 v1**, vérifié à la main par `moli-net`. Une seule session (jeton) est gardée même à travers les redémarrages du pilote : les stations limitent les sessions simultanées. Codes `-6`/`-7` : nouvelle connexion. Le jeton voyage dans l'URL : aucune erreur ne cite l'URL. Une caméra sur batterie peut mettre ~10 s à se réveiller (14 s accordées à l'image). Station injoignable : toutes les détections passent à `null` (jamais de « personne vue » périmée).
- **Tests** : `src/lib.rs` (événements lus aux deux niveaux `md`/`visitor` et `ai`, erreurs par commande, jeton masqué au débogage) ; `shared/rust/moli-net/src/legacy.rs` sur le certificat public réel du Home Hub (`plugins/reolink/fixtures/home-hub-cert.b64`).

## `roborock` : aspirateurs Roborock en Mi Home (`plugins/roborock`)

- **Couvre** : les aspirateurs Roborock **appairés dans Mi Home** (S6 et voisins : modèles
  `roborock.vacuum.*`, `rockrobo.vacuum.*`). Appairés dans l'appli Roborock, ils parlent un
  autre protocole (TCP 58867, clé du compte) : pas ce pilote. Paquet `plugins/roborock`.
- **Protocole** : **miIO local**, UDP 54321, aucun cloud. `hello` (identifiant et horloge de
  l'appareil), puis requêtes JSON chiffrées en AES-128-CBC (clé = MD5(jeton), IV =
  MD5(clé ‖ jeton)) et signées (MD5 de l'en-tête, du jeton et des données) ; une réponse est
  vérifiée (longueur, identifiant, somme) avant d'être déchiffrée. Socket UDP « connectée » :
  seul l'aspirateur est entendu. `miIO.info` d'abord : un appareil qui n'est pas un aspirateur
  Roborock n'est jamais piloté. Puis `get_status` toutes les 30 s, 5 s quand il travaille ou
  pendant la minute qui suit un ordre.
- **Configuration** :

```toml
[[driver]]
id = "aspirateur"
kind = "roborock"
[driver.options]
host = "192.168.1.x"
# port = 54321
# name = "Aspirateur"
```

- **Secrets** : `token` (32 chiffres hexadécimaux, posé par l'humain). Manquant ou illisible :
  statut `waiting`. Un mauvais jeton se voit comme un silence (l'appareil ne répond pas).
- **Points** : `control` (écriture seule, `start`, `pause`, `stop`, `home`, sémantique
  `control`), `state`, `error`, `battery` (%), `cleaning`, `fan_power`, `clean_time` (min),
  `clean_area` (m²).
- **Ordres** : un seul échange à la fois avec l'aspirateur ; file de 4 au plus, dans l'ordre
  reçu ; revérifié juste avant de partir (appelant présent, avant l'échéance absolue) ; envoyé
  **une fois**, jamais réessayé (python-miio réessaie : Moli non). `["ok"]` → fait ; refus →
  sa raison (bornée) ; pas de réponse 400 ms avant l'échéance du hub → « peut-être parti, non
  confirmé », puis nouveau `hello`. Sans liaison, un ordre est refusé tout de suite.
- **Identité** : identifiant miIO (`did`) donné par le `hello`. Un autre `did` à la même
  adresse : statut `waiting`, appareil hors ligne, rien n'est envoyé.
- **Pièges** : l'horloge de l'appareil sert d'horodatage (sa valeur + le temps écoulé + 1 s) ;
  après une lecture sans réponse, nouveau `hello` (il a pu redémarrer). Trois lectures sans
  réponse : hors ligne.
- **Tests** : `src/miio.rs` contre un paquet calculé à part (OpenSSL, `hashlib`), paquets
  hostiles refusés avant déchiffrement ; `src/model.rs` sur les fixtures reconstruites ;
  `src/tests.rs` : la vraie boucle avec le vrai hub contre un aspirateur simulé en UDP local
  (ordre unique, ordre sans réponse jamais renvoyé, file dans l'ordre, ordre abandonné jamais
  parti, autre appareil jamais piloté, garde).

## `samsung` : télé Tizen (`plugins/samsung`)

- **Transports** : WebSocket TLS local 8002 pour les touches et les applications ;
  SOAP UPnP RenderingControl sur l'hôte déclaré (9197) pour volume/sourdine absolus.
  Aucun SSDP, aucune destination issue d'une réponse ; WoL pour allumer (MAC requise),
  `KEY_POWEROFF` pour éteindre sans bascule.
- **Configuration** : `host` obligatoire ; `mac` facultative, `port = 8002`,
  `upnp_port = 9197`, `every = 30` secondes (10–3600). Options inconnues refusées.
- **Appairage** : coffre obligatoire. Première poignée TLS nue, empreinte `cert`
  persistée avant tout jeton, puis acceptation de Moli à l'écran et enregistrement
  de `token`. Certificat différent : refus ; vérifier la télé avant d'oublier
  `cert`. Jeton révoqué : oublier `token`, redémarrer et réaccepter Moli.
- **Identité** : `device.id` natif, persisté dans le coffre (`native_id`), indépendant
  du nom et de l'adresse ; une télé appairée peut redémarrer en veille.
- **Points** : `power`, `volume` (0–100), `mute`, `key` (touches compatibles Philips),
  `app` (identifiant Tizen en écriture seule). Pas de texte, URL, touche brute,
  touche de maintenance, ni application courante inventée après un lancement.
- **Ordres** : FIFO de quatre en attente, un en vol, échéance absolue, abandon
  vérifié avant émission et après connexion ; aucun rejeu. Après émission, réponse
  bornée et journal conservés même si l'appelant part ; échec ambigu signalé comme
  non confirmé. Les relevés ne bloquent pas la réception des commandes.
- **État** : observations seulement, `PowerState` explicite ; absence de réponse
  signifie hors ligne, jamais « éteinte ». UPnP absent : audio inconnu. Arrêt :
  tâches terminées, appareil hors ligne. Relevé toutes les 30 s sans rattrapage.
- **Preuves et limites** : fixtures synthétiques, serveurs TLS/SOAP sur boucle locale
  et contrats via le vrai hub ; aucune qualification matérielle avant H1.
  [Détails, bornes et références](<../../../plugins/samsung/README.md>).

## `sonos` : enceintes Sonos (`plugins/sonos`)

- **Couvre** : un lecteur Sonos par instance.
- **Protocole** : UPnP/SOAP en HTTP local, port **1400** (`AVTransport`, `RenderingControl`). Description lue sur `/xml/device_description.xml`. Interrogation toutes les 2 s (4 appels SOAP).
- **Configuration** : `host` seul (pas de découverte SSDP).

```toml
[[driver]]
id = "sonos"
kind = "sonos"
[driver.options]
host = "192.168.1.x"
```

- **Secrets** : aucun.
- **Points** : `playing` (lecture/pause), `volume` (0-100 %), `mute` **écrivables** ; `state`, `title`, `artist` en lecture (métadonnées DIDL échappées).
- **Identité** : UDN UPnP. Nom et pièce natifs = `roomName` Sonos.
- **Annonces vocales** (`[driver.options.announce]` : `media_base`, `tts`, `voice`, `volume`) :
  un point `announce` (texte, écriture seule). Une annonce est une commande comme une autre
  (garde et journal ; un agent ne parle pas la nuit sans accord). Le texte (500 caractères au
  plus) est dit par **Piper en local** (protocole Wyoming, `moli-net::wyoming`), le son est
  publié 5 minutes sous un nom imprévisible (`GET /api/media/<128 bits>.wav`), puis joué en
  **clip audio** par l'API locale du Sonos (WebSocket TLS sur 1443, `moli-net::ws`) : la
  musique baisse, l'annonce passe, la musique revient d'elle-même, comme le script HA
  `announce_sonos`. Le certificat du Sonos est épinglé au premier contact (secret
  `sonos/ws_cert`). **Choix « Commande bornée » du29octobre2026, candidat à qualifier** :
  trois annonces au total (travail actif et résultat retenu compris), une à la fois
  dans l’ordre reçu. La demande et son délai existant restent vivants jusqu’à
  `loadAudioClip` : une file, synthèse ou préparation trop lente entraîne un refus,
  sans prolongation implicite de30s ni acquittement immédiat de mise en file.
  Le reply positif atteste l’acceptation RPC ; un DONE corrélé et une lecture
  physique sont des faits distincts. Silence, identifiant absent, événement étranger
  ou perte de réponse ne prouvent pas la lecture ; aucun rejeu. Les issues tardives
  restent suivies sous borne et les erreurs deviennent des notices. Quiet activé
  après admission empêche l’ancien clip encore non remis, même après sa levée.
  Après remise, annulation/arrêt ne promettent ni arrêt du clip ni restauration
  physique. Ce candidat est limité aux simulations ; aucun fonctionnement réel
  nouveau ou join global du pilote n’est déduit de ces preuves.
- **Pièges** : description injoignable au démarrage = échec du pilote, relancé par le superviseur. Pas de gestion des groupes Sonos.
- **Tests** : lecture du SOAP et du DIDL doublement échappé.

## `philips` : télé Philips Android (`plugins/philips`)

- **Couvre** : alimentation, volume, sourdine, Ambilight, application en cours, touches de télécommande ; côté Android : **ouvrir une appli** et **ce qui se joue** (titre, image, lecture/pause).
- **Protocole** : API JointSpace en HTTPS local, port **1926**, authentification **digest** MD5 avec les identifiants d'appairage, certificat épinglé. Interrogation toutes les 5 s. Wake-on-LAN (UDP broadcast, port 9) pour allumer.
- **Configuration** :

```toml
[[driver]]
id = "tele"
kind = "philips"
[driver.options]
host = "192.168.1.x"
mac = "aa:bb:cc:dd:ee:ff"   # pour le Wake-on-LAN
# api_version = 6           # défaut
```

- **Côté Android** (`shared/rust/moli-androidtv`, réutilisable pour toute Google TV) : Android TV Remote v2 (TLS **6466**, certificat client, messages protobuf préfixés d'un varint ; la télé parle d'abord, ping toutes les 5 s, connexion morte après 16 s de silence) et Google Cast (TLS **8009**, enveloppe protobuf autour de JSON : état du récepteur puis canal média de l'appli). Deux connexions tenues par le pilote, reprises de 5 s à 60 s (veille profonde = ports fermés). Un ordre donné pendant une coupure est refusé, jamais rejoué.
- **Secrets** : `username`, `password` (identifiants d'appairage JointSpace, posés par l'humain), `cert` écrit par le pilote ; `atv_cert` / `atv_key` (PEM, l'appairage Android TV Remote **repris de HA**, `.storage/androidtv_remote_*.pem`, par tube) ; `atv_pin`, `cast_pin` écrits par le pilote. Le pilote ne fait **pas** l'appairage lui-même (provenance des identifiants : à vérifier, probablement repris de HA).
- **Points** : `power`, `volume` (0 à max lu sur la télé, 60 par défaut), `mute`, `ambilight` **écrivables** ; `app` : l'appli au premier plan (paquet Android, dit par Android TV Remote : JointSpace ne la connaît pas sur une Google TV), **écrire** un paquet, un lien ou le nom d'une appli connue (Netflix, YouTube, Disney+, Prime Video, Jellyfin, Moonlight) l'ouvre : son lien web d'abord (une Google TV peut refuser `market://launch?id=…`, vu sur une Philips le 9 oct.), puis celui du Store (`moli_androidtv::remote::app_links`). L'ordre attend la réponse de la télé : l'appli à l'écran ou 1 s sans refus = ouverte ; tous les liens refusés = erreur « la télé a refusé d'ouvrir … », dite à qui a demandé ; `media_app`, `media_state` (`playing`, `paused`, `buffering`, `idle`), `media_title`, `media_subtitle`, `media_image` (URL), `media_duration`, `media_position` (s) en lecture (Cast) ; `media_control` (`play`, `pause`, `stop`) en écriture seule ; `key` en **écriture seule** (enum de 24 touches : curseurs, `Confirm`, `Back`, `Home`, lecture, volume, chaînes, `Source`, `WatchTV`…).
- **Pièges** : la télé route sur l'en-tête `Host` **complet** : sans le port, elle répond 404 (d'où le `Host` avec port de `PinnedHttps`). Allumage : WoL puis 5 essais espacés de 2 s (l'API se réveille après). Extinction : `powerstate = Standby`, sinon touche `Standby` **seulement si** la télé est allumée (la touche bascule). Un appui de touche n'est jamais rejoué. En veille profonde l'API dort : appareil hors ligne et `power = false`.
- **Identité** : ⚠️ l'id natif est **l'adresse `host`** (`ctx.device_id(&config.host)`), pas un identifiant de l'appareil : un changement d'IP créerait un nouvel appareil.
- **Tests** : digest vérifié sur l'exemple de la RFC 2617.

## `frigate` : NVR Frigate (`plugins/frigate`)

- **Couvre** : caméras de Frigate : mouvement, objets vus, interrupteurs de Frigate, images. Et le **serveur** (appareil « Serveur Frigate », `<instance>:frigate-server`, déclaré au premier `frigate/stats`) : `running`, `version`, `uptime` (h), `inference_speed` (ms, premier détecteur), `detection_fps`, `gpu_load` et `cpu_load` (%).
- **Protocole** : sujets MQTT publiés par Frigate (`frigate/<caméra>/…`), sur le même broker que Z2M. Images par l'API HTTP interne de Frigate (`/api/<caméra>/latest.jpg?h=720`, port interne non authentifié).
- **Configuration** (tout a une valeur par défaut) :

```toml
[[driver]]
id = "frigate"
kind = "frigate"
# [driver.options]
# host = "127.0.0.1"
# port = 1883
# base_topic = "frigate"
# api = "http://127.0.0.1:5000"
```

- **Secrets** : aucun. ⚠️ Pas d'option d'identifiants MQTT (contrairement à `z2m`).
- **Points** : `motion`, `status` (texte), compteurs `person`, `car`, `dog`, `cat`, `bird`, `all` ; `detection`, `recording`, `snapshots` **écrivables** (publiés sur `…/<switch>/set` en `ON`/`OFF`).
- **Découverte** : une caméra apparaît quand elle publie `motion` ou l'état de `detect` (les zones publient aussi des comptes : elles sont ignorées). Disponibilité globale via `frigate/available`.
- **Identité** : nom de la caméra dans la config Frigate (c'est l'identifiant de Frigate).
- **Pièges** : abonnements ciblés, jamais les JPEG retenus (`…/snapshot`) ni `stats`. Broker injoignable : commandes refusées (pas mises en file), nouvel essai après 5 s.
- **Tests** : correspondance sujets → points.

## `ariston` : chauffe-eau Ariston Velis (`plugins/ariston`)

- **Couvre** : les chauffe-eau d'un compte **Ariston NET** servis par `medPlantData` : Velis
  Evo 2 et Andris 2 (au plus 4). Les autres modèles et les chaudières sont ignorés. Paquet
  `plugins/ariston`.
- **Protocole** : cloud Ariston NET (`www.ariston-net.remotethermo.com/api/v2/`, adresse fixée
  dans le pilote), jeton de session dans l'en-tête `ar.authToken`. État toutes les 3 min
  (20 s pendant une confirmation), réglages et erreurs toutes les 30 min.
- **Configuration** : aucune option. **Secrets** : `username`, `password` du compte (humain).
- **Points** : `on` (`control`), `mode` (`manuel`, `programme`), `setpoint` (40 à 80 °C, jamais
  au-dessus du plafond réglé sur l'appareil), `eco`, `max_setpoint`, `antilegionella`
  (`control`) ; en lecture `temperature`, `effective_setpoint`, `heating`, `showers`,
  `remaining` (min), `antilegionella_cycle`, `errors`.
- **Ordres** : file commune `moli_runtime::orders` (ci-dessus) : une seule fois, un à la fois,
  jamais en retard ; « fait » = le cloud a pris l'ordre, puis la valeur doit se relire dans
  les 3 min, sinon notice. Jeton refusé (401, 405) : renouvelé, jamais rejoué ; trois
  sessions refusées ou identifiants refusés : `waiting`. Quota (429) : pause de 15 min.
- **Tests** : fixtures reconstruites (aucune capture avant H1) ; la boucle contre un cloud
  simulé et le vrai hub (`src/tests.rs`) : relecture, ordre jamais confirmé, cloud lent,
  session expirée sans rejeu, identifiants refusés, plafond de consigne.

## `asuswrt` : diagnostic réseau authentifié (`plugins/asuswrt`)

Client JSON de lecture : `/login.cgi` puis trois hooks fixes `/appGet.cgi`, TLS
épinglé avant secrets, sélection vide par défaut et <=32 clients. Aucun hook libre,
administration, SSH/Telnet, scan ou présence. Corps1 Mio, JSON strict, inventaire512,
5 s/échange, cycle30 s/16 échanges, un rafraîchissement de session. Au plus139 points
RO, santé propre classée diagnostic. [Contrat, unités et limites](<../../../plugins/asuswrt/README.md>),
[onboarding](<../../../plugins/asuswrt/onboarding.md>). Qualification réelle après H1.

## `bambu` : imprimante Bambu Lab (`plugins/bambu`)

- **Couvre** : A1, P1, X1. Écritures : la lumière et `control` (`pause`, `resume`, `stop`, envoyés comme ha-bambulab : `{"print": {"command": …}}`), de sémantique `control` : **un agent qui les demande attend un humain** (garde du hub). Pas encore vu en vrai.
- **Protocole** : MQTT local en **TLS 8883**, utilisateur `bblp`, mot de passe = code d'accès. Sujets `device/<série>/report` et `device/<série>/request`.
- **Filament** (`src/ams.rs`) : chaque unité AMS devient un appareil `<série>_AMS_<n>` (emplacements 1 à 4 en clair, « PLA Basic · #FF6A13 · 85 % » ou « vide », indice d'humidité, température, en cours d'utilisation) et la bobine externe `<série>_ExternalSpool` (bobine, en cours d'utilisation), déclarés au premier rapport qui les cite. Les rapports partiels sont fusionnés clé par clé (un delta de l'AMS n'efface pas le reste). Format d'après le rapport MQTT documenté que lit ha-bambulab ; **pas encore vu en vrai**.
- **Configuration** :

```toml
[[driver]]
id = "bambu"
kind = "bambu"
[driver.options]
host = "192.168.1.x"
serial = "<numéro de série>"   # affiché sur l'imprimante et dans Bambu Studio
name = "Bambu A1"              # optionnel
```

- **Secrets** : `access_code` (code affiché sur l'imprimante, posé par l'humain), `cert` écrit par le pilote.
- **Points** : `state`, `progress` (%), `remaining` (min), `nozzle_temperature`, `nozzle_target`, `bed_temperature`, `bed_target`, `job`, `layer`, `total_layers`, `error`, `wifi_signal` (dBm), `printing` ; `light` (lumière de chambre) **écrivable**.
- **Identité** : numéro de série.
- **Pièges** : certificat épinglé au premier contact, **avant** l'envoi du code ; imprimante souvent éteinte (prise connectée) : nouvel essai d'épinglage chaque minute, puis pause de 30 s entre reconnexions. Les rapports sont des **deltas** fusionnés dans le dernier état ; rapport complet (`pushall`) demandé toutes les 5 min. Ne jamais journaliser les `MqttOptions` (le `Debug` affiche le mot de passe).
- **Tests** : rapport fusionné → points.

## `landroid` : tondeuses Worx Landroid (`plugins/landroid`)

- **Couvre** : les tondeuses Landroid **filaires** (protocole 0 du cloud Worx, dont la L1000
  WR147E.1). Les modèles Vision (protocole 1) sont ignorés. Paquet `plugins/landroid`.
- **Protocole** : cloud Worx seulement (la tondeuse n'a pas d'API locale). Session OAuth du
  compte (`id.worx.com`, client public de l'appli), liste des tondeuses
  (`api.worxlandroid.com/api/v2/product-items`) à la connexion seulement (30 min au moins
  entre deux lectures), puis **MQTT 3.1.1 sur websocket** (`moli-net::ws`, messages binaires)
  vers le broker que nomme le compte, accepté seulement sous `worxlandroid.com` ; le jeton
  d'accès voyage dans le nom d'utilisateur (autorisation personnalisée AWS IoT). État en
  direct sur le sujet `commandOut` de chaque tondeuse (sujets vérifiés : sans joker), ordres
  sur `commandIn`. Paquets codés par le codec de `rumqttc` (aucune dépendance nouvelle).
- **Configuration** : aucune option.

```toml
[[driver]]
id = "tondeuse"
kind = "landroid"
```

- **Secrets** : `username`, `password` (le compte Worx, posés par l'humain). Refusés : statut
  `waiting`, et plus aucun essai avant un redémarrage (Worx bloque les comptes qui insistent).
  « Trop d'appels » (429) : une heure d'attente. La session survit aux redémarrages du pilote
  et se renouvelle par son jeton de rafraîchissement 5 min avant sa fin, puis le pilote se
  reconnecte au broker avec le nouveau jeton (entre deux ordres).
- **Points** : `control` (écriture seule, `start`, `pause`, `home`, sémantique `control`),
  `state`, `error`, `battery` (%), `charging`, `battery_temperature`, `rain_delay` (0 à
  1 440 min, écrivable, sémantique `config`), `rain`, `rain_remaining`, `schedule` (`active`,
  `off`, `party`, écrivable, sémantique `control` : un planning rallumé fait partir la
  tondeuse plus tard), `schedule_week` (texte : les tontes de la semaine), `wifi_signal`,
  `blade_hours`, `mowing_hours`.
- **Ordres** : file de 4 au plus derrière un seul ordre en vol, dans l'ordre reçu ; revérifié
  juste avant de partir (appelant présent, avant l'échéance absolue) ; publié **une fois** en
  QoS 1 (jamais rejoué, session MQTT propre : rien ne repart après une reconnexion). Accusé du
  broker → fait ; pas d'accusé 400 ms avant l'échéance du hub → « peut-être parti, non
  confirmé » ; liaison perdue → « peut-être parti » (ordre en vol) ou « non envoyé » (file).
  Sans liaison, un ordre est refusé tout de suite. L'effet est suivi : sans état de la
  tondeuse dans la minute, une notice prévient la maison.
- **Identité** : numéro de série. Nom = nom Worx, borné à 64 caractères. Au plus 8 tondeuses
  par compte.
- **Pièges** : le broker coupe la connexion à l'expiration du jeton ; le pilote se reconnecte
  avant. Deux clients au même identifiant se chassent l'un l'autre : suffixe aléatoire à
  chaque connexion. Un statut qui nomme un autre numéro de série est ignoré.
- **Tests** : `src/model.rs` sur les fixtures reconstruites (inventaire, réponses hostiles,
  états, planning, ordres, nom d'utilisateur) ; `src/mqtt.rs` contre un broker en mémoire ;
  `src/tests.rs` : la vraie boucle avec le vrai hub (ordre unique et accusé, file dans
  l'ordre, ordre abandonné jamais parti, file pleine, liaison perdue sans rejeu, accusé absent
  répondu à temps, garde) ; `src/cloud.rs` : session, refus, reconnexion.

## `moonraker` : imprimantes 3D Klipper (`plugins/klipper`)

- **Couvre** : toute imprimante Klipper avec l'API Moonraker (vue sur un Snapmaker U1 ; Voron, Prusa sous Klipper…). Paquet `plugins/klipper` ; le profil `moonraker` (lecture seule) reste pour qui n'a besoin que de l'état.
- **Protocole** : HTTP local, sans authentification (port 7125). Au premier contact : `printer/info` (nom d'hôte = identité), `printer/objects/list` (la **forme** : têtes `extruder…`, plateau, capteur d'enceinte `temperature_sensor cavity|chamber`, lumière `led …`/`neopixel …`, table de filaments Snapmaker `print_task_config`), `machine/system_info` (modèle, s'il le dit). Puis une seule requête `objects/query` toutes les **5 s en impression, 15 s sinon, 30 s éteinte** ; métadonnées du fichier à chaque nouveau travail (estimation du trancheur, vignette) ; totaux de l'historique toutes les 10 min.
- **Configuration** : `host`, `port` (7125), `name` (par défaut le modèle annoncé, sinon le nom d'hôte).
- **Points** : `state` (`standby`, `printing`, `paused`, `complete`, `cancelled`, `error` ; Klipper arrêté = `error` avec sa raison dans `message`), `printing`, `progress` (%), `remaining` (min : moyenne de l'estimation du trancheur et de l'avancée du fichier), `job`, `layer`, `total_layers`, `print_duration` (min), `filament_used` (m), `nozzle_temperature`/`nozzle_target` (tête active), `active_tool`, `tool<N>_temperature`/`_target`/`_filament` (« PLA Basic · Snapmaker », « vide »)/`_color` (`#rrggbb`), `bed_*`, `chamber_temperature`, `message`, `jobs_total`, `print_hours_total`, `filament_total` (m). **Écrivables** : `light` (`SET_LED … RED/GREEN/BLUE/WHITE`), `control` (`pause`, `resume`, `cancel` → `POST /printer/print/<ordre>`), de sémantique `control` : un agent attend un humain.
- **Image** : la vignette du travail (la plus grande que le trancheur a mise dans le G-code) sert d'image de l'appareil (`/api/devices/{id}/snapshot`).
- **Pas fait** : lancer une impression (le plateau doit être libre : un humain sur place), la caméra (le flux du U1 ne répond pas en HTTP local), le flux en direct par websocket (le relevé toutes les 5 s suffit).
- **Tests** : réponses réelles du U1 (`plugins/klipper/fixtures/u1.json`) → forme, points, valeurs ; estimation du temps restant ; Klipper arrêté ; ordres → requêtes.

## `netatmo` : station météo et modules (`plugins/netatmo`)

Lecture HTTPS de `NAMain`, `NAModule1` et `NAModule3`, après consentement humain
`read_station`. Un profil déclaratif ne porte ni la session OAuth renouvelable,
ni sa rotation durable, ni l'expiration indépendante des mesures : pilote natif (D2).
Origine de retour choisie par l'humain ; fournisseur et chemins fixés dans le code,
sans découverte ni URL libre. Secrets d'application au coffre, couple de jetons écrit
ensemble via le hub avant activation. Un envoi de renouvellement ambigu attend une
nouvelle autorisation humaine et n'est pas rejoué.

Un module absent/inaccessible/périmé passe hors ligne et ses valeurs à inconnu,
y compris pendant une requête fournisseur en attente. Une date source répétée ne
prolonge pas la fraîcheur ; seuls les changements de valeur alimentent l'historique.
Familles B1 : `climate` pour température/humidité/CO₂/pression, `diagnostic` pour batterie,
`other` pour bruit/pluie. Ni écriture sur appareil, ni caméra, ni chauffage.

Paquet, bornes, limites et onboarding : [Netatmo](<../../../plugins/netatmo/README.md>).
Tests sur données synthétiques uniquement ; qualification réelle après H1.

## `netgear` : équipement réseau Netgear SOAP (`plugins/netgear`)

Lectures SOAP figées, session v1 ou v2 explicitement choisie et aucun scan de ports.
HTTPS épinglé avant envoi d'identifiants ; HTTP uniquement avec consentement humain
`allow_plain_auth`. Secrets `username`, `password`, `cert_sha256` et `device_identity`
au coffre. Identité par numéro de série ; clients uniquement sélectionnés (32 au plus,
aucun par défaut), inventaire borné à 512 et validé en entier. Aucun point de présence,
nom, IP, MAC ou SSID ; aucune connexion aux clients découverts. La liste attachée ne
prouve pas l'association actuelle. Mesures sans unité qualifiée laissées inconnues,
jamais de zéro pour un compteur inactif ; aucune activation de Traffic Meter.

Paquet et limites : [Netgear](<netgear.md>), [README](<../../../plugins/netgear/README.md>)
et [onboarding](<../../../plugins/netgear/onboarding.md>). Contrats synthétiques seulement,
aucun firmware réel qualifié ni reprise d'usage HA avant la porte humaine H1.

## `nuki` : serrures Nuki (`plugins/nuki`)

- **Couvre** : les serrures appairées à un **pont Nuki matériel** (Smart Lock 1.0/2.0/3.0, Smart Door). L'Opener (interphone) est ignoré. Paquet `plugins/nuki`.
- **Protocole** : API HTTP locale du pont (port 8080), **jeton haché** (`ts`, `rnr`, `hash` = SHA-256 de `ts,rnr,jeton` : le jeton ne circule jamais ; le pont refuse une heure à plus d'une minute de la sienne). Lecture de `/list` (l'état gardé par le pont : interroger la serrure viderait ses piles) toutes les **30 s**, toutes les **3 s pendant 30 s** après un ordre. Ordres : `/lockAction` avec `nowait=1`, l'état réel suit à la lecture suivante ; jusqu'à son émission, l'ordre n'est envoyé que s'il est encore attendu (échéance de 5 s non passée, appelant présent : `plain_if`) ; une fois émis, la réponse du pont est gardée et l'effet suivi de près, même si l'appelant est parti. Jamais de rejeu. Le pont ne sert **qu'une requête à la fois** (503 sinon) : le pilote n'en envoie jamais deux.
- **Configuration** : `host`, `port` (8080).
- **Secrets** : `token`, le jeton de l'API que montre l'appli Nuki. `moli-os secrets set <instance> token`.
- **Points** : `locked` (sémantique `lock`, vrai = verrouillée ; une serrure qui bouge ou bloquée n'est pas « verrouillée »), `state` (`locked`, `unlocking`, `unlocked`, `locking`, `unlatched`, `unlocked_lock_n_go`, `unlatching`, `motor_blocked`, `uncalibrated`, `undefined`), `unlatch` (écriture seule, sémantique `lock` : tire le pêne), `battery_low`, `observed` (quand le pont a entendu la serrure pour la dernière fois, UTC : les valeurs sont la mémoire du pont, elles ne sont republiées que si le pont a vu du nouveau, leur heure ne ment donc pas sur leur fraîcheur), et selon la serrure `battery` (%), `charging`, `door` (contact, vrai = fermée), `keypad_battery_low`.
- **Garde** : verrouiller passe ; **déverrouiller et tirer le pêne sont retenus pour un humain, dans toutes les pièces**, pour un agent comme pour le dashboard sans code (voir [coeur.md](<coeur.md#la-garde-moli-runtimesrcguardrs>)). Tout est au journal.
- **Identité** : le numéro Nuki (`nukiId`, en hexadécimal, comme l'appli l'affiche). Nom = nom Nuki, borné à 64 caractères. Au plus 32 serrures par instance, sur toute sa vie (celles d'avant un redémarrage comptent) : au-delà, ignorées avec un avertissement.
- **Pièges** : 401 avec le bon jeton = horloges décalées (ou API désactivée : 403). Le jeton haché est déclaré « déprécié » par Nuki au profit d'un jeton chiffré (XSalsa20-Poly1305), pas encore implémenté.
- **Tests** : `/list` d'après la doc (fixture anonymisée : trois appareils dont un Opener ignoré), réponses hostiles (100 serrures, noms trop longs, états inconnus, dates illisibles), listes successives de serrures différentes (le hub reste à 32), même état relu deux fois (son heure ne bouge pas), ordre en retard jamais envoyé, ordres → actions, jeton haché identique à l'exemple de la doc.

## `overkiz` : Somfy TaHoma et Connectivity Kit (`plugins/overkiz`)

- **Couvre** : seulement les classes vues dans les maisons de référence : volets et portail
  Somfy **RTS** (`rts:RollerShutterRTSComponent`, `rts:GateOpenerRTSComponent`), portail,
  lumière et prise **OGP** d'un Connectivity Kit (`ogp:Gate`, `ogp:Light`, `ogp:Outlet`). Le
  reste de ce que la box connaît est ignoré (journalisé une fois par chargement).
- **Protocole** : API Overkiz, par l'une de deux routes. `transport = "local"` : API locale
  officielle d'une TaHoma en mode développeur, HTTPS 8443, certificat épinglé au premier
  contact, jeton porteur. `transport = "cloud"` : serveur Somfy Europe (`ha101-1.overkiz.com`,
  adresse fixée dans le pilote), session OAuth du compte Somfy (`accounts.somfy.com`). Le
  Connectivity Kit n'a pas d'API locale.
- **Configuration** :

```toml
[[driver]]
id = "volets"
kind = "overkiz"
[driver.options]
transport = "local"         # ou "cloud" (sans host)
host = "192.168.1.x"        # local seulement
# port = 8443
```

- **Secrets** : local : `token` (humain), `cert_sha256` (écrit par le pilote avant tout envoi
  du jeton) ; cloud : `username`, `password` (humain). Manquants ou refusés : statut `waiting`
  qui dit la commande à lancer.
- **Points** : volet et portail : `control` (`open`, `stop`, `my` = position favorite du moteur,
  `close`, selon ce que l'appareil déclare), **écriture seule** : un moteur RTS ne dit jamais
  où il est, Moli n'affiche aucune position supposée ; portail OGP : `opening` (`open`,
  `closed`, `pedestrian`, `unknown`) en lecture s'il l'annonce. Lumière : `on`, `brightness`
  (%). Prise : `on`. Disponibilité de chaque appareil (champ `available`, événements).
- **Identité** : `deviceURL` de la box (`rts://<box>/<adresse>`), stable.
- **Ordres** : `POST /exec/apply`, **une seule fois** (jamais rejoué, ni par `moli-net` ni
  après une reconnexion), dans l'échéance du hub. Suivi par les événements d'exécution :
  « fait » à `COMPLETED`, l'échec et sa cause à `FAILED`, « accepté » si la box travaille
  encore quand le hub cesse d'attendre (un échec ensuite est dit à la maison) ; liaison perdue :
  « peut-être parti, non confirmé ». Toute attente réseau (relevés, ordres) tourne à côté de
  la boucle : un relevé ou un ordre lent ne retarde jamais une réponse. Les ordres partent
  **un à la fois, dans l'ordre reçu** (ouvrir puis stop n'arrivent jamais inversés), depuis une
  file de 8 au plus, et 16 appelants au plus en attente d'une réponse, confirmations comprises
  (au-delà : refus immédiat) ; juste avant de partir, chacun est revérifié (appelant toujours
  là, box pas en pause, avant son instant limite absolu) : un ordre hors délai ou dont
  l'appelant a renoncé reste à la maison, jamais envoyé en retard ; déjà parti, il reste suivi
  (son échec éventuel est dit à la maison). En local, ordres et relevés ont
  chacun leur connexion. La logique est pure et testée (`src/follow.rs`), la
  boucle aussi, contre une box simulée et le vrai hub (`src/tests.rs`).
- **Événements** : auditeur enregistré avant le chargement, relevé toutes les 10 s (local) ou
  30 s (cloud), chaque seconde (2 s cloud) pendant un suivi ; un relevé est envoyé **une seule
  fois** (il vide le tampon de la box : une réponse perdue relancerait à vide) et sa perte
  relance la liaison ; expiré : réenregistré et tout rechargé ; appareils ajoutés ou retirés,
  box revenue : rechargement ; une box hors ligne (`GatewayDownEvent`) : seulement ses appareils
  hors ligne (un même compte peut en avoir plusieurs). Les nombres du cloud envoyés en texte
  (`"42"`) sont lus.
- **Pièges** : quota, file d'exécution pleine, maintenance : pause de 60 s pour les relevés
  **et** les ordres (refusés aussitôt pendant la pause). La session cloud survit aux
  redémarrages du pilote (Somfy bloque les comptes qui se reconnectent trop) et se renouvelle
  2 min avant sa fin ; un jeton de session refusé (« Invalid token », « Not such token ») la
  fait renouveler. Chaque session porte un numéro : un refus n'efface que la session qu'il
  vise (jamais sa remplaçante), et trois **sessions** refusées de suite (pas trois réponses)
  deviennent « identifiants refusés » ; le verrou de la session ne couvre jamais le réseau (une
  réponse reçue n'attend pas une connexion en cours ailleurs) ; en local, c'est
  un jeton révoqué. Stationné (jeton ou identifiants refusés, certificat changé) : appareils
  hors ligne. Un refus d'authentification n'est jamais cité (il peut recopier le jeton) : seul
  son code est montré, et tout mot de plus de 16 caractères d'un message de la box devient
  `…`. Réponses bornées à 2 Mio, noms à 64 caractères, identifiants de la box vérifiés avant
  d'entrer dans un chemin.
- **Tests** : `src/model.rs` sur `plugins/overkiz/fixtures/` (reconstruites d'après la
  spécification, identifiants fictifs) : classes publiées, aucun état RTS, ordres, événements,
  refus ; `src/follow.rs` : réponse unique, « accepté » puis échec dit, rien de rejoué ;
  `src/api.rs` : session Somfy, formulaire, identifiants.

## `tapo` : ampoules et prises TP-Link Tapo (`plugins/tapo`)

- **Couvre** : marche/arrêt, luminosité, température de couleur, couleur.
- **Protocole** : 100 % local, HTTP (port 80) avec le chiffrement **KLAP v2** : `handshake1` / `handshake2`, cookie `TP_SESSIONID`, AES-128-CBC + signature SHA-256. Interrogation toutes les 5 s.
- **Configuration** : `host`, `port` (80 par défaut), `mac` (facultative : pour retrouver l'ampoule si la box lui donne une autre adresse avant que Moli ait appris sa MAC).
- **Secrets** : `auth_hash` = `sha256(sha1(utilisateur) + sha1(mot de passe))` en base64, comme HA le garde ; jamais le mot de passe. `moli-os secrets set <instance> auth_hash`.
- **Points** (selon ce que l'appareil annonce), **tous écrivables** : `on`, `brightness` (1-100 %), `color_temp` (2500-6500 K), `hue` (0-360), `saturation` (%).
- **Identité** : `device_id` renvoyé par l'appareil (à défaut : l'adresse `host`). Nom = `nickname` décodé.
- **Adresse qui change** : comme les profils (`profils.md`, « Une adresse qui change », même `moli_net::lan::relocate`, même `data/addresses.json`) : injoignable (3 relevés en marche, ou au démarrage), l'ampoule est cherchée par sa MAC (retenue, sinon celle de `mac`) ; une candidate n'est prise que si elle réussit la poignée de main KLAP avec la clé du compte (`handshake1` prouve que l'appareil la connaît avant que Moli envoie quoi que ce soit) **et** donne le même `device_id`. Journal « retrouvé à une nouvelle adresse ». Une autre ampoule à une adresse apprise n'est jamais prise ; à l'adresse de la config, jamais seule quand la MAC de la sienne est connue (coupée au mur des heures, c'est normal, et toutes les ampoules du compte réussissent la poignée de main) : pour remplacer une ampoule à la même adresse, donner sa MAC dans `mac`. Une adresse ou une MAC changée par une personne est obéie. Tant qu'elle est introuvable, chaque minute : l'adresse où elle a répondu la dernière fois, puis celle de la config. En marche, un autre `device_id` à l'adresse arrête le pilote (relancé, il cherche).
- **Pièges** : ampoule coupée au mur : statut `waiting` et nouvel essai chaque minute. Session expirée : une nouvelle poignée de main, une fois. Un changement de teinte/saturation remet `color_temp` à 0 (et inversement côté appareil).
- **Tests** : session KLAP identique **octet par octet** à python-kasa ; lecture de `get_device_info`.

## `voltalis` : chauffage Voltalis (`plugins/voltalis`)

- **Couvre** : les radiateurs sur fil pilote (`VX_WIRE`) d'un compte Voltalis, le relais de
  chauffe-eau (`VX_RELAY`) **en lecture seule**, et les programmes du compte. Paquet
  `plugins/voltalis`.
- **Protocole** : cloud Voltalis (`api.myvoltalis.com`, adresse fixée dans le pilote), jeton
  porteur. Appareils et programmes toutes les 2 min (10 s pendant une confirmation),
  joignabilité (`autodiag`) toutes les 10 min, tout toutes les 30 min.
- **Configuration** : aucune option. **Secrets** : `username`, `password` du compte (humain).
- **Points** : radiateur : `mode` (`programme`, `manuel`, `arret` ; `control`), `preset`
  (`eco`, `confort`, `temperature`, `hors_gel`, `normal` ; `control`), `setpoint` (7 à 24 °C ; `control`), `heating`,
  `program` ; chauffe-eau : `setpoint`, `heating`, `program` (aucune écriture : le client HA
  n'en implémente aucune) ; programme : `enabled` (`control`).
- **Ordres** : le réglage manuel entier (`PUT manualsetting/{id}`), par la file commune
  `moli_runtime::orders` ; « fait » = le cloud a pris l'ordre, puis la valeur doit se relire
  dans les 2 min, sinon notice. 401 : session renouvelée, jamais rejouée ; trois sessions
  refusées ou identifiants refusés : `waiting`. Quota ou service indisponible : pause de
  10 min.
- **Tests** : fixtures reconstruites (aucune capture avant H1) ; la boucle contre un cloud
  simulé et le vrai hub (`src/tests.rs`).

## `igd` : box internet (`plugins/igd`)

- **Couvre** : toute passerelle UPnP IGD (Livebox, Freebox…) : connexion, IP publique, durée, débit de ligne. **Lecture seule.**
- **Protocole** : UPnP local : SSDP puis SOAP (`WANIPConnection`, `WANCommonInterfaceConfig`). Interrogation toutes les 10 s.
- **Configuration** :

```toml
[[driver]]
id = "box"
kind = "igd"
[driver.options]
location = "http://<box>:<port>/<chemin>/gatedesc.xml"   # optionnel : saute la découverte
```

- **Secrets** : aucun.
- **Points** : `connected`, `external_ip`, `uptime` (s), `line`, `line_down` et `line_up` (Mbit/s). **Aucun débit instantané** : les compteurs UPnP des box sont faux (une Livebox annonce des Go/s).
- **Identité** : numéro de série de la box (`serialNumber`), à défaut son UDN, à défaut l'adresse. Une Livebox tire un nouvel UDN à chaque redémarrage : l'UDN seul coupait la box en deux. Changé le 14 oct. 2026 (avant : l'UDN) : l'appareil de la box change d'identifiant une fois à la mise à jour (étiquette, pièce et historique de la box à reprendre).
- **Découverte** : dans l'ordre, la description où la box a été trouvée la dernière fois (`data/addresses.json`, tant que `location` n'a pas changé), l'URL configurée, tout ce qui répond à `upnp:rootdevice` (3 s). Si une box est déjà connue, seule celle qui a le même numéro de série est prise pendant environ une heure, puis une autre (box remplacée) ; l'URL configurée reste la parole d'une personne. Introuvable : le pilote **écoute les annonces SSDP** (`NOTIFY ssdp:alive`, port 1900 partagé avec les autres logiciels de la machine, socket lié au groupe SSDP et gardé ouvert tant qu'elle est introuvable : rien n'est manqué entre deux essais) et recommence chaque minute ; une box qui redémarre annonce sa nouvelle description. Seules les annonces d'un appareil du réseau privé, dont la description est sur lui-même, sont retenues. En marche, après 6 échecs (1 min) : nouvelle recherche, sinon le pilote repart en écoute.
- **Retrouvée ailleurs** : une ligne au journal (« retrouvé à une nouvelle adresse », ancienne → nouvelle description) ; `location` n'est jamais réécrite.
- **Pièges** : la Livebox ne répond aux recherches SSDP que pour un autre de ses services (`WFADevice`, port 1990), jamais pour sa passerelle (port 60000, chemin tiré au redémarrage) : elle n'est connue que par ses annonces, peu fréquentes hors redémarrage. Fixer `location` accélère le premier démarrage.
- **Tests** : conversion en Mbit/s, identité (numéro de série, UDN, adresse), annonces retenues ; parsing UPnP et annonces dans `shared/rust/moli-net/src/upnp.rs`.
## `ipp` : imprimante réseau (`plugins/ipp`)

- **Couvre** : toute imprimante IPP Everywhere / AirPrint (Canon, Epson, HP, Brother depuis ~2013) : état en mots, niveau de chaque cartouche, file, dernière impression ; **imprimer depuis Moli** (photo, pages d'un PDF rendues par le tableau de bord), « Faire clignoter », « Annuler ».
- **Protocole** : IPP 2.0 en HTTP sur 631 (`/ipp/print`), codé dans le crate (RFC 8010, collections ignorées entières). État toutes les 30 s, 4 s pendant une impression.
- **Configuration** : `host` ; `port` (631) et `path` (`/ipp/print`) facultatifs.
- **Secrets** : aucun.
- **Points** : `state` (`idle`/`processing`/`stopped`), `status` (texte), `ink_N` (%, `null` = inconnu), `ink_low`, `jobs`, `job` ; boutons `identify`, `cancel` (Control : un agent passe par un humain).
- **Impression** : `POST /api/devices/<id>/print` (JPEG, 16 Mo par page), tableau de bord de la maison seulement, vérifié avant de lire le corps, 40 pages / 10 s. File en mémoire bornée à 32 Mo (Moli vit dans 128 Mo), envoyée page par page par une tâche à part ; « Annuler » vide la file (époque) et annule la page en cours ; la file attend quand le papier manque ou bourre.
- **Pièges** : une jet d'encre lit le document en imprimant (envoi jusqu'à 15 min) ; une Canon dont les cartouches sont rechargées annonce 0 % ; éteinte au bouton = hors ligne (normal), sauf « Auto power on ».
- **Tests** : réponse réelle d'une Canon MG3600 (`plugins/ipp/fixtures/`), file bornée, annulation, pause sans papier.

## `host` : la machine de Moli et les ordinateurs (`plugins/host`)

- **Couvre** : la machine où tourne Moli (l'hôte) par `/proc` et `/sys`, sans privilège : processeur, charge, mémoire, échange, températures (paquet CPU, NVMe), réseau, durée ; et les **ordinateurs de la maison** : allumés (port, ou adresse retrouvée par la MAC dans `/proc/net/arp`), réveillés par Wake-on-LAN (`moli_net::wol`), et avec l'**agent Moli** (`agents/windows/`) tout ce qu'ils font et des ordres en retour.
- **Configuration** :

```toml
[[driver]]
id = "machines"
kind = "host"
[driver.options]
name = "serveur"
[[driver.options.machines]]
id = "pc-bureau"
name = "PC de bureau"
host = "192.168.1.x"
mac = "aa:bb:cc:dd:ee:ff"
agent_sha256 = "<sha256 du jeton de l'agent : le jeton reste sur le PC>"
```

- **Agent** (`agents/windows/`) : `POST /api/machines/<id>/report` toutes les 5 s (jeton porteur) → `{ orders, every }` ; rien n'écoute sur le PC. Ordres : `shutdown` (30 s d'avis), `restart`, `sleep`, `remote` : l'appli Claude (Remote Control) et l'appli Codex (exec-server vers Codex Cloud) ouvertes pour le téléphone, aussi à chaque ouverture de session. Le détail (processus, disques) : `GET /api/machines/<device>` ; le mode à distance : `POST /api/machines/<device>/remote`, **code PIN à chaque fois**, la machine réveillée d'abord si elle dort (après un arrêt, pas de session Windows : la mettre en veille).
- **Points** : serveur : `cpu`, `load`, `ram`, `ram_used`, `ram_total`, `swap`, `cpu_temperature`, `disk_temperature`, `net_down`, `net_up`, `uptime`, `cores`. Ordinateur : `power` (Control) et, avec l'agent, `agent`, `cpu`, `cpu_temperature`, `ram…`, `gpu_load`, `gpu_temperature`, `gpu_memory…`, `gpu_power`, `disk`, `net…`, `uptime`, `claude_app`, `codex_app` ; boutons `restart`, `sleep` (Control).
- **Disques et conteneurs de l'hôte** : un script côté hôte (non fourni ici, lancé chaque minute par cron) écrit `data/infra.json`, servi par `/api/infra`. Moli ne tient pas le socket Docker.
- **Tests** : `/proc` et `hwmon` sur fichiers écrits par les tests, table ARP, jeton et ordres de l'agent (`agents.rs`).

## `helpers` : aides de la maison (`plugins/helpers`)

Le type `counter` ajoute un entier en lecture seule et les opérations atomiques
`increment` / `reset` à null, persistées avec leurs reçus avant acquittement.
Configuration, plafonds et reprise : [compteurs](<compteurs.md>). Il réutilise la garde
et le journal ; les aides ci-dessous restent compatibles.

- **Couvre** : les valeurs que la maison garde pour elle, comme les `input_select` /
  `input_boolean` / `input_number` / `input_text` de HA : mode de la maison, alarme active,
  budget… Chaque aide est un appareil `<instance>:<id>` avec un point inscriptible :
  `state` (choix, `select`), `on` (interrupteur, `switch`), `value` (`number`, `text`).
- **Bouton événementiel** (`kind = "button"`, AUTO-H4) : point `press`, type
  `button`, écriture seule ; une commande de valeur JSON `null` est un appui.
  Deux commandes identiques sont deux occurrences, même à la même milliseconde.
  Ni `initial`, ni options, ni bornes : un bouton n'a aucune valeur à restaurer.
  Au plus 128 boutons par instance. Exemple :

  ```toml
  [[driver.options.helper]]
  id = "depart"
  name = "Départ"
  kind = "button"
  room = "Entrée"
  ```

  L'appui utilise la garde et le journal habituels. `when_occurrence` écoute ce
  point ; `when_state` et les conditions d'état refusent un bouton. Les quatre
  aides à valeur conservent leur cache et leur comportement existants.
- **Configuration** : `[[driver.options.helper]]` avec `id` (jamais renommé), `name`,
  `kind`, `options` (choix), `min`/`max`/`step` (nombre), `initial`, `room` (facultatif).
- Une commande devient la nouvelle valeur (garde et journal comme pour tout appareil) ; la
  valeur survit aux redémarrages (cache d'état) ; une aide à valeur jamais vue démarre à `initial`.
- Exemple : une instance `maison` avec `mode_maison` (Normal, Absent, Nuit, Vacances),
  `alarme_active`, `budget_elec_mensuel`, aux mêmes noms et valeurs que les `input_*` de HA
  qu'elles remplacent.

## `lumieres` : luminaires (`modules/lighting/moli-lights`, D12)

Pilote interne, lancé par Moli dès que `moli.toml` déclare un `[[fixture]]` (pas de
`[[driver]]`, l'id `lumieres` est réservé). Un luminaire réunit des ampoules (`bulbs`, ids
d'appareils) et/ou le relais qui les alimente (`power`, point `appareil/clé`) en un appareil
`lumieres:<id>` : `on` ✎, `powered` (sous tension : relais allumé et au moins une ampoule qui
répond), `brightness` ✎ (%), `color_temp` ✎ (mireds, ce que toutes les ampoules acceptent),
`color` ✎. Ses `members` = ampoules + relais : la garde juge un ordre au luminaire sur leurs
pièces ; il commande ensuite les membres en origine `system` (journal : `luminaire « Nom »`).

- **Lecture** : chaque événement d'un membre recalcule l'état (une ampoule injoignable n'est
  jamais allumée ; le luminaire est allumé si une ampoule joignable l'est et que le relais
  n'est pas coupé). Membres de toute marque, par sens (`OnOff`, `Brightness` en % ou sur 254,
  `ColorTemp`, `Color` texte ; « ON »/« OFF » ou booléen).
- **Ordres** (fonction pure `plan`, testée) : éteindre → les ampoules joignables, le relais
  seulement si aucune ne répond ; allumer ou régler → le relais d'abord s'il est coupé
  (réponse dès qu'il a obéi, puis les ampoules réglées en tâche de fond quand elles
  reviennent, 15 s au plus), sinon les ampoules (allumées puis réglées) ; aucune ampoule
  joignable sans relais → refus « coupée à l'interrupteur ».

## `presence` : qui est à la maison (`plugins/presence`)

- **Couvre** : la présence de chaque personne d'après le Wi-Fi de son téléphone, en local
  (sans appli ni cloud), comme les trackers `ping`/`nmap` de HA.
- **Protocole** : toutes les `every` s (60), un datagramme UDP vers chaque adresse du réseau
  (`network`, /24 à /30), puis lecture de `/proc/net/arp` (table des voisins de l'hôte :
  Moli est en réseau `host`) ; présent dès qu'une adresse Wi-Fi de la personne répond, absent
  après `away_after` min (10) sans signe. Rien n'est déclaré absent pendant ce délai au
  démarrage.
- **Configuration** : `[[driver.options.person]]` avec `id`, `name`, `macs` (adresses Wi-Fi
  des téléphones ; iPhone : adresse privée « Fixe » pour le réseau de la maison).
- **Points** : `home` (binaire, sémantique occupation), lecture seule.
- **Machines** : `[[driver.options.machine]]` avec `id`, `name`, `ip` (sur le réseau déclaré) : appareil « Machine » (`description` = son adresse), point `online` (allumée tant qu'elle répond, éteinte après deux relevés sans réponse). C'est l'équivalent de l'intégration `ping` de HA pour un ordinateur.

## `profile` : profils déclaratifs (`modules/profiles/moli-profile`)

Un seul pilote générique pour tout appareil HTTP décrit en TOML. Voir [profils.md](<profils.md>).

## Twinkly locale (`moli-twinkly`)

Un appareil par instance, HTTP API v1 sur une IPv4 locale et une MAC validées par
l'humain : `on`, luminosité 0–100 %, couleur statique `#rrggbb` seulement si profil
RGB et firmware compatible avec la route directe. Ni film monochrome de repli,
ni effets, sélection de playlist, synchronisation ou temps réel. L'allumage reprend
un mode compatible observé ou explicitement choisi ; sans cela il est refusé.

Le client utilise login/verify, un challenge aléatoire et un jeton temporaire RAM,
avec limites de taille/durée et réponse applicative vérifiée. Une seule opération
réseau en vol, FIFO bornée à huit ordres, échéance absolue et abandon avant chaque
émission ; aucun rejeu d'écriture. Après acquittement, seule la relecture alimente
les points, leur fraîcheur et la disponibilité ; les valeurs demandées ne sont pas
publiées comme observations. Les trois points relèvent de la famille `states`.
Un jeton auparavant confirmé puis refusé est remplacé au relevé suivant, sans
rejouer d'écriture. Un jeton neuf refusé avant sa première lecture complète ou
un dépassement des trois récupérations par heure demande une intervention humaine.
Le nettoyage d'arrêt est local à Twinkly, même si sa future est détruite.

Le [paquet](<../../../plugins/twinkly/README.md>) documente versions/licences des
références communautaires, bornes, fixtures synthétiques et limites. Les contrats
simulés ne qualifient aucun matériel : même login/interview réel attend **H1**, un
responsable d'exécution unique, un humain présent et une cible neutre. Configuration
et démarche dans [onboarding.md](<../../../plugins/twinkly/onboarding.md>).

## Tests : où et comment

- Tout passe par `.\scripts\dev.ps1 sh scripts/check.sh` (fmt, clippy `-D warnings`, `cargo test --workspace`, dans Docker ; voir [exploitation.md](<../exploitation/operations.md>)). Une crate seule : `.\scripts\dev.ps1 cargo test -p moli-tuya`.
- Les tests de pilotes sont des tests unitaires purs (sans réseau), souvent sur des captures réelles : fixtures Z2M et Hue, réponses Reolink, Meross, Daikin, Moonraker.
- `shared/rust/moli-net` : épinglage (premier certificat adopté puis exigé, empreinte `AB:CD…` normalisée ; le vérificateur ne fait que hacher les octets, aucun vrai certificat nécessaire) et corps bornés.
- `engine/moli-runtime/tests/hub.rs` couvre le contrat côté cœur : aller-retour de commande, refus, clés inconnues ignorées, pilote qui panique relancé, appareils étrangers refusés.
- `apps/server/moli-os/src/config.rs` vérifie que `examples/moli.example.toml` est valide.
- Sur du vrai matériel : propriétés inoffensives, jamais dans une pièce protégée, état initial remis (voir `AGENTS.md`).

## Outil annexe : pièces depuis Home Assistant

`plugins/home-assistant/tools/ha-areas-import.py` lit (en lecture seule) les registres de pièces et
d'appareils de HA, retrouve chaque appareil Moli par identité (identifiants Z2M, Hue,
Tuya…, ou MAC), et propose `room = <pièce HA>` pour les appareils **sans pièce** (ni étiquette,
ni pièce native). Il ne déplace jamais rien. Sans argument : plan à blanc ; `--apply` :
écrit les étiquettes via `PUT /api/labels/<id>` (origine `cli`) sur `127.0.0.1:8790`.

## Tableau récapitulatif

« Vérifié » = le pilote a tourné contre ce modèle réel (au moins en lecture) ; « pas encore »
= écrit d'après le protocole documenté, jamais vu répondre.

| Pilote | Crate | Protocole | Écriture possible | Vérifié sur du vrai matériel |
|---|---|---|---|---|
| `ariston` | `moli-ariston` | cloud Ariston NET (HTTPS, jeton de session) | oui : marche, mode, consigne, éco, plafond, anti-légionelle | pas encore (cible : Velis Evo 2) |
| `asuswrt` | `moli-asuswrt` | HTTP(S) JSON authentifié, TLS épinglé | non | pas encore : contrats synthétiques, qualification après H1 |
| `bambu` | `moli-bambu` | MQTT TLS 8883, épinglé | lumière, `control` (humain pour un agent) | pas encore (cible : Bambu Lab A1) |
| `cast` | `moli-cast` | mDNS privé, TLS Cast 8009 épinglé | lecture/pause/arrêt, volume récepteur et sourdine après activation explicite | contrats synthétiques ; H1 requis |
| `frigate` | `moli-frigate` | MQTT + HTTP interne 5000 | oui : détection, enregistrement, instantanés | Frigate |
| `helpers` | `moli-helpers` | aucun (valeurs gardées par Moli) | oui | sans objet |
| `host` | `moli-host` | /proc, /sys ; WoL ; agent HTTP sortant | allumer, éteindre, veille, Claude et Codex pour le téléphone (PIN) | hôte Linux ; PC Windows avec l'agent |
| `huawei-lte` | `moli-huawei-lte` | HTTP(S) XML HiLink, TLS épinglé | non | pas encore : contrats synthétiques, H1 requis |
| `hue` | `moli-hue` | HTTPS CLIP v2 + SSE, local, épinglé | oui : lumières, pièces ; zones non | pont Philips Hue (CLIP v2) |
| `igd` | `moli-igd` | UPnP IGD (SSDP + SOAP) | non | Livebox |
| `ipp` | `moli-ipp` | IPP 2.0 HTTP 631 | identifier, annuler, imprimer (tableau de bord) | Canon MG3600 |
| `landroid` | `moli-landroid` | cloud Worx : OAuth + MQTT sur websocket | `control` (humain pour un agent), délai de pluie, planning | pas encore (cible : Landroid L1000) |
| `lumieres` (interne) | `moli-lights` | aucun (lit et commande d'autres appareils via le hub) | oui | ampoules Hue derrière un relais |
| `moonraker` | `moli-moonraker` | HTTP local 7125 | lumière, `control` (humain pour un agent) | Snapmaker U1 |
| `netatmo` | `moli-netatmo` | HTTPS fournisseur, OAuth humain `read_station` | non | pas encore ; contrats synthétiques seulement, qualification après H1 |
| `nuki` | `moli-nuki` | HTTP local 8080, jeton haché | verrouiller ; déverrouiller et ouvrir (humain pour un agent et le dashboard sans code) | pas encore (pont Nuki + Smart Lock) |
| `overkiz` | `moli-overkiz` | API Overkiz : HTTPS local 8443 épinglé, ou cloud Somfy (OAuth) | oui : volets, portails (`open`, `stop`, `my`, `close`), lumière, prise | pas encore (cible : TaHoma en local, Connectivity Kit en cloud) |
| `philips` | `moli-philips` | JointSpace HTTPS 1926, digest, WoL ; Android TV Remote, Cast | oui : alimentation, volume, sourdine, Ambilight, touches, appli | Philips Google TV (lecture) |
| `phones` | `moli-phones` | rapports HTTP de l'appli (jeton) | `notify` (notification) | iPhone (appli Moli) |
| `presence` | `moli-presence` | UDP + table ARP de l'hôte | non | téléphones sur le Wi-Fi |
| `profile` | `moli-profile` | HTTP/HTTPS GET, Meross signé | oui si le profil déclare `[[write]]` (Daikin) | Daikin BRP069 (lecture), iopool EcO, Meross EM06, Open-Meteo, SMLIGHT (supervision publique), Tempo (voir [profils.md](<profils.md#les-profils-du-catalogue>)) |
| `reolink` | `moli-reolink` | HTTPS API locale, épinglé (X.509 v1) | non (+ images) | Reolink Home Hub (caméras, sonnette) |
| `roborock` | `moli-roborock` | miIO local, UDP 54321, jeton | `control` (humain pour un agent) | pas encore (cible : Roborock S6 en Mi Home) |
| `sonos` | `moli-sonos` | UPnP/SOAP HTTP 1400 ; annonces en WebSocket TLS 1443 | oui : lecture, volume, sourdine, annonces | Sonos Beam |
| `tapo` | `moli-tapo` | HTTP 80 + KLAP v2 | oui : tout | pas encore (cible : Tapo L530) |
| `telegram` | `moli-telegram` | HTTPS, API des bots | `notify` (message) | oui (API des bots) |
| `tuya` | `moli-tuya` | TCP 6668 chiffré 3.3/3.4/3.5, UDP 6666/6667/7000 ; cloud en lecture | oui : DP booléens, entiers, enum (local seulement) | prises Tuya (local, écriture comprise) ; capteurs sur pile et passerelles (cloud) |
| `twinkly` | `moli-twinkly` | HTTP local v1, login/verify transitoires | marche, luminosité, RGB statique direct si supporté | pas encore : contrats synthétiques, H1 requis |
| `voltalis` | `moli-voltalis` | cloud Voltalis (HTTPS, jeton porteur) | radiateurs : régime, préréglage, consigne ; programmes ; chauffe-eau non | pas encore (cible : radiateurs fil pilote) |
| `z2m` | `moli-z2m` | MQTT local (Zigbee2MQTT) | oui, selon les `exposes` | Zigbee2MQTT (appareils variés) |


## Entrées privées des claviers et serrures Z2M

Les propriétés qui portent un code restent hors du modèle public : ni point,
état, cache, historique, SSE, REST ou outil MCP. `moli_core::privacy` définit la
liste de namespaces réservés, compare leurs formes de casse/séparateurs et couvre
chaque segment de chemin composite (`settings.pin`, par exemple),
les composites `pin_code.*`, les PIN temporaires et les commandes `unlock_door`
qui reçoivent un mot de passe. Les noms ordinaires `battery`, `error_code`,
`date_code`, `action_transaction` et `lock_state` restent publics. Une valeur JSON
imbriquant un champ privé n’est pas convertie en texte public. Une nouvelle
propriété de credential exige une extension de cette liste et de ses tests.

Un texte commençant par `{`, `[` ou un guillemet après les espaces est aussi
refusé si son analyse JSON complète échoue : syntaxe malformée, nombre non
représentable ou données supplémentaires. Une erreur, même avant un champ
privé, ne prouve pas l’absence de code. Cette règle s’applique aussi aux copies
persistées au redémarrage. Les textes ordinaires et les JSON valides sans champ
privé restent publics.

Un message de clavier valide est remis par `DriverCtx::submit_keypad_input` au
seul consommateur interne inscrit avec `Hub::take_keypad_inputs`. Ce chemin n’a
aucune route REST/MCP. Sa file contient au plus 16 entrées, code et action sont
bornés à 64 octets ; le type de code n’est ni sérialisable ni clonable et son
`Debug` est masqué. Sans consommateur ou si la file est pleine, l’entrée est
rejetée et comptée par `rejected_keypad_inputs`, sans garder de contenu. La chute
d’un consommateur jette sa file ; sa réinscription commence vide. Aucun message
retenu MQTT ne devient une saisie privée. Une ambiguïté, un objet à la place du
code ou une transaction invalide est rejeté ; aucune valeur n’est tronquée.
L’événement public d’audit ne contient que l’identité du clavier (« code saisi au
clavier »), jamais le code, l’action brute ou la transaction. Ce canal ne commande
aucun appareil et n’implémente pas la centrale d’alarme.

Avant d’ouvrir les surfaces, le démarrage nettoie le cache, le journal et sa
rotation, les temporaires abandonnés et l’historique SQLite. Les points de code
sont identifiés par leur clé ; les anciennes valeurs JSON contenant un champ de
code sont également retirées. Les suppressions SQLite utilisent `secure_delete`
et un checkpoint WAL avec troncature, vérifié avant l’ouverture des lecteurs.
Les scans de métadonnées se font par lots bornés ; un index partiel ne retient
que les identités et temps des valeurs texte. Leur taille est vérifiée avec
`octet_length` avant chargement ; une seule valeur empruntée est analysée à la
fois, sans construire d’arbre JSON. Un ancien texte de plus de 4 Mio fait
échouer l’ouverture avec `private_history_text_too_large`, sans supprimer cette
donnée ordinaire : sa mise à l’écart doit être décidée hors ligne avant reprise.
L’historique refuse aussi une nouvelle écriture texte de plus de 4 Mio, afin
qu’une valeur acceptée ne rende pas le prochain démarrage impossible.
Le temporaire du journal suit aussi son nom historique pour les chemins
personnalisés (`audit.log` → `audit.jsonl.tmp`). Une erreur de nettoyage ou un WAL occupé fait
échouer le démarrage, afin de retenter avant toute publication. Les données
ordinaires sont conservées. Cette réparation concerne les fichiers actifs ; elle
ne modifie pas les anciennes sauvegardes ni un broker ou une instance extérieure.


## Android TV / Google TV (`moli-androidtv-driver`)

Le pilote natif `androidtv` réutilise la bibliothèque `moli-androidtv` et garde
son propre appairage Polo v2, sans import de l’identité Philips. Le paquet
[`plugins/androidtv`](<../../../plugins/androidtv/README.md>) décrit les
ports, les points, les limites des services et la procédure humaine. Options :
`host` uniquement. Le constructeur ne fait pas de réseau ; une instance
désactivée ne possède ni tâche ni passerelle d’appairage. L’identité stable
est `<instance>:tv`, quelle que soit l’adresse configurée.

Remote v2 donne la disponibilité et les états observés. Une liaison perdue
rend alimentation, application et volume inconnus, sans présumer la veille.
Cast perdu vide les métadonnées tout en conservant la disponibilité Remote.
Pas d’Ambilight sur ce pilote générique ; l’interface vérifie les points
présents sur la télé sélectionnée. Les chemins Philips restent distincts.

Les ordres passent dans une FIFO de quatre requêtes, confirmations comprises,
un seul en vol pour Remote et Cast. L’abandon et l’échéance absolue suivent
l’ordre jusqu’au dernier réveil d’écriture ; aucun ordre n’est rejoué à la
reconnexion. Volume absolu : une touche, une nouvelle observation, puis
recalcul de l’écart. Un réglage interrompu peut être partiel et est signalé.

L’appairage est demandé explicitement par l’humain dans Système, avec le PIN
Moli et le code de six caractères affiché par la télé. Une tentative par
instance, 120 s au total. Identité RSA et empreinte Remote sont conservées
dans une entrée atomique du coffre ; l’épinglage Cast est séparé. La
passerelle n’expose que phase, génération, échéance et erreur contrôlée.
L’[API](<api.md#appairage-android-tv>) documente les routes et leur audit.

Le point `play_media` transmet une cible explicite du contrat partagé, sans
recherche réseau. Netflix, Crunchyroll, Free TV (direct et lien de programme
replay), Prime Video, Disney+, Molotov (application) et Apple TV sont proposés.
Le résolveur refuse une cible précise non reconnue sans repli sur l’accueil.
La recherche et le guide TV sont un domaine transverse indépendant du pilote.
La qualification sur appareil réel reste soumise à H1 ; aucun succès réseau
simulé ne la remplace.

## Réservations ICS

`moli-reservations` : calendrier HTTPS en lecture seule, URL au coffre fournie par un humain,
cinq prochaines fenêtres, cycle planifié et occurrences sans rejeu au démarrage.
Le hub garde des fenêtres éphémères ; les invités peuvent y être liés par un humain.
Aucun chemin direct vers une serrure. [Contrat et bornes](<reservations.md>).

### Aides minuteur

`kind = "timer"`, `duration_s = 300` par défaut. Démarrer avec une durée entière ou
annuler via le hub ; état et reçu sont durables, le restant est une projection monotone.
La terminaison utilise une identité de génération, pas une bascule artificielle.
Configuration, limites et livraison au moteur : [minuteurs](<minuteurs.md>).

### Permis vivant des commandes

`CommandRequest::abandoned()` inclut un éventuel `CommandPermit` serveur : le pilote
le contrôle avant chaque envoi, même après prise dans sa file. Le hub peut joindre
ce permis par `command_with_permit` ou `command_correlated_with_permit` ; il ne
provient jamais du corps REST/MCP. L'arrêt d'une activation ou génération ne doit
pas laisser partir un ordre encore retenu. `member_permit()` limite la délégation
aux membres déclarés et réévalue le parent ; une continuation composite bornée
peut le conserver après réponse du parent. Préserver aussi origine et corrélation.
Le permis n'annule pas rétroactivement un envoi de transport déjà engagé.

### Aides temporelles

`helpers` accepte `date`, `time`, `datetime`, avec `initial` explicite. Seul datetime
porte `timezone`, obligatoire. Le propriétaire partagé dans le hub conserve format,
fuseau et valeur dans `helper-datetimes.json` avant confirmation ; les aides ne
créent aucun ordonnanceur. Changer le format/fuseau d'une valeur restaurée est un
refus visible. Voir [dates et heures](<dates-heures.md>).

## Récepteurs vidéo Google Cast (`moli-cast`)

Le pilote `cast` réutilise `moli-androidtv::cast` et conserve les API Philips et
Android TV. Chaque instance gère un récepteur IPv4 privé, validé explicitement
dans **Système**. La découverte mDNS ne publie aucun appareil et ne lance aucune
connexion TLS. Sélection et pin sont durables au coffre avant émission.

Après validation : volume récepteur, sourdine absolue, play/pause/stop pour la
session média observée, métadonnées en lecture et disponibilité réelle. Sans
observation ou après perte, les valeurs restent inconnues. FIFO quatre, un ordre
en vol, génération capturée dès admission et aucun rejeu après coupure. La
révocation retire l’appareil du hub et bloque les ordres non partis.

Les instances partagent une propriété exclusive ; les hôtes TV activés sont
réservés avant leur démarrage. Les enceintes restent dans Music Assistant,
leurs IDs peuvent être exclus explicitement. Aucun arbitrage automatique de
propriété. [Paquet et limites](<../../../plugins/cast/README.md>),
[configuration](<../../../plugins/cast/onboarding.md>). Contrats synthétiques
uniquement ; aucun appareil réel qualifié.
