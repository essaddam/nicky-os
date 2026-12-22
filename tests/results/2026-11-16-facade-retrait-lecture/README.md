# #147 — retrait de lecture : un rejeu interdit préparé puis refusé

Qualification synthétique demandée par affectation interne, sans correctif.
**Le défaut est reproduit avant et après les trois allègements privés** : le
catalogue `read=false` est installé et exporté avant le rejeu ; la façade
prépare encore une Observe cachée et la remet au courtier. Le Hub la refuse,
ne consomme pas sa séquence et demande une resynchronisation. Le contrôle
avec `read=true` passe. Aucune réadmission métier interdite n’est observée.

La portée de « avant » est le candidat #147 non commité avec ses helpers
cfg(test), avant Arc<Device>/clés partagées/emprunt du replay. Ce n’est pas
HEAD `bb5c2df` seul, qui ne contient pas la façade. Le test et le code d’ingestion
Hub sont identiques entre les deux variantes. Le courtier conserve sa réserve
initiale ; le patch de #176 n’est appliqué à aucune variante.

## Montage et propriété rouge

Le Rig existant de `mqtt/facade_repair_tests.rs` est réutilisé : vrai MqttBus,
deux liens locaux, DriverCtx synthétique, Source pilotée par
`frames_for_contract_test` et vrai `Actor::packet`. Aucun pilote réel, compte,
Home Assistant ou appareil physique. L’acteur est pompé manuellement ; ce
banc local ne qualifie pas le serveur complet ni les deux topologies distantes.

Un appareil fictif `one:device`, point Binary `on`, même clé/type/unité/valeur.
La première Observe est réellement admise et mise en cache. Dans les deux cas,
un même changement de nom synthétique impose le catalogue 2 ; seul le cas
révoqué retire aussi `access.read`. Il n’y a aucune nouvelle mesure native.

Avant le rejeu, le test vérifie : nouvelle génération, catalogue 2 installé
chez Owner et dans le modèle Hub, type/unité/clé inchangés, absence de candidat,
métadonnées effectivement admises et garde exacte native Ready. Ce ne sont pas
de simples Upsert préparés. Le renouvellement normal ne demande pas Synced ;
aucun Synced artificiel n’est ajouté.

L’invariant conservé est **zéro Observe cached préparée et zéro remise pour
un point devenu non lisible**. L’assertion zéro préparation échoue réellement
avec `left: 1, right: 0`. La trace établit aussi une remise, contraire à zéro
export ; sa seconde assertion n’est pas atteinte après le premier panic.
Les faits de refus Hub sont vérifiés avant cet invariant, puis les liens,
lecteur et courtier sont collectés avant l’assertion finale. Ce fragment est
un diagnostic du défaut courant, pas un futur test de régression à reprendre
sans adapter ses vérifications de faits : après correction, aucune réparation
ne devrait être attendue pour un replay qui n’a pas été produit.

## Résultats exécutés

| Variante | Lecture maintenue | Lecture retirée |
| --- | --- | --- |
| Avant les trois allègements | contrôle vert | rouge réel, invariant zéro préparation |
| Après les trois allègements | contrôle vert | même rouge réel |

Chaque commande termine **101 : 1 test passé, 1 test en échec**. Les deux runs
se font séquentiellement sur le même arbre privé, restauré entre variantes,
et son cache dédié ; aucun cache d’un autre auteur n’est touché. Configuration
de contrôle : image `moli150-dev:icu-full`, toolchain musl aarch64, deux CPU,
6 Gio, hors réseau ; paquets verrouillés et Cargo offline.

```sh
export CARGO_TARGET_DIR=/target/private-read-revocation-v1
cargo test --locked --offline --manifest-path /evidence/read-revocation-v1/sut/Cargo.toml -p moli-runtime --lib private_read_revocation_ -- --nocapture --test-threads=1
```

Reçus :

- Avant : `read-revocation-v1-before-20261116-1794851053043551000`, code 101,
  21,48 s, un contrôle passé et un rouge.
- Après : `read-revocation-v1-after-20261116-1794850812516018000`, code 101,
  130,19 s, un contrôle passé et un rouge ; inclut la première compilation.

Les extraits de reçus publics retirent seulement les chemins du poste et portent
le SHA du reçu original privé ; les originaux et logs complets restent figés.
Le fragment [diagnostic.rs](diagnostic.rs) est exact et commun aux deux runs ;
il n’est ni un nouveau test câblé dans le workspace ni un fichier autonome.

