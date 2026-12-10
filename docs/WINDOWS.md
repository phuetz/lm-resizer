# Windows : installation et récupération

Ces commandes de release s’appliquent après publication de la version 0.2.9.
Depuis un checkout, le script local `install.ps1` est utilisable dès que
l’archive, son fichier `.sha256` et sa signature `.sig` sont disponibles, et
que le script porte la clé de release (celui d’un tag publié la porte).

## Binaire compilé localement, avant publication

La clé publique figure dans `install.ps1`. Une installation depuis une archive locale
utilise également les fichiers `.sha256` et `.sig` de cette archive. Pour compiler depuis ce checkout,
suivre les prérequis et le bloc PowerShell du [README](../README.fr.md#install-from-source).
Si le binaire Release est déjà construit, une copie manuelle évite une seconde
compilation et ne modifie que le PATH du terminal courant :

```powershell
$installBin = Join-Path $env:USERPROFILE '.local\bin'
New-Item -ItemType Directory -Force -Path $installBin | Out-Null
Copy-Item -LiteralPath '.\target\release\lm-resizer.exe' -Destination $installBin
$env:PATH = "$installBin;$env:PATH"
lm-resizer --version
```

Cette copie n’est pas une installation signée ni une installation Cargo ;
la désinstallation consiste à supprimer le fichier copié. Le binaire se
construit avec `cargo build --release --locked` ; `--offline` interdit les
téléchargements si toutes les dépendances sont déjà en cache. La fabrication
des artefacts de publication utilise `node scripts/build-release-artifact.cjs native`
(Node.js requis, chemins de compilation remappés), puis `scripts/package-release.ps1`.
Les skills restent dans `skills/lm-resizer` du checkout ou de l’archive ; voir
leur [copie dans un projet agent](CLAUDE_CODEX.md#add-project-instructions).

## HTTPS et PowerShell 5.1

Si le téléchargement PowerShell échoue avec une erreur Schannel, Node.js peut
télécharger le script avec son propre moteur TLS. Dans PowerShell ou cmd.exe :

Node.js doit déjà être installé pour ce repli ; LM Resizer ne l’installe pas.

```text
node -e "require('https').get('https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.9/install.ps1',{rejectUnauthorized:true},r=>{if(r.statusCode!==200)throw Error('HTTP '+r.statusCode);r.pipe(require('fs').createWriteStream('lm-install-0.2.9.ps1',{flags:'wx'}));}).on('error',e=>{throw e;})"
powershell -NoProfile -ExecutionPolicy Bypass -File .\lm-install-0.2.9.ps1
```

Le fichier doit être nouveau. Le script essaie HTTPS PowerShell avec TLS 1.2,
puis Node si disponible. La signature de l’archive (clé du mainteneur écrite
dans le script) et le SHA-256 sont toujours contrôlés avant extraction et
la version du binaire est vérifiée avant installation. Le calcul du hash et
l’extraction ne nécessitent ni `Get-FileHash` ni le module Archive ; un
`PSModulePath` hérité de PowerShell 7 ne les empêche donc pas.

Autre possibilité : télécharger l’archive Windows, son sidecar `.sha256` et sa
signature `.sig` sur une autre machine, puis les placer ensemble dans un dossier local.
Dans PowerShell, avec le script issu du même checkout/tag :

```powershell
$env:LM_RESIZER_RELEASE_BASE_URL = 'C:\Téléchargements\assets vérifiés'
$env:LM_RESIZER_INSTALL_DIR = 'C:\Outils\LM Resizer'
$env:LM_RESIZER_SKIP_PATH_UPDATE = '1'
& .\install.ps1
$env:PATH = "$env:LM_RESIZER_INSTALL_DIR;" + $env:PATH
lm-resizer --version
```

Aucune validation TLS n’est désactivée. Un réseau exigeant un proxy ou une
autorité d’entreprise peut encore demander sa configuration habituelle ; le
repli n’est pas une réparation de Schannel.

## Retirer le binaire installé par `install.ps1`

Fermez les processus LM Resizer qui utilisent le binaire. Retirez uniquement
`lm-resizer.exe` du dossier affiché par l’installeur. Vous pouvez le déplacer
dans un dossier hors du PATH pour conserver la copie.

Si l’installeur a ajouté un dossier dédié à LM Resizer au PATH utilisateur,
ouvrez **Variables d’environnement → Variables utilisateur → Path → Modifier**
et retirez la ligne de ce dossier. Conservez une entrée partagée avec d’autres
outils. Avec `LM_RESIZER_SKIP_PATH_UPDATE=1`, la mise à jour du PATH de
l’exemple précédent expire à la fermeture du terminal. Ouvrez un nouveau
terminal pour vérifier les chemins encore disponibles avec `where.exe lm-resizer`.

## Commandes et octets

`exec` lance un programme, pas les alias du shell. Utiliser explicitement
l’hôte pour un script PowerShell ou une commande interne :

```powershell
lm-resizer exec -- pwsh -NoProfile -File 'C:\projet été\sortie.ps1'
lm-resizer exec -- cmd.exe /d /c 'dir /b'
lm-resizer exec --raw-on-failure -- npm.cmd test
```

Le tee garde les octets d’origine, y compris CP850 et CRLF. La vue texte d’un
flux non UTF-8 signale ses octets invalides par `\xNN` ; elle ne devine pas la
page de code. Pour lire des accents directement, configurer le producteur en
UTF-8. Pour sauvegarder un tee sans le transcodage de redirection de Windows
PowerShell 5.1, utiliser cmd.exe, ou une capture binaire par subprocess :

```text
cmd.exe /d /c "lm-resizer tee read IDENTIFIANT > original.bin"
```

`--raw-on-failure` conserve le corps brut après un échec, sans ajouter de ligne
`[FAIL]` ; le statut reste dans le JSON et le code de sortie du processus. La
capture séparée stdout/stderr de ce mode reste explicitement signalée ; une
frontière `[stderr]` peut apparaître dans la vue, jamais dans le tee. Les hashes CCR affichés
par `compress` désignent maintenant l’entrée avant les transformations.

## Recette reproductible

```text
python bench/public-checks/check_windows_contract.py --binary target/release/lm-resizer.exe --output target/windows-contract.json
powershell -NoProfile -File scripts/test-install-binary.ps1 -ArchiveDir target/release-assets
pwsh -NoProfile -File scripts/test-install-binary.ps1 -ArchiveDir target/release-assets
```

Le premier script indique le système réellement utilisé : un résultat Linux
ne vaut pas une recette Windows. Le second vérifie installation, archive
altérée, version incorrecte et absence de `Get-FileHash` avec un chemin de
modules invalide. Il installe deux fois le binaire dans un profil de test et vérifie
que le PATH utilisateur conserve ses variables et contient une seule entrée pour le binaire.
