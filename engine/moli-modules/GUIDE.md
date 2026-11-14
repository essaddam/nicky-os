# Écrire un module V7

Le kit public est `moli-modules`, utilisable sans sa feature `fixtures`.
Il ne dépend pas du runtime et n'ouvre aucun compte fournisseur.
`fixtures/ariston.rs` et `fixtures/synthetic.rs` sont deux clients de cette API.
Le contrat de transport est [D-V3-19](../../docs/v3/decisions/contrat-mqtt-v7-v1.md).
Ce guide décrit le kit synthétique ; aucun pilote réel n'est porté ou qualifié.

## Déclarer et construire

Implémenter `Adapter: Send + Sync` :

- `take_description` remet les `Device` de cette instance ;
- `observe` rend un futur de relevés typés, sans écrire au Hub ;
- `execute` traite un `Command` et rend l'`Issue` qu'il peut prouver ;
- `enum_label` fournit, si nécessaire, les libellés des sélections natives.

Le type n'est pas une variante du moteur. Le point de composition de l'application
l'enregistre, puis le même registre est compilé dans le core et dans l'hôte :

```rust,ignore
let mut registry = moli_modules::Registry::default();
registry.register("vendor", |spec, services| {
    Ok(Box::new(Vendor::new(&spec.id, services.clone())?))
})?;
let module = registry.create(spec, generation, scoped_services)?;
moli_modules::host::run(link, vec![module], stop).await?;
```

Choisir `merged`, `grouped` ou `isolated` dans le plan change l'hébergement,
pas l'adaptateur. L'exécutable doit contenir son enregistrement : le registre
ouvert n'est pas un chargeur de bibliothèques dynamiques. Un type inconnu ou
un double propriétaire de `(kind, source_ref)` est refusé.

Les identités d'appareil sont stables et préfixées par l'instance. Les clés de
point suivent `[A-Za-z0-9_.-]{1,64}`, sans point initial, final ou doublé.
Utiliser une correspondance injective pour les clés natives hors grammaire.
Les points de codes privés sont refusés. Une description complète, catalogues
compris, tient dans 64 Kio : au plus 1 024 appareils et 16 384 points, sans
allocation non bornée. Les morceaux MQTT contiennent `b64`, au plus 2 048 octets
bruts par morceau et 4 096 octets pour la trame entière.

## Émettre une fois et rendre une issue

Le Hub a déjà validé le point et la garde. Le module conserve l'échéance
monotone `command.deadline` et vérifie `command.wanted()` après chaque attente.
Pour un transport natif, appeler `command.begin_send()` juste avant la première
écriture, sans autre attente entre ce contrôle et la remise au transport. Il ne réussit qu'une fois.
Un faux résultat empêche tout envoi. Le kit conserve aussi une limite privée :
modifier les champs de diagnostic du `Command` ne prolonge jamais son permis. Une file est bornée et un seul ordre est
en vol par instance ; les autres sont refusés immédiatement dans ce socle.

Après émission, continuer l'acquisition bornée de la réponse, même si l'appelant
s'en va ou si le délai de réponse expire. La tâche reste possédée jusqu'à sa
récolte réelle ; une échéance ne vaut pas collecte. Ne jamais rejouer. Une erreur avant émission vaut `NotSent` ; après
émission, elle vaut `Uncertain`. Une issue positive sans passage par la frontière
d'émission est ramenée à `NotSent`. Une issue prétendant « rien envoyé » après
cette frontière devient `Uncertain`.

Une révocation de session qui annule un ordre avant émission vaut `NotSent`
(V7 §5.6 : « appelant parti »), y compris si `cancel` arrive avant `command`.
`Refused` décrit un refus de la garde ou d'une validation, pas cet abandon.

| Issue du module | Statut de l'observateur | `sent` | État confirmé |
| --- | --- | --- | --- |
| `Confirmed` | `confirme` | true | true |
| `Executed` | `execute` | true | false |
| `Accepted` | `accepte` | true | false |
| `Sent` | `envoye` | true | false |
| `Uncertain` | `incertain` | null | false |
| `NotSent` | `non_envoye` | false | false |
| `Failed` | `echec` | true | false |
| `Refused` | `refuse` | false | false |
| `Held` | `retenue` | false | false |
| `Simulation` (fixture) | `non_envoye` | false | false |

