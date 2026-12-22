# Façade MQTT des pilotes — plan d’implémentation

Base : `0c49aad`. Spécification : ticket #147 et D-V3-19 dans
`docs/v3/decisions/contrat-mqtt-v7-v1.md`.

Objectif : une admission unique des observations des pilotes par MQTT et un
passage des commandes gardées par `cmd/`, sans changer leurs protocoles.
La présence de `[modules]` active cette façade ; son retrait rétablit le chemin
historique au démarrage. Aucune reconfiguration à chaud.

Architecture : la façade conserve le catalogue natif, la correspondance des clés
et un cache de source pour la resynchronisation. Ces données ne sont pas le
présent officiel. Seul le Hub admet les trames `in/`. Une boîte de remise privée
conserve les capacités et métadonnées des commandes ; le message `cmd/` autorise
leur remise au pilote, puis le résultat traverse `res/`. Aucun consommateur de
`broadcast` ne réinjecte de valeur dans `in/`.

Contraintes : main partagé, créneau exclusif, aucun commit/push, aucun appareil
réel, QoS 0, aucun message retenu, grammaire et bornes de D-V3-19, échéances
monotones et résultats acquis après abandon conservés. Exécution dans cette
session, avec relecture finale distincte par l’Architecte Rust désigné.

## Étapes

- [x] Écrire puis constater le refus actuel d’un pilote non synthétique dans
  les tests de configuration de `apps/server/moli-os/tests/modules_boot/`.
- [ ] Ajouter `engine/moli-runtime/src/mqtt/legacy/` : inventaire borné,
  correspondance injective des clés, cache de source daté, acteur MQTT et remise
  des commandes. Tester clés invalides, inventaire dynamique, retrait, absence
  de double admission, occurrences identiques, refus, abandon et retour tardif.
- [ ] Raccorder `DriverCtx`, la supervision et le Hub sans remplacer le slot de
  commandes MQTT par le slot natif. Garder secrets, images, entrées privées,
  fenêtres d’accès et voix hors MQTT. Vérifier les auxiliaires détenus par le Hub
  explicitement, sans les transformer en appareils physiques.
- [ ] Démarrer le transport avant les pilotes ; provisionner le rôle de façade
  dans les trois topologies, réactiver assistant et persistance des automatismes,
  puis vérifier le retour historique sur un démarrage sans `[modules]`.
- [ ] Étendre les témoins d’intégration avec le pilote demo existant et les
  simulateurs : `in→Hub→val`, `req→garde→cmd→pilote→res`, consommateurs historiques
  raccordés une seule fois, topologies fusionnée, groupée et isolée.
- [ ] Dresser l’inventaire des adaptations restantes pour #126–#129, avec les
  raisons concrètes ; distinguer compatibilité transport et qualification réelle.
- [ ] Exécuter les contrôles ciblés, puis `sh scripts/check.sh` dans l’image de
  contrôle sans réseau ; geler le diff et soumettre #147 à son relecteur.

## Points de revue

- Collision entre propriétaire natif et module : refuser avant toute admission.
- Saturation du canal synchrone : fermer la source et signaler la perte, sans
  basculer silencieusement vers l’ancien chemin.
- Re-description ou reconnexion : aucune occurrence reconstituée ni commande rejouée.
- Cache fournisseur ou restauration : ne jamais fabriquer une preuve de contact.
- Expiration pendant une connexion ou un composite : conserver le permis vivant
  et la collecte du résultat sans accorder de nouvelle autorité.

## Journal

- Créneau reçu après vérification locale de HEAD et du statut propre.
- Décision du propriétaire déjà fournie : façade unique en une bascule. Aucun
  choix d’architecture ni accord de commit n’est à redemander pendant ce lot.

- Première boucle ciblée : 16 tests passés, zéro échec. La passe de processus a
  exposé les hypothèses du client de test : catalogue fixé à 1 et souscription
  aux seules fixtures malgré la présence de `personnes`. Le client suit maintenant
  le catalogue déclaré et tous les modules du candidat pour son arrêt d’état global.
- Proposition normative non approuvée : les numéros de preuve changent de domaine sur une relève de catalogue,
  tout en conservant l’instant monotone du contact déjà attesté. Aucun cache rejoué
  ne renouvelle cet instant.
- Décision : les sorties internes du Hub portent leur descripteur de point capturé
  avec la valeur. Elles attendent sa publication et ne sont jamais interprétées sous
  une unité plus récente. Le canal reste privé et borné, sans retour par `in/`.
- Décision : un ancien résultat incertain peut être rendu tout en conservant le
  crédit de transport jusqu’à la disparition des permis d’émission détenus.
- Le scénario complet reprend les vingt pilotes demo et leurs 490 états de fixture.
  Les blocs d’état, leur époque et l’essai de charge réel restent à #148.

- Point du 14 novembre, 02 h 24 UTC : 18 tests ciblés façade et deux tests TCP
  passent (`transport-1794622755993186000.log`). Le scénario de démonstration
  complet reste rouge en TCP (`focused-1794622428114019000.log`) : refus de
  publication à attribuer précisément avant correction. Aucune hausse de borne.
- Le bootstrap WebSocket ne consulte plus les valeurs REST pour former son
  attendu. Le registre public fournit les points des fixtures ; les sources
  clairsemées ont des sous-ensembles explicitement déclarés, identiques après
  incident. Le compte de points de villa doit encore devenir une vérification
  exacte des clés et valeurs, indépendante du Hub.
- Les cinq extensions proposées sont isolées dans
  `2026-11-14-extension-facade-mqtt-v1.md`. Contrat normatif Markdown et HTML
  identiques à HEAD ; décision du propriétaire attendue via la coordination.
- Le correctif de custodie de `EventLoop::poll` est isolé administrativement
  en #167, seulement `link.rs` et `link_tests.rs`. Son témoin rouge déterministe,
  l’API publique et sa relecture finale restent à établir séparément.
- Ni contrôle complet réussi, ni gel final, ni soumission finale de #147,
  ni commit ou push à ce point.

- Attribution confirmée hors dépôt : `diagnostic-1794623266498800000.log`, copie
  instrumentée de `rumqttc` dans `/evidence/rumqttc-diagnostic-1`. Le mode fusionné
  est franchi ; en mode groupé, `TrySendError::Full` apparaît avant les échecs
  d’admission. La coordination a reçu le constat avant toute correction de la
  logique de publication du lot clos. Ce diagnostic n’augmente aucune borne et
  n’appartient pas au diff livré.
- `transport-1794623447657065000.log` : trois tests TCP passent, dont une socket
  volontairement bloquée puis libérée, avec conservation exacte des commandes
  acceptées pendant les interruptions de l’attente. Les 18 tests façade passent
  encore. Le témoin identique sur la base commise #167 est en cours.

- Contrôle complet `full-1794623633796946000.log` : code 101, après formatage,
  Clippy strict et construction. `modules_topologies` : 15 passés, deux échecs
  sur les nouveaux scénarios. Le gel d’attente n’est pas une remise validée.
- La saturation est extraite en #168 et confiée à un autre auteur. Le mandat
  utilisateur reste #147. Les cinq extensions normatives attendent toujours
  leur décision. Le créneau sera suspendu après archive et reconstruction
  exacte des patchs séparés de #167 et #147 ; aucun retour à HEAD par l’auteur.
