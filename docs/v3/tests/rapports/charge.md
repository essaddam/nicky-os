# Vingt maisons simulées : le traitement passe, le broker partagé décroche.

> Résultat daté repris ; lire son environnement, ses limites et son protocole. Aucun banc rejoué pour cette reprise.

Moli · Dossier V6 · 27 octobre 2026 · Rust release



Les deux exports HA sont rejoués dix fois chacun, avec variations et quarante workflows exécutés par le vrai moteur.
Les entrées passent par MQTT TCP, House puis le vrai Hub. Les sorties vont exclusivement à un pilote simulé.
**Aucune commande physique, aucun message vers une maison réelle.**

Sur le scénario RAM isolé par maison, 31 540 points et quarante workflows sont chargés.
Le passage nominal de 31 secondes utilise 4,71 % d’un cœur.
Le suivi de 120 secondes et la rafale en RAM sont concluants sur leur fenêtre.
Les échecs du broker partagé et du stockage disque restent visibles.

<a id="protocole"></a>

## 01 · Ce qui est réellement simulé

Générateur et système testé sont deux processus distincts. Le worker ne reçoit aucun secret ; ses sockets sont limités à la boucle locale et à des ports éphémères.
Le service 1414 courant n’est pas redémarré. Le générateur lit les exports historiques déjà disponibles ; les identités, noms et textes sont synthétisés en mémoire.
Il ne republie rien sur les brokers HA.

| Corpus | Appareils du registre | Entités du registre | États du snapshot | Pièces / étages | Messages initiaux par copie |
| --- | --- | --- | --- | --- | --- |
| Source A | 290 | 1 830 | 1 278 | 17 / 2 | 3 777 |
| Source B | 206 | 1 524 | 986 | 17 / 4 | 3 027 |

Les registres comprennent des entrées désactivées ; le nombre de canaux projetés n’est donc pas leur simple total.
Les treize états sans entrée dans les deux registres restent des messages non associés ; aucune entité n’est inventée pour les rendre valides.
D’autres messages exclus ou désactivés peuvent aussi être comptés comme non associés : ce n’est pas une perte réseau.

Chaque maison reçoit en plus un appareil d’entrée à trois canaux pour les workflows et un appareil de sortie simulée à deux points.
Le total du scénario complet est de 6 690 appareils/virtuels et 31 540 points du Hub,
dont 30 750 canaux projetés.
Les types, unités et catalogues observés sont conservés autant que l’export le permet ; les octets ne sont pas une copie exacte d’une maison actuelle.

Le nominal vise 8 messages par seconde et par maison ; la rafale 80, émis en lots chaque seconde.
Cela donne environ 168,2 messages/s reçus sur le suivi long, et 1 557,0 sur la rafale.
Le flux comprend aussi les trois états de contrôle toutes les six secondes. Il ne s’agit pas d’une capture temporelle exacte du trafic HA.

Le chargement initial est séparé de la phase mesurée : tous les topics attendus doivent exister, le flux source être stable trois secondes et le broker ne pas avoir signalé d’erreur.
Une erreur d’initialisation marque le scénario non validé ; sa CPU ne devient pas un comparatif de régime établi.

<a id="ressources"></a>

## 02 · Mémoire et CPU mesurés

| Scénario | Fenêtre / débit | RSS début → fin, Mio | RSS max mesuré, Mio | Allocations vivantes fin, Mio | CPU / un cœur |
| --- | --- | --- | --- | --- | --- |
| Contrôle initial corrigé · 2 maisons Validé dans ce scénario | 7,0 s 14,6 msg/s reçus | 54,75 → 54,33 | 54,75 avec démarrage : 54,69 | 28,07 | 0,57 % |
| 2 maisons · broker partagé · RAM Validé dans ce scénario | 25,0 s 16,3 msg/s reçus | 24,78 → 14,98 | 25,00 avec démarrage : 55,69 | 27,56 | 0,52 % |
| 20 maisons · broker partagé · RAM Non validé | 31,1 s 397,7 msg/s reçus | 309,92 → 298,19 | 366,31 avec démarrage : 366,31 | 268,65 | 17,86 % |
| 20 maisons · brokers isolés · RAM Validé dans ce scénario | 31,0 s 164,5 msg/s reçus | 475,48 → 452,06 | 475,48 avec démarrage : 504,06 | 275,21 | 4,71 % |
| 20 maisons · brokers isolés · disque Non validé | 31,0 s 164,5 msg/s reçus | 477,52 → 217,25 | 478,52 avec démarrage : 478,52 | 252,65 | 6,80 % |
| 20 maisons · rafale · disque Non validé | 31,0 s 1 557,4 msg/s reçus | 474,22 → 407,91 | 488,25 avec démarrage : 488,25 | 253,48 | 10,70 % |
| 20 maisons · rafale · RAM Validé dans ce scénario | 31,0 s 1 557,0 msg/s reçus | 531,45 → 142,58 | 532,69 avec démarrage : 534,97 | 275,26 | 8,70 % |
| 20 maisons · 120 secondes · RAM Validé dans ce scénario | 120,0 s 168,2 msg/s reçus | 526,77 → 134,31 | 526,77 avec démarrage : 555,33 | 275,58 | 5,59 % |
| 20 maisons · mesure du générateur · RAM Validé dans ce scénario | 31,0 s 164,5 msg/s reçus | 565,45 → 346,73 | 566,03 avec démarrage : 566,03 | 277,09 | 6,45 % |

RSS lu par ps une fois par seconde environ, avec les bornes de phase. « Avec démarrage » inclut l’initialisation.
La CPU est le delta du temps processeur sur la durée mesurée ; les lectures ont une granularité de 0,01 s. Ce ne sont ni des maxima instantanés ni des mesures cgroup.
Le worker inclut Hub, projection, brokers et moteur ; HTTP, navigateur/PWA, historique persistant et appareils sont exclus.

<svg height="489.6pt" version="1.1" viewbox="0 0 864 489.6" width="864pt" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink">
<metadata>
<rdf:rdf xmlns:cc="http://creativecommons.org/ns#" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#">
<cc:work>
<dc:type rdf:resource="http://purl.org/dc/dcmitype/StillImage"></dc:type>
<dc:format>image/svg+xml</dc:format>
<dc:creator>
<cc:agents>
<dc:title>Matplotlib v3.10.8, https://matplotlib.org/</dc:title>
</cc:agents>
</dc:creator>
</cc:work>
</rdf:rdf>
</metadata>
<defs>

