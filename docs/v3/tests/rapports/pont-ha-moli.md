# Rapport : pont ha moli

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

## Ce qui est créé

| Brique | Responsabilité |
| --- | --- |
| moli-home-assistant | Messages versionnés, catalogue et états HA typés, commandes MQTT dans les deux sens, sessions et échéances |
| moli-migration | Correspondances stables, empreinte du plan, révision, phases durables, retour inverse et réconciliation |
| moli-runtime | Autorité par génération sur tous les chemins de commande ; instances natives fermées avant découverte |
| moli-overkiz / moli-net | Permis vivant jusqu’au dernier envoi HTTP, après connexion, TLS et attente OAuth |
| Compagnon HA moli | Inventaire HA, proxies cover sans optimisme RTS, bouton favori et résultats MQTT |
| Application et API Moli | Préparation avant pilotes, activation explicite, routes protégées, sauvegarde de migration.json |

Les identifiants de registre et de point restent des clés ; les noms sont des descriptions. Un appareil température/humidité conserve deux canaux, deux valeurs, deux unités et deux sémantiques. Les tables de choix enum sont froides, les états transportent le code sélectionné. Les proxies Moli sont exclus de l’inventaire renvoyé par HA.

Un ordre HA entre sous `Origin::Api`, jamais comme un humain Moli ou un automatisme approuvé sur la foi du payload. La garde, les pièces protégées, les échéances et les générations restent appliquées dans le Hub et dans le pilote natif.

## Ce qui a réellement été testé

**487 tests Rust réussis** sur les paquets ci-dessous, avec contrôles de format et Clippy stricts. Ces effectifs comprennent des tests existants, des tests d’intégration et, selon le paquet, des doctests ; ils ne représentent pas autant de nouveaux tests.

| Paquet | Réussis | Échecs | Ignorés |
| --- | --- | --- | --- |
| moli-runtime | 193 | 0 | 0 |
| moli-net | 48 | 0 | 0 |
| moli-overkiz | 53 | 0 | 0 |
| moli-migration | 12 | 0 | 0 |
| moli-home-assistant | 14 | 0 | 0 |
| moli-api | 132 | 0 | 0 |
| moli-os | 35 | 0 | 0 |

Les trois scénarios intégrés Overkiz utilisent un faux HA publiant sur un véritable broker MQTT Aedes authentifié en loopback, le vrai pilote HomeAssistant Rust, le vrai Hub et la vraie boucle Overkiz devant une box en mémoire. Aucun CONNECT n’est normalisé pour contourner le protocole ; le testament MQTT offline est également observé.

- Transfert simulé puis ouvrir → stop → fermer et favori : ordre conservé, une seule arrivée à la box simulée, aucune position RTS inventée.

- Pièce protégée, tentative d’origine humaine dans le JSON, expiration, doublon et anciennes générations : refus sans effet supplémentaire.

- Rejeu retained à la souscription avec nonce courant : refus ; commande live suivante acceptée ; arrêt et testament offline.

Les tests du registre couvrent notamment les empreintes et révisions, les preuves incompatibles, le retour inverse, la fermeture au redémarrage, la nouvelle preuve après rechargement, les erreurs avant/après renommage et les bornes. Ceux du Hub couvrent la révocation, la non-résurrection d’un permis, l’approbation différée et l’absence de cycle de rétention.

**22 tests Python purs et5 tests avec Home Assistant 2026.10.4 réussis.** Le second groupe emploie les vrais objets HA, registres, bus et services dans un dossier temporaire ; seule l’I/O MQTT y est doublée. Il vérifie les abonnements, le démarrage tardif et les nonces, les canaux distincts et enums, le callback cover vers MQTT et le dispatch inverse vers un service HA. Le runtime HA d’une maison n’est pas exécuté par ces tests.

Une fixture commune est lue par Rust et Python : elle épingle les identités, le hash canonique des correspondances et les enveloppes dans les deux sens.

## Corrections éprouvées pendant ce lot

- Overkiz perdait le permis vivant après la séparation de la tâche d’envoi ; il l’emporte maintenant jusqu’à la frontière HTTP.

- Les commandes admises dans une ancienne génération ne peuvent pas être réactivées après un aller-retour de propriétaire.

- Les imports Python absolus et l’abonnement de commande inversé étaient masqués par les seuls tests purs ; le chargement avec le vrai framework les a révélés.

- L’accès au registre d’appareils HA utilise maintenant la résolution par identifiant, et les preuves de migration reprennent le nonce du consommateur Moli.

