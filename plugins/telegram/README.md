# Telegram

- Un appareil « Telegram » avec un point `notify` (texte, écriture) : Moli envoie le texte aux
  `chats` configurés, par l'API des bots, en HTTPS, sans relais.
- Canal « Telegram » des automatismes = une commande sur ce point (journalisée, au nom de
  l'automatisme).
- Le jeton n'est jamais dans `moli.toml` : un gestionnaire de secrets → fichier tmpfs monté en
  lecture seule (`token_file`, par défaut `/run/secrets/telegram.token`).
- Qualification historique : vérifié en vrai avec un bot et un destinataire. Elle ne
  qualifie pas les nouvelles frontières d'ordres décrites ci-dessous.
- Reste : la réception (parler à Moli depuis Telegram) n'est pas faite.

## Ordres bornés (candidat #93)

Quatre commandes au total, travail actif et résultat retenu compris ; un seul
parcours possédé et un seul POST en vol. L'ordre et les doublons de `chats` sont
conservés. La réception reste servie pendant une connexion/réponse HTTP et pendant
l'initialisation ; les commandes d'une identité en cache sont refusées tant que le
jeton/getMe ne permet pas d'envoyer. Un jeton refusé (401/404) attend toujours une
intervention puis un redémarrage, sans sondage automatique.

Chaque destinataire conserve la demande, l'autorisation et l'échéance absolue
d'origine jusqu'à la dernière remise HTTP. Abandon, retrait ou expiration
empêchent le destinataire suivant. Une réponse déjà remise reste acquise sous
borne même si l'appelant part ; le premier problème arrête le parcours. Aucun
rejeu après une perte, un refus 429 ou une reconnexion.

Un succès global signifie que l'API a accepté toutes les entrées configurées,
pas qu'une personne les a lues. Un bilan partiel conserve le nombre accepté et
l'incertitude de la tentative courante ; il ne devient pas « rien envoyé ». Une
issue tardive peut produire une notice sans jeton, URL, discussion ou texte du
message. L'aide `/start` reste disponible sans recopier la description arbitraire
du fournisseur.

L'arrêt normal ferme l'admission, refuse la file et récolte sous borne l'issue
déjà remise. Le Drop forcé du superviseur et l'abandon de la tâche HTTP ne
promettent ni join global ni résultat distant. Production : HTTPS/443 et CAs
publics ; régressions préparées avec Hub et HTTP loopback synthétiques seulement.
Cette tranche attend ses preuves ciblées et sa revue indépendante ; ni nouveau
message réel ni qualification matérielle ne sont déduits de ces simulations.
