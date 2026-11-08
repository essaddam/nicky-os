# Zigbee2MQTT

- Réutilisé : le protocole MQTT de Zigbee2MQTT ; les points viennent des `exposes`, sans code
  par marque.
- `fixtures/bridge_devices.json` (7 appareils) et `state.json` : captures réelles, rejouées
  par les tests de `plugins/z2m/src/catalog.rs`.
- Identité : adresse IEEE (le `friendly_name` ne sert qu'aux sujets).
- Reste : Z2M ne rejoue pas les états, les appareils endormis ne sont connus qu'à leur
  prochain message (ou par le cache d'état).

Les états de serrure décrits par `lock` ou par les valeurs `LOCK` / `UNLOCK`
reçoivent la sémantique `Lock` : `true` signifie verrouillé, même si l'expose
inverse les valeurs sur le fil. Un déverrouillage demandé par un agent reste
soumis à validation humaine. Les commandes de serrure dont le format est inconnu restent
gardées comme `Control` ; les verrous enfants des prises et leurs commandes de
confort ne sont pas assimilés à une serrure de porte.
