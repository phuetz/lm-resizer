#!/usr/bin/env bash
# Rejeu du banc de compression de la veille du 19/10/2026, scripts et corpus identiques.
# Les scripts sont conservés en `.py.txt` (le dépôt ne versionne aucun fichier Python) et
# recopiés en `.py` hors du dépôt. Rien n'est écrit dans le checkout sauf avec --publier.
#
#   bench/headroom-2026-10-19/rejouer.sh <étiquette> [--publier]
#
# LM_RESIZER_BIN choisit le binaire mesuré (défaut : target/release/lm-resizer du checkout).
# HEADROOM_PY (obligatoire) désigne l'interpréteur où headroom-ai==0.41.0 est installé
# (python-lock.txt). QA_ROOT reçoit les copies de travail (défaut : _qa/ du checkout, ignoré).
# TIKTOKEN_CACHE_DIR, s'il est défini, évite de retélécharger le vocabulaire o200k_base.
set -euo pipefail
HERE=$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)
REPO=$(cd -- "$HERE/../.." && pwd)
LABEL=${1:?usage: rejouer.sh <étiquette> [--publier]}
PUBLIER=${2:-}
LMR_BIN=$(readlink -f "${LM_RESIZER_BIN:-$REPO/target/release/lm-resizer}")
: "${HEADROOM_PY:?HEADROOM_PY doit désigner le python de la venv Headroom}"
QA=${QA_ROOT:-$REPO/_qa/headroom-2026-10-19}/banc-$LABEL
test ! -e "$QA" || { echo "refus : $QA existe déjà, choisir une autre étiquette" >&2; exit 2; }
mkdir -p "$QA/bin" "$QA/home" "$QA/tmp" "$QA/banc/bruts" "$QA/banc/corpus" "$QA/scripts"
cp -- "$HERE/corpus/"* "$QA/banc/corpus/"
for script in compression recovery; do cp -- "$HERE/scripts/$script.py.txt" "$QA/scripts/$script.py"; done
ln -s -- "$LMR_BIN" "$QA/bin/lm-resizer"
export OUT=$QA HOME=$QA/home TMPDIR=$QA/tmp PATH=$QA/bin:$PATH
export HEADROOM_OFFLINE=1 HF_HUB_OFFLINE=1 HEADROOM_TELEMETRY=off HEADROOM_BEACON=off DO_NOT_TRACK=1
{
  printf 'binaire: %s\n' "$(basename -- "$LMR_BIN")"
  printf 'version: %s\n' "$(lm-resizer --version)"
  printf 'sha256: %s\n' "$(sha256sum "$LMR_BIN" | cut -d' ' -f1)"
  printf 'revision: %s\n' "$(git -C "$REPO" rev-parse HEAD)"
  printf 'arbre_modifie: %s\n' "$(git -C "$REPO" status --porcelain --untracked-files=no | wc -l)"
} | tee "$QA/banc/binaire.txt"
"$HEADROOM_PY" -I "$QA/scripts/compression.py" > "$QA/banc/compression.log"
"$HEADROOM_PY" -I "$QA/scripts/recovery.py" > "$QA/banc/recovery.log"
# Résumé au format de compression-summary.json, puis récupération à l'octet par `tee read`
# de chaque sortie LM qui annonce un identifiant `[tee:…]`.
python3 -I - "$QA/banc" <<'EOF'
import collections, hashlib, json, pathlib, re, subprocess, sys
banc = pathlib.Path(sys.argv[1])
results = json.loads((banc/'compression-results.json').read_text())
totals = collections.OrderedDict()
for r in results:
    t = totals.setdefault(r['tool'], dict(tool=r['tool'], input_tokens=0, output_tokens=0, probes_ok=0, probes_total=0))
    for k in ('input_tokens', 'output_tokens', 'probes_ok', 'probes_total'):
        t[k] += r[k]
for t in totals.values():
    t['saved_tokens'] = t['input_tokens'] - t['output_tokens']
    t['saved_percent'] = round(100 * t['saved_tokens'] / t['input_tokens'], 2)
(banc/'compression-summary.json').write_text(json.dumps(list(totals.values()), ensure_ascii=False, indent=2))
recoveries = []
for case in json.loads((banc/'corpus/manifest.json').read_text()):
    text = (banc/'bruts'/(case['id'] + '.lm-resizer.output.txt')).read_text()
    raw = (banc/'corpus'/case['file']).read_bytes()
    found = re.search(r'lm-resizer tee read ([0-9a-f]{12})', text)
    entry = dict(case=case['id'], tee_id=found and found[1], output_not_longer=len(text.encode()) <= len(raw))
    if found:
        got = subprocess.run(['lm-resizer', 'tee', 'read', found[1]], capture_output=True, check=True).stdout
        entry.update(exact_bytes_equal=got == raw, raw_sha256=hashlib.sha256(raw).hexdigest(),
                     recovered_sha256=hashlib.sha256(got).hexdigest())
    recoveries.append(entry)
(banc/'tee-recovery.json').write_text(json.dumps(recoveries, ensure_ascii=False, indent=2))
for t in totals.values():
    print(f"{t['tool']:24} {t['input_tokens']:>6} -> {t['output_tokens']:>6}  {t['saved_percent']:>6} %  marqueurs {t['probes_ok']}/{t['probes_total']}")
for r in results:
    if r['tool'] == 'lm-resizer':
        print(f"  {r['case']:24} {r['input_tokens']:>6} -> {r['output_tokens']:>6}  manquants={r['missing']}")
for e in recoveries:
    if e['tee_id'] or not e['output_not_longer']:
        print(f"  tee {e['case']:20} {e}")
EOF
if [[ "$PUBLIER" == "--publier" ]]; then
  DEST="$HERE/resultats/$LABEL"
  mkdir -p "$DEST/sorties-lm-resizer"
  cp -- "$QA/banc/"{binaire.txt,compression-results.json,compression-summary.json,recovery-results.json,tee-recovery.json} "$DEST/"
  cp -- "$QA/banc/bruts/"*.lm-resizer.output.txt "$DEST/sorties-lm-resizer/"
  printf 'Publié : %s\n' "$DEST"
fi
printf 'Résultats : %s\n' "$QA/banc"
