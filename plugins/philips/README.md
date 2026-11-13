# Philips Android TV (JointSpace)

- API JointSpace en HTTPS 1926, authentification digest (vérifiée sur l'exemple de la
  RFC 2617), Wake-on-LAN pour allumer.
- Origine : rien de noté. Les identifiants d'appairage viennent d'ailleurs (le pilote
  n'appaire pas) ; `pilotes.md` : « à vérifier, probablement repris de HA ».
- Pas de fixture : aucune réponse de la télé gardée dans les tests.
- ⚠️ Identité = l'adresse `host` : un changement d'IP créerait un nouvel appareil.
- **Côté Android** (`moli-androidtv`, module `android.rs`) :
  - Android TV Remote v2 (TLS 6466, certificat client) : appli au premier plan (point `app`,
    que JointSpace ne connaît pas sur une Google TV) et ouverture d'une appli (écrire `app` :
    paquet Android → `market://launch?id=…`, ou un lien). Appairage **repris de HA**
    (`androidtv_remote_cert.pem` / `_key.pem`, secrets `atv_cert` / `atv_key`) : la télé fait
    confiance à ce certificat, rien à ressaisir.
  - Google Cast (TLS 8009, rien à appairer) : `media_app`, `media_state`, `media_title`,
    `media_subtitle`, `media_image`, `media_duration`, `media_position` ; `media_control`
    (play, pause, stop).
  - Un ordre donné pendant que la connexion est coupée n'est jamais rejoué à la reconnexion
    (refusé tout de suite, file vidée à chaque connexion).
- Vérifié en vrai le 4 oct. (sonde en lecture) sur une Philips Google TV : elle accepte le
  certificat de HA, dit allumée et le volume ; Cast répond et donne le même programme que HA.
