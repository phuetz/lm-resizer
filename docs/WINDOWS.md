# LM Resizer sous Windows x86_64

## Premier lancement depuis le dossier du projet

Dans PowerShell, après la compilation, essayez le programme local. Le préfixe
`.\` permet de vérifier exactement cette version, même si une autre se trouve
déjà dans le PATH.

```powershell
.\target\release\lm-resizer.exe --version
.\target\release\lm-resizer.exe exec -- cmd.exe /d /c echo hello
.\target\release\lm-resizer.exe tee list
.\target\release\lm-resizer.exe config
```

Cette version affiche `lm-resizer 0.2.11`, puis la deuxième commande affiche
`hello`. Avec les réglages par défaut, le premier `exec` crée l’état sous
`%LOCALAPPDATA%\lm-resizer`. Le champ `state_directory` de `config` indique
le dossier réellement utilisé. Les archives peuvent contenir tout ce qui
a été imprimé, y compris les lignes absentes de la vue courte.

## Binaire compilé localement

La clé publique de `install.ps1` sert à vérifier la signature. Même en local, gardez
les fichiers `.sha256` et `.sig` avec l’archive. Pour compiler depuis les sources,
suivez les prérequis et le bloc PowerShell du [guide](GUIDE.fr.md#install-from-source).
Pour une copie manuelle après `cargo build --release --locked`, choisissez un
dossier dédié. Ce bloc vérifie que la destination est libre et modifie uniquement
le PATH du terminal courant.

```powershell
$installBin = Join-Path $env:USERPROFILE 'Outils\LM Resizer'
New-Item -ItemType Directory -Force -Path $installBin | Out-Null
$exe = Join-Path $installBin 'lm-resizer.exe'
if (Test-Path -LiteralPath $exe) { throw "Déjà présent dans $installBin" }
Copy-Item -LiteralPath '.\target\release\lm-resizer.exe' -Destination $exe -ErrorAction Stop
$env:PATH = "$installBin;$env:PATH"
Get-Command lm-resizer.exe -All
lm-resizer --version
```

Pour continuer dans un autre terminal, utilisez le chemin complet, par exemple
`& "$env:USERPROFILE\Outils\LM Resizer\lm-resizer.exe" --version`. Les fichiers
d’accompagnement restent dans `skills/lm-resizer` du projet ou de l’archive.
Voir [leur copie dans un projet](CLAUDE_CODEX.md#add-project-instructions).

## Installation signée

Dans PowerShell :

```powershell
irm https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.ps1 | iex
```

Les archives signées de `v0.2.11` sont sur la [page de la version](https://github.com/phuetz/lm-resizer/releases/tag/v0.2.11).
L’installation publique reste à vérifier de bout en bout sous Windows.
**Aucune archive signée n’est publiée pour les tags v0.2.9 et v0.2.10.**

Pour une autre version signée, adaptez le numéro dans les exemples de cette
section. Utilisez le script du même tag que les trois fichiers correspondants,
ici nommés à titre d’exemple `lm-resizer-0.2.11-windows-x86_64.zip`, son
`.zip.sha256` et sa signature `.zip.sig`. Par défaut, le script place le binaire
dans `$HOME\.local\bin` et ajoute le dossier au PATH utilisateur s’il manque.
Les variables existantes du PATH restent sous leur forme d’origine. Un chemin
relatif est résolu depuis le dossier PowerShell courant. Un dossier contenant
`;` nécessite `LM_RESIZER_SKIP_PATH_UPDATE=1` et un appel par chemin complet.

### HTTPS et PowerShell 5.1

Si le téléchargement PowerShell échoue avec une erreur Schannel, Node.js peut
télécharger le script avec son propre moteur TLS. Dans PowerShell ou cmd.exe :

Node.js doit déjà être installé pour ce repli ; LM Resizer ne l’installe pas.

```text
node -e "require('https').get('https://raw.githubusercontent.com/phuetz/lm-resizer/v0.2.11/install.ps1',{rejectUnauthorized:true},r=>{if(r.statusCode!==200)throw Error('HTTP '+r.statusCode);r.pipe(require('fs').createWriteStream('lm-install-0.2.11.ps1',{flags:'wx'}));}).on('error',e=>{throw e;})"
powershell -NoProfile -File .\lm-install-0.2.11.ps1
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

