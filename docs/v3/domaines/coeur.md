# Comment une information devient une décision de la maison

Vous pouvez suivre deux trajets complémentaires : les appareils rapportent des observations, puis les personnes et les automatismes demandent des actions. Le cœur reste l’autorité commune des deux trajets.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Dans la cible V7, le hub possède le présent : valeurs, qualité, identités et autorisations. Le courtier MQTT embarqué transporte les messages entre modules, surfaces et consommateurs. Il ne décide pas quelle valeur est vraie. Les modules internes utilisent des liens en mémoire ; les clients extérieurs ont des comptes et des droits limités.

Le moteur possède la progression des automatismes et le stockage possède ses opérations historiques. Ces responsabilités restent distinctes. Les appareils publient leurs observations dans leur espace, jamais une valeur officielle ni une commande autorisée. Les secrets et les gros produits empruntent des services séparés et bornés. Le produit actuel utilise encore son bus local ; le courtier central est une cible à porter.

## Fonctionnement

Un pilote traduit une observation, le hub la contrôle puis publie la valeur officielle. Un nouvel abonné raccorde un instantané numéroté au flux suivant. Il ne reconstruit pas le présent en supposant que le courtier a tout conservé.

Une demande d’action suit la garde, puis la voie du pilote propriétaire. Le permis est revérifié juste avant l’envoi. L’issue distingue refus, non-envoi et émission incertaine ; accepter une demande ne prouve jamais l’effet physique. Après une émission ambiguë, le système cherche un statut sans renvoyer aveuglément.

## Parcours

1. Observer et traduire au bord
2. Valider et publier dans le hub
3. Autoriser la demande par la garde
4. Émettre puis rendre une issue explicite

## Exemple

Vous demandez l’allumage. Le hub vérifie cible et droits, le pilote envoie, puis un retour d’état peut confirmer la lumière. Une connexion perdue après l’envoi laisse une issue incertaine.

## Les contrats qui rendent la cible cohérente

Ces règles communes relient les études récentes. Elles ferment les ambiguïtés entre domaines : une autorité par donnée, une seule décision d'émission, des temps bien définis et des garanties annoncées selon la panne réellement couverte.

<a id="cible-gros-produits"></a>

### Transporter un produit borné sans dépasser les messages du courtier

**Repère `cible-gros-produits` · Arbitrage éditorial de la revue.**

Complément de consolidation entre les bornes MQTT V7 et les produits de la critique des workflows.

La borne de 4 Kio d'un message MQTT et la borne de 16 Kio d'un dossier s'appliquent à deux objets différents. Une demande courte transporte une référence et son schéma ; un produit trop grand pour ce message se transfère séparément, sous admission et contrôle d'audience.

Pour le canon moli/v1, le message entier reste limité à 4 Kio, avec une charge utile plafonnée à 3,5 Kio pour garder la place des identités, instants et signatures de contexte. Un champ ne grossit pas silencieusement parce qu'un texte respecte sa limite en caractères.

Une réponse de service porte une référence opaque de produit, sa taille en octets, son empreinte, son type, ses origines, son audience et son expiration. Le consommateur autorisé obtient les octets par service local ou HTTP authentifié borné ; le moteur valide à nouveau le schéma et la taille avant de les admettre dans la réservation du dossier.

Quand le produit entre dans l'état critique de reprise, le transfert vers le gardien et les pairs le fragmente sous un identifiant de transfert. L'application attend tous les fragments et leur empreinte, dans le budget global de files. Une intention ne reçoit pas l'accusé de pair tant que tous les produits nécessaires à sa reprise ne sont pas présents.

Le tampon de 10 000 sorties de 46 octets décrit les valeurs compactes du banc HA v2. Il ne dimensionne pas à lui seul les produits, fragments, couches ou reçus ajoutés par la consolidation : leurs octets et leurs métadonnées comptent dans l'admission. Corps de courriel, documents et médias lourds restent chez leur module avec une référence privée.

**Suite et conséquences.** Le canon reste petit ; le dossier peut conserver plusieurs produits sans introduire une exception générale de taille sur MQTT.

**Limites.**

