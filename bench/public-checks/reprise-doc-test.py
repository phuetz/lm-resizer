import subprocess, sys, os, re
rev = sys.argv[1] if len(sys.argv) > 1 else "WORKTREE"
files = ["SECURITY.md","docs/index.html","docs/CLAUDE_CODEX.md","docs/FAQ.md","docs/FAQ.fr.md","README.md","README.fr.md","packages/wasm/README.md"]
base = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
def get(f):
    return open(os.path.join(base,f), encoding="utf-8").read() if rev == "WORKTREE" else subprocess.run(["git","-C",base,"show",f"{rev}:{f}"],capture_output=True,text=True,check=True).stdout
# Les anciennes révisions contenaient ce fichier, retiré de la distribution.
social = "docs/SOCIAL_POSTS.md"
if rev == "WORKTREE":
    has_social = os.path.isfile(os.path.join(base, social))
else:
    has_social = bool(subprocess.check_output(
        ["git", "-C", base, "ls-tree", "--name-only", rev, "--", social]))
if has_social:
    files.append(social)
# Le texte détaillé des README est dans docs/GUIDE*.md depuis la 0.2.10. Une révision plus ancienne n'a pas ces fichiers.
guides = {"README.md": "docs/GUIDE.md", "README.fr.md": "docs/GUIDE.fr.md"}
if rev == "WORKTREE":
    has_guides = all(os.path.isfile(os.path.join(base, g)) for g in guides.values())
else:
    has_guides = len(subprocess.check_output(
        ["git", "-C", base, "ls-tree", "--name-only", rev, "--", *guides.values()], text=True).split()) == 2
if has_guides:
    files.extend(guides.values())
else:
    guides = {readme: readme for readme in guides}
texts = {f:get(f) for f in files}
errs=[]
# La désinstallation et les intégrations françaises doivent décrire la réalité.
fr_file = guides["README.fr.md"]
fr = texts[fr_file]
for phrase in ["un fichier devenu vide est supprimé", "Codex est global même avec `project`", "Les crochets d'agent (`lm-resizer init-native-hooks`, `lm-resizer install-hooks`) réécrivent"]:
    for f in dict.fromkeys(["README.fr.md", fr_file]):
        if phrase in texts[f]: errs.append(f + ": affirmation périmée : " + phrase)
for f in [fr_file, "docs/FAQ.fr.md"]:
    text = texts[f]
    first = re.search(r"\bCCR\b", text)
    if not first or not re.match(r"CCR (?:\(Compress-Cache-Retrieve\)|signifie Compress-Cache-Retrieve\b)", text[first.start():]):
        errs.append(f + ": CCR non défini dès sa première mention")
if "contenu préexistant" not in fr: errs.append(fr_file + ": restauration du contenu préexistant absente")
# 1. SECURITY.md ne dit plus que l'echec garde la vue reduite, et dit le brut succes+echec
s=texts["SECURITY.md"]
if "A failing run keeps the reduced view" in s: errs.append("SECURITY.md: ancienne phrase 'failing run keeps the reduced view'")
if "lossless:test-output" not in s: errs.append("SECURITY.md: lossless:test-output absent")
if "on success and failure" not in s: errs.append("SECURITY.md: 'on success and failure' absent")
# 2. index.html ne montre plus cargo test comme exemple de compression
i=texts["docs/index.html"]
if "exec --stream -- cargo test" in i: errs.append("docs/index.html: exemple 'exec --stream -- cargo test' encore present")
# 3. CLAUDE_CODEX.md: plus d'exemple exec -- cargo test
c=texts["docs/CLAUDE_CODEX.md"]
if "lm-resizer exec -- cargo test" in c or "exec --stream -- cargo test" in c: errs.append("docs/CLAUDE_CODEX.md: exemple exec -- cargo test encore present")
if "lossless:test-output" not in c: errs.append("docs/CLAUDE_CODEX.md: lossless:test-output absent")
# 4. FAQ: plus de parseurs cargo-test/vitest pour les tests, et mention lossless
for f in ["docs/FAQ.md","docs/FAQ.fr.md"]:
    t=texts[f]
    if "`cargo-test`" in t: errs.append(f+": parseur cargo-test encore cite")
    if "lossless:test-output" not in t: errs.append(f+": lossless:test-output absent")
# 5. SOCIAL_POSTS: plus d'exemple exec -- cargo test
so=texts.get(social, "")
if "exec -- cargo test" in so or "exec --stream -- cargo test" in so: errs.append("docs/SOCIAL_POSTS.md: exemple exec -- cargo test encore present")
# Les lanceurs de tests gardent la sortie brute, succès comme échec.
if "test-runner filters" in texts["packages/wasm/README.md"]:
    errs.append("packages/wasm/README.md: anciens filtres des lanceurs de tests")
for f in guides.values():
    if "`--json --stream`" not in texts[f] or not all(k in texts[f] for k in ("stderr", "stdout")):
        errs.append(f + ": contrat des deux flux absent")
# Ne pas confondre l'explication explicite de non-réécriture avec un exemple
# affirmant que cargo test est réécrit dans une règle ou un tableau JSON.
for f, t in texts.items():
    if ('["cargo test", 1]' in t or 'Bash(cargo test)' in t or
        'Bash(*exec -- cargo test*)' in t or
        re.search(r'cargo test.{0,80}\b(?:is|are|may be|will be) rewritten', t, re.I | re.S) or
        re.search(r'(?:rewrites|rewriting)\s+[`\"]?cargo test', t, re.I)):
        errs.append(f+": cargo test présenté comme exemple de réécriture du hook")
print("REV",rev,"->","ROUGE" if errs else "VERT")
for e in errs: print(" -",e)
sys.exit(1 if errs else 0)
