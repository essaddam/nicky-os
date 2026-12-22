# Résultat natif et verdict endpoint — proposition privée v3

**Proposition non exécutée, sans autorisation de production.** Lecture des
sources uniquement ; aucun test de ce modèle lancé. Le protocole proposé
préserve l’arbitrage actuel ; il ne prétend pas rendre une erreur de taille
arbitraire compatible avec n’importe quel maximum local/global restant. Aucun maximum numérique n’est
fixé par ce document.

## Propriété à conserver exactement

Il faut distinguer trois objets : résultat structuré natif `R: Result<(),
CommandError>`, issue MQTT `I: Issue`, réponse de l’appel API/journal `A`.
`I` n’encode pas les variantes/détails de `CommandError`.

La règle de `endpoint::reply_collected` (`endpoint.rs:151–173`) est :

| Résultat exact disponible au point de finalisation | Verdict endpoint | Réponse candidate à l’appel original |
| --- | --- | --- |
| `Ok(())` | `Uncertain` | `reply(command, Uncertain)` : erreur API, **jamais succès** |
| `Ok(())` | autre issue | `Ok(())` exact natif, selon le code actuel |
| `Err(e)` | toute issue, y compris Uncertain | `Err(e)` original, variante et contenu préservés |
| Aucun résultat exact disponible | toute issue | Mapping générique `reply(command,I)` |

La règle se déclenche **après** `wait_result` ou le verdict de non-remise ;
`complete_route` passe avant la réponse originale (`endpoint.rs:111–130`).
Le résultat natif seul n’est donc jamais une autorisation de répondre à l’API.
**Même `Err(e)` attend le verdict.** Le délivrer directement à son arrivée peut
battre l’échéance ou un retrait, et modifier réponse/journal.

Une erreur structurée n’est pas remplaçable par un texte équivalent :
`NeedsApproval` produit HTTP202 et le champ pending ; Busy503, AccessDenied403,
Invalid422, Timeout504, Driver502, avec des classes spécifiques pour les erreurs
métier (`modules/api/moli-api/src/rest.rs:143–160`, `:282–338`).
La garde Hub reste en amont : aucun chemin de résultat ne crée une approbation,
un nouveau permis ou une remise physique hors contrôle.

## Chaîne actuelle de possession

1. Le Hub construit le canal de réponse original et son Observer/journal avec
   l’échéance absolue (`hub.rs:2028–2080`, défaut5s `:131`). Endpoint conserve
   le `CommandRequest` original pendant son `process` séquentiel.
2. `Ingress.stage` construit une **autre** commande native, son canal
   `reply→answer`, et un second canal `exact→native_result`
   (`legacy/mod.rs:524–584`). La commande native porte le permis original,
   révision de metadata, scope et stop. Le staging contient au plus une entrée.
3. Le pilote appelle `native_command.reply_result(R)` ; `CommandResponse`
   retire son Sender une seule fois et déplace R dans le canal privé
   (`driver.rs:127–156`, `:458–467`). Ce Sender n’est pas celui de l’API.
4. Le travail possédé de l’acteur reçoit R, calcule l’Issue et **déplace R** dans
   exact avant de rendre Frame::Result (`legacy/actor.rs:53–57`). Ce bord
   `exact.send` est la disponibilité exacte pertinente ; la seule arrivée sur
   answer, avant que le collecteur soit pollé, ne l’est pas encore.
5. L’Issue passe par Result MQTT et pending endpoint. Au verdict, endpoint
   tente une unique réception non bloquante du résultat exact, applique la table
   ci-dessus, puis consomme le sender original.
6. Si endpoint a déjà abandonné native_result, le `exact.send(R)` tardif échoue
   et rend/détruit R ; aucune archive structurée historique n’est créée.

L’erreur longue est donc déjà retenue entre4 et5, même si aucun nouveau
`BTreeMap<id,CommandError>` n’est ajouté. Le canal et sa charge doivent être
débités ; ce ne sont pas des octets gratuits du fait de leur origine pilote.

## Voie de finalisation proposée, conditionnée par un résultat borné réservé

