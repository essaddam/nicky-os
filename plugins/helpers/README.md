# Aides de la maison

- Le rôle des `input_*` de HA : des valeurs que la maison garde pour elle (`select`,
  `switch`, `number`, `text`). Une commande devient la nouvelle valeur, sous la garde et au
  journal ; elle survit aux redémarrages (cache d'état).
- Rien à capturer : pas d'appareil, pas de réseau.
- Exemple : `mode_maison`, `alarme_active`, `budget_elec_mensuel`, aux mêmes noms que les
  `input_*` de HA qu'elles remplacent.

- `counter` : entier en lecture seule, `increment` et `reset` à null, sous la même
  garde. La valeur et les reçus sont acquittés ensemble dans `helper-counters.json`,
  indépendamment du cache d'état. Les bornes, erreurs et identités sont décrites dans
  [le contrat compteur](../../docs/v3/reference/compteurs.md).
- `button` : occurrence distincte par appui, sans état restauré ; voir AUTO-H4.
- Recette : [`recettes/ballon.md`](recettes/ballon.md), un ballon d'eau chaude sur relais
  (sélecteur et trois brouillons d'automatismes, repris d'un paquet HA).


- `timer` : démarrage entier borné, annulation à null, restant monotone et expiration
  récupérable par génération ; état/reçus dans `helper-timers.json`. Les destinataires
  validés sont capturés au démarrage. Voir [minuteurs](../../docs/v3/reference/minuteurs.md).


Dates et heures : `date`, `time`, `datetime`, avec valeur `initial` explicite ;
`timezone` obligatoire pour datetime. État métier durable avant confirmation,
aucun déclencheur horaire implicite. Voir `docs/v3/reference/dates-heures.md`.

- `computed` : agrégat `aggregate` (min/max/moyenne) ou `duration` (temps dans un
  état, couverture connue et inconnue). Les définitions restent des brouillons
  jusqu’à publication humaine ; [calculs](../../docs/v3/reference/calculs.md) et
  [durées](../../docs/v3/reference/durees.md).
