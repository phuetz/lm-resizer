# Corpus synthétique d'échecs dispersés

Depuis la racine, avec Python 3 et un binaire Linux compilé depuis cette révision :

```sh
python3 bench/public-checks/replay-failures.py /chemin/vers/lm-resizer
```

Le script produit 900 événements déterministes, sept diagnostics isolés, dont un message de terminaison et un plantage, et utilise un état temporaire. Il vérifie les codes de retour, la présence de chaque ligne de diagnostic, et la restitution octet par octet par `tee read` lorsque l'archive existe (sinon, la vue doit contenir l'intégralité du texte). Il teste les captures `exec` avec succès, échec filtré et `--raw-on-failure`, la vue `err`, et un producteur synthétique nommé `journalctl` pour exercer le filtre en `--stream`. Les tailles affichées désignent la vue finale seule : en `--stream`, le texte intégral a déjà été émis avant cette vue. Un hash SHA-256 permet de vérifier le corpus.

Ce corpus ne couvre pas tous les formats de commandes, langues, signaux ou sorties non UTF-8. Le producteur `journalctl` est un script exécutable Unix ; les tests Rust ciblés de la terminaison sont portables.

Le chemin historique de la cible `tests/corpus_failures/rejouer.py` est également conservé ; il exécute le même contrôle (seule la ligne d’aide diffère). Les deux scripts sont des outils de test hors exécution du CLI.