Remplacer le deuxième oneshot exact par **une seule cellule de transfert active**
liée à la commande et à son crédit existant. Le premier canal natif et le trajet
MQTT peuvent rester inchangés : aucun nouveau sujet, aucun résultat direct API.
Le `CommandRequest` original et son Sender restent exclusivement à l’endpoint.

Forme privée indicative, pas du code produit :

```rust
struct ExactGate {
    phase: ExactPhase,
    charge: ResultCharge,
}
enum ExactPhase {
    AwaitingNative,
    NativeReady(Result<(), CommandError>),
    ApiFinalized,
}
// Les identités session/module/génération/id sont dans le propriétaire actif.
// Aucune méthode publique du pilote ne construit ou réarme ExactGate.
```

`ResultCharge` représente la réservation réelle des octets retenus. La cellule
n’est pas une archive et ne clone jamais CommandError. Elle est possédée par
l’endpoint et le collecteur de travail natif, rattachés à l’ancienne session
jusqu’à collecte ; pas de lookup vers une nouvelle session par Device.id.
Sa taille et ses handles sont préfinancés au stage dans le crédit existant.
La réservation du résultat est une possession RAII distincte du seul compteur
module_send : le retrait d’un pending ou la collecte du transport ne restitue
pas les octets tant que R reste dans gate/canal. Au transfert final, sa propriété
et sa charge suivent le destinataire réel ; les appeler « mémoire API » ne les
fait pas disparaître du périmètre de budget retenu par le propriétaire.

### Conditions de progression du cut — non acquises

« Non bloquant » décrit l’absence d’attente du résultat natif, pas une garantie
qu’un mutex ordinaire est sans attente. Le mécanisme de linéarisation doit
prouver sa progression sans attendre un travail natif, un formatter ou un
destructeur de texte sous verrou. Aucun await dans cette section. Prélever R
sous le contrôle puis détruire, formater et répondre **hors verrou**. Une
contension ne doit pas permettre d’attendre artificiellement un Err arrivé
après le verdict. Ces conditions doivent être testées avec receiver fermé,
forte capacité et faible len, fermeture/panique du propriétaire et ordre de
destruction du premier canal et du gate.

Le débit mémoire distinct du crédit métier suit canal→gate→réponse/journal ;
les copies de formatage ajoutées par le raccord restent payantes. Retirer le
pending ou atteindre le cut ne rend aucun octet encore possédé. La fermeture
terminale et la libération tardive restent des transitions à prouver ; l’avis
statique favorable sur la table ne vaut aucune validation exécutée du gate.

### Transitions et point de linéarisation

- **Arrivée native** : le pilote continue d’envoyer R au canal privé. Le
  collecteur le prend au même bord que l’ancien exact.send, calcule I en
  empruntant R (classification actuelle, sans formater/copier l’erreur), puis
  sous le mutex du gate : AwaitingNative→NativeReady(R), ou, si ApiFinalized,
  libère R immédiatement après classification. Il produit **une** Frame::Result.
  Il ne possède pas de Sender API, donc aucun Err ne peut court-circuiter
  l’attente endpoint.
- **Verdict endpoint** : garder le `wait_result` actuel, ses conditions et
  l’ordre `complete_route` avant finalisation. Puis verrouiller le gate,
  prélever éventuellement R avec `mem::replace(..., ApiFinalized)`, déverrouiller,
  appliquer **exactement** la table de finalisation et appeler une seule fois
  `command.reply_result` ou `reply`. Aucun await entre ce prélèvement et la
  tentative de réponse, aucune attente supplémentaire de R.
- **Course** : le verrou décide si R est prêt au cut. R publié avant le cut
  participe ; publié après ne change jamais A. Ne pas dater sa disponibilité à
  l’appel pilote ou au début de l’I/O. Le canal précédent avait déjà cette
  course non bloquante : on en conserve le point, sans promettre un résultat
  toujours pris parce qu’il a été calculé avant deadline.
- **Endpoint détruit/paniqué** : son garde de finalisation ferme le gate avant
  de libérer ses possessions. Cela n’envoie pas un résultat natif direct et
  n’ajoute pas de succès. Le collecteur acquis demeure possédé ; son résultat
  tardif est classé puis libéré. Le mécanisme Observer existant conserve son
  journal d’abandon/inconnu. Un panic ne crée pas une nouvelle finalisation.
