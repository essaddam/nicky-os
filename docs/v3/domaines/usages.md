# Utiliser la maison avec les bons droits et les bonnes confirmations

Les écrans, outils d’agents et accès invités rejoignent les mêmes propriétaires métier. L’interface doit vous montrer ce qui est demandé, permis, envoyé et réellement confirmé.

> Conception consolidée du 24 octobre, reprise en V3. Les statuts historiques ne constituent pas une nouvelle qualification. Les livraisons ultérieures et les limites courantes figurent dans la [synthèse](../synthese.md) et les [tests](../tests/README.md).

## Architecture

Maison expose les pièces et gestes quotidiens ; Atelier montre valeurs, journal, graphes et approbations. REST, SSE, MCP et CLI partagent la garde du serveur. Le plan 2D et la vue 3D lisent une même géométrie. L’identité personnelle, la session PIN et les capacités d’un client remplissent des rôles différents ; les jetons individuels d’agents appartiennent encore à la cible.

Les domaines sensibles gardent leurs contrats. Un résultat de découverte média n’est pas une commande lançable. Une réservation restreint un invité déjà créé humainement, sans créer sa présence ni ouvrir une serrure. La centrale d’alarme possède son moteur pur et ses profils privés ; Alarmo reste opérationnel tant que la bascule n’est pas qualifiée.

## Fonctionnement

À chaque demande, le serveur reconnaît l’origine, vérifie les droits puis applique la garde. Un HTTP 202 signifie une attente d’approbation. Les droits invités sont revérifiés jusque dans le flux et avant l’émission ; une fenêtre expirée ferme l’accès même si l’écran est resté ouvert.

Le SSE ressert un instantané après retard pour retrouver les états autorisés. Il ne peut pas inventer les occurrences perdues. Un code d’alarme passe par un canal privé ; le PIN du dashboard ne donne pas le droit de désarmer. Inconnu, indisponible et confirmé restent visibles séparément.

## Parcours

1. Reconnaître la personne ou le client
2. Filtrer les données et les cibles
3. Appliquer droits et garde vivants
4. Afficher l’issue et la confirmation

## Exemple

La fenêtre invitée expire. Une session déjà ouverte ne conserve aucun droit à commander ; la réservation n’a jamais constitué une preuve de départ physique ou une instruction d’alarme.

## Sécurité : une autorité explicite à chaque frontière

Cible retenue : identité vérifiée, droits limités puis garde déterministe avant chaque effet. Les compléments proposés ici sont des recommandations de conception, distinctes des décisions personnelles du propriétaire et du code déjà livré.

<a id="fondations-garde"></a>

### Une commande reste autorisée jusqu’à son émission

**Repère `fondations-garde` · Documenté comme livré au 24 octobre.**

D0 resserrée le 12 octobre ; permis vivant des commandes récents.

Le serveur décide de l’origine : un en-tête libre ne prouve jamais une autorité humaine. La garde examine pièces natives, étiquettes, membres et opérations sensibles avant routage. Un permis serveur révoqué arrête aussi un ordre déjà pris par le pilote mais non émis.

La valeur est validée avant la garde. Ui, System et Automation portent une intention reconnue ; machines et ouvertures demandent une approbation aux autres origines, Household compris.

Une demande retenue expire après dix minutes, fige le point et l’identité affichée, et exige une décision humaine sur ce point exact. HTTP 202 ne confirme aucun effet.

CommandRequest::abandoned combine échéance, présence de l’appelant et permis vivant. Une délégation composite est limitée aux membres déclarés ; aucun permis n’annule rétroactivement un envoi déjà engagé.

**Suite et conséquences.** Conserver ces invariants dans tous les futurs transports et scénarios.

**Limites.**

