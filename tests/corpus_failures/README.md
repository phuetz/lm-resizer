# Corpus synthétique d'échecs dispersés

Depuis la racine du dépôt, lancez le contrôle avec Python 3 et le binaire compilé depuis cette révision. Sous Windows, indiquez le chemin de `lm-resizer.exe`.

```sh
python3 bench/public-checks/replay-failures.py /chemin/vers/lm-resizer
```

Le script produit 900 événements déterministes dont sept diagnostics isolés. Il vérifie le code de retour du processus et celui du rapport JSON, la présence de chaque diagnostic et la restitution octet par octet par `tee read` quand une archive existe. Sans archive, la vue doit contenir l'intégralité du texte. L'empreinte SHA-256 identifie les octets du corpus.

Le banc couvre le succès et l'échec de `exec`, le mode `--raw-on-failure`, la vue `err` et le filtrage d'un journal en direct. Avec `--json --stream`, stderr reçoit le corpus intégral et stdout un seul rapport JSON. La taille de la vue mesure le champ `output` de ce rapport. Le producteur synthétique s'appelle `journalctl` sous Unix et `journalctl.cmd` sous Windows.

Le chemin historique `tests/corpus_failures/rejouer.py` lance le même contrôle. Les deux points d'entrée restent indépendants de l'exécution du CLI. Ce corpus ne couvre pas tous les formats de commande, langues, signaux ou sorties non UTF-8.
