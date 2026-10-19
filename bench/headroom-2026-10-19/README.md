# Banc de compression de la veille du 19/10/2026

Rejeu, tel quel, du banc de compression de la veille agentique d'octobre : même corpus figé (10 cas,
47 477 jetons `o200k_base`, 38 marqueurs), mêmes scripts, même Headroom (`headroom-ai==0.41.0`,
`python-lock.txt`). Headroom est seulement **exécuté** ; son code n'a pas été lu (salle blanche).

- `scripts/compression.py.txt`, `scripts/recovery.py.txt` : octets identiques aux scripts de la veille
  (SHA-256 `3d45452e…` et `76fe82e1…`). Le dépôt ne versionne aucun fichier `.py` ; `rejouer.sh` les
  recopie en `.py` hors du checkout.
- `corpus/` : les 10 cas et `manifest.json` (SHA-256 par cas, sondes).
- `reference-veille/` : résultats publiés par la veille.
- `resultats/<étiquette>/` : `binaire.txt` (nom, version et SHA-256 du binaire mesuré), résultats par
  cas, résumé, récupérations (`recovery-results.json` de la veille, `tee-recovery.json` : relecture à
  l'octet par `lm-resizer tee read` de chaque sortie qui l'annonce), sorties de LM Resizer.

```bash
LM_RESIZER_BIN=target/release/lm-resizer bench/headroom-2026-10-19/rejouer.sh <étiquette> [--publier]
```

HOME et TMPDIR sont isolés sous `$QA_ROOT/banc-<étiquette>` (par défaut `_qa/headroom-2026-10-19/` du
checkout, ignoré par git) ; une étiquette déjà employée est refusée. `HEADROOM_PY` (obligatoire) désigne
l'interpréteur de la venv Headroom, installée depuis `python-lock.txt` ; ce chantier a réutilisé celle de la
veille, sans la reconstruire. Sans `--publier`, rien n'est écrit dans le checkout.

`binaire.txt` identifie le binaire par son nom et son SHA-256. Ses lignes `revision` et `arbre_modifie` décrivent le
checkout d'où le lanceur est appelé, pas forcément la source du binaire : `avant-b2163b1` mesure un binaire
compilé depuis `git archive b2163b1` (SHA-256 `9c5e7803…`, identique à une compilation du checkout propre).

Le lanceur a été validé contre la référence : avec le binaire 0.2.6 de la veille (SHA-256 `91ee3ea6…`), il
redonne 38 951 / 32 685 / 21 545 jetons, comme `reference-veille/compression-summary.json`.

Venv reconstruite le 19/10/2026 (préparation 0.2.7) : `uv venv --python 3.11 hr && uv pip install --python hr/bin/python
-r bench/headroom-2026-10-19/python-lock.txt` installe `headroom-ai` 0.41.0 ; avec cette venv neuve et sans cache
tiktoken, le lanceur redonne les mêmes jetons et marqueurs, cas par cas, que `resultats/apres-b8b8b63/` (binaire 0.2.7,
SHA-256 `fc3456b5…`).
