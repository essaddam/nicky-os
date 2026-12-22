# Façade des pilotes actuels vers MQTT V7

Lot #147, reprise sur `bb5c2df`, 14 novembre 2026.
Candidat partiel : les cinq extensions MQTT v1 sont acceptées sous garde-fous.
La qualification reste ouverte. #171 est intégré ; les pertes QoS 0 et la
réparation du présent sont suivies séparément en #172. Aucun appareil réel
n’a été utilisé.

## Chemin et bascule

La présence de `[modules]` active le socle MQTT avant les pilotes. Les instances
`[[driver]]` actives, les compositions `lumieres`, les points `energie` configurés
et `personnes` possèdent chacune un sujet par famille. Leurs appels `DriverCtx`
remettent inventaire, observations, occurrences et disponibilité à la façade.
Le Hub reste le seul écrivain du présent. La façade ne lit ni `broadcast`, ni
`val/`. Les consommateurs métier utilisent les événements officiels du Hub.

Le rôle MQTT de façade ne peut publier que `in/<instance>` et `res/<instance>`.
Le master prépare une identité privée distincte du rôle Hub, en mémoire en mode
fusionné et par connexion TCP authentifiée dans les modes groupé et isolé.
Les protocoles non portés restent hébergés dans le core dans les trois plans.
Les modules portés continuent d’utiliser les hôtes configurés. Le déplacement
d’un protocole natif dans un hôte de module relève de #126–#129.

L’assistant, la persistance des automatismes et les compositions restent actifs.
Le retour au chemin historique se fait par arrêt, retrait de `[modules]`, puis
redémarrage. Les identités d’instance, les données métier, les étiquettes et le
coffre sont conservés. Le cache d’état reste écrit avec les clés natives et les
dates de source, ce qui permet aussi ce retour pour une clé traduite sur MQTT.
Aucun changement de mode à chaud n’est proposé.

## Correspondance des clés

Une clé conforme à `[A-Za-z0-9_.-]{1,64}`, sans point initial, final ni double
point, est conservée, sauf si elle commence par
le préfixe réservé `_v7_`. Toute autre clé et toute clé portant ce préfixe deviennent
`_v7_` suivi des 60 premiers chiffres hexadécimaux de SHA-256 des octets UTF-8 de
la clé native. Le registre vérifie l’injectivité dans chaque appareil et refuse
une collision ; le condensat seul n’est jamais pris pour une preuve d’unicité.

Les descriptions, observations et commandes MQTT utilisent la clé traduite.
Le pilote reçoit toujours sa clé native, son descripteur natif et les métadonnées
attribuées par le Hub. Les clés privées sont filtrées avant cette correspondance.
Le cache persistant et les services `current`/`known_point_keys` gardent le
vocabulaire natif ; la correspondance est reconstruite de façon déterministe.

## Ordres, santé et bornes

Une boîte de remise privée conserve le permis vivant du Hub, son abandon, son
échéance monotone et ses métadonnées. Seul le `cmd/` correspondant déclenche la
remise au pilote. La réponse traverse `res/` avant que l’API historique rende son
résultat exact, y compris les erreurs métier structurées. Un résultat tardif
reste collecté sans nouvel ordre ni nouveau succès humain.

La garde compare aussi le descripteur natif courant au descripteur admis par le
Hub. Une révision de l’inventaire révoque le permis natif déjà remis, avant même
que la nouvelle description atteigne le Hub. Le témoin conserve notamment un
changement de membres de composition entre la remise et `begin_send`.

`CommandRequest::reply_issue` conserve le vocabulaire public de #146 et sa
frontière d’émission. Un ancien `reply(Ok(()))` conserve sa promesse historique
(remise), sans devenir une confirmation d’état. Les démonstrations sont marquées
`simulation` ; les auxiliaires virtuels et les compositions, `accepte`. Une
ancienne erreur non typée reste `incertain`, avec son erreur API originale.
La file commune `OrderLine` transmet sa distinction déjà connue entre
`non_envoye` et `incertain`, sans analyser un texte fournisseur.

Le battement de façade prouve uniquement la vie de l’hôte. Une restauration et
une resynchronisation portent `cached:true`, leur valeur et leur date d’origine.
Un changement de catalogue contigu conserve l’âge monotone du dernier contact
et renouvelle le registre des preuves de génération. Une panne du futur natif
révoque immédiatement les permis précédents ; elle ne change pas l’incarnation
de la façade qui le supervise. Les ordres reçus pendant cette indisponibilité
sont refusés, sans reprise différée.