- **Libération** : le résultat exact sort du gate au cut, ou est libéré à
  l’arrivée tardive si le gate est fermé. Le gate fixe disparaît quand endpoint
  et propriétaire du travail ont réellement lâché leurs références. Le crédit
  de transport n’est libéré qu’après récolte effective, indépendamment du gate.

Un transfert unique vers le gate exige aussi que le premier canal privé
`reply→answer` soit comptabilisé pendant sa rétention : déplacer le problème
vers cet autre oneshot n’établit pas une borne d’octets.

## Échéances et journal : aucune nouvelle course gagnante

`wait_result` (`endpoint.rs:174–198`) attend le verdict jusqu’à l’échéance ;
même une Issue prête est ramenée à Uncertain si l’instant est déjà dépassé.
La boucle10ms envoie au plus un Cancel si permis, admission, génération ou
stop changent. Ces conditions ne finalisent pas d’elles-mêmes une réponse
native anticipée.

Le Hub a sa propre attente **à la même échéance absolue** (`hub.rs:428–436`,
`:485–493`). Ainsi, un Err natif prêt avant deadline mais dont l’Issue est
perdue peut rester dans le gate jusqu’au verdict Uncertain à deadline. Le
candidat endpoint est alors Err exact, mais le Hub peut déjà avoir conclu
Timeout. La proposition ne prolonge pas son attente pour faire gagner Err.
Elle ne prétend pas garantir qu’une erreur native pré-deadline est toujours
visible au client ; cela serait un amendement temporel du contrat actuel.

Le journal original est écrit une seule fois par Observer/Delivery à partir du
résultat **effectivement acquis par cette attente**, ou inconnu/abandon lors de
son drop (`hub.rs:440–470`, `:497–512`). Le collecteur natif ne rédige pas une
nouvelle ligne « succès API » à son arrivée. `complete_route` garde son issue
MQTT : le code actuel peut avoir une route Uncertain et une erreur API précise.
Ne pas forcer artificiellement l’égalité des deux en détruisant CommandError.

Les complétions tardives existantes (`module_commands.rs:137–173`) sont un audit
d’acquisition distinct, pas une deuxième réponse humaine : 128 reçus détaillés,
journal existant, aucun état/ordre rejoué. Ne pas y stocker CommandError ou sa
chaîne complète. `module_send_forget` conserve déjà le crédit si HTTP actif ou
NativeIssue non collecté (`:99–113`, `:179–188`).

## Cas temporels à conserver

| Cas | Résultat exact / verdict | Comportement attendu et durée de rétention |
| --- | --- | --- |
| Ok natif, Result MQTT reçu à temps | R=Ok prêt avant cut ; I non Uncertain | Original Ok ; un verdict, une tentative de réponse ; R transféré/libéré au cut. |
| Ok natif, Result MQTT perdu | R=Ok conservé ; I=Uncertain à timeout ou retire | **Erreur API**, jamais Ok natif direct ; pas de prolongation du délai. Le Hub peut exposer son Timeout. |
| Err natif précoce, Issue retardée | R=Err complet conservé jusqu’au verdict | Pas de réponse avant verdict, même si Err tient déjà en mémoire. Au cut, Err exact candidat ; deadline Hub peut déjà avoir gagné. |
| Err très long, verdict rapide | R=Err complet disponible | Même variante, mêmes champs, texte intact si retenue admissible. Taille/capacité réelle débitée ; aucune troncature, hash ou substitution « Busy » ne vaut préservation exacte. |
| Verdict connu, R pas encore transmis par collecteur | Aucun R au cut | Réponse générique de I ; ne pas attendre un futur Err pour améliorer rétroactivement la classe HTTP. |
| Retrait/changement de génération avant R | Pending retire→Uncertain selon le code existant | Ancienne session finalisée ; R tardif classé/récolté mais ne touche pas le nouveau slot ni son API. |
| Stop pendant travail acquis | API verdict/timeout indépendant de collecte | Sender original finalisé une fois ; garder run/transport acquis jusqu’à terminaison. Gate fermé ne signifie pas crédit collecté. |
| API fermée avant résultat | Delivery passe claim LEFT et journalise via son Observer jusqu’au délai | Ne pas produire de deuxième réponse ni persister l’erreur exacte après cut ; conserver uniquement ce que le suivi acquis existant exige. |
| Résultat natif très tardif, après gate fermé | R temporaire dans le collecteur seulement | Classifier l’Issue, libérer R sans history, tenter le résultat sur le chemin existant si encore utilisable ; jamais nouveau succès humain. |

