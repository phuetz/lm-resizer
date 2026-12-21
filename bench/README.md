# Démonstration publiée et banc local

Les fichiers suivis [RAPPORT.md](RAPPORT.md) et [resultats.json](resultats.json)
décrivent uniquement la démonstration synthétique de `scripts/demo.py`.
Pour la reproduire depuis la racine du dépôt, lancez `cargo build --locked`
puis `python3 scripts/demo.py target/debug/lm-resizer`. L’ancien classement
a été retiré lorsque les lanceurs de tests ont commencé à restituer le texte
brut en 0.2.7.

## Rejouer le comparatif local

Pour compléter les fixtures par une commande réelle capturée une seule fois et
rejouée avec un oracle indépendant des faits visibles, voir
[real-capture.md](real-capture.md).

Depuis un checkout Linux de LM Resizer :

```bash
./bench/rejouer.sh
./bench/test-clean-tree.sh
```

Le script installe les versions de référence et compile le harnais sous
`target/banc/`. Le rejeu ordinaire écrit `RAPPORT.md`, `resultats.json`,
`preuve_home.json` et les sorties brutes dans ce dossier. Le script
`test-clean-tree.sh` vérifie que les fichiers suivis restent inchangés.

**Attention.** L’option `--update-repo` remplace les trois fichiers homonymes
de `bench/` par les résultats du comparatif. Évitez cette option pour conserver
la démonstration publiée. Un rapport placé ailleurs dans le checkout est refusé
sans cette option, sauf sous `target/banc/`.

`LM_RESIZER_BIN=/chemin/vers/lm-resizer` sélectionne un binaire d'une autre révision. Pour mesurer le code d'une autre révision, exécuter le banc depuis son checkout. Le corpus et ses oracles sont versionnés dans `cases.json` et `corpus/`. Les 22 cas couvrent tests, git, Docker, PostgreSQL, journaux, JSON, erreurs de compilation, six langages et prose. Trois sorties (`compile_error`, `git_diff`, `dotnet_ok`) ont été capturées en lançant les outils réels ; leurs sources et commandes sont dans `capture-src/README.md`. Les autres fixtures sont synthétiques. Aucune ne contient de donnée personnelle.

Le harnais compare les mêmes octets avec `o200k_base` de `tiktoken-rs`. LM Resizer utilise `exec` ou `compress --input`, RTK les filtres ou commandes décrits par cas, et Headroom `compress(messages)`. Les commandes sont simulées par des exécutables qui rejouent la fixture et son code de sortie. Le chemin du checkout et HOME sont normalisés dans les sorties comptées ; les sorties brutes et leurs empreintes restent sous `target/banc/results/`. La latence inclut le lancement de chaque processus. Une économie avec oracle incomplet vaut zéro ; un gain nul n'a pas de gagnant. Les 22 cas et les trois outils produisent 66 mesures dans `target/banc/resultats.json` lors d’un rejeu complet.

Le format JSON compact de LM Resizer utilise `columns` et des `rows` positionnelles : chaque objet d'origine est reconstituable en associant les colonnes aux valeurs. L'original est aussi conservé dans CCR. Les sorties de `exec` portant un marqueur `[raw: <préfixe>]` se récupèrent avec `lm-resizer tee read <préfixe>` dans le même répertoire d'état ; le banc conserve en plus les sorties de chaque outil sous `target/banc/results/`.

Le cas Git exige les 46 sujets et un SHA abrégé qui identifie uniquement le commit visé parmi ceux de la fixture. L'oracle JSON vérifie le compte de 180 lignes, l'anomalie et trois lignes témoins ; il ne vérifie pas chaque valeur des 180 lignes. Le format tabulaire compact vient de `compact_json_rows`. Une reconstruction indépendante de toutes les lignes est nécessaire pour affirmer une égalité intégrale. Les tests Rust du harnais protègent les faits déclarés par les oracles et la validité des hunks Git capturés.

Les oracles `npm_ok` et `pytest_ok` acceptent des formulations équivalentes des comptes de réussite. Ils exigent aussi la portée exécutée (nombre de fichiers pour npm, chemin de test pour pytest) : `PASS (60) FAIL (0)` et `Pytest: 70 passed` conservent le compte, mais ne disent pas quels fichiers ont été exécutés. Le cas `prose` mesure 35 occurrences d'une ligne identique, pas une prose littéraire variée. La fixture `logs` utilise un horodatage ISO suivi d'un niveau `INFO` ; elle ne représente pas le format court par défaut de `journalctl`.

`resultats-avant.json` conserve le premier rejeu sur `753e42c99c338487e1dea98de402cbfecc473cf2` avant les corrections de compression, avec l'ancien corpus. Les trois cas remplacés par des captures réelles ne sont donc pas directement comparables à leurs lignes « avant ». Le rapport généré localement sous `target/banc/RAPPORT.md` indique l’empreinte du binaire testé.

Sources officielles : [release RTK](https://github.com/rtk-ai/rtk/releases/tag/v0.50.0), [README RTK](https://github.com/rtk-ai/rtk/blob/develop/README.md), [installation Headroom](https://github.com/headroomlabs-ai/headroom/blob/main/README.md), [API Headroom](https://github.com/headroomlabs-ai/headroom/blob/main/wiki/integration-guide.md).
