# Proposition d’extension de compatibilité MQTT — #147

Statut : proposition acceptée par le propriétaire le 14 novembre 2026, sous les
garde-fous intégrés au § 7.9 et à l’amendement daté du § 9 du contrat. Aucun nouveau sujet ni famille ; QoS 0, aucun retenu.

## Écarts proposés

1. `observe.pulse: bool` optionnel, faux par défaut. Il conserve la diffusion forcée
   de `DriverCtx::pulse_state` sans rejouer une occurrence dans une resynchronisation.
2. `in/<module>` accepte `availability` avec `v`, `module`, `generation`, `catalogue`,
   `sequence`, `device`, `online`, `contact`, `cached`. Il porte l’indisponibilité
   explicite d’un seul appareil, même pour une cadence événementielle.
3. L’export des occurrences détenues par le Hub ajoute un champ ouvert `occurrence`
   sur `evt/`, contenant l’identité et la position déjà attribuées par le Hub.
4. Les qualités de provenance `observed`, `cached`, `computed` distinguent ces sources
   des fixtures `simulated`. Une valeur nulle reste inconnue.
5. Sur une transition douce, l’instant monotone de contact d’un appareil inchangé
   est conservé et les compteurs de preuve sont renouvelés avec la génération.

Le suivi d’issue et la limite privée de `CommandResponse` restent internes au
processus ; `cmd/` et `res/<module>` conservent leurs charges de #146. Le compteur de
points du premier candidat a été retiré au profit d’un attendu exact indépendant.

## Motifs

`seen` ne porte que des contacts positifs. Sans primitive négative, la façade ne
peut conserver `set_availability(false)` pour un seul appareil événementiel sans
changer son rythme déclaré ou retirer son inventaire. `pulse_state` historique
conserve également des pulsations de points ordinaires en plus des occurrences
strictement typées. Ces cas ne doivent être ni perdus ni reconstruits depuis le cache.

## Solution v1 si un point est refusé

1. **Pulsation** : publier un `observe` ordinaire pour un point d’état et réserver
   `occur` aux points déclarés comme occurrences. Une répétition identique de
   `pulse_state` ne déclencherait plus les consommateurs historiques ; la publier
   comme `occur` exigerait de changer l’inventaire et la sémantique du point.
2. **Indisponibilité explicite** : cesser d’envoyer `seen` pour l’appareil et
   attendre sa cadence déclarée. Un appareil événementiel resterait considéré
   joignable alors que le pilote le sait hors ligne. Envoyer `lost` retirerait
   tous les appareils de cette source et révoquerait leurs ordres, même s’ils
   restent disponibles. Retirer l’appareil du catalogue supprimerait sa dernière
   valeur servie et confondrait indisponibilité et désinstallation.
3. **Identité d’occurrence** : conserver uniquement les identités MQTT déjà
   prescrites sur `evt/`. Le consommateur historique et le consommateur MQTT ne
   pourraient pas reconnaître la même occurrence par son identifiant Hub ; les
   journaux de causalité auraient deux références à rapprocher.
4. **Provenance** : employer exclusivement la qualité déjà prescrite par v1 et
   porter la provenance dans le cache interne. Un consommateur MQTT ne pourrait
   pas distinguer une observation réelle, une restauration et un calcul ; le
   cache ne serait toujours pas traité comme un contact de santé.
5. **Transition douce** : remettre à zéro le dernier contact monotone avec les
   compteurs de preuve, puis attendre un nouveau contact réel. Un changement
   d’inventaire rendrait momentanément inconnue la santé d’un appareil inchangé ;
   la valeur restaurée ne pourrait pas justifier à elle seule sa disponibilité.

## Texte proposé dans le contrat, paragraphe par paragraphe

### 7.9 Extension de compatibilité de la façade #147

Les pilotes historiques utilisent une seule admission `in/` par la façade. Le
champ optionnel `pulse` de `observe`, faux par défaut, conserve la diffusion
forcée d’un état historique. Une répétition en cache ne crée pas de pulsation.
Une occurrence typée reste portée par `occur` et ne rejoint jamais l’état servi.

La trame `availability` de `in/<module>` porte `device`, `online`, `contact`,
`cached`, `sequence` et les identités `v`, `module`, `generation`, `catalogue`.
Elle partage le compteur des observations et occurrences. Elle permet au pilote
de signaler explicitement une indisponibilité sans perdre la dernière valeur.
Seul un contact attesté peut renouveler l’âge de l’appareil ; un battement vide
prouve la vie de l’hôte. La retransmission conserve sa preuve et marque `cached`.

Une relève de catalogue contiguë conserve l’instant monotone du dernier contact
des appareils inchangés. Les compteurs de preuve sont propres à la nouvelle
génération ; leurs valeurs seules ne renouvellent pas cet instant. Une panne du
futur natif révoque ses permis sans changer l’incarnation de la façade restée
vivante. Aucun ordre antérieur ne redevient valide après la reprise native.

La remise privée des commandes conserve les métadonnées et le permis du Hub.
Les erreurs de l’API historique sont restituées exactement après l’issue MQTT ;
les issues génériques explicites suivent le § 7.7 et la frontière d’émission de
#146. La façade ne déduit aucune confirmation d’état d’un ancien acquittement.

Les projections et occurrences dont le propriétaire métier est le Hub disposent
d’un export privé borné, après admission, vers les familles officielles. Cet
export conserve leurs identités et ne réinjecte aucune valeur dans `in/`.
L’inventaire, la correspondance des clés natives et les limites sont documentés
dans le [rapport de façade](../../reports/2026-11-14-facade-pilotes-v7.md).
