# LM Resizer

![LM Resizer — protéger la fenêtre de contexte, garder le signal utile](docs/infographic-lm-resizer.webp)

**Raccourcissez les sorties de commande bruyantes avant qu'elles n'atteignent votre agent de code — sans jamais perdre un seul échec.** LM Resizer est un CLI Rust local et rapide, destiné aux développeurs qui pilotent tests, compilations, Git, conteneurs et autres outils depuis un agent de code comme Claude Code, Codex, Cursor, Gemini CLI, un client MCP ou un pipeline maison. Il lance une commande, garde un résultat compact pour l'agent et conserve l'original pour un rappel immédiat : les octets et l'ordre de chaque flux sont exacts, tandis que l'ordre entre stdout et stderr n'est garanti que dans le mode par défaut (voir [Récupérer la sortie exacte](#recover-the-exact-output)).

Sur un banc de 61 captures de commandes, il économise en moyenne **20,81 %** de jetons (médiane **0,00 %**), rappel du brut compris, conserve le code de sortie du producteur dans **61/61** cas et démarre en environ **5 ms** (`lm-resizer --version` ; un `exec` lance aussi la commande enveloppée et prend environ **20 ms**). Sur un second corpus de 10 sorties JSON et mixtes, il économise **37,42 %** et garde les 38 faits contrôlés (banc avec Headroom 0.41 (non inclus dans cet export public)). Zéro télémétrie, 100 % local, déterministe.