- La taille et le temps de transfert du dossier complet doivent être mesurés après portage ; les chiffres du banc de valeurs ne sont pas étendus à ces produits.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1>) Messages réseau bornés et services distincts pour les gros contenus.
- [docs/proposition/critique-workflow.md:96](<../preuves/code/docs/proposition/critique-workflow.md.html#L96>) Sorties bornées et empreinte calculée par démarche.
- [docs/proposition/haute-disponibilite-v2.md:254](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L254>) Pont, file de sorties et état complet transféré par morceaux.

<a id="cible-autorites"></a>

### Attribuer chaque vérité à un seul propriétaire

**Repère `cible-autorites` · Arbitrage éditorial de la revue.**

Choix de consolidation à partir de la V7, du stockage V3, de la mémoire v2 et de la haute disponibilité v2.

Le hub possède l'état vif et le droit d'autoriser les commandes. Le courtier transporte ; le moteur possède la progression des workflows ; le stockage récent possède les opérations d'historique ; le pair recopie l'autorité active sans la recalculer.

Une intégration est seule à traduire le protocole de son appareil. Elle publie une observation, jamais une valeur officielle ni un ordre de confiance. Le hub valide l'identité, le type, les instants et la qualité avant de publier la valeur canonique.

Le programme compilé est partagé ; chaque exécution garde son état compact et son dossier de produits distinct. Une donnée métier durable reste sous l'autorité de son domaine. Les projections affichées et les caches sont reconstruisibles et ne deviennent pas une deuxième source de vérité.

L'archive est alimentée par les opérations validées du stockage récent, avec leurs séquences d'origine. Le secours recopie les sorties et les états de l'actif ; il ne régénère ni les instants de changement ni les identités d'opération. La promotion transfère l'autorité, elle n'en crée pas une seconde.

**Suite et conséquences.** Les propositions successives sont ramenées à ces responsabilités communes ; les mots base, journal, mémoire et copie ne sont plus utilisés comme des synonymes.

**Limites.**

- Ce contrat organise la cible ; le code actuel conserve encore son bus broadcast et ses bases SQLite séparées.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:57](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L57>) Le hub tient la vérité et le courtier est le transport.
- [docs/proposition/valeurs-appareils-stockage-v3.md:39](<../preuves/code/docs/proposition/valeurs-appareils-stockage-v3.md.html#L39>) Les quatre étages de conservation ont des responsabilités distinctes.
- [docs/proposition/haute-disponibilite-v2.md:254](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L254>) La copie conforme reprend les sorties de l'autorité active.

<a id="cible-decision-sarah"></a>

### Séparer le réflexe déterministe et la décision confiée à Sarah

**Repère `cible-decision-sarah` · Arbitrage éditorial de la revue.**

Décision récente rapportée dans la critique des workflows ; formulation transversale arrêtée par cette consolidation.

Un réflexe lit des valeurs, applique des règles et commande sans modèle de langage. Une démarche peut confier à Sarah le choix d'une branche ou d'une valeur bornée, dans un workflow explicitement validé ; le moteur garde seul la validation et l'émission.

Le nœud de Sarah produit une donnée typée dans une borne déclarée. Il ne publie jamais cmd/, ne reçoit aucun secret et ne choisit ni appareil supplémentaire ni URL arbitraire. Le compilateur vérifie les branches possibles, les appareils, les bornes et les capacités déléguées lors de la validation humaine du workflow.

Les portes, serrures, désarmements, pièces protégées et actes auprès de tiers conservent un plancher humain. Une sortie influencée par un contenu extérieur propose par défaut. Un produit absent, trop long, périmé ou hors schéma ne choisit pas silencieusement une branche permissive : la démarche suit sa branche d'échec explicite.

La règle consolidée s'écrit ainsi : le moteur d'émission et les réflexes restent déterministes ; une décision de Sarah n'est admissible que dans une démarche à délégation humaine explicite, bornée et révocable. Cela remplace dans la cible l'interdiction générale trop large qui contredisait la décision récente. Les règles d'exécution actuelles du dépôt restent appliquées tant que ce contrat n'est pas porté et validé.

**Suite et conséquences.** La décision rapportée le 23 octobre précise le rôle de Sarah. Elle n'autorise ni commande libre par un LLM ni contournement de la garde.

**Limites.**

- La présence d'une délégation dans cette conception ne prouve pas sa disponibilité dans le moteur livré.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:92](<../preuves/code/docs/proposition/critique-workflow.md.html#L92>) La seconde version rapporte la décision sur Sarah et reconnaît deux règles à réécrire.
- [docs/proposition/critique-workflow.md:1669](<../preuves/code/docs/proposition/critique-workflow.md.html#L1669>) Décision attribuée au propriétaire et plancher de protection.
- [docs/ARCHITECTURE.md:16](<../preuves/code/docs/ARCHITECTURE.md.html#L16>) Règle générale ancienne à contextualiser ; elle demeure la règle du logiciel actuel.

<a id="cible-reprise-engagements"></a>

### Écrire avant l'effet, sur un support qui survit à la panne visée

**Repère `cible-reprise-engagements` · Arbitrage éditorial de la revue.**

Consolidation de la critique des workflows avec la haute disponibilité v2 et le redémarrage à chaud.

La reprise des workflows utilise la file et le relais du gardien, copiés aux pairs ; elle ne réintroduit pas le journal de réplication disque abandonné. Un engagement irréversible ou auprès d'un tiers attend sa copie accusée par un pair avant émission automatique.

Le moteur prépare une identité stable d'engagement, sa cible, son empreinte, son échéance et son état préparé. Il les inscrit dans la file survivant au cœur, puis attend l'accusé du pair requis. L'émission ne commence qu'après ces deux admissions et une dernière vérification de la garde et de l'échéance.

Sans pair disponible, les réflexes ordinaires continuent. Un engagement irréversible ou externe passe à l'état suspendu et est présenté à un humain ; il ne part pas automatiquement en dégradant sa garantie. Le geste humain direct reste possible sous les protections habituelles, avec une issue honnête et aucun rejeu automatique après une ambiguïté.

Un reçu émis par un module ou service reconnaissant la même identité termine l'engagement sans refaire l'effet. Si l'émission est possible mais le reçu manque, la reprise recherche le statut ; faute de preuve, elle affiche incertain. Une clé d'idempotence ne constitue pas une garantie exactement une fois si le destinataire ne la reconnaît pas.

Le journal d'audit et le journal d'export historique D13 restent des domaines durables distincts. L'abandon du journal de réplication disque ne supprime ni les secrets persistants, ni les définitions validées, ni les transactions d'historique.

Une clé inclut incarnation, époque, exécution, génération et étape à sa création. Une bascule ou une nouvelle incarnation de registre conserve ensuite cette clé originale comme opaque : elle ne la recalcule jamais depuis les nouvelles identités. Une reprise obsolète sans reçu suffisant reste incertaine ; elle ne fabrique pas un nouvel engagement à partir de la même cause.

**Suite et conséquences.** Le support de reprise devient celui du gardien et des pairs, comme proposé dans le document le plus récent. La règle écrire avant l'engagement est conservée.

**Limites.**

- La panne électrique de toutes les copies volatiles conserve une fenêtre perdable depuis l'instantané. Le document ne promet pas une conservation universelle sans support survivant.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/redemarrage-a-chaud.md:675](<../preuves/code/docs/proposition/redemarrage-a-chaud.md.html#L675>) La file du gardien est proposée pour remplacer l'écriture disque des engagements.
- [docs/proposition/critique-workflow.md:1694](<../preuves/code/docs/proposition/critique-workflow.md.html#L1694>) L'acquittement du secours était le point à résoudre entre disponibilité et garantie.
- [docs/proposition/haute-disponibilite-v2.md:254](<../preuves/code/docs/proposition/haute-disponibilite-v2.md.html#L254>) File de reprise en mémoire et copie conforme sans journal de réplication disque.

<a id="cible-limites-memoire"></a>

### Une admission mémoire explicite pour les démarches et leurs produits

**Repère `cible-limites-memoire` · Arbitrage éditorial de la revue.**

Contrat de dimensionnement fixé pour cette consolidation ; valeurs de départ à éprouver à l'intégration.

Le profil compact alloue une zone de travail de 1 Mio, bornée indépendamment de la mémoire des valeurs et du programme compilé. Chaque démarche réserve au plus 16 Kio de produits vivants ; l'admission refuse un départ lorsque sa réservation complète ne tient pas.

Le compilateur calcule le pic des produits simultanément vivants, pas la somme de toutes les sorties du graphe. La réservation est prise au démarrage de la démarche et rendue à sa fin. Un produit est libéré après son dernier lecteur ; aucun produit externe ne rentre dans un espace non réservé.

Le contrat de produit retient au plus 2 000 caractères par texte, 16 champs par objet et 64 cases par démarche, sous un plafond cumulé de 16 Kio d'octets UTF-8 vivants. Les plafonds s'appliquent ensemble : 64 textes maximaux ne sont donc pas admissibles. Une sortie trop grande suit l'issue trop volumineux, sans troncature silencieuse de son sens.

La concurrence d’un workflow est explicitement choisie : séquentiel par défaut ; parallèle sur validation, dix exécutions au plus, sous la même admission globale. Soixante-quatre dossiers au plus résident dans la zone de 1 Mio. La file de départs contient au plus 1 000 causes compactes et opaques, sous le budget global de 2 Mio pour les files de tous les modules. Les plafonds par nombre et par octets s’appliquent ensemble ; une saturation rend une issue visible. Un dossier endormi quitte la RAM de travail pour le stockage segmenté en mémoire du gardien et des pairs ; il revient seulement si sa réservation peut être réadmise. L’instantané périodique est le filet de reprise après perte de toutes ces mémoires ; aucune base de reprise événementielle sur disque n’est réintroduite.

Le 1 Mio est un budget de départ de conception, pas un résultat de banc. Les charges existantes de la mémoire v2 portent surtout sur les réflexes ; le portage doit mesurer ensemble zone, files, courtier, snapshots et processus. Un plafond de cgroup ne remplace pas le budget anonyme de 32 Mio.

Le stockage segmenté des dossiers endormis est lui aussi borné : 2 Mio et 128 dossiers au plus, en-têtes inclus. Les zones de produits, dossiers endormis et files sont comptées séparément puis rapprochées du budget total. Si aucune éviction admissible ne reste, suspendre ou refuser avant d’acquitter la source ; déplacer des octets hors de la zone de travail ne les rend pas gratuits.

**Suite et conséquences.** La fiche d'exécution de 64 octets reste compacte ; elle n'est plus présentée comme la mémoire totale d'une démarche avec texte ou service.

**Limites.**

- Ce dimensionnement ferme le contrat d'admission mais ne constitue pas une mesure validée sur le matériel cible.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:96](<../preuves/code/docs/proposition/critique-workflow.md.html#L96>) Le compilateur connaît l'empreinte, la zone se réserve au départ et les sorties doivent être bornées.
- [docs/proposition/memoire-v2.md:1](<../preuves/code/docs/proposition/memoire-v2.md.html#L1>) Programme et exécution compacte ; banc de référence des réflexes.
- [docs/PERFORMANCE.md:1](<../preuves/code/docs/PERFORMANCE.md.html#L1>) Budgets et définitions des métriques du produit.

<a id="cible-degrade"></a>

### Démarrer dégradé seulement lorsque l'autorité nécessaire est intacte

**Repère `cible-degrade` · Arbitrage éditorial de la revue.**

Choix de consolidation pour fermer l'alternative arrêt global ou poursuite silencieuse.

Une configuration invalide ou une autorité de sécurité illisible empêche l'activation. Une panne d'intégration, d'historique ou d'archive laisse disponibles les fonctions indépendantes et un diagnostic visible ; aucune valeur inconnue n'est fabriquée.

Le démarrage valide les droits, les identités, les définitions et les formats avant tout effet. Si la garde, les droits des personnes ou les secrets nécessaires à l'identité active sont incohérents, le cœur reste en reprise sans commandes physiques ; une page de diagnostic locale et authentifiée explique le défaut.

Un module d'appareil indisponible est inscrit en attente, ses valeurs sont inconnues et les workflows dépendants ne démarrent pas. Une archive injoignable laisse lire la fenêtre locale avec un indicateur de couverture. Une base d'historique indisponible bloque son export et sa purge ; l'énergie ne prétend plus une continuité de compteur non prouvée.

Le superviseur des briques surveille leurs sorties, publie le défaut et relance uniquement les briques reconstructibles depuis une autorité saine. Une brique de sécurité non reconstructible maintient le verrou d'activation et sollicite une intervention. L'interface reste utile pour constater l'état ; elle ne masque pas l'incident derrière un voyant sain.

**Suite et conséquences.** Les pistes d'isolation de la V1 deviennent une politique d'activation explicite, compatible avec les protections des versions récentes.

**Limites.**

- Le mode de diagnostic proposé doit conserver un accès authentifié ; il ne devient pas une porte de commande permissive.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime.md:1](<../preuves/code/docs/proposition/isolation-reactivite-runtime.md.html#L1>) Défauts d'isolation et propagation des erreurs au démarrage.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1>) Cloisons et propriétés d'activation de la cible.
- [docs/components/coeur.md:49](<../preuves/code/docs/components/coeur.md.html#L49>) Supervision, disponibilité et journalisation du runtime actuel.

## Ce que change le courtier central proposé en V6 et consolidé en V7

V5 conservait MQTT aux bords et SSE/REST vers les écrans. V6 propose un courtier Rust embarqué ; V7 rassemble cette cible avec les cloisons et les preuves antérieures. L’intérêt annoncé est un contrat commun permettant des modules dans le binaire ou en processus distinct, avec un hub toujours seul responsable de la vérité et de la garde.

<a id="runtime-centre"></a>

### Le courtier diffuse, le hub décide

**Repère `runtime-centre` · Cible proposée.**

Orientation attribuée à la discussion du 22 octobre ; intégration non constatée.

Les modules publieraient leurs observations sur in/, le hub validerait puis publierait val/. Une surface publierait une demande sur req/ ; le hub appliquerait la garde, émettrait cmd/ puis rendrait res/ à son origine.

Lecture : appareil → module → canon et classement → in/ → hub → état vif à rédacteur unique → sortie critique séquencée dans la file du gardien et vers les pairs → val/ → consommateurs. Les écritures d’audit et l’export D13 restent des flux durables distincts ; aucun journal disque des dossiers ou exécutions n’est ajouté.

Action : écran ou automate → demande canonique et identité d’origine → req/ → garde → cmd/ → voie du module → appareil → issue sur res/.

Le courtier ne devient pas propriétaire de l’état ; le hub conserve spécifications, qualité, horodatage et autorité de commande avec un seul rédacteur. Les consommateurs gardent seulement leurs copies compactes nécessaires ; les propriétaires du hub évitent un détour cmd/ pour écrire leur propre état.

**Suite et conséquences.** V6 remplace l’architecture de transport de V5, pas les invariants de garde. V7 est la consolidation à lire pour la cible complète.

**Limites.**

- Les schémas MQTT ne sont pas du code livré ; rumqttd n’est pas une crate du workspace observé.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v6.md:6](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v6.md.html#L6>) Changement explicite de centre par rapport à V5.
- [docs/proposition/isolation-reactivite-runtime-v7.md:127](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L127>) Vue des sept composants et sujets.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1585](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1585>) Responsabilités du hub.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:443](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L443>) Le cœur actuel possède un broadcast interne.
- [crates/moli-runtime/src/hub.rs:816](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L816>) Les commandes restent des appels directs du hub.

<a id="runtime-courtier"></a>

### Reprendre rumqttd implique une maintenance centrale

**Repère `runtime-courtier` · Cible proposée.**

Choix de reprise consigné par V6/V7 ; correctifs et qualification à réaliser.

Le courtier envisagé est rumqttd 0.20.0, avec liens locaux en mémoire pour les modules internes et écouteurs pour les processus ou clients extérieurs. La conception dépend de corrections sur les autorisations, les caches par sujet, les pertes silencieuses et une panique de connexion.

Le routeur et les codecs seraient repris ; les ACL doivent contrôler publications et abonnements des clients extérieurs à chaque message.

Les sujets de demandes restent stables, avec l’identifiant dans la charge, afin de ne pas alimenter indéfiniment un cache par sujet. Les compteurs doivent être bornés eux aussi.

Un abonné trop lent doit recevoir un signal chiffré de perte. Une sentinelle du routeur doit rendre sa mort visible et provoquer une reprise contrôlée du cœur.

**Suite et conséquences.** V5 ferme la porte de service du courtier externe ; V6 déplace cette responsabilité au centre ; V7 consolide les défauts mesurés et leur coût.

**Limites.**

- Le code tiers a été lu et mesuré dans l’étude, pas éprouvé en longue durée ni sous clients hostiles ; sources tierces non reconsultées ici.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1018](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1018>) Ce qui est gardé et ce qui doit être ajouté à rumqttd.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1566](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1566>) Le routeur devient un composant critique.

<a id="runtime-confiance"></a>

### Isoler un module ne constitue pas son bac à sable

**Repère `runtime-confiance` · Arbitrage éditorial de la revue.**

Cible arrêtée : compte et services limités par instance pendant l’essai ; kit de confiance après revue et promotion authentifiée.

V7 dispense les modules du produit, même isolés, d’ACL par message et confie au kit la formation des sujets. Les ponts extérieurs et appareils MQTT reçoivent au contraire comptes, ACL, taille, débit et file bornés.

Les liens en mémoire constituent le chemin rapide des modules revus et promus. Tout module en essai utilise un compte authentifié limité à son instance et une socket de services limitée à ses capacités.

Un appareil extérieur ne peut écrire que son arbre et jamais cmd/ ni val/. Un secours est en lecture seule.

Un module nouveau ou une nouvelle version passe d’abord en processus isolé après autorisation humaine d’essai. Son compte ne publie ni cmd/ ni val/ et ne lit pas les secrets des autres instances ; l’isolement de crash ne remplace jamais ces droits.

La promotion exige catalogue, revue, sept jours sans incident dans les budgets puis PIN. Les modules avec FFI ou unsafe restent isolés ; aucune promotion automatique ne contourne ce critère.

**Suite et conséquences.** V7 distingue robustesse et loyauté ; monitoring ajoute une période d’observation avant entrée dans le cœur, ce qui demande d’expliciter la confiance pendant cette période.

**Limites.**

- La qualification doit vérifier le refus de publication, l’accès aux services privés et l’impossibilité de forger une origine, dans les deux modes.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1046](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1046>) Table des niveaux de confiance et contrôles par message.
- [docs/proposition/monitoring.md:565](<../preuves/code/docs/proposition/monitoring.md.html#L565>) Règle de placement des modules nouveaux et validés.
- [docs/ARCHITECTURE.md:34](<../preuves/code/docs/ARCHITECTURE.md.html#L34>) Règle 9 : le binaire fait respecter les bornes de l’intégration.

<a id="runtime-retenus"></a>

### Le démarrage lit un état du hub, avec une exception Zigbee

**Repère `runtime-retenus` · Arbitrage éditorial de la revue.**

Cible arrêtée : aucun retenu sur moli/v1, état complet fourni par le hub ; exception Zigbee extérieure strictement bornée.

Tout nouvel abonné lit un état du hub figé à un rang puis suit le flux correspondant. Le courtier repart vide ; seul l’arbre extérieur Zigbee2MQTT conserve les retenus indispensables au catalogue et à la disponibilité, sous plafonds explicites.

Dans le binaire, l’état est lu par appel en mémoire. À l’extérieur, la réponse est découpée en blocs de 4 Kio portant le même rang s.

Le client doit raccorder cet état au flux sans trou ni doublon. Le compteur in/ par module sert également à détecter les observations manquantes avant le hub.

L’exception Zigbee2MQTT est plafonnée à 512 messages et 4 Mio au total, avec 4 Mio maximum pour bridge/devices et 4 Kio pour un message de disponibilité ; le premier plafond atteint refuse la nouvelle rétention et publie une erreur. Aucun code de clavier, ordre, demande, issue ou image n’est retenu. Cette exception du courtier ne réserve pas d’avance sa capacité.

Le client s’abonne d’abord au flux et le met en attente sous les plafonds globaux, lit l’état au rang N, ignore les rangs ≤ N puis applique les suivants. Si le rattrapage dépasse une borne, il relit un état ; les consommateurs critiques restent dégradés tant que leurs transitions perdues ne sont pas réconciliées.

**Suite et conséquences.** Les mesures V6/V7 trouvent un coût proche de 1 Kio par retenu et une livraison initiale tronquée à 200. V7 en tire l’absence de retenus, mais §9.4.3 et un commentaire de §10.2 gardent des termes anciens.

**Limites.**

- Un état complet ne restitue pas une occurrence perdue avant son enregistrement.
- Les plafonds Zigbee sont des choix de synthèse à qualifier sur le catalogue réel ; les anciens bancs ne mesurent pas ce réglage exact.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1062](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1062>) Table de conservation et exception Zigbee2MQTT.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1656](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1656>) État courant servi par le hub.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1568](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1568>) Passage hérité qui parle encore de republier des retenus.

<a id="runtime-services"></a>

### Les services privés restent hors MQTT

**Repère `runtime-services` · Cible proposée.**

Extension G4/G7 du contrat, déjà incorporée au texte consolidé.

Les valeurs courtes ne couvrent pas le coffre, l’appairage, les images, la voix et les fenêtres d’accès. V7 ajoute un canal de services direct dans le binaire et une socket locale authentifiée pour un module isolé.

Le module demande un secret dans son espace, attend l’acquittement durable de son renouvellement puis l’utilise ; la valeur secrète n’entre dans aucun sujet ni journal.

Un code de clavier rejoint uniquement son consommateur privé. Si Zigbee2MQTT rejoint le courtier embarqué, un crochet doit enlever le code avant tout journal de routeur ; avant cela, son courtier externe reste nécessaire.

Les modules qui montent une passerelle HTTP partagée avec l’API restent dans le processus du hub. Le simple contrat MQTT n’est donc pas une promesse de déplacement universel sans adaptation.

**Suite et conséquences.** Le crible brut identifiait ce trou structurel ; V7 §5.1 et annexe D le corrigent. Le rapport brut doit être lu comme trace de l’état antérieur, pas comme preuve que V7 l’ignore encore.

**Limites.**

- Déplacer le filtrage après le courtier constituerait une régression de confidentialité.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:365](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L365>) Canal de services et limites du déplacement.
- [docs/proposition/isolation-reactivite-runtime-v7.md:397](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L397>) Crochet de confidentialité pour clavier avant journal.
- [docs/proposition/isolation-reactivite-runtime-v7.md:11441](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L11441>) Annexe D : corrections intégrées et références du crible anciennes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:2397](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L2397>) Filtrage de propriétés et valeurs privées déjà présent dans le hub actuel.

