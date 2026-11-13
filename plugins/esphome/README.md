# Appareil ESPHome (API native)

- API native d'ESPHome sur TCP 6053, chiffrée par `Noise_NNpsk0_25519_ChaChaPoly_SHA256`, écrite
  sans bibliothèque ESPHome : `plugins/esphome/src/noise.rs` (spécification Noise, primitives
  `ring`), `frame.rs` (trames, handshake), `api.rs` (messages d'après `api.proto`, ESPHome 2026.3).
- Une connexion gardée ouverte (l'appareil redémarre au bout de 15 min sans client), pings toutes
  les 20 s, reconnexion à attente croissante.
- Origine : rien de repris. Pas de fixture : le handshake et les trames sont testés contre un
  répondeur écrit avec les mêmes primitives ; la vérification réelle se fait sur l'appareil (une
  mauvaise clé y donne « Handshake MAC failure »).

## Ordres natifs et réception (#93, revue finale attendue)

Volume, sourdine et annonce gardent la vraie demande du Hub, son permis et
R=D−400ms jusqu'au dernier poll avant le premier octet. Un seul crédit métier
local : il comprend l'écriture active et son résultat retenu après réponse ;
la file amont du Hub est distincte. Les ordres supplémentaires sont refusés,
sans file privée additionnelle, rejeu ni nouvel acquittement firmware.
`MediaPlayerCommandRequest` n'a pas de réponse RPC : le succès indique une
trame complète remise au transport, jamais un volume physique ou une parole jouée.
Les états reçus restent des observations, sans corrélation inventée avec l'ordre.

Un propriétaire d'écriture conserve l'ordre des trames et le compteur Noise.
La sortie technique est bornée à64messages en attente (budget de l'inbox natif
existant), plus une trame active ; sa saturation ferme la session. Réception,
délais et refus restent servis pendant une écriture lente. Une trame scellée
interrompue, même après Pending sans octet écrit, retire l'époque : aucun retour
de nonce ni trame suivante sur cette connexion. Après un premier octet, seule
la même trame peut finir sous R ; une issue partielle reste incertaine.

Introduction, stockage de la clé, recherche et attente d'une personne servent
les refus des commandes cachées. La clé reste conservée avant sa remise au
boîtier ; Noise, chiffrement, handshake et vecteurs ne sont pas modifiés.
Le lecteur, l'écrivain et la pensée vocale sont possédés et récoltés à l'arrêt
normal ; la recherche conserve au plus64futures directement possédées.
Drop/arrêt forcé du superviseur ferme/annule sans garantir de join asynchrone.
Formats, VAD, durées vocales, mots d'activation et règles d'appairage restent ceux
du pilote ; aucun LLM n'est ajouté au chemin des commandes.

Contrôles auteur du8novembre2026 : nouveau binaire identifié,27tests distincts
passent (10natifs/trames,1propriété vocale,16de conservation),Clippy all-targets
avec-Dwarnings etfmt-check des sixRust modifiés verts. Les preuves sont conservées
dans `target/task-93/lot-10-esphome/final-r4/` ; les résultats des anciens candidats
restent historiques. La revue finale indépendante et la décision de phase restent
attendues. Demandes Hub réelles,écrivain synthétique,répondeur Noise existant et
TCPloopback retenu seulement : aucun compte,coffre,LAN,ESP32,flash,firmware ou voix
réelle. Aucune compatibilité matérielle,intégration ou livraison acquise par ces
contrôles ; matrice9/17 inchangée avant verdict etclassement effectif.
