# Reprise du socle MQTT V7

Le master conserve le plan validé au démarrage. Il ne relit pas la configuration
pour une relance et ne fait aucune reconfiguration à chaud.

## Processus

Chaque processus dispose de **trois relances sur la durée de vie du master**,
avec des attentes de **1, 2 puis 4 secondes**. Un démarrage réussi ne remet pas
ce budget à zéro. Un démarrage qui échoue consomme également sa tentative.

- Perte d'un hôte : seul cet hôte est relancé ; les autres continuent.
- Perte du courtier ou du core : les anciens enfants sont collectés, puis le
  plan est recréé dans l'ordre courtier, core, hôtes. En mode fusionné, le
  courtier et les modules vivent dans le core : sa relance les recrée ensemble.
- Plafond atteint : `MOLI_V7_FAILURE` expose `state: "failed"`, le rôle,
  l'identité du processus et le nombre de tentatives. Un hôte reste arrêté ;
  l'échec du plan termine le master avec une erreur.
- Un arrêt demandé pendant l'attente empêche la relance suivante.

La collecte respecte l'ordre hôtes, core, courtier et attend les travaux métier
déjà admis. Elle ne tue pas le core pour abréger une écriture durable.

Chaque nouvel hôte tire de nouvelles générations de modules. Chaque nouveau
Hub tire une nouvelle époque de flux. Les connexions MQTT restent propres,
sans reconnexion automatique, retenus ou file de redélivrance. Un ordre publié
n'est jamais réémis. Les demandes encore en attente sont invalidées à la
fermeture de l'admission ; elles ne redeviennent pas valides à la reprise.

## État et resynchronisation

Les sujets et charges sont définis par le
[contrat MQTT V7 v1](../../../docs/v3/decisions/contrat-mqtt-v7-v1.md).
Les bornes du lot de reprise sont :

| Mécanisme | Borne |
| --- | --- |
| Description incomplète | 2 secondes avant demande de re-description |
| Réponse à `resync` | 2 secondes par tentative |
| Demandes de resynchronisation | 3 dans une fenêtre de 30 secondes par génération |
| Battement `sys/$hub` | 10 secondes |
| Échéance annoncée du battement | 30 secondes |
| Émission d'une trame d'état sous contre-pression | 2 secondes |
| Admission d'un paquet TCP par le courtier | 2 secondes au total |

Un trou de séquence ou un témoin `seen` en avance déclenche `resync`. Le module
répond dans la même génération, avec la description si demandée, ses valeurs
connues puis `synced`. Aucune occurrence ni commande n'est reconstruite. Les occurrences continues
antérieures à la plage de réponse restent livrées une fois. Toute occurrence
abandonnée avec un préfixe de description produit un témoin de discontinuité
sur `sys/$hub` avant la réouverture de l’admission.
La réponse utilise seulement le cache de valeurs encore admissibles, sans lire
le pilote ni consommer d'événement ; elle conserve les dates de source. Une
valeur périmée est omise, sans rajeunir la valeur déjà présente. La borne
actuelle de compatibilité est de trois secondes, en attendant la santé par
point du lot #145.
La disponibilité revient après validation de la description et de toute la
plage annoncée par `synced`. Après épuisement des tentatives, la génération
est perdue et seule une génération nouvelle peut la relever.

`sys/$hub` expose `start`, les changements `health` et les témoins `beat` avec
le dernier rang de chaque module. Les listes de santé sont découpées en pages
de 16 modules pour respecter les 4 096 octets ; la première page ouvre l'époque
avec `start`, les suivantes utilisent `health`, avec `index` et `total`.
Le passage des flux existants au compteur propre à chaque module et les états
par blocs restent le lot #148 ; le témoin utilise les rangs du flux courant.

`Unschedule` réveille le lien du routeur et reprend sa lecture. Une publication
refusée n'est pas admise dans sa file : l'appelant reçoit l'erreur. Les trames
d'état peuvent attendre dans les bornes ci-dessus ; les commandes ne sont
jamais réessayées par le transport.
