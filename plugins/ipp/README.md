# Imprimante réseau (IPP)

- IPP 2.0 en HTTP sur 631 : état (`printer-state` + raisons en mots), niveau de chaque
  cartouche (`marker-levels`, codes négatifs = inconnu), file d'attente, toutes les 30 s
  (4 s pendant une impression).
- Imprimer : le tableau de bord envoie des pages JPEG (un PDF est rendu page par page dans
  le navigateur) ; Moli les met en file et les envoie une à une (`Print-Job`, 15 min max : une
  jet d'encre lit le document en imprimant). Couleur ou noir, copies, recto-verso si l'imprimante
  sait le faire (`sides-supported`).
- Éteinte au bouton : hors ligne, journalisé en info (pas une panne).
- Fixture : la vraie réponse d'une Canon MG3600 (`fixtures/mg3600-attributes.ipp`), lue par
  les tests de `plugins/ipp/src/proto.rs`.


## Ordres et cycle de vie

Une annulation applique les retours documentaires en attente avant de capturer
le travail courant et de changer l'époque, sans attente entre ces étapes. Le
worker réserve sa place de retour avant le réseau : une acceptation `Taken`
déjà traitée ne peut rester bloquée derrière une file pleine et échapper à
`Cancel-Job`. Un refus conserve l'identifiant pour le suivi et une nouvelle
demande explicite, y compris après un envoi documentaire annulé.

`identify` et `cancel` réutilisent `OrderLine` : quatre appelants au plus, une
émission en vol, abandon et échéance absolue contrôlés jusqu'au transport HTTP
(`SendPermit`/`WebGuard`). Les relevés de statut et de travail restent à côté
de la réception ; aucun ordre n'est rejoué après une réponse perdue.

Le pilote détient ses futures de lecture, d'envoi et de travail documentaire :
leur abandon à l'arrêt annule les attentes réseau et ferme la file documentaire.
Aucune tâche de pilote détachée ne survit au superviseur. La file métier de
`PrintSink` conserve ses bornes de 64 documents et 32 Mio en attente, ainsi que
son époque d'annulation ; elle n'acquiert pas une échéance de commande de cinq
secondes. Un refus `Cancel-Job` est rendu à l'appelant et conserve le travail
suivi. Les vérifications utilisent un Hub réel et une imprimante HTTP simulée
en boucle locale ; elles ne qualifient aucun appareil physique.
