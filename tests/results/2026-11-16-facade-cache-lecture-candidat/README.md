# #147 — candidat privé : cache après retrait de lecture

**Candidat préparé, non intégré.** Le seul changement produit ajoute
`p.access.read` à la compatibilité du cache après application d’un inventaire.
La garde Hub, le filtre existant de publish_event, les mappings, l’état officiel,
l’historique et les politiques de commandes ne sont pas modifiés. Aucune borne,
capacité, échéance ou quantum n’est changé. Les trois allègements #174 et le
courtier #176 ne font pas partie de ce lot.

La qualification initiale et ses rouges restent inchangés dans
[le dossier précédent](../2026-11-16-facade-retrait-lecture/README.md).
Les régressions présentes sont nouvelles : elles exigent zéro préparation/remise
interdite et aucune réparation automatique induite par ce rejeu supprimé.
L’ancienne attente de diagnostic repair+1 n’a pas été transformée en succès.

## Patch et base

- [Patch produit](product.patch) : une condition dans legacy/source.rs.
- [Régressions](regressions.patch) : module de tests, déclaration et deux helpers
  cfg(test) pour la garde exacte et le traitement du vrai Resync reçu.
- [Candidat complet](candidate.patch) : quatre chemins au total, un seul chemin
  produit modifié hors cfg(test). Aucun correctif de transport caché.
- [Base](base.json) : archive exacte du candidat #147 non commité sur HEAD
  bb5c2df, SHA de l’archive et du source initial. Ce n’est pas HEAD seul.
- [Sources effectives](final-sources.json) : SHA avant/rouge/vert. Les tests,
  helpers et Cargo.lock sont **identiques par SHA entre rouge final et vert**.

Le candidat complet a été réappliqué sans fuzz sur les quatre fichiers de base
dans une autre copie privée : les octets obtenus correspondent aux SHA verts.
Patch produit : `c868574f938af02d2d3181954f71a0b0dc31a0362be7de25e66f68054b922ba2`.
Source produit vert : `7b110a247bfaf1527374c742308aed8ed99bb079e2458a6904f006aea1457345`.
Tests finaux : `b6b29b0801fffc62c5ac71d7051a765a4ff0a7a4b0c865ded271cf4090a35c82`.

## Règle de retour de lecture

Après retrait effectivement installé de read, l’échantillon devient incompatible
avec le **cache de Source** et n’est plus candidat au rejeu. Le Hub conserve son
ancien Sample et sa Stamp selon son comportement existant ; ce patch ne les
purge ni ne les réécrit. Le voisin lisible continue de rejouer exactement sa
valeur, source_ms et contact.

Quand read revient à true pour le même appareil resté présent :

- Sans nouvelle mesure : aucune Observe du point n’est recréée par Source ;
  le Sample complet et la Stamp conservés dans le Hub restent inchangés.
- Avec une nouvelle mesure : la valeur, source_ms et contact de sa présentation
  native doivent se retrouver dans la trame vive et le Hub. Le contact progresse,
  sans exiger que deux appels aient des millisecondes distinctes. Un Resync
  suivant reprend ces mêmes données avec cached=true, sans rajeunir les contacts.

La disparition complète puis réapparition d’un appareil est différente : le
chemin existant peut restaurer une valeur depuis le cache du Hub. Le test vérifie
alors source_ms=Sample.ts, un nouveau numéro de contact, cached=true et le même
mapping. Cela ne devient pas une mesure vive. Le retrait d’un point d’un appareil
resté présent suit aussi son comportement existant et supprime son état courant.
Aucune nouvelle sémantique publique n’est introduite pour ces cas.

Les transitions intermédiaires regroupées avant un seul flush ne sont pas une
nouvelle promesse : le catalogue final appliqué reste la référence. Les cas
exercés ici installent effectivement le retrait et le retour successifs.

## Régressions exercées

Six tests comportent 21 scénarios : les sept lignes ci-dessous passent dans
Merged, Grouped et Isolated.

| Scénario | Preuve principale |
| --- | --- |
| Lecture maintenue | Rejeu admissible, source_ms/contact conservés, nouvelle mesure recoupée avec Presented, vrai Resync terminé |
| Retrait puis retour de lecture | Zéro Observe interdite ; voisin inchangé ; Sample+Stamp Hub conservés ; retour sans mesure puis vraie mesure indépendante |
| Ancien état en attente, cache du point initialement vide | Event non pulse présenté avant Upsert read=false ; garde actuel le filtre ; retour read=true et Resync ne le ressuscitent pas |
| Cache vide, puis disponibilité seule | Synced vide first=1,last=0 accepté ; disponibilité seule remplit ensuite sa propre plage sans inventer de valeur |
| Type changé puis point retiré | Aucun cache sous le type nouveau ; état du point absent supprimé selon l’existant ; changement et retour de clé sans transfert de valeur |
| Unité changée puis point retiré | Même contrôle de compatibilité, changement/retour de clé sans réutilisation du cache |
| Appareil retiré puis réapparu avec clé native hors grammaire | Mapping décodé en lecture avant réapparition, sans le recréer ; restauration existante vérifiée |

