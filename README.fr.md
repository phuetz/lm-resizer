# LM Resizer

LM Resizer est un CLI Rust local qui réduit les sorties de commande bruyantes avant leur entrée dans le contexte d'un agent IA. Il lance les commandes, construit des vues compactes des formats reconnus et conserve les octets originaux pour les relire. Il propose aussi des outils MCP et un proxy HTTP. Le CLI fonctionne sans compte ni modèle de langage. Sur la démonstration JSON synthétique fournie, il réduit 36751 octets à 2700 et 12735 jetons à 1340 (`o200k_base`, comptage exact), avec récupération identique à l’octet. Ces mesures décrivent uniquement cette fixture ; elles se reproduisent avec `python3 scripts/demo.py` (voir plus bas).

**Version candidate 0.2.8, non publiée.** L'installation précompilée sera disponible après configuration de la clé de signature et publication des artefacts signés par le mainteneur. L'objectif d'une première installation est inférieur à cinq minutes avec un binaire précompilé ; cette durée n'a pas été vérifiée sur une machine vierge. La compilation exige les prérequis indiqués plus bas et peut prendre davantage de temps. La validation antérieure de la candidate 0.2.7 a exercé la suite Linux avec sockets locales ainsi que le build, les tests et l’installation depuis les sources sous Windows. Le contrôle complet de release sous Linux (`scripts/check-release.sh`) a réussi le 21 novembre 2026 sur l’arbre final de la candidate 0.2.7, avec la suite Rust du workspace (sockets locales) et la source de comparaison épinglée. La revue Windows a relevé le prérequis ripgrep manquant ; voir [le détail de validation de la 0.2.7](docs/RELEASE-NOTES-0.2.7.md#validation-and-limitations). Les contrôles de la 0.2.8 sont listés dans les [notes de version 0.2.8](docs/RELEASE-NOTES-0.2.8.md#validation-and-limitations). L’installation précompilée signée et la validation macOS restent à faire.

[English](README.md) · [Référence CLI](docs/CLI-REFERENCE.md) · [Conditions de publication](docs/PUBLICATION.md)

## Installation

Avant publication de la release signée, les URL de téléchargement versionnées sont indisponibles. Pour cette candidate, suivre la section **Compiler depuis les sources** dans un checkout existant.

Suivre [Compiler depuis les sources](#install-from-source) avec les prérequis ci-dessous.
Les téléchargements signés ne sont pas disponibles pour cette candidate. La
[procédure de release](docs/RELEASE.md#prepared-installation-text-after-publication)
contient le texte d'installation prêt pour la publication. La dernière release
binaire publiée est [v0.2.6](https://github.com/phuetz/lm-resizer/releases/tag/v0.2.6)
(12 octobre 2026, sommes SHA-256 sans signature) ; ses étapes d'installation sont
dans le README de ce tag. Ce README décrit la version suivante, non publiée.
[Windows : repli TLS, PowerShell 5.1 et récupération exacte (FR)](docs/WINDOWS.md).

## Reproduire un exemple mesuré

Depuis ce checkout, avec Python disponible uniquement pour la démonstration :

~~~bash
python3 scripts/demo.py
~~~

Pour un CLI compilé localement :

~~~bash
cargo build --locked
python3 scripts/demo.py target/debug/lm-resizer
~~~

Sous Windows, utilisez `python` et `target/debug/lm-resizer.exe`. Le script utilise un dossier d'état temporaire isolé et le supprime ensuite. Il traite la capture synthétique `fixtures/json-synthetic/json-jobs.txt`, récupère l'original par `tee read`, compare chaque octet et vérifie qu'une commande en échec conserve son diagnostic et son code de sortie.

Mesure avec la commande ci-dessus : **36751 → 2700 octets**, **12735 → 1340 jetons**, `tiktoken-rs/o200k_base`, `token_count_method: exact`. La récupération est identique octet pour octet ; l'échec retourne **7**. Ces chiffres valent uniquement pour cette capture, pas pour des projets arbitraires ni pour une facture API.

## Voyez le résultat

`tool-output` traite une sortie déjà capturée par un hôte (`exec` lance la commande et applique la même vue). Un tableau JSON d'objets devient une table, et l'original exact reste à une commande. Depuis un clone de ce dépôt, rejouez cette capture fournie, les huit derniers tags de `serde-rs/json` lus par l'API publique de GitHub (3 731 octets) :

~~~console
$ lm-resizer tool-output --command 'curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8' --input fixtures/json-real/github-tags.json
[lm-resizer compact JSON v1: same data as the JSON output (3731 bytes), not its bytes; exact original: lm-resizer tee read e66f04e5ad57. Tables: each row gives the "# rows" cells, then key=value where it differs from "# default"; ~ = key absent. a.b = key b inside object a. "# prefix" columns omit that prefix.]
# columns: name zipball_url tarball_url commit.sha commit.url node_id
# objects: commit
# prefix: zipball_url=https://api.github.com/repos/serde-rs/json/zipball/refs/tags/ tarball_url=https://api.github.com/repos/serde-rs/json/tarball/refs/tags/ commit.url=https://api.github.com/repos/serde-rs/json/commits/
# rows: name zipball_url tarball_url commit.sha commit.url node_id
v1.0.154 v1.0.154 v1.0.154 20572a6d066958542d79cdd6cf1a7cd9f0c8e1f8 20572a6d066958542d79cdd6cf1a7cd9f0c8e1f8 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTU0
v1.0.153 v1.0.153 v1.0.153 4b2d7264cef72ef297058ef7d731e7d77574cf3e 4b2d7264cef72ef297058ef7d731e7d77574cf3e MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUz
v1.0.152 v1.0.152 v1.0.152 c9f1e3b0216328591262889d9a1c2771f3dd5fff c9f1e3b0216328591262889d9a1c2771f3dd5fff MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUy
v1.0.151 v1.0.151 v1.0.151 de8500740cdcabffb9734f503e4889def823cf10 de8500740cdcabffb9734f503e4889def823cf10 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUx
v1.0.150 v1.0.150 v1.0.150 a1ae73ac6a6940a4a57c673aebaa13ed4dfe3e8c a1ae73ac6a6940a4a57c673aebaa13ed4dfe3e8c MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTUw
v1.0.149 v1.0.149 v1.0.149 4f6dbfac79647d032b0997b5ab73022340c6dab7 4f6dbfac79647d032b0997b5ab73022340c6dab7 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ5
v1.0.148 v1.0.148 v1.0.148 8b291c4c5620476d6834c69fbfb24d13a24d4596 8b291c4c5620476d6834c69fbfb24d13a24d4596 MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ4
v1.0.147 v1.0.147 v1.0.147 62d6e8d6158ccc1608fb57d9a8a73cc8d15f5b2a 62d6e8d6158ccc1608fb57d9a8a73cc8d15f5b2a MDM6UmVmMzU4OTQ1MTE6cmVmcy90YWdzL3YxLjAuMTQ3
~~~

Le JSON compte **1585** jetons d'origine et **967** dans la vue, en-tête compris. La vue porte les mêmes données, pas les mêmes octets : `lm-resizer tee read e66f04e5ad57` rend l'original octet pour octet (`lm-resizer tee read e66f04e5ad57 | cmp - fixtures/json-real/github-tags.json` n'affiche rien sous Bash avec `cmp` installé). Pour une capture binaire Windows sans `cmp`, voir [la récupération Windows](docs/WINDOWS.md#commandes-et-octets).

Les lanceurs de tests sont le cas inverse. Depuis la 0.2.7, ils sortent bruts, succès comme échec, car un test peut imprimer n'importe quoi (un `git log` relayé, un avertissement de sécurité) qu'un résumé cacherait. Captures fournies, rejouées avec le binaire 0.2.7 et `o200k_base` :

| Capture | `--command`, `--exit-code` | Origine | Sortie | Pourquoi |
|---|---|---:|---:|---|
| `fixtures/json-real/github-tags.json` | `curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8`, `0` | 1585 | 967 | table JSON, original dans tee |
| `fixtures/json-real/cargo-metadata.json` | `cargo metadata --format-version 1 --no-deps`, `0` | 9075 | 3322 | table JSON, original dans tee |
| `bench/corpus/cargo_fail.txt` | `cargo test`, `101` | 792 | 792 | lanceur de tests : brut, même en échec |
| `bench/corpus/cargo_ok.txt` | `cargo test`, `0` | 837 | 837 | lanceur de tests : brut |
| `bench/corpus/pytest_ok.txt` | `pytest`, `0` | 937 | 937 | lanceur de tests : brut |
| `bench/corpus/git_log.txt` | `git log`, `0` | 2320 | 2320 | `git log` n'est réduit que par `exec`, en appel direct simple |

Reproduisez une ligne avec `lm-resizer tool-output --command '<command>' --exit-code <code> --input <file> --json` : le JSON donne `original_tokens`, `compressed_tokens` et `tokens_saved` avec `token_count_method: "exact"`. `--exit-code N` déclare le statut réel du producteur ; le texte n'est jamais utilisé pour le deviner. `tests/readme_example.rs` rejoue l'exemple et chaque ligne de ce tableau.

## Utilisation

~~~bash
lm-resizer exec -- echo hello
lm-resizer exec -- git log -20
lm-resizer stats --json
lm-resizer tee list
~~~

Sous Windows, la première commande est `lm-resizer exec -- cmd.exe /d /c echo hello`. Les programmes enveloppés doivent être installés. Un programme absent retourne **127**. `exec` lance une commande ; `tool-output --command` décrit une sortie déjà capturée et ne lance pas cette commande.

<a id="recover-the-exact-output"></a>

## Récupérer la sortie exacte

Prenez un identifiant dans la sortie, dans le champ JSON `tee_hint` ou dans `tee list`, puis lancez `lm-resizer tee read <id>`. Un rappel JSON ressemble à `[raw: 5891b5b522d5]` ; les archives portent l'extension `.log`. `lm-resizer --version` affiche `lm-resizer 0.2.8`.

~~~bash
lm-resizer tee read <id> --lines 120:140
lm-resizer tee read <id> --pattern '^error:' --context 2
lm-resizer tee read <id> --pattern '-->'
~~~

`--lines` (`--lignes`) sélectionne une plage inclusive, numérotée à partir de la ligne 1. `--pattern` (`--motif`) applique une expression régulière Rust au contenu de chaque ligne, avant le saut de ligne. Utilisez un seul sélecteur par lecture. Avec `--pattern`, `--context` (`--contexte`) ajoute jusqu’à N lignes de part et d’autre d’une correspondance. Les chevauchements apparaissent une seule fois, dans l’ordre de l’archive. Les deux sélecteurs préservent les octets sélectionnés et leurs fins de ligne.

Le code de sortie est **0** en cas de succès, **1** si la lecture échoue, si la plage dépasse l’archive ou si le motif ne trouve aucune ligne, et **2** si les arguments sont invalides.

La capture par défaut utilise un tube commun. Les modes à flux séparés (`--stream`, `--raw-on-failure`) conservent les octets et l'ordre de chaque flux, sans garantir la chronologie entre eux. Pour un échec court, le corps affiché reste brut et le code de sortie du processus reste inchangé. Le JSON décrit la provenance dans `streams` ; le mode flux ne répète pas la sortie déjà affichée. L'archive ne contient que les octets du producteur.

`exec` archive la sortie jusqu’à EOF, sans plafond de 10 Mio. En modes à flux séparés, les blocs sont archivés dans l’ordre de leur drainage : un bloc peut tomber au milieu d’une longue ligne de l’autre flux. La vue peut ajouter une frontière `[stderr]` et une annotation sur cet ordre ; ces ajouts ne font pas partie du tee. Le champ `streams.layout` décrit le texte avant filtrage, pas forcément la vue finale.

Pour une capture non UTF-8 archivée, `exec`, `err`, `test`, `summary` et `observe` affichent le rappel `[tee:<id>]`, car les octets invalides sont échappés dans le texte affiché ; l’identifiant figure aussi dans `tee_hint` et `tee list`. Une vue explicite qui omet des lignes affiche aussi le rappel ; les autres vues l’affichent lorsque le gain le permet.

`tee list` trie les archives par date de modification UTC décroissante. Une archive étant identifiée par son contenu, sa date n’est pas forcément celle de la dernière commande.

CCR signifie Compress-Cache-Retrieve : un stockage de contenu séparé, adressé par clés, avec une durée de vie par défaut de **30 minutes**. Les archives tee ont leur propre politique de rétention ; voir la [récupération](docs/CLI-REFERENCE.md).

## Intégrations et limites

Commencez par le CLI. MCP expose des outils à un client compatible ; `install-hooks` écrit des consignes d'agent ; `init-native-hooks` installe des crochets automatiques facultatifs. Voir les [intégrations agents](docs/CLAUDE_CODEX.md) et la [sécurité](SECURITY.md), notamment les règles de permission des commandes enveloppées. Ces intégrations écrivent une configuration uniquement sur demande.

`install --client all --scope project` configure les clients du projet et laisse la configuration globale de Codex intacte. Gemini CLI utilise `init --client gemini --project-dir .`. Les crochets peuvent réécrire une commande : une règle de permission visant la commande d’origine doit aussi couvrir sa forme `lm-resizer exec -- …`. Les lignes avec tubes, redirections ou `&&` restent brutes ; voir les [permissions et limites des crochets](docs/CLAUDE_CODEX.md). Le [guide de release](docs/RELEASE.md) et les [autres hooks](docs/AGENT_HOOKS.md) détaillent ces usages.

Les lanceurs de tests reconnus rendent leur corps complet en succès comme en échec. Les vues explicites `err`, `test` et `summary` peuvent omettre des lignes ; relisez l'archive lorsqu'une preuve complète est nécessaire. La reconnaissance des diagnostics est heuristique et ne peut reconnaître tous les messages d'échec possibles. Une sortie courte ou irrégulière peut rester intacte. `bytes_saved` et `tokens_saved` sont signés : les augmentations restent visibles.

Au-delà de **2 Mio**, ou pour une séquence sans coupure de plus de **64 Kio**, le comptage peut utiliser une estimation déclarée au lieu du BPE. Le tokenizer de référence ne mesure pas celui d'un autre fournisseur ni sa facture. Les transformations du proxy HTTP, les téléchargements facultatifs de modèles et les filtres configurables demandent une revue adaptée à votre usage. [Limites connues](docs/KNOWN-MISSES.md) · [Définition des métriques](docs/TOKEN-STATISTICS.md).

Les résultats des anciens bancs restent dans le dépôt comme preuves datées. Certains corpus originaux sont exclus de l'arbre public ; ils ne constituent pas une promesse actuelle de performance reproductible.

<a id="install-from-source"></a>

## Compiler depuis les sources

Le CLI requiert Rust **1.91 ou plus récent** ; `rust-toolchain.toml` épingle **1.95.0**, avec rustfmt et clippy. Utilisez rustup officiel si le compilateur de la distribution est trop ancien.

Prérequis système à installer avant Rust :

- **Debian 13 / Ubuntu** : `curl`, certificats HTTPS, Git, compilateur C (`cc`/`gcc`), compilateur C++ (`c++`/`g++`), en-têtes de la libc et éditeur de liens (`binutils`, installé avec GCC). Dans un terminal avec sudo (ou comme root sans `sudo`) :

~~~bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends ca-certificates curl git gcc g++ libc6-dev
~~~

- **macOS** : installez les outils de ligne de commande Xcode (`xcode-select --install`) ; ils fournissent Git, Clang/Clang++, les en-têtes et le SDK. Terminez la boîte de dialogue d'installation avant de poursuivre.
- **Windows x86_64** : installez [Git for Windows](https://git-scm.com/downloads/win) et [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) avec **Développement Desktop en C++**, les outils **MSVC C++ x64/x86** et le **SDK Windows**. Si ces composants sont déjà présents, conservez-les. Exécutez le bloc source dans Developer PowerShell avec l’environnement MSVC x64 et SDK Windows chargé. Une erreur de lien `kernel32.lib` indique un chemin de bibliothèque du SDK Windows manquant ; vérifiez `LIB` ainsi que le compilateur sur `PATH`.

Des compilations et installations antérieures de la candidate sont vérifiées sous Linux x86_64 et Windows x86_64 avec Rust 1.95.0. Ce parcours est distinct de l’installation signée ; voir le détail de validation ci-dessus. Les autres plateformes restent à vérifier.

Pour cette candidate non publiée, utiliser un checkout existant. Les commandes
ci-dessous se lancent à sa racine. Les instructions de téléchargement des sources
tagguées sont préparées dans la
[procédure de release](docs/RELEASE.md#prepared-installation-text-after-publication)
pour après publication. Un checkout peut se placer n'importe où, `~/lm-resizer`
compris : le dossier d'état par défaut est désormais `~/.local/state/lm-resizer`
(les versions antérieures utilisaient `~/lm-resizer`, le dossier que crée
`git clone` lancé depuis HOME).

Les blocs Rust ci-dessous s'exécutent depuis la racine de ce checkout. Si vous êtes déjà dans un checkout, ne le clonez pas une deuxième fois.

Linux/macOS (Bash) :

~~~bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --no-modify-path --profile minimal --default-toolchain 1.95.0
. "$HOME/.cargo/env"
cargo --version
cargo install --quiet --path . --locked --root "$HOME/.local"
export PATH="$HOME/.local/bin:$PATH"
lm-resizer --version
~~~

Windows x86_64 (PowerShell) :

~~~powershell
$rustupInstaller = Join-Path $env:TEMP 'rustup-init.exe'
Invoke-WebRequest -Uri 'https://static.rust-lang.org/rustup/dist/x86_64-pc-windows-msvc/rustup-init.exe' -OutFile $rustupInstaller
& $rustupInstaller -y --no-modify-path --profile minimal --default-toolchain 1.95.0
$env:Path = "$(Join-Path $env:USERPROFILE '.cargo\bin');$env:Path"
cargo --version
$installRoot = Join-Path $env:USERPROFILE '.local'
cargo install --quiet --path . --locked --root "$installRoot"
$env:Path = "$installRoot\bin;$env:Path"
lm-resizer --version
~~~

Si Rust manque ou est trop ancien, les étapes rustup au début du bloc de votre plateforme installent la toolchain indiquée par le dépôt. Si rustup est déjà installé et son dossier bin dans le PATH, vous pouvez les omettre. `--no-modify-path` laisse vos fichiers de profil et le PATH permanent intacts ; les commandes suivantes règlent seulement le PATH du terminal courant. Avec le Rust de la distribution déjà installé, rustup peut afficher `cannot install while Rust is installed`, puis `continuing (because the -y flag is set and the error is ignorable)`. rustup déclare l'erreur ignorable et continue grâce à `-y` : vérifiez le code de sortie et `cargo --version` après activation de `.cargo/env` ; il doit afficher 1.95.0. Le Rust système reste installé. [Instructions officielles Rust](https://www.rust-lang.org/tools/install/).

Cargo télécharge ses dépendances dans `~/.cargo` (`%USERPROFILE%\.cargo` sous Windows) même si une compilation échoue ; rustup conserve les compilateurs dans `.rustup`. Ces caches sont distincts du préfixe `.local`. Si Cargo n'est pas en 1.95.0 dans ce checkout, vérifiez le PATH (`command -v cargo` sous Bash, `Get-Command cargo` sous PowerShell), `rustup show active-toolchain` et toute surcharge `RUSTUP_TOOLCHAIN`. Arrêtez-vous si `cargo install` échoue : les exemples et la désinstallation ci-dessous nécessitent un binaire effectivement installé. Si `~/.local/bin/lm-resizer` existe déjà (par exemple après une installation précompilée), Cargo refuse avec `binary lm-resizer already exists in destination` ; retirez ce fichier ou relancez avec `--force`.

Pour retirer un binaire installé avec Cargo :

~~~bash
cargo uninstall --root "$HOME/.local" lm-resizer
~~~

Windows (PowerShell) :

~~~powershell
cargo uninstall --root "$installRoot" lm-resizer
~~~

## Désinstaller

Défaites ce que vous avez installé, dans cet ordre.

1. Les crochets, projet par projet :

~~~bash
lm-resizer uninstall-hooks --client all --project-dir .
~~~

   Cette commande retire les blocs de consignes, les scripts générés et les fichiers de crochets natifs des cinq clients (Codex, Claude, Gemini, Copilot, Cursor) s'ils sont encore exactement ceux qui ont été générés, pour le binaire courant ou pour le chemin de binaire écrit dans le fichier ; un fichier de crochet natif modifié à la main est laissé en place. Le contenu préexistant des fichiers de consignes est restauré ; les fichiers créés par une installation actuelle sont supprimés s’ils restent vides après retrait du bloc.

2. Les serveurs MCP, avec le même client et la même portée qu'`install` :

~~~bash
lm-resizer uninstall --client all --scope all --project-dir .
~~~

   `--scope all` couvre les configurations du projet et les globales (`project` ou `global` seules fonctionnent aussi). Cette commande retire seulement l'entrée `lm-resizer` du `.mcp.json` du projet, du registre utilisateur Claude `~/.claude.json` (ou `$CLAUDE_CONFIG_DIR/.claude.json`) et de `.cursor/mcp.json` (clé `mcpServers`), de `.vscode/mcp.json` (clé `servers`) et la table `[mcp_servers.lm_resizer]` de `~/.codex/config.toml` (Codex utilise la portée globale) ; les autres serveurs, les fichiers JSON et `~/.codex/config.toml` restent même vides, leur origine étant inconnue. `--scope project` ne modifie pas la configuration globale Codex.

3. Les données enregistrées. Lancez `lm-resizer config` pour connaître le dossier `state_directory`. Il suit cet ordre de priorité : `LM_RESIZER_STATE_DIR`, `%LOCALAPPDATA%\lm-resizer` sous Windows, `$XDG_STATE_HOME/lm-resizer` si `XDG_STATE_HOME` est absolu, puis `~/.local/state/lm-resizer`. Une variable vide compte comme absente. Les versions antérieures utilisaient `~/lm-resizer`. Ce dossier reste utilisé s’il contient un état reconnu et se trouve hors d’un dépôt Git ou d’un arbre source.

   Fermez les processus LM Resizer en cours et examinez le dossier affiché. Supprimez individuellement les fichiers que vous reconnaissez comme des données de LM Resizer :

   - `ccr.sqlite3` et ses fichiers SQLite associés, `ccr.sqlite3-wal`, `ccr.sqlite3-shm` et `ccr.sqlite3-journal`. Si `LM_RESIZER_STORE` est défini, vérifiez aussi ce chemin et ses fichiers associés.
   - `exec-history.jsonl`, `hook-audit.jsonl`, `proxy-history.jsonl`, `retrieval-feedback.jsonl` et `trusted-filters.json`.
   - Dans `tee/`, les archives de sortie brute que vous reconnaissez. Une archive achevée porte un nom de 64 caractères hexadécimaux minuscules suivis de `.log`. Une capture interrompue se nomme `partial-<pid>-<epoch>-<serial>.log`, avec 32 caractères hexadécimaux pour l’horodatage et 16 pour le numéro de série.

   Sous Windows, indiquez chaque fichier confirmé à `Remove-Item -LiteralPath`. Sous Unix, indiquez chaque fichier confirmé à `rm --`. Laissez en place les fichiers étrangers au produit, les liens symboliques et les dossiers qui contiennent encore des fichiers.

4. Le binaire : `cargo uninstall` comme indiqué dans « Compiler depuis les sources », ou supprimez `~/.local/bin/lm-resizer`.

   Pour un binaire Windows copié manuellement, retirez le `lm-resizer.exe`
   installé avec `Remove-Item -LiteralPath 'C:\your-install-directory\lm-resizer.exe'`.

## Quand ne pas l'utiliser

- Ne prenez pas une vue raccourcie pour une piste d'audit complète : inspectez l'original conservé pour la sécurité, la conformité ou les échecs subtils.
- N'attendez pas un gain sur toute entrée : les sorties courtes ou peu répétitives peuvent rester intactes.
- La réduction des jetons de sortie ne garantit pas une baisse directement proportionnelle de vos coûts d'API ni le succès de l'agent : la facturation réelle dépend aussi du cache de contexte multi-tours et de l'architecture des invites. Ni les tâches d'agent ni la facturation n'ont été testées ici.

LM Resizer est sous licence Apache-2.0. [Contribution](CONTRIBUTING.md) · [Sécurité](SECURITY.md)

[Crédits et licences des inspirations](THIRD-PARTY-NOTICES).

Les tokenizers HuggingFace sont facultatifs : compilez avec `--features hf-tokenizer` pour charger un JSON local ou appeler `from_pretrained_verified(repo, commit, sha256)`. Les téléchargements Hub non épinglés sont refusés. La compilation par défaut exclut tokenizers et hf-hub ; l’option utilise fancy-regex sans compiler Oniguruma ni esaxx C++. SQLite et ring compilent toujours du C. Voir THIRD-PARTY-NOTICES pour les avis sur les dépendances facultatives et les téléchargements ONNX.

Borne de ressources des métriques : au-delà de 2 Mio, ou pour une séquence sans
espace de plus de 64 Kio, le comptage BPE utilise `bytes/4`, signalé par
`token_count_method: approximate`. Ces comptes sont exclus des totaux historiques
exacts. La compression et la récupération des octets originaux restent disponibles.

Pour les grands journaux, le dimensionnement adaptatif estime la diversité sur
512 éléments répartis dans le texte. La sélection parcourt toutes les lignes et
CCR conserve l’original complet ; le calcul quadratique porte sur cet échantillon.
