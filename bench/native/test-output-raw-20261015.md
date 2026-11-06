# Sorties de tests brutes — 15 octobre 2026

La réduction automatique des lanceurs de tests est supprimée, succès comme échec. Un test peut imprimer un historique sans hash, une ligne vide ou du texte ressemblant au protocole du lanceur. Le statut et les drapeaux ne permettent pas de distinguer ces lignes. Le résumé reste une demande explicite.

| Référence | Médiane | Moyenne | Récupérations / codes | Vues égales |
|---|---:|---:|---:|---:|
| `6bdc633`, chiffres de son README, non rejoué ici | 30,43 % | 35,14 % | 61/61 | 39/61 |
| Dernière revue, avant ce changement | 4,87483530961792 % | 27,608456520340397 % | 61/61 | 34/61 |
| Rejeu de cette correction, 61 captures × 3 | **0 %** | **20,806264519834684 %** | **61/61** | **34/61** |

Baisse par rapport à la dernière revue : −4,87483530961792 points de médiane et −6,802192000505713 points de moyenne. Par rapport aux chiffres annoncés à `6bdc633` : −30,43 et −14,333735480165316 points. À cette date les seuils étaient **4,87 % et 27,60 %**. Les seuils actuels sont **0,00 % / 23,09 %** ; cette mesure reste inférieure à la moyenne requise et le rejeu sort en code 1. C’est un coût de conservation accepté pour le correctif, pas une validation de l’objectif de compression ou une décision de publication.

Le script historique de rejeu et son corpus ne sont pas distribués.

Les anciens scripts de rejeu ne sont pas distribués ; ces résultats sont historiques.
Pour les contrats actuels, utiliser `python3 bench/public-checks/replay-failures.py <binaire>`
et les tests Rust du dépôt.

Linux, même corpus épinglé et tokenizer `o200k_base`. Binaire SHA-256 `05fde6b5af1467656e0afb9178b4068312bcfae5ef4d40917e56535a915d0c37`. Oracle épinglé et environnement Python existants réutilisés. Headroom non rejoué ; ses anciennes valeurs n’établissent pas un résultat nouveau. Les historiques détaillés des corrections précédentes restent dans les rapports du banc et dans Git.

Les commandes qui rendent un corps brut n’offrent plus d’économie sur ce corps. `exec`, `tool-output`, `pipe` et MCP conservent le statut ; un en-tête `[FAIL]` peut s’ajouter, sans suppression de ligne. Les interfaces de résumé explicites et les visionneuses de journaux restent hors de cette garantie, voir [les limites](../../docs/KNOWN-MISSES.fr.md).
