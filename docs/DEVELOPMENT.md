# Développer avec un agent

Les règles communes sont dans [AGENTS.md](../AGENTS.md) ; la carte physique est
[STRUCTURE.md](../STRUCTURE.md). Cette page se lit à la demande.

## Préalable au lancement du backlog refondu

Avant le premier lot, la restructuration et sa documentation doivent être
relues et enregistrées sur `main` par leurs auteurs, dans le respect des
autorisations de commit. Vérifier que les chemins cités par les tickets sont
suivis par Git dans cette référence et relever son commit. Tant que cette base
n'est pas disponible, ne démarrer aucun lot produit ni incorporer le travail
des autres dans un commit de ticket. Ce préalable ne vaut pas autorisation
de commit ou de push ; les modifications partagées sont conservées.

## Partir du comportement attendu

Donner un résultat observable, un exemple d'entrée/sortie et les limites du lot.
Un lot doit pouvoir être vérifié sans implémenter une autre fonctionnalité.
Exemple de demande réutilisable :

> Corrige [comportement] dans [composant]. Avec [entrée], on observe [résultat
> actuel] ; on attend [résultat voulu]. Lis les consignes communes et locales,
> reproduis avec une fixture ou un test simulé, puis applique la correction.
> Termine avec les fichiers changés, les contrôles exécutés et leurs limites.

Pour explorer sans coder :

> Retrouve où [comportement] est décidé. Donne le point d'entrée, le contrat,
> les tests existants et le plus petit changement envisageable. N'édite rien.

## Retrouver le code

| Tâche | Commencer par | Contrat à ouvrir |
| --- | --- | --- |
| Modèle, garde, commandes | `engine/moli-core`, `engine/moli-runtime` | [Cœur](v3/reference/coeur.md), [ordres et droits](v3/architecture/ordres-droits.md) |
| Routes, sessions, MCP, SSE | `modules/api/moli-api` | [API](v3/reference/api.md) |
| Démarrage et raccordement | `apps/server/moli-os` | [Architecture raccordée](v3/architecture/existant.md) |
| Appareil ou protocole | `plugins/<id>`, son manifeste et ses sources | [Pilotes](v3/reference/pilotes.md), [profils](v3/reference/profils.md) |
| Historique ou énergie | `modules/history`, `modules/energy` | [Historique et énergie](v3/reference/historique-energie.md) |
| Tableau de bord | `clients/web/src` | [Traduction](v3/reference/traduction.md) |
| Mobile | `clients/shared/mobile` ; lanceurs `clients/mobile/` | [Carte des clients](../clients/README.md) |
| Prototype ou mesure | README du banc sous `tests/` | [Tests](../tests/README.md) |

Lire le contrat du sujet, pas tous les contrats. Les sources assemblées et le
manifeste courant permettent de distinguer produit et prototype. Les chemins
historiques se retrouvent dans [moves.json](../scripts/layout/moves.json) ; ne
pas créer un deuxième composant pour compenser un chemin périmé.

Chercher dans un sous-arbre avant d'élargir :

```sh
rg -n 'CommandRequest|abandoned' engine plugins/tuya
rg --files modules/api/moli-api clients/web/src
# Archives exclues par .rgignore : recherche historique explicite.
rg --no-ignore -n 'CommandRequest' docs/old
```

`.rgignore` filtre les recherches courantes, sans modifier l'index Git ni le
contrôle anti-fuite. Les archives, preuves et HTML restent consultables.
Les dépendances et caches de tous les clients et bancs sont ignorés par Git.

## Itérer puis valider

Toutes les commandes ci-dessous partent de la racine. Les commandes Cargo
s'exécutent dans l'image de développement ; Windows possède déjà
`scripts/dev.ps1`. Pour préparer l'image sous Linux/macOS :

```sh
docker build -f deploy/docker/dev.Dockerfile -t moli-os-dev .
```

Pour un environnement local déjà configuré, vérifier la version réelle de Rust
et ses composants. Le `rust-version` du manifeste est un minimum déclaré,
pas la preuve que cette version passe actuellement. Le contrôle Linux reste
la référence ; certains tests `moli-profile` utilisent des alias de boucle
locale `127.0.0.x` et ne passent pas sous macOS.

