# Publication de la candidate 0.2.9

La candidate n'est pas une release. Les signatures, l'identité Git publique,
le tag, le push et la release appartiennent au mainteneur. Aucun de ces gestes
n'est effectué par les contrôles de ce document.

## Conditions préalables

- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`
  et `cargo test --workspace --no-fail-fast --locked` doivent réussir sur l'arbre final.
  Exercer Windows avec Git, ripgrep et la toolchain MSVC sur le PATH.
- Rejouer `python3 scripts/demo.py <binaire>` et
  `python3 bench/public-checks/replay-failures.py <binaire>` sur le binaire candidat.
  Les deux scripts de contrôle de publication rejouent les cinq cas du second
  harnais. En mode `--json --stream`, vérifier les octets du flux sur stderr
  et lire un seul rapport JSON sur stdout.
- Tester installation, approbation/révocation de filtres, récupération,
  installation/désinstallation MCP dans un profil vierge sur chaque plateforme annoncée.
- Exporter uniquement l'arbre du commit retenu. `bench/real/`, les profils locaux,
  caches et anciens historiques ne doivent pas voyager. L'historique privé existant
  n'est pas assaini par un commit supprimant les fichiers : il ne doit pas être poussé.
- Sur cet export : `python3 scripts/check-public-tree.py <export>` puis
  `gitleaks dir --redact --ignore-gitleaks-allow --max-archive-depth 4 <export>`.
  Zéro alerte requis. Aucun fichier d'exclusion gitleaks n'est fourni.
  Le contrôle inclut les gzip, les adresses non classées et l'OCR des bitmaps.
  Un export absent, vide, illisible ou un OCR échoué ne valide pas le contrôle.
  L'absence de détection n'est pas une garantie universelle ; revoir les médias ajoutés.
- Compiler les artefacts avec les chemins remappés, contrôler leur contenu et leurs
  licences. Linux exige un binaire statique : `scripts/build-linux-static.sh` puis
  `LM_RESIZER_REQUIRE_STATIC=1 scripts/package-release.sh` avec le binaire indiqué
  par ce script. Ne pas confondre build natif dynamique et artefact portable.
- Rejouer les contrôles de release documentés dans [RELEASE.md](RELEASE.md).
  Une clé absente doit bloquer l'installateur avec `RELEASE_KEY_NOT_CONFIGURED`.
  Ne retirer aucune vérification de signature pour accélérer la publication.

## Ordre des gestes du mainteneur

1. Valider la tête exacte et le changelog. Une éventuelle fusion interne précède
   tous les nouveaux tests. Aucune fusion de l'historique privé dans le dépôt public.
2. Exporter la tête validée dans un répertoire vide, initialiser un dépôt neuf
   et fixer son identité Git publique dans sa configuration locale.
3. Choisir la clé RSA de signature hors du dépôt (la créer seulement si nécessaire),
   injecter uniquement sa partie publique dans les installateurs et créer l'unique
   commit racine. Tester les signatures valides et invalides sur ce nouvel arbre.
4. Refaire les balayages texte/OCR et `gitleaks git --redact .` sur ce dépôt neuf,
   vérifier un seul commit sans parent, recompiler et refaire les recettes.
5. Préparer les archives de chaque plateforme, les sommes et signatures. Vérifier
   l'installation en moins de cinq minutes sur des machines vierges ; aucun délai
   n'est revendiqué tant que cette mesure n'existe pas.
6. Créer le tag signé, pousser exclusivement la branche publique et ce tag,
   puis créer la release avec les artefacts vérifiés. Contrôler les téléchargements.

Le plan privé de livraison fixe le SHA à exporter et détaille les commandes du
mainteneur. Les valeurs de clé et d'identité ne sont jamais des données du produit.

## Limites de cette préparation

La démonstration fournie est mesurée sur une capture synthétique, pas sur des tâches
complètes d'agent. Les bancs historiques dont les corpus ne sont pas publiés ne
sont pas reproductibles depuis cet arbre. Aucune validation de signature publique,
installation à distance, plateforme non exercée ou suite rouge ne doit être annoncée
comme réussie. Le statut reste partiel tant que ces conditions sont ouvertes.