Une réponse humaine à l'échéance ne détruit pas le suivi : le Hub garde le crédit
et la corrélation jusqu'au résultat ou au retrait effectif du transport. Les issues
acquises tardivement sont disponibles par `Hub::module_completions()` (128 reçus
au plus) et dans le journal ordinaire, sans nouvelle émission ni changement d'état.

Une issue inconnue est traitée comme `Uncertain`. La publication d'un `cmd/`
sans issue acquise ne peut jamais devenir `sent:false`. L'issue seule ne change
aucune valeur présente : le module republie ses lectures par `observe`.

## Services privés

L'adaptateur reçoit `Services`, une capacité limitée à son instance. Elle donne
`Secret`, `StoreSecret`, `ForgetSecret`, `Http`, `Waiting { code }` et `Ready`.
Les écritures du coffre sont acquittées après sauvegarde ; ranger un jeton
à usage unique avant de l'utiliser. Les réponses et requêtes privées ont un
`Debug` expurgé. Un code d'attente est stable ; le texte affiché appartient aux
catalogues de traduction de l'intégration, jamais à un message fournisseur brut.

L'application crée un seul `ServicePool` avec son `ServiceWorker`, garde la
possession du worker et le récolte à l'arrêt. Chaque module reçoit seulement sa
capacité `Services::local(module, pool.clone())`. Le même pool dessert la socket.
En mode fusionné, le fournisseur appelle le Hub en mémoire. En processus séparé,
le même contrat passe par une socket TCP de boucle locale authentifiée, distincte
du courtier. Le bootstrap stdin donne à l'hôte ses seules capacités, jamais la
clé maître. Au plus 64 opérations sont admises, avec le même crédit en local et sur socket.
Un délai de réponse de cinq secondes ou un appelant disparu ne détruit pas une
opération admise : son crédit reste pris jusqu'à sa récolte réelle. L'arrêt ferme
l'admission puis récolte ce travail, coffre compris. La socket borne séparément
ses 128 enveloppes de connexion, à cinq secondes et 64 Kio. Aucune nouvelle
tentative automatique n'a lieu.

`Http` réalise une seule requête, sans redirection ni rejeu, avec un délai de
1 à 4 000 ms et une échéance absolue `expires_ms`, corps entrant de 16 Kio et réponse de 32 Kio au plus. L'erreur indique
seulement si la remise à HTTP a pu commencer. Pour un ordre HTTP, utiliser `command.http(services, request).await`, sans appeler
`begin_send` auparavant : le kit lie l'appel à la capacité vivante du Hub, vérifie
l'origine du module, interdit un second appel et recontrôle le permis après les
attentes TCP/TLS/HTTP, au point de remise. Retrait, révocation et arrêt restent donc
effectifs pendant la connexion. L'échéance d'origine n'est jamais renouvelée.
Les requêtes techniques utilisent `Services::call` avec `command: None` ; elles ne
constituent pas une voie d'émission d'ordre physique. Les flux,
images volumineuses et passerelles HTTP partagées ne passent pas par ce service.

## Faire évoluer l'inventaire

`description_update` rend, quand elle change, une description complète dans les
types natifs du module. Le contexte prépare `replace` puis tous les morceaux
`describe` de la nouvelle génération. Le polling est concurrent et borné à une
seconde par module ; le seul acteur d'émission attribue les séquences, afin
qu'aucun relevé ne s'intercale dans une description ou une resynchronisation.
Un relevé commencé avant une resynchronisation reçoit sa séquence après le lot
`synced` ; une occurrence fraîche de ce relevé n'est pas jetée.

Le Hub prépare le candidat au plus deux secondes, valide toute la description,
puis installe le modèle sous un seul verrou. Le catalogue avance par module,
la génération change et les anciens permis non émis restent invalides. Au plus
128 renouvellements sont admis dans une vie du Hub ; aucun compteur ne déborde.
Une occurrence intercalée fait échouer la transition et produit un signal
`health.discontinuity` sur `sys/$hub`.

