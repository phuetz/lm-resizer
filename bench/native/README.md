# Vues natives et archives de mesure

Ce répertoire conserve des résultats historiques de développement. Ils ne
constituent pas des mesures de la candidate 0.2.7 : plusieurs anciens corpus
et scripts de comparaison ne sont pas distribués. Les tests reconnus sortent
maintenant bruts, succès comme échec ; leurs anciens gains ne s'appliquent plus.

## Contrôles reproductibles actuels

Depuis la racine du dépôt, avec un binaire fraîchement compilé :

```sh
python3 scripts/demo.py target/debug/lm-resizer
python3 bench/public-checks/replay-failures.py target/debug/lm-resizer
cargo test --test readme_example --test native_contract --test native_surface
python3 bench/public-checks/ensure_oracle_source.py
python3 bench/public-checks/check_source_similarity.py
```

La démonstration est synthétique et mesure son propre cas. Le tableau du README
et ses tests reçoivent les mêmes captures fournies ; aucune économie globale
ni qualité de décision d'agent n'en découle. L'archive source de comparaison est
vérifiée par SHA-256 ; si elle manque, sa préparation requiert le réseau.

## Documents historiques

- [Matrice de couverture](matrix.md) et [oracle](oracle.json).
- [Reprise de conception et contrôle de similarité](source-independence.md).
- [Codec de patches et ses anciennes mesures](patch-revision.md).
- [Passage aux sorties de tests brutes](test-output-raw-20261015.md).
- [Ancienne livraison Windows](windows-release/delivery.md).

Les rapports JSON conservent leurs empreintes et leurs résultats d'origine.
Une égalité entre la vue et un oracle ne prouve pas la conservation de tous les
faits. Les tests de contrats vérifient séparément octets récupérés et code du
producteur. Les contrôles de similarité restent des alarmes lexicales ciblées,
pas une preuve juridique d'originalité. Les installations signées et chaque
plateforme doivent encore satisfaire la [procédure de publication](../../docs/PUBLICATION.md).
