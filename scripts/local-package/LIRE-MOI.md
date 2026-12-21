# LM Resizer 0.2.11 — prédistribution locale NON SIGNÉE

Cette archive d'essai contient les binaires Linux x86_64 statique et Windows
x86_64, la licence Apache-2.0 et les notices tierces. Aucune compilation, aucun
modèle local, aucun téléchargement ni compte n'est nécessaire pour l'utiliser.
Linux demande `sh`, `cp`, `chmod`, `sha256sum` (coreutils) ; Windows demande
PowerShell 5.1 ou ultérieur et le runtime Microsoft Visual C++ x64
(`VCRUNTIME140.dll`, plus l'UCRT du système). Ce runtime était déjà présent sur
la machine de recette Windows 11 ; il n'est pas fourni par cette archive.
Une machine Windows vierge sans ce runtime n'a pas été testée. Si Windows
signale cette DLL absente, conserver l'erreur et demander au mainteneur de préparer
le prérequis ; aucun compilateur n'est nécessaire. La durée d'installation sur
une machine vierge n'a pas été mesurée.

**Ce n'est pas une release signée.** Le SHA-256 permet de comparer les octets à
l'empreinte transmise séparément ; il ne garantit pas l'identité de l'auteur.
Pas de signature Authenticode, de certificat ni de signature de distribution.
Signature, certificat et publication restent au mainteneur. Si une protection
Windows refuse ce binaire ou les scripts, conserver le message et arrêter ;
ce mode d'emploi ne demande pas de désactiver une protection.

Vérifier l'empreinte du ZIP avec `sha256sum` (Linux) ou
`Get-FileHash -Algorithm SHA256` (PowerShell), puis l'extraire dans un nouveau
dossier. Ne pas lancer les installateurs de publication `install.sh` ou
`install.ps1` du dépôt : ils requièrent une release signée qui n'existe pas ici.

## Windows

Dans PowerShell, se placer dans le sous-dossier extrait `windows-x86_64` :

```powershell
$dest = Join-Path $env:USERPROFILE 'LM Resizer local 0.2.11'
& .\manage-windows.ps1 -Action install -Destination $dest
& "$dest\lm-resizer.exe" --version
& "$dest\lm-resizer.exe" exec --json --raw-on-failure -- cmd.exe /d /c 'echo premier essai'
& "$dest\lm-resizer.exe" exec --json --raw-on-failure -- cmd.exe /d /c 'echo ERROR: essai voulu & exit /b 7'
# $LASTEXITCODE doit valoir 7 apres ce dernier exec.
& "$dest\lm-resizer.exe" tee read IDENTIFIANT
& "$dest\lm-resizer.exe" stats --json
& "$dest\manage-windows.ps1" -Action uninstall -Destination $dest
```

Remplacer `IDENTIFIANT` par le hash donné dans `tee_hint: "[raw: …]"` par
`exec --json`. Pour récupérer les octets dans un fichier avec PowerShell 5.1,
utiliser `cmd.exe /d /c '"CHEMIN\lm-resizer.exe" tee read HASH > original.bin'` :
la redirection PowerShell 5.1 peut transcoder le texte.

## Linux

Se placer dans le sous-dossier extrait `linux-x86_64` :

```sh
dest="$HOME/LM Resizer local 0.2.11"
sh ./manage-linux.sh install "$dest"
"$dest/lm-resizer" --version
"$dest/lm-resizer" exec --json --raw-on-failure -- sh -c 'echo premier essai'
"$dest/lm-resizer" exec --json --raw-on-failure -- sh -c 'echo "ERROR: essai voulu"; exit 7'
# Le statut du dernier exec doit valoir 7.
"$dest/lm-resizer" tee read IDENTIFIANT > original.bin
"$dest/lm-resizer" stats --json
sh "$dest/manage-linux.sh" uninstall "$dest"
```

## Limites de cette installation

La destination doit être nouvelle et son parent exister. L'installation refuse
les destinations existantes et contrôle les empreintes internes. Aucun PATH,
profil shell, hook ou agent n'est configuré. Utiliser le chemin complet du binaire.
La désinstallation vérifie les fichiers installés avant de les retirer ; un
fichier modifié provoque un refus. Les fichiers ajoutés par l'utilisateur sont
conservés. Aucun nettoyage global n'est effectué.

Les sorties brutes et les statistiques restent dans le dossier d'état LM Resizer.
Pour un essai jetable, définir **avant le premier appel**
`LM_RESIZER_STATE_DIR` vers un nouveau dossier personnel dédié. La désinstallation
conserve cet état volontairement. Ne supprimer ensuite que le dossier d'essai
que vous avez vous-même choisi. Les journaux bruts peuvent contenir le contenu
des commandes exécutées : conserver cet état localement.

Une réduction n'est pas garantie pour chaque commande ; les échecs avec
`--raw-on-failure` restent bruts. Les mesures de recette utilisent un profil
neuf, sans purge des caches du système : ce n'est pas un démarrage matériel
à froid ni une mesure universelle. macOS, ARM et installation globale non testés.

Les documents de référence sous `docs` décrivent aussi des fonctions et parcours
de publication qui dépassent cette prédistribution. Ce fichier fait référence
pour son installation locale. Voir `PROVENANCE.json` à la racine de l'archive.
