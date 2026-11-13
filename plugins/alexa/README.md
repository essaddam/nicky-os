# Enceintes Amazon Echo (Alexa)

Moli pilote les enceintes Echo d'un compte Amazon comme ses autres enceintes : musique par
recherche (« du jazz », « la playlist Apéro », « France Inter »), lecture et pause, volume, une
phrase dite, une annonce, une commande Alexa. Les groupes multi-pièces de l'appli Alexa
apparaissent comme des enceintes : la musique y joue partout à la fois.

**À savoir avant de l'installer.** Amazon ne propose aucune interface officielle pour piloter
la musique des Echo. Moli utilise celle de l'appli Alexa, comme le font Home Assistant (Alexa
Media Player), ioBroker et Node-RED : elle peut changer ou cesser sans préavis.

## Connexion

Depuis le tableau de bord (Système, carte Alexa) : un bouton ouvre la vraie page de connexion
d'Amazon ; on s'y connecte (mot de passe, code de vérification, captcha : tout se passe chez
Amazon, Moli ne voit jamais le mot de passe) ; la page finit sur une page d'erreur « introuvable »
dont l'adresse commence par `https://www.amazon.com/ap/maplanding` : c'est normal, on la copie et
on la colle dans Moli. Moli s'inscrit alors comme un appareil du compte (« Moli » dans la liste
des appareils Amazon) et garde un jeton chiffré dans son coffre. Le code de la page expire en
quelques minutes : coller l'adresse sans attendre.

Conseils : se connecter depuis un ordinateur (sur un téléphone où l'appli Alexa est installée,
elle peut intercepter la fin de la connexion) ; une double authentification par appli est plus
sûre qu'un code par SMS.

## Configuration

```toml
[[driver]]
id = "alexa"
kind = "alexa"
[driver.options]
domain = "amazon.fr"   # le site Amazon du compte : amazon.fr, amazon.de, amazon.com…
music = ""             # le service par défaut : vide = celui du compte (AMAZON_MUSIC, SPOTIFY, DEEZER, TUNEIN…)
```

## Ce que Moli voit

| Point | Sens |
|---|---|
| `playing` ✎ | lecture en cours (vrai) ou en pause |
| `volume` ✎ | 0 à 100 (pas pour un groupe : ses membres ont le leur) |
| `title`, `artist`, `state` | ce qui joue |
| `play` ✎ | une recherche musicale, jouée avec le service du compte |
| `say` ✎ | une phrase dite (250 caractères au plus ; un groupe : par chaque membre) |
| `announce` ✎ | une annonce (son d'annonce, puis la phrase ; à activer sur l'Echo) |
| `command` ✎ | une commande Alexa écrite, comme si on lui parlait |

## Limites

- Pause et lecture ne marchent que si la musique vient d'Alexa (pas de Spotify Connect lancé
  depuis un téléphone).
- Un changement de mot de passe Amazon peut obliger à refaire la connexion.
- L'état de lecture est relu toutes les 30 s.
- L’adresse collée à la connexion reste privée : elle atteint le pilote,
  mais ses valeurs d’audit et d’approbation publiques sont masquées. Les anciennes
  traces sur disque demandent une [procédure séparée](tools/README.md).
- La commande Alexa libre (`command`) porte la sémantique `Control` : un agent
  ou le tableau de bord sans session humaine demande une approbation. Le volume,
  la lecture, les phrases dites et les annonces conservent leur garde habituelle.

## Transport possédé #93 — candidat non exécuté

Le candidat raccorde les appels d’authentification, de session, de relevé et de
commande à un client HTTP explicite. Les anciennes fonctions web de moli-net
conservent leur chemin ; aucun contexte ambiant ne les intercepte. Headers,
cookies/CSRF, PKCE, parsing, formats de groupes et protections #84/#85 restent
ceux du pilote. Un401/403 renouvelle la session technique sans rejouer l’ordre.

La file métier est FIFO64, actif et résultat non récolté compris (budget
existant du Hub). Une tâche de commande, une de maintenance et une de cycle de
compte au plus sont possédées ; les échéances et refus restent servis pendant
leurs attentes. Les demandes capturent une vue liée à une époque ; une révision
des appareils/groupes retire l’ancienne époque et ses demandes non terminées.
Les relevés sont coalescés, servis à tour de rôle et publiés un appareil à la fois.
Les périodes30s/120s/30min, renouvellement4jours et backoffs existants restent.

La nouvelle opération HTTP garde le socket sous TLS à chaque poll write/flush,
y compris les émissions depuis la lecture TLS. Hyper reste l’unique codec HTTP.
Un témoin compte les octets de l’unique frame sortante à corps fixe réellement
acceptés et ne publie Full qu’après son flush TLS réussi. Il ne confond ni body
consommé, enqueue, réponse précoce ou timeout avec cette preuve. La connexion et
la réponse vivent dans la future possédée, sans driver Hyper détaché ni retry.
La marge R du Hub est absolue ; un Full/une réponse déjà acquis ne sont pas
supprimés parce que le caller est parti. Full local ne vaut pas effet physique.

La connexion du compte et les écritures/effacements de son coffre restent aussi
possédés ; une erreur de stockage est conservée, et un effacement absent reste
Ok(false). Un timeout/Drop ne prouve pas l’annulation d’une écriture déjà engagée.
La destruction forcée du superviseur ne promet pas de join universel ; les
connexions natives sont clôturées/fencées, sans prétendre rappeler leurs octets.

Les témoins du vrai chemin passent par le vrai Hub et Hyper sur des pairs duplex
privés, avec données fictives. Ils ne négocient pas TLS réel et ne qualifient ni
Amazon, compte/coffre réel, Echo, firmware ou performance terrain. Les huit anciens
modèles génériques restent historiques, sans remplacer ces témoins raccordés.
**Aucun nouveau programme n’a été compilé, formaté ou exécuté dans ce mandat.**
Le candidat attend une allocation groupée de contrôles et une revue indépendante ;
Alexa n’est pas encore classé comme phase transport acceptée de #93.