![Exemple de traitement d'une sortie de commande par LM Resizer](docs/lm-resizer-hero.png)

[English](README.md) · [Banc de comparaison](bench/native/README.md)

## Installation

Binaire précompilé pour Linux et macOS :

~~~sh
curl -fsSL https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.7/install.sh -o install.sh && sh install.sh
export PATH="$HOME/.local/bin:$PATH"
lm-resizer --version
~~~

Windows PowerShell :

~~~powershell
irm https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.7/install.ps1 | iex
~~~

L'installeur vérifie la signature de l'archive avec la clé du mainteneur écrite dans l'installeur (`openssl` est nécessaire sous Linux et macOS), puis sa somme SHA-256 et la version du binaire, avant de poser `lm-resizer` dans `~/.local/bin` par défaut. La somme seule, servie par la même release que l'archive, ne verrait pas une archive remplacée. Plateformes préparées : Linux x86_64, macOS x86_64/arm64 et Windows x86_64.

Sur Linux et macOS, l'installeur affiche la ligne à ajouter quand `~/.local/bin` n'est pas dans le `PATH` ; pour la rendre permanente sous Bash, lancez `echo 'export PATH="$HOME/.local/bin:$PATH"' >> ~/.bashrc` (`~/.zshrc` pour zsh) puis ouvrez un nouveau terminal. L'installeur Windows met à jour le `PATH` utilisateur. `LM_RESIZER_INSTALL_DIR` permet de choisir un autre répertoire. Pour désinstaller un binaire précompilé, retirez-le de ce répertoire. [Windows : repli TLS, PowerShell 5.1 et récupération exacte](docs/WINDOWS.md).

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

Le JSON compte **1585** jetons d'origine et **967** dans la vue, en-tête compris. La vue porte les mêmes données, pas les mêmes octets : `lm-resizer tee read e66f04e5ad57` rend l'original octet pour octet (`lm-resizer tee read e66f04e5ad57 | cmp - fixtures/json-real/github-tags.json` n'affiche rien).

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

## Pourquoi LM Resizer ? (face à un filtre de référence et à Headroom)

Deux autres outils servent souvent à réduire les sorties de commande : un filtre de sorties de commandes (la référence épinglée, nommée dans [le banc](bench/native/README.md)) et Headroom. Leurs chiffres publiés sont reproduits dans [`bench/native/windows-release/delivery.md`](bench/native/windows-release/delivery.md) sur les mêmes 61 captures, tokenisées avec `o200k_base`, rappel du brut compris :

| 61 captures de commandes, `o200k_base` | LM Resizer 0.2.7 | Filtre de référence épinglé | Headroom 0.39.1, API générale |
|---|---:|---:|---:|
| Médiane de jetons économisés, rappel du brut compris | 0,00 % | 15,81 % | 0,00 % |
| Moyenne de jetons économisés, rappel du brut compris | 20,81 % | 32,61 % | 1,91 % |
| Code de sortie du producteur conservé | 61/61 | 52/61 | non mesuré |
| Brut exact récupérable | 61/61 | partiel ou absent | non |

La médiane (0 %) et la moyenne (20,81 %) de LM Resizer sont inférieures à celles de la référence (15,81 % / 32,61 %). `git log` n’est réduit qu’en appel direct simple et au format par défaut prouvé ; scripts, wrappers, captures Git et lanceurs de tests restent bruts. Les 61 bruts et codes de sortie sont conservés ; 34/61 vues sont égales à la référence. Le passage au brut des tests abaisse les résultats précédents (4,87 % / 27,61 %). **Les seuils du rejeu suivent désormais la politique 0.2.7 demandée : 0,00 % / 23,09 %. La moyenne mesurée de 20,81 % reste sous ce plancher : le rejeu sort donc toujours en code 1.** Voir les [mesures et limites](bench/native/test-output-raw-20261015.md). Le script de rejeu, non inclus dans cet export, avait produit ces chiffres : rejoué le 19 octobre 2026 avec le binaire 0.2.7, il donne la même médiane, la même moyenne, 34/61 vues égales et 61/61 bruts et codes conservés que le 15 octobre, et sortait en code 1 sur les anciens seuils de 4,87 % / 27,60 %. Le rejeu du 30 octobre, comprenant la correction des diagnostics de recherche mixte, donne toujours 0,00 % / 20,81 % et sort avec le code 1 face aux seuils actuels de 0,00 % / 23,09 %. La colonne Headroom (0.39.1) n’a pas été rejouée pour la 0.2.7.

### Sorties JSON et mixtes : le banc du 19 octobre avec Headroom 0.41

Un second corpus, plus petit, mesure la vue JSON : 10 cas figés, 47 477 jetons `o200k_base` et 38 faits (« marqueurs », par exemple un identifiant, une heure ou un code d'erreur) qui doivent rester dans la sortie. Sept cas sont synthétiques (deux réponses d'API JSON, `rg --json`, des journaux de conteneur, un échec vitest, un échec de compilation, un fichier CSV, un court texte) ; trois sont des sorties réelles d'un autre projet (dépendances, `git log`, `rg`). Headroom 0.41.0 (`headroom-ai`, versions épinglées dans `python-lock.txt`) est seulement exécuté, dans deux modes. Ce n'est pas la même version de Headroom (0.41.0 ici) que dans le tableau des 61 captures ci-dessus (0.39.1). Rejeu du 19 octobre 2026 avec le binaire 0.2.7 (résultats non inclus dans cet export public) :

| 10 cas, 47 477 jetons | Jetons en sortie | Économie | Marqueurs gardés |
|---|---:|---:|---:|
| LM Resizer 0.2.7 (`tool-output`) | 29 709 | 37,42 % | 38/38 |
| Headroom 0.41.0, mode agent | 32 685 | 31,16 % | 38/38 |
| Headroom 0.41.0, mode historique sans ML | 21 545 | 54,62 % | 36/38 |

| Cas | Origine | LM Resizer | Headroom agent | Headroom historique |
|---|---:|---:|---:|---:|
| `json-jobs` (réponse d'API) | 12 735 | 1 340 | 3 662 | 4 111 |
| `json-search` (`rg --json`) | 8 105 | 1 912 | 2 386 | 3 619 |
| `logs-incident` (`docker logs`) | 12 626 | 12 626 | 12 626 | 184, 2 marqueurs perdus |
| `vitest-failure` | 3 790 | 3 790 | 3 790 | 3 790 |
| `build-failure` (`npm run build`, code 2) | 3 545 | 3 557 | 3 545 | 3 545 |
| `csv-quotas` | 3 517 | 3 517 | 3 517 | 3 517 |
| `dense-prose` | 39 | 39 | 39 | 39 |
| `real-deps` | 704 | 612 | 704 | 612 |
| `real-git-history` | 998 | 998 | 998 | 998 |
| `real-structural-search` (`rg -n`) | 1 418 | 1 318 | 1 418 | 1 130 |

Toute l'avance de LM Resizer vient des deux cas JSON, dont les vues sont réversibles : `tee read` a rendu les deux originaux octet pour octet (`tee-recovery.json`). Il n'économise rien sur cinq cas (journaux, échec de tests, CSV, texte, `git log`) : la sortie revient inchangée. Sur `build-failure`, il coûte 12 jetons de plus que l'original : l'en-tête `[FAIL] Command failed (exit code: 2)`. Le mode historique de Headroom compresse davantage au total (54,62 %) et sur `real-structural-search` (1 130 jetons contre 1 318), mais il réduit les 12 626 jetons de journaux à 184 et y perd 2 des 38 marqueurs (`14:43 UTC`, `B-615`). Ces résultats ne valent que pour ce corpus.

Les corpus et scripts de rejeu originaux ne sont pas inclus dans cet export public ; les résultats historiques ci-dessus ne peuvent pas être rejoués depuis cet arbre.

## Essayez sur votre projet

`exec` lance une commande, donne à l'agent la vue raccourcie et conserve l'original. Les exemples ci-dessous supposent que les outils enveloppés sont présents : `git` et un répertoire courant dans un dépôt Git (hors dépôt, Git échoue lui-même avec le code 128 et il n'y a rien à raccourcir), et un projet Rust avec Cargo pour `cargo metadata`. Si une commande enveloppée n'est pas installée, `exec` affiche `cannot execute <name>: command not found` et sort avec 127.

Vérifiez que l'installation fonctionne partout, sans dépôt :

Sous Windows, utilisez `lm-resizer exec -- cmd.exe /d /c echo hello` pour le premier exemple.

~~~bash
lm-resizer --version
lm-resizer exec -- echo hello
lm-resizer tee list
~~~

Sous Windows `echo` est une commande interne de `cmd` et de PowerShell, pas un programme, et `exec` ne peut pas la lancer : utilisez `lm-resizer exec -- cmd /c echo hello`.

Ensuite, depuis un dépôt Git et depuis un projet Rust :

~~~bash
lm-resizer exec -- git log -100
lm-resizer exec -- cargo metadata --format-version 1 --no-deps
lm-resizer gain --history --project
~~~

`gain` peut commencer négatif : sur une sortie minuscule, la vue et la ligne de rappel coûtent plus de jetons que l'original. Les vraies sorties rendent le total positif. `git log` garde l’en-tête, l’auteur, la date, le titre et trois lignes de corps de chaque commit : un historique de messages courts n’a rien à raccourcir et sort inchangé (0 jeton économisé).

Pour toute commande, `lm-resizer err|test|summary -- <command>` garde les diagnostics ou bilans de tests avec une ligne de contexte et le code d’échec en tête. `exec` et `tool-output` appliquent une vue dédiée quand elle existe ; tout autre programme, script, wrapper, ligne de shell ou lanceur de recettes sort brut, et le résumé ne s'applique que sur demande (`summary`). Chaque sortie reste récupérable avec `tee read`. `gain` affiche les commandes et jetons mesurés ; `gain --json` donne les compteurs complets. Voir la [référence CLI](docs/CLI-REFERENCE.md).

Pour les scripts, utiliser `lm-resizer gain --json`.

`exec` conserve le statut du producteur (128 + signal sous Unix). Avec `--stream` ou `--raw-on-failure`, stdout et stderr sont capturés séparément. Avant filtrage, le texte contient stdout, puis une frontière `[stderr]`, puis stderr. Certaines vues, dont celles de recherche, retirent cette frontière : la vue finale n’identifie donc pas toujours le flux de chaque ligne. Quand les deux flux sont présents, une annotation finale rappelle que l’ordre affiché n’est pas chronologique. Le champ JSON `streams` donne leurs nombres d’octets ; son champ `layout` décrit le texte avant filtrage, pas nécessairement la vue finale.

Pour le proxy HTTP local, `serve` et `wrap`, voir la [référence CLI](docs/CLI-REFERENCE.md#local-http-proxy).

## La garantie diagnostique

Les lanceurs de tests reconnus rendent leur corps brut (`lossless:test-output`), quel que soit le statut, les drapeaux ou le contenu. Les lignes vides, la sortie directe des processus enfants et le texte imitant un bilan restent intacts. Un code non nul peut ajouter un en-tête `[FAIL]` sans modifier le corps. Le résumé reste disponible sur demande explicite avec `lm-resizer summary -- <command>`. Les autres vues peuvent omettre des lignes : le brut se récupère par `tee read` ; voir les [limites](docs/KNOWN-MISSES.md) et la [référence CLI](docs/CLI-REFERENCE.md).

`git show HEAD | lm-resizer tool-output --command 'git show HEAD' > view.txt` puis `lm-resizer expand -i view.txt` reconstruit les vues réversibles, dont les historiques et diffs `Patch v1` et `Patch v2` : les en-têtes communs et répétitions sont factorisés sans retirer de ligne de source ni de contexte.

<a id="recover-the-exact-output"></a>

## Récupérer la sortie exacte

`exec` archive la sortie jusqu'à EOF, sans plafond de 10 Mio. Le tee ne contient que les octets du producteur : jamais la frontière `[stderr]` ni l'annotation ajoutées à la vue. Par défaut, `exec` draine un seul tube commun : le tee garde l'ordre d'écriture du producteur. Dans les modes à flux séparés (`--stream`, `--raw-on-failure`), les octets de chaque flux sont exacts et dans leur ordre, mais les blocs sont archivés dans l'ordre de leur drainage : l'ordre entre stdout et stderr n'est pas garanti, et un bloc d'un flux peut tomber au milieu d'une longue ligne de l'autre. Pour une capture non UTF-8 archivée, `err`, `test`, `summary` et `observe` affichent `[tee:<id>]`. `exec` applique un contrôle final de non-croissance : il omet ce rappel visible si la vue modifiée serait au moins aussi grande en octets que l’original affichable. La ligne `[non-UTF-8 capture: … exact bytes in tee]` reste visible, et l’identifiant reste dans le champ JSON `tee_hint` et dans `tee list`. Une vue `err`, `test` ou `summary` qui omet des lignes affiche également le rappel ; une autre vue texte l’affiche si elle est suffisamment réduite. Les octets exacts se lisent avec `lm-resizer tee read <id>`.

`tee list` affiche les dates de modification en UTC et trie les archives de la plus récente à la plus ancienne. Les archives sont identifiées par leur contenu : la date d’une archive réutilisée ne correspond pas forcément à la dernière commande. Prenez l’identifiant dans la vue, `tee_hint` ou la liste, puis lisez-le :

~~~bash
lm-resizer tee list
lm-resizer tee read 5891b5b522d5
~~~

`lm-resizer --version` affiche `lm-resizer 0.2.7`. Le rappel JSON porte un identifiant tel que `[raw: 5891b5b522d5]` ; les archives ont l'extension `.log`.

## Intégrations agents

Le CLI propose aussi `compress` pour des fichiers ou l'entrée standard et `tool-output` pour une sortie déjà capturée, plus des intégrations MCP, HTTP et hooks d'agents activées sur demande. `install --client all --scope project` configure les clients du projet sans toucher à la configuration globale Codex. Voir le [guide des intégrations agents](docs/CLAUDE_CODEX.md), le [guide de release](docs/RELEASE.md) et les [hooks d'agents supplémentaires](docs/AGENT_HOOKS.md) pour ces usages. Chaque option, commande et variable affichée par `--help` est listée dans [la référence de la ligne de commande](docs/CLI-REFERENCE.md).

Exemples à copier depuis ce checkout (Bash) :

~~~bash
printf 'hello world\n' | lm-resizer compress
lm-resizer exec -- git log -20
~~~

`compress` lit le texte de stdin ; `tool-output` filtre une sortie déjà capturée. Son argument `--command` décrit la commande et ne l'exécute pas. Une petite sortie peut rester intacte.

Pour configurer Claude Code, Cursor et VS Code depuis la racine du projet :

~~~bash
lm-resizer install --client all --scope project
~~~

Cette commande écrit les fichiers du projet ; la configuration Codex est globale et reste intacte avec cette portée. Gemini CLI n'est pas couvert par `install` : utilisez `lm-resizer init --client gemini --project-dir .` ([guide des hooks d'agents](docs/AGENT_HOOKS.md)).

MCP expose des outils à un client compatible. `install-hooks` ajoute des consignes dans AGENTS.md ou CLAUDE.md et des scripts que l’agent peut suivre ; `init-native-hooks` installe des crochets natifs automatiques pour les clients pris en charge. Les deux approches sont facultatives.

### Crochets et permissions

Les crochets natifs (`lm-resizer init-native-hooks`) peuvent réécrire une commande Bash prise en charge en `lm-resizer exec -- <command>` ; `install-hooks` fournit des consignes et des scripts à l’agent. Pour Claude Code le crochet ne fait que réécrire : il n'accorde aucune permission, donc Claude Code demande l'accord pour la commande réécrite comme pour toute autre (vérifié sur Claude Code 2.1.294). Seul Codex exige que le crochet réponde `permissionDecision: allow`. Pour Cursor le crochet répond `permission: "ask"`, jamais `allow` ; Cursor documente `ask` comme non appliqué pour `preToolUse`, son effet n'y est donc pas vérifié. La commande réécrite ne correspond plus à une règle de permission écrite pour l'original : **une règle `deny` comme `Bash(cargo build)` n'arrête pas `lm-resizer exec -- cargo build`**. Ajoutez aussi une règle deny pour la forme enveloppée, par exemple `Bash(*exec -- cargo build*)`, ou n'installez pas le crochet. Seule une commande qu'une vue réduit vraiment est réécrite, et jamais une commande qui peut poser une question ou ne pas se terminer (`git push|pull|fetch`, `git credential`, `npm test`, `npm run server`, `make run-server`, `docker run`, `docker compose exec -T`, `ssh`, `sudo`, Terraform sans `-input=false`…) : `exec` retiendrait son invite ou son journal jusqu'à la fin ([liste](docs/KNOWN-MISSES.md)). Voir [SECURITY.md](SECURITY.md).

Le crochet ne réécrit une commande que si c'est une commande simple. Avec `cd <dir> && …`, un tube comme `| tail`, une redirection ou `&&`, il laisse la ligne brute : rien n'est raccourci et rien ne casse. Les agents écrivent souvent `cd <dir> && cargo test 2>&1 | tail` ; pour profiter du crochet, demandez-leur de lancer une commande prise en charge, comme `cargo build` seul, depuis le dossier du projet.

CCR (Compress-Cache-Retrieve) conserve du contenu récupérable par clé ; sa durée de vie par défaut est de 30 minutes. `bytes_saved` est signé : il additionne `original_bytes - compressed_bytes` des entrées possédant les deux compteurs, augmentations comprises. `net_bytes_saved` donne le même solde net.

## Statistiques de jetons reproductibles

`lm-resizer stats --markdown` affiche les comptes exacts du texte avec le tokenizer existant **tiktoken-rs / o200k_base** (famille GPT-4o). Les JSON `exec`, `tool-output` et `compress` exposent `original_tokens`, `compressed_tokens`, le gain signé `tokens_saved`, `tokenizer` et `token_count_method: "exact"`. Le compte inclut les marqueurs de récupération finaux ; un gain négatif signifie davantage de jetons en sortie. Cet encodage de référence ne mesure ni le tokenizer de Claude/Llama ni une facture fournisseur.

Les nouvelles entrées d'historique conservent les deux comptes. Les statistiques gardent les champs JSON existants d'octets et ajoutent les totaux mesurés et `measured_commands` / `unmeasured_commands`. Les anciennes entrées ne contiennent pas le texte à recompter : leur `estimated_tokens_saved` reste une estimation historique explicitement libellée, séparée des mesures. `discover`, `discover-sessions`, `eval` et `learn` comptent le texte original et filtré disponible : il s'agit de gains potentiels du filtre. Pour la compatibilité JSON, leur champ `estimated_tokens_saved` est un alias du gain potentiel réellement compté `tokens_saved`.

[Méthode, compatibilité et reproduction](docs/TOKEN-STATISTICS.md). Le banc de parité ci-dessus utilise `o200k_base`.

## Filtres natifs et mesures actuelles

Le produit utilise ses propres filtres Rust et TOML. Les commandes d'inspection explicites incluent `err`, `test`, `summary`, `json`, `deps`, `env`, `format`, `outline` et `dedup`. Les lectures de fichiers restent littérales. Pour un programme sans vue native, seuls un document JSON entier (réencodé en table ou compacté) et des suites d’au moins vingt lignes toutes préfixées par un niveau de journal sont pliés ; les autres sorties d’un programme inconnu et les lanceurs de recettes gardent leur corps brut. Un code non nul peut ajouter un en-tête `[FAIL]`, et un rappel tee peut suivre la sortie. Le contour syntaxique et la déduplication de blocs sont explicites.

**Moyenne tee compris : 20,81 %.** La médiane est de 0,00 % ; les 61 récupérations du brut et les codes de sortie du producteur passent tous, et le démarrage mesure environ 5 ms pour `lm-resizer --version` et environ 20 ms pour `lm-resizer exec -- echo hello` (médiane de 60 lancements, Linux, build release, machine chargée). Ces médianes de corpus ne sont pas une affirmation sur des dépôts vivants arbitraires. [Mesures actuelles, écarts exacts et limites](bench/native/windows-release/delivery.md).

`env` masque les noms contenant `PASSPHRASE` (y compris `PASSPHRASE_FILE`) et un composant de nom `PASS`. Cela masque volontairement aussi des noms inoffensifs comme `PASS_COUNT` ; le filtrage est prudent, fondé sur les noms et les formes d'URL à identifiants.

## Compiler depuis les sources

Le CLI requiert Rust **1.91 ou plus récent** ; `rust-toolchain.toml` épingle **1.95.0**, avec rustfmt et clippy. Utilisez rustup officiel si le compilateur de la distribution est trop ancien.

Prérequis système à installer avant Rust :

- **Debian 13 / Ubuntu** : `curl`, certificats HTTPS, Git, compilateur C (`cc`/`gcc`), compilateur C++ (`c++`/`g++`), en-têtes de la libc et éditeur de liens (`binutils`, installé avec GCC). Dans un terminal avec sudo (ou comme root sans `sudo`) :

~~~bash
sudo apt-get update
sudo apt-get install -y --no-install-recommends ca-certificates curl git gcc g++ libc6-dev
~~~

- **macOS** : installez les outils de ligne de commande Xcode (`xcode-select --install`) ; ils fournissent Git, Clang/Clang++, les en-têtes et le SDK. Terminez la boîte de dialogue d'installation avant de poursuivre.
- **Windows x86_64** : installez [Git for Windows](https://git-scm.com/downloads/win) et [Visual Studio Build Tools](https://visualstudio.microsoft.com/downloads/#build-tools-for-visual-studio-2022) avec **Développement Desktop en C++**, les outils **MSVC C++ x64/x86** et le **SDK Windows**. Si ces composants sont déjà présents, conservez-les.

La compilation est vérifiée sous Linux x86_64 avec Rust 1.95.0. Les autres plateformes restent à vérifier.

Téléchargez les sources du tag public (Bash ou PowerShell). `lm-resizer` garde son état dans `~/lm-resizer` : clonez depuis un autre dossier (par exemple `mkdir -p ~/src && cd ~/src` sous Bash, ou `New-Item -ItemType Directory -Force "$HOME\src" | Set-Location` sous PowerShell) plutôt que depuis votre dossier personnel :

~~~sh
git clone --branch v0.2.7 https://github.com/phuetz/lm-resizer.git
cd lm-resizer
~~~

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

   `--scope all` couvre les configurations du projet et les globales (`project` ou `global` seules fonctionnent aussi). Cette commande retire seulement l'entrée `lm-resizer` de `.mcp.json` et `.cursor/mcp.json` (clé `mcpServers`), de `.vscode/mcp.json` (clé `servers`) et la table `[mcp_servers.lm_resizer]` de `~/.codex/config.toml` (Codex utilise la portée globale) ; les autres serveurs, les fichiers JSON et `~/.codex/config.toml` restent même vides, leur origine étant inconnue. `--scope project` ne modifie pas la configuration globale Codex.

3. Les données enregistrées. Les archives de sortie brute, l'historique des commandes et la base CCR sont dans le dossier d'état, affiché comme `state_directory` par `lm-resizer config`. C'est `LM_RESIZER_STATE_DIR` si cette variable est définie ; sinon, c'est un sous-dossier `lm-resizer` de la première variable définie parmi `LOCALAPPDATA`, `XDG_STATE_HOME`, `HOME` et `USERPROFILE` : `~/lm-resizer` sous Linux et macOS sans `XDG_STATE_HOME`, `$XDG_STATE_HOME/lm-resizer` avec, `%LOCALAPPDATA%\lm-resizer` sous Windows. Supprimez les archives, vérifiez le dossier, puis retirez-le :

~~~bash
lm-resizer tee purge --all
lm-resizer config
rm -rf "$HOME/lm-resizer"
~~~

La dernière ligne ne retire que le dossier par défaut. Si `lm-resizer config` affiche un autre `state_directory`, supprimez exactement ce chemin, jamais son parent (`XDG_STATE_HOME` ou `LOCALAPPDATA` contiennent les données d'autres programmes). Si `LM_RESIZER_STORE` est défini, la base CCR est ce fichier : supprimez-le aussi.

4. Le binaire : `cargo uninstall` comme indiqué dans « Compiler depuis les sources », ou supprimez `~/.local/bin/lm-resizer`.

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