Les deux méthodes vérifient les certificats. Un réseau d’entreprise peut
exiger sa configuration habituelle de proxy ou d’autorité de certification.

## Mise à jour manuelle et retrait

1. Utilisez `Get-Command lm-resizer.exe -All` pour identifier la copie active
   et `lm-resizer config` pour repérer les données à conserver. Fermez les
   commandes, serveurs MCP et proxys qui utilisent cette copie.
2. **Archive signée**. Reprenez le script et les trois fichiers de la nouvelle
   version, avec le même dossier de destination. En cas de verrou de partage,
   le remplacement est tenté au plus dix fois. Si le verrou persiste, fermez
   le programme qui utilise le fichier avant de réessayer.
3. **Copie manuelle**. Vérifiez le nouveau fichier par son chemin complet
   avec `--version`. Déplacez l’ancien fichier dans un dossier de sauvegarde
   hors du PATH, puis copiez le nouveau au même emplacement. Si le contrôle
   échoue, remettez l’ancienne copie en place. Pour une installation Cargo,
   gardez le même préfixe et suivez le [parcours Cargo](GUIDE.fr.md#install-from-source).
4. Ouvrez un nouveau terminal et vérifiez `where.exe lm-resizer` et la version
   du fichier retenu. Une modification de `$env:PATH` seule expire à la fermeture
   du terminal.

### Retirer le binaire installé par `install.ps1`

Suivez d’abord le [retrait des intégrations et des données](GUIDE.fr.md#désinstaller).
La commande `lm-resizer uninstall` retire des entrées MCP et laisse le binaire
en place. Fermez les processus qui l’utilisent. Dans le dossier affiché par
l’installeur, retirez uniquement `lm-resizer.exe`. Pour garder une copie,
déplacez ce fichier hors du PATH.

Si l’installeur a ajouté un dossier dédié à LM Resizer au PATH utilisateur,
ouvrez **Variables d’environnement → Variables utilisateur → Path → Modifier**
et retirez uniquement cette entrée. Conservez les dossiers partagés avec
d’autres outils. Avec `LM_RESIZER_SKIP_PATH_UPDATE=1`, la modification de
`$env:PATH` de l’exemple local expire à la fermeture du terminal. Ouvrez un
nouveau terminal et vérifiez les autres copies avec `where.exe lm-resizer`.

## Commandes et octets

Pour afficher l’aide dans un script, utilisez `lm-resizer --help` (code **0**).
Sans argument, `lm-resizer` affiche l’aide sur la sortie d’erreur et renvoie
le code **2** pour signaler qu’il manque une commande.

`exec` lance un programme, pas les alias du shell. Utiliser explicitement
l’hôte pour un script PowerShell ou une commande interne :

```powershell
lm-resizer exec -- pwsh -NoProfile -File 'C:\projet été\sortie.ps1'
lm-resizer exec -- cmd.exe /d /c 'dir /b'
lm-resizer exec -- cmd.exe /d /u /c 'echo été déjà reçu'
lm-resizer exec --raw-on-failure -- npm.cmd test
```

La troisième commande affiche `été déjà reçu`. La vue lit l’UTF-8 et l’UTF-16
valide avec marque d’ordre des octets (LE ou BE). Avec `cmd /u`, elle lit
aussi le texte UTF-16LE sans marque terminé par CRLF. Pour les autres flux
sans marque, préférez l’UTF-8. Les octets UTF-8 invalides apparaissent sous
la forme `\xNN`. L’archive conserve les octets initiaux, y compris CP850,
Windows-1252, les fins de ligne et les éventuelles marques d’encodage.

Si une commande manque, `exec` indique `command not found` et
`commande introuvable` avec le code **127**. Vérifiez son nom et le PATH.
Pour retrouver une sortie, utilisez la référence de `[tee:…]` ou le champ
`tee_hint` de `exec --json`. Si aucune référence n’est visible, lancez
`lm-resizer tee list`. Un préfixe unique du nom suffit. Une archive absente
ou un préfixe ambigu donne le code **1**.

Pour sauvegarder l’original, remplacez `IDENTIFIANT` par ce préfixe et
choisissez un fichier de sortie neuf. La redirection est effectuée dans
`cmd.exe` pour éviter le transcodage de Windows PowerShell 5.1.

```text
cmd.exe /d /c "lm-resizer tee read IDENTIFIANT > original.bin"
```

`--raw-on-failure` conserve la sortie d’échec sans ligne `[FAIL]` ajoutée.
Le code reste disponible dans `$LASTEXITCODE` et dans le champ JSON `exit_code`.
Avec `--stream` ou `--raw-on-failure`, la vue peut inclure une ligne
`[stderr]` pour séparer les deux flux. Ce libellé est absent de l’archive,
qui suit l’ordre d’arrivée des octets. Les empreintes CCR de `compress`
désignent l’entrée avant transformation.

## MCP et proxy local

`lm-resizer mcp` attend des requêtes JSON-RPC sur l’entrée standard. Le client
lance le programme et dialogue avec lui sur les flux standard. Il est donc
normal de ne voir aucune invite. Pour tester une commande littérale, utilisez
`lm-resizer proxy -- cmd.exe /d /c echo hello`. Pour un relais HTTP, utilisez
`serve`. L’exemple suivant suppose un service compatible déjà disponible
sur le port local 8080.

```powershell
lm-resizer serve --bind 127.0.0.1:0 --upstream http://127.0.0.1:8080
```

Le programme annonce le port attribué. Consultez `/stats` à cette adresse.
Arrêtez le relais avec Ctrl+C quand vous avez terminé.

## Recette reproductible

```text
python bench/public-checks/check_windows_contract.py --binary target/release/lm-resizer.exe --output target/windows-contract.json
powershell -NoProfile -File scripts/test-install-cleanup.ps1
pwsh -NoProfile -File scripts/test-install-cleanup.ps1
cargo test --locked --test windows_scripts_contract --test windows_utf16_contract
```

Le script Python indique le système utilisé. Un résultat sous Linux ne valide
pas le comportement de Windows. Les tests Rust couvrent notamment le PATH
dans un profil privé sous Windows et l’encodage des sorties.

Le banc `test-install-cleanup.ps1` exerce les fonctions PowerShell sans lancer
l’installeur. Sous Windows, il exécute sept groupes de contrôles. Sur les
autres systèmes, PowerShell 7 vérifie les deux fonctions de nettoyage, le
retour de la commande de version et la signature. Il signale les trois groupes
réservés à Windows par `SKIP`.

### Tester l’archive de publication sous Windows

Placez l’archive et son fichier `.sha256` dans le dossier passé à `-ArchiveDir`.
Ce test lance réellement l’installeur avec une signature d’essai.

```powershell
powershell -NoProfile -File scripts/test-install-binary.ps1 -ArchiveDir target/release-assets
pwsh -NoProfile -File scripts/test-install-binary.ps1 -ArchiveDir target/release-assets
```

Le test vérifie le refus d’une archive altérée et d’une version incorrecte,
ainsi que le fonctionnement sans `Get-FileHash` avec un chemin de modules invalide.
Il installe deux fois le binaire dans un profil privé, vérifie que le PATH
utilisateur conserve ses variables et contient une seule entrée pour le
dossier du binaire, puis contrôle le retrait manuel.
