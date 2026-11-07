# Documentation V3

- Lire `MAINTENANCE.md` avant de modifier cette édition. Modifier les Markdown courants puis construire et vérifier avec `python3 docs/v3/valider.py` depuis la racine (dépendances : `docs/v3/requirements.txt`).
- Le HTML est généré. `preuves/` et ses snapshots sont figés : ajouter un constat daté dans un chapitre, sans réécrire une preuve.
- Les anciens chemins peuvent être résolus via `scripts/layout/moves.json` ; l'inventaire des liens restant à adapter est `scripts/layout/documentation-links.json`.
- Séparer décision, réalisation et portée des preuves. Vérifier dans l'assemblage du serveur qu'une fonctionnalité est raccordée avant de la présenter comme livrée.