- Reste : l'appairage JointSpace ; une identité stable (numéro de série) ; appairer Android
  TV Remote depuis Moli (port 6467, code à l'écran) pour une télé que HA n'a pas connue.

## Sous-lot JointSpace connecté

Les commandes JointSpace connectées passent par `OrderLine` : quatre appelants
au plus, FIFO et une commande en vol. La boucle détient une future d'envoi et
une de relève HTTP ; elle reçoit et entretient les échéances pendant leurs
attentes. Le permis commun et l'instant absolu suivent les GET préalables,
l'authentification et la connexion jusqu'au callback de
`PinnedHttps::send_once_guarded_with_challenge`.

Une réponse perdue n'entraîne ni répétition d'écriture ni touche Standby de
secours. Ce repli reste possible après un refus explicite d'opération non
supportée (404/405/501). Un 401 explicite fournit le challenge du POST
protégé lui-même avant une nouvelle tentative autorisée ; une erreur ambiguë sort
immédiatement. Une réponse acquise après émission reste conservée.

Les tests utilisent le vrai Hub et les branches JointSpace avec un serveur
HTTP local et des identifiants fictifs. Le calcul Digest garde son témoin
RFC ; le TLS épinglé est recoupé dans le chemin natif, sans qualification
matérielle nouvelle. La tranche Android Remote est décrite ci-dessous ;
Cast reste hors de ces garanties. Aucun
broadcast UDP ou appairage réel n'est exécuté pour ces régressions.


## Réveil sous commande bornée

Le réveil conserve la demande et son permis jusqu'à son échéance existante
(5 s par défaut au Hub, avec la marge de réponse d'`OrderLine`). Un seul
burst est autorisé : trois tours espacés de 150 ms, soit 12 datagrammes
pour une adresse IPv4 et 6 sinon. Chaque poll de disponibilité UDP et chaque
remise vérifient le permis après le bind et les délais. Les tests remplacent
toutes les destinations par des sockets éphémères sur `127.0.0.1` avant toute
émission ; ils n'utilisent jamais le broadcast de production.

Le burst et la lecture déclenchée de `powerstate` partagent la file JointSpace
(quatre appelants, FIFO, une commande en vol). Ils sont détenus par la boucle,
qui continue de recevoir, de refuser la saturation et de répondre aux échéances.
Si la télévision répond à temps en veille, un seul `On` accepté est tenté par
le transport gardé ; un 401 explicite conserve la négociation Digest déjà
vérifiée. Une réponse perdue ne rejoue pas l'écriture. Toute nouvelle commande
`Off` invalide le réveil antérieur, jusque dans le dernier callback HTTP.

Après réponse, abandon, révocation ou échéance, aucun nouvel UDP/`On` ne peut
partir. Le suivi de 45 s est passif ; son expiration dispose d'une branche
indépendante des lectures. Une issue après émission partielle indique un
réveil ou écran non confirmé, jamais l'assurance que rien n'est parti.
L'arrêt abandonne les futures détenues et ferme la file, sans travailleur
WoL détaché. Le réveil initié par une appli utilise le permis de cette demande ;
le lancement Remote suit désormais sa propre ligne bornée sans prolongation
de cette demande. Cast et son lifecycle restent à migrer séparément.

Les régressions simulées couvrent abandon/révocation avant remise et après
un paquet, expiration au bind et en cours de burst, comptes et contenu des
paquets, retour dans/hors délai, `Off` devant `On` retenu, réponse perdue,
réception pendant une relève lente, saturation et arrêt. Elles ne qualifient
ni la disponibilité Wi-Fi d'une télévision réelle, ni son écran physique,
ni le TLS/Hyper, ni Android. Philips reste incomplet dans la matrice #93.


## Android A : Remote Launch et Text bornés

Remote utilise maintenant la session tracked existante, avec une seule
connexion. Sa ligne `OrderLine` compte quatre demandes logiques, résultat
ou attente de refus compris, avec une future d'exécution détenue par la boucle.
La ligne JointSpace/WoL conserve ses quatre appelants et peut encore détenir
un résultat déjà répondu jusqu'à la collecte de sa future : la borne
conservatrice combinée est donc de neuf réservations logiques (quatre
Remote, quatre appelants JointSpace/WoL et ce résultat résiduel au plus).
Le FIFO est propre à chaque ligne ; le passage d'une appli
de WoL à Remote conserve sa `CommandRequest` et son échéance d'origine.
Remote indisponible : refus, aucune intention conservée pour `Ready` ou une
reconnexion. Les anciens Pending60 et réessais après réponse ont disparu.

Le permis et une génération de connexion capturée à l'admission suivent
chaque paquet. La variante additive `TrackedOrder::new_guarded` relit la
garde à chaque poll avant le premier octet, immédiatement avant `poll_write`.
`new` garde son hook neutre historique. Ni les vérifications d'abandon ni
l'entrée en file ne marquent l'émission. Un hook autorisé suivi de `Pending`
reste une remise potentielle : l'adaptateur conserve le bit émis et répond
« non confirmé » même si aucun octet n'est finalement observé. Après les
premiers octets, il conserve le receiver et l'acquisition bornée du résultat,
y compris si l'appelant est parti ; un échec devient une notice.

Text suivi d'Enter occupe une réservation logique. Les paquets sont
séquentiels, sans autre demande Remote entre les deux, et chacun est gardé.
Text remis puis Enter perdu ou refusé : résultat partiel/incertain, jamais
réémission du texte. Pour Launch, la seconde variante de lien exige le refus
exact du lien courant décodé par le protocole, dans la même demande et la
même génération. Une sous-chaîne ou une réponse ambiguë ne déclenche aucun
repli. Le délai de silence d'une seconde commence après `Delivery::Sent`.
Ce succès dit uniquement que le transport n'a pas reçu de refus corrélé ;
seule une observation `App` publie une application affichée.

Le parent Remote est une future possédée et pollée par la boucle, sans parent
ou forwarder Remote détaché. La génération est invalidée avant reconnexion,
les événements sont marqués de cette génération et les anciens événements
n'actualisent pas l'état. La persistance du pin TOFU est une future bornée
sélectionnée avec les commandes ; elle ne bloque pas leur admission.
La fermeture normale ferme admission/génération, acquiert le résultat borné,
ferme le sender puis laisse `tracked_stream` sortir et attendre son lecteur.
Le Drop imposé par le superviseur peut interrompre ce chemin : le lecteur
est alors aborté par son propriétaire, sans promesse de join asynchrone avant
le retour du superviseur. Ces deux cas sont testés séparément.

Les nouvelles preuves utilisent le vrai Hub et des flux duplex, sans TLS,
appairage, compte ou appareil. Les limites de disponibilité sont retenues
par un writer synthétique ; l'attente de coffre utilise une future injectée,
sans écrire dans le coffre. Les régressions UDP précédentes restent confinées
à la boucle locale. Le test de refus exact traverse le décodeur protobuf.
Les générations sont celles observées par le parent ; le protocole Remote
ne fournit pas d'identifiant de requête pour distinguer deux refus distants
identiques. Cast, `media_control`, ses générations et sa collecte restent
la tranche B incomplète, sans changement d'autorité Audio ni conformité
Philips globale. Aucun essai physique n'est déduit de ces tests.


### Continuité de l'issue entre WoL et Remote

Une demande d'application peut avoir déjà émis son réveil avant son admission
Remote. La boucle garde désormais le **vrai premier SendPermit**, après la fin
de sa future WoL, et le transfère avec la même CommandRequest. L'API additive
`OrderLine::push_continued` conserve ce permis jusque dans la file suivante.
La preuve d'émission est partagée ; aucun nouveau bit vide, marquage à
`try_send` ou délai renouvelé n'est créé pour contourner un refus Remote.

La continuation vérifie l'identité par les pointeurs reply/claim et le point.
Elle conserve la politique vivante et réduit la deadline au minimum des trois
bornes (ancien permis, demande, cible), sans retirer deux fois la marge.
Une identité incompatible rend toutes les possessions, sans réponse ni
transfert de preuve. Une demande valide expirée ou abandonnée reste
classifiable avec sa preuve antérieure. L'ancien `push` reste disponible.

Capacité, manque de temps, expiration/abandon en file, fermeture, échéance
en vol et refus locaux Remote conservent tous l'issue partielle après WoL.
Un ordre Remote seul réellement non émis garde sa classification initiale.
Les régressions composent les coutures existantes : UDP intégralement
loopback, HTTP local avec On observé, Remote duplex retenu avant son hook.
Elles couvrent la génération invalidée, le délai/fermeture de file, la
saturation/admission indisponible, le minimum de temps et la notice après
départ caller. Elles ne qualifient toujours ni TLS, ni télévision réelle,
ni Cast B ; les bornes et limites d'arrêt déclarées ci-dessus demeurent.


## Cast B : média gardé, candidat en revue

La voie Play/Pause/Stop rejoint la ligne Android commune : quatre demandes
logiques Remote+Cast au total, résultat actif compris, une seule exécution
et FIFO. Le plafond conservateur combiné avec JointSpace/WoL reste neuf.
`media_control` garde la demande, le permis et la deadline jusqu'à la réponse ;
le succès de `try_send` ne vaut plus réponse à l'utilisateur. Les protections
et preuves cumulées A/R1 sont conservées, sans nouveau contrat partagé.

Cast utilise une seule connexion `tracked_receiver_stream`. La demande
capture la génération de connexion et celle des changements média observés
par le natif ; `Playing` reste un affichage sans identité transport/session.
Le dernier hook compare ces générations/readiness puis `begin_send` à chaque
poll avant le premier octet. Un Pending ne mémorise aucun droit. Une remise
potentielle reste incertaine si la deadline/revocation arrive avant tout octet.
Après émission, le receiver et le résultat corrélé restent acquis sous la
deadline même si l'appelant part ; les échecs tardifs deviennent des notices.

Les identités et corrélations sont celles du transport natif : source,
namespace média, requestId et mediaSessionId. STOP seul peut acquitter un
`MEDIA_STATUS` corrélé dont `status` est explicitement vide. Un vide spontané,
étranger, mal formé ou le champ absent ne suffit pas ; PLAY/PAUSE n'ont pas
cette exception. Un refus corrélé reste refus, une réponse perdue reste non
confirmée, aucun ordre n'est réinjecté à la reconnexion. Les métadonnées
viennent des observations, jamais d'un succès optimiste de Delivery.

Le numéro média avance quand `observe` TRAITE une trame. Une trame reçue par
le reader mais encore en file pendant `write_packet.await` n'est pas déjà
observée : le test dédié constate que l'ordre peut partir avec l'ancienne
session puis devenir incertain lorsque le changement est traité. Aucune
invalidation universelle des bascules distantes pendant writer.await n'est
promise. Une bascule traitée avant remise interdit l'ancien ordre.

Le parent Cast est une future possédée et pollée, sans forwarder détaché.
Le job CAST_PIN borné est sélectionné séparément d'ATV_PIN et de la réception ;
TOFU conservé sans reset. Les canaux restent finis : orders1, frames16,
événements16, volumes8 et Up partagé32. Seuls `ReceiverOrder::Media` sont
construits ; les observations volume sont drainées sans émission Volume/Mute
ni publication sur les points possédés par JointSpace. Aucune nouvelle
activation/réservation du Cast générique ou autorité Audio n'est introduite.

La fermeture normale ferme admission/générations, acquiert le résultat actif,
ferme les senders et continue parents/drains jusqu'au retour réel des sessions
et `ReaderTask.close` (abort puis await). Le budget inclut la deadline restante
et les pas protocolaires existants bornés à 4 s. Le test couvre connect,
writer, protocole et publication Up bloqués. Le Drop forcé du superviseur
reste séparé : flux libéré et lecteur aborté, aucun join global affirmé.

Les nouvelles régressions utilisent Hub et duplex, pas TLS/appareil/coffre
réels. Le pin lent est une future injectée, le writer une barrière synthétique.
Le rouge utilise une passerelle TEST-ONLY : les ordres bruts legacy entrent
sans contexte de caller dans le codec tracked existant, sans copie du codec
ni qualification de l'ancienne session TLS. Le reçu final cible Cast+Remote
sans les suites UDP. Les passages intermédiaires larges ont aussi rejoué les
anciens cas WoL en UDP loopback ; ils restent distincts, sans nouveau test
physique, broadcast ou campagne de qualification. Ce candidat attend la QA
et le bilan Philips ; #93 et ses préalables d'intégration restent ouverts.
