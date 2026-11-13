# TP-Link Tapo

- KLAP v2 en HTTP local ; la session est vérifiée octet par octet contre python-kasa (avec un
  condensé factice). Le secret est le condensé `auth_hash`, jamais le mot de passe.
- Pas de fixture : le test de `get_device_info` lit une réponse écrite dans le code.
- Cible : l'ampoule L530 ; pas encore vue répondre en vrai.
- Reste : prises et autres ampoules non vérifiées ; identité de repli = l'adresse `host`.

## Ordres et réception

La boucle connectée réutilise `OrderLine` : quatre appelants au plus, FIFO et
un seul travail KLAP détenu à la fois. Ce travail possède la session mutable
(cookie et séquence) ; commandes, relevés et recherche d'adresse ne la
partagent pas en concurrence. Leurs attentes réseau restent à côté de la
réception, qui entretient les échéances et peut refuser sans émission.

Une écriture `set_device_info` utilise `web_once_guarded` et le permis commun
jusqu'au dernier contrôle avant HTTP, après les attentes de négociation et de
connexion. Elle n'est jamais réessayée automatiquement après une réponse
perdue ou un refus ; une nouvelle commande explicite peut négocier une session
neuve. Les lectures gardent leur renouvellement de session existant.
Après émission, la réponse bornée reste suivie même si l'appelant renonce.

À l'arrêt, les futures réseau détenues et la file sont abandonnées ensemble,
sans tâche de commande détachée. Les tests utilisent le vrai Hub et le vrai
chemin KLAP avec un serveur HTTP local, un condensé fictif et des barrières.
La lenteur d'une recherche est simulée localement sans scan LAN ; recherche
ARP réelle, validation d'une nouvelle adresse et matériel restent à qualifier.
L'acquisition initiale/coffre et les écritures de métadonnées d'adresse gardent
leur contrat antérieur ; ces tests visent la boucle connectée.
