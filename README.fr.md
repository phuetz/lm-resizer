# LM Resizer

[English](README.md) · [Plaquette de deux pages (PDF)](docs/plaquette/lm-resizer.fr.pdf)

Les agents de code lisent de longues sorties de commandes, et chaque ligne consomme des jetons. LM Resizer leur montre une version plus courte et garde l’original sur votre ordinateur, à une commande de distance.

C’est un petit programme qui tourne en local. Il ne demande ni compte ni modèle de langage.

![LM Resizer reconnaît le format d’une sortie, regroupe les répétitions, garde les exceptions et conserve l’original : 240 tâches en JSON passent de 12 735 à 1 340 jetons](docs/plaquette/lm-resizer.fr.webp)

## Avant et après

Une commande renvoie 240 tâches en JSON. Votre agent devrait lire 240 blocs comme celui-ci :

~~~json
  {
    "id": "JOB-0000",
    "status": "ok",
    "region": "eu-west",
    "duration_ms": 42,
    "retries": 0,
    "message": "completed normally"
  },
~~~

Avec LM Resizer, il lit ceci à la place (extrait, `…` marque les lignes coupées dans cette page). Pour le rejouer, lancez la commande depuis un clone de ce dépôt :

~~~console
$ lm-resizer tool-output --command 'curl -s https://api.example.test/jobs' --input fixtures/json-synthetic/json-jobs.txt
…
# every row: region=eu-west
# default: status=ok duration_ms=42 retries=0 message="completed normally"
# rows: id
JOB-0000
JOB-0001
…
JOB-0167 status=failed duration_ms=9876 retries=3 message="E_BILLING_7391 invoice rejected"
…
JOB-0239
~~~

La sortie passe de 12 735 jetons à 1 340, et la seule tâche en échec saute aux yeux. L’original reste lisible, à l’octet près.

Ces tâches sont des données d’exemple qui conviennent bien à l’outil. Sur de vraies sorties, le gain varie :

| Sortie | Jetons avant | Jetons après |
|---|---:|---:|
| [`cargo metadata`](fixtures/json-real/cargo-metadata.json) | 9 075 | 3 322 |
| [Liste de tags de l’API GitHub](fixtures/json-real/github-tags.json) | 1 585 | 967 |
| [`cargo test` avec un échec](bench/corpus/cargo_fail.txt) | 792 | 792 |

Les résultats de tests restent entiers, c’est voulu. Les jetons sont comptés avec `o200k_base`, et nos tests rejouent chaque chiffre de cette page.

## Installer

Linux x86_64 et macOS (il faut `openssl`) :

~~~bash
curl -fsSL https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.sh -o install.sh && sh install.sh
~~~

Windows x86_64, dans PowerShell :

~~~powershell
irm https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.ps1 | iex
~~~

L’installateur contrôle la signature, le SHA-256 et la version avant d’installer quoi que ce soit. Sous Linux et macOS, ajoutez `~/.local/bin` à votre PATH s’il n’y est pas encore. Tous les fichiers sont sur la [page de la version](https://github.com/phuetz/lm-resizer/releases/tag/v0.2.11).

Pour compiler depuis les sources, il faut [Rust](https://rustup.rs) 1.91 ou plus récent et un compilateur C/C++ :

~~~bash
cargo install --locked --git https://github.com/phuetz/lm-resizer lm-resizer
~~~

Le guide détaille les [outils à installer d’abord sous Linux, macOS et Windows](docs/GUIDE.fr.md#install-from-source).

## Utiliser

| Commande | Ce qu’elle fait |
|---|---|
| `lm-resizer exec -- git log -20` | Lance la commande et affiche la version courte |
| `lm-resizer tee list` | Liste les originaux conservés |
| `lm-resizer tee read <id>` | Affiche un original en entier |
| `lm-resizer gain` | Affiche ce que vous avez économisé |

`exec` renvoie le même code de sortie que la commande lancée.

## Connecter votre agent

Depuis le dossier de votre projet, pour Claude Code :

~~~bash
lm-resizer init --client claude --project-dir .
~~~

Les commandes simples comme `git log -20` passent alors automatiquement par LM Resizer. Les commandes combinées (tubes, redirections) et les lancements de tests ne sont pas touchés. Remplacez `claude` par `codex`, `gemini`, `copilot` ou `cursor` pour un autre agent.

Si votre agent a déjà un fichier de réglages, `init` s’arrête sans y toucher. L’option `--force` remplace tout le fichier : sauvegardez-le d’abord.

Pour le retirer :

~~~bash
lm-resizer uninstall-hooks --client claude --project-dir .
~~~

Si vous avez des règles d’autorisation sur certaines commandes, lisez [comment elles s’appliquent une fois la commande enveloppée (anglais)](docs/CLAUDE_CODEX.md). LM Resizer peut aussi servir de serveur MCP : `lm-resizer install --client claude`.

## Limites

- **Certaines sorties ne raccourcissent pas.** Les sorties courtes ou irrégulières restent souvent telles quelles.
- **Une version courte peut omettre un détail.** Pour un contrôle de sécurité ou un bug subtil, lisez l’original.
- **Votre facture ne baissera pas forcément autant.** Nous avons mesuré des sorties de commandes, pas des sessions d’agent entières.

## En savoir plus

[Guide complet](docs/GUIDE.fr.md) · [FAQ](docs/FAQ.fr.md) · [Limites connues](docs/KNOWN-MISSES.fr.md) · [Toutes les commandes](docs/CLI-REFERENCE.md) · [Windows](docs/WINDOWS.md) · [Sécurité (anglais)](SECURITY.md) · [Journal des versions (anglais)](CHANGELOG.md) · [Contribuer (anglais)](CONTRIBUTING.md)

Licence Apache-2.0. [Crédits](THIRD-PARTY-NOTICES).
