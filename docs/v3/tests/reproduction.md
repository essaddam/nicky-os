# Codes de preuve et reproduction

Les commandes ci-dessous décrivent les bancs existants. Elles ne sont pas lancées par la construction de la V3. Lire les options, prérequis et limites dans leur README avant exécution. Les essais impliquant une installation réelle exigent les restrictions habituelles de la maison et une cible neutre.

## Bancs de conception conservés

| Banc | Code et protocole | Sujet |
| --- | --- | --- |
| Mémoire et temps | [tests/benchmarks/memoire-banc](../../../tests/benchmarks/memoire-banc/README.md) | Valeurs compactes, scénarios, calendrier, attentes et mutations |
| Haute disponibilité | [tests/benchmarks/haute-dispo-banc](../../../tests/benchmarks/haute-dispo-banc/README.md) | Deux courtiers, rangs, coupures, suffixe et instantané |
| Ordres et droits | [tests/benchmarks/ordres-banc](../../../tests/benchmarks/ordres-banc/README.md) | Admission, reçus, groupes, mandats et fautes injectées |
| Nettoyage | [tests/benchmarks/nettoyage-banc](../../../tests/benchmarks/nettoyage-banc/README.md) | Retraits, générations, succession et copies |
| Catalogue | [tests/benchmarks/catalogue-banc](../../../tests/benchmarks/catalogue-banc/README.md) | Appareils, canaux, valeurs, actions et représentation compacte |
| Alias | [tests/benchmarks/alias-banc](../../../tests/benchmarks/alias-banc/README.md) | Partage de valeurs et réutilisation de références |
| Orientations mémoire | [tests/benchmarks/memoire-orientations-banc](../../../tests/benchmarks/memoire-orientations-banc/README.md) | Indirection, index et invalidation |
| Organisation | [tests/benchmarks/organisation-banc](../../../tests/benchmarks/organisation-banc/README.md) | Mise en forme des tables et des chemins de lecture |
| Canonicalisation MQTT | [tests/benchmarks/mqtt-canonicalisation-banc](../../../tests/benchmarks/mqtt-canonicalisation-banc/README.md) | Conversion, catalogue et états |
| Structure V6 | [tests/benchmarks/memoire-structure-v6](../../../tests/benchmarks/memoire-structure-v6/README.md) | Modèles de données, campagnes et sources figées |
| Moteur intégré | [tests/benchmarks/moteur-integre-banc](../../../tests/benchmarks/moteur-integre-banc/README.md) | Interactions des choix de mémoire et de moteur |
| Suite moteur | [tests/benchmarks/moteur-suite-banc](../../../tests/benchmarks/moteur-suite-banc/README.md) | Reproductions, sources et résultats de campagne |
| Fenêtres temporelles | [tests/benchmarks/fenetres-temporelles-banc](../../../tests/benchmarks/fenetres-temporelles-banc/README.md) | Expiration, calculs et dépendance au temps |
| Transformations | [tests/benchmarks/transformations-banc](../../../tests/benchmarks/transformations-banc/README.md) | Transformations et index de lecture |

Les campagnes figées du 25 octobre sont indexées dans le [registre de campagnes](../preuves/documents/proposition/analyse/orientations-v4/campagnes.json). Leur fixture synthétique est conservée dans [tests/support/bancs-reproductibilite](../../../tests/support/bancs-reproductibilite/README.md). Les empreintes permettent de retrouver les octets mesurés ; un fichier courant peut avoir évolué depuis.

## POC et intégrations

| Preuve | Entrée de code | Restriction |
| --- | --- | --- |
| Charge et snapshots | [run-load.py](../../../tests/experiments/mqtt-live-probe/run-load.py), [snapshot-load.py](../../../tests/experiments/mqtt-live-probe/snapshot-load.py) | Lire les paramètres ; aucun benchmark n’est assimilé à une installation réelle |
| MQTT et interface | [Cargo.toml](../../../tests/experiments/mqtt-live-probe/Cargo.toml), [contrats web](../../../tests/experiments/mqtt-live-probe/web-runtime/poc-controls.test.mjs) | Dépendances et fixtures propres au POC |
| Modules Rust | [run-poc.py](../../../tests/experiments/module-host-poc/run-poc.py) | Sorties simulées et audio muet selon scénario |
| HA multi-maisons | [run-poc.py](../../../tests/experiments/ha-multihome-poc/run-poc.py), [défauts du pont](../../../tests/experiments/ha-multihome-poc/run-link-faults.py) | Local par défaut ; ne pas lancer les options réseau réel sans leur contexte |
| Pont HA et migration | [check-moli-bridge.py](../../../plugins/home-assistant/tools/check-moli-bridge.py) | Environnement HA isolé et broker synthétique |
| Commandes HA→Hub→Overkiz | [bridge_tests.rs](../../../plugins/overkiz/src/bridge_tests.rs) | Vrai MQTT local, API de box simulée |
| API et sessions | [tests HTTP](../../../modules/api/moli-api/tests/http.rs) | Assertions de route et d’autorisation |
| Autorité d’écriture | [write_authority.rs](../../../engine/moli-runtime/src/write_authority.rs), [tests du Hub](../../../engine/moli-runtime/src/hub.rs) | Générations, fermeture et permis vivants |

## Contrôles du dépôt

```sh
sh scripts/check.sh
cd clients/web && npm run build && cd ..
node scripts/i18n-check.mjs
```

La référence d’exécution de `check.sh` est l’environnement de développement Linux du projet. Avant le commit `46465bf`, les composants du contrôle ont passé nativement sous Rust 1.99.1 ; la suite de 1 652 tests excluait uniquement les quatre cas `moli-profile` liant des adresses loopback propres à Linux. L’exécution native intégrale du script a confirmé ces quatre échecs ; elle n’est pas annoncée verte.

La suite MQTT autonome a compté 175 réussites et son test d’allocation ignoré par défaut a été exécuté séparément avec succès. Les contrôles web, traductions et fuites sont distincts. Ces résultats sont un compte rendu de session ; leurs journaux temporaires ne sont pas transformés en pièces historiques déjà présentes dans le corpus.

## Contrôles de cette documentation

```sh
python3 -m pip install -r docs/v3/requirements.txt
python3 docs/v3/construire.py
python3 docs/v3/verifier.py
```

Cette chaîne ne contacte aucun appareil. La vérification de contenu et de liens est documentée séparément dans [VERIFICATION.md](../VERIFICATION.md).
