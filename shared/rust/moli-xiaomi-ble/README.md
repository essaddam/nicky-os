# Décodeur MiBeacon pur — étape 1 de #47

Bibliothèque sans dépendance, entrée/sortie réseau, horloge, cache, découverte
ou publication. Elle n'est pas un pilote installable du catalogue. Aucun appareil
réel n'est qualifié. Le futur pilote pourra réutiliser cette brique sans imposer
un transport.

## Contrat accepté

- Service Bluetooth `0xfe95`, données de service **sans** UUID ni enveloppe AD.
- LYWSDCGQ (`0x01aa`), MiBeacon V2 non chiffré, adresse embarquée et objets
  obligatoires (`0x2050`, ou `0x2150` avec indicateur d'enregistrement).
- Adresse d'annonce et identité configurée en ordre usuel, six octets chacune ;
  l'adresse embarquée doit correspondre après inversion. Ce contrôle de cohérence
  n'authentifie pas une annonce en clair : une adresse BLE peut être usurpée.
- Objets `0x1004` température signée en dixièmes de °C ; `0x1006` humidité en
  dixièmes de % ; `0x100a` batterie en % ; `0x100d` température et humidité.
  Humidité : 0–1000 ; batterie : 0–100. Aucun arrondi ni tension estimée.
- Maximum **31 octets** de données de service et **4 objets**, inconnus compris.
  Ce sont des limites applicatives, pas la taille totale d'une annonce radio.
  Aucune allocation dans le décodeur ; travail borné par ces limites.

Chaque objet connu exige sa longueur exacte. Les objets inconnus non vides et
entièrement contenus sont ignorés ; une trame sans aucune mesure connue est
refusée. Toute troncature, longueur incohérente, valeur invalide ou mesure en double
(même égale ou portée par deux types d'objets) invalide **toute** la trame.
Les autres produits, versions, variantes de contrôle et toute trame chiffrée
sont refusés. Aucun déchiffrement sans authentification n'est tenté. Les erreurs
ne contiennent ni adresse, ni trame brute, ni secret.

`decode` rend le compteur brut `u8` et les seules mesures de l'annonce validée.
Il ne supprime aucune répétition : compteur identique, débordement 255→0 ou
redémarrage ne masquent donc pas un contenu différent. Une annonce batterie seule
rend `None` pour température et humidité, même après une annonce climatique.
Le futur pilote devra publier **uniquement les champs présents** et suivre
séparément disponibilité, réception valide et fraîcheur de chaque point.

## Vérifier sans matériel

Depuis la racine, avec la toolchain de développement disponible :

```sh
cargo test --locked -p moli-xiaomi-ble
cargo clippy --locked -p moli-xiaomi-ble --all-targets -- -D warnings
```

Les fixtures sont les littéraux entièrement fictifs de `src/tests.rs` ; aucune
capture ni valeur d'une installation n'est reprise. Les références figées et
leurs licences sont dans [SOURCES.md](SOURCES.md).

## Suite hors de cette étape

Inventorier hors dépôt un proxy exploitable ou trancher A11 avant le transport.
Restent à implémenter puis vérifier : liaison chiffrée, files/débits/appareils et
sources bornés, déduplication inter-source, disponibilité et reconnexion/arrêt,
publication via le Hub, familles B1 et mesures distinctes annonces/changements/
persistances. Les tests de cette bibliothèque ne prouvent ni les dates du Hub,
ni un débit radio, ni une connexion ESPHome. La qualification réelle attend H1
et un mandat humain. Aucun kind, onboarding, manifeste de catalogue ou réglage
de stockage n'est ajouté pendant l'étape 1.