</defs>
<g id="figure_1">
<g id="patch_1">
<path d="M 0 489.6
L 864 489.6
L 864 0
L 0 0
z
" style="fill: #ffffff"></path>
</g>
<g id="axes_1">
<g id="patch_2">
<path d="M 99.11149 458.179135
L 427.68 458.179135
L 427.68 18.118365
L 99.11149 18.118365
z
" style="fill: #ffffff"></path>
</g>
<g id="matplotlib.axis_1">
<g id="xtick_1">
<g id="line2d_1">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 458.179135
L 99.11149 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_2">
<defs>
<path d="M 0 0
L 0 3.5
" id="m0b1b71aa5a" style="stroke: #000000; stroke-width: 0.8"></path>
</defs>
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_1">
<!-- 0 -->
<g transform="translate(96.56649 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 2034 4250
Q 1547 4250 1301 3770
Q 1056 3291 1056 2328
Q 1056 1369 1301 889
Q 1547 409 2034 409
Q 2525 409 2770 889
Q 3016 1369 3016 2328
Q 3016 3291 2770 3770
Q 2525 4250 2034 4250
z
M 2034 4750
Q 2819 4750 3233 4129
Q 3647 3509 3647 2328
Q 3647 1150 3233 529
Q 2819 -91 2034 -91
Q 1250 -91 836 529
Q 422 1150 422 2328
Q 422 3509 836 4129
Q 1250 4750 2034 4750
z
" id="DejaVuSans-30" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_2">
<g id="line2d_3">
<path clip-path="url(#p72fff6bd57)" d="M 155.460588 458.179135
L 155.460588 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_4">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="155.460588" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_2">
<!-- 100 -->
<g transform="translate(147.825588 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 794 531
L 1825 531
L 1825 4091
L 703 3866
L 703 4441
L 1819 4666
L 2450 4666
L 2450 531
L 3481 531
L 3481 0
L 794 0
L 794 531
z
" id="DejaVuSans-31" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_3">
<g id="line2d_5">
<path clip-path="url(#p72fff6bd57)" d="M 211.809686 458.179135
L 211.809686 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_6">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="211.809686" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_3">
<!-- 200 -->
<g transform="translate(204.174686 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 1228 531
L 3431 531
L 3431 0
L 469 0
L 469 531
Q 828 903 1448 1529
Q 2069 2156 2228 2338
Q 2531 2678 2651 2914
Q 2772 3150 2772 3378
Q 2772 3750 2511 3984
Q 2250 4219 1831 4219
Q 1534 4219 1204 4116
Q 875 4013 500 3803
L 500 4441
Q 881 4594 1212 4672
Q 1544 4750 1819 4750
Q 2544 4750 2975 4387
Q 3406 4025 3406 3419
Q 3406 3131 3298 2873
Q 3191 2616 2906 2266
Q 2828 2175 2409 1742
Q 1991 1309 1228 531
z
" id="DejaVuSans-32" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_4">
<g id="line2d_7">
<path clip-path="url(#p72fff6bd57)" d="M 268.158785 458.179135
L 268.158785 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_8">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="268.158785" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_4">
<!-- 300 -->
<g transform="translate(260.523785 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 2597 2516
Q 3050 2419 3304 2112
Q 3559 1806 3559 1356
Q 3559 666 3084 287
Q 2609 -91 1734 -91
Q 1441 -91 1130 -33
Q 819 25 488 141
L 488 750
Q 750 597 1062 519
Q 1375 441 1716 441
Q 2309 441 2620 675
Q 2931 909 2931 1356
Q 2931 1769 2642 2001
Q 2353 2234 1838 2234
L 1294 2234
L 1294 2753
L 1863 2753
Q 2328 2753 2575 2939
Q 2822 3125 2822 3475
Q 2822 3834 2567 4026
Q 2313 4219 1838 4219
Q 1578 4219 1281 4162
Q 984 4106 628 3988
L 628 4550
Q 988 4650 1302 4700
Q 1616 4750 1894 4750
Q 2613 4750 3031 4423
Q 3450 4097 3450 3541
Q 3450 3153 3228 2886
Q 3006 2619 2597 2516
z
" id="DejaVuSans-33" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-33"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_5">
<g id="line2d_9">
<path clip-path="url(#p72fff6bd57)" d="M 324.507883 458.179135
L 324.507883 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_10">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="324.507883" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_5">
<!-- 400 -->
<g transform="translate(316.872883 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 2419 4116
L 825 1625
L 2419 1625
L 2419 4116
z
M 2253 4666
L 3047 4666
L 3047 1625
L 3713 1625
L 3713 1100
L 3047 1100
L 3047 0
L 2419 0
L 2419 1100
L 313 1100
L 313 1709
L 2253 4666
z
" id="DejaVuSans-34" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-34"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_6">
<g id="line2d_11">
<path clip-path="url(#p72fff6bd57)" d="M 380.856981 458.179135
L 380.856981 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_12">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="380.856981" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_6">
<!-- 500 -->
<g transform="translate(373.221981 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 691 4666
L 3169 4666
L 3169 4134
L 1269 4134
L 1269 2991
Q 1406 3038 1543 3061
Q 1681 3084 1819 3084
Q 2600 3084 3056 2656
Q 3513 2228 3513 1497
Q 3513 744 3044 326
Q 2575 -91 1722 -91
Q 1428 -91 1123 -41
Q 819 9 494 109
L 494 744
Q 775 591 1075 516
Q 1375 441 1709 441
Q 2250 441 2565 725
Q 2881 1009 2881 1497
Q 2881 1984 2565 2268
Q 2250 2553 1709 2553
Q 1456 2553 1204 2497
Q 953 2441 691 2322
L 691 4666
z
" id="DejaVuSans-35" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-35"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="text_7">
<!-- Mio · mesures distinctes, non cumulables -->
<g transform="translate(160.037151 484.520072) scale(0.1 -0.1)">
<defs>
<path d="M 628 4666
L 1569 4666
L 2759 1491
L 3956 4666
L 4897 4666
L 4897 0
L 4281 0
L 4281 4097
L 3078 897
L 2444 897
L 1241 4097
L 1241 0
L 628 0
L 628 4666
z
" id="DejaVuSans-4d" transform="scale(0.015625)"></path>
<path d="M 603 3500
L 1178 3500
L 1178 0
L 603 0
L 603 3500
z
M 603 4863
L 1178 4863
L 1178 4134
L 603 4134
L 603 4863
z
" id="DejaVuSans-69" transform="scale(0.015625)"></path>
<path d="M 1959 3097
Q 1497 3097 1228 2736
Q 959 2375 959 1747
Q 959 1119 1226 758
Q 1494 397 1959 397
Q 2419 397 2687 759
Q 2956 1122 2956 1747
Q 2956 2369 2687 2733
Q 2419 3097 1959 3097
z
M 1959 3584
Q 2709 3584 3137 3096
Q 3566 2609 3566 1747
Q 3566 888 3137 398
Q 2709 -91 1959 -91
Q 1206 -91 779 398
Q 353 888 353 1747
Q 353 2609 779 3096
Q 1206 3584 1959 3584
z
" id="DejaVuSans-6f" transform="scale(0.015625)"></path>
<path id="DejaVuSans-20" transform="scale(0.015625)"></path>
<path d="M 684 2619
L 1344 2619
L 1344 1825
L 684 1825
L 684 2619
z
" id="DejaVuSans-b7" transform="scale(0.015625)"></path>
<path d="M 3328 2828
Q 3544 3216 3844 3400
Q 4144 3584 4550 3584
Q 5097 3584 5394 3201
Q 5691 2819 5691 2113
L 5691 0
L 5113 0
L 5113 2094
Q 5113 2597 4934 2840
Q 4756 3084 4391 3084
Q 3944 3084 3684 2787
Q 3425 2491 3425 1978
L 3425 0
L 2847 0
L 2847 2094
Q 2847 2600 2669 2842
Q 2491 3084 2119 3084
Q 1678 3084 1418 2786
Q 1159 2488 1159 1978
L 1159 0
L 581 0
L 581 3500
L 1159 3500
L 1159 2956
Q 1356 3278 1631 3431
Q 1906 3584 2284 3584
Q 2666 3584 2933 3390
Q 3200 3197 3328 2828
z
" id="DejaVuSans-6d" transform="scale(0.015625)"></path>
<path d="M 3597 1894
L 3597 1613
L 953 1613
Q 991 1019 1311 708
Q 1631 397 2203 397
Q 2534 397 2845 478
Q 3156 559 3463 722
L 3463 178
Q 3153 47 2828 -22
Q 2503 -91 2169 -91
Q 1331 -91 842 396
Q 353 884 353 1716
Q 353 2575 817 3079
Q 1281 3584 2069 3584
Q 2775 3584 3186 3129
Q 3597 2675 3597 1894
z
M 3022 2063
Q 3016 2534 2758 2815
Q 2500 3097 2075 3097
Q 1594 3097 1305 2825
Q 1016 2553 972 2059
L 3022 2063
z
" id="DejaVuSans-65" transform="scale(0.015625)"></path>
<path d="M 2834 3397
L 2834 2853
Q 2591 2978 2328 3040
Q 2066 3103 1784 3103
Q 1356 3103 1142 2972
Q 928 2841 928 2578
Q 928 2378 1081 2264
Q 1234 2150 1697 2047
L 1894 2003
Q 2506 1872 2764 1633
Q 3022 1394 3022 966
Q 3022 478 2636 193
Q 2250 -91 1575 -91
Q 1294 -91 989 -36
Q 684 19 347 128
L 347 722
Q 666 556 975 473
Q 1284 391 1588 391
Q 1994 391 2212 530
Q 2431 669 2431 922
Q 2431 1156 2273 1281
Q 2116 1406 1581 1522
L 1381 1569
Q 847 1681 609 1914
Q 372 2147 372 2553
Q 372 3047 722 3315
Q 1072 3584 1716 3584
Q 2034 3584 2315 3537
Q 2597 3491 2834 3397
z
" id="DejaVuSans-73" transform="scale(0.015625)"></path>
<path d="M 544 1381
L 544 3500
L 1119 3500
L 1119 1403
Q 1119 906 1312 657
Q 1506 409 1894 409
Q 2359 409 2629 706
Q 2900 1003 2900 1516
L 2900 3500
L 3475 3500
L 3475 0
L 2900 0
L 2900 538
Q 2691 219 2414 64
Q 2138 -91 1772 -91
Q 1169 -91 856 284
Q 544 659 544 1381
z
M 1991 3584
L 1991 3584
z
" id="DejaVuSans-75" transform="scale(0.015625)"></path>
<path d="M 2631 2963
Q 2534 3019 2420 3045
Q 2306 3072 2169 3072
Q 1681 3072 1420 2755
Q 1159 2438 1159 1844
L 1159 0
L 581 0
L 581 3500
L 1159 3500
L 1159 2956
Q 1341 3275 1631 3429
Q 1922 3584 2338 3584
Q 2397 3584 2469 3576
Q 2541 3569 2628 3553
L 2631 2963
z
" id="DejaVuSans-72" transform="scale(0.015625)"></path>
<path d="M 2906 2969
L 2906 4863
L 3481 4863
L 3481 0
L 2906 0
L 2906 525
Q 2725 213 2448 61
Q 2172 -91 1784 -91
Q 1150 -91 751 415
Q 353 922 353 1747
Q 353 2572 751 3078
Q 1150 3584 1784 3584
Q 2172 3584 2448 3432
Q 2725 3281 2906 2969
z
M 947 1747
Q 947 1113 1208 752
Q 1469 391 1925 391
Q 2381 391 2643 752
Q 2906 1113 2906 1747
Q 2906 2381 2643 2742
Q 2381 3103 1925 3103
Q 1469 3103 1208 2742
Q 947 2381 947 1747
z
" id="DejaVuSans-64" transform="scale(0.015625)"></path>
<path d="M 1172 4494
L 1172 3500
L 2356 3500
L 2356 3053
L 1172 3053
L 1172 1153
Q 1172 725 1289 603
Q 1406 481 1766 481
L 2356 481
L 2356 0
L 1766 0
Q 1100 0 847 248
Q 594 497 594 1153
L 594 3053
L 172 3053
L 172 3500
L 594 3500
L 594 4494
L 1172 4494
z
" id="DejaVuSans-74" transform="scale(0.015625)"></path>
<path d="M 3513 2113
L 3513 0
L 2938 0
L 2938 2094
Q 2938 2591 2744 2837
Q 2550 3084 2163 3084
Q 1697 3084 1428 2787
Q 1159 2491 1159 1978
L 1159 0
L 581 0
L 581 3500
L 1159 3500
L 1159 2956
Q 1366 3272 1645 3428
Q 1925 3584 2291 3584
Q 2894 3584 3203 3211
Q 3513 2838 3513 2113
z
" id="DejaVuSans-6e" transform="scale(0.015625)"></path>
<path d="M 3122 3366
L 3122 2828
Q 2878 2963 2633 3030
Q 2388 3097 2138 3097
Q 1578 3097 1268 2742
Q 959 2388 959 1747
Q 959 1106 1268 751
Q 1578 397 2138 397
Q 2388 397 2633 464
Q 2878 531 3122 666
L 3122 134
Q 2881 22 2623 -34
Q 2366 -91 2075 -91
Q 1284 -91 818 406
Q 353 903 353 1747
Q 353 2603 823 3093
Q 1294 3584 2113 3584
Q 2378 3584 2631 3529
Q 2884 3475 3122 3366
z
" id="DejaVuSans-63" transform="scale(0.015625)"></path>
<path d="M 750 794
L 1409 794
L 1409 256
L 897 -744
L 494 -744
L 750 256
L 750 794
z
" id="DejaVuSans-2c" transform="scale(0.015625)"></path>
<path d="M 603 4863
L 1178 4863
L 1178 0
L 603 0
L 603 4863
z
" id="DejaVuSans-6c" transform="scale(0.015625)"></path>
<path d="M 2194 1759
Q 1497 1759 1228 1600
Q 959 1441 959 1056
Q 959 750 1161 570
Q 1363 391 1709 391
Q 2188 391 2477 730
Q 2766 1069 2766 1631
L 2766 1759
L 2194 1759
z
M 3341 1997
L 3341 0
L 2766 0
L 2766 531
Q 2569 213 2275 61
Q 1981 -91 1556 -91
Q 1019 -91 701 211
Q 384 513 384 1019
Q 384 1609 779 1909
Q 1175 2209 1959 2209
L 2766 2209
L 2766 2266
Q 2766 2663 2505 2880
Q 2244 3097 1772 3097
Q 1472 3097 1187 3025
Q 903 2953 641 2809
L 641 3341
Q 956 3463 1253 3523
Q 1550 3584 1831 3584
Q 2591 3584 2966 3190
Q 3341 2797 3341 1997
z
" id="DejaVuSans-61" transform="scale(0.015625)"></path>
<path d="M 3116 1747
Q 3116 2381 2855 2742
Q 2594 3103 2138 3103
Q 1681 3103 1420 2742
Q 1159 2381 1159 1747
Q 1159 1113 1420 752
Q 1681 391 2138 391
Q 2594 391 2855 752
Q 3116 1113 3116 1747
z
M 1159 2969
Q 1341 3281 1617 3432
Q 1894 3584 2278 3584
Q 2916 3584 3314 3078
Q 3713 2572 3713 1747
Q 3713 922 3314 415
Q 2916 -91 2278 -91
Q 1894 -91 1617 61
Q 1341 213 1159 525
L 1159 0
L 581 0
L 581 4863
L 1159 4863
L 1159 2969
z
" id="DejaVuSans-62" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-4d"></use>
<use transform="translate(86.279297 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(114.0625 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(175.244141 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(207.03125 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(238.818359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(270.605469 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(368.017578 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(429.541016 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(481.640625 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(545.019531 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(583.882812 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(645.40625 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(697.505859 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(729.292969 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(792.769531 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(820.552734 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(872.652344 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(911.861328 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(939.644531 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1003.023438 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(1058.003906 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(1097.212891 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1158.736328 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(1210.835938 0)" xlink:href="#DejaVuSans-2c"></use>
<use transform="translate(1242.623047 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1274.410156 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1337.789062 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(1398.970703 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1462.349609 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1494.136719 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(1549.117188 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(1612.496094 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(1709.908203 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(1773.287109 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1801.070312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1862.349609 0)" xlink:href="#DejaVuSans-62"></use>
<use transform="translate(1925.826172 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1953.609375 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(2015.132812 0)" xlink:href="#DejaVuSans-73"></use>
</g>
</g>
</g>
<g id="matplotlib.axis_2">
<g id="ytick_1">
<g id="line2d_13">
<defs>
<path d="M 0 0
L -3.5 0
" id="m3241008d93" style="stroke: #000000; stroke-width: 0.8"></path>
</defs>
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="57.672699"></use>
</g>
</g>
<g id="text_8">
<!-- 2 maisons -->
<g transform="translate(51.26149 56.680824) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(192.822266 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(254.101562 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(281.884766 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(333.984375 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(395.166016 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(458.544922 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- broker partagé · RAM -->
<g transform="translate(7.38149 66.023074) scale(0.08 -0.08)">
<defs>
<path d="M 581 4863
L 1159 4863
L 1159 1991
L 2875 3500
L 3609 3500
L 1753 1863
L 3688 0
L 2938 0
L 1159 1709
L 1159 0
L 581 0
L 581 4863
z
" id="DejaVuSans-6b" transform="scale(0.015625)"></path>
<path d="M 1159 525
L 1159 -1331
L 581 -1331
L 581 3500
L 1159 3500
L 1159 2969
Q 1341 3281 1617 3432
Q 1894 3584 2278 3584
Q 2916 3584 3314 3078
Q 3713 2572 3713 1747
Q 3713 922 3314 415
Q 2916 -91 2278 -91
Q 1894 -91 1617 61
Q 1341 213 1159 525
z
M 3116 1747
Q 3116 2381 2855 2742
Q 2594 3103 2138 3103
Q 1681 3103 1420 2742
Q 1159 2381 1159 1747
Q 1159 1113 1420 752
Q 1681 391 2138 391
Q 2594 391 2855 752
Q 3116 1113 3116 1747
z
" id="DejaVuSans-70" transform="scale(0.015625)"></path>
<path d="M 2906 1791
Q 2906 2416 2648 2759
Q 2391 3103 1925 3103
Q 1463 3103 1205 2759
Q 947 2416 947 1791
Q 947 1169 1205 825
Q 1463 481 1925 481
Q 2391 481 2648 825
Q 2906 1169 2906 1791
z
M 3481 434
Q 3481 -459 3084 -895
Q 2688 -1331 1869 -1331
Q 1566 -1331 1297 -1286
Q 1028 -1241 775 -1147
L 775 -588
Q 1028 -725 1275 -790
Q 1522 -856 1778 -856
Q 2344 -856 2625 -561
Q 2906 -266 2906 331
L 2906 616
Q 2728 306 2450 153
Q 2172 0 1784 0
Q 1141 0 747 490
Q 353 981 353 1791
Q 353 2603 747 3093
Q 1141 3584 1784 3584
Q 2172 3584 2450 3431
Q 2728 3278 2906 2969
L 2906 3500
L 3481 3500
L 3481 434
z
" id="DejaVuSans-67" transform="scale(0.015625)"></path>
<path d="M 3597 1894
L 3597 1613
L 953 1613
Q 991 1019 1311 708
Q 1631 397 2203 397
Q 2534 397 2845 478
Q 3156 559 3463 722
L 3463 178
Q 3153 47 2828 -22
Q 2503 -91 2169 -91
Q 1331 -91 842 396
Q 353 884 353 1716
Q 353 2575 817 3079
Q 1281 3584 2069 3584
Q 2775 3584 3186 3129
Q 3597 2675 3597 1894
z
M 3022 2063
Q 3016 2534 2758 2815
Q 2500 3097 2075 3097
Q 1594 3097 1305 2825
Q 1016 2553 972 2059
L 3022 2063
z
M 2466 5119
L 3088 5119
L 2070 3944
L 1591 3944
L 2466 5119
z
" id="DejaVuSans-e9" transform="scale(0.015625)"></path>
<path d="M 2841 2188
Q 3044 2119 3236 1894
Q 3428 1669 3622 1275
L 4263 0
L 3584 0
L 2988 1197
Q 2756 1666 2539 1819
Q 2322 1972 1947 1972
L 1259 1972
L 1259 0
L 628 0
L 628 4666
L 2053 4666
Q 2853 4666 3247 4331
Q 3641 3997 3641 3322
Q 3641 2881 3436 2590
Q 3231 2300 2841 2188
z
M 1259 4147
L 1259 2491
L 2053 2491
Q 2509 2491 2742 2702
Q 2975 2913 2975 3322
Q 2975 3731 2742 3939
Q 2509 4147 2053 4147
L 1259 4147
z
" id="DejaVuSans-52" transform="scale(0.015625)"></path>
<path d="M 2188 4044
L 1331 1722
L 3047 1722
L 2188 4044
z
M 1831 4666
L 2547 4666
L 4325 0
L 3669 0
L 3244 1197
L 1141 1197
L 716 0
L 50 0
L 1831 4666
z
" id="DejaVuSans-41" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(352.230469 0)" xlink:href="#DejaVuSans-70"></use>
<use transform="translate(415.707031 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(476.986328 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(518.099609 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(557.308594 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(618.587891 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(682.064453 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(743.587891 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(775.375 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(807.162109 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(838.949219 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(904.431641 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(972.839844 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_2">
<g id="line2d_14">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="117.831383"></use>
</g>
</g>
<g id="text_9">
<!-- 20 maisons -->
<g transform="translate(46.17149 116.839508) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- broker partagé · RAM -->
<g transform="translate(7.38149 126.181758) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(352.230469 0)" xlink:href="#DejaVuSans-70"></use>
<use transform="translate(415.707031 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(476.986328 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(518.099609 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(557.308594 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(618.587891 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(682.064453 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(743.587891 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(775.375 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(807.162109 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(838.949219 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(904.431641 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(972.839844 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_3">
<g id="line2d_15">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="177.990066"></use>
</g>
</g>
<g id="text_10">
<!-- 20 maisons -->
<g transform="translate(46.17149 177.158191) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- brokers isolés · RAM -->
<g transform="translate(11.92649 186.116441) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(372.542969 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(404.330078 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(432.113281 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(484.212891 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(545.394531 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(573.177734 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(634.701172 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(686.800781 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(718.587891 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(750.375 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(782.162109 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(847.644531 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(916.052734 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_4">
<g id="line2d_16">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="238.14875"></use>
</g>
</g>
<g id="text_11">
<!-- 20 maisons -->
<g transform="translate(46.17149 237.156875) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- brokers isolés · disque -->
<g transform="translate(3.00024 246.499125) scale(0.08 -0.08)">
<defs>
<path d="M 947 1747
Q 947 1113 1208 752
Q 1469 391 1925 391
Q 2381 391 2643 752
Q 2906 1113 2906 1747
Q 2906 2381 2643 2742
Q 2381 3103 1925 3103
Q 1469 3103 1208 2742
Q 947 2381 947 1747
z
M 2906 525
Q 2725 213 2448 61
Q 2172 -91 1784 -91
Q 1150 -91 751 415
Q 353 922 353 1747
Q 353 2572 751 3078
Q 1150 3584 1784 3584
Q 2172 3584 2448 3432
Q 2725 3281 2906 2969
L 2906 3500
L 3481 3500
L 3481 -1331
L 2906 -1331
L 2906 525
z
" id="DejaVuSans-71" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(372.542969 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(404.330078 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(432.113281 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(484.212891 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(545.394531 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(573.177734 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(634.701172 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(686.800781 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(718.587891 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(750.375 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(782.162109 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(845.638672 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(873.421875 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(925.521484 0)" xlink:href="#DejaVuSans-71"></use>
<use transform="translate(988.998047 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(1052.376953 0)" xlink:href="#DejaVuSans-65"></use>
</g>
</g>
</g>
<g id="ytick_5">
<g id="line2d_17">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="298.307434"></use>
</g>
</g>
<g id="text_12">
<!-- 20 maisons -->
<g transform="translate(46.17149 297.475559) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- rafale · disque -->
<g transform="translate(34.88899 306.433809) scale(0.08 -0.08)">
<defs>
<path d="M 2375 4863
L 2375 4384
L 1825 4384
Q 1516 4384 1395 4259
Q 1275 4134 1275 3809
L 1275 3500
L 2222 3500
L 2222 3053
L 1275 3053
L 1275 0
L 697 0
L 697 3053
L 147 3053
L 147 3500
L 697 3500
L 697 3744
Q 697 4328 969 4595
Q 1241 4863 1831 4863
L 2375 4863
z
" id="DejaVuSans-66" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-72"></use>
<use transform="translate(41.113281 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(102.392578 0)" xlink:href="#DejaVuSans-66"></use>
<use transform="translate(137.597656 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(198.876953 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(226.660156 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(288.183594 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(319.970703 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(351.757812 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(383.544922 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(447.021484 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(474.804688 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(526.904297 0)" xlink:href="#DejaVuSans-71"></use>
<use transform="translate(590.380859 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(653.759766 0)" xlink:href="#DejaVuSans-65"></use>
</g>
</g>
</g>
<g id="ytick_6">
<g id="line2d_18">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="358.466117"></use>
</g>
</g>
<g id="text_13">
<!-- 20 maisons -->
<g transform="translate(46.17149 357.634242) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- rafale · RAM -->
<g transform="translate(43.81524 366.592492) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-72"></use>
<use transform="translate(41.113281 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(102.392578 0)" xlink:href="#DejaVuSans-66"></use>
<use transform="translate(137.597656 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(198.876953 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(226.660156 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(288.183594 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(319.970703 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(351.757812 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(383.544922 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(449.027344 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(517.435547 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_7">
<g id="line2d_19">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="99.11149" xlink:href="#m3241008d93" y="418.624801"></use>
</g>
</g>
<g id="text_14">
<!-- 20 maisons -->
<g transform="translate(46.17149 417.792926) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- 120 secondes · RAM -->
<g transform="translate(11.43524 426.751176) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-32"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(190.869141 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(222.65625 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(274.755859 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(336.279297 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(391.259766 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(452.441406 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(515.820312 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(579.296875 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(640.820312 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(692.919922 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(724.707031 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(756.494141 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(788.28125 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(853.763672 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(922.171875 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
</g>
<g id="patch_3">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 38.121127
L 130.490894 38.121127
L 130.490894 77.224272
L 99.11149 77.224272
z
" style="fill: #36715e; opacity: 0.32"></path>
</g>
<g id="patch_4">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 98.279811
L 305.52528 98.279811
L 305.52528 137.382955
L 99.11149 137.382955
z
" style="fill: #a46d35; opacity: 0.32"></path>
</g>
<g id="patch_5">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 158.438494
L 383.146163 158.438494
L 383.146163 197.541639
L 99.11149 197.541639
z
" style="fill: #36715e; opacity: 0.32"></path>
</g>
<g id="patch_6">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 218.597178
L 368.750729 218.597178
L 368.750729 257.700322
L 99.11149 257.700322
z
" style="fill: #a46d35; opacity: 0.32"></path>
</g>
<g id="patch_7">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 278.755861
L 374.235962 278.755861
L 374.235962 317.859006
L 99.11149 317.859006
z
" style="fill: #a46d35; opacity: 0.32"></path>
</g>
<g id="patch_8">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 338.914545
L 400.561556 338.914545
L 400.561556 378.017689
L 99.11149 378.017689
z
" style="fill: #36715e; opacity: 0.32"></path>
</g>
<g id="patch_9">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 399.073228
L 412.03388 399.073228
L 412.03388 438.176373
L 99.11149 438.176373
z
" style="fill: #36715e; opacity: 0.32"></path>
</g>
<g id="patch_10">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 48.04731
L 114.640938 48.04731
L 114.640938 67.298089
L 99.11149 67.298089
z
" style="fill: #36715e"></path>
</g>
<g id="patch_11">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 108.205994
L 250.495505 108.205994
L 250.495505 127.456772
L 99.11149 127.456772
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_12">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 168.364677
L 254.189687 168.364677
L 254.189687 187.615456
L 99.11149 187.615456
z
" style="fill: #36715e"></path>
</g>
<g id="patch_13">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 228.523361
L 241.474917 228.523361
L 241.474917 247.774139
L 99.11149 247.774139
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_14">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 288.682044
L 241.94664 288.682044
L 241.94664 307.932823
L 99.11149 307.932823
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_15">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 348.840728
L 254.220128 348.840728
L 254.220128 368.091506
L 99.11149 368.091506
z
" style="fill: #36715e"></path>
</g>
<g id="patch_16">
<path clip-path="url(#p72fff6bd57)" d="M 99.11149 408.999411
L 254.399048 408.999411
L 254.399048 428.25019
L 99.11149 428.25019
z
" style="fill: #36715e"></path>
</g>
<g id="patch_17">
<path d="M 99.11149 458.179135
L 99.11149 18.118365
" style="fill: none; stroke: #000000; stroke-width: 0.8; stroke-linejoin: miter; stroke-linecap: square"></path>
</g>
<g id="patch_18">
<path d="M 99.11149 458.179135
L 427.68 458.179135
" style="fill: none; stroke: #000000; stroke-width: 0.8; stroke-linejoin: miter; stroke-linecap: square"></path>
</g>
<g id="text_15">
<!-- Mémoire du worker Rust -->
<g transform="translate(190.349495 12.118365) scale(0.12 -0.12)">
<defs>
<path d="M 269 3500
L 844 3500
L 1563 769
L 2278 3500
L 2956 3500
L 3675 769
L 4391 3500
L 4966 3500
L 4050 0
L 3372 0
L 2619 2869
L 1863 0
L 1184 0
L 269 3500
z
" id="DejaVuSans-77" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-4d"></use>
<use transform="translate(86.279297 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(147.802734 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(245.214844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(306.396484 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(334.179688 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(373.042969 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(434.566406 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(466.353516 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(529.830078 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(593.208984 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(624.996094 0)" xlink:href="#DejaVuSans-77"></use>
<use transform="translate(706.783203 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(767.964844 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(809.078125 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(863.363281 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(924.886719 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(966 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(997.787109 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(1062.769531 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(1126.148438 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(1178.248047 0)" xlink:href="#DejaVuSans-74"></use>
</g>
</g>
<g id="legend_1">
<g id="patch_19">
<path d="M 254.104062 454.679135
L 422.78 454.679135
Q 424.18 454.679135 424.18 453.279135
L 424.18 433.14976
Q 424.18 431.74976 422.78 431.74976
L 254.104062 431.74976
Q 252.704062 431.74976 252.704062 433.14976
L 252.704062 453.279135
Q 252.704062 454.679135 254.104062 454.679135
z
" style="fill: #ffffff; opacity: 0.8; stroke: #cccccc; stroke-linejoin: miter"></path>
</g>
<g id="patch_20">
<path d="M 255.504062 440.148666
L 269.504062 440.148666
L 269.504062 435.248666
L 255.504062 435.248666
z
" style="fill: #36715e; opacity: 0.32"></path>
</g>
<g id="text_16">
<!-- RSS max échantillonné, démarrage inclus -->
<g transform="translate(275.104062 440.148666) scale(0.07 -0.07)">
<defs>
<path d="M 3425 4513
L 3425 3897
Q 3066 4069 2747 4153
Q 2428 4238 2131 4238
Q 1616 4238 1336 4038
Q 1056 3838 1056 3469
Q 1056 3159 1242 3001
Q 1428 2844 1947 2747
L 2328 2669
Q 3034 2534 3370 2195
Q 3706 1856 3706 1288
Q 3706 609 3251 259
Q 2797 -91 1919 -91
Q 1588 -91 1214 -16
Q 841 59 441 206
L 441 856
Q 825 641 1194 531
Q 1563 422 1919 422
Q 2459 422 2753 634
Q 3047 847 3047 1241
Q 3047 1584 2836 1778
Q 2625 1972 2144 2069
L 1759 2144
Q 1053 2284 737 2584
Q 422 2884 422 3419
Q 422 4038 858 4394
Q 1294 4750 2059 4750
Q 2388 4750 2728 4690
Q 3069 4631 3425 4513
z
" id="DejaVuSans-53" transform="scale(0.015625)"></path>
<path d="M 3513 3500
L 2247 1797
L 3578 0
L 2900 0
L 1881 1375
L 863 0
L 184 0
L 1544 1831
L 300 3500
L 978 3500
L 1906 2253
L 2834 3500
L 3513 3500
z
" id="DejaVuSans-78" transform="scale(0.015625)"></path>
<path d="M 3513 2113
L 3513 0
L 2938 0
L 2938 2094
Q 2938 2591 2744 2837
Q 2550 3084 2163 3084
Q 1697 3084 1428 2787
Q 1159 2491 1159 1978
L 1159 0
L 581 0
L 581 4863
L 1159 4863
L 1159 2956
Q 1366 3272 1645 3428
Q 1925 3584 2291 3584
Q 2894 3584 3203 3211
Q 3513 2838 3513 2113
z
" id="DejaVuSans-68" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-52"></use>
<use transform="translate(69.482422 0)" xlink:href="#DejaVuSans-53"></use>
<use transform="translate(132.958984 0)" xlink:href="#DejaVuSans-53"></use>
<use transform="translate(196.435547 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(228.222656 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(325.634766 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(386.914062 0)" xlink:href="#DejaVuSans-78"></use>
<use transform="translate(446.09375 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(477.880859 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(539.404297 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(594.384766 0)" xlink:href="#DejaVuSans-68"></use>
<use transform="translate(657.763672 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(719.042969 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(782.421875 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(821.630859 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(849.414062 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(877.197266 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(904.980469 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(966.162109 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1029.541016 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1092.919922 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(1154.443359 0)" xlink:href="#DejaVuSans-2c"></use>
<use transform="translate(1186.230469 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1218.017578 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(1281.494141 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(1343.017578 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(1440.429688 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1501.708984 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(1541.072266 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(1582.185547 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1643.464844 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(1706.941406 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1768.464844 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1800.251953 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(1828.035156 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1891.414062 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(1946.394531 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1974.177734 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(2037.556641 0)" xlink:href="#DejaVuSans-73"></use>
</g>
</g>
<g id="patch_21">
<path d="M 255.504062 450.423354
L 269.504062 450.423354
L 269.504062 445.523354
L 255.504062 445.523354
z
" style="fill: #36715e"></path>
</g>
<g id="text_17">
<!-- Allocations demandées vivantes à la fin -->
<g transform="translate(275.104062 450.423354) scale(0.07 -0.07)">
<defs>
<path d="M 191 3500
L 800 3500
L 1894 563
L 2988 3500
L 3597 3500
L 2284 0
L 1503 0
L 191 3500
z
" id="DejaVuSans-76" transform="scale(0.015625)"></path>
<path d="M 2194 1759
Q 1497 1759 1228 1600
Q 959 1441 959 1056
Q 959 750 1161 570
Q 1363 391 1709 391
Q 2188 391 2477 730
Q 2766 1069 2766 1631
L 2766 1759
L 2194 1759
z
M 3341 1997
L 3341 0
L 2766 0
L 2766 531
Q 2569 213 2275 61
Q 1981 -91 1556 -91
Q 1019 -91 701 211
Q 384 513 384 1019
Q 384 1609 779 1909
Q 1175 2209 1959 2209
L 2766 2209
L 2766 2266
Q 2766 2663 2505 2880
Q 2244 3097 1772 3097
Q 1472 3097 1187 3025
Q 903 2953 641 2809
L 641 3341
Q 956 3463 1253 3523
Q 1550 3584 1831 3584
Q 2591 3584 2966 3190
Q 3341 2797 3341 1997
z
M 1403 5119
L 2284 3950
L 1806 3950
L 787 5119
L 1403 5119
z
" id="DejaVuSans-e0" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-41"></use>
<use transform="translate(68.408203 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(96.191406 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(123.974609 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(185.15625 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(240.136719 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(301.416016 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(340.625 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(368.408203 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(429.589844 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(492.96875 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(545.068359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(576.855469 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(640.332031 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(701.855469 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(799.267578 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(860.546875 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(923.925781 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(987.402344 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(1048.925781 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1110.449219 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(1162.548828 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1194.335938 0)" xlink:href="#DejaVuSans-76"></use>
<use transform="translate(1253.515625 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(1281.298828 0)" xlink:href="#DejaVuSans-76"></use>
<use transform="translate(1340.478516 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1401.757812 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1465.136719 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(1504.345703 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1565.869141 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(1617.96875 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1649.755859 0)" xlink:href="#DejaVuSans-e0"></use>
<use transform="translate(1711.035156 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1742.822266 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1770.605469 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1831.884766 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1863.671875 0)" xlink:href="#DejaVuSans-66"></use>
<use transform="translate(1898.876953 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(1926.660156 0)" xlink:href="#DejaVuSans-6e"></use>
</g>
</g>
</g>
</g>
<g id="axes_2">
<g id="patch_22">
<path d="M 532.43125 458.179135
L 860.99976 458.179135
L 860.99976 18.118365
L 532.43125 18.118365
z
" style="fill: #ffffff"></path>
</g>
<g id="matplotlib.axis_3">
<g id="xtick_7">
<g id="line2d_20">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 458.179135
L 532.43125 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_21">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_18">
<!-- 0.0 -->
<g transform="translate(526.07 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 684 794
L 1344 794
L 1344 0
L 684 0
L 684 794
z
" id="DejaVuSans-2e" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-30"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_8">
<g id="line2d_22">
<path clip-path="url(#p330c0c5c58)" d="M 576.238454 458.179135
L 576.238454 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_23">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="576.238454" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_19">
<!-- 2.5 -->
<g transform="translate(569.877204 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-35"></use>
</g>
</g>
</g>
<g id="xtick_9">
<g id="line2d_24">
<path clip-path="url(#p330c0c5c58)" d="M 620.045658 458.179135
L 620.045658 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_25">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="620.045658" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_20">
<!-- 5.0 -->
<g transform="translate(613.684408 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-35"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_10">
<g id="line2d_26">
<path clip-path="url(#p330c0c5c58)" d="M 663.852862 458.179135
L 663.852862 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_27">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="663.852862" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_21">
<!-- 7.5 -->
<g transform="translate(657.491612 471.257885) scale(0.08 -0.08)">
<defs>
<path d="M 525 4666
L 3525 4666
L 3525 4397
L 1831 0
L 1172 0
L 2766 4134
L 525 4134
L 525 4666
z
" id="DejaVuSans-37" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-37"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-35"></use>
</g>
</g>
</g>
<g id="xtick_11">
<g id="line2d_28">
<path clip-path="url(#p330c0c5c58)" d="M 707.660066 458.179135
L 707.660066 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_29">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="707.660066" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_22">
<!-- 10.0 -->
<g transform="translate(698.753816 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_12">
<g id="line2d_30">
<path clip-path="url(#p330c0c5c58)" d="M 751.46727 458.179135
L 751.46727 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_31">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="751.46727" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_23">
<!-- 12.5 -->
<g transform="translate(742.56102 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-32"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-35"></use>
</g>
</g>
</g>
<g id="xtick_13">
<g id="line2d_32">
<path clip-path="url(#p330c0c5c58)" d="M 795.274474 458.179135
L 795.274474 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_33">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="795.274474" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_24">
<!-- 15.0 -->
<g transform="translate(786.368224 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-35"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-30"></use>
</g>
</g>
</g>
<g id="xtick_14">
<g id="line2d_34">
<path clip-path="url(#p330c0c5c58)" d="M 839.081677 458.179135
L 839.081677 18.118365
" style="fill: none; stroke: #b0b0b0; stroke-opacity: 0.16; stroke-width: 0.8; stroke-linecap: square"></path>
</g>
<g id="line2d_35">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="839.081677" xlink:href="#m0b1b71aa5a" y="458.179135"></use>
</g>
</g>
<g id="text_25">
<!-- 17.5 -->
<g transform="translate(830.175427 471.257885) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-37"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-2e"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-35"></use>
</g>
</g>
</g>
<g id="text_26">
<!-- % d’un cœur logique · moyenne de la phase -->
<g transform="translate(585.870974 484.520072) scale(0.1 -0.1)">
<defs>
<path d="M 4653 2053
Q 4381 2053 4226 1822
Q 4072 1591 4072 1178
Q 4072 772 4226 539
Q 4381 306 4653 306
Q 4919 306 5073 539
Q 5228 772 5228 1178
Q 5228 1588 5073 1820
Q 4919 2053 4653 2053
z
M 4653 2450
Q 5147 2450 5437 2106
Q 5728 1763 5728 1178
Q 5728 594 5436 251
Q 5144 -91 4653 -91
Q 4153 -91 3862 251
Q 3572 594 3572 1178
Q 3572 1766 3864 2108
Q 4156 2450 4653 2450
z
M 1428 4353
Q 1159 4353 1004 4120
Q 850 3888 850 3481
Q 850 3069 1003 2837
Q 1156 2606 1428 2606
Q 1700 2606 1854 2837
Q 2009 3069 2009 3481
Q 2009 3884 1853 4118
Q 1697 4353 1428 4353
z
M 4250 4750
L 4750 4750
L 1831 -91
L 1331 -91
L 4250 4750
z
M 1428 4750
Q 1922 4750 2215 4408
Q 2509 4066 2509 3481
Q 2509 2891 2217 2550
Q 1925 2209 1428 2209
Q 931 2209 642 2551
Q 353 2894 353 3481
Q 353 4063 643 4406
Q 934 4750 1428 4750
z
" id="DejaVuSans-25" transform="scale(0.015625)"></path>
<path d="M 813 4666
L 1472 4666
L 1472 4191
L 959 3194
L 556 3194
L 813 4191
L 813 4666
z
" id="DejaVuSans-2019" transform="scale(0.015625)"></path>
<path d="M 5631 2063
Q 5625 2538 5369 2817
Q 5113 3097 4684 3097
Q 4206 3097 3917 2825
Q 3628 2553 3584 2059
L 5631 2063
z
M 6209 1894
L 6209 1613
L 3566 1613
Q 3603 1019 3922 708
Q 4241 397 4813 397
Q 5144 397 5456 478
Q 5769 559 6075 722
L 6075 178
Q 5763 47 5438 -22
Q 5113 -91 4781 -91
Q 4281 -91 3903 81
Q 3525 253 3272 594
Q 3050 250 2723 79
Q 2397 -91 1959 -91
Q 1206 -91 779 398
Q 353 888 353 1747
Q 353 2609 779 3096
Q 1206 3584 1959 3584
Q 2397 3584 2726 3411
Q 3056 3238 3263 2900
Q 3506 3234 3868 3409
Q 4231 3584 4678 3584
Q 5384 3584 5796 3129
Q 6209 2675 6209 1894
z
M 1959 3097
Q 1497 3097 1228 2736
Q 959 2375 959 1747
Q 959 1119 1226 758
Q 1494 397 1959 397
Q 2419 397 2687 759
Q 2956 1122 2956 1747
Q 2956 2369 2687 2733
Q 2419 3097 1959 3097
z
" id="DejaVuSans-153" transform="scale(0.015625)"></path>
<path d="M 2059 -325
Q 1816 -950 1584 -1140
Q 1353 -1331 966 -1331
L 506 -1331
L 506 -850
L 844 -850
Q 1081 -850 1212 -737
Q 1344 -625 1503 -206
L 1606 56
L 191 3500
L 800 3500
L 1894 763
L 2988 3500
L 3597 3500
L 2059 -325
z
" id="DejaVuSans-79" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-25"></use>
<use transform="translate(95.019531 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(126.806641 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(190.283203 0)" xlink:href="#DejaVuSans-2019"></use>
<use transform="translate(222.070312 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(285.449219 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(348.828125 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(380.615234 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(435.595703 0)" xlink:href="#DejaVuSans-153"></use>
<use transform="translate(537.890625 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(601.269531 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(642.382812 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(674.169922 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(701.953125 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(763.134766 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(826.611328 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(854.394531 0)" xlink:href="#DejaVuSans-71"></use>
<use transform="translate(917.871094 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(981.25 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1042.773438 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1074.560547 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(1106.347656 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1138.134766 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(1235.546875 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(1296.728516 0)" xlink:href="#DejaVuSans-79"></use>
<use transform="translate(1355.908203 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1417.431641 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1480.810547 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1544.189453 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1605.712891 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1637.5 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(1700.976562 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(1762.5 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1794.287109 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1822.070312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1883.349609 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1915.136719 0)" xlink:href="#DejaVuSans-70"></use>
<use transform="translate(1978.613281 0)" xlink:href="#DejaVuSans-68"></use>
<use transform="translate(2041.992188 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(2103.271484 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(2155.371094 0)" xlink:href="#DejaVuSans-65"></use>
</g>
</g>
</g>
<g id="matplotlib.axis_4">
<g id="ytick_8">
<g id="line2d_36">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="57.672699"></use>
</g>
</g>
<g id="text_27">
<!-- 2 maisons -->
<g transform="translate(484.58125 56.680824) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(95.410156 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(192.822266 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(254.101562 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(281.884766 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(333.984375 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(395.166016 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(458.544922 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- broker partagé · RAM -->
<g transform="translate(440.70125 66.023074) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(352.230469 0)" xlink:href="#DejaVuSans-70"></use>
<use transform="translate(415.707031 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(476.986328 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(518.099609 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(557.308594 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(618.587891 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(682.064453 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(743.587891 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(775.375 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(807.162109 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(838.949219 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(904.431641 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(972.839844 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_9">
<g id="line2d_37">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="117.831383"></use>
</g>
</g>
<g id="text_28">
<!-- 20 maisons -->
<g transform="translate(479.49125 116.839508) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- broker partagé · RAM -->
<g transform="translate(440.70125 126.181758) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(352.230469 0)" xlink:href="#DejaVuSans-70"></use>
<use transform="translate(415.707031 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(476.986328 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(518.099609 0)" xlink:href="#DejaVuSans-74"></use>
<use transform="translate(557.308594 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(618.587891 0)" xlink:href="#DejaVuSans-67"></use>
<use transform="translate(682.064453 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(743.587891 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(775.375 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(807.162109 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(838.949219 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(904.431641 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(972.839844 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_10">
<g id="line2d_38">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="177.990066"></use>
</g>
</g>
<g id="text_29">
<!-- 20 maisons -->
<g transform="translate(479.49125 177.158191) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- brokers isolés · RAM -->
<g transform="translate(445.24625 186.116441) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(372.542969 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(404.330078 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(432.113281 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(484.212891 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(545.394531 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(573.177734 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(634.701172 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(686.800781 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(718.587891 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(750.375 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(782.162109 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(847.644531 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(916.052734 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_11">
<g id="line2d_39">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="238.14875"></use>
</g>
</g>
<g id="text_30">
<!-- 20 maisons -->
<g transform="translate(479.49125 237.156875) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- brokers isolés · disque -->
<g transform="translate(436.32 246.499125) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-62"></use>
<use transform="translate(63.476562 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(102.339844 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(163.521484 0)" xlink:href="#DejaVuSans-6b"></use>
<use transform="translate(217.806641 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(279.330078 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(320.443359 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(372.542969 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(404.330078 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(432.113281 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(484.212891 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(545.394531 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(573.177734 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(634.701172 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(686.800781 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(718.587891 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(750.375 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(782.162109 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(845.638672 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(873.421875 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(925.521484 0)" xlink:href="#DejaVuSans-71"></use>
<use transform="translate(988.998047 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(1052.376953 0)" xlink:href="#DejaVuSans-65"></use>
</g>
</g>
</g>
<g id="ytick_12">
<g id="line2d_40">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="298.307434"></use>
</g>
</g>
<g id="text_31">
<!-- 20 maisons -->
<g transform="translate(479.49125 297.475559) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- rafale · disque -->
<g transform="translate(468.20875 306.433809) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-72"></use>
<use transform="translate(41.113281 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(102.392578 0)" xlink:href="#DejaVuSans-66"></use>
<use transform="translate(137.597656 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(198.876953 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(226.660156 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(288.183594 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(319.970703 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(351.757812 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(383.544922 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(447.021484 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(474.804688 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(526.904297 0)" xlink:href="#DejaVuSans-71"></use>
<use transform="translate(590.380859 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(653.759766 0)" xlink:href="#DejaVuSans-65"></use>
</g>
</g>
</g>
<g id="ytick_13">
<g id="line2d_41">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="358.466117"></use>
</g>
</g>
<g id="text_32">
<!-- 20 maisons -->
<g transform="translate(479.49125 357.634242) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- rafale · RAM -->
<g transform="translate(477.135 366.592492) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-72"></use>
<use transform="translate(41.113281 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(102.392578 0)" xlink:href="#DejaVuSans-66"></use>
<use transform="translate(137.597656 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(198.876953 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(226.660156 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(288.183594 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(319.970703 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(351.757812 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(383.544922 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(449.027344 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(517.435547 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
<g id="ytick_14">
<g id="line2d_42">
<g>
<use style="stroke: #000000; stroke-width: 0.8" x="532.43125" xlink:href="#m3241008d93" y="418.624801"></use>
</g>
</g>
<g id="text_33">
<!-- 20 maisons -->
<g transform="translate(479.49125 417.792926) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-32"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(159.033203 0)" xlink:href="#DejaVuSans-6d"></use>
<use transform="translate(256.445312 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(317.724609 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(345.507812 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(397.607422 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(458.789062 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(522.167969 0)" xlink:href="#DejaVuSans-73"></use>
</g>
<!-- 120 secondes · RAM -->
<g transform="translate(444.755 426.751176) scale(0.08 -0.08)">
<use xlink:href="#DejaVuSans-31"></use>
<use transform="translate(63.623047 0)" xlink:href="#DejaVuSans-32"></use>
<use transform="translate(127.246094 0)" xlink:href="#DejaVuSans-30"></use>
<use transform="translate(190.869141 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(222.65625 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(274.755859 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(336.279297 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(391.259766 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(452.441406 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(515.820312 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(579.296875 0)" xlink:href="#DejaVuSans-65"></use>
<use transform="translate(640.820312 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(692.919922 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(724.707031 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(756.494141 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(788.28125 0)" xlink:href="#DejaVuSans-52"></use>
<use transform="translate(853.763672 0)" xlink:href="#DejaVuSans-41"></use>
<use transform="translate(922.171875 0)" xlink:href="#DejaVuSans-4d"></use>
</g>
</g>
</g>
</g>
<g id="patch_23">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 38.121127
L 541.541231 38.121127
L 541.541231 77.224272
L 532.43125 77.224272
z
" style="fill: #36715e"></path>
</g>
<g id="patch_24">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 98.279811
L 845.35364 98.279811
L 845.35364 137.382955
L 532.43125 137.382955
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_25">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 158.438494
L 614.937776 158.438494
L 614.937776 197.541639
L 532.43125 197.541639
z
" style="fill: #36715e"></path>
</g>
<g id="patch_26">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 218.597178
L 651.666447 218.597178
L 651.666447 257.700322
L 532.43125 257.700322
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_27">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 278.755861
L 720.012259 278.755861
L 720.012259 317.859006
L 532.43125 317.859006
z
" style="fill: #a46d35"></path>
</g>
<g id="patch_28">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 338.914545
L 684.945215 338.914545
L 684.945215 378.017689
L 532.43125 378.017689
z
" style="fill: #36715e"></path>
</g>
<g id="patch_29">
<path clip-path="url(#p330c0c5c58)" d="M 532.43125 399.073228
L 630.40747 399.073228
L 630.40747 438.176373
L 532.43125 438.176373
z
" style="fill: #36715e"></path>
</g>
<g id="patch_30">
<path d="M 532.43125 458.179135
L 532.43125 18.118365
" style="fill: none; stroke: #000000; stroke-width: 0.8; stroke-linejoin: miter; stroke-linecap: square"></path>
</g>
<g id="patch_31">
<path d="M 532.43125 458.179135
L 860.99976 458.179135
" style="fill: none; stroke: #000000; stroke-width: 0.8; stroke-linejoin: miter; stroke-linecap: square"></path>
</g>
<g id="text_34">
<!-- CPU · brun = scénario non validé -->
<g transform="translate(597.520505 12.118365) scale(0.12 -0.12)">
<defs>
<path d="M 4122 4306
L 4122 3641
Q 3803 3938 3442 4084
Q 3081 4231 2675 4231
Q 1875 4231 1450 3742
Q 1025 3253 1025 2328
Q 1025 1406 1450 917
Q 1875 428 2675 428
Q 3081 428 3442 575
Q 3803 722 4122 1019
L 4122 359
Q 3791 134 3420 21
Q 3050 -91 2638 -91
Q 1578 -91 968 557
Q 359 1206 359 2328
Q 359 3453 968 4101
Q 1578 4750 2638 4750
Q 3056 4750 3426 4639
Q 3797 4528 4122 4306
z
" id="DejaVuSans-43" transform="scale(0.015625)"></path>
<path d="M 1259 4147
L 1259 2394
L 2053 2394
Q 2494 2394 2734 2622
Q 2975 2850 2975 3272
Q 2975 3691 2734 3919
Q 2494 4147 2053 4147
L 1259 4147
z
M 628 4666
L 2053 4666
Q 2838 4666 3239 4311
Q 3641 3956 3641 3272
Q 3641 2581 3239 2228
Q 2838 1875 2053 1875
L 1259 1875
L 1259 0
L 628 0
L 628 4666
z
" id="DejaVuSans-50" transform="scale(0.015625)"></path>
<path d="M 556 4666
L 1191 4666
L 1191 1831
Q 1191 1081 1462 751
Q 1734 422 2344 422
Q 2950 422 3222 751
Q 3494 1081 3494 1831
L 3494 4666
L 4128 4666
L 4128 1753
Q 4128 841 3676 375
Q 3225 -91 2344 -91
Q 1459 -91 1007 375
Q 556 841 556 1753
L 556 4666
z
" id="DejaVuSans-55" transform="scale(0.015625)"></path>
<path d="M 678 2906
L 4684 2906
L 4684 2381
L 678 2381
L 678 2906
z
M 678 1631
L 4684 1631
L 4684 1100
L 678 1100
L 678 1631
z
" id="DejaVuSans-3d" transform="scale(0.015625)"></path>
</defs>
<use xlink:href="#DejaVuSans-43"></use>
<use transform="translate(69.824219 0)" xlink:href="#DejaVuSans-50"></use>
<use transform="translate(130.126953 0)" xlink:href="#DejaVuSans-55"></use>
<use transform="translate(203.320312 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(235.107422 0)" xlink:href="#DejaVuSans-b7"></use>
<use transform="translate(266.894531 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(298.681641 0)" xlink:href="#DejaVuSans-62"></use>
<use transform="translate(362.158203 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(403.271484 0)" xlink:href="#DejaVuSans-75"></use>
<use transform="translate(466.650391 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(530.029297 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(561.816406 0)" xlink:href="#DejaVuSans-3d"></use>
<use transform="translate(645.605469 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(677.392578 0)" xlink:href="#DejaVuSans-73"></use>
<use transform="translate(729.492188 0)" xlink:href="#DejaVuSans-63"></use>
<use transform="translate(784.472656 0)" xlink:href="#DejaVuSans-e9"></use>
<use transform="translate(845.996094 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(909.375 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(970.654297 0)" xlink:href="#DejaVuSans-72"></use>
<use transform="translate(1011.767578 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(1039.550781 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(1100.732422 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1132.519531 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1195.898438 0)" xlink:href="#DejaVuSans-6f"></use>
<use transform="translate(1257.080078 0)" xlink:href="#DejaVuSans-6e"></use>
<use transform="translate(1320.458984 0)" xlink:href="#DejaVuSans-20"></use>
<use transform="translate(1352.246094 0)" xlink:href="#DejaVuSans-76"></use>
<use transform="translate(1411.425781 0)" xlink:href="#DejaVuSans-61"></use>
<use transform="translate(1472.705078 0)" xlink:href="#DejaVuSans-6c"></use>
<use transform="translate(1500.488281 0)" xlink:href="#DejaVuSans-69"></use>
<use transform="translate(1528.271484 0)" xlink:href="#DejaVuSans-64"></use>
<use transform="translate(1591.748047 0)" xlink:href="#DejaVuSans-e9"></use>
</g>
</g>
</g>
</g>
<defs>
<clippath id="p72fff6bd57">
<rect height="440.06077" width="328.56851" x="99.11149" y="18.118365"></rect>
</clippath>
<clippath id="p330c0c5c58">
<rect height="440.06077" width="328.56851" x="532.43125" y="18.118365"></rect>
</clippath>
</defs>
</svg>

### Le nombre de valeurs n’explique pas tout le coût

À raison d’un Sample de 32 octets par point, les 31 540 emplacements représentent environ 0,96 Mio,
hors clés, index, fiches, catalogues et allocations. Pourtant le scénario RAM utilise 275,21 Mio d’allocations demandées vivantes.
Le banc conserve plusieurs représentations JSON, les métadonnées de projection, les fiches du Hub, les payloads retained et les buffers.
Il reste loin d’un cœur compact qui ne garderait que ses valeurs.

Les 31 250 retained représentent 38,31 Mio de payloads logiques,
dont 20,46 Mio de descriptions.
Le mode disque déplace environ 20,46 Mio de descriptions hors du stockage RAM du broker.
Les métadonnées JSON de House restent en mémoire. Le compteur vivant baisse dans cette mesure ; **aucune baisse globale de RSS ou de CPU n’est démontrée par ces passages disque non validés**.

Le RSS et les allocations demandées ne s’additionnent pas. Ce sont des comptabilités différentes ; certaines pages demandées peuvent ne pas être résidentes,
et le RSS inclut aussi d’autres pages. La forte baisse du RSS au fil d’une fenêtre ne prouve pas que le modèle a supprimé ses données : les compteurs et points restent chargés.

### Générateur compté séparément

Le passage dédié mesure le générateur Rust et ses abonnés de contrôle : maximum RSS échantillonné
59,41 Mio, CPU 1,05 % d’un cœur sur 48,5 s.
Cette fenêtre inclut son démarrage et le vidage ; elle n’est pas identique à la phase worker. Ces coûts ne sont pas inclus dans les chiffres du worker.

### Ce qui reste à optimiser

- Mesurer un profil de tas par catégorie avant de ventiler précisément les centaines de Mio.

- Réduire les copies de descriptions et de fiches JSON ; conserver une représentation canonique froide au lieu de promettre que toutes les métadonnées sont déjà sorties de RAM.

- Limiter chaque abonnement de pont à sa maison pour éviter la diffusion des états des vingt maisons vers tous les ponts ; cette amélioration n’est pas livrée ici.

- Conserver les bornes et définir les budgets par maison et globalement avant une architecture à vingt maisons.

- Ne pas attribuer ce coût aux seuls textes sélectionnés : les enums sont déjà codées, tandis que les enveloppes et les descriptions dominent encore ce banc.

Les pics observés dépassent 512 Mio dans certains passages. Cela ne valide pas vingt maisons sur une box de 512 Mio.
Les budgets de production en pages anonymes et les fonctions réellement déployées restent à mesurer sur la cible.

<a id="workflows"></a>

## 03 · Workflows réellement exécutés, sorties simulées

- Température passant au-dessus de 22 °C et maintenue une seconde → mode « comfort » → attente d’une seconde → commande du point de sortie synthétique.

- Ouverture passant de faux à vrai → notification locale au Hub → commande d’une seconde sortie synthétique.

Chaque copie possède ses graphes propres, approuvés uniquement dans le Hub éphémère du banc. Toutes les entrées viennent du faux statestream par le vrai pont ;
le module de workflows ne les écrit pas directement dans le Hub. Les sorties n’ont aucun pilote physique ni route externe.

| Scénario | Graphes | Seuil : terminé / attendu | Ouverture : terminé / attendu | Commandes simulées | p95 seuil / ouverture | Échecs / pertes des observateurs |
| --- | --- | --- | --- | --- | --- | --- |
| Contrôle initial corrigé · 2 maisons | 4 | 2 / 2 | 2 / 2 | 4 | 1 001 / 0 ms | 0 messages perdus par observateurs : 0 / 0 |
| 2 maisons · broker partagé · RAM | 4 | 4 / 4 | 4 / 4 | 8 | 1 002 / 0 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · broker partagé · RAM | 40 | 24 / 60 | 24 / 60 | 48 | 1 366 / 1 ms | 0 messages perdus par observateurs : 0 / 23804 |
| 20 maisons · brokers isolés · RAM | 40 | 60 / 60 | 60 / 60 | 120 | 1 033 / 3 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · brokers isolés · disque | 40 | 60 / 60 | 60 / 60 | 120 | 1 003 / 4 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · rafale · disque | 40 | 60 / 60 | 60 / 60 | 120 | 1 002 / 4 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · rafale · RAM | 40 | 60 / 60 | 60 / 60 | 120 | 1 005 / 4 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · 120 secondes · RAM | 40 | 200 / 200 | 200 / 200 | 400 | 1 004 / 5 ms | 0 messages perdus par observateurs : 0 / 0 |
| 20 maisons · mesure du générateur · RAM | 40 | 60 / 60 | 60 / 60 | 120 | 1 005 / 3 ms | 0 messages perdus par observateurs : 0 / 0 |

Sur les 120 secondes : 200 runs seuil et
200 runs ouverture terminés, pour les mêmes effectifs attendus.
L’oracle vérifie aussi les deux compteurs de commandes, les notifications, les pertes des observateurs, le nombre de sessions, les vagues réellement émises et la cadence minimale.
Zéro vague ne peut pas être accepté comme zéro exécution correcte.

Le p95 est celui de la durée des graphes terminés, fenêtre bornée à 512 échantillons.
Le seuil inclut l’attente explicite d’une seconde dans le graphe ; le maintien préalable d’une seconde est avant le début du run.
Ce n’est ni une latence physique ni le délai complet depuis l’émission MQTT. Les échos du broker ne constituent pas une réponse d’appareil.

Le mode de contrôle est du texte. Un test du vrai moteur montre qu’un EnumCode ne satisfait pas un littéral textuel « comfort » :
la résolution catalogue/code des conditions reste à compléter. Le banc ne prétend pas valider tous les nœuds, imports HA, conditions négatives, reprises ou workflows de production.

<a id="limites"></a>

## 04 · Échecs conservés et conditions de suite

### Broker partagé à vingt maisons : non validé

Le passage atteint 13 154 topics retained et rencontre des déconnexions,
dont des demandes de resynchronisation retained. Il ne délivre que 24 runs seuil et
24 runs ouverture sur 60 attendus de chaque.
Des événements sont également perdus par l’observateur de notices. La charge n’est pas correctement servie.

```text
{"client disconnected": 69, "client disconnected for retained resynchronization": 8}
```

Les files de sortie sont bornées à 128 livraisons. Les abonnements actuels des ponts couvrent toutes les maisons :
leur diffusion croisée est un facteur de surcharge plausible, à isoler par une correction puis une nouvelle mesure.
Le test ne prouve pas que le plafond de 16 384 topics est la cause de chaque déconnexion observée.

Indépendamment de ces déconnexions, la cible complète exige 31 250 topics et
38,31 Mio de payloads logiques, au-delà des limites globales actuelles de 16 384 topics et 32 Mio.
Les plafonds n’ont pas été relevés pour faire passer le test. Les vingt brokers isolés sont une configuration de comparaison, pas une migration de production décidée.

### Disque : résultats fonctionnels partiels, initialisation fragile

Les quarante workflows terminent leurs runs attendus dans les passages disque,
mais le nominal rencontre des déconnexions ({"client disconnected": 3, "client disconnected for retained resynchronization": 1}) et la rafale une erreur d’envoi de description.
Ils sont donc marqués non validés malgré leurs comptes de workflows complets.
Il faut qualifier l’initialisation, la contre-pression et les reconnexions avant de les présenter comme aussi robustes que le scénario RAM.

### Portée temporelle et fonctionnelle

Le suivi long dure deux minutes, pas plusieurs jours : il montre une mémoire demandée restant du même ordre,
sans prouver l’absence de fuite durable. Les exemples sont des exports historiques expurgés ; ils ne contiennent pas toute la distribution de titres musicaux,
les vidéos/caméras, toutes les métadonnées dynamiques ni la découverte complète de contrats de commandes.
Les canaux d’état sont testés ; les actions HA volet/chauffe-eau/Apple TV ne deviennent pas raccordées par ce banc.

Aucune commande réelle de volet n’a été envoyée. La règle RTS reste inchangée : dernier ordre et état observé sont distincts ; aucune position finale n’est inventée.

<a id="preuves"></a>

## 05 · Preuves et reproduction

[Résultats bruts agrégés de tous les scénarios](../../preuves/documents/proposition/analyse/v6/charge-resultats.json) ·
[Premier contrôle en échec, conservé](../../preuves/documents/proposition/analyse/v6/charge-initial-echec.json) ·
[Protocole](../../preuves/documents/proposition/analyse/v6/charge-protocole.md) · [Empreintes et contrôles](../../preuves/documents/proposition/analyse/v6/charge-empreintes.json) ·
[Graphique exportable](../../preuves/documents/proposition/analyse/v6/charge-ressources.svg).

Le premier contrôle envoyait 24 °C avec un seuil strictement supérieur à 24 °C : le moteur ne déclenchait pas ce scénario.
Le banc a été corrigé à 22 °C et son test vérifie maintenant que la valeur envoyée dépasse bien le seuil.
L’échec initial n’a pas été effacé. La reprise conserve les résultats du même binaire et des mêmes exports hors ligne.

```text
python3 tests/experiments/mqtt-live-probe/run-load.py
# Sources privées hors dépôt ; aucun secret MQTT.
# RUSTUP_TOOLCHAIN=1.99.1, deux jobs, compilation release.
# --exports <répertoire> permet de choisir les deux exports.
# Les résultats du même binaire/jeu d’entrées sont repris.
```

Sources : [superviseur et worker](../../../../tests/experiments/mqtt-live-probe/src/load_test.rs),
[fixtures synthétiques](../../../../tests/experiments/mqtt-live-probe/src/load_fixture.rs),
[transport source](../../../../tests/experiments/mqtt-live-probe/src/load_wire.rs),
[graphes et sorties](../../../../tests/experiments/mqtt-live-probe/src/load_workflows.rs),
[broker réel et bornes](../../../../tests/experiments/mqtt-live-probe/src/gateway_runtime/broker.rs).
La validation de compilation, les tests ciblés et les contrôles finaux sont consignés dans les empreintes.

Aucune donnée de maison, identité native, adresse réseau privée ou secret n’est joint. Les résultats sont des observations de ce banc sur le poste macOS ARM64, pas une parité complète avec vingt instances Home Assistant.