La cadence de compatibilité par défaut est explicitement événementielle. Un
rythme attesté peut être déclaré par instance, puis précisé par appareil :

```toml
[driver.health]
period_ms = 60000
missed_reports = 2

[driver.health_devices."example:meter"]
period_ms = 30000
missed_reports = 3
```

Pour une intégration mixte avec des appareils en veille, conserver le repli
événementiel et ne renseigner `health_devices` que pour les appareils périodiques.
La fréquence de consultation d’un cloud ne prouve pas la fréquence de contact
avec un appareil. Les limites du contrat s’appliquent : 32 propriétaires actifs
au total, 1 024 appareils et 16 384 points par description, description de 64 Kio,
trame de 4 096 octets, commande de 1 024 octets. Les plages numériques de commande
restent contrôlées ; elles ne suppriment pas une mesure réelle hors de cette plage.
La saturation ferme la source,
sans emprunter le chemin historique. La charge d’une maison relève de #148.

Les calculs cohérents et les occurrences à identité attribuée par le Hub ont
leur export privé borné vers `val/` et `evt/`, après admission métier. Cette voie
est réservée au Hub ; elle conserve les identités d’occurrence et ne réinjecte
pas de valeur dans `in/`. Secrets, saisies de clavier, images, impression, média,
voix, adresses et fenêtres de réservation gardent leurs services privés.

## Inventaire des 45 intégrations

Source de l’inventaire : les 45 `plugins/*/integration.toml` et les fabriques du
serveur. Les 37 pilotes natifs et les 8 profils empruntent le même raccord
`DriverCtx`. Aucun type n’est exclu du transport par une liste spéciale.
La compilation ne prouve ni connexion fournisseur ni comportement physique.

| Intégration | Exécuteur actuel | Raccord de transport |
| --- | --- | --- |
| `alexa` | `alexa` | Façade commune |
| `androidtv` | `androidtv` | Façade commune |
| `ariston` | `ariston` | Façade commune |
| `asuswrt` | `asuswrt` | Façade commune |
| `bambu` | `bambu` | Façade commune |
| `cast` | `cast` | Façade commune |
| `daikin-brp069` | `profile` | Façade commune |
| `demo` | `demo` | Façade commune |
| `esphome` | `esphome` | Façade commune |
| `frigate` | `frigate` | Façade commune |
| `helpers` | `helpers` | Façade commune |
| `home-assistant` | `home-assistant` | Façade commune |
| `host` | `host` | Façade commune |
| `huawei-lte` | `huawei-lte` | Façade commune |
| `hue` | `hue` | Façade commune |
| `igd` | `igd` | Façade commune |
| `iopool` | `profile` | Façade commune |
| `ipp` | `ipp` | Façade commune |
| `klipper` | `moonraker` | Façade commune |
| `landroid` | `landroid` | Façade commune |
| `meross-em06` | `profile` | Façade commune |
| `moonraker` | `profile` | Façade commune |
| `netatmo` | `netatmo` | Façade commune |
| `netgear` | `netgear` | Façade commune |
| `nuki` | `nuki` | Façade commune |
| `open-meteo` | `profile` | Façade commune |
| `open-meteo-air` | `profile` | Façade commune |
| `overkiz` | `overkiz` | Façade commune |
| `philips` | `philips` | Façade commune |
| `phones` | `phones` | Façade commune |
| `presence` | `presence` | Façade commune |
| `reolink` | `reolink` | Façade commune |
| `reservations` | `reservations` | Façade commune |
| `roborock` | `roborock` | Façade commune |
| `samsung` | `samsung` | Façade commune |
| `smlight` | `profile` | Façade commune |
| `sonos` | `sonos` | Façade commune |
| `tapo` | `tapo` | Façade commune |
| `telegram` | `telegram` | Façade commune |
| `tempo` | `profile` | Façade commune |
| `tuya` | `tuya` | Façade commune |
| `twinkly` | `twinkly` | Façade commune |
| `voltalis` | `voltalis` | Façade commune |
| `wyoming` | `wyoming` | Façade commune |
| `z2m` | `z2m` | Façade commune |

## Ce qui demande encore un portage