- Un état retained explicitement indisponible ne rend plus le proxy disponible. Position et fermeture restent inconnues sans feedback observé.

- Les battements live5s expirent après15s ; un ancien birth retained ne renouvelle pas la disponibilité.

## Bascule et autorité

Le registre est préparé avant tous les pilotes natifs. Une instance déclarée sous migration démarre fermée, même pour un appareil encore inconnu. Pour passer vers Moli : préparer → observer l’ancien écrivain arrêté et quiescent → accorder le nouveau propriétaire après décision durable. Le retour vers HA suit les phases inverses. Une erreur de transport ne change jamais le propriétaire.

Une erreur de stockage après renommage produit un état incertain : fermeture, rechargement et défi neuf, sans rollback aveugle ni répétition. Une fermeture d’urgence ne réouvre jamais la même génération. Les identités, versions et empreintes empêchent une ancienne preuve de valider un autre plan.

L’API expose lecture, prepare, advance, reconcile et reload. Les mutations exigent une session humaine avec PIN, refusent invités et mode démo, et limitent les corps à8Kio. Aucune route HTTP ne permet de faire acquitter une preuve par un booléen. Le registre global est sauvegardé et restauré avec les données Moli.

## Ce qui reste non qualifié ou non implémenté

- **Neutralisation HA réelle :** aucune config entry n’est modifiée par le compagnon. Son observateur fiable n’est pas branché par défaut ; le statut `quiescence_not_proven` bloque la bascule.

- **Automatismes, scripts et scènes :** pas d’import actif, pas de réécriture des références existantes ni de transfert du moteur. La provenance structurée préparée reste celle d’un brouillon inactif.

- **Identités HA existantes :** les proxies ont leurs propres identifiants stables ; leur adoption dans les anciens automatismes est un jalon distinct.

- **Matériel :** aucune box réelle ni pièce habitée n’a reçu d’ordre pour cette qualification. Une cible neutre et une validation encadrée restent nécessaires.

- **Exploitation continue :** les files sont bornées ;256reçus par session sans éviction silencieuse. Le renouvellement et la charge prolongée de ce nouveau pont restent à qualifier.

- **Déploiement :** le compagnon n’est pas installé sur les deux HA, et le nouveau module n’est pas activé dans le POC1414. Les services existants n’ont pas été redémarrés.

- **Fraîcheur :** disponibilité du lien et état rapporté par HA ne prouvent pas la fraîcheur physique d’un retained. Aucun retour RTS n’est fabriqué à partir d’un acquittement.

Il s’agit du premier jalon de construction et de qualification simulée. Ce dossier ne présente pas le pont complet de migration comme déployé ou la reprise des automatismes comme achevée.

## Reproduire et relire

```text
python3 plugins/home-assistant/tools/check-moli-bridge.py
```

| Contrôle | Résultat | Durée |
| --- | --- | --- |
| toolchain | PASS | 0.167 s |
| fmt | PASS | 0.95 s |
| clippy | PASS | 5.226 s |
| moli-runtime | PASS | 24.903 s |
| moli-net | PASS | 5.567 s |
| moli-overkiz | PASS | 19.738 s |
| moli-migration | PASS | 8.188 s |
| moli-home-assistant | PASS | 4.604 s |
| moli-api | PASS | 48.086 s |
| moli-os | PASS | 50.139 s |
| catalogue | PASS | 7.101 s |
| python_protocol | PASS | 0.079 s |
| ha_version | PASS | 0.073 s |
| python_framework | PASS | 0.887 s |
| i18n | PASS | 0.162 s |
| leak_check | PASS | 8.225 s |
| diff_check | PASS | 0.04 s |

Code : [pont Rust](../../../../plugins/home-assistant/src/lib.rs), [registre](../../../../modules/migration/moli-migration/src/lib.rs), [compagnon HA](../../../../plugins/home-assistant/companion/custom_components/moli/bridge.py), [tests MQTT/Hub/Overkiz](../../../../plugins/overkiz/src/bridge_tests.rs). [Contrat du lot](../../architecture/contrat-pont-ha.md).

Contrats externes : [CoverEntity](https://contributors.home-assistant.io/core/entities/cover/) et [client MQTT HA](https://github.com/home-assistant/core/blob/dev/homeassistant/components/mqtt/client.py). Les résultats de ce dossier sont liés au code testé et au framework installé, pas à une simple relecture de ces sources.