| Changement | Pendant l'itération | Avant livraison |
| --- | --- | --- |
| Rust d'un composant | `cargo test --locked -p <nom-Cargo> <filtre>` | `sh scripts/check.sh` sous Linux |
| Plugin déclaratif ou fixtures | `cargo run -q --locked -p moli-os -- catalogue check plugins` | `sh scripts/check.sh` |
| Web | `npm --prefix clients/web test` | Build web et contrôle i18n ci-dessous ; garde-fou Rust si le serveur change |
| Mobile | `npm --prefix clients/shared/mobile run typecheck` | Vérification sur la plateforme concernée, selon le changement |
| Banc autonome | Commande du README, `--manifest-path` explicite | Preuve du banc et garde-fou si du code partagé change |
| Organisation du dépôt | `python3 scripts/check-layout.py` | [Contrôles de structure](../STRUCTURE.md) |
| Documentation V3 | [Maintenance](v3/MAINTENANCE.md) | `python3 docs/v3/valider.py` |

```sh
# Dépendances web après clonage ou modification du verrou npm.
npm --prefix clients/web ci
npm --prefix clients/web run build
node scripts/i18n-check.mjs
# Si la simulation solaire change :
node clients/web/scripts/solar-sim.check.mjs
```

Le garde-fou `scripts/check.sh` reste obligatoire avant chaque commit. Un test
ciblé accélère l'itération sans le remplacer. Ne pas lancer le garde-fou complet
après chaque petite édition, ni reconstruire une image release sans nécessité.
Un ciblage Cargo peut changer l'unification des features : pour rejouer un test
du garde-fou dans le même périmètre, utiliser
`cargo test --workspace --locked <nom_du_test>`.

Dans un checkout partagé, convenir d'un créneau avant un contrôle lourd et
travailler sur `main`, sans worktree ni branche de ticket. Sérialiser les
éditions d'un même composant et les contrôles complets. La relecture porte sur
le diff et les preuves du lot, sans inclure les changements des autres auteurs.
Conserver les journaux
hors des sources. Les contrôles réussis, échoués et non exécutés restent
distincts dans le compte rendu ; une simulation ne qualifie pas un appareil.

Le ticket courant contient le périmètre restant, les critères d'acceptation,
les dépendances et un relecteur distinct de l'auteur. Réécrire sa description
quand le périmètre change ; réserver les commentaires aux preuves et échanges
ponctuels. Les scénarios exigeant un choix d'architecture attendent dans
[À trancher, avec propositions](v3/decisions/a-trancher.md) : leur présence dans
une vidéo ou un prototype ne vaut pas validation d'implémentation.

## Campagne #148 — démarrage complet

Depuis la racine, dans l'image de développement :

```sh
sh scripts/check-v7-startup.sh
```

Cette campagne exécute explicitement le test
`v7_full_demo_configuration_publishes_every_native_state_in_three_topologies`,
ignoré par la sélection ordinaire. Le script construit les trois paquets avec
le verrou Cargo, utilise leurs exécutables depuis le chemin absolu de
`${CARGO_TARGET_DIR:-target}/debug`, puis vérifie que la sélection exacte des
tests ignorés contient exactement ce test. Une sélection vide, un renommage ou
un échec de compilation échoue ; le code du test exécuté est propagé.

Le démarrage d'une maison complète reste **non qualifié**, suivi dans #148.
Le corps du test, ses fixtures, ses aides et ses délais sont conservés. Son
absence de la sélection ordinaire ne transforme pas son dernier échec en
réussite et ne qualifie pas le socle. Voir le
[rapport du 16 novembre 2026](reports/2026-11-16-preuves-facade-v7.md).
Le garde-fou `sh scripts/check.sh` reste obligatoire avant chaque commit ;
cette campagne explicite le complète pour la qualification du démarrage.

## Installation et pilotage

Installer chez quelqu'un suit la compétence
[installer-moli](../.claude/skills/installer-moli/SKILL.md), distincte du
développement. Les [opérations](v3/exploitation/operations.md) décrivent
construction, sauvegarde et retour arrière. Pour piloter une instance :
MCP à `http://<hôte>:8790/mcp`, REST/SSE à `http://<hôte>:8790/api/…`, avec
les droits et la garde décrits dans la [référence API](v3/reference/api.md).
