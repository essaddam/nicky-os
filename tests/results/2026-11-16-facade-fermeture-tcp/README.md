# #147 — addendum : peer_error pendant la fermeture TCP

**Qualification partielle, réserve d’intégration maintenue.** Les quatre signaux
initiaux ne portent pas leur erreur ni leur identité de peer. Un essai ciblé
instrumenté reproduit une erreur I/O réelle du peer Hub pendant sa fermeture :
reset lu côté serveur, après le flush local annoncé du client, sans Disconnect
décodé par le serveur et avant Stop du courtier. Cela ne classe pas
rétroactivement les quatre signaux initiaux comme normaux.

Aucun correctif de transport ou de cache n’est appliqué par ce diagnostic.
Le gel du candidat cache d41bbf71… et les anciens rapports/rouges restent intacts.
Le présent addendum corrige leur périmètre de lecture sans réécrire leurs octets.

## Toutes les occurrences déjà acquises

L’inventaire vérifie par SHA les six logs du gel du candidat ; leurs extraits
publics ne sont pas de nouvelles exécutions. Quatre signaux distincts existent :

| Run figé | Ligne du log complet | Chronologie visible |
| --- | ---: | --- |
| Rouge initial `read-cache-fix-v1-red-20261116-1794853978519600000` | 210 | Entre les résultats queued/Merged et queued/Grouped ; version sans BEGIN/CLOSE, attribution précise limitée |
| Vert intermédiaire `read-cache-fix-v1-green-20261116-1794854524010177000` | 44 | Après CLOSE_BEGIN de queued/Isolated, avant son résultat collecté Ok |
| **Rouge final** `read-cache-fix-v1-final-red-20261116-1794854777441988000` | **11** | Après CLOSE_BEGIN de allowed/Grouped, avant son résultat collecté Ok |
| **Rouge final**, même run | **45** | Après CLOSE_BEGIN de queued/Isolated, avant son résultat collecté Ok |

Les lignes 6 et 37 du rouge public correspondent aux deux occurrences du rouge
final. Le **vert final** est à zéro signal ; le rouge final ne l’est pas. La
formule antérieure « le run final ne porte pas ce signal » doit se lire « vert
final » et ne lève aucune réserve. Le signal n’est donc pas limité aux seuls
intermédiaires. [L’inventaire](occurrences.json) donne les SHA et contextes.

Les préfixes stdout du harnais de tests peuvent s’intercaler avec les marqueurs
stderr. Sans marqueur BEGIN/CLOSE dans le rouge initial, sa seule ligne voisine
n’établit ni l’identité d’un socket ni l’état Stop. Même dans les autres logs,
CLOSE_BEGIN ne signifie pas Stop du serveur.

## Sens du signal et portée de la collecte

Dans serve_tcp, une tâche peer retournant Err ordinaire est rejointe et classée
backpressure si son type BoundedIngress est reconnu, sinon **peer_error**. Cette
catégorie confond erreur de lecture, EOF, erreur d’écriture, protocole ou autres
causes ; elle n’identifie pas le peer. Elle n’active pas le champ failed global
et n’annule pas Stop. Un panic de tâche ou une erreur d’accept a un autre chemin
fatal. Le drain final rejoint les tâches sans propager chaque Result : un retour
serve_tcp/collecte Ok ne prouve donc pas une absence d’erreurs de peers.

Un vrai Packet::Disconnect décodé provoque la sortie normale de la boucle peer.
Une lecture retournant zéro produit au contraire MQTT closed ; un reset lu
retourne son erreur I/O. Un write sortant pourrait aussi produire un reset ou
BrokenPipe : il faut distinguer ces chemins, pas les déduire du seul label.

Après sortie d’un peer Module ayant des générations connues, le serveur tente
un Lost local ; ce résultat est ignoré et ne prouve pas son traitement par le
Hub. La réception d’un paquet client durant flush_disconnect n’implique pas
qu’Actor.packet le traite : le nettoyage ignore les événements autres que le
signal Disconnect attendu. Aucun Lost n’est déclaré livré par cet addendum.

## Ce que prouve flush_disconnect

Versions exactes lues : rumqttc 0.25.1 et les sources du candidat. L’événement
Outgoing::Disconnect est créé avant I/O dans State, mais la branche sortante de
EventLoop attend write/feed puis flush réseau avant de rendre l’événement.
Le fast path d’événements déjà en file exige également de conserver le même
poll, ce que fait TcpEvents sur ce chemin sans erreur préalable.

Ici, le retour Ok du client atteste donc le flush local sur la connexion
existante. Il ne prouve ni le décodage serveur de Disconnect, ni un accusé
applicatif, ni la collecte de la tâche distante. Le protocole ne fournit pas
un ACK MQTT de Disconnect. Ce diagnostic n’assouplit aucune garde de nettoyage
et ne reconnecte jamais pour terminer un flush échoué.

## Un seul essai synthétique ciblé