<a id="runtime-migration"></a>

### Migrer en miroir avant de remplacer les chemins

**Repère `runtime-migration` · Cible proposée.**

Plan livrable proposé, sans autorisation d’implémentation déduite de cette revue.

Le plan V7 commence par un courtier qui reçoit un miroir des publications pendant que les surfaces existantes fonctionnent. Les consommateurs puis les producteurs changent de chemin un par un, chacun avec sa preuve d’acceptation.

Les premières protections sont indépendantes du courtier : rattrapage, bridge/state, sécurité, Handle du cœur, voies et threads peuvent être traités séparément.

Ensuite viennent l’historique abonné, le WebSocket avec coexistence SSE, la façade du kit, les demandes/ordres/issues puis le moteur de workflow.

Zigbee2MQTT ne change de courtier qu’après les ACL et le crochet privé ; l’isolement des modules et la haute disponibilité viennent après les contrats de base.

**Suite et conséquences.** V1 à V4 fournissent les lots de protection ; V5 ajoute transports, radios et sécurité ; V6 change le centre ; V7 rassemble les deux plans.

**Limites.**

- Un jalon marqué « prouvé » dans ce tableau signifie souvent mesuré hors dépôt, pas livré.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:3707](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3707>) Lots indépendants de MQTT et état des preuves.
- [docs/proposition/isolation-reactivite-runtime-v7.md:3740](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L3740>) Migration additive en douze étapes.