Dans tous les rejeux : absence d’occurrence et d’ordre ; les occurrences initiales
restent des occurrences initiales. Les snapshots de santé comparent contacts et
instants de dispositif dans la même génération, avant/après le vrai Resync dont
ils portent l’identifiant. last_seen du module n’est pas confondu avec l’âge du
dernier contact d’appareil.

L’événement ancien est un témoin de l’existant : publish_event vérifie déjà le
read **courant**, le type et l’unité avant cache et trame. Ce scénario passe dès
la base rouge ; aucune seconde logique de filtrage n’a été ajoutée.

## Transports et placement

Le Rig existant de facade_repair_tests est conservé. Source.flush, publication
et Actor.packet sont réels ; un helper cfg(test) traite le Resync effectivement
reçu comme le ferait la branche différée, avec même génération et échéance.
L’ID n’est pas fabriqué et aucun Synced n’est ajouté hors demande réelle.

- Merged : deux liens locaux vers le MqttBus.
- Grouped et Isolated : deux vrais liens MQTT TCP authentifiés en boucle locale,
  courtier servi sur son thread dédié ; lecteur natif actif et lien Hub pompé
  pendant l’attente pour faire avancer les publications TCP.

Ces deux derniers modes utilisent le même placement natif de ce Rig. Cela ne
prouve ni des processus Master/Core séparés, ni un hôte natif isolé, ni la
passerelle WebSocket, ni le démarrage d’une maison entière. Aucun appareil,
compte ou Home Assistant réel. Les publications attendent leur remise locale
et les mêmes octets au lien Hub ; QoS0 n’est pas présenté comme un reçu universel.

## Cycle rouge/vert final

Même commande ciblée sur le même arbre privé et son cache dédié, base puis
condition ajoutée ; aucun cache d’un autre auteur n’est touché :

```sh
export CARGO_TARGET_DIR=/target/private-read-cache-fix-v1
cargo test --locked --offline --manifest-path /evidence/read-cache-fix-v1/sut/Cargo.toml -p moli-runtime --lib cache_read_guard_ -- --nocapture --test-threads=1
```

- Rouge final `read-cache-fix-v1-final-red-20261116-1794854777441988000` :
  code101, 5 tests verts / 1 rouge réel, sur Observe illisible préparée.
- Vert final `read-cache-fix-v1-final-green-20261116-1794854897462857000` :
  code0, formatage, Clippy strict tous targets runtime, 6 tests ciblés et
  271 tests de bibliothèque verts. Ce sont 277 exécutions avec recouvrement,
  pas 277 tests distincts. Les 21 scénarios ciblés sont collectés.

Le check.sh complet final sur target neuf reste à faire au gel final #147 ; il
n’est pas remplacé par ces contrôles et n’est pas répété sur chaque intermédiaire.
[Reçus](vert-recu.json) et traces brèves restent séparés des logs complets privés.
[Historique des intermédiaires](intermediaires.json) conserve compilation E0505
pendant la préparation d’un test, puis un lint collapsible_if du test : ce ne
sont pas des rouges sémantiques. Le rouge final ci-dessus est exécuté après leur
correction, avec les mêmes octets de tests que le vert final.

## Réserve explicite : fermeture TCP

Des essais intermédiaires ont imprimé `MOLI_V7_PEER_FAILURE` avec reason
`peer_error`. Dans le vert intermédiaire, la [trace](reserve-fermeture-tcp.log)
le situe après CACHE_READ_CLOSE_BEGIN du cas queued/Isolated, après les
assertions métier et avant le retour de collecte Ok. Le rouge initial en avait
aussi un sur le chemin queued, qui ne dépend pas du nouveau filtre cache.

Les attentes de données et de fermeture du Rig reviennent Ok. Le run final ne
porte pas ce signal, mais cela **ne prouve pas sa disparition** : sa cause
précise et la conformité complète de ce chemin de fermeture restent une réserve
avant intégration. Aucun message n’a été masqué, délai augmenté ou attendu
assoupli pour obtenir le vert. Aucun patch de courtier n’est inclus.

## Remise

Gel privé `freeze-read-cache-fix-v1-20261116/manifest.json`, SHA-256
`d41bbf71b2e773375a2742fe3c4dad934863ada330fc255c19ff6d576183a461`.
Entrées, sources effectives rouges/vertes, patches, logs et reçus sont figés.
La base complète et son SHA sont indiqués par base.json ; l’entrée rouge
complète et les overlays permettent aussi de rejouer les sources de test.

Candidat remis pour relecture indépendante avant toute application. Aucun
fichier de production/configuration partagé, ancien rouge, gel, commit,
push, stash, pull ou fetch n’a été modifié/exécuté. Ni #147 ni #174 n’est clos.
