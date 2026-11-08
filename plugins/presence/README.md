# Présence

Qui est à la maison, d'après son téléphone sur le Wi-Fi : local, sans appli, sans cloud.
Chaque minute, un petit paquet UDP vers chaque adresse du réseau de la maison, puis la
table des voisins du noyau (`/proc/net/arp`) dit quelles adresses Wi-Fi ont répondu.
Absent après 10 minutes sans signe (un téléphone endormi saute parfois un tour).
Limites : un téléphone en mode avion ou à adresse Wi-Fi « tournante » échappe ; pas de
géolocalisation (l'appli mobile viendra plus tard).

## Panne et reprise de la sonde

Si la table ARP est illisible, les dernières valeurs et leurs horodatages sont
conservés, avec une disponibilité à faux. La période sans relevé ne prouve ni un
départ ni une extinction et invalide la continuité des délais internes.

À la première lecture réussie, un appareil effectivement vu redevient disponible
immédiatement. Sans signe frais, la dernière valeur reste périmée et indisponible
pendant un nouveau délai complet : `away_after` minutes pour une personne,
`2 × every + 5` secondes pour une machine. Seuls des relevés réussis pendant ce délai
permettent ensuite de publier une absence ou une extinction. Une nouvelle erreur
invalide ce délai ; une reprise à vide ne rafraîchit pas l'ancienne présence.

Le passage à indisponible utilise le comportement existant du Hub : invalidation
des durées (`durations.invalidate`) et signalement `scene_changed` lors de la
transition. Ce lot ne modifie pas ces mécanismes et ne qualifie pas les appareils
réels : les régressions utilisent le vrai Hub, des relevés fictifs et une horloge
synthétique, sans ouvrir de socket ni lire la table ARP de la machine.
