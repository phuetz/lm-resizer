# Recette Windows réelle — 7 novembre 2026

Source vérifiée : `f66e83efe3e33cfae0464f9d71d303ed953141b4`, issue de
`0a0fcc0756593cf06eac72d7bed472ebfdbeca53`. Windows build 28020, x64,
session 0 sans bureau ; Rust/Cargo 1.95.0, Python 3.12.10, PowerShell 7.6.9.
Les commandes ont porté sur l'arbre de travail ensuite commité à cette tête,
sans modification supplémentaire des sources.

| Vérification | Résultat |
|---|---|
| `cargo build --locked --release` | 0, reconstruction finale 41,59 s |
| `cargo test --workspace --locked --no-fail-fast` | Initial : 1471 réussis, 2 échecs distincts ; final : 1473 réussis, 0 échec, 2 doctests ignorés |
| `cargo fmt --all -- --check` | 0 |
| `cargo clippy --workspace --all-targets --locked -- -D warnings` | 0 après correction de sept diagnostics Windows préexistants |
| `python -m unittest discover -s bench/public-checks -p test_check_native_surface.py -v` | 3 méthodes réussies ; preuves rouges puis vertes |
| `python bench/public-checks/check_windows_contract.py --binary target/release/lm-resizer.exe --output .flotte/preuves/windows-contract.final.json` | 8 cas ; `host=Windows`, `native_windows=true` |
| `python bench/public-checks/check_native_surface.py target/release/lm-resizer.exe` | Binaire et dépendances propres, 61 aides |
| `python scripts/demo.py target/release/lm-resizer.exe` | Valeurs JSON identiques à `bench/resultats.json`, récupération exacte, échec 7 préservé |

La sortie Python de la démo fait 337 octets contre 325 pour le JSON de référence :
12 fins de ligne CRLF au lieu de LF. Après normalisation CRLF → LF, les octets
sont identiques. Les compteurs rapportés restent strictement identiques. La
sortie exacte est conservée dans `raw/demo.final.stdout.log.gz`.

SHA-256 final : `351da9f85ecf6ffe33cc4ee8098c83fdd3813430d439ed697ecf616720f28e16`.
Le binaire installé est resté inchangé, empreintes avant/après dans [manifest.json](manifest.json).

Les deux tests Rust rouges relevaient du contexte de recette : cache Cargo
local pris pour du Python produit et métadonnées d'un index Code Explorer
ancêtre d'une fixture temporaire. Le cache est exclu du contrôle de sources ;
l'index d'exploration est rangé sous `.flotte` avant les tests finaux.
Ni le comportement `smart` ni sa référence ne sont modifiés.

Le contrôle Python échouait sans `strings`, puis sur `rtk` à l'intérieur
de `CertKeyShare` et `certkey`. Il extrait maintenant les chaînes ASCII en
Python et distingue les étiquettes lexicales des noms TLS. Les noms séparés
comme `rtk-core` et `HEADROOM_python` restent refusés.

Les dix méthodes actuellement définies dans `api_key_hygiene`, `proxy_security`
et `stats_interfaces` sont exclues par leurs gardes Linux/Unix. Cette recette
ne transforme donc pas les neuf échecs Linux historiques en preuves vertes.
Voir [unix-only-tests.json](unix-only-tests.json).

Les journaux sont dans `raw/*.gz`, sans réduction autre que la désidentification
suivante : pour l'export public, le répertoire d'exécution Windows de la voie,
y compris le nom du lot et l'identifiant de l'exécution, a été remplacé par
`<RUN_DIR>`. Le reste des octets décompressés est inchangé. Le manifeste donne
la taille et le SHA-256 des fichiers désidentifiés avant/après gzip. Dans
`runs.json`, `raw_tee` et `raw_bytes` restent les identifiants et tailles
historiques ; `public_log`, `public_raw_bytes` et `public_raw_sha256` pointent
vers les journaux publiés lorsque leur contenu a été modifié. Exemple de
lecture, depuis la racine du dépôt :

```powershell
python -c "import gzip; print(gzip.open('bench/native/windows-20261107/raw/suite-final.raw.log.gz','rt',encoding='utf-8').read())"
```

[runs.json](runs.json) contient les commandes et codes enfants réels, y compris
deux incidents de préparation résolus : argument `--` mangé par le premier
helper PowerShell et attribut `cfg` temporairement placé en fin de fichier.
Ils ne sont pas comptés comme défauts préexistants du produit.

[lm-resizer-stats.json](lm-resizer-stats.json) conserve la sortie intégrale
de `lm-resizer stats --json` dans le HOME isolé : 31 enregistrements, dont
19 appels explicites du lot et 12 activités synthétiques des tests. Les gains
globaux incluent ces activités synthétiques et ne mesurent pas seuls une
économie réelle de la mission. L'usage de Code Explorer est détaillé dans
[code-explorer-usage.json](code-explorer-usage.json).

Pas d'installation dans le vrai profil, de recette graphique, de signature,
de tag, de push ou de publication. `RELEASE_KEY_NOT_CONFIGURED` est conservée.
