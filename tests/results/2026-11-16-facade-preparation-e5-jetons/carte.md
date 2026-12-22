# E5 — carte des CancellationToken réellement raccordés

**PRÉPARATION SEULE.** Lecture du checkout courant
la racine du dépôt, sans adaptation de gel, mesure,
autocontrôle, Cargo, Docker, scénario ou fichier partagé/session modifié.
Les lignes sont celles de cette lecture ; les scénarios E4 sont distingués.

Le Cargo.lock courant nomme tokio-util0.7.19 (`Cargo.lock:4728–4731`). Dans son
API publique, clone partage la même annulation ; child_token reçoit celle du
parent mais ne l’annule pas en retour ; un enfant créé après annulation naît
annulé. Cela décrit les liens sémantiques, pas le nombre/layout des allocations
internes, ni leur libération mesurée.

## 1. Conclusion centrale : la façade reçoit le PARENT

- R est construit par `serve` : `CancellationToken::new()`
  (`apps/server/moli-os/src/main.rs:533`).
- `modules::start(&config,&hub,&cancel)` reçoit &R (`main.rs:557`).
- Dans start : C = `parent.child_token()` (`modules.rs:206`).
- **Facade::prepare(...,parent.clone())** reçoit R, **pas C** (`modules.rs:225`).
- HubMqtt/services/hôte local reçoivent C (`modules.rs:228–255`).
- Les pilotes natifs reçoivent R via spawn_driver (`main.rs:1405–1414`).

Il n’y a donc pas une branche enfant par Source native, ni une branche enfant
par DriverCtx/DriverShutdown dans ces constructeurs. L’unique child_token
explicite de ce raccord modules/core est celui de modules::start. Toute autre
hiérarchie plus fine serait une conception nouvelle, pas un fait du code.

```mermaid
flowchart TD
    R["R : serve.new, dans le processus core"] -->|"child_token : modules.rs:206"| C["C : stop de Running / modules"]
    R -. "handles clone, même état R" .-> RH["Facade, chaque Ingress.stop, superviseurs natifs, DriverCtx et DriverShutdown, watch, API/arrêt global"]
    C -. "handles clone, même état C" .-> CH["HubMqtt Actor, Gateway, Endpoints, Hub.owned_output, service worker, hôte local, service listener"]
    S["S_i : ObserverSession.closed.new indépendant"]
    M["M_j : Metadata.cancel.new indépendant"]
```

Flèche pleine = seul lien parent/enfant figuré. Flèches pointillées = détenteurs
d’un même état par clone/transfert, **pas** de nouveaux enfants.

## 2. R : construction, détenteurs et annulation explicite

| Bord | Opération réelle et détenteur |
| --- | --- |
| serve | R local après open_hub (`main.rs:532–533`). Hub::new ne reçoit pas R et n’a pas de champ global cancel propre. |
| Services métier ordinaires | Des clones de R sont passés à history/energy/housekeeping/brains/household selon configuration (`main.rs:544–568`, `:1043`, `:1100`). Ces sous-arbres ne sont pas tous inventoriés ici. |
| API/arrêt | router reçoit R.clone et graceful_shutdown reçoit R.clone (`main.rs:586–588`). graceful_shutdown sélectionne signal ou R.cancelled puis appelle R.cancel (`:1891–1900`). |
| Fin serve | R.cancel au retour de serving, avant stop de Running et jointures (`main.rs:590–610`). |
| Facade | Argument de prepare déplacé dans Facade.stop ; chaque Ingress reçoit stop.clone (`legacy/mod.rs:140`, `:168`, `:182–186`). Source n’a pas un champ token distinct : elle détient Arc<Ingress>. |
| Book Hub | Les Ingress sont stockées une fois dans le Hub et restent propriétaires de R.stop tant que leur Arc vit (`hub_facade.rs:143–157`, `hub.rs:528`). Un Hub conservé après fin de Facade peut donc garder ces clones de R. |
| Source fautive | Ingress.fail/stop_observations et débordement annulent R (`legacy/mod.rs:214–222`, `:245–248`, `:316–319`). Ce n’est pas une cancellation locale de Source. |
| Fin Facade actor | Attend Facade.stop.cancelled puis, en sortie, appelle encore facade.stop.cancel avant collecte (`legacy/actor.rs:31`, `:107–109`). |
| Permis natif staged | Stage clone self.stop=R et le capture dans le CommandPermit ; aucune création de token (`legacy/mod.rs:546–565`). Cet ancien permis peut prolonger la possession de R jusqu’à récolte réelle. |
| Watch applicatif | Chaque wrapper watch clone parent=R et le garde dans son futur. Une fin inattendue appelle R.cancel (`modules.rs:344–356`). shutting_down est un AtomicBool distinct, pas un token. |

