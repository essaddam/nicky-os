# Vérification de la documentation V3

La V3 consolide des résultats existants ; sa construction ne les rejoue pas. Les contrôles spécifiques portent sur les documents, les références et le rendu. Le [rapport machine](verification-resultats.json) conserve l’heure réelle, les nombres de fichiers vérifiés et les erreurs éventuelles.

## Contrôles structurels

- Correspondance de chaque fichier du corpus avec une reprise et, lorsque pertinent, un chapitre de référence.
- Concordance SHA-256 de chaque original avec son entrée dans `preuves/sources-originales.zip`.
- Intégrité des pièces reprises et des snapshots de code, avec distinction des MD/HTML dont seuls les liens ont été réorientés.
- Existence des cibles locales, ancres HTML, ressources et pages MD/HTML correspondantes.
- Aucun lien de lecture V3 ne dépend des anciens dossiers de documentation ; les références au code restent dans le dépôt.
- Construction sans lecture de l’ancien arbre et conservation des sources originales.
- Conservation des identifiants d’idées et des repères de preuves, sans renumérotation des campagnes.

## Références historiques absentes

Certains documents anciens citaient des ressources déjà absentes. Ces liens ne sont pas inventés : leur libellé reste accompagné d’une indication d’indisponibilité et ils sont recensés dans [le registre des liens historiques](migration-docs/liens-historiques-non-resolus.json). Ils ne valent pas preuve accessible.

Après la restructuration du dépôt, certaines URL contenues dans les pièces figées sous `preuves/documents/` désignent encore l’ancien emplacement du code. Elles ne sont pas réécrites : le rapport machine les comptabilise comme références historiques et indique, lorsqu’elle existe, la destination obtenue avec le préfixe le plus long de `scripts/layout/moves.json`. Leur présence ne rend pas ces liens historiques cliquables ; les liens des chapitres courants sont contrôlés séparément et doivent fonctionner.

## Rendu

La lecture HTML possède un sommaire, des liens vers le Markdown, une recherche locale, des liens directs aux sections et un style d’impression. La recherche charge son index par script local pour fonctionner aussi sans serveur. Les tableaux restent défilables sur téléphone. Le rapport machine établit les contrôles statiques ; les contrôles de navigateur, lorsqu’ils sont effectivement exécutés, sont consignés dans [le reçu navigateur](verification-navigateur.json).

Un contrôle de syntaxe ou de liens n’est pas présenté comme une capture ou un test de navigateur. La conservation d’une preuve historique n’équivaut pas à la répétition de sa campagne.

## Résultats de l’édition du 28 octobre 2026

La construction avec `--sans-anciennes-docs` s’exécute avec une garde qui refuse l’ouverture de tout ancien fichier sous `docs/`. Elle passe depuis le corpus V3 figé. Le contrôle couvre 335 originaux conservés, 47 contrats repris, 224 repères d’idées et 263 instantanés de sources et de code. Les numéros exacts des liens et ancres sont dans le rapport machine ; ils incluent les ancres de lignes des vues de code.

Le contrôle de navigateur a été exécuté dans Ego Lite, en lecture locale `file://`, à 1440 × 1000 et 390 × 844. Il exerce l’ouverture, la recherche avec et sans accents, les résultats, les liens directs, les vues de code avec ligne, le sommaire mobile, l’accès aux preuves, les tableaux API, le Markdown et l’impression. Les ressources observées sur les pages d’accueil sont locales. Il ne constitue pas un audit exhaustif d’accessibilité de chaque page.

- [Accueil sur ordinateur](preuves/rendu/accueil-bureau.png).
- [Accueil sur mobile](preuves/rendu/accueil-mobile.png).
- [Contrat API sur mobile](preuves/rendu/api-mobile.png).
- [Code du contrôle navigateur](verifier-navigateur.mjs).

Les syntaxes Python et JavaScript ainsi que le contrôle générique anti-fuite du dépôt ont été vérifiés. Aucune liste noire privée n’était disponible. Les doublons d’identifiants provenant d’une pièce HTML historique sont signalés séparément ; ils ne sont pas attribués aux nouveaux chapitres.

## Mise à jour des chemins après restructuration

La structure courante est vérifiée par `python3 scripts/check-layout.py` : 60 packages, 13 bancs Cargo, 45 plugins et les empreintes de 531 preuves historiques. Le contrôle des pages V3 distingue les liens courants, qui doivent tous résoudre, des liens historiques conservés dans les pièces figées. Les nombres et avertissements effectifs figurent dans le rapport machine.

La validation de la restructuration rapportée par son auteur comprend le formatage, Clippy strict, la suite Rust native avec quatre cas loopback Linux différés, les contrôles web et mobile, 13 bancs Cargo, 9 bancs Rust autonomes, les tests de prototypes et du compagnon HA. Ces résultats sont distincts de la présente vérification documentaire ; l’image Docker et les quatre cas Linux n’ont pas été exécutés en l’absence de Docker.

Le reçu navigateur initial conserve l’empreinte de la page avant cette mise à jour. Le [nouveau contrôle navigateur](verification-restructure-navigateur.json) et ses captures sont séparés des pièces figées sous `preuves/`.
