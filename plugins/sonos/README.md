# Sonos

- UPnP/SOAP (`AVTransport`, `RenderingControl`) sur 1400, interrogé toutes les 2 s.
- Annonces : Piper en local (Wyoming), puis clip audio par l'API WebSocket locale (1443),
  comme le faisait le script HA `announce_sonos` (la musique baisse puis revient).
- Pas de fixture : les tests lisent du SOAP et du DIDL écrits dans le code.
- Vérifié sur une Sonos Beam.
- Reste : pas de groupes Sonos, pas de découverte SSDP.


## Sous-lot SOAP gardé — accepté de phase

Les commandes `playing` (Play/Pause), `volume` et `mute` gardent la demande
et son permis jusqu'au dernier handoff HTTP. La ligne commune OrderLine
limite à quatre demandes, résultat retenu compris, FIFO et une en vol.
L'envoi et la relève des quatre lectures SOAP sont des futures possédées ;
la réception, les refus/échéances et quiet/TTL4h restent servis pendant les
attentes réseau. Une relève commencée avant un succès RPC est écartée pour
préserver l'état acquis. L'identité reste l'UDN : init en attente ou commande
visant une identité en cache différente est refusée, sans DeviceId host inventé.

Le helper additif `moli-net::upnp::soap_once_guarded` réutilise le constructeur
SOAP historique, une requête/aucun retry, budget min4s/reste de deadline,
MAX_BODY et un callback synchrone après connexion/handshake. Il relit la
deadline avant/après le callback ; le permis marque conservativement la
remise. Aucun await entre garde finale et handoff. Les réponses brutes
permettent de conserver une faute SOAP explicite et l'incertitude après
émission. L'ancien soap conserve signature, format et comportement.

Le succès RPC acquis publie son état même si l'appelant est parti ; une
erreur tardive devient notice. Pas état positif sur simple entrée en file,
ni rejeu après réponse perdue. Bootstrap describe/pin est sélectionné à côté
de la réception, avec ScopedSecrets et politique de pin existante sans reset.
L'arrêt normal ferme la ligne et acquiert le résultat borné de l'envoi actif.
Le Drop superviseur et l'abort de tâche HTTP interne ne garantissent pas un
join global ; aucun contrat runtime général nouveau n'est adopté.

Les tests du sous-lot utilisent exclusivement HTTP127.0.0.1:0, portinjecté
avant connexion, XML/UDN fictifs et pin injecté. Pas port1400, découverteSSDP,
UDP, TTS/WS/coffre/appareil ou compte réel. Seuls les filtres sonos_soap_
sont exécutés ; les parseurs et scénarios acquis restent conservés.
## Annonces — commande bornée, candidat à relire

Le propriétaire a choisi « Commande bornée » : une annonce garde la demande et
son délai existant jusqu’à la remise de loadAudioClip. Il n’y a plus d’acquittement
immédiat de mise en file promettant une lecture différée. File, synthèse Piper,
connexion et préparation WS trop lentes entraînent un refus avant émission.
Le texte reste limité à500caractères ; trois places au total, travail actif et
résultat encore détenu compris, FIFO et une future possédée. STALE30 reste un
plafond historique et ne prolonge jamais l’échéance de la demande.

Le vrai permis est relu au dernier handoff texte. Un quiet activé invalide
les annonces déjà admises avant remise, même s’il est ensuite levé. Réception,
SOAP4, quiet/TTL4h et arrêt restent sélectionnés pendant les attentes. Aucun
job détaché par annonce, aucun rejeu après perte de réponse ou reconnexion.
Le clip garde le lecteur/UDN et son repliURL existants, l’empreinte de certificat,
le volume et les messages de protocole existants. Le média garde son cache5min.
La musique et son volume sont restaurés par l’enceinte ; aucun RPC de restauration
n’est ajouté et une annulation après remise ne promet pas de l’arrêter.

Le reply positif constate une réponse RPC d’acceptation, jamais la mise en file
ou une lecture physique. Le suivi recherche un DONE du même identifiant de clip ;
une erreur, un événement étranger ou une écoute sans confirmation ne vaut pas
« joué ». Identifiant absent : lecture non confirmée. Les issues après remise
restent acquises sous borne réseau/suivi même si le caller part ; erreurs tardives
et acceptations acquises après disparition du reply restent en notice.

Les coutures privées simulent TTS/pin/sessionWS ; seul le bootstrap/poll de test
utilise HTTP127.0.0.1:0. Le helper texte est exercé avec un AsyncWrite duplex.
Pas d’enceinte, TLS public, Piper, coffre ou WebSocket réel qualifié. L’arrêt
normal ferme la file et récolte l’issue remise ; Drop superviseur et l’abortHTTP
interne restent distincts, sans garantie de join global ou de retour physique.
Ce candidat annonces attend ses ciblés et une revue indépendante. Sonos entier
reste restant,5/17pilotes vérifiés de phase ; #93 et #119/Linux restent ouverts.