### Limite des garanties de résultat tardif existantes

`Actor::result` ne traite qu’un pending encore présent, avec module+génération+id
correspondants (`mqtt/mod.rs:585–620`). `retire` retire le pending et rend
Uncertain (`:550–583`) ; un résultat arrivé ensuite ne reconstitue pas ce pending.
Le collect de façade tente la publication puis ferme le lien
(`legacy/actor.rs:112–133`). Il ne garantit pas un reçu tardif si cette sortie
est fermée. La proposition ne crée **aucune tombstone historique** pour fabriquer
cette garantie. Une demande de conservation durable de toutes les issues après
retrait serait une extension distincte, à borner et financer explicitement.

## Compatibilité avec un budget dur : impossibilité générale à reconnaître

Le type public autorise `CommandError::Driver(String)` et
`NeedsApproval { reason: String }` (`hub.rs:160–164`) ; `Invalid` peut contenir
`ValueError::NotAllowed(String)` (`moli-core/src/spec.rs:430`). Aucun plafond
universel de taille/capacité de ces objets n’est imposé par `reply_result`.
Même un texte de longueur faible peut garder une capacité String très grande.
La borne de frame MQTT ne les borne pas : la Frame::Result ne contient que I.

Contre-exemple : budget restant r, pilote remet une erreur de capacité r+1,
verdict non encore connu. Exactitude exige retenir cette erreur, garde temporelle
interdit de l’envoyer tout de suite, budget interdit de la retenir. Aucune cellule,
Arc, canal ou changement de propriétaire ne satisfait simultanément ces trois
contraintes. Une durée de rétention bornée ne borne pas le nombre d’octets.
L’isolation de la source ne résout pas ce résultat **déjà acquis**.

Deux possibilités à soumettre, sans les faire passer pour déjà autorisées :

1. **Contrat de résultat borné avant remise physique.** Pour chaque source,
   garantir une taille maximale réelle du résultat exact, y compris capacités,
   erreurs imbriquées et buffers intermédiaires ; réserver cette taille dans
   le crédit avant émission. Si la réservation n’entre pas dans les8M, refuser
   la commande **avant** son envoi. Le pilote ne peut construire/transférer une
   erreur hors réservation. Le mécanisme gate ci-dessus devient alors exécutable
   avec borne prouvable. Ce contrat demande revue des producteurs/public API,
   pas une simple prévalidation fictive du futur message d’erreur.
2. **Amendement explicite sur résultats hors budget.** Décider quel attribut
   cesse d’être garanti : détail exact, admission de la commande, ou plafond
   strict. Remplacer après émission par Busy, tronquer ou externaliser sur
   disque ne préserve pas spontanément la sémantique actuelle et n’est pas
   autorisé implicitement par ce document. Répondre Err avant verdict n’est
   pas une option acceptable selon le retour Architecte.

Sans l’une de ces décisions, l’implémentation peut préserver exactement le
comportement **pour les résultats qui entrent dans leur réservation**, mais
elle ne peut promettre le contrat universel sous un budget arbitraire.

Le journal actuel a une capacité par nombre (défaut500), pas une borne prouvée
par octets d’erreur (`hub.rs:127`, `:2137–2158`). Formater Err pour le journal ou
l’API peut aussi créer des copies du texte ; ces allocations appartiennent au
bilan réel, jamais à un nouveau « historique gratuit » de la façade. Le gate
ne les multiplie pas et ne corrige pas leur contrat existant.

## Témoins de validation futurs, non exécutés

- Err déjà prêt mais verdict bloqué : aucune réponse API avant verdict ; ne
  pas gagner le deadline Hub artificiellement.
