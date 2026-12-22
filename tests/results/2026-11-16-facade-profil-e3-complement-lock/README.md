# #174 — Complément E3 : lock effectif du runner

Ce complément fournit les octets manquants du `runner-profile/Cargo.lock`
effectivement présent dans les deux variantes exécutées. Le [rapport E3
initial](../2026-11-16-facade-profil-e3/README.md), ses pièces et son gel v1
restent inchangés. Aucune mesure E3/E1/E2, compilation, résolution Cargo ou
régénération du lock n’a été relancée.

## Octets retrouvés et provenance

Les deux fichiers ont été exportés des chemins existants du volume du banc,
monté en lecture seule. Le transfert a terminé avec code 0, sans erreur ; le
reçu brut, l’archive tar à deux membres et les deux copies distinctes sont dans
le complément scellé privé. Les octets sont identiques : une copie commune est
publiée sous [runner-profile.Cargo.lock](runner-profile.Cargo.lock).

| Variante exécutée | Chemin dans le volume | Taille | SHA-256 |
| --- | --- | ---: | --- |
| Avant | `/evidence/memory-native-e3/before/runner-profile/Cargo.lock` | 57 623 | `d6a28c55c9b48429a428ac00975c972da7d4807cff7d05229d5544f20ca04f42` |
| Après | `/evidence/memory-native-e3/after/runner-profile/Cargo.lock` | 57 623 | `d6a28c55c9b48429a428ac00975c972da7d4807cff7d05229d5544f20ca04f42` |

Les [deux raccords](provenance.json) relient chaque copie à son entrée
`runner-profile/Cargo.lock` dans les inventaires effectifs déjà scellés par
E3 v1, puis au reçu et aux binaires de cette exécution. Les inventaires
`e3-before-effective-files.json` et `e3-after-effective-files.json` sont
identiques octet pour octet à leurs membres dans
`memory-native-e3-effective-metadata.tar`, archive identifiée par le manifeste
v1. Le SHA et la taille des locks exportés concordent avec ces deux entrées.
Le rapprochement ne repose donc pas sur une résolution actuelle de dépendances.

Les copies hôtes d’entrée contenaient à cette place un fichier de 125 735 octets,
SHA `445df51f7360aa571c57e071b00ad37232ab330eb828e643b98fbf330862d8a9`,
égal au lock racine. Ce fichier ne remplace pas le lock effectif du runner.
La mention de sources complètes dans le rapport v1 doit être lue avec ce
complément : les octets effectifs du lock n’étaient pas dans ses archives
d’entrée. Pour reconstituer les entrées effectives, superposer les archives
E3 décrites par v1, puis copier les octets fournis ici dans le
`runner-profile/Cargo.lock` de chacune des deux variantes. Cette remise
n’exécute pas cette reconstitution ni le banc.

## Limites de lecture des mesures

La table des barrières du rapport v1 présente des photos choisies, **pas un
maximum mémoire**, même parmi les photos Stable enregistrées. Des photos
Stable opportunistes peuvent être plus élevées ; leur label de stage ne les
transforme pas en photo avant mutation. Les observations BOOK sont actualisées
séparément et ne garantissent pas la quiescence simultanée à la photo suivante.
Aucun pic d’allotement interne, majorant, profil complet ou plafond n’est déduit
de ce complément. Les autres limites du rapport E3 restent applicables.

## Pièces scellées

Complément privé : `freeze-memory-native-e3-lock-complement-20261116`,
12 pièces ; SHA-256 de son `manifest.json` :
`bc804bee15f0b6fb197f84e6b120965cd1dee97868ecb5fde9e9389bbcc4bd21`.
Il contient les octets exportés, le reçu de récupération, les inventaires
avant/après, leur archive v1, le manifeste v1, le reçu et la trace de mesure
existants, ainsi que la provenance commune. Il ne modifie aucune pièce de v1.

Rappels des identités initiales : manifeste privé E3 v1
`6ba5e68197c8cda864bfc8afee62373904d87573bc0c3a0749a7f94579df9061` ;
manifeste public v1
`63a4fcd3c6a3f029f0f7ff3f0a9f82a55ff1f2148f99c6d1f10b65066c4becdd`.
Les empreintes des trois pièces publiques de ce complément se trouvent dans
`preuves.sha256.json`, qui ne s’inclut pas lui-même.