## Dire ce qui a été observé et ce qui a réellement été fait

Le contrat proposé corrige une ambiguïté du résultat actuel : un ordre accepté dans une file ne prouve pas un effet physique. Les modules déclareraient ce qu’ils peuvent confirmer, tout en séparant observation, fraîcheur, disponibilité et confidentialité. Le crible a déjà enrichi ces règles ; la qualification des appareils reste distincte.

<a id="runtime-issues"></a>

### Neuf issues pour éviter un succès trompeur

**Repère `runtime-issues` · Cible proposée.**

Contrat enrichi en V7 ; les réponses actuelles restent plus simples.

La cible distingue confirmé, exécuté par un pont, accepté, envoyé non confirmé, peut-être parti, non envoyé, échec, refusé et retenue. Une issue ne peut jamais promettre davantage que le retour déclaré par l’appareil.

Avant l’envoi, la méta annonce le plafond de preuve : état réel, accusé du pont, accusé de prise en charge ou aucun retour.

Le module rend une issue avant l’échéance ; une disparition après émission produit incertain. La garde peut produire refuse ou retenue avant tout envoi.

L’audit durable et l’écran montrent la même connaissance : « exécuté par la box » pour RTS, jamais une position inventée ; une réponse MQTT PUBACK reste une preuve du courtier seulement.

