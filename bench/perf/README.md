# Performances des grosses sorties

Le programme Rust de ce répertoire mesure la capture, les vues, le comptage,
le tee et l'historique. Il utilise Git, `/bin/sh`, `/bin/cat`, `ls` et `find`
sous Linux. Il demande un binaire explicite (`--binary`) et un manifeste
`--build-proof` contenant le message Cargo `compiler-artifact`, la commande de
build et le SHA-256 du binaire. Une empreinte périmée est refusée ; les tests
`tests/perf_provenance.rs` vérifient ce contrat.

Les anciens scripts Python de préparation et leurs résultats ne sont pas
fournis. Aucune durée de cet ancien banc n'est une mesure de 0.2.7. Le programme
Rust reste disponible via `cargo run --release --example perf -- --help`.
Les sources TypeScript utilisées sont épinglées dans `run.rs` ; fournir un
checkout avec `--repo` pour éviter son téléchargement. Les gros listings sont
des répétitions synthétiques de captures réelles et doivent être décrits ainsi.

Le dossier de résultats doit être nouveau. Les sorties texte, JSON, codes de
retour et empreintes sont conservés. Les comptes exacts et les estimations sont
distincts. Comparer hors compilation ou tests concurrents, sans prétendre à des
caches système vidés. Une comparaison `--before` impose des vues identiques ;
elle ne convient pas à un changement volontaire de format.

Pour une démonstration actuelle plus courte :
`python3 scripts/demo.py <binaire>` et `cargo test --test readme_example`.
Ce sont des contrôles sur les captures fournies, pas une mesure de latence
universelle ni de facturation d'un fournisseur.
