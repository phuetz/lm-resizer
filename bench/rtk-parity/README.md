# Archive du banc avant migration native

Ce répertoire conserve les mesures des premières livraisons. **Les résultats de migration ci-dessous sont historiques ; les contrôles publics disponibles sont indiqués plus bas.** D'autres archives et limites figurent dans le [banc natif](../native/patch-revision.md), la [matrice](../native/matrix.md) et le [document de conception](../native/source-independence.md).

## Résultats historiques sur les 61 captures

| Révision / outil | Médiane économisée, tee compris | Moyenne |
|---|---:|---:|
| Avant comparaison, 48ff72b | 0,00 % | 1,53 % |
| Première livraison 8c72b2b | 0,48 % | 19,54 % |
| Reprise 9ae8c47 | 15,05 % | 30,15 % |
| Ancienne livraison intégrée | 15,81 % | 31,60 % |
| RTK 0.50.0 | 15,81 % | 32,61 % |
| Headroom 0.39.1, API générale | 0,00 % | 1,91 % |

La livraison intégrée comptait 58 égalités strictes, deux adaptations du rappel et une exception TSC. Son contrat 61/61 ne désignait donc pas une égalité stricte de toutes les vues. Le corpus brut et le code du producteur étaient préservés 61/61 ; seuls 52/61 codes étaient identiques à l'oracle. Neuf routes pipe amont retournaient zéro pour un producteur en échec.

La politique d'indication de récupération était mesurée en o200k_base et exigeait 25 % de réduction tee compris. Les faibles réductions restaient récupérables via la liste des archives et les métadonnées JSON. Les durées historiques publiées étaient de 21,24 ms de médiane pour LM, 3,54 ms pour RTK et 501,16 ms pour Headroom (trois répétitions, au moins 64 pour TSC, import Python compris).

Les données détaillées, codes, indications de récupération, échecs et répétitions restent dans [publication.json](publication.json). Les entrées sont dans [corpus.json.gz](corpus.json.gz) ; versions et empreintes dans [reference.json](reference.json). Ces archives ne sont pas retouchées pour leur faire décrire la réécriture native.

## Contrôles disponibles

Le contrôle public de similarité lit l'archive amont épinglée :
`python3 bench/public-checks/ensure_oracle_source.py`, puis
`python3 bench/public-checks/check_source_similarity.py`.

Pour utiliser une archive source RTK téléchargée au préalable, définir
`LM_RESIZER_RTK_SOURCE_ARCHIVE` avec son chemin avant de lancer
`scripts/check-release.sh`. Le contrôle vérifie sa copie temporaire contre
`source_archive_sha256` de `reference.json` avant de mettre à jour
`rtk-parity/source.tar.gz` sous `CARGO_TARGET_DIR` (par défaut `target/`).
Un chemin illisible ou une empreinte
différente arrête le contrôle, même si une archive est déjà en cache.
Sans cette variable, le contrôle vérifie le cache et ne télécharge l’archive
officielle que si le cache est absent.

Les scripts du banc historique ne sont pas distribués. Les fichiers JSON de ce
répertoire restent des preuves datées, pas une mesure de la candidate actuelle.
