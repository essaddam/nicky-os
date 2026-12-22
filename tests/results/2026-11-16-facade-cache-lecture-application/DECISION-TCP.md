# #147 — requalification documentaire pour l’application du correctif cache

Décision du chef du 16 novembre 2026 à 19:32 UTC, après avis indépendant de
l’Architecte : la réserve de fermeture TCP devient une observation documentaire
**non bloquante pour ce seul correctif de cache**. L’application limitée du
patch relu est autorisée ; aucun commit/push ni clôture ne l’est.

Cette décision ne transforme pas les quatre anciens peer_error en fermetures
normales. Leur cause précise demeure sous-déterminée. Le diagnostic instrumenté
a établi un reset lu par le peer Hub pendant une fermeture intentionnelle,
Stop du courtier encore faux et Disconnect non décodé côté serveur, après
flush local annoncé côté client. La cause noyau et le traitement de Lost ne
sont pas prouvés. La collecte Ok n’efface pas l’erreur peer.

L’essai queued ne contenait aucun ordre acquis. Aucune violation de contrat
n’a été établie dans ce faible périmètre ; le code de transport du produit est
inchangé. Le contrat n’exige pas d’ACK distant de Disconnect ni zéro RST.
Cela ne certifie ni le transport global ni les garanties d’une rupture avec
travail physique en cours. Aucun nouveau test de fermeture ou correctif de
transport n’est requis par cette porte et aucun n’est ajouté ici.

Une erreur démontrée pendant l’activité, un abandon de travail acquis, une
reconnexion ou un rejeu rouvriraient une réserve dédiée. Toute nouvelle exigence
d’ACK, de drain, de délai ou de traitement de peer_error relèverait d’un autre
périmètre, sans modification implicite du correctif de cache.

Les [preuves de qualification](../2026-11-16-facade-fermeture-tcp/README.md) et
le [candidat relu](../2026-11-16-facade-cache-lecture-candidat/README.md) restent
intacts. Leur formulation antérieure est complétée par cet addendum, pas réécrite.
Les portes B1/B2, #174, profil complet, contrôle final sur target neuf et revue
finale #147 restent ouvertes. Cette application n’est pas la clôture de #147.