L’ouverture du PIN et l’installation des handlers de signaux n’ajoutent pas un
CancellationToken enfant dans ce passage. Ils déclenchent le chemin d’arrêt
ci-dessus ; les handles de signaux ne sont pas des tokens R.

## 3. spawn_driver → DriverCtx → DriverShutdown : clones de R uniquement

`spawn_driver(...,cancel)` reçoit un clone de R du serveur. Il construit :

1. un `cancel.clone()` transféré à DriverCtx::new (`supervisor.rs:26–29`) ;
2. dans DriverCtx::new, `shutdown.cancel = cancel.clone()` puis `ctx.cancel =
   cancel` déplacé (`driver.rs:482–499`) ; les deux observent R ;
3. `shutdown = ctx.shutdown_signal()` clone DriverShutdown, donc encore R et
   le même Arc<ShutdownProgress> (`supervisor.rs:30–32`, `driver.rs:515–517`) ;
4. le futur superviseur capture son cancel original, le contexte et shutdown.
   cooperative_run prend des **références**, pas un nouveau token
   (`supervisor.rs:105–116`).

Aucun `CancellationToken::new` ni child_token dans ces constructeurs de
production. Les occurrences new plus bas dans driver.rs sont des tests.
Un pilote peut lui-même demander/cloner shutdown_signal ; ce sont des handles
supplémentaires du même R. On ne doit pas donner un nombre global fixe de
clones pour tous les pilotes à partir des seuls constructeurs.

`DriverShutdown` est une capacité de lecture de la cancellation (champs privés,
requested/deadline/collected), pas une autorité publique pour annuler R
(`driver.rs:55–87`). grace et ShutdownProgress ne sont pas des tokens. Une
grace Some ajoute une échéance diagnostique et conserve le même run pollé après
son dépassement (`supervisor.rs:113–141`), pas un enfant temporel.

`DriverCtx.next_command` et cancelled attendent R (`driver.rs:935–940`,
`:964–966`). `close_commands_on_shutdown` ferme le receiver seulement si son
shutdown a déjà observé R annulé (`:520–530`) ; il ne construit ni enfant ni
nouveau root. Les opérations timer/temporal/counter passent aussi des clones
de ctx.cancel aux propriétaires métier (`:681`, `:704`, `:761`). Leur détail
interne est hors inventaire principal E5.

Un échec ordinaire redémarre avec le même DriverCtx et donc les mêmes handles
R (`supervisor.rs:73–89`). Ce n’est pas une nouvelle génération de token.

## 4. C : enfant modules et ses détenteurs

