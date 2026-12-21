# Contrôles avant publication

Les manifestes sont alignés sur 0.2.11. Les tags publics `v0.2.9` et `v0.2.10`
désignent des révisions antérieures sans binaires signés et restent inchangés. Les deux
installateurs contiennent déjà la clé publique. La version `v0.2.11` est
publiée et signée depuis le 21/12/2026. La création du tag suivant reste le geste
du mainteneur après validation de la CI et des preuves de plateforme.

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

1. Choisir une version disponible et aligner manifestes, valeurs par défaut,
   notes, exemples et inventaire des URL. Valider le contenu exact à exporter.
2. Examiner séparément l’historique public, les anciennes branches, les tags
   et la source du site. Une révision propre ne retire aucun objet antérieur.
   Conserver l’historique privé hors de la branche publique. Un export neuf
   permet de vérifier les seuls fichiers destinés à la publication.
3. Vérifier l’empreinte indépendante de la clé déjà présente et la disponibilité
   de la clé privée hors dépôt. Éprouver l’acceptation et le refus de signatures
   sur des données de test isolées. Ne jamais graver une clé de test dans la livraison.
4. Refaire les contrôles sur l’export puis sur la révision publique retenue.
   Examiner séparément les résultats de `gitleaks git --redact .` sur l’historique.
5. Pour un nouveau tag approuvé, suivre le [guide de publication](RELEASE.md).
   Contrôler les archives et leurs sommes avant signature hors ligne. Vérifier
   les installations et les téléchargements sur chaque plateforme avant
   d’afficher les commandes sur le site. Mesurer la durée sur une machine vierge.

## Limites de cette préparation

La démonstration fournie est mesurée sur une capture synthétique, pas sur des tâches
complètes d'agent. Les bancs historiques dont les corpus ne sont pas publiés ne
sont pas reproductibles depuis cet arbre. Aucune validation de signature publique,
installation à distance, plateforme non exercée ou suite rouge ne doit être annoncée
comme réussie. Le statut reste partiel tant que ces conditions sont ouvertes.
