# Audio : préparation Rust de #120

État au 29 octobre 2026, après préparation et contrôles ciblés ; revue finale en attente.
Base main 46465bf ; pull --ff-only sans changement. La restructuration partagée
est non enregistrée : aucune livraison ou intégration n'est déduite de ce lot.

## Réutilisation

| Élément | Contrat existant | Licence / portée |
| --- | --- | --- |
| tests/experiments/music-engine-poc | Engine, Catalog, Decoder, NullSink/WavSink/BoundedSink ; queue 16 sources, révision, session et epoch ; restauration silencieuse ; PCM 4 blocs de 4096 octets max ; stop purge et flush | Apache-2.0 déclaré ; Symphonia 0.6.1 MPL-2.0 déjà présent, non modifié ; POC autonome, pas service |
| tests/experiments/module-host-poc/src/music.rs et runtime.rs | Adaptateur de Engine vers états et commandes MQTT ; PCM reste dans NullSink ; commandes d'essai non retained, génération/expiration 5 s, reçus bornés 128 | Code local ; manifeste autonome sans champ licence explicite ; qualification synthétique historique uniquement, pas garde Hub |
| tests/experiments/music-poc/src/{control,media,audio}.rs | Contrôle MQTT et octets médias HTTP séparés ; tickets révocables, quotas et arrêt borné documentés ; FLAC synthétique vers null | Code Rust local ; manifeste sans champ licence explicite ; Symphonia MPL-2.0 existant ; transport POC, aucun service sélectionné ici |
| tests/experiments/music-poc/src/providers.rs | Client MA de comparaison en lecture seule (info, providers, players, config/providers, recherche) | Code Rust local ; aucun ordre de lecture audio ; pas le pilote historique |
| tests/experiments/music-poc/src/native | Clients Rust Apple/YouTube catalogue/autorisation, pas flux complet ; origines fixes | Déjà Rust ; aucune reprise ni invocation dans #120 ; protocole non officiel YouTube, droits et qualification à traiter séparément |
| .worktrees/integ-medias/crates/moli-music-assistant et integrations/music-assistant | Pilote MA Rust historique, modèles, fixtures fictives, FIFO 8 et un ordre en vol, recherche puis play, refus URL libres, portée des groupes | Apache-2.0 héritée du workspace ; README déclare protocole client/models MA Apache-2.0 sans code copié ; non intégré au main courant |
| modules/media/moli-media-catalog et shared/rust/moli-media-target | Métadonnées/offres/références explicites ; aucun droit de lancer déduit du catalogue R1 | Apache-2.0 workspace ; composant existant, non édité |

## Ancien travail MA retrouvé et préservé

Arbre historique .worktrees/integ-medias, branche integ-medias, HEAD
3add4f009ccb5656d83dad23ee3e673c57ca5bb3. Les fichiers de la crate et du
paquet sont non suivis dans cet arbre ; leur contenu existe et est copié sous
historical-ma/. Le complément crates/moli-net/src/ws.rs y est aussi conservé.
Les SHA/modes des 13 fichiers sont dans historical-ma.json. Aucun checkout,
rebase, merge, stash ni lancement du vieux verify.sh.

moves.json retrouve music-engine-poc, music-poc et media-catalog à leurs chemins
courants. Il ne contient pas de destination pour moli-music-assistant : ne pas
inventer un deuxième plugin ni réenregistrer silencieusement le pilote.
Le pilote ancien vérifie abandoned/deadline dans Link::launch puis enfile un
texte vers la tâche socket : cette frontière n'établit pas un permis vivant
jusqu'à l'émission réelle. Sa remise en production exige la réconciliation
avec #93 et des fixtures réelles autorisées ; les anciens verts ne suffisent pas.

## Source étrangère et reste réel

Aucune source étrangère à translittérer n'est nécessaire au contrôle T0 borné.
Le noyau, les transports POC, les clients natifs de catalogue et le pilote MA
historique sont déjà Rust. Les références amont Python (MA, ytmusicapi, yt-dlp)
et C (airplay-cli) ne sont pas importées ni choisies. Leur licence/version
exacte n'est pas auditée dans #120 ; aucun portage réseau, crypto, DRM, AirPlay,
Cast ou fournisseur n'est autorisé par la décision. Pas de Python en runtime.
L'absence de licence explicite de deux manifestes POC doit rester visible ;
elle ne constitue pas une validation des licences tierces pour une distribution.