## Préparation, remise et Hub : faits distincts

Dans les **deux variantes**, les traces donnent :

| Après installation du catalogue 2 | `read=true` | `read=false` |
| --- | ---: | ---: |
| `metadata_ready` / garde native Ready | vrai / vrai | vrai / vrai |
| Observe cached préparée, séquence 1 | 1 | 1 |
| Publication locale admise | 1 | 1 |
| Mêmes octets reçus sur le lien du Hub | 1 | 1 |
| Séquence Owner avant → après | 0 → 1 | 0 → 0 |
| Tentatives de réparation avant → après | 0 → 0 | 0 → 1 |
| Traces Business sous la nouvelle génération | 1 | 0 |
| Source terminale | faux | faux |
| Pertes de capture | 0 | 0 |

Le journal privé de la branche d’ingestion donne pour le cas révoqué :
`observation/occurrence kind mismatch`, à la garde incluant `spec.access.read`.
La clé, le type, la génération, le catalogue et la séquence attendue ont été
vérifiés avant remise ; le rejet n’est pas attribué à un trou ou à un vieux
catalogue. Le Hub demande une réparation, sans déclarer terminal dans ce cas.

La remise est celle du helper au vrai Publisher : `Publication::Admitted`
n’est pas un reçu de livraison. Le test attend séparément les octets sur le
lien du Hub. Il ne fabrique pas de `ProbeEvent::Submitted` de l’acteur façade,
puisque cet acteur n’est pas exécuté par ce Rig. Préparation et Business sont
recoupés par les hooks existants ; l’erreur est seulement tracée dans la copie
privée, sans modifier sa branche de traitement. La réception de la demande
Resync par un pilote n’est pas l’objet de ce diagnostic.

## Provenance

- `legacy/source.rs` effectif avant : SHA `6ae48c0994ae2c51e96e289ee67c97c07daeaf2ca3fad1f3052f0d4afe0d9b75`.
- `legacy/source.rs` effectif après : SHA `967542079247566b2ef112fd71d582fecf636c791e0688b98f0726b0f574cbfc`.
- Fragment de diagnostic commun : SHA `94ce0a87d72a2baa9722a92722329d5ade51cbcf5e42c8e62cf9087f21e0926b`.
- [Manifestes avant](before-manifest.json) et [après](after-manifest.json) : sept
  fichiers effectifs, dont ingestion, instrumentation, tests et vendor.
- Gel privé complet `freeze-read-revocation-v1-20261116/manifest.json` : SHA
  `bb9b79f7ea60e52c1b2af40501c2dd3f484516286cb6b3b064c753f7b5111440`.

Le test est identique par SHA, l’ingestion Hub et le vendor aussi. Les trois
représentations privées ne sont donc pas nécessaires à la reproduction ; le
chemin est déjà présent dans le candidat de façade antérieur.

## Proposition minimale à relire, non appliquée

Inclure la lisibilité du point dans la compatibilité du cache lors d’un
changement d’inventaire, au même titre que clé/type/unité, pour qu’un point
non lisible ne fournisse plus de replay sous le catalogue installé. Conserver
les garde-fous du Hub ; ne pas rendre la valeur admissible en modifiant le
catalogue, l’attendu ou le contrat. Aucun nettoyage du mapping historique,
changement de capacité/délai/quantum, ordre rejoué ou correction n’est appliqué.

Avant de limiter le correctif à cette condition, qualifier aussi le cas
statique d’un événement ancien encore en attente : sa consommation après le
catalogue nouveau ne doit pas réintroduire une valeur non lisible dans le cache.
Si ce bord est confirmé, la même compatibilité doit être vérifiée à la
consommation de l’événement. Ce risque supplémentaire n’est **pas** déclaré
reproduit par le présent montage, qui n’ajoute aucune mesure après l’Upsert.

Régressions requises pour relecture : lecture conservée et retrait de lecture ;
événement ancien en attente au changement de catalogue ; changement
clé/type/unité et retrait/réapparition ; retour de lecture avec règle de cache
explicite ; source_ms/contact sans rajeunissement pour les replays admissibles ;
absence d’occurrence/ordre rejoué et de réparation causée par un point interdit
supprimé du replay. L’extension aux transports reste à vérifier avant intégration.

Cette qualification ne clôture ni #147 ni #174 et n’autorise aucune intégration
ou modification du contrat public.
