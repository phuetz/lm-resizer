# Performances des grosses sorties

Le programme Rust de ce répertoire mesure la capture, les vues, le comptage,
le tee et l'historique. Il utilise Git, `/bin/sh`, `/bin/cat`, `ls` et `find`
sous Linux. Il demande un binaire explicite (`--binary`) et un manifeste
`--build-proof` contenant le message Cargo `compiler-artifact`, la commande de
build et le SHA-256 du binaire. Une empreinte périmée est refusée ; les tests
`tests/perf_provenance.rs` vérifient ce contrat.

Le générateur `python3 bench/public-checks/build-perf-proof.py --output <nouveau-fichier.json>`
reconstruit le binaire release, relève son chemin dans le message Cargo et
enregistre ses empreintes et celles des sources. Il affiche le chemin du binaire
à utiliser avec `--binary` ; passer le fichier créé avec `--build-proof`. Il
refuse d'écraser une preuve et signale si les sources changent pendant le build.
Pour un essai rapide, `--profile debug` est possible, mais les durées debug ne
représentent pas une version release. Aucune durée de l'ancien banc n'est une
mesure de 0.2.7. Le programme Rust est disponible via
`cargo run --release --example perf -- --help`.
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

Pour mesurer les lignes homogènes qui peuvent coûter cher au compteur BPE :
`python3 bench/public-checks/bench-long-lines.py --binary <binaire> --work <nouveau-dossier>`.
Le script vérifie la sortie et les comptes pour `tool-output` et `exec` ; ce
dernier inclut le démarrage de Python comme producteur portable. Les tailles et
le délai maximal sont réglables ; les résultats sont des échantillons, sans
vidage du cache système, et ne décrivent que la machine du banc.

Pour mesurer le parcours réel d'un répertoire plutôt que le rejeu de sa
capture : `python3 bench/public-checks/bench-live-listing.py --binary <binaire>
--directory <répertoire> --work <nouveau-dossier>`. Ce banc Unix alterne l'ordre
des appels `ls -R` et `exec` et refuse un résultat si leurs octets bruts
diffèrent.
