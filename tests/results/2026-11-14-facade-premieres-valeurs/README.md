# Ancien oracle des premières valeurs — 14 novembre 2026

Archive des octets du banc avant révision P1/P2/P3. Cet oracle comparait le premier reçu à la constante initiale de chacune des 489 clés. Il reste rouge ; le contrat QoS 0 ne garantit pas la livraison de ce premier échantillon.

Commande : `cargo test --locked -p moli-os --test modules_compatibility demo_facade -- --nocapture` dans `moli150-dev:icu-full`, CPU2/RAM6G/hors réseau. Reçus immuables hors dépôt : `full-bb5c2df-1794675596355000000` et `first-value-sequential-one-bb5c2df-1794676569499028000`, dans `~/tmp/moli-v7-147b/`, et copies dans les gels datés.

Le cas séquentiel groupé confirme un refus local de la rafale initiale, puis réception d’un échantillon plus récent. Les manquants et autres pertes ne sont pas réattribués au journal sans preuve de leur propre exécution.

La décision du propriétaire maintient le contrat v1 : #147 prouve les propriétés de façade ; la complétude d’une maison et sa charge restent non acquises pour #148. Cette archive n’est pas un test réussi ni une garantie d’installation.
