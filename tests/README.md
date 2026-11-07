# Tests, bancs et preuves

| Dossier | Usage |
| --- | --- |
| `integration/` | Scénarios entre composants : archive, contrats de chauffage, confidentialité Z2M |
| `benchmarks/` | Bancs de mémoire, moteur, délais, stockage et réplication |
| `experiments/` | Prototypes autonomes MQTT, hôtes modulaires, musique et multi-maisons |
| `support/` | Reproductibilité et inventaire des empreintes historiques |
| `results/` | Rapports et nouvelles sorties explicitement datées |

Les tests d’un seul composant restent avec lui, dans ses sources ou son `tests/`.
Les fixtures spécifiques restent dans le plugin. Les dossiers `e2e/` et
`fixtures/` communs seront créés lorsqu’un scénario ou une donnée partagée le
nécessitera.

## Exécuter

Depuis la racine :

```sh
sh scripts/check.sh
npm --prefix clients/web test
node scripts/i18n-check.mjs
python3 scripts/check-layout.py
```

Les 13 workspaces Rust autonomes ne sont pas inclus dans `cargo test --workspace`.
Chacun garde son manifeste, par exemple :

```sh
cargo test --manifest-path tests/benchmarks/memoire-banc/Cargo.toml
cargo test --manifest-path tests/experiments/module-host-poc/Cargo.toml
```

Lire le README du banc avant son lancement. Les tests de compilation et les tests
unitaires simulés ne valent pas qualification d’un appareil ou d’une machine
distante. Les scripts qui sollicitent une maison restent soumis à ses règles.

## Préserver les preuves

Les anciens sous-arbres `sorties/` restent avec leur banc, sans changement de leurs
octets. Le [manifeste d’empreintes](support/historical-files.json) permet de le
vérifier. Les chemins stockés dans une ancienne preuve décrivent l’ancienne
arborescence ; la [table de déplacements](../scripts/layout/moves.json) permet de
les retrouver. Une comparaison avec les sources actuelles peut légitimement
signaler que le code a changé : ne jamais actualiser une empreinte pour masquer
ce constat.

Les rapports conservés dans `docs/` restent en place. Les nouveaux résultats de
validation sont distincts de ces campagnes historiques.
