# Lire les performances sans changer leur sens

Une mesure décrit un objet précis. Le [budget de performance](budget-performance.md) reste la référence des contraintes du produit ; les études et POC fournissent des observations complémentaires.

## Mémoire

| Grandeur | Ce qu’elle compte | Ce qu’elle ne permet pas d’affirmer seule |
| --- | --- | --- |
| Taille de structure Rust | Layout d’un type sur une cible et un compilateur | Coût total d’un objet contenant des allocations |
| Longueur logique | Octets utiles ou nombre d’éléments | Capacité réservée du conteneur |
| Allocations vivantes | Octets suivis par l’instrumentation utilisée | RSS du processus, piles ou mémoire du noyau |
| RSS | Pages résidentes d’un processus | Somme des tailles logiques ni mémoire anonyme d’un conteneur |
| Mémoire anonyme de cgroup | Pages anonymes du périmètre du conteneur | Coût d’un autre service ou d’une machine entière |
| Pic échantillonné | Maximum observé au rythme de prélèvement | Pic exact entre deux prélèvements |

Le reçu d’instantanés vingt maisons indique un budget surveillé de 1 Gio et un pic RSS échantillonné de 554 303 488 octets. La garde échantillonne le worker ; elle n’impose pas une limite système stricte. La parité des workflows du run est fausse. Ces deux réserves font partie du résultat.

Voir [reçu mémoire](../preuves/documents/proposition/analyse/v6/heap-snapshot-recu.json), [attribution](rapports/memoire-1g.md) et [mesures agrégées](../preuves/documents/proposition/analyse/v6/mesures.json).

## CPU, temps et transport

Le pourcentage CPU précise le nombre de cœurs de référence et l’intervalle. Une pause du processus, un temps d’attente réseau et du temps CPU moteur ne sont pas interchangeables. Médiane, p95, p99 et pire cas restent distincts. Le débit annoncé doit compter les refus, pertes, doublons et messages effectivement consommés.

Les comparaisons MQTT/WebSocket dépendent notamment des connexions, files, fan-out, TLS et compression. Un calcul de taille de trame n’inclut pas automatiquement TCP/IP, TLS ou handshake. Un coût de bibliothèque Python ne décrit pas le serveur Rust. L’[audit des affirmations](../preuves/documents/proposition/analyse/orientations-v4/affirmations.json) conserve les corrections et les hypothèses.

## Produit, prototype et projections

Les coûts de ×1, ×3, ×10 ou vingt maisons doivent nommer leurs charges réelles. Une projection par multiplication n’est pas un run. Un banc avec sorties muettes ne mesure pas un fournisseur ni une chaîne audio physique. Plusieurs processus ajoutent leurs piles et surcoûts ; un RSS de groupe n’est pas un coût par module.

Un budget du produit intégré doit inclure les capacités, index, descripteurs, textes, files, pics d’instantané, dépendances et consommations des processus. Les limites de charge et la stabilité restent à mesurer sur la cible pertinente après raccordement.

## Résultats à examiner ensemble

- [D13 et stockage](stockage-d13.md).
- [Études de catalogue, de types et d’actions](../etudes/README.md).
- [Charge et refus](rapports/charge.md).
- [Modules fusionnés, groupés et isolés](rapports/modules.md).
- [Régression et qualification des pannes](continuite.md).
- [Registre des codes de preuve](registre.md).