- Ok acquis + Result perdu/retire : jamais Ok API, crédit acquis encore possédé.
- Busy/NeedsApproval/Invalid structurés : classe HTTP et contenu exact conservés
  lorsque présents au cut ; pas de reconstitution depuis Issue.
- Ordre inverse de readiness R/Issue, puis course au cut : une seule réponse,
  aucune attente nouvelle de R et aucun changement de génération visé.
- Err à grande capacité, budget occupé : réservation préalable prouvée ou
  impossibilité/refus avant émission explicitement observable, sans troncature.
- Stop, retrait et API fermée : R tardif libéré, aucun nouveau reçu humain,
  aucune map historique d’erreurs, travail/handles réellement récoltés.

## Amendement du 22 novembre 2026 : résultat borné à la frontière (#174)

Le propriétaire a tranché le 22 novembre 2026 (décision 3) : « faire au mieux
sans perte de vitesse ni de fonctionnalités, en essayant d'optimiser la
mémoire ». La conception v6.2 du modèle d'admission
(`docs/plans/2026-11-22-modele-admission-facade-v7.md`, § 7) en donne le
mécanisme, relu par l'Architecte. Il remplace, pour ce cas, la condition
« sans troncature » du témoin « Err à grande capacité » ci-dessus : la commande
n'est jamais refusée pour la taille de son texte.

**Réserve.** Chaque commande préparée réserve r octets de texte, avec elle. r
couvre tous les textes du runtime dans toutes les langues, et le plus long
marqueur. Sa valeur est proposée à 1 024 octets ; le propriétaire la fixe avec
celles du palier.

**Frontière.** Le contrôle s'applique dans `CommandRequest::reply_result`, aux
seules réponses `CommandResponse::tracked`, celles que prépare la façade. Il
porte sur les trois variantes qui contiennent un texte : `Driver`,
`NeedsApproval.reason` et `Invalid(NotAllowed)`.
- Un texte de capacité au plus r passe à l'identique.
- Un texte d'au plus r octets mais de capacité plus grande est réduit à sa
  longueur, contenu identique.
- Un texte plus long est d'abord rédigé si le point est privé (`sign_in`), puis
  coupé sur une frontière UTF-8. Le texte retenu se termine par le marqueur
  traduit « détail tronqué : texte de N octets, complet au journal du core
  (commande <nonce>) ». N est la taille totale **après rédaction**. L'identifiant
  est le nonce de commande du fil, jamais un identifiant fourni par le client.

**Ordre.** Rédaction, texte retenu, libération du verrou de la réponse,
envoi du résultat, puis journal : aucun envoi n'a lieu sous verrou, et le
verdict n'attend aucune écriture.

**Journal.** Le texte complet rédigé est écrit en tranches, au niveau `warn`,
sous la cible `moli_facade_detail` et avec le code `facade_detail_truncated`.
Chaque événement porte le module, la commande, le rang, le nombre de tranches
et N. Le texte est un champ `&str` simple : le formateur l'échappe, un pilote
ne peut pas forger de ligne. La coupe porte sur la longueur échappée : une
ligne fait au plus r + 2 + C octets, où C est le surcoût fixe de la ligne, et
r + 2 + C ≤ PIPE_BUF (4 096), si bien que chaque tranche s'écrit d'un seul bloc
sur le stderr partagé. Depuis #179, le journal du core passe sur stderr, hérité
par le master : le cas d'un relais à 4 096 octets est sans objet, et les
ancrages `main.rs` et `supervise.rs` de la conception sont historiques.

**Filtre de l'exploitant.** Le filtre par défaut (`info,rumqttc=warn,rmcp=warn`)
garde les tranches. Un filtre plus strict, `RUST_LOG=error`, les écarte comme
tous les avertissements du core. La partie visible par l'utilisateur reste
exacte sous tout filtre. Pour garder les tranches sous un filtre strict :
`RUST_LOG=error,moli_facade_detail=warn`.

**Visibilité.** Le compteur `facade_detail_truncated` de la source compte les
textes coupés. La coupe n'isole pas la source et n'est pas un incident : c'est
la dégradation définie, pas un dépassement de budget.
