# Références du décodeur

Référence publique consultée le 29 octobre 2026, figée à la révision
`a782b18e33af3a6f740b19b811bf505928fa01c7` de Bluetooth-Devices/xiaomi-ble :

- [parser.py](https://github.com/Bluetooth-Devices/xiaomi-ble/blob/a782b18e33af3a6f740b19b811bf505928fa01c7/src/xiaomi_ble/parser.py)
  : champs de contrôle, adresse embarquée inversée, compteur et objets
  `obj1004`, `obj1006`, `obj100a`, `obj100d`.
- [devices.py](https://github.com/Bluetooth-Devices/xiaomi-ble/blob/a782b18e33af3a6f740b19b811bf505928fa01c7/src/xiaomi_ble/devices.py)
  : correspondance produit `0x01aa` ↔ LYWSDCGQ.
- [const.py](https://github.com/Bluetooth-Devices/xiaomi-ble/blob/a782b18e33af3a6f740b19b811bf505928fa01c7/src/xiaomi_ble/const.py)
  : service MiBeacon.
- [Licence du projet](https://github.com/Bluetooth-Devices/xiaomi-ble/blob/a782b18e33af3a6f740b19b811bf505928fa01c7/LICENSE)
  : Apache-2.0. L'en-tête de `parser.py` signale aussi son origine
  [bleparser/xiaomi.py sous MIT](https://github.com/Ernst79/bleparser/blob/c42ae922e1abed2720c7fac993777e1bd59c0c93/package/bleparser/xiaomi.py).

Implémentation Rust originale à partir des faits du protocole ; aucun code
Python, déchiffreur ni fixture amont copié dans les sources de Moli.
Le périmètre V2 et ses contrôles plus stricts sont explicités dans le README ;
la permissivité du parseur de référence n'est pas reprise. La tension calculée
depuis le pourcentage n'est pas exposée comme une mesure.

Les copies de consultation, empreintes et preuves ciblées sont conservées sous
`target/task-47`, hors sources. Ces références ne prouvent ni la version d'un
proxy installé, ni la couverture radio, ni la compatibilité matérielle réelle.