Manque local circonscrit préparé : interface typée d'autorisation et échéance
sur Engine existant. L'hôte de confiance fournit le permis ; session, révision
et échéance sont vérifiées avant application, échéance revérifiée après le
permis. Pas d'autorisation sérialisée, ni implémentation d'une garde parallèle.
Les primitives file/contre-pression/stop existantes sont réutilisées.
Le raccord Hub, déduplication de production, arrêt supervisé de service,
persistance durable et émission physique restent hors lot.

## Réservations et preuves

Chemins réservés par le chef : src/engine.rs et README.md de music-engine-poc,
nouveau tests/guarded_control.rs de ce paquet et tests/results/2026-10-29-audio-prep.md.
Baseline/copies/modes/SHA des chemins exacts : baseline.json et baseline/.
Statut partagé complet : baseline-status.txt ; diff de départ : baseline.diff.
Seuls les quatre chemins réservés sont édités. Aucun manifeste, verrou, runtime/API,
plugin protégé ou documentation V3 modifié.

Au dépôt initial et à la première revue statique, format/tests/Clippy/build
étaient **NOT_RUN**, faute de créneau. Le chef a ensuite accordé le créneau
explicite après FIN93 et FIN83 ; les résultats actuels sont détaillés plus bas.
Aucun ancien résultat n'est présenté comme preuve fraîche.
Aucun réseau de maison, appareil, compte/coffre, fournisseur, installation,
Docker/VM, contrôle complet, commit, push ou livraison.

Le candidat #120 a été soumis par cycle natif En revue au QA distinct. Les
preuves ciblées lui sont remises sans nouveau contrôle demandé. Le chef a
confirmé #19 explicitement en pause ; le ticket est pending et verrouillé au
relevé du 29 octobre, sans suppression des critères ou de la dépendance #93.

## Diff préparé

- `tests/experiments/music-engine-poc/src/engine.rs` : `GuardedCommand` non
  désérialisable, trait `HostPermit`, `Engine::apply_guarded`. L'hôte doit inspecter
  l'ordre concret et refuser révocation/abandon. Vérification session et révision
  avant le permis, horloge monotone avant et après ; aucun effet sur rejet local.
- Même fichier : contrat d'expiration pendant le contrôle du permis, avec une
  horloge privée injectée, sans attente temporelle ni nouveau point d'entrée public.
- `tests/experiments/music-engine-poc/tests/guarded_control.rs` : cinq contrats
  synthétiques proposés, hôte fictif et PCM généré : refus/révocation conservant
  l'état en pause et les blocs ; session/révision/échéance rejetées avant le permis ;
  contre-pression sur 1 000 tentatives et stop purgeant le PCM ; restauration
  silencieuse avec rejet de l'ancienne session ; JSON sans permis ni URL libre.
- README du paquet : contrat et limites de l'interface ; ce rapport : inventaire.

Les six nouveaux contrats sont désormais **exécutés et réussis** dans le
passage ci-dessous. Aucun ROUGE fonctionnel préalable n'est revendiqué. Le transport de test est un appel en mémoire, sans socket ni broker.
Les sorties existantes et leur code restent intacts. Aucun nouveau décodeur,
module MA, bibliothèque musicale, protocole de contrôle ou dépendance.

## Limites du candidat

Le contrôle borne l'admission locale ; une opération synchrone déjà admise
peut finir après son échéance. L'horloge privée sert seulement au test de cette
frontière. L'autorisation n'est pas conservée entre `apply_guarded` et un rendu
ultérieur : pause/révocation pendant la lecture nécessitent une décision et un
raccord de service distincts. Les entrées de confiance historiques `apply` et
`command_bytes` restent disponibles au banc ; ce n'est pas un accès public gardé.
Aucun verrou de permis jusqu'à une émission physique n'est prétendu par ce trait.
L'arrêt existant de `Engine` ne prouve pas la supervision de bout en bout d'un
service de production. Aucun raccordement Hub/HTTP/MCP ou fournisseur n'est livré.

