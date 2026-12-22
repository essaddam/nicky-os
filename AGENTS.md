# Moli OS — guide pour agents

Ce fichier est lu par n'importe quel agent (Claude Code, Codex…). Rien ici ne suppose un agent particulier.

## Avant tout

1. Lire `docs/README.md` (index, état, règles), puis `docs/v3/architecture/README.md` et `docs/v3/architecture/existant.md` (les décisions prises, à ne pas rediscuter sans raison nouvelle) et la doc du composant touché (`docs/v3/reference/`).
2. **La maison de l'utilisateur** : si un dossier `../moli-maison/` existe à côté de ce dépôt, lire son `AGENTS.md`. Il décrit l'installation de cette maison (machine, déploiement, règles de la famille). Rien de ce dossier n'entre jamais dans ce dépôt.
3. `git pull --ff-only` avant de commencer.
4. **Installer Moli chez quelqu'un** (pas modifier son code) : suivre `.claude/skills/installer-moli/SKILL.md`, lisible par tout agent.

## Trouver le bon contexte

- `STRUCTURE.md` donne la carte du dépôt ; `scripts/layout/moves.json` résout les anciens chemins encore cités dans les docs. Les noms Cargo n'ont pas changé.
- Lire les `AGENTS.md` du sous-arbre touché (`plugins/`, `clients/web/`, `tests/`, `docs/v3/`), même si l'outil ne les charge pas automatiquement.
- Chercher d'abord dans le composant concerné. `.rgignore` écarte les archives, preuves et HTML générés des recherches courantes ; les ouvrir explicitement si nécessaire.
- Boucle de travail, commandes ciblées et modèles de demande : `docs/DEVELOPMENT.md`, à consulter au besoin.
- Vérifier `git status` et le diff du fichier avant de l'éditer : le checkout peut être partagé. Préserver les travaux en cours ; aucun nettoyage global ni commit des changements d'un autre intervenant.
- Travailler directement sur `main`, sans branche de ticket ni worktree. Un seul auteur modifie un composant à la fois ; faire relire le diff du lot par un autre agent avant clôture du ticket.

## Commandes

Tout tourne en conteneur, aucune toolchain locale requise :

```
.\scripts\dev.ps1 sh scripts/check.sh   # Windows : fmt + clippy pedantic -D warnings + tests + catalogue + fuites, obligatoire avant chaque commit
sh scripts/check.sh                     # Linux, macOS : la même chose, dans l'image deploy/docker/dev.Dockerfile
npm --prefix clients/web test           # si la logique web a changé
npm --prefix clients/web run build      # si l'interface a changé
node scripts/i18n-check.mjs              # depuis la racine : traductions
docker build -f deploy/docker/Dockerfile -t moli-os .               # l'image (Svelte → Rust musl → scratch)
```

La CI de GitHub (`.github/workflows/check.yml`) refait tout cela sur chaque pull request.

Construire, lancer, sauvegarder, revenir en arrière : `docs/v3/exploitation/operations.md`.

## Règles

- **Rust est le langage de base du projet** : écrire en Rust le socle, le serveur, les pilotes et les nouveaux outils backend de diagnostic, de collecte et de qualification, y compris temporaires ou externes. Ne pas introduire Python ou Node pour ces usages.
- Jamais de secret dans un fichier : ils vivent dans le coffre chiffré de Moli (`moli-os secrets set <instance> <nom>`, valeur par un tube, jamais au clavier ni affichée) ; la clé maître arrive par l'environnement. Ne jamais régénérer `MOLI_MASTER_KEY`.
- Jamais de donnée personnelle dans le dépôt : prénoms, domaine, adresses du réseau, adresses MAC, identifiants d'appareils, clés. Dans les tests et les captures d'appareils, des valeurs fictives (`aa:bb:cc:dd:ee:ff`, `192.168.1.x`, `user@example.com`). `scripts/leak-check.sh` le vérifie ; avec un dossier `../moli-maison/`, il applique aussi sa liste noire privée.
- Ce dépôt est public, messages de commit compris : rien qui désigne une maison, une personne ou un lieu.
- L'interface et les messages sont traduits dès l'écriture : chaque texte visible passe par `t('zone.cle')` (web) ou `tr!("zone.cle")` (Rust), dans `shared/locales/fr` **et** `shared/locales/en`. Voir `docs/v3/reference/traduction.md`.
- Jamais de LLM dans le chemin d'exécution des commandes : l'IA crée et explique, le moteur est déterministe.
- La performance est un budget (`docs/v3/tests/budget-performance.md`) : une régression se corrige avant de continuer.
- Une commande sur un appareil physique = effet réel dans une maison habitée. **Jamais les pièces protégées** (on y dort, des enfants parfois). Tester sur une cible neutre et remettre l'état initial.
- Respecter la **garde** : dans une pièce protégée ou aux heures calmes, une commande d'agent devient une demande qu'un humain valide (202) ; un automatisme créé par un agent reste un brouillon jusqu'à la validation d'un humain. Pilotage MCP/REST/SSE : `docs/v3/reference/api.md`.
- Ne rien envoyer à des tiers (messages, mails) sans l'accord du propriétaire.
