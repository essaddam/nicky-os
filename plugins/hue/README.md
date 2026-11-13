# Philips Hue

- Origine : rien de noté (API CLIP v2 locale du pont : `clip/v2/resource`, flux SSE).
- `fixtures/resources.json` : le chargement complet d'un pont réel, rejoué par les tests de
  `plugins/hue/src/model.rs` (pièces, zones, boutons, capteurs).
- Certificat épinglé au premier contact, avant toute clé.
- Reste : pas de découverte (adresse donnée) ; les zones restent en lecture seule (une zone
  peut chevaucher une chambre protégée).

## Ordres et cycle de vie

Les commandes passent par `OrderLine` : quatre appelants au plus et un PUT
en vol. L'ouverture du flux SSE, les lectures de trames et le rechargement
des ressources sont des futures détenues à côté de la réception des commandes.
L'arrêt abandonne ces futures et ferme la file, sans tâche de pilote détachée.

Le PUT utilise `PinnedHttps::send_once_guarded` avec le permis commun et son
échéance absolue, y compris pendant l'attente de connexion et la négociation
TLS. Aucun nouvel essai automatique ne suit une réponse perdue. Une réponse
après émission reste suivie même si l'autorisation change entre-temps.
La génération de topologie accompagne aussi le chemin jusqu'au callback final
du transport : un changement structurel invalide une future admise mais pas
encore émise, même si elle attend la connexion. Elle est refusée sans rejeu ;
une demande déjà émise conserve sa réponse après ce changement.
Pendant un rechargement de topologie, les ordres restent bornés et soumis à
leur échéance ; leur cible est réencodée depuis le nouvel index avant départ.

Les tests utilisent le vrai Hub et la boucle du pilote avec un serveur HTTP
synthétique et un emplacement de connexion partagé. Ils ne qualifient pas
un pont physique ni la négociation TLS réelle ; le raccord au transport
épinglé et à son envoi unique est vérifié séparément dans le code.
