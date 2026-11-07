# Déploiement Compose

Le point d’entrée reste [`compose.yaml`](../../compose.yaml) à la racine.
Cela conserve le nom du projet Compose et les volumes des installations existantes.
Les définitions de construction des images sont dans [`../docker/`](../docker/).

Déplacer ce point d’entrée sans conserver le nom du projet pourrait sélectionner
un autre volume d’archive ou entrer en conflit avec le conteneur existant.
