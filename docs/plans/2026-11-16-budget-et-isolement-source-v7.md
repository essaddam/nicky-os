# #174 — budget et isolement d'une source native

> **Décision du propriétaire, 16 novembre 16:22 UTC.** Chaque pilote a un
> plafond **non réservé**, sous un maximum d'installation ; le stockage se prend
> au besoin. Alléger puis mesurer complètement avant de fixer liste, défaut et
> seuils ; objectif du premier palier : 1 Mio, sans garantie actuelle. L'ancienne
> liste 8→1 024 Mio, le défaut 8 et « palier + 24 Mio » ne sont plus en vigueur.
> Les chiffres anciens restent historiques. Le budget produit par profil relève
> de #175/#148. Réglage explicite, aucun relèvement automatique ; isolement de
> la demanderesse et politique de relance restent confirmés.


Proposition de conception, **sans autorisation de code de production**.
Sous-lot de #147 ; aucune sûreté B1/B2 n'est transférée à #148. Les mesures
et leurs limites figurent dans le
[rapport de budget](../reports/2026-11-16-budget-facade-v7-proposition.md).

Les layouts privés compilés et les précisions C–F sont dans
[l'annexe v2](2026-11-16-isolement-source-v7-annexe-v2.md). Elle distingue les
propositions mesurées des bords du raccord réel encore sans preuve.

**Cadrage courant : maxima locaux non réservés sous un maximum commun.**
La somme des plafonds locaux peut dépasser le maximum d'installation : aucune
capacité inutilisée n'est garantie à un pilote. Chaque opération réserve son
coût avant allocation/copie ; le plafond entier n'est jamais préalloué.
Un pilote sous son plafond local peut encore être refusé si le maximum commun
manque ; la demanderesse est alors isolée, sans désigner le plus gros détenteur.

Liste, défaut, seuils locaux et nom exact des paramètres restent à proposer
après allègement et mesure complète. Les anciens `facade_memory_mib`, liste
8→1 024 et formule produit ne sont pas des paramètres autorisés. Aucune détection,
aucun arrondi, aucune montée automatique. Le master porte le maximum du plan,
pas un maximum multiplié par processus. Si le minimum justifié ne tient pas,
refuser avant activation et donner un diagnostic fondé sur des coûts établis,
sans inventer un « prochain palier compatible » encore non mesuré.

Les deux livrables attendus sont décrits dans le
[plan de profil et d'admission](2026-11-16-profil-et-admission-facade-v7.md).
Aucun de ces réglages n'est implémenté.

## Décisions acquises et conception encore à compléter

- Maximum d’installation commun et plafonds locaux non réservés ; valeurs
  encore à fixer, toutes sources et temporaires de façade comptés.
- Refus atomique ; seule la source **demanderesse** est isolée. Elle peut être
  refusée parce que d'autres détiennent le budget ; aucun plus gros détenteur
  n'est désigné rétroactivement et aucune équité de capacité n'est promise.
- Pas de purge des correspondances, pas de hausse de `MAX_COLD` ni des files.
- Reprise automatique finie, puis verrouillage : décision du propriétaire.
- Politique confirmée par le propriétaire le 16 novembre : **trois relances après le départ
  initial, attentes minimales de 1, 2 puis 4 secondes, sans remise à zéro**.
- Compteur par source, conservé pendant la **vie du master** ;
  ancrage des attentes après collecte effective, comme précisé ci-dessous.
- `Seen`, délai de contre-pression de deux secondes et quantum restent ouverts.

## A. Compte, réservations et stockage

### Domaine et unité

Le compte majore les allocations ajoutées et détenues par le raccord : données,
en-têtes, capacités conservées, versions, index, enveloppes de travail et
temporaires. Il ne mesure pas directement les pages anonymes du serveur.
Les arguments déjà construits par le protocole avant `DriverCtx`, les
allocations C, les piles et la fragmentation restent mesurés séparément : leur
existence ne permet pas d'omettre une rétention ou copie ajoutée par la façade.

Un `BudgetBook` commun possède le plafond, les réservations vivantes et leur
provenance. Toute acquisition produit une réservation possédée ; un transfert
la déplace, un partage interne partage sa durée de vie, et sa dernière
destruction rend le crédit. Les anciennes versions et les objets inactifs
restent chargés. Ni retrait d'une file, `Admitted`, expiration, isolement ni
résultat prêt ne valent destruction.

Les coûts sont des majorants explicites, avec calculs contrôlés contre les
débordements arithmétiques. Un compte fondé sur JSON ou sur `len()` seul est
exclu. Le code actuel ne fournit pas les majorants des nœuds std, blocs Arc,
canaux/tâches Tokio et buffers du courtier : **le modèle n'est donc pas encore
prêt à être implémenté tel quel**.

### Représentation proposée

Retenir des objets immuables versionnés avec leur réservation, au lieu de
recloner des `Device`/`PointSpec` dans chaque état. L'événement conserve une
référence à sa version exacte ; le contrôle de schéma et la politique des
données anciennes ne changent pas. Une nouvelle version réserve tout son
chevauchement avant de remplacer l'ancienne.

Pour les conteneurs que l'on contrôle, utiliser des blocs de slots typés et
des capacités explicites, alloués progressivement sous réservation. Un bloc
se facture par son stockage complet, y compris les slots vides. Les index de
clés et files ne doivent pas dépendre d'une estimation improvisée du layout
privé de `BTreeMap`. Leur représentation contrôlée, ou un majorant vérifiable
lié aux bibliothèques/cibles retenues, est un préalable de relecture.

Le partage interne d'un bloc conserve une réservation unique. Une référence
Arc venue du pilote peut être chargée conservativement à chaque entrée si
son identité budgétaire n'est pas connue : ce surcompte doit être annoncé et
qualifié, sans déduplication par contenu. Il ne donne jamais un crédit neuf.
Le coût du registre de réservations lui-même est compris dans la base.

### Bords à couvrir

| Bord | Réservation et durée de vie proposées |
| --- | --- |
| Base commune et sources | Calculer avant activation le coût des annuaires, portes, contrôles, canaux, slots d'incident/reprise et transport. Vérifier les 32 propriétaires avant toute préparation. Si base + réservations indispensables dépassent le maximum configuré, refuser le plan avant pilotes ; retour propriétaire, pas de hausse ni de démarrage partiel. |
| Inventaire/mapping | Compter la proposition complète sans copie profonde préalable ; réserver index, nouvelles correspondances, buffers et version. Valider puis publier atomiquement révision et inventaire. Aucun mapping créé par une simple recherche, aucune mutation partielle après refus. |
| Valeurs et Inbox | Réserver l'enveloppe et toute nouvelle détention avant enqueue/copie. Attacher la version de schéma. La capacité de la file reste chargée lorsqu'elle devient vide. Les limites actuelles en objets restent inchangées. |
| Extrait et outgoing | Déplacer événements et réservations ; ne pas créer un crédit lors du retrait. Compter capacité d'Inbox, extrait restant et trames coexistantes. La préparation progressive doit éviter les lots complets dupliqués. |
| Description et replay | Sérialisation vers un écrivain plafonné selon les limites existantes, avec réserve avant croissance. Parcours de versions retenues sans clone intégral du cache. Compter bytes/chunks/trames coexistants ; conserver dates et contacts, ne rejouer ni occurrence ni ordre. |
| Cache/disponibilités/historique | Charger nœuds ou slots, identités, valeurs et versions réellement détenues. Garder les correspondances nécessaires après retrait, isolement et reprise. Aucune purge ni libération supposée. |
| Staging, canal natif et travail | Réserver avant construction/remise : descripteur, valeur, permis, canaux, futur et enveloppe du résultat. La réservation suit le crédit existant jusqu'à récolte effective, y compris résultat prêt dans une structure de jointure. |
| `owned_output` et `owned_waiting` | Même compte global, provenance du producteur Hub/module conservée. Réserver avant clone/envoi ; déplacement entre les deux files sans crédit neuf. L'élément en traitement reste chargé. |
| Encodage/transport | Compter trame originale, sortie d'encodage, copie/remise, bootstrap, futur de poll et rétentions ajoutées au courtier. Pour les internes opaques, réserver un maximum justifié dès la préparation ; ne pas rendre ce forfait à `Admitted`. Aucun buffer de bibliothèque n'est déclaré gratuit. |

Les enveloppes Arc, Tokio, transport et travail doivent être dérivées et
vérifiées pour les versions/cibles retenues. Si un majorant fiable manque,
la classe de stockage doit être remplacée ou son activation refusée ; un
prototype de mesure ne remplace pas cette preuve. Le minimum compatible du
plan n'est pas encore calculé. S'il dépasse le maximum configuré, refus du
plan, sans hausse automatique ni annonce d'un autre palier compatible non prouvé.

Un point particulier reste bloquant : le résultat exact `Result<(), CommandError>`
contient des variantes de capacité libre. La [finalisation v3](2026-11-16-resultats-natifs-facade-v7.md)
conserve la garde `Uncertain`, les courses d'échéance et le journal ; elle interdit
une réponse native directe, même Err, avant le verdict endpoint. Déplacer le
résultat vers une cellule/API ne libère pas sa charge. Une borne contractuelle
et réservation avant émission, ou un amendement explicite, restent nécessaires
pour revendiquer une garantie finie inconditionnelle. Aucune troncature ni
substitution d'erreur n'est autorisée implicitement.

### Refus et diagnostic

L'autorité est le contexte attribué par le Hub : instance et session source,
pas le seul `Device.id` fourni en argument. Toute identité incohérente est
refusée sans modifier une autre source. Le diagnostic local, préalloué et
borné, porte source, poste, coût requis, disponible, génération et numéro
d'incident. Il doit pouvoir être rempli quand le budget est épuisé. Les
enveloppes publiques existantes rendent la perte/indisponibilité observable,
sans nouveau sujet ni confirmation MQTT fabriquée.

## B. Cycle de vie local

### États et autorité

`Active → Admission fermée → Collecte → Attente → Essai → Active ou Collecte` ;
après épuisement : `Verrouillée`. Une collecte inachevée reste isolée et
incomplète, sans nouvel essai ni faux succès `Stopped`.

Le contrôle stable de chaque source est conservé dans le Book. Il possède
une fence de session/génération, une fermeture d'observations, un contrôle de
run/collecte, ses historiques et un slot de notification. Le parent core
reste une autorité distincte. Un incident local ne termine pas l'acteur
commun, n'active pas son `failed` global et ne ferme pas son lien MQTT.

Le refus ferme immédiatement la fence des nouvelles admissions et des
émissions non commencées. Le Hub invalide localement les permis et rend les
points indisponibles sans passer par l'Inbox fautive ni attendre un `Lost`
QoS 0. Les paquets déjà en transit sont contrôlés contre cette fence. Les
résultats de travail acquis sont une exception ciblée : ils restent recevables
par leur identité pending d'origine, sans rouvrir la source.

`DriverCtx`, le superviseur, le staging, `begin_send`, l'ingestion Hub et les
réponses de reprise doivent consulter la même session. Un ancien contexte
ne recherche pas simplement la nouvelle session par instance : ses callbacks
tardifs sont rejetés et ne tombent jamais dans le chemin historique.

### Collecte sans abandon

La fermeture des observations est immédiate et distincte du signal d'arrêt du
run. Les travaux remis, transports acquis, crédits et résultats prêts restent
possédés et pollés. La source B et les autres tâches doivent pouvoir progresser.

Pour un pilote avec opt-in de grâce, conserver le même futur et son acquittement
de collecte ; une échéance dépassée reste un diagnostic d'incomplétude. Pour un
pilote historique sans opt-in, ne pas annuler puis abandonner son run avec une
commande acquise : différer son annulation jusqu'à une preuve de collecte de
ces travaux. Le superviseur doit disposer de cette preuve par source, comprenant
résultats prêts/non récoltés et tâches détachées couvertes par le contrat.
**Si cette preuve n'est pas disponible pour un pilote, le verrou de collecte
reste fermé et aucune relance n'est permise.** Ce point exige une relecture
spécifique ; le simple compteur de requêtes API n'est pas déclaré suffisant.

Les données non présentées peuvent être retirées seulement selon leur contrat ;
les résultats ne sont pas jetés. Inventaire précédent, valeurs/cache inactifs,
dates, contacts et correspondances nécessaires restent chargés. L'isolement
ne promet donc pas de libérer toute la part d'une source. Les automatismes
indépendants continuent ; ceux qui dépendent de cette source voient une
indisponibilité, sans nouvelle occurrence ni valeur rajeunie.

Cette isolation logique suppose un pilote coopératif. Un protocole qui bloque
physiquement le seul worker sans rendre la main ne peut être contenu par ce
contrôle local ; l'hébergement hors core relève des portages, sans nouvelle
garantie prétendue ici.

## Reprise automatique proposée

### Portée du compteur : vie du master

Le master conserve un registre par identité de source du plan validé. Le
compteur survit à la reconstruction du core ; ni Ingress, DriverCtx, génération
neuve, succès ni période saine ne le réinitialisent. Au plus trois relances
après le départ initial, par source, sans essai concurrent. Une remise à zéro
locale n'est pas proposée : le nouveau master d'un redémarrage administré
constitue la nouvelle vie du plan, comme pour #144.

Cela nécessite un contrôle privé possédé entre core et master : demande,
autorisation unique d'essai et résultat, bornés au nombre de sources du plan.
Les messages portent identité de core, source et essai ; les doublons ne
consomment pas deux fois. Ce mécanisme n'existe pas aujourd'hui et ne réutilise
pas implicitement le redémarrage des processus. Sa base et ses files sont
comprises dans le budget. Aucun nouveau sujet MQTT public n'est proposé.

Le master ne relance pas implicitement une source verrouillée lorsque le core
est reconstruit. Le bootstrap transmet les phases et compteurs conservés ;
une autorisation de l'ancien core ne vaut jamais pour le nouveau. Les reprises
globales du plan restent une politique distincte, sans remise à zéro locale.

### Ancrage et consommation

1. La source est effectivement collectée. Le core en fournit la preuve et
   demande l'armement du prochain essai.
2. **Ancrage proposé : instant monotone où le master accepte cet armement après
   collecte.** Il fixe une échéance minimale de 1, 2 ou 4 secondes pour le
   prochain numéro. Une collecte longue n'est jamais écourtée par ce calendrier.
   L'échéance est fixée une seule fois pour ce numéro et cette session ; une
   notification répétée ne la réarme pas.
3. À échéance, si le plan/source ne sont pas arrêtés et le core est le bon,
   le master consomme une fois le numéro et délivre l'autorisation unique de
   commencer la prévalidation. Un crash après cette autorisation laisse le
   numéro consommé ; il n'est pas réémis au nouveau core.
4. Le core valide/réserve le budget avant toute réadmission ou construction du
   run. Un refus de cette prévalidation compte comme l'essai consommé, rend
   uniquement sa réservation abandonnée et réarme éventuellement l'attente
   suivante après collecte/annulation de sa transaction.
5. Si admissible, une nouvelle session, un nouveau contexte/canal et une
   génération v1 neuve sont installés une fois. Les clés gardées restent stables,
   les anciens permis restent révoqués, aucun ordre/événement n'est rejoué.
   L'admission de commandes attend les conditions de schéma/santé existantes.
6. Si la source demeure isolée après consommation des trois numéros,
   verrouillage stable. Un succès garde le compteur utilisé ; un dépassement
   ultérieur ne dispose que des essais restants. Une troisième relance réussie
   laisse la source active, mais aucun quatrième essai n'est disponible.

Stop annule une attente non partie et interdit toute nouvelle autorisation ou
prévalidation. Une tentative déjà autorisée reste comptée. Le travail émis et
les résultats prêts restent collectés. La boucle native illimitée actuelle doit
être neutralisée pour la source budgétairement isolée ; elle ne fournit pas une
seconde voie de reprise.

L'état public doit distinguer indisponibilité, attente, essai et verrouillage
dans les enveloppes/diagnostics compatibles avec v1. Les dernières valeurs
gardent leurs dates et qualité ; un essai n'est ni une lecture physique ni un
contact. Les libellés et champs exacts restent à relire contre le contrat.

**Risque à confirmer avec le propriétaire :** des essais peuvent réserver la
mémoire partagée et faire refuser une autre source. La borne de trois essais
limite les répétitions, sans garantir une répartition équitable. Avec 32 sources,
ce candidat représente jusqu'à 96 relances locales par vie du master, distinctes
du budget de trois reconstructions globales du plan.

## Preuves et portée de réalisation

Reprendre les séries A–F de l'Architecte, dans les trois topologies avec un
worker : A fautive/B saine/automatisme indépendant ; chaque bord de détention
et les refus simultanés ; révocation au vrai `begin_send` ; transport émis et
résultat retenu/prêt ; schéma/reprise puis isolement ; callbacks tardifs et
réapparition ; véritable Stop global et collecte.

La série E applique le candidat borné : trois refus d'essai puis verrouillage,
absence de quatrième après avance du temps, succès lorsque du budget est libéré,
compteur restant après succès et reconstruction du core, Stop à chaque phase,
et aucune nouvelle session si la collecte demeure incomplète.

Le premier rouge B2 privé constate une préparation après Stop déjà demandé ;
il ne démontre pas une émission physique après Stop. Les mesures de rétention
et leur libération ne prouvent pas encore les enveloppes opaques ni le modèle
de production. Ces lacunes restent des portes fermées, sans hausse du plafond.

Cette décision ajoute un cycle de vie local, un raccord de supervision/permis,
un modèle de stockage et une coordination privée persistante dans le master.
Elle dépasse largement un compteur et un `child_token`. #174 est le sous-lot
approprié et reste préalable à la clôture de #147. Il faudra au moins deux lots
distincts, stockage/réservation puis isolement/reprise, avec leurs qualifications.
Un délai calendaire fiable ne peut être annoncé avant validation des coûts
opaques, de la collecte historique et de la coordination master/core.

Le propriétaire a confirmé 3/1–2–4/sans reset, l'ancrage après collecte et la
portée master. Cette confirmation ne vaut pas autorisation de code. Avant code,
la relecture du modèle exécutable, des frontières et des preuves reste requise.
Les coûts sans majorant fiable et la collecte historique sans preuve restent
bloquants. Aucun paramètre de `Seen`, contre-pression ou quantum n'est autorisé
par cette conception.
