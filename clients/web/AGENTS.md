# Modifier le tableau de bord

- Svelte 5 + Vite, JavaScript ; reprendre les conventions du composant voisin. Le client utilise l'API du serveur ; la garde et les droits restent côté serveur.
- Traductions : `src/lib/i18n.svelte.js`, catalogues partagés dans `shared/locales/fr/` et `shared/locales/en/` à la racine. Contrat : `docs/v3/reference/traduction.md`.
- La langue arrive avec la session : appeler `t()` dans le balisage, une fonction ou `$derived`, jamais dans une constante de module. Formater nombres et dates avec `locale()`.
- Depuis la racine : `npm --prefix clients/web test`, `npm --prefix clients/web run build`, puis `node scripts/i18n-check.mjs`. Si la logique solaire change, ajouter `node clients/web/scripts/solar-sim.check.mjs`.
- `dist/` est généré et embarqué par `moli-api` : modifier `src/`, pas le bundle. `MOLI_URL` dans Vite cible un vrai Hub ; ses écritures ont des effets réels.
