# Tests, résultats et codes de preuve

Un résultat est lié à une version, un environnement, une entrée et une assertion. La V3 conserve les reçus et les codes existants ; elle n’additionne pas leurs nombres de tests pour annoncer autant de contrats distincts. Les mêmes tests peuvent être compilés dans plusieurs binaires ou rejoués dans plusieurs campagnes.

## Registre de qualification

| Campagne | Résultat consigné | Limite à conserver | Accès |
| --- | --- | --- | --- |
| Mémoire v2, 23 octobre | 29 tests et 17 mutations détectées dans le banc cité | Moteur de référence autonome ; tailles et temps liés à sa cible | [Contrat](../architecture/memoire-temps.md), [code](../../../tests/benchmarks/memoire-banc/README.md) |
| Ordres et droits v3, 24 octobre | 85 tests, 104 fautes injectées détectées dans la campagne publiée | Droits simulés ; pas une preuve de vrai PIN, voix ou ACL de production | [Contrat](../architecture/ordres-droits.md), [code](../../../tests/benchmarks/ordres-banc/README.md) |
| Dossier MQTT V6, 27 octobre | Registre P01… : distinguer contrôles rejoués et succès historiques consignés | Pas de somme de contrats uniques ; pas de qualification physique | [Registre d’origine](../preuves/documents/proposition/analyse/v6/preuves.json) |
| Charge vingt maisons | Mesures release, cas de charge et échecs conservés | Vérifier la parité réelle des workflows et les refus dans chaque cas | [Charge](rapports/charge.md), [résultats](../preuves/documents/proposition/analyse/v6/charge-resultats.json) |
| Instantanés mémoire sous budget surveillé | Captures et attribution disponibles | RSS échantillonné, pas cgroup strict ; fichiers bruts privés absents du dépôt | [Analyse](rapports/memoire-1g.md), [reçu](../preuves/documents/proposition/analyse/v6/heap-snapshot-recu.json) |
| Modules Rust | Comparaison fusionné / groupes / isolé et sortie audio muette | Commandes simulées, coûts par processus | [Rapport](rapports/modules.md), [preuves](../preuves/documents/proposition/analyse/v6/modules-preuves.json) |
| HA multi-maisons | Campagnes de processus et de réseau local | Ni consensus ni panne WAN de production qualifiés | [Continuité](continuite.md) |
| Pont HA↔Moli, 28 octobre | 487 tests Rust, 22 Python purs, 5 contrats avec HA 2026.10.4 | API Overkiz simulée ; IO MQTT doublées pour les tests du framework HA | [Pont](rapports/pont-ha-moli.md), [reçu](../preuves/documents/proposition/analyse/v6/pont-ha-moli-preuves.json) |
| Vérifications avant commit `46465bf` | 1 652 tests natifs, 175 tests MQTT ; format, Clippy, catalogue, build web et traductions réussis | Quatre cas réseau Linux différés ; script standard natif échoue sur ces quatre cas. Journaux locaux hors corpus initial | [Périmètre](reproduction.md) |

## Retrouver une preuve

Le [registre détaillé](registre.md) indexe les reçus et leurs identifiants, dont les codes `P01` et suivants de la V6. Les identifiants sont qualifiés par leur fichier de campagne : deux fichiers peuvent utiliser le même code sans désigner le même essai.

Les [codes de banc et de test](reproduction.md) conduisent aux scripts, fixtures et scénarios reproductibles déjà fournis. Les citations des chapitres pointent aussi vers des instantanés de code avec numéros de ligne et empreintes. Un numéro ancien reste un repère historique si le fichier a évolué.

## Niveaux de preuve

1. **Lecture** : une propriété est localisée dans le code ou le contrat.
2. **Test pur** : une assertion est exercée sur des données synthétiques.
3. **Intégration locale** : vrais objets ou transports locaux, avec les doublures précisées.
4. **Processus et défauts locaux** : arrêt, coupure, silence ou reprise injectés dans un banc.
5. **Observation passive** : trafic ou état réel lu, sans commande ; la fraîcheur physique n’est pas acquise par une reprise retained.
6. **Qualification terrain** : scénario réellement exécuté sur l’installation ou le matériel indiqué, avec état initial/final et restrictions.

La V3 ne fait monter aucune campagne d’un niveau par reformulation. Les contrôles documentaires sont séparés dans [VERIFICATION.md](../VERIFICATION.md).