| Objet | Transfert/clone de C |
| --- | --- |
| Running.stop | C créé ligne206, déplacé dans Running ligne270 ; Running.stop(self) appelle C.cancel ligne147. |
| HubMqtt.start | Reçoit C.clone (`modules.rs:228`). L’argument est déplacé dans Actor.stop après les clones suivants (`mqtt/mod.rs:196`, `:273`). |
| Hub.owned_output | `hub.hub_output(stop.clone())` (`mqtt/mod.rs:206`) ; Hub mémorise Some((Sender,C)) (`hub_facade.rs:91–103`, `hub.rs:522–526`). Le Rx export ne possède pas lui-même un nouveau token. |
| Gateway | Gateway::new reçoit C.clone puis le stocke (`mqtt/mod.rs:227–232`, `requests.rs:52–66`). Clone de Gateway clone ce même C ; Actor, Running, surfaces API et ObserverSession peuvent prolonger cette possession. |
| Endpoint, par Owner | stop:C.clone (`mqtt/mod.rs:235–252`) ; endpoint.run/process l’observent. Pas de nouveau child par Owner. |
| Capacité de commande admise | endpoint.module_send_register reçoit C.clone (`endpoint.rs:85–90`) ; Capability.stop le garde (`module_commands.rs:69–94`). HTTP permit le clone encore (`:127–130`). Une issue API ne prouve pas la disparition de ces handles acquis. |
| ServiceWorker | run reçoit C.clone (`modules.rs:230–234`). Sur cancellation il ferme/drain le receiver puis collecte les jobs ; pas de nouveau token par job dans ce chemin (`moli-modules/src/service_pool.rs:92–117`). |
| Hôte local fusionné | host.run reçoit C.clone si prepare_host a produit un hôte (`modules.rs:241–246`). host::run/run_report déplacent le même stop ; leurs boucles l’empruntent (`moli-modules/src/host.rs:17–45`). Aucun enfant par module créé ici. |
| Listener des services privés | serve reçoit C.clone s’il existe (`modules.rs:248–257`). Les tâches de connexion clonant boot/pool ne capturent pas un child_token nouveau (`moli-modules/src/services.rs:229–259`). |

ServicePool retenu dans Running est un propriétaire du canal de service ; il
ne remplace pas le token C et ne crée pas automatiquement un enfant.

### Annulations propagées par du code, pas par la seule arborescence

- owned_output saturé/fermé appelle **C.cancel**, pas directement R
  (`hub_facade.rs:109–116`). Actor.close_output fait de même
  (`mqtt/mod.rs:646–650`).
- Mais Actor.close_admission, voyant C annulé, appelle
  `native.stop_observations()` pour les façades (`mqtt/mod.rs:302–311`). Ces
  Ingress portent R et annulent donc R. C.cancel peut ainsi conduire à R.cancel
  **via cette passerelle explicite**, malgré la règle child→parent normalement
  absente. Ne pas attribuer cet effet à child_token lui-même.
- Watch peut aussi annuler R à la fin inattendue d’un worker. Le flag
  shutting_down évite ce déclenchement de watch lors de Running.stop ordinaire,
  mais ne transforme pas les stop_observations en enfants locaux.

La fin de Running, Actor ou Gateway n’efface pas le champ Hub.owned_output.
Tant que le Hub reste vivant, ce champ peut encore détenir C annulé. De même,
les capacités acquises ou les clones de Gateway encore vivants sont des
propriétaires distincts à détruire pour une mesure de collecte.

## 5. Racines indépendantes réellement créées dans le voisinage

Il ne faut pas les dessiner comme enfants de R ou C :

- À chaque Gateway.open réussi (borne32 sessions) :
  `closed=CancellationToken::new` (`requests.rs:98–125`). SessionState conserve
  closed.clone ; ObserverSession reçoit closed déplacé. ObserverSession conserve
  aussi un Gateway clone donc C. recv sélectionne les deux tokens
  (`:194–201`). Gateway.close annule explicitement tous les closed ; Drop de
  la session correspondante l’annule aussi (`:129–134`, `:242–250`).
- Metadata::new construit cancel.new (`mqtt/outbound.rs:27–48`) à chaque batch
  réellement créé. Actor.close_admission l’annule explicitement
  (`mqtt/mod.rs:314–316`) ; Snapshot peut également annuler le batch courant
  (`requests.rs:361–362`). Aucun enfant temporel automatique.
- Courtier local : MqttBus::start crée son closed root (`moli-courtier/src/lib.rs:120`),
  puis chaque Link a son closed.new (`:153`) ; Publisher conserve leurs clones.
  Ce sont les états de bus/lien, non les arrêts R/C.