| Cas identifié | Intégrations concernées | Raison concrète et travail restant |
| --- | --- | --- |
| Révisions et âge fournisseur | `ariston`, `voltalis`, `netatmo`, `home-assistant`, profils `open-meteo`, `open-meteo-air`, `tempo` | Le contexte historique ne transporte pas la révision fournisseur capturée avec la valeur. Exposer cette preuve au kit public avant de déduire un contact physique d’une consultation ou d’une disponibilité resservie. Les politiques natives d’expiration restent en place. |
| Réponses historiques non typées | Pilotes qui répondent par `reply(Result<(), String>)` | L’erreur API reste exacte ; une erreur opaque ne permet pas de choisir une issue physique plus précise. Passer à une issue générique explicite aux frontières que le protocole peut prouver. Aucun succès n’est promu automatiquement à `confirme`. |
| Services privés possédés par le core | `esphome`, `reolink`, `frigate`, `klipper`, `ipp`, et pilotes utilisant média, voix, adresses, appairage ou coffre | La façade conserve ces capacités dans le core. Leur hébergement hors core demande l’équivalent privé du service ; envoyer image, secret ou saisie de clavier sur MQTT est exclu. |
| Auxiliaires internes | `helpers`, calculs/durées, compteurs, calendriers et boutons persistants | Le Hub conserve leurs engagements métier et leurs identités. Le portage doit réutiliser ces propriétaires, sans dupliquer leur stockage ni leurs occurrences. |
| Description ou identité hors bornes | Toute instance atteignant les limites ci-dessus | Le plan ou la source est refusé explicitement. La façade ne découpe pas une source en plusieurs propriétaires et ne renomme pas silencieusement une instance. |

Ces réserves ne sont pas des exclusions de types du chemin de compatibilité.
Elles séparent le passage par MQTT de l’hébergement autonome dans le kit et de la
qualification réelle. Aucun appareil, compte ou Home Assistant réel n’a servi au lot.

## État de vérification de la reprise

Base courante : `bb5c2df`, après #167, #168 et #171 approuvés. Le contrat § 7.9 et son
amendement daté au § 9 intègrent l’accord du propriétaire. Le raccord « schéma
prêt » ne modifie pas les pertes autorisées par #168 : il conditionne seulement
la première présentation des données encore détenues par la façade.

Le contrôle ciblé `candidate-targeted-1794669397119455000.json` est vert :
Clippy strict du workspace, 22 témoins de façade et quatre témoins du contrat,
26 réussis et aucun échec. Il ne remplace pas le contrôle complet. Le rendu
Markdown/HTML du contrat et de la référence passe aussi la validation V3 dans
la copie isolée du candidat : zéro erreur et 717 avertissements historiques. Le nouveau
témoin exact attend 489 clés et valeurs issues des fixtures, avec un cas à un
worker et un cas à deux workers ; ces scénarios ne sont pas encore verts.

La rupture avait aussi été reproduite hors dépôt sur la base exacte, sans façade,
avec Adapter/ModuleContext et l’hôte publics. Courtier et hôte ont été déplacés
dans leurs runtimes extérieurs au cœur current_thread : 4 modules × 10 appareils
passent, 8 × 10 rompent l’observateur. Le correctif de #171 est maintenant dans
la base ; aucune correction supplémentaire de lot clos n’est incorporée dans #147.

Le contrôle complet sur cette base, `full-bb5c2df-1794675596355000000.json`,
sort au code 101 après 484,74 s : formatage et Clippy strict passent ; 1 515 tests
réussissent, deux échouent et cinq sont ignorés par leurs suites existantes.
Les deux échecs sont les nouveaux oracles de `modules_compatibility`. En groupé,
le cas à un worker reçoit une première valeur météo différente de la fixture ;
le cas à deux workers conserve des clés absentes, avec des propriétaires perdus.
L’arrêt de `check.sh` à cet endroit ne vérifie pas ses étapes suivantes.

Le diagnostic antérieur distingue un refus local et une admission locale non
reçue. Les traces concurrentes ne suffisent pas à attribuer chaque ligne à son
incarnation. La capture séquentielle
`first-value-sequential-one-bb5c2df-1794676569499028000` ajoute époque,
génération, catalogue, point, séquence et rang. En groupé, la rafale initiale
conforme entre avec la séquence 15 ; son export au rang 297 est refusé. La mesure
suivante, séquence 19 au rang 366, est admise puis reçue. La vitesse initiale et
la vitesse suivante, séquences 16 et 18 aux rangs 307 et 325, sont toutes deux
admises et reçues fidèlement. Ce run prouve son refus local, sans attribuer les
pertes d’autres runs au journal. Une admission locale ne prouve ni la livraison,
ni une éviction du journal. L’oracle
rouge reste inchangé en attendant l’arbitrage de sa propriété « première valeur
reçue égale à la valeur initiale », qui dépasse la fidélité d’un échantillon reçu
à son propre échantillon source sous perte QoS 0.