Le diff de #120 est calculé depuis les copies exactes du départ, car les chemins
courants sont encore non suivis dans la restructuration globale. Un simple
`git diff HEAD` ne suffit donc pas. `target/task-audio-prep/candidate.patch` et
`candidate.json` contiennent le diff et les SHA/modes du lot, sans changements tiers.
Les copies finales résident sous `target/task-audio-prep/candidate/`.

Pas de commit/push/livraison avant #119 et le contrôle Linux. La soumission de
préparation ne clôt pas #19 et n'abandonne pas sa qualification MA/Apple TV.

## Contrôles frais du 29 octobre 2026

Allocation du chef msg-0mvtcfj0x-8024e4aa, après les FIN93/83. Échéance
conservatrice fixée à 09:46:01.521 UTC (15 minutes dès l'octroi, avant le départ
réel du runner). Aucun autre Dev Command actif au départ. Commande visible
réutilisable « Audio — validations ciblées », target/task-audio-prep/cargo privé.
macOS 27.2 arm64 ; rustc 1.99.1 (58cf8f9c3 2026-10-13), deux jobs,
un thread de tests, Cargo --offline --locked ; aucune installation ni réseau.
Chaque commande est bornée à 180 s, trois secondes de récolte comprises ;
l'échéance globale reste prioritaire.

Premier passage 09:33:13 : fmt code1, une assertion du nouveau guarded_control.rs
à mettre en forme. Tests et Clippy **NOT_RUN** dans ce passage. Reçu et log
conservés sous target/task-audio-prep/runs/20261029T093313008273Z/.
Correction locale de mise en forme seule, aucun changement de comportement ;
candidat initial intact sous candidate-v1/.

Passage final 09:33:44.530727–09:33:59.900511 UTC :

| Commande ciblée | Résultat | Durée |
| --- | --- | --- |
| cargo fmt --manifest-path tests/experiments/music-engine-poc/Cargo.toml -- --check | Code0 | 0,181 s |
| cargo test --offline --locked --manifest-path tests/experiments/music-engine-poc/Cargo.toml -j2 -- --test-threads=1 | Code0 ; 27 réussites, 0 échec, 0 ignoré | 11,856 s |
| cargo clippy --offline --locked --manifest-path tests/experiments/music-engine-poc/Cargo.toml --all-targets -j2 -- -D warnings | Code0 | 3,332 s |

Décompte : 19 tests bibliothèque (dont expiration après permis), un test du
binaire, deux tests CLI existants et cinq nouvelles intégrations guarded_control.
Les six nouveaux cas passent. Les tests CLI existants exécutent leur démonstration
interne Null/WAV et le refus d'argument libre ; aucun POC global supplémentaire,
broker, MA ou service fournisseur n'est lancé. Aucune sortie physique.

Reçu final : target/task-audio-prep/runs/20261029T093344354971Z/result.json,
SHA256 855d4961b0019fd00e1c1a10d629c225459ba5a7530d167be9987c3610282c21.
Il contient commandes exactes, environnement, PID, dates, codes, SHA des logs et
empreintes/modes avant-après identiques. Le patch testé (après format seul) est
archivé sous candidate-tested/, SHA256
ef2cfeb6f75dfcf0141b1dcf32b05285a7d758a329d745882df7d7c708798215.
Le rapport présent est actualisé après ce passage ; les deux sources Rust et le
README finaux restent identiques aux octets testés. Aucun nouveau contrôle requis
pour cette seule mise à jour du rapport.

Processus récoltés à 09:33:59.900511 ; onglet pty-153 lu et fermé. Vérification
09:34:45 : commands_list runningTotal0 et aucun PID/PPID/PGID des phases encore
présent ; preuve collection.json. Runner exécuté conservé sous runner-executed.py.
Aucun build release, check.sh Linux/global, i18n ou qualification de service
exécuté ni revendiqué. #119/Linux restent les préalables de commit/livraison.
Sources gelées après cette mise à jour de rapport ; preuves transmises au QA.