- Un acquittement de transport ne prouve pas l’effet physique.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/coeur.md:73](<../preuves/code/docs/components/coeur.md.html#L73>) Garde et origines.
- [docs/components/pilotes.md:995](<../preuves/code/docs/components/pilotes.md.html#L995>) Permis vivant.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/hub.rs:1095](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L1095>) Verdict et opérations sensibles.
- [crates/moli-runtime/src/driver.rs:157](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L157>) Conditions effectives d’émission.

<a id="fondations-identites"></a>

### Remplacer « sans compte » par la matrice d’accès effective

**Repère `fondations-identites` · Raccordement partiel.**

caller.rs actuel ; complément de cible recommandé par la revue.

Les comptes existent : l’appel vient du LAN, de la boucle locale, d’Access, d’une session personnelle ou d’un téléphone limité à ses rapports. La cible conserve ces distinctions et ajoute des jetons individuels de clients agents, à capacités explicites. La lecture LAN ouverte reste une compatibilité actuelle, pas une identité individuelle.

identify établit l’appelant une fois. Une assertion Access n’est reconnue que depuis le tunnel local ; les en-têtes de proxy n’accordent pas de privilège local.

L’inconnu atteint seulement connexion, session, rachat d’invitation et retour public Netatmo. Un compte personnel peut reconnaître un membre hors LAN ; l’invité reste filtré côté serveur.

Cible complète : principal, capacités de route, périmètre de pièces puis garde d’effet. Les jetons d’agent sont révocables, hachés côté serveur, limités dans le temps et journalisés sous une identité établie.

**Suite et conséquences.** Documenter l’existant ; livrer ces jetons et la protection des lectures sensibles avant une exposition étendue.

**Limites.**

- Aucun jeton individuel MCP n’est prouvé par le code consulté ; cette partie reste une cible.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/api.md:48](<../preuves/code/docs/components/api.md.html#L48>) Ancienne lecture ouverte.
- [docs/ARCHITECTURE.md:420](<../preuves/code/docs/ARCHITECTURE.md.html#L420>) Ancien paragraphe sans compte.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/caller.rs:29](<../preuves/code/crates/moli-api/src/caller.rs.html#L29>) Via inclut Person et Phone.
- [crates/moli-api/src/caller.rs:298](<../preuves/code/crates/moli-api/src/caller.rs.html#L298>) Rattachement aux personnes.

<a id="fondations-sessions"></a>

### Le PIN humain et le mot de passe personnel sont deux preuves

**Repère `fondations-sessions` · Documenté comme livré au 24 octobre.**

Sessions et invitations datées intégrées ; D0 actuelle.

Le PIN autorise validation, libération d’ordre et intervention dans une pièce protégée. Le mot de passe personnel établit une identité et des droits ; il ne vaut pas automatiquement PIN. La cible conserve cette distinction dans l’interface et les contrats.

La session PIN est liée à Caller::key et à l’empreinte du code, dure trente jours et tombe lorsque le PIN change. Les budgets d’échec par appelant et par foyer limitent les essais distribués.

L’invité est actif dans [starts, expires), éventuellement sous une réservation fraîche. Ces droits sont revérifiés par requête, pendant SSE et avant l’émission d’un ordre déjà pris.

Le rachat d’invitation est réservé durablement avant mutation du mot de passe. Deux requêtes concurrentes ne consomment pas deux fois le même code ; un échec après admission impose son renouvellement.

**Suite et conséquences.** Garder comptes pour l’identité et PIN pour les actes engageants ; restaurer leurs dépendances ensemble.

**Limites.**

- Les secrets de session et le registre people.json ne sont pas encore sauvegardés ensemble.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/api.md:130](<../preuves/code/docs/components/api.md.html#L130>) Sessions PIN.
- [docs/components/api.md:973](<../preuves/code/docs/components/api.md.html#L973>) Invitations et dates.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/caller.rs:64](<../preuves/code/crates/moli-api/src/caller.rs.html#L64>) Liste serveur des routes invitées.
- [crates/moli-api/src/caller.rs:315](<../preuves/code/crates/moli-api/src/caller.rs.html#L315>) Sessions personnelles reconnues.

<a id="fondations-coffre"></a>

### Un coffre durable et une clé maître irremplaçable

**Repère `fondations-coffre` · Documenté comme livré au 24 octobre.**

Règle du dépôt et SecretStore ; synchronisation fichier puis répertoire.

Les secrets sont chiffrés dans secrets.enc et rangés par instance ; aucune surface ne doit servir leur valeur. La clé maître existante est conservée séparément de la sauvegarde générale et jamais régénérée pour réparer une erreur. L’activation mémoire suit uniquement une écriture durable réussie.

ChaCha20-Poly1305 protège le coffre. La CLI reçoit la valeur par entrée standard ; TOML ne contient qu’un nom ou une référence de secret.

Chaque mutation recharge le contenu courant du disque, chiffre, synchronise le temporaire, renomme puis synchronise le répertoire. Un échec de cette dernière étape peut laisser le nouveau fichier sur disque sans l’activer en mémoire.

L’amorçage d’une maison neuve peut créer master.key privé. La cible d’exploitation fournit ensuite cette même clé par gestionnaire de secrets et fichier mémoire monté en lecture seule ; pins et jeux OAuth suivent le coffre.

**Suite et conséquences.** Conserver le coffre séparé des mesures et rattacher toutes ses dépendances au registre de restauration.

**Limites.**

- Une copie du coffre sans la clé est inutilisable.
- Une primitive atomique ne fournit pas un verrou interprocessus.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/coeur.md:125](<../preuves/code/docs/components/coeur.md.html#L125>) Coffre.
- [docs/components/exploitation.md:45](<../preuves/code/docs/components/exploitation.md.html#L45>) Clé maître.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/secrets.rs:142](<../preuves/code/crates/moli-runtime/src/secrets.rs.html#L142>) Mutation depuis le contenu courant.
- [crates/moli-runtime/src/labels.rs:26](<../preuves/code/crates/moli-runtime/src/labels.rs.html#L26>) Durabilité avant activation.

<a id="fondations-confidentialite"></a>

### Codes et données sensibles restent hors des flux généraux

**Repère `fondations-confidentialite` · Raccordement partiel.**

Contrat privé Z2M et PRIVACY ; classification cible recommandée.

Les codes de clavier empruntent un canal privé interne et ne deviennent ni points, ni historique, ni SSE. Position précise et Wi-Fi sont filtrés pour l’assistant. La cible généralise ces règles par une classification et des droits de lecture, distincts de la garde d’écriture.

Le canal clavier contient seize entrées au plus, n’accepte pas un retained comme saisie et masque le code dans son type et son audit. Les anciens fichiers actifs sont nettoyés avant les surfaces ; un nettoyage impossible ferme le démarrage.

Les images protégées exigent une session humaine et sont refusées en MCP. Le filtrage d’un assistant ne suffit pas à protéger une lecture LAN directe : les deux frontières doivent être décrites.

Position mobile, transcription choisie et notifications Expo/Apple sont des flux consentis séparément. Retirer l’application ne prouve pas la purge des anciennes données côté serveur, historique et sauvegardes.

**Suite et conséquences.** Publier la matrice donnée → lecteurs → durée → sauvegarde → effacement, en gardant les exclusions techniques actuelles.

**Limites.**

- Le nettoyage des fichiers actifs ne répare pas les anciennes sauvegardes ni les services extérieurs.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:892](<../preuves/code/docs/components/pilotes.md.html#L892>) Canal privé et nettoyage.
- [docs/PRIVACY.md:11](<../preuves/code/docs/PRIVACY.md.html#L11>) Flux mobiles.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/driver.rs:558](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L558>) Soumission privée des claviers.
- [crates/moli-assistant/src/lib.rs:1392](<../preuves/code/crates/moli-assistant/src/lib.rs.html#L1392>) Historique privé refusé à l’assistant.

<a id="fondations-transports"></a>

### Épingler avant d’authentifier et borner chaque échange

**Repère `fondations-transports` · Documenté comme livré au 24 octobre.**

D2/D5 et briques moli-net ; contrat réseau commun.

Le TLS public valide une autorité publique ; le TLS local épingle le certificat de l’appareil après un premier contact assumé. L’empreinte est durable avant tout secret, puis un changement est refusé. Chaque échange possède taille et délai ; ses erreurs distinguent avant et après envoi.

PinnedHttps peut réutiliser les connexions pour les lectures rejouables. Les effets utilisent send_once, plain_if ou un transport suivi : une réponse perdue après émission reste un résultat incertain.

Les nouveaux clients réseau ont des destinations fixes fournies par l’humain, sans redirection suivie, URL de réponse, JavaScript évalué ni entité XML externe. HTTP authentifié exige allow_plain_auth explicite.

Les plafonds généraux de moli-net ne remplacent pas les limites plus petites des protocoles : cookies, jetons, corps complets, nombre de requêtes, rétablissement de session, backoff et arrêt annulable.

**Suite et conséquences.** Réutiliser ces transports et nommer chaque exception avec sa conséquence sur l’identité.

**Limites.**

- TOFU ne prouve pas l’authenticité du premier interlocuteur.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:113](<../preuves/code/docs/components/pilotes.md.html#L113>) Briques partagées.
- [docs/components/reseau.md:64](<../preuves/code/docs/components/reseau.md.html#L64>) Contrat natif commun.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-net/src/lib.rs:45](<../preuves/code/crates/moli-net/src/lib.rs.html#L45>) Délais et corps.
- [crates/moli-net/src/lib.rs:539](<../preuves/code/crates/moli-net/src/lib.rs.html#L539>) Envoi unique.

## Surfaces : mêmes contrats pour famille, scripts et agents

La façade conserve identité serveur, garde et résultats honnêtes sur REST, SSE, MCP et CLI pendant l’évolution du runtime. Le Hub actuel utilise encore un broadcast local ; la cible globale de bus est traitée dans la section architecture.

<a id="fondations-rest"></a>

### REST : schémas versionnés et méthodes sans ambiguïté

**Repère `fondations-rest` · Raccordement partiel.**

Routeur actuel et cinq schémas OpenAPI spécialisés.

Un routeur sert dashboard, REST, SSE et MCP sur le même port, sous gardes communes. La cible est une référence consolidée qui décrit pour chaque route accès, corps, version attendue et niveau d’acquittement. Les schémas spécialisés actuels précisent déjà les primitives sans inventer de nouvelles surfaces.

POST /api/command garde la même enveloppe pour compteur, minuteur et temporel. Un request_id conservé évite une seconde intention pour compteur/minuteur ; le temporel incertain exige redémarrage et relecture avant nouvelle affectation.

Dépendances : GET lit, PUT prépare le brouillon avec expected ; GET /preview fige versions/consommateurs, POST /approve publie cet aperçu exact avec PIN. Corps ordinaires 256 Kio, confirmation 512 Kio.

Scènes : GET preview puis POST run rend 202 d’admission, GET résultat rend les cibles et POST cancel révoque ce qui n’est pas émis. Publier une définition, admettre une exécution et confirmer l’effet sont trois opérations différentes.

**Suite et conséquences.** Garder ces méthodes du code comme contrat unique et mutualiser types/erreurs entre les schémas.

**Limites.**

- L’ancien tableau d’erreurs cite encore un plafond 2 Mo « à vérifier », incompatible avec l’introduction et le routeur.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/api/counter-command.openapi.yaml:7](<../preuves/code/docs/api/counter-command.openapi.yaml.html#L7>) Commande compteur.
- [docs/api/timer-command.openapi.yaml:7](<../preuves/code/docs/api/timer-command.openapi.yaml.html#L7>) Commande minuteur.
- [docs/api/temporal-command.openapi.yaml:7](<../preuves/code/docs/api/temporal-command.openapi.yaml.html#L7>) Commande temporelle.
- [docs/api/dependencies.openapi.yaml:35](<../preuves/code/docs/api/dependencies.openapi.yaml.html#L35>) CAS et validation.
- [docs/api/scenes.openapi.yaml:25](<../preuves/code/docs/api/scenes.openapi.yaml.html#L25>) Admission de scène.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/dependencies.rs:17](<../preuves/code/crates/moli-api/src/dependencies.rs.html#L17>) Méthodes GET/PUT/GET preview/POST approve effectives.
- [crates/moli-api/src/scenes.rs:13](<../preuves/code/crates/moli-api/src/scenes.rs.html#L13>) Méthodes de scène effectives.

<a id="fondations-sse"></a>

### État rattrapable et occurrence perdue sont différents

**Repère `fondations-sse` · Raccordement partiel.**

SSE actuel ; contrat de lacune explicite recommandé.

Le flux principal s’abonne avant l’instantané puis renvoie une photo si son consommateur prend du retard. Il filtre les invités et réévalue leurs droits. La cible garde ce rattrapage pour les états et signale explicitement les lacunes d’occurrences ou d’exécutions que la photo ne peut reconstituer.

Le broadcast borné n’est pas un journal durable de livraison. Une occurrence n’appartient pas à state.json et n’est pas restaurée par un snapshot.

Une photo fraîche rétablit la valeur actuelle, jamais le nombre d’appuis ou les transitions manquées. Les reçus métier et horizons de consommation sont des contrats distincts.

automations/live perd historiquement les messages retardés sans resynchronisation documentée. La cible impose signal de lacune/version, relecture des définitions/exécutions et reconnexion propre, avec les quotas de flux existants.

**Suite et conséquences.** Unifier reconnexion et lacunes ; garder la page Home Assistant comme pédagogie, jamais comme preuve Moli.

**Limites.**

- Un instantané ne remplace pas un journal d’occurrences.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/api.md:628](<../preuves/code/docs/components/api.md.html#L628>) SSE actuel.
- [docs/show-me-home-assistant.html:415](<../preuves/code/docs/show-me-home-assistant.html.html#L415>) Durées explicitement pédagogiques.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/sse.rs:101](<../preuves/code/crates/moli-api/src/sse.rs.html#L101>) Réévaluation des droits.
- [crates/moli-runtime/src/hub.rs:591](<../preuves/code/crates/moli-runtime/src/hub.rs.html#L591>) Broadcast courant.

<a id="fondations-mcp-cli"></a>

### MCP et CLI : clients sans pouvoir d’approbation

**Repère `fondations-mcp-cli` · Raccordement partiel.**

API d’agent actuelle, enrichie par dépendances et scènes.

MCP lit, prépare des brouillons et commande sous garde ; les scènes permises passent aussi par leurs contrats. La CLI moderne joint le serveur propriétaire au lieu de créer une deuxième autorité métier. La cible ajoute des capacités individuelles sans donner d’approbation humaine aux outils d’agent.

Une commande gardée renvoie awaiting_human_approval, pas un succès physique ; l’agent relaie la demande sans réessai automatique. Les erreurs métier restent isError et les résultats JSON textuels.

Le chiffre historique de quatorze outils n’est plus l’inventaire courant : dépendances, durées et scènes ont des outils dans mcp.rs. Les signatures du code et les schémas spécialisés priment.

Le SQL libre SQLite actuel reste borné ; la cible de stockage le remplace par lecture structurée. Une origine CLI de boucle locale ne doit jamais être assimilée au PIN, et un principal agent ne publie pas un courant validé.

**Suite et conséquences.** Générer l’inventaire effectif et ses permissions ; introduire les jetons individuels avant l’accès distant étendu.

**Limites.**

- Aucun jeton individuel MCP n’est démontré dans le code lu.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/api.md:694](<../preuves/code/docs/components/api.md.html#L694>) MCP historique.
- [docs/components/api.md:1034](<../preuves/code/docs/components/api.md.html#L1034>) Outils récents.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-api/src/mcp.rs:198](<../preuves/code/crates/moli-api/src/mcp.rs.html#L198>) Dépendances présentes.
- [crates/moli-api/src/mcp.rs:279](<../preuves/code/crates/moli-api/src/mcp.rs.html#L279>) Exécution de scène distincte de publication.

<a id="fondations-contrat-pilote"></a>

### Le pilote déclare identité, fraîcheur, ordre et arrêt

**Repère `fondations-contrat-pilote` · Raccordement partiel.**

Trait Driver et discipline actuelle des commandes.

Le pilote publie dans sa seule instance et passe par le hub pour l’autorité des commandes. Le superviseur vide les files et marque hors ligne avant relance. La cible exige un contrat explicite de capacités, identité, fraîcheur, résultats, arrêt et qualification pour chaque famille.

Le superviseur courant relance retours et panic avec backoff 1–60 s. Il ne faut pas lui attribuer une isolation future par thread ou processus qui n’est pas encore intégrée.

Une instance absente/désactivée ne crée ni tâche périodique ni passerelle. Après chaque attente réseau, le transport recontrôle abandon, échéance et permis ; un effet émis garde son résultat même après départ du client.

Dernier rapport, dernier changement, disponibilité et capacité absente sont distincts. Une valeur inchangée peut être fraîche sans nouvelle ligne d’historique ; HTTP 200 peut contenir une mesure périmée. Les bornes globales de mémoire restent au processus, pas multipliées par module.

**Suite et conséquences.** Conserver le trait et uniformiser les résultats typés sans prétendre la migration runtime réalisée.

**Limites.**

- La file hub de 64 ne remplace pas la file plus petite de chaque pilote.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/pilotes.md:9](<../preuves/code/docs/components/pilotes.md.html#L9>) Trait et superviseur.
- [docs/components/pilotes.md:49](<../preuves/code/docs/components/pilotes.md.html#L49>) Ordres et résultats.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/supervisor.rs:16](<../preuves/code/crates/moli-runtime/src/supervisor.rs.html#L16>) Bornes de relance.
- [crates/moli-runtime/src/driver.rs:585](<../preuves/code/crates/moli-runtime/src/driver.rs.html#L585>) Prise et rejet des commandes abandonnées.

## Comprendre globalement, puis ouvrir le détail

Vue globale : Maison simplifie l’usage quotidien et Atelier expose les détails techniques. Le plan 2D/3D livré représente la maison ; les vues de modes et de dossiers de démarches décrivent encore une expérience future.

<a id="usages-maison-atelier"></a>

### Deux niveaux d’interface sur le même état

**Repère `usages-maison-atelier` · Documenté comme livré au 24 octobre.**

Maison et Atelier documentés et présents ; caractéristiques chiffrées de la doc datées.

Maison présente les pièces, alertes et commandes de la famille. Atelier expose appareils, valeurs, journal et approbations pour comprendre ou configurer ce qui se passe.

Entrer par l’accueil et ses informations utiles ; montrer une alerte quand un problème ou une approbation existe.

Ouvrir une pièce ou un équipement pour ses réglages et son état réel, avec une indisponibilité distincte de sa dernière valeur.

Passer à Atelier ou Système pour l’explication technique ; partager un seul flux SSE au lieu d’en ouvrir un pour chaque carte.

**Suite et conséquences.** La revue conserve ce double accès global/détaillé ; elle ne réduit pas tout le produit à une liste de modules internes.

**Limites.**

- La documentation de certaines pages conserve des limites anciennes ; le rôle d’une vue est prouvé séparément de la disponibilité de chaque intégration.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/dashboard.md:3](<../preuves/code/docs/components/dashboard.md.html#L3>) Deux visages et flux partagé.
- [docs/components/dashboard.md:13](<../preuves/code/docs/components/dashboard.md.html#L13>) Pages familiales et détails.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [web/src/maison/pages/Accueil.svelte:40](<../preuves/code/web/src/maison/pages/Accueil.svelte.html#L40>) Commandes du mode sur l’accueil.

<a id="usages-editeur-zoom"></a>

### L’éditeur montre le comportement avant la validation

**Repère `usages-editeur-zoom` · Raccordement partiel.**

Éditeur actuel livré ; enrichissements de la critique encore proposés.

L’éditeur actuel relie les étapes, décrit le graphe et affiche problèmes et exécutions. La cible doit aussi montrer les lectures de données, l’ordre réel, les issues et ce qui sera autorisé, pour ne pas faire valider seulement un dessin.

Choisir les cibles par nom et pièce, régler types, durées et jours, puis lire la phrase produite par le serveur.

Consulter portée protégée, identité native et dernière exécution ; confirmer la version exacte par PIN.

Proposition de zoom : numéroter les branches séquentielles, distinguer lecture en pointillé et ensuite, montrer place mémoire, origine et produits effectivement disponibles.

**Suite et conséquences.** Le canevas reste utile ; la critique corrige les ambiguïtés entre flux de données et ordre d’exécution et propose une validation de comportement.

**Limites.**

- La maquette de règles citée par la critique est absente du dépôt consulté ; ses détails sont rapportés par le document, pas inspectés directement.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/automatismes.md:120](<../preuves/code/docs/components/automatismes.md.html#L120>) Éditeur actuel.
- [docs/proposition/critique-workflow.md:1380](<../preuves/code/docs/proposition/critique-workflow.md.html#L1380>) Ordre et lectures.
- [docs/proposition/critique-workflow.md:1634](<../preuves/code/docs/proposition/critique-workflow.md.html#L1634>) Évolution de la maquette.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-automation/src/run.rs:186](<../preuves/code/crates/moli-automation/src/run.rs.html#L186>) Ordre réel du parcours ; preuve à refléter dans l’éditeur.

<a id="usages-page-modes"></a>

### Accueil compact, page Modes complète

**Repère `usages-page-modes` · Cible proposée.**

Cible consolidée retenue par la revue ; réalisation non annoncée comme livrée. Page générique et référence principale configurée non annoncées comme livrées.

Le mode principal reste accessible en un geste sur l’accueil. Une page Modes construite depuis les définitions doit montrer tous les groupes visibles sans modifier le code de l’interface à chaque ajout.

Afficher pour chaque groupe état, portée, provenance, paire précédente/suivante, qualité et prochaine échéance.

Ouvrir le détail des réactions, profils liés, dérogation et journal ; distinguer courant publié et brouillon.

Pour une session temporaire, présenter Terminer et restaurer et l’aperçu des points repris ou ignorés ; une simulation ne change aucun contexte.

**Suite et conséquences.** Remplace la recherche par suffixe du seul mode principal par une référence déclarée, en conservant son identité et les graphes existants.

**Limites.**

- Ne pas annoncer des routes proposées ou des cartes dynamiques de modes comme des écrans déjà disponibles.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/modes.md:435](<../preuves/code/docs/proposition/modes.md.html#L435>) Accueil et page Modes.
- [docs/proposition/modes.md:463](<../preuves/code/docs/proposition/modes.md.html#L463>) Éditeur et aperçu.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [web/src/maison/pages/Accueil.svelte:42](<../preuves/code/web/src/maison/pages/Accueil.svelte.html#L42>) Sélecteur actuel adossé au suffixe de l’aide.

<a id="usages-plan-2d"></a>

### Plan 2D vivant à partir de données de maison

**Repère `usages-plan-2d` · Documenté comme livré au 24 octobre.**

Principe D11 et rendu SVG présents ; aucune donnée privée recopiée dans la revue.

Le plan est une donnée géométrique par étage, pas seulement une image de fond. Le rendu 2D peut changer d’habillage, zoomer et montrer appareils, ouvertures et lumières sans changer cette donnée.

Décrire murs, pièces, ouvertures, éléments et appareils ; garder possible un étage en simple image.

Afficher les halos dans les limites de pièce et ouvrir le détail d’un appareil au toucher ; un groupe Hue ne devient pas une lampe supplémentaire sur le plan.

En édition, déplacer ou ajouter les éléments puis enregistrer avec la validation humaine prévue pour le plan.

**Suite et conséquences.** D11 remplace la dépendance exclusive à une image fixe ; les mêmes données servent aux vues 2D et 3D.

**Limites.**

- Un halo ou une pastille reflète un état disponible ; il ne qualifie pas une position de personne ni une présence réelle.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/dashboard.md:22](<../preuves/code/docs/components/dashboard.md.html#L22>) Plan dessiné, image et édition.
- [docs/ARCHITECTURE.md:166](<../preuves/code/docs/ARCHITECTURE.md.html#L166>) D11 : maison donnée, rendu habillage.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [web/src/maison/pages/Plan.svelte:6](<../preuves/code/web/src/maison/pages/Plan.svelte.html#L6>) Import du rendu Drawing.
- [web/src/maison/pages/Plan.svelte:550](<../preuves/code/web/src/maison/pages/Plan.svelte.html#L550>) Rendu et édition 2D.

<a id="usages-plan-3d"></a>

### Vue 3D issue du même plan, chargée à la demande

**Repère `usages-plan-3d` · Documenté comme livré au 24 octobre.**

Rendu 3D présent ; pas une simulation physique ni une preuve de localisation.

La vue 3D empile les étages et représente murs, meubles et lumières à partir du même plan. Elle aide à se repérer et à ouvrir un équipement, sans créer une seconde source de vérité géométrique.

Charger three.js seulement au besoin ; sélectionner un étage et adapter la coupe des murs pour voir les pièces.

Placer meubles et ouvertures depuis les données communes ; conserver les interactions tactiles avec les appareils.

Distinguer la représentation spatiale des estimations BLE futures et de leurs règles de visibilité par personne.

**Suite et conséquences.** Étend la vue 2D décidée par D11 ; l’existence d’une scène 3D ne livre pas le suivi des occupants imaginé dans les vidéos.

**Limites.**

- Le coût courant de ce rendu n’est pas mesuré à nouveau ici ; aucune capture privée ou preuve physique n’est créée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/dashboard.md:22](<../preuves/code/docs/components/dashboard.md.html#L22>) Fonctionnement de la vue 3D.
- [docs/proposition/critique-workflow.md:1654](<../preuves/code/docs/proposition/critique-workflow.md.html#L1654>) Contradictions de localisation à trancher dans les scénarios.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [web/src/maison/plan/House3D.svelte:6](<../preuves/code/web/src/maison/plan/House3D.svelte.html#L6>) Composant et chargement à la demande.
- [web/src/maison/pages/Plan.svelte:547](<../preuves/code/web/src/maison/pages/Plan.svelte.html#L547>) Usage effectif de la vue 3D.

<a id="usages-personnes-invites"></a>

### Personnes, droits et vue invitée avec ouverture du détail utile

**Repère `usages-personnes-invites` · Documenté comme livré au 24 octobre.**

Invitations datées et vue restreinte présentes ; mémoire de personne et capacités restent distinctes.

Un invité reçoit des pièces et une période, avec une réservation facultative. Son interface remplace les pages complètes par les seules pièces permises et ferme les commandes lorsque la politique ou le flux ne permet plus d’agir.

Préparer humainement dates début inclus et fin exclue, pièces et éventuelle liaison au séjour.

Afficher code, lien et QR local ; le lien est copié par une personne et n’est pas envoyé automatiquement par Moli.

À chaque requête et avant les données SSE, relire la validité ; l’invitation ne donne pas accès aux modes globaux, aux dossiers d’autrui ou à la gestion d’alarme.

**Suite et conséquences.** L’accès invité est déjà spécialisé ; il ne doit pas être élargi implicitement par les futurs écrans de modes, mémoire ou catalogue.

**Limites.**

- Un compte ouvert avant la fin du séjour ne prolonge aucun droit ; le QR n’est pas un mécanisme de partage à des tiers sans geste humain.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/dashboard.md:120](<../preuves/code/docs/components/dashboard.md.html#L120>) Invitation et écran invité.
- [docs/components/reservations.md:56](<../preuves/code/docs/components/reservations.md.html#L56>) Droits vivants et flux.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/reservations.rs:87](<../preuves/code/crates/moli-runtime/src/reservations.rs.html#L87>) Contrôle vivant de la fenêtre liée.

## Médias : découvrir, choisir, puis prouver ce qui peut être lancé

Vue globale : le domaine de découverte R1 est pur et fondé sur des fixtures synthétiques. Ses identités, offres et contrôles de sélection existent, mais aucun catalogue réel ni lancement depuis cette découverte n’est raccordé.

<a id="usages-identites-medias"></a>

### Un contenu et ses références fournisseur restent distincts

**Repère `usages-identites-medias` · Raccordement partiel.**

Domaine pur R1 livré ; sources réelles non raccordées.

Un film, épisode, chaîne ou replay possède une identité dans sa source. Un identifiant de métadonnées ou numéro de chaîne affiché ne se transforme jamais en identifiant lançable par simple conversion.

Conserver la paire source et identifiant comme clé ; garder titre, année, langue et parents seulement lorsqu’ils sont connus.

Différencier série, saison, épisode spécial, diffusion, portail et collection ; garder les références fournisseur avec namespace et provenance.

Vérifier que les références utilisées pour choisir proviennent bien du contenu et de l’offre concernés, sans rapprochement par titre seul.

**Suite et conséquences.** Pose le contrat pour les futures découvertes et adaptateurs ; ne remplace ni un lecteur ni son mécanisme de lancement.

**Limites.**

- Deux titres identiques ne suffisent pas à prouver la même œuvre ni le même droit de lecture.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/medias.md:15](<../preuves/code/docs/components/medias.md.html#L15>) Identités et types.
- [docs/components/medias.md:82](<../preuves/code/docs/components/medias.md.html#L82>) Frontières sans cible opérationnelle.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-media-catalog/src/selection.rs:21](<../preuves/code/crates/moli-media-catalog/src/selection.rs.html#L21>) Contrôle offre/contenu et type.
- [crates/moli-media-catalog/src/selection.rs:42](<../preuves/code/crates/moli-media-catalog/src/selection.rs.html#L42>) Référence fournisseur requise.

<a id="usages-offres-medias"></a>

### L’offre ne prouve pas l’abonnement ni l’accès du foyer

**Repère `usages-offres-medias` · Raccordement partiel.**

Modèle Offer livré ; vérification d’accès future.

L’identité de l’œuvre et son offre commerciale sont deux objets différents. Une offre conserve fournisseur, pays, monétisation, formule, dates et entitlement, et une donnée inconnue reste inconnue.

Contrôler le pays et les bornes temporelles de l’offre ; ne pas transformer abonnement en location.

Conserver provenance et fraîcheur des relevés du contenu et de l’offre ; une date de fin inconnue ne signifie pas illimitée.

Au futur lancement, vérifier l’accès réel du foyer chez l’adaptateur, y compris après attente d’une approbation.

**Suite et conséquences.** Sépare la découverte des droits d’usage effectifs ; aucun achat ou abonnement partenaire n’est créé par R1.

**Limites.**

- Une capacité déclarée par un lecteur ou un client ne constitue pas une preuve officielle ou matérielle.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/medias.md:26](<../preuves/code/docs/components/medias.md.html#L26>) Offres et entitlement.
- [docs/components/medias.md:89](<../preuves/code/docs/components/medias.md.html#L89>) Contexte d’offre et accès à conserver jusqu’à émission.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-media-catalog/src/selection.rs:51](<../preuves/code/crates/moli-media-catalog/src/selection.rs.html#L51>) Dates et fraîcheur contrôlées.

<a id="usages-recherche-medias"></a>

### Recherche bornée et états de source explicites

**Repère `usages-recherche-medias` · Raccordement partiel.**

Validation des requêtes/pages livrée ; service de recherche et cache non raccordés.

La recherche R1 cible France et métadonnées françaises. Elle distingue une recherche réussie sans résultat d’une source indisponible, non configurée, hors quota ou trop lente.

Valider une requête de 4 Kio maximum et un texte borné ; normaliser seulement les alias et espaces prévus.

Contrôler identités, parents, offres, fraîcheur et état de chaque source sur des pages de 20 résultats par défaut, 50 au maximum.

Limiter la réponse à 256 Kio sans construire une deuxième copie complète ; ne jamais servir les fixtures comme un vrai catalogue.

**Suite et conséquences.** La tranche A établit un schéma et ses vérifications ; la tranche B doit encore raccorder découverte et API avec provenance.

**Limites.**

- Les budgets de cache et d’enveloppe active de l’étude ne sont ni implémentés ni mesurés par cette tranche.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/medias.md:36](<../preuves/code/docs/components/medias.md.html#L36>) États et absence de snapshot.
- [docs/components/medias.md:47](<../preuves/code/docs/components/medias.md.html#L47>) Interfaces et bornes.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-media-catalog/src/lib.rs:1](<../preuves/code/crates/moli-media-catalog/src/lib.rs.html#L1>) Crate de domaine pur, distincte du réseau et runtime.

<a id="usages-lancement-media"></a>

### Ouvrir une fiche n’est pas lancer exactement le contenu

**Repère `usages-lancement-media` · Raccordement partiel.**

Frontière de sélection livrée ; PlayExact refusé dans R1.

La sélection distingue OpenDetails et PlayExact, sans repli automatique vers une application. Même un résultat positif de métadonnées ne constitue pas l’autorisation d’envoyer une commande à un lecteur.

Vérifier type, fournisseur, intention, référence explicite, dates et fraîcheur.

Pour OpenDetails, rendre seulement RequiresAdapterEvidence ; l’adaptateur futur doit encore établir la preuve et construire sa cible.

Refuser PlayExact dans cette tranche, même si le client prétend posséder cette capacité ; ne pas déclarer un lancement au vu d’une simple recherche.

**Suite et conséquences.** Conserve une frontière stricte entre découverte et commande ; l’existence des pilotes Cast/Android TV ailleurs ne raccorde pas automatiquement le catalogue.

**Limites.**

- Une URL syntaxiquement HTTPS ne prouve ni origine officielle ni sécurité du futur accès réseau.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/medias.md:41](<../preuves/code/docs/components/medias.md.html#L41>) Intentions et preuve d’adaptateur.
- [docs/components/medias.md:56](<../preuves/code/docs/components/medias.md.html#L56>) PlayExact refusé.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-media-catalog/src/selection.rs:63](<../preuves/code/crates/moli-media-catalog/src/selection.rs.html#L63>) Refus effectif de PlayExact et seul retour positif.

<a id="usages-medias-modules"></a>

### Média généré ou conversation : garder le moteur petit

**Repère `usages-medias-modules` · Cible proposée.**

Frontière retenue : demande vers un module, produit de type référence ; ni média lourd ni dialogue dans le moteur.

Une chanson, une voix générée ou un journal audiovisuel n’a pas à vivre dans le dossier d’un workflow. La démarche demande le travail à un module et reçoit une référence bornée, pendant que le module garde le média et ses contraintes.

Confier génération, collection ou dialogue au module qui sait les gérer ; garder dans le workflow demande, issue et référence.

Définir autorisations, visibilité, durée de conservation et possibilité de lecture avant de transmettre la référence.

Prévoir refus, indisponibilité et résultat tardif sans bloquer la commande déterministe des appareils.

**Suite et conséquences.** Écarte l’ajout d’un dialogue général ou d’une boucle sur chaque élément dans le moteur ; complète le rôle de la zone de produits.

**Limites.**

- Aucun module de génération nouveau, droit de contenu ou service externe n’est prouvé par cette frontière conceptuelle.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/proposition/critique-workflow.md:1489](<../preuves/code/docs/proposition/critique-workflow.md.html#L1489>) Ce qui reste hors du workflow.
- [docs/proposition/critique-workflow.md:621](<../preuves/code/docs/proposition/critique-workflow.md.html#L621>) Données volumineuses gardées chez leur module.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-media-catalog/src/lib.rs:1](<../preuves/code/crates/moli-media-catalog/src/lib.rs.html#L1>) Catalogue pur distinct des sorties et générateurs.

## Alarme, réservations et accès : des responsabilités séparées

Vue globale : la centrale complète est une cible validée, dont le moteur pur et les profils privés existent. Alarmo garde le rôle opérationnel tant que la bascule n’est pas qualifiée ; le lecteur ICS et les accès invités sont distincts de la présence, d’une serrure et du désarmement.

<a id="usages-centrale"></a>

### Une vraie machine d’alarme remplace la simple aide active

**Repère `usages-centrale` · Raccordement partiel.**

Spécification validée le 18 octobre ; moteur pur livré ; centrale complète à raccorder.

La centrale différencie désarmée, sortie en cours, armée selon quatre modes, entrée en attente et déclenchée. Une demande acceptée, un armement confirmé, la couverture réelle et une sirène qui sonne sont quatre choses différentes.

Faire passer demandes, observations et minuteries par un propriétaire unique ; calculer step avec état, événement, maintenant, configuration et profils.

Produire des effets typés sans I/O dans le moteur pur ; laisser au futur pilote persistance, sorties et raccordements.

Publier à terme état, mode visé, échéance, bloquants, exclusions et dégradation ; les routes et points de la spécification décrivent cette cible, pas une centrale déjà en service.

**Suite et conséquences.** Remplace conceptuellement l’aide booléenne alarme_active ; la présence du crate pur ne remplace pas le moteur Alarmo opérationnel.

**Limites.**

- Le statut ancien de la page alarme ne mentionne pas encore partout les profils 3/9 ; lire leur doc et le code complémentaire.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/alarme.md:3](<../preuves/code/docs/components/alarme.md.html#L3>) Statut et cible.
- [docs/components/alarme.md:55](<../preuves/code/docs/components/alarme.md.html#L55>) États et points prévus.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm/src/engine.rs:11](<../preuves/code/crates/moli-alarm/src/engine.rs.html#L11>) Fonction pure et effets.
- [crates/moli-api/src/alarm_access.rs:1](<../preuves/code/crates/moli-api/src/alarm_access.rs.html#L1>) Routes encore attribuées au lot 7/9.

<a id="usages-couverture-alarme"></a>

### Armer en sachant exactement ce qui est surveillé

**Repère `usages-couverture-alarme` · Raccordement partiel.**

Couverture et exclusions calculées par le moteur pur ; raccordement capteurs futur.

Chaque capteur a une politique par mode, délai et comportement d’indisponibilité. Inconnu, injoignable et ouvert sont des résultats différents ; une valeur restaurée du cache ne confirme pas que la maison est actuellement sûre.

Interpréter par sémantique de point : contact, mouvement, serrure ou sabotage ; une valeur inattendue ne devient ni ouverte ni fermée.

Lister les bloquants avant armement ; séparer allow_open qui reste surveillé d’une exclusion limitée à la période.

Forcer une exclusion seulement avec code et liste nominative ; attendre une vraie observation après démarrage et traiter une première observation ouverte selon le mode.

**Suite et conséquences.** Renforce la parité Alarmo sur premier état connu et dégradation ; ne confond pas occupation planifiée et couverture réelle.

**Limites.**

- Une ouverture puis fermeture pendant un arrêt ne peut pas être reconstituée sans observation ; cette limite est assumée.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/alarme.md:181](<../preuves/code/docs/components/alarme.md.html#L181>) Politique par capteur.
- [docs/components/alarme.md:206](<../preuves/code/docs/components/alarme.md.html#L206>) Fraîcheur et exclusions.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm/src/coverage.rs:1](<../preuves/code/crates/moli-alarm/src/coverage.rs.html#L1>) Domaine pur de couverture.
- [crates/moli-alarm/src/engine.rs:6](<../preuves/code/crates/moli-alarm/src/engine.rs.html#L6>) Couverture utilisée par le moteur.

<a id="usages-codes-alarme"></a>

### Code d’alarme à chaque désarmement, droits relus vivants

**Repère `usages-codes-alarme` · Raccordement partiel.**

Décision propriétaire validée ; service privé 3/9 présent ; surfaces et pilote encore à raccorder.

Un code de quatre à huit chiffres identifie un profil et ses droits. Le PIN du dashboard ne le remplace jamais pour désarmer, et un automatisme ou un agent ne gagne pas ce pouvoir en passant par un profil.

Garder clé et HMAC au coffre ; ne publier ni code ni empreinte dans points, journal, SSE ou réponses.

Pour une gestion de profil, exiger propriétaire et session humaine ; relire droits, validité de personne et restriction de réservation lors de l’autorisation.

Révoquer les profils avant suppression d’une personne ; cinq refus en dix minutes verrouillent leur source quinze minutes, puis doublent jusqu’à vingt-quatre heures, sans bloquer les autres sources.

**Suite et conséquences.** Le lot 3 complète le moteur pur sans le rendre opérationnel ; la confidentialité du clavier est un prérequis indépendant, déjà décrit comme livré.

**Limites.**

- La critique cite encore l’arrivée qui désarme comme contradiction à corriger dans les vidéos ; la décision Q1/Q3 de la centrale est déjà explicite.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/alarme.md:536](<../preuves/code/docs/components/alarme.md.html#L536>) Décisions Q1–Q4.
- [docs/components/alarme-profils.md:28](<../preuves/code/docs/components/alarme-profils.md.html#L28>) Profils et personne liée.
- [docs/components/alarme-profils.md:59](<../preuves/code/docs/components/alarme-profils.md.html#L59>) Secrets et frontières.
- [docs/superpowers/plans/2026-10-21-alarm-profiles.md:1](<../preuves/code/docs/superpowers/plans/2026-10-21-alarm-profiles.md.html#L1>) Plan sans endpoint ou pilote actif.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm-access/src/authorization.rs:8](<../preuves/code/crates/moli-alarm-access/src/authorization.rs.html#L8>) Politique et validité vivantes.
- [crates/moli-api/src/alarm_access.rs:37](<../preuves/code/crates/moli-api/src/alarm_access.rs.html#L37>) Propriétaire et session PIN établis côté serveur.

<a id="usages-reprise-sirenes"></a>

### Reprise des délais et arrêt borné des sirènes

**Repère `usages-reprise-sirenes` · Raccordement partiel.**

Règles de reprise calculées par le moteur ; ordres réels et persistance du pilote à raccorder.

Les délais d’entrée et de sortie utilisent des échéances absolues afin qu’un redémarrage ne les rallonge pas. Une entrée échue pendant l’arrêt doit mener au déclenchement, tandis que la sirène reste limitée à trois minutes.

Au retour, lire état et échéances ; un capteur en cache reste non confirmé, une échéance d’entrée dépassée ne désarme pas.

Arrêter la sirène à 180 secondes au plus ou à toute sortie de triggered ; conserver distincts commanded, confirmed et unconfirmed.

Prévoir état perdu, sirène hors ligne et ordre d’arrêt non confirmé ; ces contrats de sorties nécessitent encore le pilote et sa qualification.

**Suite et conséquences.** Corrige la recréation d’un délai entier et les sirènes sans borne ; la reprise d’alarme est un contrat spécifique, pas une application uniforme du non-rejeu d’un confort.

**Limites.**

- Un arrêt réel de Moli reste une période non surveillée ; détecter l’arrêt lui-même exige une surveillance extérieure distincte.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/alarme.md:311](<../preuves/code/docs/components/alarme.md.html#L311>) Sirènes et confirmation.
- [docs/components/alarme.md:363](<../preuves/code/docs/components/alarme.md.html#L363>) Reprise par état.
- [docs/components/alarme.md:540](<../preuves/code/docs/components/alarme.md.html#L540>) Plafond de trois minutes décidé.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm/src/restore.rs:43](<../preuves/code/crates/moli-alarm/src/restore.rs.html#L43>) Calcul pur de reprise.
- [crates/moli-alarm/src/engine.rs:40](<../preuves/code/crates/moli-alarm/src/engine.rs.html#L40>) Traitement des jetons de sirène.

<a id="usages-qualification-bascule"></a>

### Qualification et propriétaire unique des sorties

**Repère `usages-qualification-bascule` · Qualification restante.**

Qualification réelle non acquise par la présence du code ; Alarmo reste propriétaire.

La bascule doit passer par une phase d’ombre où Moli décide et journalise sans commander les sorties. Le passage en direct ne commence qu’après validation humaine et arrêt des anciens automatismes, claviers et notifications concurrents.

En shadow, comparer les décisions et états aux observations d’Alarmo sur une période choisie, sans double ordre.

Après le jalon humain H1, éprouver clavier, sirène neutre, arrêt, reprise et retour arrière avec une personne présente et l’état initial rétabli.

Avant live, retirer la propriété des sorties à HA ; surveiller ensuite toute commande étrangère comme un conflit et garder un retour vers shadow.

**Suite et conséquences.** Conserve la spécification validée et les résultats logiciels comme étapes distinctes ; aucune commande physique ni nouvelle campagne n’est lancée dans cette revue.

**Limites.**

- Tests synthétiques, revue, intégration, déploiement et qualification sont cinq états distincts ; aucun raccourci de vocabulaire ne doit annoncer une centrale active.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/alarme.md:416](<../preuves/code/docs/components/alarme.md.html#L416>) Ombre, live et retour arrière.
- [docs/components/alarme.md:529](<../preuves/code/docs/components/alarme.md.html#L529>) Qualification après H1.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-alarm/src/engine.rs:1](<../preuves/code/crates/moli-alarm/src/engine.rs.html#L1>) Le moteur pur laisse les effets à son appelant.

<a id="usages-reservations"></a>

### Le calendrier donne des séjours prévus, jamais une présence

**Repère `usages-reservations` · Documenté comme livré au 24 octobre.**

Lecteur ICS et cycle présents ; fournisseur réel non qualifié.

Le pilote lit un export ICS HTTPS choisi humainement et expose cinq séjours courants ou futurs. Ses états checked_in et checked_out suivent les horaires prévus, sans changer mode, présence, ballon, serrure ou alarme.

Lire l’URL depuis le coffre et refuser calendrier trop grand, règle inconnue ou heure ambiguë ; ne publier ni titre, participant, UID fournisseur ni URL embarquée.

Développer seulement le sous-ensemble de récurrences prévu, avec bornes d’expansion et dates civiles locales ; aucune anticipation arbitraire d’arrivée n’est ajoutée.

Émettre arrival/departure seulement pour une frontière future observée en marche ; démarrage, interruption de plus de deux secondes ou recul d’horloge réconcilient sans rattrapage.

**Suite et conséquences.** Fournit une source spécialisée réutilisable pour futurs modes ; ne devient ni agenda de réunions universel ni preuve d’arrivée réelle.

**Limites.**

- Une réservation active peut être visible sans occurrence d’arrivée ; les fixtures n’établissent aucune compatibilité d’un fournisseur réel.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/reservations.md:3](<../preuves/code/docs/components/reservations.md.html#L3>) Source humaine et confidentialité.
- [docs/components/reservations.md:9](<../preuves/code/docs/components/reservations.md.html#L9>) Cycle et absence de rejeu.
- [docs/superpowers/specs/2026-10-20-reservations-ics-design.md:1](<../preuves/code/docs/superpowers/specs/2026-10-20-reservations-ics-design.md.html#L1>) Spécification.
- [docs/superpowers/plans/2026-10-20-reservations-ics.md:1](<../preuves/code/docs/superpowers/plans/2026-10-20-reservations-ics.md.html#L1>) Plan et corrections historiques.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-reservations/src/timeline.rs:29](<../preuves/code/crates/moli-reservations/src/timeline.rs.html#L29>) Frontières live-only et interruption >2000 ms.

<a id="usages-acces-vivant"></a>

### L’accès invité ferme à l’expiration jusqu’au transport

**Repère `usages-acces-vivant` · Documenté comme livré au 24 octobre.**

Fenêtres de réservation et contrôle vivant présents ; coordination serrure explicitement facultative.

La réservation restreint un invité déjà créé par une personne ; elle n’ajoute ni compte ni pièce autorisée. L’accès dépend d’un instantané frais et d’une fenêtre début inclus, fin exclue, même si une session était ouverte auparavant.

Associer humainement une référence opaque de séjour ; intersecter la fenêtre avec expiration du compte et pièces autorisées.

Fermer sur annulation connue, erreur, pilote arrêté ou péremption, avec contrôle mural et monotone ; conserver une liaison indisponible au lieu de supprimer silencieusement sa restriction.

Relire les droits à chaque requête et donnée SSE, puis jusqu’au premier envoi de l’ordre, y compris groupe et continuation composée ; une émission déjà engagée garde son suivi au journal.

**Suite et conséquences.** Le permis vivant corrige la fenêtre entre admission et transport ; toute coordination avec serrure reste un automatisme explicitement validé, jamais une propriété du lecteur ICS.

**Limites.**

- La modification distante reste inconnue jusqu’à la prochaine lecture ; le système ne promet pas une révocation antérieure à ce qu’il a observé.

**Fondements documentaires** (repères transmis par la revue, à lire avec leur date)

- [docs/components/reservations.md:28](<../preuves/code/docs/components/reservations.md.html#L28>) Liaison humaine.
- [docs/components/reservations.md:56](<../preuves/code/docs/components/reservations.md.html#L56>) Accès et permis vivant.
- [docs/components/reservations.md:77](<../preuves/code/docs/components/reservations.md.html#L77>) Serrure facultative.

**Repères de code** (repères transmis par la revue, à lire avec leur date)

- [crates/moli-runtime/src/reservations.rs:87](<../preuves/code/crates/moli-runtime/src/reservations.rs.html#L87>) Contrôle double horloge et fenêtre.
- [crates/moli-alarm-access/src/authorization.rs:23](<../preuves/code/crates/moli-alarm-access/src/authorization.rs.html#L23>) Validité invitée aussi relue pour un profil d’alarme.
