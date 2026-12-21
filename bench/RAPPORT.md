# Démonstration synthétique fournie avec LM Resizer

L'ancien classement comparatif a été retiré : ses chiffres de réduction des
sorties de tests ne décrivaient plus le contrat 0.2.7. Aucun classement actuel
contre d'autres outils n'est revendiqué ici. Les autres documents de `history/`
et `native/` conservent des mesures explicitement historiques.

## Démonstration actuelle

Depuis la racine du checkout, avec un binaire fraîchement compilé :

```sh
cargo build --locked
python3 scripts/demo.py target/debug/lm-resizer
cargo test --test readme_example
```

La démonstration traite uniquement `fixtures/json-synthetic/json-jobs.txt`, une
capture synthétique : **36751 → 2700 octets**, **12735 → 1340 jetons** comptés
exactement par `tiktoken-rs/o200k_base`. `tee read` rend les octets d'origine ;
un second producteur vérifie le maintien d'un diagnostic et du code d'échec **7**.
Le résultat JSON est conservé dans [resultats.json](resultats.json).

Le test du README rejoue aussi les captures de son tableau. Les lanceurs de
tests reconnus gardent leur corps intégral en succès et en échec : leur réduction
automatique n'est plus un objectif. La route `tool-output` déclare la commande
et le statut d'un producteur déjà capturé ; elle ne l'exécute pas.

## Portée

Ces résultats ne mesurent ni une latence universelle, ni la qualité d'une tâche
d'agent, ni sa facture fournisseur. Les anciens résultats RTK/Headroom ne sont
pas réutilisés pour comparer cette candidate. Pour les limites et les commandes
exactes de chaque capture, voir [le guide](../docs/GUIDE.md#see-it-work).
