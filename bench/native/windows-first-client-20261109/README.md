# Premier client Windows — 9 novembre 2026

Recette sur Windows 11 x64 build 28020.3445, PowerShell 7.6.9 et cmd.exe,
Rust/Cargo 1.95.0, Python 3.12.10, Node 24.14.0. Départ imposé et vérifié :
`8a1a2ad878b25d2fe4f514022ddfb2285974fbc4`.

Le CLI Release a été construit par `node scripts/build-release-artifact.cjs native`,
avec `CARGO_NET_OFFLINE=true`, puis copié dans `.flotte/qa/bin`. SHA-256 du
binaire construit et installé :
`0b7d3b76947378003777ff538c38454d8c9dc2796eafd482c5217966bcbe1137`.
Les correctifs du lot touchent les contrôles JavaScript et la documentation ;
aucun code Rust du binaire n'a changé.

| Épreuve | Résultat |
|---|---|
| Parcours PowerShell et cmd | 14 cas réussis, originaux retrouvés par SHA-256 |
| `cargo test --workspace --release --locked --offline --no-fail-fast`, dans chaque shell | 1 473 réussis, 0 échec, 2 doctests ignorés par exécution |
| `cargo test --workspace --locked --offline --no-fail-fast`, final debug | 1 473 réussis, 0 échec, 2 doctests ignorés |
| Formatage, Clippy tous membres/cibles avec `-D warnings`, exemples | Réussis |
| Six scripts de tests/contrôles Node | Réussis après correction CRLF de deux scanners |
| Tests Python `bench/public-checks/test*.py` | 10 réussis, 2 erreurs : archive externe de référence absente |
| Contrats Windows existants | 8 cas réussis |
| Skills, MCP Claude stdio réel, gestionnaires de hooks Claude/Codex | Installation, exercice local et retrait réussis |

Ces résultats sont historiques : les journaux Rust précèdent le rangement des
recettes Python dans ce dossier au commit `c3c32e73`. Ils ne valident donc pas
cette tête ; une reprise doit relancer la suite sur son dernier commit, après
l'ajout de tous les fichiers de preuve.

`first-client.json` donne les commandes réelles, durées, compteurs, SHA-256,
codes de sortie et la nature de chaque comparaison. Pour Cargo, la comparaison
porte sur l'archive de l'exécution ; une seconde exécution de tests aurait des
durées et un entrelacement stdout/stderr différents. Pour Git, dir et les
producteurs synthétiques, l'original de référence est indépendant du tee.
`redirections.json` vérifie en plus la redirection d'un tee UTF-16 par chacun
des deux shells.

`test-results.csv.gz` contient les 4 425 résultats individuels des trois suites
Rust ; `test-summary.json` en donne les comptes. Pour l'export public, le
répertoire d'exécution Windows de la voie, y compris le nom du lot et
l'identifiant de l'exécution, a été remplacé par `<RUN_DIR>` dans les JSON et
les fichiers gzip concernés ; le reste des octets est inchangé. Les mesures
et empreintes décrivant les captures d'origine restent historiques.
`manifest.json` donne les tailles et SHA-256 des fichiers publiés avant et
après gzip. Dans `test-summary.json`, `raw_sha256` correspond au journal
publié et `original_raw_sha256` conserve l'empreinte historique. Lecture d'un
journal, par exemple :

```powershell
python -c "import gzip; print(gzip.open('bench/native/windows-first-client-20261109/debug.raw.log.gz','rt',encoding='utf-8').read())"
```

Les deux erreurs Python et les traces rouges/vertes des scanners sont conservées
intégralement dans `final-python.stdout.gz`, `red-*.stdout.gz` et `green-*.stdout.gz`.
Ces fichiers sont les vues `--raw-on-failure`, avec leur éventuelle frontière
`[stderr]`, tandis que les journaux Rust `*.raw.log.gz` proviennent de `tee read`.

Les scripts de harnais sont conservés ici. Ils créent leurs données synthétiques
sous `.flotte/qa`, jamais dans un vrai profil. `env.ps1` consigne l'environnement
de cette machine : adapter les chemins de la toolchain et du SDK sur une autre
machine, sans installer de composant. Pour reprendre dans ce checkout :

La suite exige aussi **ripgrep (`rg.exe`)** : `tests/search_diagnostics.rs`
l'invoque réellement. Dans un terminal hors Codex, vérifier `rg.exe --version`.
Si son dossier n'est pas dans le PATH, fournir le chemin d'une copie déjà
disponible avec `-RipgrepDirectory` comme ci-dessous (adapter ce chemin).
Sans ce paramètre, un `rg.exe` déjà dans le PATH suffit. `env.ps1` vérifie
sa présence et son code de sortie avant le build ; il échoue explicitement
s'il manque et ne télécharge rien. Le PATH ainsi préparé est hérité par
PowerShell, cmd.exe et les tests Cargo.

```powershell
New-Item -ItemType Directory -Force -Path .flotte/qa | Out-Null
Copy-Item -Path bench/native/windows-first-client-20261109/*.py -Destination .flotte/qa
Copy-Item -LiteralPath bench/native/windows-first-client-20261109/env.ps1 -Destination .flotte/qa/env.ps1
. .flotte/qa/env.ps1 -RipgrepDirectory 'C:\tools\ripgrep'
# Le cache Cargo doit être présent ; ce parcours interdit les téléchargements.
node scripts/build-release-artifact.cjs native
if ($LASTEXITCODE -ne 0) { throw 'Build interrompu' }
New-Item -ItemType Directory -Force -Path .flotte/qa/bin,.flotte/preuves | Out-Null
Copy-Item -LiteralPath target/release/lm-resizer.exe -Destination .flotte/qa/bin/lm-resizer.exe
python .flotte/qa/first_client.py
python .flotte/qa/integration.py
python .flotte/qa/checks.py final
```

Le premier essai a eu une erreur de guillemets du harnais avec un `cmd /c`
imbriqué et un chemin contenant des espaces. La version conservée utilise un
fichier `.cmd` UTF-8, fixe sa page de code à 65001 et rend le code enfant.
Ce défaut ne venait pas du CLI.

La recette complète de publication reste **partielle** : la clé des installateurs
est intentionnellement vide, la cible `wasm32-unknown-unknown` et l'archive
`target/rtk-parity/source.tar.gz` sont absentes. Aucun téléchargement, installation
de SDK, contournement de signature, accès Git distant ou publication n'a eu lieu.
Ni le téléchargement signé ni l'activation automatique dans un agent authentifié
ne sont attestés. Aucun essai de Windows vierge sans runtime C++ n'est annoncé.

`lm-resizer-stats.json` est la sortie intégrale de `lm-resizer stats --json`
dans l'état isolé du lot. Elle inclut les commandes de recette, les reprises et
les activités synthétiques de tests MCP ; ses gains ne mesurent donc pas seuls
une économie de contexte de l'agent. Code Explorer : trois requêtes, une ayant
évité l'ouverture de modules source, aucun résultat faux constaté. Son index
non suivi a été déplacé sous `.flotte` avant les tests `smart`.
