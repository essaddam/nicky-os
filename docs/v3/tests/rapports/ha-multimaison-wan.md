# Rapport : ha multimaison wan

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

## Statut : qualification WAN non acquise

La demande porte sur des coupures réelles, brèves et longues, avec un serveur actif pour sa propre maison et passif pour l’autre. Les essais TCP locaux précédents restent valides dans leur périmètre, mais ne constituent pas une preuve intersites. Aucun résultat local n’est renommé en résultat WAN.

Les deux hôtes HA sont accessibles depuis le Mac par les connexions SSH enregistrées. Deux écoutes TCP temporaires de trente secondes ont été créées, successivement, sur leur adresse VPN et le port53141. Elles n’acceptaient que le Mac d’observation et l’autre maison, avec un écho synthétique sans commande domotique.

## Mesures effectuées sur le réseau réel

| Chemin | Observation | Conclusion |
| --- | --- | --- |
| Mac → maison A | 8 échos corrects pendant l’écoute | PASS, port de test accessible depuis le Mac |
| Mac → maison B | 8 échos corrects pendant l’écoute | PASS, port de test accessible depuis le Mac |
| Maison A → maison B | 2 tentatives TCP53141, chacune expirée après3s | Liaison de référence non établie |
| Maison B → maison A | 2 tentatives TCP53141, chacune expirée après3s | Liaison de référence non établie |
| Transfert SCP de l’application | Connexion fermée, code255 | Transfert des fichiers du banc non effectué |
| Maison A → serveur temporaire du Mac | Téléchargement expiré | Ce chemin de transfert de remplacement n’a pas fonctionné |

Les tentatives entre maisons sont horodatées dans les fenêtres d’écoute ; le Mac obtient alors des échos des mêmes services. Un filtrage ou un routage VPN est suspecté, mais la règle responsable n’est pas identifiée. Un échec vers un port fermé avant le démarrage d’une écoute n’est pas retenu comme preuve de blocage.

Ce constat ne prouve pas un défaut du moteur HA : les deux instances Rust distribuées n’ont pas été lancées, et aucune panne volontaire de leur réplication n’a été injectée. Il ne mesure pas non plus un RTO de production.

## Campagne préparée, encore non exécutée

| Cas prévu | Durée visée | Statut |
| --- | --- | --- |
| Fermeture TCP dans les deux sens | 8s | NON PROUVÉ |
| Silence puis reprise sur les mêmes sockets | 3s | NON PROUVÉ |
| Coupure dans un seul sens | 8s | NON PROUVÉ |
| Silence prolongé, reconnexion et reprise complète | 120s | NON PROUVÉ |

Les critères à observer sont : progression des deux primaires et de leurs effets factices, baux locaux valides, copies distantes périmées correctement signalées, aucun rôle distant actif créé par simple absence de réseau, puis convergence des rangs et empreintes. La reprise courte doit utiliser les deltas lorsqu’ils sont disponibles ; la reprise longue doit pouvoir utiliser un instantané sans bloquer la maison locale.

## Mode distribué ajouté au POC

Le mode explicite `--site-bench` est préparé : un courtier local et un primaire autonome par hôte, une tâche distincte de réplication et une copie passive de l’autre maison. Le Mac ne produit plus leurs changements. Il reste seulement observateur et pilote des défauts du banc. Les instantanés, rangs, empreintes et refus de mutations du primaire réutilisent le protocole existant.

Le courtier réseau écoute uniquement l’adresse VPN déclarée et n’accepte que l’adresse du pair ; les contrôles HTTP n’acceptent que l’observateur déclaré. Aucune écoute publique, aucun pilote d’appareil, aucun secret d’installation. Il s’agit d’une protection de banc par VPN et adresses autorisées, pas d’un contrat d’authentification de production.

Un changement synthétique toutes les2s ; renouvellement local du bail toutes les200ms ; file de256deltas/1Mio maximum ; instantané privilégié au-delà de16deltas, puis rattrapage des changements produits pendant son transfert. Durée de vie par défaut270s, maximum480s, pour rester sous les256reçus d’effets sans les recycler. Le silence bref peut reprendre les mêmes sockets ; une fermeture exige une nouvelle connexion.

**67tests Rust réussis, formatage et Clippy stricts.** Cela inclut les tests précédents, quatre contrôles purs du mode site et quatre tests du nouveau transport : bornes et accès, suspension dans les deux sens sur les mêmes flux, fermeture/réveil, véritable aller-retour MQTT fragmenté. Ce sont des contrôles locaux du code préparé ; le binaire Linux n’a pas été construit et ce mode n’a pas été exécuté sur les deux maisons.

**Exécution locale autonome également vérifiée :** sur une fixture loopback à deux canaux, le rang avance de0 à2 et deux effets factices sont admis alors que le pair est absent. Le bail reste valide pendant le défaut et pendant un gel de3,3s, au-delà de sa durée de3s. L’arrêt par le contrôle HTTP est propre. Cette option locale exige explicitement trois adresses loopback ; elle ne désactive pas les restrictions VPN du mode distribué. La première tentative sur la propre adresse VPN du Mac avait expiré ; aucun résultat intersite n’en est déduit.

[Configuration et reproduction](../../../../tests/experiments/ha-multihome-poc/README.md) · [Mode site](../../../../tests/experiments/ha-multihome-poc/src/site.rs) · [Transport limité au VPN](../../../../tests/experiments/ha-multihome-poc/src/site_transport.rs).

## Limite de longue durée observée dans le POC interactif

Le service de simulation1416, laissé allumé pendant ces travaux, reste accessible par le proxy1414 et ses deux baux locaux sont valides. Il expose toutefois l’erreur `house receipt capacity exhausted` : les effets factices ont atteint le plafond de256reçus par maison, sans éviction silencieuse. Les rangs observés étaient1607 pour les deux primaires ; les changements peuvent continuer, mais cela ne signifie plus que de nouveaux effets factices sont admis.

Aucun reçu n’a été effacé pour masquer ce constat et aucune réinitialisation n’a été effectuée. Un fonctionnement continu de ces effets au-delà du plafond n’est pas qualifié. Le nouveau mode site impose une durée de vie bornée et un tic de2s afin de rester sous ce budget pendant la campagne prévue. Une stratégie de rétention ou de clôture des reçus de production reste à concevoir et qualifier séparément.

## Accès nécessaires et état laissé

- TCP53141 : maison A ↔ maison B, uniquement entre les deux pairs du banc.

- TCP53142 : Mac d’observation → les deux maisons, pour statut et contrôles du test.

- Transfert des seuls fichiers de test : rétablir le SCP/SFTP de l’application, ou autoriser temporairement les maisons → Mac sur TCP53143.

Les deux serveurs d’écho se sont terminés normalement. Le serveur temporaire du Mac est arrêté ; le conteneur de préparation et l’image Rust téléchargée pour ce test ont été retirés. Les services1414 et1416 n’ont pas été redémarrés. Aucun HA, VPN ni pare-feu n’a été reconfiguré. Zéro commande physique.

Après rétablissement de la liaison de référence et du transfert, la prochaine campagne devra enregistrer des résultats de panne réels. Ce document conserve explicitement le statut **NON PROUVÉ** jusque-là.
