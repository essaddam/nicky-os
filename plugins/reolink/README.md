# Reolink (Home Hub)

- Origine : rien de noté (API HTTPS locale `api.cgi`, commandes en lots JSON).
- `fixtures/home-hub-cert.b64` : le certificat public réel du Home Hub (X.509 v1, que webpki
  ne lit pas), rejoué par les tests de `shared/rust/moli-net/src/legacy.rs`. Les réponses d'API
  des tests (`src/lib.rs`) sont écrites dans le code, pas capturées en fichier.
- Lecture : mouvement, détections IA, sonnette, images.
- Parole : `say` sur une caméra qui a un haut-parleur (la sonnette), par le canal de retour ONVIF
  du serveur RTSP de la station (`rtsp_port`, 554 par défaut) : `DESCRIBE` avec
  `Require: www.onvif.org/ver20/backchannel` → piste `sendonly` `PCMU/8000`, puis RTP µ-law 8 kHz
  entrelacé. Chaque session dont l’identifiant est connu tente un `TEARDOWN` borné avant de fermer la connexion : un canal resté ouvert garde la sonnette en mode
  interphone (carillon muet). Le canal est demandé une fois, quand la caméra apparaît.
- Interphone (`[driver.options.interphone]`) : on sonne → accueil dit par la sonnette, écoute du
  micro (piste AAC `MPEG4-GENERIC` 16 kHz du même flux, RFC 3640, décodée par `moli-audio`)
  jusqu'au silence, puis le cerveau vocal transmet le message (Telegram, `door_speakers`) et
  la sonnette remercie. `by_name = true` : quelqu'un vu à la porte peut dire « Hey Moli, … » ;
  seules les phrases qui appellent Moli sont gardées, le reste n'est conservé nulle part. Rien
  de ce qui est dit à la porte n'atteint le modèle ni n'agit sur la maison. Options :
  `greeting`, `thanks`, `wait_s` (8), `by_name` (non), `watch_s` (30), `reply_s` (10 : après une
  phrase dite à la porte depuis la maison dans les 3 min d'une visite, écoute de la réponse).
- Reste : testé derrière un Home Hub seulement ; caméra seule ou NVR non vérifiés.


## Commandes et propriété (#93, candidat local non qualifié)

Le correctif en préparation garde la vraie demande et son permis pendant la
file, le tour de parole, la fabrication de la voix et les étapes RTSP. SETUP,
PLAY et la première trame audio sont gardés au transport, y compris après
un write Pending. Abandon, révocation, échéance ou changement détecté de
l’identité d’un canal empêchent une nouvelle remise encore non commencée.
Une préparation ou une simple mise en file n’acquitte plus `say`.

L’acceptation signifie que PLAY a répondu et que le premier paquet audio a
été remis au transport sous le permis initial ; elle ne prouve pas une lecture
physique. La parole déjà commencée conserve sa borne audio existante
(durée PCM +15s), ses formats et son nettoyage, sans nouvelle échéance de
commande ni rejeu. Une issue incertaine reste distincte de « non envoyé » ;
l’issue après remise est gardée même si l’appelant part, avec notice en cas
d’échec du flux. Une erreur de l’écoute de réponse ne transforme pas le succès
de remise audio en absence d’émission.

Le propriétaire borne à64 le travail média local total (file, actifs,
suites d’écoute et résultats retenus), budget issu de l’entrée Hub existante,
avec une parole de commande à la fois et les mutex de parole/visite existants.
Un résultat déjà répondu ne libère pas sa place tant que son travail reste
actif. Les relevés caméra ont une tâche séparée au plus ; une lecture lente
n’empêche pas réception, délais et arrêt. Le pin reste enregistré avant tout
envoi d’identifiants, et les images gardent leur chemin à la demande/délai14s.
Aucune politique générale de fraîcheur ou de garde n’est ajoutée.

L’identifiant de session est conservé dès SETUP, avant PLAY. Timeout et arrêt
normal laissent le propriétaire terminer le nettoyage technique borné. Une
trame partielle non alignée ferme le socket sans inventer un TEARDOWN confirmé.
La restauration du carillon et la fin physique de parole ne sont pas garanties
par le succès d’écriture. Le Drop forcé/superviseur est distinct : il annule et
ferme sans promettre de join ou nettoyage asynchrone complet.

Les régressions nouvelles utilisent un vrai Hub, une voix PCM silencieuse,
une API simulée et un pair RTSP loopback ; aucun compte, coffre, LAN, caméra,
image ou voix réelle. Les contrôles auteur ont exécuté16tests nouveaux et7tests purs du paquet,
avec Clippy et formatage ciblés ; cela reste une simulation et la revue finale
est distincte. Les résultats et limites sont liés au candidat exact sous
`target/task-93/lot-9-reolink/`. Les indications matérielles historiques de
cette page ne qualifient pas ce correctif, la caméra seule ou les NVR.
