# #174 — allègements privés de façade, état de validation

Aucune modification de production dans ce lot. Le patch courtier est figé et
confié au lot séparé #176 ; il n’est pas appliqué au candidat #147 ni à ces
prototypes de façade. Pas de baisse de Q, canal, QoS ou limite logique.

## Inventaire natif partagé

Ingress, Event::Upsert et Source possèdent des Arc<Device> immuables. Les deux
maps gardent leurs responsabilités distinctes. Une nouvelle version remplace
le handle courant, sans modifier l’ancienne ; une commande peut conserver son
appareil d’origine. command_device capture Arc et révision sous le même verrou,
clone une projection publique distincte et conserve la garde de révision avant
émission. La description publique reste filtrée/encodée et possède ses propres
objets ; aucun catalogue Hub n’est remplacé à l’arrivée du callback natif.

Le témoin privé vérifie identité du backing entre Ingress et Source, ancienne
version avant consommation du nouvel Upsert et conservation par un détenteur.
Il échoue sur la copie précédente à l’assertion de partage (un échec), puis
passe après la modification. Il ne couvre pas à lui seul les courses de
staging/commande après retrait ni toute collecte d’I/O.

Dans le relevé antérieur, les deux racines partagent déjà75392 octets ; chacune
conserve155360 octets propres dans le graphe observé. Le gain net n’est donc
ni230752 ni155360 automatiquement : nouveaux Arc, nœuds et versions coexistantes
sont à mesurer. Aucun gain chiffré n’est annoncé ici avant le comparatif.

## Clés partagées dans chaque appareil

Les deux index conservent des Arc<str> au lieu de quatre buffers String par
paire de correspondance. Internement local, sans table globale ni purge ;
collision vérifiée avant mutation ; alphabet, SHA et signatures encode/decode
inchangés. Deux tests ajoutent partage réel et conservation de l’historique
après collision. encode renvoie encore un String alloué sur hit, comme avant.
Les contrôles Arc peuvent coûter plus que de très courts textes ; nœuds et
blocs uniques doivent être remesurés, pas évalués par longueur JSON.

## Cache : clone intégral supprimé, curseur encore à concevoir

Le prototype emprunte cache et disponibilités au lieu de cloner leurs maps,
et ne clone que les identités/valeurs nécessaires aux trames. Il conserve
ordre, séquence checked, dates et contacts, probes, resync et échéances.

Il construit encore le lot complet outgoing dans une invocation synchrone.
**Ce n’est pas le parcours progressif final.** Un vrai curseur doit posséder
sa version, garder FIFO des préfixes et de Synced, et résoudre l’intercalage
Seen/valeurs vivantes sans changement implicite de contrat. Aucun quantum ou
délai nouveau n’est choisi. Cette porte B2 reste ouverte.

## Reçus et limites

- Rouge : native-sharing-v1-red-20261116-1794846736534212000, code 101,
  un témoin exécuté et échoué sur le partage du contenu.
- Première suite : native-sharing-v1-green-20261116-1794846970455186000,
  268 tests passés ; le contrôle termine101 sur une fermeture redondante Clippy.
- Tentative de formatage du workspace virtuel sans paquet :
  native-sharing-v1-lint-fixed-20261116-1794847172384963000, code1,
  « Failed to find targets » ; aucune suite acquise par cette tentative.
- Après correction ciblée : native-sharing-v1-checked-20261116-1794847269993290000,
  code 0 ; formatage du paquet runtime, Clippy strict tous ses targets,
  **268 tests de bibliothèque passés**. Les sources du checkout importées sont
  identiques avant/après ; seuls les prototypes hors dépôt ont été modifiés.

Une relecture interne ciblée ne trouve pas de nouvelle régression bloquante
sur le partage/révision. Elle relève des cas non couverts et une restriction
préexistante du cache lors d’un changement access.read : point à qualifier
avant clôture, pas effacé du bilan par cette optimisation.

Le profil mémoire avant/après des vingt mêmes Demo est distinct de ces tests.
Il reste partiel tant que les phases et détenteurs du
[plan de profil](../plans/2026-11-16-profil-et-admission-facade-v7.md) ne sont pas
couverts. Ni minimum1 Mio, ni plafonds locaux, ni modèle d’admission complet
ne sont validés par les268 tests.

## Comparatif mémoire E1 : acquis partiel

Reçu `memory-native-e1-20261116-1794847767796666000`, code 0,
198,7 secondes : mêmes vingt Demo,112 appareils/771 points déclarés, cadences
inchangées, fusionné/un worker, même courtier **sans** patch #176. Chaque variante
exécute son processus de diagnostic, avec les mêmes11 secondes avant arrêt.
Les archives, rapports JSONL et synthèse sont conservés hors dépôt. Les sorties
brutes restent dans des fichiers, pas dans le terminal.

| À la dernière photo stable | Avant | Après |
| --- | ---: | ---: |
| Union globale résolue sous les détenteurs façade | 813534 | 576246 |
| Union des deux inventaires, dédupliquée | 386112 | 206208 |
| Identités communes aux deux inventaires | 75392 | 187712 |
| Racine Keys, union dédupliquée | 218112 | 160728 |
| Capacités vides non résolues, capacité × élément | 330144 | 330144 |
| Handles opaques | 121 | 121 |
| Tas demandé global du processus à 11 s | 18432794 | 18196994 |

Le gain résolu est237288 octets, environ 29,2 %. Il est composé, dans cette photo,
de179904 octets sur l’union des inventaires et57384 sur Keys. Ne pas additionner
les deux lignes individuelles d’inventaire : leur partage a changé. Le tas
global baisse de235800 octets, quantité distincte du gain du graphe résolu.

Chaque variante a82 photos cohérentes, zéro photo invalide :20 DescriptionDevices,
20 DescriptionBytes,20 DescriptionFrames,20 Extracted,2 Stable. ReplayCache et
ReplayAvailability ne sont toujours pas exercés : **aucun gain de rejeu mesuré**
n’est annoncé. Les nouveaux Arc<Device> sont explicitement parcourus par le
visiteur après modification ; leurs allocations ne disparaissent pas du compte
par manque d’ancrage. Les anciens tests du ledger et le gel n’établissent pas
un gel universel de graphe ; ce cas conserve sa portée quiescente à un worker.

Le sous-total résolu+capacités vides vaut906390 octets après optimisation : ce
n’est ni le budget complet, ni un maximum, ni une preuve de compatibilité1 Mio.
Courtier/transport en charge,121 handles, travail/ordres, replay, phases de
collecte/reprise et pics transitoires restent à couvrir. Le pic cumulé du
processus n’est pas appelé pic de phase ; le transitoire interne realloc reste
invisible au ledger. Les chiffres de ce profil ne sont pas sommés aux relevés
courtier à vide comme s’ils formaient un minimum simultané.

Deux préparations privées du banc ont échoué avant mesure, puis une relance
inutile du contrôle précédent a été interrompue ; elles ne sont pas des essais
acquis. Le premier lancement de E1 a été interrompu avant exécution du SUT,
et son reçu 130 est conservé. Le reçu code 0 ci-dessus désigne uniquement le
comparatif effectivement terminé, sans masquer les diagnostics précédents.
