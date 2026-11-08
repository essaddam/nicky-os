# Frigate

- Les sujets MQTT que publie Frigate (`frigate/<caméra>/…`) sur le même broker que Z2M ;
  images par son API HTTP interne (`latest.jpg`, port 5000, sans authentification).
- Origine : rien de noté. Pas de fixture : les tests vérifient la correspondance sujets →
  points sur des sujets écrits dans le code.
- Reste : pas d'identifiants MQTT.

Les réglages de détection, d'enregistrement et d'instantanés portent la
sémantique `Control` : leur modification par un agent ou le tableau de bord
sans session humaine demande une approbation, quelle que soit la pièce.
Les observations de mouvement et les autres états restent en lecture normale.