Les logs initiaux étant insuffisants, une copie distincte du candidat a reçu
[l’instrumentation](instrumentation.patch) : contextes sur read_packet,
link.recv et write sortant ; peer/role/tâche, réception de Disconnect, Stop et
résultat ; marqueurs client et ordre de collecte du Rig. Les branches, opérations,
attendus, capacités et délais sont inchangés. Les tokens et contenus de paquets
ne sont pas imprimés. Les écritures de diagnostic et les contextes d’erreur
peuvent perturber l’ordonnancement : ce montage est distingué du cas initial.

Le test exécute deux sous-cas dans le placement TCP du Rig, sans campagne large :
fermeture sans activité métier, puis situation queued déjà associée au signal.
Il ne refait pas la suite de cache ni un fullcheck. Tous les noms/points sont
fictifs, aucun appareil ou compte réel.

```sh
export CARGO_TARGET_DIR=/target/private-peer-close-qual-v1
cargo test --locked --offline --manifest-path /evidence/peer-close-qual-v1/sut/Cargo.toml -p moli-runtime --lib peer_close_diagnostic_once -- --nocapture --test-threads=1
```

Reçu `peer-close-qual-v1-20261116-1794856053005110000` : code 0,
un test / deux sous-cas, 92,40 s avec compilation ; corps du test 0,36 s.
Le succès signifie que le diagnostic et les collecteurs ont terminé, **pas
que peer_error a disparu**. L’essai en produit effectivement un.

### Sous-cas sans activité

Les clients Module puis Hub annoncent leur signal local Disconnect. Le serveur
décode les deux Disconnect et les deux tâches finissent Ok, Stop=false. Le Rig
rejoint ensuite le courtier et termine Ok.

### Sous-cas queued

La [trace](essai-traces.log) établit cet ordre :

1. Assertions de données terminées Ok ; début de fermeture du Rig.
2. Arrêt du lecteur natif ; client Module : signal local Disconnect, retour Ok.
3. Serveur proof_native, tâche 5 : Disconnect reçu, résultat Ok, Stop=false.
4. Lecteur natif rejoint ; fermeture du lien Hub ; client Hub : signal local
   Disconnect puis retour Ok ; marqueur Hub fermé côté Rig.
5. Serveur proof_hub, tâche 4 : Err avec contexte **diag_read_packet** et
   **Connection reset by peer (os error 104)** ; Stop=false et
   disconnect_received=false. Le serveur émet ensuite le peer_error générique.
6. Le Rig déclenche Stop du courtier, rejoint son thread puis termine Ok.

L’erreur observée est donc un reset en **lecture du peer Hub**, fatal pour cette
connexion, non fatal pour la boucle globale du courtier, pendant une fermeture
client déjà engagée. Ce n’est pas un write BrokenPipe ni un Stop déjà sélectionné
dans cet essai. Les logs ne déterminent pas le mécanisme noyau qui produit le
RST : des données non lues ou une autre course de socket restent des hypothèses.
Pas de capture réseau ni preuve de Lost reçu par l’acteur ; ne pas les inventer.

## Effet métier et conclusion sur l’intégration

Les assertions du scénario sont terminées avant la fermeture ; capture sans
perte et collecteurs du Rig sont Ok. Aucun nouvel ordre n’est émis par le test.
Aucun défaut métier, replay d’ordre, reconnexion ou perte de garde n’est observé.
Ce faible périmètre ne prouve pas les garanties d’un ordre réel acquis pendant
une rupture, ni l’innocuité générale de tous les resets de production.

La nouvelle observation explique **un chemin concret** pouvant générer le
label. Les quatre anciens signaux restent sous-déterminés : ils ne donnent ni
l’erreur, ni le rôle, ni la réception du Disconnect. L’instrumentation rend le
chemin rejouable mais le phénomène est soumis à l’ordonnancement ; une occurrence
n’est ni une fréquence ni une preuve qu’il apparaîtrait à chaque exécution.

**Recommandation : ne pas lever la réserve ni intégrer sur cette seule base.**
L’Architecte doit relire le diagnostic et décider quelle qualification de
fermeture est nécessaire avant intégration. Aucun défaut d’un lot clos n’est
démontré par cette observation : la provenance du code est connue, pas une
violation de ses garanties. Si un correctif de fermeture/observabilité est requis,
le faire suivre dans un lot dédié ; ne pas le glisser dans le correctif cache.

Provenance lue sans mutation : flush initial e96f913, journalisation/récupération
3b4c211 ; conservation du poll 5784186 (#167), token fermé fb0f7e3 (#168).
Ces références ne sont pas une attribution causale à #167 ou #168.

## Pièces et limites de conservation

Le [reçu public](recu.json) est un extrait sans chemins du poste et porte le SHA
du reçu privé original. [Source/provenance](source-provenance.json) donne les
quatre fichiers avant/après instrumentation. Le candidat en revue conserve son
SHA d41bbf71… inchangé.

Gel séparé `freeze-peer-close-qual-v1-20261116/manifest.json`, SHA
`0859116e1d2f0ed45860c902a5e3d189b1e4c9e5985ef5ffc45aa496bcb2993c`.
Il contient entrée de source, instrumentation, logs/reçu, inventaire complet et
lecture statique. Les anciens gels/rapports/rouges ne sont pas modifiés. Aucun
transport de production, seuil/délai/attendu, source/configuration partagée,
commit, push, stash, pull ou fetch modifié/exécuté.