Le permis d’inventaire natif a son témoin rouge puis vert :
`native-inventory-permit-red-1794674969950197000` puis
`native-inventory-permit-green-1794675067824319000`. La suite façade comporte
23 témoins, auxquels s’ajoutent les quatre témoins du contrat : 27 distincts.

La persistance a son témoin de processus distinct dans les trois topologies :
`persistence-clean-bb5c2df-1794676339082615000.json`, code 0. Après nettoyage
des seuls paquets du lot dans son volume de compilation propre, les exécutables
sont reconstruits ; formatage, Clippy du banc et le test passent. Le test charge
un automatisme manuel désactivé préexistant, le modifie par l’API puis relit son
fichier. Cette preuve est distincte du scénario MQTT des helpers. Son ancien rouge
`computed` contre `cached` est conservé dans
`persistence-bb5c2df-1794676152161593000`, puis attribué et corrigé ci-dessous
sans relâcher l’assertion.

Le compteur de points ajouté au premier candidat a été retiré. Les attendus
proviennent du registre et des fixtures, jamais des valeurs du Hub testé. Le
scénario de processus exige chaque clé attendue ; le témoin de transport ajoute
la comparaison exacte des premières valeurs, dans les trois modes.

Les anciens reçus depuis `0c49aad` restent conservés comme historique, dont le
contrôle composé code 101 et le correctif TCP rouge 816/730 isolé en #167.
Ils ne qualifient pas cette reprise. Contrôle complet réussi et relecture finale
de #147 restent à acquérir.

## Correction de la provenance du compteur

Le rouge propre à #147 est reproduit avec les exécutables reconstruits dans
`counter-provenance-red-bb5c2df-1794676824737971000`. La copie de diagnostic
`counter-provenance-diagnostic-bb5c2df-1794676978119690000` établit le chemin :
initialisation métier, remise dans l’Ingress natif, admission en `cached` sous
le catalogue suivant, puis même qualité dans le cliché. Le cliché ne modifie
pas cette qualité. Ce compteur dépend de son stockage métier du Hub, pas du
cache périodique des appareils.

L’initialisation et les commits du compteur admettent désormais leur projection
une fois par leur propriétaire métier, puis utilisent l’export privé des calculs.
La définition de point est capturée dans la même section critique que la valeur.
Une relève native conserve la projection vivante si type, définition et unité
restent identiques. Son présent est exporté sous la nouvelle génération sans
nouvel événement métier ni contact physique. Un commit plus récent encore en
attente de son export conserve sa propre date ; une définition changée ne
réinterprète pas la valeur précédente.

Les témoins ciblés conservent les deux rouges : admission métier absente dans
`counter-owner-unit-red-bb5c2df-1794677164262763000`, puis projection supprimée
à la relève dans `counter-handover-unit-red-bb5c2df-1794677428742600000`.
`counter-process-final-bb5c2df-1794677915721377000` passe les deux scénarios de
processus dans leurs trois topologies : provenance MQTT des helpers et
persistance des automatismes. Le fichier du banc de processus est inchangé
par rapport au gel 1.

La suite élargie a ensuite révélé un autre delta de #147 : l’appel global ajouté
à `lose_sources` pendant `close_admission` rendait inactifs les propriétaires
publics dans le cas Stop du témoin de curseur #168. Le corps de ce témoin est
identique à la base, SHA-256 `84dd5bf5de7b51989adfa0e830e403209b8763d1f73f27c9ed64bc29c6bbd0e4`.
Le curseur et son délai ne sont pas en cause. La variante préparée retire cet
effet global et annule seulement les observations non présentées des Ingress
natifs. Elle conserve leurs résultats acquis et la collecte du travail remis.
Cette limitation attend la relecture de l’Architecte ; elle ne lève pas B1/B2.
Le relevé demandé est conservé dans
`metadata-stop-frozen-red-values-1794678370379580000` : `synthetic/resume`
et `synthetic/expire` donnent `source_ok=true, finished=true` ;
`synthetic/stop` donne `source_ok=false, finished=true`. La copie du rouge exact
ne change qu’un corps de test pour ces traces ; les 3 913 fichiers sont vérifiés
avant et après, sans modification de la logique du curseur.

La validation de cette variante, `counter-stop-final-bb5c2df-1794678096819383000`,
sort au code 0 : formatage, Clippy strict du workspace, 258 tests du runtime,
23 des automatismes, cinq des helpers et les deux scénarios de processus,
soit 288 réussis. Les deux scénarios parcourent chacun les trois topologies.
Le témoin de curseur #168 a ainsi son rouge puis son vert sans modification.
Cette passe ciblée ne remplace pas le `check.sh` complet resté rouge, et ne
change pas le statut de l’oracle 489.

