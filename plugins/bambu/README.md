# Bambu Lab (A1, P1, X1)

- MQTT local en TLS 8883, utilisateur `bblp`, mot de passe = code d'accès ; certificat
  épinglé avant l'envoi du code. Rapports en deltas fusionnés, `pushall` toutes les 5 min.
- Origine : rien de noté. Pas de fixture : le test de fusion utilise un rapport écrit dans
  le code.
- Lecture seule sauf la lumière : aucun agent ne peut arrêter une impression.
- Reste : pas encore vu répondre en vrai (A1, P1 et X1) ; le format suit le rapport MQTT
  documenté que lit ha-bambulab.
- Les options et la boucle MQTT ont un `Debug` opaque au code d’accès. Le test
  de ce risque latent emploie un faux code, sans connexion ; aucune fuite courante
  de données réelles n’est affirmée par ce constat.

## Ordres bornés (#93)

Les commandes `light` et `control` gardent leur demande et leur permis jusqu’à
chaque écriture native et chaque flush. La garde est placée sous TLS, au
socket TCP, y compris pour les écritures déclenchées depuis la lecture TLS. La file FIFO compte au plus 16 demandes,
travail actif et résultat non récolté compris ; un seul writer est possédé.
L’échéance du Hub, sa marge de réponse et le minimum restant sont conservés.
Pendant le pin, le stockage du certificat, la connexion et les attentes, les
nouvelles commandes sont reçues et refusées ; les rapports restent lus pendant
une écriture lente. La garde existante des commandes d’impression reste requise.

Le codec MQTT 3.1.1 de rumqttc et le TLS épinglé sont conservés, avec les mêmes
identifiants, charges JSON, limites, QoS0 et keepalive. La session ne remet aucun
ordre métier dans une file de reconnexion. Une écriture ambiguë entraîne la
récolte du writer et la fermeture de cette session avant toute reprise.
Une entrée native `Pending` peut déjà avoir remis des données au transport :
elle ne vaut jamais preuve de « non envoyé ». Le résultat complet acquis est
conservé si l’appelant part ; une issue abandonnée en erreur produit une notice.
Le succès signifie seulement que le transport local a pris le paquet et terminé
son flush. Ni acquittement de l’imprimante, ni application physique n’en découlent ;
seuls ses rapports mettent à jour l’état. Aucun ACK firmware ou rejeu n’est ajouté.

Les témoins synthétiques utilisent le vrai Hub et des streams duplex possédés,
sans imprimante, coffre ou réseau réels. Ils ne qualifient pas TLS, le firmware,
les modèles A1/P1/X1 ou un contrôle Linux complet. La fermeture normale d’une
session récolte le writer avant son issue. L’annulation du superviseur peut
forcer un Drop ; elle ne promet ni join global ni annulation des octets déjà remis.
