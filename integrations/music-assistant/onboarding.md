# Onboarding : Music Assistant

1. Vérifier que le serveur Music Assistant tourne et répond (`http://<hôte>:8095`), version
   2.7 ou plus. Il reste le serveur musical : ne rien y désinstaller.
2. Il faut une clé maître (`MOLI_MASTER_KEY_FILE`) : le jeton vit dans le coffre.
3. L'humain crée un **jeton longue durée** dans Music Assistant (son profil, rubrique des
   jetons), puis le range par un tube, sans l'afficher :
   `read -rs V; printf %s "$V" | moli-os secrets set <instance> token; unset V`.
4. Déclarer l'instance : `kind = "music-assistant"`, `host = "<ip du serveur>"` (`port = 8095`
   par défaut). Aucune autre adresse : le pilote ne parle qu'à ce serveur.
5. `moli-os check-config`, redémarrer. Le tableau de bord dit ce qui manque s'il manque
   quelque chose (statut `waiting`).
6. Tant que Home Assistant pilote ces lecteurs (intégration Music Assistant), il reste le seul
   propriétaire des automatismes musicaux : Moli ne reprend une fonction qu'après validation.
   Si une enceinte est aussi pilotée par un autre pilote de Moli (Sonos), choisir lequel la
   commande.
7. Ranger chaque lecteur dans sa pièce (étiquette) : la garde juge les pièces de tous les
   lecteurs qu'un groupe atteint.
8. Tester, humain présent, sur une cible neutre (jamais une pièce protégée) : volume bas, une
   recherche (`play`), pause, piste suivante, puis remettre l'état d'avant. Apple TV : allumer
   puis éteindre, seulement avec quelqu'un devant l'écran.