La collecte acquise pendant Stop a son témoin distinct :
`stop-collected-collection-bb5c2df-1794678983598101000`, code 0, formatage et
Clippy runtime verts. L’ordre est pris et émis une fois avant Stop ; son travail
reste bloqué volontairement, avec un crédit détenu. Après libération et jonction,
le crédit vaut zéro. Les 21 tests du module de façade passent ; ce nombre inclut
ce nouveau témoin. Le simulateur choisit explicitement `shutdown_grace` et accuse
la collecte par `shutdown_collected`. Le premier essai du nouveau témoin supposait
à tort cet engagement pour un pilote historique sans opt-in ; son rouge est
conservé comme diagnostic du banc, sans changement de la supervision ni d’un
pilote réel. La limite entre arrêt historique immédiat et arrêt coopératif est
ainsi conservée.

## Détention et équité à faire conclure en relecture

Le remplacement du canal d’entrée par `Inbox` conserve ses 16 384 emplacements
par source. Ce seul nombre ne constitue pas une borne de bout en bout. Les
propriétaires simultanés à compter sont les suivants :

| Détenteur | Contenu et limite locale |
| --- | --- |
| `Ingress.events` | Au plus 16 384 événements non numérotés ; un dépassement annule le transport de façade. |
| Lot extrait de `inventory` ou `take` | Au plus 16 384 événements déplacés, sans copie du contenu ; les producteurs peuvent remplir l’Inbox pendant leur traitement sur un autre worker. Le lot d’inventaire est consommé avant l’extraction des données. |
| `Source.outgoing` | Trames numérotées, description et contrôle. Un événement d’occurrence produit deux trames : disponibilité capturée puis occurrence. Un `flush` ordinaire ne démarre que si cette sortie est vide. |
| Cache de source et `replay` | Au plus 16 384 dernières valeurs et disponibilités par appareil ; `replay` clone temporairement ces collections puis produit leurs trames. Aucune occurrence ni impulsion n’est rejouée. |
| Description | Sérialisation limitée à 65 536 octets, découpée en 32 fragments de 2 048 octets ; les clones de descripteurs et le tampon sérialisé sont transitoires. |
| Sorties métier du Hub | Canal `owned_output` et attente `owned_waiting`, chacun limité à 16 384 éléments. Les compteurs utilisent ces détentions existantes ; leur réexport de présent ne crée pas une file supplémentaire. |
| Transport | Les limites existantes de 64 demandes ou paquets et de 4 096 octets par trame restent inchangées ; le courtier conserve son propre journal borné. Une admission libère la trame de la sortie de façade, sans prouver sa livraison. |

La notification de schéma ne transporte que l’identité et son état de niveau.
Elle n’ajoute aucun crédit MQTT. L’attente conserve les événements non numérotés
dans l’Inbox ; une identité remplacée, incomplète ou terminale les annule selon
la politique décrite par les témoins de garde.

L’analyse complète des volumes simultanés reste ouverte : il faut additionner
le remplissage concurrent de l’Inbox, le lot extrait, les trames produites, les
clones de cache et les contrôles, dont les battements. Les parcours synchrones
`retain_mut`, la sérialisation et `flush` peuvent traiter un lot entier entre
deux rendus au scheduler. Le `yield` de #171 dans l’acteur Hub ne prouve pas à
lui seul l’équité de cette façade. Aucun agrandissement de capacité ou de délai
ne tient lieu de cette preuve. La limite de 4 096 octets est vérifiée sur la
trame MQTT sérialisée ; elle ne constitue pas à elle seule une borne des textes
et des descripteurs natifs détenus avant validation et normalisation. Aucun
plafond global en octets n’est encore établi pour ces entrées.

## Témoins du lot

Les tests proches de `engine/moli-runtime/src/mqtt/legacy/` couvrent l’admission
unique, les répétitions d’occurrences, les clés natives, la garde, les issues,
l’abandon, la collecte tardive, le changement d’inventaire, l’expiration et le
cache de retour historique. Le test d’intégration de compatibilité relie les
vrais consommateurs historique et énergie à cette façade. Les topologies
utilisent les exécutables du candidat, les vingt pilotes demo de la villa (490
champs de fixture, dont 489 valeurs non nulles effectivement publiées), les
auxiliaires et une composition synthétique. Les reçus finaux distinguent ces simulations du
contrôle complet et de la relecture indépendante.
