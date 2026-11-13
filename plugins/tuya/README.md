# Tuya (local)

- Aucun code repris : trames 3.3 / 3.4 / 3.5 vérifiées octet par octet contre la sortie
  d'implémentations existantes (localtuya, tinytuya), règle de tinytuya pour les en-têtes de version ; l'import lit le
  compte Tuya déjà lié à HA (`plugins/home-assistant/tools/tuya-export.py`).
- Les anciens tests (`src/protocol.rs`) utilisent des trames produites
  par ces implémentations (vecteurs d'interopérabilité), pas des captures.
- Vérifié en vrai : import depuis HA, lecture et écriture locales sur des prises Tuya.
- Reste : la version 3.1 n'est pas gérée ; les sous-appareils derrière une passerelle sont
  ignorés ; l'import dépend encore de HA.

## Commandes bornées (#93)

Chaque appareil conserve huit places au total, depuis l'admission jusqu'à la
réponse retenue, avec une file FIFO et un seul CONTROL en cours. La demande et
son permis restent vivants jusqu'au premier octet. Un abandon, une révocation,
un changement d'adresse ou une échéance trop proche empêche cette émission.
Après les premiers octets, le pilote recueille le résultat jusqu'à la borne
initiale, même si l'appelant est parti ; une issue incertaine n'est pas rejouée.
Un fichier, une clé ou une connexion indisponibles donnent un refus réactif.

En 3.3 et 3.4, une acceptation protocolaire demande le type et le numéro de
séquence du CONTROL courant et un code de retour explicite. Une réponse
absente, mal formée ou contradictoire reste incertaine. L'acceptation RPC ne
confirme pas l'état physique.

En 3.5, chaque tentative utilise une connexion de commande neuve, sans requête
de lecture ni entretien, avec un seul CONTROL au total, puis fermeture.
Le compteur extérieur des réponses n'est pas un écho requis. Même sur cette
connexion propre, la causalité d'un candidat ACK n'est pas suffisamment étayée :
le résultat reste **non confirmé**, sans succès ni refus attribué inventé.
Cette version reste disponible en lecture et pour une tentative bornée,
sans rejeu. Aucun profil positif caché n'est prévu.

La rotation suspend la lecture persistante. Une connexion de lecture avec
query et rafraîchissement revient entre deux commandes ; la reprise est bornée
à dix secondes au total, sans prolonger l'échéance des commandes. Les pushes
émis pendant la coupure peuvent être perdus, sans rattrapage garanti. Cadence,
latence et continuité de ces rotations ne sont pas qualifiées sur un appareil
réel. La découverte et le pilote partagent la propriété de chaque connexion ;
une recherche en cours est interrompue et récoltée avant la reprise du pilote.

La publication ordonnée conserve une seule observation en attente et une
réserve limitée à seize trames et 64 Kio. Sous pression, la lecture TCP attend,
mais les demandes, délais et arrêts restent servis. Un ACK masqué par le flot
peut rester incertain. L'horodatage reste celui de la publication au Hub.
L'arrêt normal refuse les files et récolte les tâches ; une destruction forcée
ne garantit ni récolte synchrone ni issue physique distante.

Les onze familles de tests utilisent le vrai Hub et les vrais Link avec des
pairs TCP synthétiques sur la boucle locale et un writer scripté. Les preuves
de cette tranche sont conservées dans `target/task-93/lot-8-tuya/product/` ;
le contrat et ses limites sont dans `CONTRACT.md` du lot. La qualification
matérielle historique ci-dessus ne qualifie pas ce correctif. Sa revue finale
et les préalables d'intégration restent distincts d'une livraison.
