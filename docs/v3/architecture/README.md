# Architecture : de l’existant à la cible

Commencer par [l’existant](existant.md), puis lire le contrat du domaine étudié. Les pages de cible détaillent le comportement attendu, y compris ce qui n’est encore présent que dans un banc.

| Contrat | Contenu |
| --- | --- |
| [MQTT et modules](mqtt-modules.md) | Courtier embarqué, sens lecture/action, frontières et isolement |
| [Mémoire et temps](memoire-temps.md) | Références compactes, valeurs, attentes, calendrier et deux horloges |
| [Ordres et droits](ordres-droits.md) | Demandes, reçus, identités, approbations et mandats |
| [Stockage et archive](stockage-archive.md) | Présent, historique récent, export durable et Parquet |
| [Réplication](replication.md) | Actif, secours, rangs, tampons, instantanés et reprise |
| [Reprise](reprise.md) | Continuité du processus, relais et limites de redémarrage |
| [Cycle des équipements](cycle-equipements.md) | Retrait, générations et remplacement sans réécrire l’histoire |
| [Démarches](demarches.md) | Contrats de produits, progression, attentes et décisions |
| [Modes](modes.md) | Profils, transitions et pile de raisons |
| [Déclencheurs](declencheurs.md) | Entrées techniques et interprétation par le moteur |
| [Monitoring](monitoring.md) | Santé des équipements, processus, modules et budgets |
| [Énumérations](enumerations.md) | Catalogue, codes et conversion API↔MQTT |
| [Pont HA](contrat-pont-ha.md) | Contrat de migration progressive et autorité d’écriture |

## Frontières communes

```text
Appareil → module → observation → Hub → valeur officielle → consommateurs
                                         ↑
Personne / automatisme → demande → droits et garde → pilote → issue

Historique : opérations durables → export → archive
Continuité : sorties critiques de l’actif → pont → copie de secours
```

Le transport, l’autorisation, la confirmation physique et la conservation durable ont chacun leur propre contrat. Un acquittement ne promet que ce que son support survivant et son niveau d’observation permettent d’affirmer.

Les évolutions entre versions et les alternatives écartées se lisent dans le [registre des décisions](../decisions/README.md), plutôt que comme plusieurs architectures simultanément applicables.