- Lien TCP : TcpEvents::new crée closed.new (`moli-modules/src/link.rs:254`) ;
  publisher le clone et l’événement terminal/Drop l’annule. Pas un enfant C.

Cette liste explicite les racines rencontrées sur les trajets visés ; elle ne
prétend pas inventorier tous les tokens des intégrations optionnelles du produit.
Ni Named Wake/Notify, ni source generation, ni AtomicBool active/failed ne sont
par eux-mêmes des CancellationToken.

## 6. Frontière de processus : Master et hôtes externes

Le Master crée **son propre** stop.new dans son processus
(`apps/master/moli-master/src/main.rs:51–52`). Un hôte externe crée aussi son
stop.new (`apps/modules/moli-module-host/src/main.rs:15–24`) et réagit aux
signaux. Ils ne partagent aucun Arc Tokio avec R du core.

En groupé/isolé, les relations de supervision sont des processus/OS/liaisons
privées ; ce ne sont pas des liens child_token inter-processus. En fusionné,
l’hôte local passe bien par C comme indiqué plus haut. L’absence d’hôte de
modules portés ne supprime ni le C construit dans modules.start ni les clones
de R déjà confiés à la façade native.

## 7. Différence avec les runners privés E4 (et E3)

### E4, construction synchrone des canaux vides

`memory-native-e4/tool/e4_probe.rs` crée deux **nouveaux roots indépendants**,
un dans chaque scénario A/B (`:96`, `:135`). Pour chaque scénario :

- Facade::prepare reçoit stop.clone, chaque Ingress garde ce même root ;
- A : DriverCtx::new reçoit stop.clone (`:104`) et crée son second clone dans
  DriverShutdown. Aucun spawn_driver, shutdown_signal externe, run/poll/grace ;
- B : les Rx sont gardés bruts, aucun DriverCtx/DriverShutdown ;
- pas de modules::start, donc **aucun C=parent.child_token** ;
- pas de HubMqtt, Gateway, owned_output, endpoint ni sessions/Metadata ;
- e4_close_queue ferme seulement Rx, **n’annule pas stop** ; les phases E4
  font drop(stop), pas une preuve de propagation de cancellation.

E4 peut donc montrer une cohorte de construction de DriverCtx gardant ce root,
mais pas le sous-arbre produit C ni les waiters réels de cancellation.

### E3, scénario asynchrone du runner direct

Le runner appelle directement Facade::prepare et HubMqtt::start avec des clones
d’un même stop.new, puis spawn_driver avec ce même stop. Il ne passe pas par
modules.start et ne crée donc pas le C du produit. E3 a des futures/attentes
réelles, mais une topologie de tokens différente de celle de serve+[modules].
Ne pas recycler ses chiffres comme mesure déjà acquise du parent/enfant produit.

## 8. Périmètre de preuve pour la préparation E5

Séparer les opérations new(R), child_token(C), clone/transfert dans les vrais
constructeurs, construction DriverCtx puis clone DriverShutdown, et destruction
des propriétaires R/C. Ajouter une famille new indépendante seulement lorsqu’on
exerce effectivement Gateway.open/Metadata/link, en les nommant séparément.

Les waits `.cancelled()` empruntés, `.cancelled_owned()` éventuels et les drop
guards sont d’autres formes de possession ; aucun drop_guard ni cancelled_owned
n’a été trouvé dans les constructeurs principaux décrits. Les attentes réelles
peuvent introduire des waiters/futures et garder des ressources : ce n’est pas
la même mesure que les tokens non pollés d’E4. Aucun champ public n’expose leur
backing pour en déduire le graphe par une simple adresse de header.

Cette carte donne les opérations réellement appelées et les propriétaires ;
elle ne donne pas de taille/nombre interne de blocs, ni de preuve de libération
à cancel/clone/drop. Aucune hiérarchie individuelle de Source ni stratégie
nouvelle d’isolation n’est proposée ou autorisée ici.
