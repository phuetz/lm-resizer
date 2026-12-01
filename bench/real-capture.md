# Capturer une commande réelle et vérifier les faits visibles

Ce banc facultatif reprend l'oracle indépendant du banc `bench/real` de la
branche `feat/compression-comme-rtk-2026-10-03`. Il complète le comparatif de
fixtures : il capture une commande réelle une seule fois, puis rejoue ces mêmes
octets et le même code de sortie avec un ou plusieurs binaires LM Resizer.
Le rejeu crée un exécutable de même nom que la commande, pour conserver le
routage des filtres. Il ne clone ni n'installe de dépôt ou de dépendance.

Sous Linux ou macOS, avec Python 3, choisir des chemins neufs dans un espace
privé. Le contenu peut révéler des données du dépôt ou de la machine ; il ne
doit pas être commité ni transmis sans relecture.

```sh
python3 bench/public-checks/real-capture.py self-test
python3 bench/public-checks/real-capture.py capture --directory /chemin/depot \
  --output /chemin/prive/capture --kind log -- git log -n 40
python3 bench/public-checks/real-capture.py replay --capture /chemin/prive/capture \
  --output /chemin/prive/rejeu --binary /chemin/lm-resizer
python3 bench/public-checks/real-capture.py compare --capture /chemin/prive/capture \
  --output /chemin/prive/comparaison --before /chemin/avant --after /chemin/apres --rounds 5
```

Chaque rejeu exige un nouveau dossier. Il vérifie les empreintes des flux,
le code de sortie du producteur et du CLI, et la récupération du brut par
`tee read` à l'octet près. Il enregistre la vue, les faits manquants, les
empreintes, les comptes de jetons rapportés par le CLI et les durées du rejeu
direct et via `exec`. Les temps incluent le démarrage des processus et dépendent
de la machine ; leur différence n'est ni le temps de la commande réelle ni une
facture fournisseur. Le script sort en code 1 si un fait, le code ou le brut
manque. Comparer les résultats de plusieurs binaires sur **la même capture**.
`compare` alterne l'ordre avant/après entre répétitions, lance un processus neuf
à chaque fois et conserve les échantillons et leur médiane. Il échoue si un des
rejeux perd un fait, son code ou son original. Les caches système ne sont pas
vidés ; une seule capture et quelques répétitions ne décrivent pas une latence
universelle. Cette comparaison ne remplace pas l'ancien banc entrelacé avec RTK.

L'oracle `cat` exige l'égalité visible exacte, y compris les espaces et la fin
de ligne ; `grep` conserve le chemin, le numéro, le texte exact et les doublons
des correspondances, indentation comprise ; `recursive`
conserve les répertoires et leurs entrées ; `log` lie chaque auteur et chaque
ligne de corps au bon commit ; `ordered` conserve les lignes dans l'ordre ;
`lines` conserve les lignes et leurs multiplicités. `test` accepte de résumer
les noms des tests Cargo réussis et les seules décorations de progression
pytest, mais exige les autres lignes. Aucun oracle ne décode une référence de
vue ou ne confond les faits lisibles avec les données archivées.

La capture refuse les flux simultanés stdout et stderr : leurs positions
relatives ne peuvent pas être reconstruites après une capture séparée. Elle
refuse aussi les sorties non UTF-8 et les processus terminés par un signal.
Les oracles autres que `cat` ne vérifient pas tous les espaces ni toutes les
relations possibles entre lignes ; leur résultat ne prouve donc pas la
conservation universelle des informations. Le script ne vérifie pas les
compteurs de jetons par un second tokenizer et ne compare pas RTK ou Headroom.
