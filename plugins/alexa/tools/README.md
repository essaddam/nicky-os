# Anciens journaux de connexion

`repair_journal.py` est une procédure locale explicite, jamais appelée au
démarrage. Les essais utilisent uniquement des données fictives. Le correctif
courant masque les valeurs `sign_in` dans les nouvelles entrées et les vues en
mémoire des anciennes entrées ; il ne réécrit pas les anciens fichiers.

## Diagnostic borné

L’opérateur choisit un dossier précis. Sans option, la procédure lit seulement
`journal.jsonl` et `journal.jsonl.1`, limités chacun à 16 Mio et 100 000 lignes.
Elle refuse les fichiers non réguliers, les liens et le JSON invalide ou à clés
dupliquées, ainsi que les nombres non finis (y compris un exposant débordant
comme `1e400`). Le contrôle s'applique aux deux fichiers avant tout remplacement.
Elle affiche des compteurs et empreintes, aucune valeur.

```sh
python3 plugins/alexa/tools/repair_journal.py /dossier/explicitement/choisi
```

Un dépassement, une syntaxe invalide ou une activité concurrente demande un
examen séparé, pas une augmentation automatique de la limite.

## Application séparément autorisée

Arrêter l’instance et ses écrivains sur décision du propriétaire. Ce drapeau est
une déclaration de l’opérateur, pas une détection d’arrêt :

```sh
python3 plugins/alexa/tools/repair_journal.py /dossier/explicitement/choisi \
  --apply --instance-stopped
```

Les valeurs d’audit et les jetons bruts/décodés des erreurs sont masqués ; les
identifiants, origines et catégories d’issue restent conservés. Les deux fichiers
sont prévalidés. Chaque remplacement emploie un temporaire 0600 synchronisé puis
renommé, sans copie des octets sensibles. Les deux fichiers ne forment pas une
transaction commune : un échec annonce ceux déjà remplacés. Lire ce résultat
avant toute nouvelle action. La copie privée des approbations vivantes reste
en mémoire seulement et disparaît avec elles.

## Sauvegardes et autres copies

L’application est refusée dans un dossier portant `manifest.json` : modifier les
journaux sans actualiser leur contrat invaliderait cette archive. La composition
testée répare une source fictive arrêtée, puis utilise le vrai code de sauvegarde
et de restauration pour produire une nouvelle archive valide.

Les anciennes archives, exports ou conversations ne sont ni parcourus ni purgés.
Le propriétaire doit les inventorier, les protéger ou décider d’un traitement
séparé avant partage. Aucun appel fournisseur ni révocation n’est lancé.

```sh
python3 -m unittest discover -s plugins/alexa/tools -p test_repair_journal.py -v
```

Le test natif de composition avec `backup`/`restore` est ignoré par défaut, car
l’image Linux de développement n’installe pas Python. Il est exécuté explicitement
dans la validation native du lot et ne remplace pas le garde-fou Linux.