L'appareil absent de la nouvelle description garde son dernier état, ses
étiquettes et son histoire, mais ne reçoit plus de commande de cette source.
Il peut revenir sous son identité stable ; cela ne constitue pas un retrait
humain ou une succession d'équipement. Les bornes d'inventaire s'appliquent
aussi aux appareils absents conservés. Voir le § 6.4 amendé de D-V3-19 pour
les échecs, les délais, les trames anciennes et la jonction avec l'état servi.

## Relevés et occurrences

Un point `Kind::Button` (ou une expiration de minuteur) est une occurrence.
Chaque relevé correspondant produit `occur`, puis `evt/` ; deux valeurs identiques
restent deux événements. Le Hub les transmet à sa sortie `Event::Occurrence`.
Elles ne deviennent ni une valeur présente ni un élément de l'état servi.

Le compteur `sequence` est commun à `observe` et `occur`. `seen` en témoigne sans
le consommer. Sur `resync`, `resynchronize` renvoie une réponse contiguë, avec
les descriptions si demandées, les seules valeurs lisibles puis `synced` ; il
ne reconstitue jamais les occurrences passées.

## Vérifier son module

Tester avec un transport simulé : refus, annulation avant émission, perte avant
et après émission, réponse conservée après annulation, absence de rejeu, échéance
absolue et bornes. Vérifier que les lectures seules changent le présent. Exécuter
le même module dans les trois topologies, puis `sh scripts/check.sh` dans l'image
de développement. Ces tests ne qualifient aucun appareil physique.


## Déclarer la santé

`Adapter::health()` fournit un `health::Health` : `heartbeat_ms` pour la vie
hôte et `devices[id] = Cadence { period_ms, missed_reports }` pour les appareils.
Le kit publie les replis explicites : hôte 10 s, appareil 60 s et deux pertes
admises. Le délai est période × (pertes + 1). La période hôte est bornée à
1–30 s ; celle d'un appareil à 1 ms–7 jours, avec 0–100 pertes. Une période
appareil `None` signifie explicitement événementiel ou veille, sans échéance
de silence. La première lecture reste nécessaire pour établir la disponibilité.

Une `Observation` doit attester une nouvelle lecture de l'appareil, même si la
valeur n'a pas changé. Pour une API qui ressert des mesures en cache, renseigner
`Observation::revision` avec la valeur, dans la même lecture : une réponse inchangée conserve la même révision.
Le kit conserve alors la preuve `contact` du relevé précédent. Ne jamais faire
progresser la révision du seul fait du poll ou de la publication MQTT. Sans
révision, chaque observation rendue est une attestation de contact nouveau.

`ModuleContext::seen()` prouve uniquement la vie de l'hôte. Après un vrai contact
sans valeur nouvelle, `confirm_points(&[point])` construit un `seen.points`
(16 points lisibles au plus), sans consommer de `sequence`. Les réponses de
resynchronisation conservent les preuves et les dates originales du cache et
portent `cached:true`. Une lecture nouvelle porte `cached:false` ; le Hub peut
ainsi conserver son contact même pendant une réparation, sans prendre un cache
pour une lecture physique.
Les contacts sont monotones dans la génération ; les dates sources ne règlent
jamais les échéances de disponibilité du Hub. Une génération nouvelle repart
avec ses propres preuves. Le détail des charges figure au §7.1 de D-V3-19.


## Admission MQTT et perte locale

`ModuleLink::admit` et `LinkPublisher::admit` renvoient `Publication` :
`Admitted` signifie seulement que l'enveloppe est admise ; `Refused` signifie
qu'aucun élément n'a été admis ; `Closed` signale une liaison terminale.
Cette admission reste synchrone. Ne pas analyser le texte d'un `ClientError`
pour décider si une enveloppe est entrée dans le transport.

L'hôte présente chaque résultat `res/` une fois, pour une exécution comme pour
un refus métier. Si sa publication est refusée, il continue sans la réémettre :
le Hub ne doit fabriquer ni succès ni « non envoyé » à partir d'un résultat
qu'il n'a pas reçu. Une liaison fermée suit l'arrêt et la collecte existants.
L'émission des trames `in/` conserve son attente déjà bornée ; les commandes
restent à émission unique. Voir D-V3-19 §5 et §8 pour les pertes officielles,
les méta-données et l'échec local d'une tentative de snapshot.
