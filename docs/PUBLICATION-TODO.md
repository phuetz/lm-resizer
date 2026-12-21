# Publication : décisions encore ouvertes

- Le dépôt public existe. Vérifier les anciennes références, les règles de protection et la source du site avant tout changement.
- Les tags `v0.2.9` et `v0.2.10` existent déjà et restent inchangés. Les manifestes sont alignés sur `0.2.11` ; la version `v0.2.11` est publiée et signée depuis le 21/12/2026. Reste à vérifier l'installation publique sous macOS et Windows.
- Les deux installateurs portent la clé publique, remplacée en `0.2.11`. Vérifier son empreinte par un canal indépendant et confirmer la disponibilité de la clé privée hors dépôt.

`PUBLICATION-URLS.json` inventorie les URLs actuelles du dépôt, des téléchargements,
des badges et du site, avec leurs fichiers et lignes. En cas de changement de destination,
actualiser aussi les variantes SSH, les métadonnées Cargo/npm, les installeurs,
les liens de compétences, les workflows et les exemples. Si le nom du paquet npm
change, traiter son scope séparément. Régénérer cet inventaire après modification des textes.
Commande : `python3 scripts/publication-urls.py` ; vérification sans modification :
`python3 scripts/publication-urls.py --check`. L’inventaire distingue les URLs
des lignes de référence exactes, dont les regex échappées de contrôle et les
profils auteur/propriétaire. Ces expressions demandent une relecture avant
remplacement. Les recettes WASM utilisent le nom d’archive renvoyé par
`npm pack --json`, y compris après changement de scope.

## Notices et données publiques des dépendances

`third-party/manifest.json` couvre toutes les dépendances externes du verrou,
y compris celles de développement, de compilation, de plateformes et de features.
`python3 scripts/check-third-party-notices.py` vérifie hors réseau le verrou,
chaque section et les quatre copies du fichier complet. Les recettes de paquets
appellent ce contrôle avant compilation. Pour régénérer, voir l’aide du script.
Les licences absentes des archives crates.io sont reprises des dépôts amont,
aux révisions indiquées dans `third-party/supplement-sources.json`.

Le choix MIT de r-efi évite la branche LGPL. option-ext est sous MPL-2.0 ; son
source amont inchangé est accessible à l’URL exacte incluse dans les notices.
Aucune dépendance à licence exclusivement GPL/LGPL n’a été trouvée dans le
verrou. Le runtime ONNX téléchargé par la feature optionnelle magika ne fait pas
partie des binaires par défaut ; tout artefact qui l’active nécessite une revue
complémentaire de ce runtime, de ses composants et du modèle avant livraison.

`third-party/public-data-classification.json` reproduit indépendamment les neuf
occurrences d’adresses (huit avis CRYPTOGAMS/ring, un certificat racine TLS) et
les deux tokens signalés par l’étude. Les tokens sont les entrées ordinaires aux
lignes 64986 et 186846 du vocabulaire tiktoken-rs : le build les décode, il ne
s’agit pas de noms de fixtures. Les valeurs sont identifiées par SHA-256 et
provenance, sans recopier les tokens dans les tests. Cette reproduction utilise
le CLI installé, dont le hash est consigné ; elle ne certifie pas les futurs
artefacts de la racine neuve. Aucun octet de notice ou de vocabulaire n’est retiré.
Les coordonnées d’auteurs des notices tierces restent publiques et sont comptées
séparément par le scanner, seulement pour les fichiers dont les empreintes
correspondent à l’inventaire généré. Le copyright autorisé reste permis.
Le scanner d’arbre respecte les chemins anonymes contractuels `/home/user` et
`/Users/user` ; la route REST minuscule `/users/...` ne désigne pas un dossier
macOS. Les captures historiques gzip restent intactes et leurs empreintes sont
vérifiées contre `results.json.gz`.

Pour le lot artefacts : ne pas appliquer les prénoms courts du scanner de source
directement aux octets ELF/PE. La revue a relevé d’autres entrées BPE ordinaires
avec ces motifs courts. Utiliser le contrôle de chemins binaires et une
classification avec provenance des tokens et notices, puis scanner chaque
artefact final ; le classement du CLI de référence ne suffit pas à le certifier.

## Racine neuve locale

`python3 scripts/prepare-public-root.py --output _qa/pret-public` prépare l’arbre
commité courant et une histoire à un seul commit collectif. Le dossier de sortie
doit être neuf : le script ne réécrit ni branche existante ni dépôt distant.
Les preuves et inventaires restent à côté des deux arbres, jamais dans le commit.
Cette préparation ne publie, ne signe et ne crée aucun tag.
