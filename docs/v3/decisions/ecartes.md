# Options écartées, remplacées ou limitées

Le tableau nomme la portée de chaque rejet. Une option écartée dans un chemin fréquent peut rester utile dans un autre contexte ; aucune conclusion de microbanc n’est transformée en interdiction générale.

| Option | Traitement retenu et motif | Source de justification |
| --- | --- | --- |
| Journal disque comme tampon du présent répliqué | Remplacé dans HA v2 par suffixe mémoire et instantané ; limiter les écritures. Ne concerne pas le journal d’export historique | [Réplication](../architecture/replication.md) |
| Répliquer les entrées et reconstruire les dates de changement | Écarté pour la copie conforme : les attentes doivent retrouver les instants de l’actif | [Mémoire/temps](../architecture/memoire-temps.md), [continuité](../domaines/continuite.md) |
| Faire confiance à la seule file du broker pour une reprise sans perte | Insuffisant dans les bancs cités : saturation et redémarrage peuvent perdre sans signal exploitable | [Réplication](../architecture/replication.md), [banc HA](../../../tests/benchmarks/haute-dispo-banc/README.md) |
| Garder le présent officiel uniquement dans les retained du courtier | Écarté dans la cible V7 : le Hub possède l’état, sert l’instantané puis le flux | [MQTT et modules](../architecture/mqtt-modules.md) |
| Transformer un accusé RTS en position physique | Refusé : absence de capteur de retour ; une commande exécutée par la box ne prouve pas l’ouverture | [Pilotes](../reference/pilotes.md), [migration](../domaines/migration-ha.md) |
| Rejouer une commande après reconnexion sans savoir si elle est partie | Refusé pour les effets : risque de double action. Chercher le statut ou rendre l’incertitude | [Ordres](../architecture/ordres-droits.md), [permis](../../../engine/moli-runtime/src/driver.rs) |
| Déduire un code enum d’un nombre quelconque | Refusé : schéma, catalogue, version et masque autorisé sont requis | [Énumérations](../architecture/enumerations.md) |
| « Zéro HashMap partout » et liens résolus définitivement | Reformulé : éviter le hachage dans les lectures fréquentes ; garder annuaire et invalidations lors des retraits et changements de schéma | [Catalogue et mémoire](../etudes/README.md) |
| Cycle de calcul fixé à 50 ms | Non validé ; il s’agissait d’un exemple, sans budget de latence accepté | [Audit des affirmations M10](../preuves/documents/proposition/analyse/orientations-v4/affirmations.json) |
| Classement universel MQTT/WebSocket par CPU ou mémoire | Non établi : dépend de bibliothèque, compression, TLS, connexions, files et fan-out | [Audit des transports](../preuves/documents/proposition/analyse/orientations-v4/affirmations.json) |
| Pointer chaque alias sur une copie complète de valeur | Écarté pour le partage simple ; un résultat calculé distinct garde en revanche sa propre valeur | [Alias et structures](../tests/reproduction.md) |
| Retour à l’actif depuis une mémoire vide après perte des pairs | Refusé dans la cible de continuité ; l’autorité exige une reprise cohérente | [Réplication](../architecture/replication.md) |
| Qualifier les deux hôtes réels à partir du banc loopback | Refusé : les quatre scénarios WAN sont consignés non prouvés | [Pannes et continuité](../tests/continuite.md) |

Les versions antérieures restent dans les [pièces historiques](../migration-docs/couverture.md) pour expliquer leur remplacement. Elles n’ont pas à être appliquées en parallèle à la version retenue.
