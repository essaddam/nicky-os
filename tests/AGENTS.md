# Tests et preuves

- Lire le README du banc visé avant de le lancer : plusieurs workspaces autonomes ne passent pas avec `cargo test --workspace` à la racine. Utiliser leur `--manifest-path` ; certains bancs exigent `--release`.
- Tests propres à un composant : près de ses sources. Scénarios transversaux et prototypes : voir `tests/README.md`.
- `sorties/` et les chemins listés dans `tests/support/historical-files.json` contiennent des preuves datées. Ne pas réécrire leurs octets ni leurs empreintes pour rendre un contrôle vert.
- Placer les nouveaux rapports dans `tests/results/`, avec date, commande, environnement, résultat et limites. Un prototype vert n'atteste pas un raccordement au serveur.
- Ne pas partager un cache de compilation entre deux arbres qui évoluent ; ne jamais effacer le cache d'un autre intervenant.
