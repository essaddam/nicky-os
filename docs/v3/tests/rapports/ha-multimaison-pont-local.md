# Rapport : ha multimaison pont local

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

## Périmètre demandé et exécuté

Le propriétaire a précisé : faire tomber le pont entre deux instances sur le Mac. Chaque processus Rust possède son courtier MQTT, le primaire de sa maison et une copie passive de l’autre. Chaque primaire produit ses changements toutes les2s et renouvelle son bail toutes les200ms. Le contrôleur Python déclenche les défauts et lit les statuts ; il ne produit aucun changement d’état pour les maisons.

| Instance | Maison A | Maison B |
| --- | --- | --- |
| A | Active | Passive |
| B | Passive | Active |

Les ports sont distincts et toutes les adresses sont loopback. Les entrées sont les deux structures HA exportées, anonymisées puis projetées par le pont existant. Les changements pendant le test sont synthétiques ; aucun connecteur vers les appareils réels n’est chargé.

| Jeu initial | Appareils projetés | Points | État initial |
| --- | --- | --- | --- |
| house-a | 289 | 1606 | 2,00 Mio |
| house-b | 200 | 1463 | 1,84 Mio |

La campagne vise une perte de pont locale. Elle ne revendique pas une panne du Mac entier, un déploiement dans deux maisons, un consensus distribué ou une reprise de radios et de secrets.

## Résultats des quatre pannes

| Défaut | Résultat | Durée mesurée | Rangs gagnés A / B | Convergence après rétablissement | Reprise observée |
| --- | --- | --- | --- | --- | --- |
| Fermeture TCP des deux ponts | PASS | 8,051 s | 4 / 4 | 1,393 s | Deltas |
| Silence bref, mêmes connexions | PASS | 3,009 s | 2 / 2 | 0,706 s | Deltas |
| Arrêt du seul flux B→A | PASS | 8,009 s | 4 / 4 | 1,331 s | Deltas |
| Silence prolongé des deux ponts | PASS | 120,012 s | 60 / 60 | 1,198 s | 2 instantanés |

La durée mesurée inclut les contrôles de mise en défaut et de rétablissement ; chaque entrée interrompue a été maintenue en défaut au moins pendant la durée visée. Le compteur d’octets transmis reste constant après stabilisation sur les entrées interrompues. Les copies visées gardent leur rang et leur empreinte ; les deux primaires continuent et leurs effets factices sont admis. Les baux restent valides, les rôles restent actifs chez soi et passifs pour l’autre, à l’époque1.

Le silence de3s reprend les mêmes connexions : compteurs d’acceptation, générations et connexions RPC inchangés. Le cas B→A laisse progresser la copie de A chez B. Après120s, chaque primaire a gagné60rangs et60effets factices ; les deux copies ont repris chacune par un instantané.

La convergence est contrôlée sans gel : source avant lecture, copie distante, source après lecture doivent présenter le même rang et le même SHA-256. Le retour des deux maisons est vérifié sous une échéance de30s. Ces temps sont des mesures loopback en debug, pas des RTO entre deux sites.

## Mémoire et CPU mesurés

| Processus | Allocations vivantes après reprise longue | Pic d’allocations | RSS après reprise longue | Maximum RSS échantillonné | CPU moyen, un cœur | Fenêtre CPU |
| --- | --- | --- | --- | --- | --- | --- |
| Instance A | 14,69 Mio | 51,47 Mio | 63,42 Mio | 65,94 Mio | 9,68 % | 145,06 s |
| Instance B | 14,69 Mio | 51,64 Mio | 66,22 Mio | 66,22 Mio | 9,26 % | 144,85 s |
| Contrôleur Python | — | — | — | 105,56 Mio | 0,61 % | 146,82 s |

Les deux processus incluent chacun deux documents de maison, leur courtier, le primaire, le passif et les tâches de réplication. RSS et CPU sont relevés par PID avec `ps` sur macOS, toutes les2s et aux fins de cas. Les allocations proviennent de l’allocateur instrumenté. Le contrôleur Python est mesuré séparément et inclut la préparation des jeux d’entrée.

Les allocations vivantes ne s’ajoutent pas au RSS. Les maximums sont échantillonnés ; une somme de RSS ne mesure pas des pages physiques uniques. Le pic d’initialisation et de reconstruction des documents JSON diffère du volume encore alloué après reprise. Ce banc ne remplace pas un snapshot de tas pour attribuer chaque page, ni une mesure du cœur compact en release.

À chaque contrôle, la file reste sous256deltas/1Mio et les connexions de pair sous16. La suspension n’ajoute aucun tampon applicatif. Les files MQTT, les instantanés en construction et les buffers du noyau conservent leur propre coût. Le tampon stdin initial est libéré après son décodage dans le mode site.

## Preuves, reproduction et limites

**67tests Rust, formatage et Clippy stricts réussis.** La campagne utilise le binaire correspondant au reçu natif et aux empreintes de sources vérifiées. Les résultats bruts conservent les statuts avant, pendant et après chaque défaut, les compteurs de connexions, les reprises, les empreintes et les échantillons de processus. Le script exécuté est archivé à son empreinte exacte dans [les sources de preuve du banc](../../preuves/documents/proposition/analyse/v6/bancs/pont-local-runner-execute.py).

```text
python3 tests/experiments/ha-multihome-poc/run-link-faults.py
```

La variante `--skip-check` réutilise un reçu natif vérifié. Les variantes `--fixture` et `--quick` servent aux diagnostics et ne qualifient pas la campagne complète de120s sur les deux exports.

Les faux workflows prouvent l’admission déterministe des effets, pas une livraison à un appareil. L’égalité finale prouve la convergence de l’état, pas la livraison de chaque état intermédiaire. Aucune promotion étrangère n’est exécutée par ce mode. La durée de vie est bornée pour rester sous le plafond de256reçus, sans les effacer. Le service interactif1416 peut atteindre ce plafond après une session prolongée ; ce constat antérieur reste documenté.

Les deux instances temporaires ont accepté l’arrêt HTTP puis ont été récoltées avec un code0, sans terminaison forcée. Les services1414 et1416 sont restés en place. Zéro commande physique, aucune modification VPN ou HA. La tentative interhôtes antérieure reste un [constat séparé et historique](../../preuves/documents/proposition/analyse/v6/ha-multimaison-wan.html) ; elle n’est pas un prérequis à cette simulation locale.
