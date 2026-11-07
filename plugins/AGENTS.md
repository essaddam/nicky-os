# Modifier un plugin

- Lire le `README.md`, `integration.toml`, `onboarding.md` et `SOURCES.md` du seul plugin touché. Contrat commun : `docs/v3/reference/pilotes.md` ; profil déclaratif : `docs/v3/reference/profils.md`.
- Le dossier est l'identifiant du catalogue, pas forcément le nom Cargo : lire son `Cargo.toml` (`plugins/klipper` contient `moli-moonraker`). Certains plugins sont uniquement déclaratifs.
- Conserver les commandes derrière le Hub et son permis : échéance et abandon vérifiés jusqu'à l'envoi, aucun rejeu après reconnexion. Une réponse du transport ne prouve pas l'état physique.
- Privilégier les fixtures anonymisées et les transports simulés pour reproduire le défaut. Ne pas utiliser les appareils de la maison comme environnement de développement.
- Changement de catalogue : vérifier aussi `plugins/sources.json`, les fixtures déclarées et `cargo run -q --locked -p moli-os -- catalogue check plugins`.
- Conserver les versions et licences des sources externes ; ne pas inventer une référence absente. Distinguer simulation et qualification matérielle dans le README.