**Suite et conséquences.** V5 proposait trois issues ; V7 passe à neuf après confrontation aux intégrations, puis corrige les plafonds par pilote grâce au crible.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:641](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L641>) Neuf issues et règles de vérité.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-z2m/src/lib.rs:246](<../preuves/code/crates/moli-z2m/src/lib.rs.html#L246>) Succès actuel après try_publish local, sans retour d’état.
- [crates/moli-runtime/src/driver.rs:224](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L224>) Réponse actuelle de pilote Result<(), String>.

<a id="runtime-suivi"></a>

### La confirmation tardive est une suite liée à l’ordre

**Repère `runtime-suivi` · Cible proposée.**

Fenêtre de suivi du contrat V7 ; coût et sémantique physique à qualifier.

Un appareil peut accepter en cinq secondes puis finir plus tard. Le module suit alors l’ordre dans une fenêtre déclarée, conclut une fois par événement corrélé et laisse le hub conclure lui-même si la fenêtre expire sans retour.

Le retour est déclaré par code de commande : point de confirmation, ensemble de valeurs admises, tolérance, éventuel arrêt du mouvement. Un start de robot peut se confirmer sur state plutôt que control.

La lecture brute est comparée avant déduplication : un appareil déjà à la consigne peut confirmer même s’il ne produit aucun nouveau State.

Une suite tardive reçoit l’identifiant de la demande et une seconde trace d’audit durable. Une panne vingt minutes après le démarrage d’un robot reste un nouvel état, pas l’échec rétroactif de son start.

**Suite et conséquences.** G1 et G3 du crible imposent cette suite ; V7 les intègre dans le kit et dans le retour par code.

**Limites.**

- La fenêtre générique de 180 s et les différences de confirmation doivent être éprouvées pour chaque intégration.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:315](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L315>) Retour par code et suivi_s.
- [docs/proposition/isolation-reactivite-runtime-v7.md:682](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L682>) Conclusion unique, comparaison brute et suite tardive.
- [docs/proposition/isolation-reactivite-runtime-v7.md:862](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L862>) Cas robot : lancement contre attente du retour à la base.

