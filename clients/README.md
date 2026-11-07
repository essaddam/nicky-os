# Clients

| Emplacement | Plateforme | État |
| --- | --- | --- |
| `web/` | Navigateur | Client Svelte existant, embarqué dans le serveur |
| `mobile/ios/` | iPhone | Entrée de lancement du client Expo existant |
| `mobile/android/` | Téléphone Android | Entrée de lancement du client Expo existant |
| `desktop/windows/` | PC Windows | Destination documentée ; application à développer |
| `desktop/macos/` | Mac | Destination documentée ; application à développer |
| `tablet/child/` | Tablette enfant | Expérience dédiée à développer ; OS à préciser |
| `tv/android-tv/` | Android TV | Application cliente à développer |
| `tv/apple-tv/` | Apple TV | Application cliente à développer |
| `shared/mobile/` | iOS et Android | Implémentation Expo commune, configurations et ressources existantes |

Les clients partagent les contrats du serveur. Leur rangement ne choisit pas les
frameworks des applications futures. Le client tablette enfant nécessitera une
interface et un profil de droits adaptés, appliqués par le serveur.

L’agent Windows est dans [`../agents/windows/`](../agents/windows/README.md).
Les pilotes serveur Android TV et Cast sont dans `plugins/` ; ils ne sont pas les
applications clientes de télévision.
