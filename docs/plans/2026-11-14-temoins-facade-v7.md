# Témoins adaptés à la façade — #147

État intermédiaire, reprise sur `bb5c2df` après les gels sur `0c49aad` et `fb0f7e38`. Ce relevé identifie les changements du banc
historique pour la relecture. Les topologies TCP et le contrôle complet ne sont
pas encore qualifiés.

| Témoin | Avant | Après | Motif |
| --- | --- | --- | --- |
| Mort de l’hôte fusionné, `incidents.rs` | Deux propriétaires changent de génération. | Trois, dont `personnes`. Groupé : deux ; isolé : un. | `personnes` passe désormais par la façade dans le core. La mort réelle, la disponibilité et les contrôles de génération restent exigés. |
| Inventaire des propriétaires, `topologies.rs` | Deux fixtures. | Deux fixtures et `personnes`. | Le propriétaire natif implicite est réellement admis au Hub. La progression des séquences est contrôlée sur les fixtures qui publient ces séquences. |
| Modules de fixtures désactivés, `vertical.rs` | Diagnostic MQTT désactivé. | Diagnostic actif, un propriétaire et un enfant core. | La section `[modules]` reste présente et `personnes` utilise encore la façade. Les deux fixtures restent désactivées. |
| Souscription du client WS | Au plus deux modules. | Au plus 32, avec les propriétaires du candidat. | Le cliché global contient maintenant aussi les sources natives. Aucun changement de borne de production. |
| Catalogue du client WS | Catalogue fixé à 1. | Catalogue transmis par la description, vérifié sur chaque valeur et chaque requête. | Les descriptions natives peuvent changer. Les assertions de changement de génération après faute restent distinctes. |
| Points exclus de l’état | Seulement `button`. | Toute occurrence reconnue par `Kind::is_occurrence`. Un Kind indécodable fait échouer le banc. | Une occurrence ne devient pas une valeur persistante. |
| Attendu initial et après faute | Points lisibles de la description MQTT. | Pour les fixtures, liste complète issue du registre public avant démarrage, avec égalité de l’inventaire reçu. Pour les sources natives clairsemées, sous-ensembles déclarés ci-dessous. | Un point perdu par le Hub reste attendu par le banc. REST ne sert pas d’oracle d’exhaustivité. |

Les attendus natifs sont déclarés dans `observer_expected`, indépendamment du
processus testé : `personnes:maison/count`, les six états des helpers (compteur,
état/reste/génération/échéance de minuterie et calcul), les cinq états du
luminaire (`on`, `powered`, `brightness`, `color_temp`, `color`) et les quatre
clés d’état du fichier Hue synthétique. La description contient chacun de ces
points. Le même attendu est réutilisé après un incident.

Les délais, les bornes de files et les tests historiques n’ont pas été augmentés,
supprimés ou ignorés. L’attendu REST intermédiaire a été retiré après la
pré-relecture. Le scénario de processus exige chaque clé des fixtures. Un nouveau témoin de
transport compare exactement les 489 clés et valeurs. Les deux cas, un worker
et deux workers, restent rouges après #171 : première valeur dynamique différente
ou clés absentes en groupé. L’oracle reste inchangé pendant l’arbitrage sur les
pertes QoS 0 ; aucun élargissement de file ou de délai ne remplace cette preuve.

Les preuves de transport sont séparées : #167 concerne la conservation de
`EventLoop::poll`, #168 la saturation des sorties. Une copie de diagnostic de
`rumqttc`, hors dépôt, a confirmé `TrySendError::Full`. Aucune instrumentation
de cette copie n’appartient au diff livré.

Le témoin de persistance charge un automatisme manuel désactivé depuis un fichier
synthétique créé avant le démarrage. Dans chaque topologie, il le retrouve par
l’API, change son nom puis relit `automations.json` pour vérifier l’écriture et
le maintien de `enabled:false`. Ce cas est séparé du scénario MQTT des helpers ;
il n’affaiblit pas ses assertions de provenance ou de réception.