<a id="runtime-canon"></a>

### Le canon conserve le sens quand les libellés changent

**Repère `runtime-canon` · Historique.**

Format cible V7, partiellement précédé par les valeurs typées actuelles.

Contrat regroupé dans [donnees-canon](valeurs.md#donnees-canon). Les formulations antérieures restent dans les pièces de provenance.

**Suite et conséquences.** Un seul contrat consolidé fait référence pour ce mécanisme.

**Limites.**

- Le portage doit garder des codes natifs distincts même lorsque deux états ont le même libellé.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:310](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L310>) Méta canonique et codes stables.
- [docs/proposition/isolation-reactivite-runtime-v7.md:333](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L333>) Chaîne lecture et valeur inconnue.
- [docs/proposition/isolation-reactivite-runtime-v7.md:576](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L576>) Évolution des profils déclaratifs.

<a id="runtime-fraicheur"></a>

### Une réponse identique n’est pas toujours une nouvelle mesure

**Repère `runtime-fraicheur` · Historique.**

Règle affinée par G6 ; paragraphe simplifié §5.2 à harmoniser. La résolution détaillée fixe la cible unique ; sa livraison reste à prouver.

Contrat regroupé dans [donnees-qualite](valeurs.md#donnees-qualite). Les formulations antérieures restent dans les pièces de provenance.

**Suite et conséquences.** Un seul contrat consolidé fait référence pour ce mécanisme.

**Limites.**

- Le résumé simplifié ne doit pas conduire à rafraîchir les données anciennes de sources cloud.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:416](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L416>) Présentation simplifiée de la déduplication et du vu.
- [docs/proposition/isolation-reactivite-runtime-v7.md:342](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L342>) Règle corrigée : liste de points et source qui avance.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1699](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1699>) Santé affinée et pauses fournisseur.

