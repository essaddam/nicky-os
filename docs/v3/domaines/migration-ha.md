# Migrer depuis Home Assistant

La migration concerne deux autorités indépendantes : **qui écrit sur l’appareil**, et **quel moteur exécute l’automatisme**. Changer l’une ne transfère pas automatiquement l’autre. Le registre conserve la provenance, les correspondances et les phases ; il n’autorise pas à supprimer HA avant qualification.

## Le jalon du 28 octobre

Le pont échange catalogue, états et commandes typées. Le Hub impose une autorité d’écriture par génération et les pilotes conservent un permis vivant jusqu’à la remise finale au transport. Le compagnon HA expose les projections prévues et exclut ses propres proxies de l’inventaire remonté pour éviter les boucles.

Le chemin TaHoma de preuve utilise un vrai broker MQTT local authentifié, le vrai pilote HA et le vrai Hub Rust, puis la boucle Overkiz face à une API de box simulée. Les résultats ne décrivent donc pas un volet réel. Pour RTS, « exécuté par la box » ne devient jamais « position confirmée ».

## Parcours d’un appareil

1. Inventorier l’appareil, ses canaux et ses actions ; établir les correspondances stables sans utiliser le nom comme identité.
2. Lire HA sans créer un second écrivain. Préparer le pilote natif fermé en écriture.
3. Préparer une opération liée à une révision, une portée exacte et une empreinte.
4. Obtenir la preuve que l’ancien écrivain est réellement désactivé, déchargé et sans ordre en attente.
5. Installer la nouvelle génération puis ouvrir le seul propriétaire autorisé.
6. Vérifier l’état observé et les usages, ou réconcilier avant un retour inverse.

**L’étape 4 reste fermée en l’absence d’un observateur HA fiable.** Un booléen envoyé par un navigateur n’est pas une preuve de neutralisation. Une coupure réseau ne remplace jamais ce transfert.

## Parcours d’un automatisme

Inventorier déclencheurs, références, scènes, scripts, temporisations, contexte et concurrence. Construire un brouillon explicite puis le faire valider. Neutraliser l’ancien moteur seulement après qualification du nouveau parcours et de son retour arrière. Le premier lot conserve de la provenance ; il ne réécrit pas encore ces références et n’active pas un moteur d’automatisme importé.

## Réconciliation et retour arrière

Un redémarrage, une révision inconnue ou une réponse ambiguë referment l’écriture jusqu’à réconciliation. Un retour inverse est une nouvelle opération avec une génération supérieure ; on ne réactive pas un ancien permis. Les sauvegardes nécessaires sont restaurées d’abord dans un environnement isolé, avec leur coffre et leurs dépendances, et sans régénérer la clé maître.

## Limites à qualifier

- Quiescence réelle des config entries HA et absence d’actions encore en vol.
- Références des proxies dans les automatismes, scènes et scripts.
- TLS MQTT de bout en bout et droits du broker sur installation réelle.
- Rotation de session et exploitation continue au-delà de 256 reçus par session.
- Sauvegarde/restauration de toutes les données utiles, y compris comptes et réglages hors périmètre des sauvegardes actuelles.

## Contrats et codes de preuve

- [Contrat détaillé et configuration](../reference/home-assistant.md).
- [Guide complet de migration](../tests/rapports/migration-home-assistant.md).
- [Résultats datés des 487 tests Rust et 27 tests Python](../preuves/documents/proposition/analyse/v6/pont-ha-moli-tests.json).
- [Reçu de qualification et limites](../preuves/documents/proposition/analyse/v6/pont-ha-moli-preuves.json).
- [Tests de bout en bout MQTT→Hub→Overkiz](../../../plugins/overkiz/src/bridge_tests.rs).
- [Compagnon HA](../../../plugins/home-assistant/companion/custom_components/moli/__init__.py) et [vérificateur reproductible](../../../plugins/home-assistant/tools/check-moli-bridge.py).
