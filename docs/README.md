# Documentation

La documentation de référence est dans [V3 en Markdown](v3/README.md) et dans sa [version HTML](v3/index.html).

Pour contribuer avec un agent : [boucle de développement, carte du code et contrôles ciblés](DEVELOPMENT.md).

Les éditions précédentes sont conservées dans [old/](old/README.md). Les références textuelles restantes hors de la documentation courante sont recensées dans [l’inventaire actuel](v3/migration-docs/dependances-externes-actuelles.json) et doivent être examinées selon leur contexte.

## Les règles à ne jamais oublier

- **Famille et PIN (D0)** : la famille commande sans code pour les gestes courants autorisés par la garde. Le PIN établit la session humaine qui valide les automatismes et libère les demandes d’approbation ; les cas protégés restent soumis au [contrat de garde et de sessions](v3/reference/coeur.md).
- **Pièces protégées** : aucun essai physique d’agent dans ces pièces. Tester sur une cible neutre, avec un humain présent, puis remettre l’état initial ; voir les [conditions d’essai](v3/exploitation/diagnostic.md#conditions-dun-essai-matériel).
- **Performance** : mesurer chaque livraison contre le [budget courant](v3/tests/budget-performance.md), à périmètre comparable ; corriger toute régression avant de continuer.
- **Secrets** : les conserver dans le coffre chiffré, avec la clé maître livrée par l’environnement selon les [consignes d’exploitation](v3/exploitation/operations.md). Ne jamais régénérer `MOLI_MASTER_KEY` sur une installation existante.