<a id="runtime-sante"></a>

### Le silence est interprété selon le type d’appareil

**Repère `runtime-sante` · Cible proposée.**

Santé générique prévue ; disponibilités particulières déjà présentes dans les pilotes.

Le hub proposé calcule un silence maximal à partir du rythme et des pertes tolérées. Il doit distinguer une panne, une veille attendue, un capteur calme et une mesure devenue mauvaise, sans assimiler une sonde illisible à une absence.

Le module déclare rythme, pertes et veille ; le délai devient rythme × (pertes + 1). À l’échéance, disponibilité et qualité se dégradent avec une raison visible.

Une règle lit une valeur mauvaise comme inconnue et ne déclenche pas dessus. Une fraîcheur exigée par point peut être plus courte que la santé globale de l’appareil.

Au retour d’une vraie nouvelle, le hub remet en ligne et reprogramme l’échéance. Un appareil dont le silence constitue le signal, comme une présence, ne reçoit pas un rythme appris arbitraire.

**Suite et conséquences.** V1 dénonce les running trompeurs ; V6 propose la santé ; le crible V7 ajoute veille, pauses et fraîcheur par source.

**Limites.**

- Le statut du module ne suffit pas à prouver la fraîcheur de tous ses points.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7.md:1671](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1671>) Contact, changement, rythme et délai maximal.
- [docs/proposition/isolation-reactivite-runtime-v7.md:1707](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L1707>) Conséquences de l’expiration et retour des nouvelles.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-z2m/src/lib.rs:156](<../preuves/code/crates/moli-z2m/src/lib.rs.html#L156>) Les messages bridge/state et bridge/health tombent encore dans le filtre général bridge/.

<a id="runtime-crible"></a>

### La couverture documentaire ne vaut pas qualification physique

**Repère `runtime-crible` · Qualification restante.**

Crible statique intégré à V7 ; H1 et comportements physiques encore distincts.

Le rapport brut examine 58 lignes d’intégrations et briques, avec 26 écarts transversaux. La V7 publiée a déjà intégré ses corrections de contrat : les reproches à une ancienne V7 ne doivent pas être reproduits comme défauts encore inchangés.

Le crible sépare couvert, réservé, mal couvert et hors modèle ; les propriétaires du hub, les canaux privés et les bibliothèques ne deviennent pas des modules ordinaires par simple renommage.

Pour TaHoma, RTS n’a aucun état de position ; io exige encore des changements de code et la preuve du sens physique de COMPLETED. Pour Roborock, les cartes restent hors du code examiné et le retour au socle appartient à une attente de workflow.

Les anomalies de code à porter sont séparées des trous de contrat : états optimistes, émission sans revérification, boîte de commandes ancienne, réponse IPP trop optimiste. Cette revue ne les transforme pas toutes en vulnérabilités confirmées.

**Suite et conséquences.** Le crible cite l’état V7 lu avant intégration avec des numéros l.NNN périmés ; annexe D précise cette filiation, et §5.10 donne les règles corrigées.

**Limites.**

- Les citations non revérifiées par l’auteur du crible demeurent à confirmer ; aucun appareil n’a été commandé dans cette revue.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/isolation-reactivite-runtime-v7-crible.md:18](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7-crible.md.html#L18>) Verdict et couverture du crible historique.
- [docs/proposition/isolation-reactivite-runtime-v7.md:985](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L985>) Les 26 règles incorporées.
- [docs/proposition/isolation-reactivite-runtime-v7.md:11441](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L11441>) Historique du crible et corrections intégrées.
- [docs/proposition/isolation-reactivite-runtime-v7.md:853](<../preuves/code/docs/proposition/isolation-reactivite-runtime-v7.md.html#L853>) COMPLETED io non vérifié sur box réelle.
