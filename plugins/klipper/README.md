# Klipper / Moonraker (pilote natif)

- `plugins/klipper`. Remplace le profil `moonraker` (lecture seule, gardé pour qui
  n'a besoin que de l'état) : il écrit (`control` pause / reprise / annulation, `light`),
  sert la vignette de l'impression comme image de l'appareil et lit chaque tête.
- `fixtures/u1.json` : réponses **réelles** d'un Snapmaker U1 (4 octobre 2026) : liste des
  objets Klipper (sans les macros), `objects/query` des objets lus (têtes réduites aux champs
  lus), métadonnées du dernier fichier, totaux de l'historique.
- Les commandes d'impression ont la sémantique `control` : un agent qui les envoie attend
  la validation d'un humain (garde du hub), quelle que soit la pièce.
- Les lectures HTTP et l'envoi sont pilotés à côté de la réception : un relevé lent
  ne retient pas les commandes. La file commune accepte au plus quatre appelants,
  avec un seul envoi en vol, sans coalescence ni rejeu. Le permis vivant est revérifié
  après les attentes de connexion et juste avant émission ; une demande abandonnée
  ou expirée avant l'envoi est refusée. Un succès HTTP ne prouve pas l'état physique.
- Les échanges restent détenus par la boucle, sans tâche détachée par commande.
  L'arrêt annule les échanges en cours et refuse la file ; les régressions utilisent
  uniquement un Hub réel et un serveur HTTP fictif sur la boucle locale.
