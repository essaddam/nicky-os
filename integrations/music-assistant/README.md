# Music Assistant

Pilote natif `moli-music-assistant` : le serveur Music Assistant **reste** le serveur musical
de la maison (sources, comptes, bibliothèque, files, flux, synchronisation des groupes) ;
Moli pilote ses lecteurs et montre ce qu'ils jouent. Rien de la file ni du transport audio
n'est refait ici.

## Repris

- Protocole : l'API WebSocket du serveur (`ws://<hôte>:8095/ws`), d'après le client officiel
  `music-assistant/client` et les modèles `music-assistant/models` (Apache-2.0), vérifiés
  contre le serveur 2.10.6. Aucun code recopié.
  - Le serveur parle le premier (`server_info`) ; depuis le schéma 28 (MA 2.7), la connexion
    s'authentifie par la commande `auth` et un jeton longue durée.
  - Commandes : `players/all`, `player_queues/all`, `players/cmd/{play,pause,stop,next,previous,volume_set,volume_mute,power}`,
    `player_queues/{shuffle,repeat,play_media}`, `music/search`, `info` (question de vie).
  - Événements poussés sans abonnement : `player_added`, `player_updated`, `player_removed`,
    `queue_added`, `queue_updated` ; les autres sont ignorés.
  - Réponses découpées (`partial: true`) recollées ; anciens noms de champs lus aussi
    (`state`, `display_name`, `group_childs`).

## Ce que fait le pilote

- Appareils : un par lecteur **audible** (`player`, `stereo_pair`, `group`), activé dans MA ;
  les lecteurs de protocole (enveloppés par un autre), écrans, lumières, visualiseurs et sources
  de capture restent dehors. 128 lecteurs au plus.
- Points : `playing` (lecture / pause, ou arrêt si le lecteur ne sait pas mettre en pause),
  `state`, `title`, `artist`, `album`, `source` ; `volume` (%), `mute`, `power` selon ce que
  le lecteur déclare ; `transport` (`next`, `previous`, `stop`), `shuffle` et `repeat` de sa
  file ; `play` : un élément de la bibliothèque (`library://album/12`,
  `spotify--x1y2://track/…`) ou une recherche (« Daft Punk »). Le dashboard le montre comme
  toute enceinte.
- **Recherche** : `music/search`, puis un seul élément joué : celui nommé exactement (liste,
  artiste, album, radio, titre), sinon le meilleur titre. `play_media` sans option de file :
  le réglage de MA s'applique. La lecture ne part jamais après l'échéance de l'ordre.
- **Aucune adresse** n'est donnée à MA (D5) : `http(s)`, `file`, `ftp`, `rtsp`, `smb`…, et
  `builtin://` (qui joue n'importe quelle adresse) sont refusés, même s'ils viennent d'un
  résultat du serveur.
- **Garde sur les groupes** : chaque appareil publie comme membres tous les lecteurs qu'un
  ordre sur lui peut atteindre (membres d'un groupe, chef et autres membres d'un groupe
  synchronisé, groupe actif et ses membres) ; la garde juge toutes leurs pièces. Si l'un d'eux
  n'est pas connu de Moli (sa pièce ne peut pas être jugée), l'ordre est refusé. Membres mis à
  jour à chaque événement.
- Ordres : file FIFO (8), **un seul en vol** (le serveur traite ses commandes en parallèle :
  deux ordres envoyés ensemble pourraient s'inverser), jamais rejoués, jamais envoyés après
  leur échéance, appelant reparti : pas envoyé. Réponses à l'appelant : fait, refus du serveur
  (cause bornée, mots longs masqués), « non envoyé », « sans réponse à temps : peut-être
  fait » (un échec arrivé ensuite est dit à la maison par une notice), « liaison perdue :
  peut-être parti ». La boucle qui répond au hub n'attend jamais le réseau : une tâche à côté
  possède la socket.
- Vie de la liaison : 30 s de silence → question `info` ; 10 s sans réponse, ou un ordre sans
  réponse depuis 30 s → liaison fermée, lecteurs hors ligne, reconnexion par le superviseur.
- Jeton absent ou refusé : statut `waiting` qui dit quoi faire, lecteurs hors ligne, pas de
  nouvel essai avant un redémarrage. Entrées bornées : messages 1 Mio, noms 64 caractères sans
  caractère de contrôle, textes 160, recherche 200, identifiants vérifiés.
- **Apple TV** : vue par le fournisseur AirPlay de MA comme un lecteur (`power` et `volume`
  quand MA les expose, lecture de la file MA). Pas de pont `pyatv` tant que ces contrôles
  suffisent (voir Reste).

## Deviné

- Les fixtures sont **reconstruites** d'après les modèles publiés et le code du serveur
  2.10.6, avec des identifiants fictifs : aucun accès au serveur réel avant le jalon humain
  H1. À remplacer par des captures anonymisées à la qualification.
- La forme exacte de `group_members` d'un groupe dont un membre est un lecteur de protocole :
  traité comme un membre inconnu (ordre refusé), à vérifier.

## Reste

- Qualification sur le serveur réel (H1, humain présent, cible neutre, jamais une pièce
  protégée, état remis) ; Apple TV : allumer, volume, reprise d'une file, retour de veille.
- Le contrôle de compatibilité de schéma se limite au serveur lui-même (`min_supported` ≤
  `schema_version`) : un serveur futur qui changerait ces commandes serait vu à la
  qualification.
- Interface bibliothèque (parcourir, listes, file éditable, transfert, annonces) : hors MVP.
- Images de pochette : non reprises (adresse fournie par le serveur, à ne pas suivre sans
  proxy).
- Navigation, clavier, applications de l'Apple TV : pont `pyatv` seulement si le besoin est
  confirmé ; portage Rust natif hors périmètre.
- Un lecteur que Sonos natif et MA décrivent tous deux : un seul propriétaire par usage, à
  choisir à l'installation.
