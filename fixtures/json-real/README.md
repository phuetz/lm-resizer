# Sorties JSON réelles (19/10/2026)

Oracles de `src/json_columns.rs`. Chaque fichier est la sortie brute d'une vraie commande, capturée le
19/10/2026, sans retouche sauf mention.

| Fichier | Commande | Retouche |
|---|---|---|
| `cargo-metadata.json` | `cargo metadata --format-version 1 --no-deps` dans ce dépôt (base `b2163b1`) | chemin du checkout remplacé par `/work/lm-resizer` |
| `ollama-tags.json` | `curl -s http://<serveur Ollama>:11434/api/tags` | aucune |
| `ollama-generate.ndjson` | `curl -s …/api/generate -d '{"model":"llama3.1:8b","prompt":"List three prime numbers.","options":{"num_predict":40,"temperature":0}}'` (flux NDJSON de l'API) | aucune |
| `github-tree.json` | `curl -s -H 'Accept: application/vnd.github+json' https://api.github.com/repos/serde-rs/json/git/trees/master?recursive=1` : même JSON que `gh api repos/serde-rs/json/git/trees/master?recursive=1`, sans identifiants | aucune |
| `github-tags.json` | `curl -s https://api.github.com/repos/serde-rs/json/tags?per_page=8` (API publique, sans identifiants), capturé pour l'exemple du README de la 0.2.7 | aucune |
| `docker-image-inspect.json` | `docker image inspect postgres:15-alpine redis:7-alpine` (images publiques) | aucune |
| `npm-ls.json` | `npm ls --json --all` dans une installation isolée de `@colbymchenry/codegraph@1.6.2` | aucune |
| `rg-json.ndjson` | `rg --json "fn " src/json_columns.rs src/structured_views.rs` dans ce dépôt, en cours de chantier (NDJSON `begin`/`match`/`end`/`summary`) | aucune |

Balayage avant commit : aucun chemin personnel, aucune adresse électronique ; seule l'URL publique du
dépôt figure dans `cargo-metadata.json`, comme dans `Cargo.toml`.
