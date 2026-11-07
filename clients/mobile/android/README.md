# Client android

Le code et les configurations Expo existants restent dans
[`clients/shared/mobile`](../../shared/mobile/). Ce point d’entrée lance
uniquement la cible android, sans dupliquer les sources ni les identifiants.

```sh
sh clients/mobile/android/run.sh
```

La commande construit et lance l’application sur la plateforme ; elle nécessite
l’environnement de développement correspondant. Les certificats et paramètres
privés ne sont pas inclus dans ce dépôt.
