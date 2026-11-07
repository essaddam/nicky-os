# Continuité : ce que les pannes ont réellement démontré

La haute disponibilité de conception, le POC de processus, les coupures TCP locales et un déploiement sur deux sites sont quatre périmètres distincts. Les campagnes restent rattachées à leurs sources.

## Le mécanisme étudié

Le porteur de l’époque est seul autorisé à agir. Un secours recopie les sorties de l’actif et leurs instants, conserve un suffixe contigu et demande soit les sorties manquantes, soit un état complet. Le distant peut rester actif pour sa propre maison sans prendre spontanément le rôle de l’autre. Les radios et les intégrations cloud ont des portées de reprise différentes.

Le [contrat de réplication](../architecture/replication.md) détaille les classes de données, les tampons, les battements et les instantanés. Le [contrat de reprise](../architecture/reprise.md) distingue un redémarrage de processus d’un changement d’hôte ou d’image.

## Campagne locale du pont, 27 octobre

Deux processus Rust autonomes et deux courtiers tournent sur le même Mac. Les primaires continuent pendant le rattrapage ; aucune commande physique n’est envoyée.

| Cas | Durée observée | Reprise observée | Portée |
| --- | --- | --- | --- |
| Fermeture bilatérale | 8 051 ms | 1 393 ms | Défaut injecté localement |
| Silence bilatéral, mêmes connexions | 3 009 ms | 706 ms | Aucun octet utile pendant le silence établi |
| Coupure dans un sens | 8 009 ms | 1 331 ms | Flux B→A bloqué dans le banc |
| Silence prolongé | 120 012 ms | 1 198 ms | Reprise par état complet pour chaque maison |

Ces temps sont des observations de campagne, pas des engagements de RTO. Le reçu annonce 67 tests Rust, dont des tests de broker réutilisés. Le runner exécuté et le runner courant ont deux empreintes distinctes : le second ajoute un refus de reçu natif absent, contrôlé séparément.

- [Protocole exécuté](../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local-protocole.md).
- [Reçu et empreintes](../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local-preuves.json).
- [Résultats bruts](../preuves/documents/proposition/analyse/v6/ha-multimaison-pont-local.json).
- [Runner effectivement utilisé](../preuves/documents/proposition/analyse/v6/bancs/pont-local-runner-execute.py).
- [Runner maintenu](../../../tests/experiments/ha-multihome-poc/run-link-faults.py).

## La tentative WAN reste non qualifiée

Le reçu WAN porte `BLOCKED_NOT_PROVEN`. Le runtime distant n’a pas été démarré, la campagne d’injection n’a pas été exécutée et aucune liaison directe de référence n’a été établie. Les tests natifs et le smoke local ne changent pas ce statut.

Le [reçu WAN](../preuves/documents/proposition/analyse/v6/ha-multimaison-wan-preuves.json) conserve les obstacles de transfert et de liaison. Les essais locaux précédents restent identifiés comme locaux. La V3 ne transforme pas un abandon de qualification WAN en réussite implicite.

## Autres limites

Les reçus du POC sont bornés à 256 par session ; un refus de saturation n’est pas une preuve d’exploitation continue au-delà de cette capacité. Les témoins de banc et la simulation d’effets ne qualifient pas les mécanismes de quorum, les radios ou les fournisseurs cloud en production.
