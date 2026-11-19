# Préparer un arbre public cohérent

Un export doit provenir d’une révision qui contient ensemble les fichiers de
préparation et leurs exceptions exactes dans
`tests::repository_has_no_python_runtime_surface`. Ne pas assembler un ancien
`src/main.rs` avec de nouveaux scripts Python.

## Incident du brouillon 0.2.7

L’arbre public `ab19f662b06e2385446c1103e65788717f2eced0` conserve les **561 blobs**
de `ee3d247f`, sans changement, et ajoute six fichiers de paquet local :

- `scripts/package-local.py` ;
- `scripts/local-package/LIRE-MOI.md` ;
- `scripts/local-package/build-windows.ps1` ;
- `scripts/local-package/check-package.py` ;
- `scripts/local-package/manage-linux.sh` ;
- `scripts/local-package/manage-windows.ps1`.

Le blob de `src/main.rs` est identique dans les deux révisions :
`a24b02077cc2affc59e3a740a40405e192159253`. Il ne s’agit pas d’une réécriture de
sa liste d’exceptions par l’exporteur. L’assemblage a conservé une révision trop
ancienne. `62476c81` contient ensemble ces six fichiers et les deux exceptions
nécessaires. La cohérence de cette surface ne dispense pas des contrôles de
confidentialité, de licences, de tests et de release sur la révision choisie.

## Pré-vol de l’export standard

`python3 scripts/prepare-public-root.py --output _qa/pret-public` vérifie désormais
l’archive en mémoire avant de créer le répertoire de sortie. Chaque fichier
Python exporté doit être nommé exactement dans le test Rust de cette même
archive. Les noms de manifestes Python interdits sont aussi refusés. Une forme
de liste non reconnue fait échouer le pré-vol ; aucune liste n’est déduite des
fichiers présents, aucune exception de dossier n’est ajoutée.

La base privée `51dbcab042` manque encore cinq exceptions de publication.
Le correctif `1db4253a74769566b6166befb87182136db6e729`, déjà présent dans
`9ed5026db9`, les ajoute dans `src/main.rs`. Il ne fait pas partie de `51dbcab042`.
Réconcilier cette correction existante avant de préparer cette base : ne pas
créer un second correctif pour ces mêmes exceptions. Le pré-vol refuse aussi
cette base incohérente, comme le test Rust.

## Réparation limitée du brouillon existant

Le mode `--repair-public-from DEPOT --revision REV --output SORTIE` reste un
outil de réparation d’une révision publique déjà assemblée. Il restaure les
deux exceptions de paquet local et ne remplace pas la sélection d’une révision
cohérente pour les prochains exports. La sortie doit être nouvelle.

Pour le brouillon 0.2.7, vérifier que le patch ne modifie que les deux lignes
attendues. Comparer aussi les **répertoires** à l’archive initiale et retirer les
répertoires de tests vides avant de livrer l’arbre. Rejouer ensuite la suite
publique, le pré-vol de release et le parcours utilisateur du binaire.
