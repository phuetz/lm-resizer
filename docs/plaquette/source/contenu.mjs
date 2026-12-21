import { readFileSync } from 'node:fs'
const lire = f => readFileSync(new URL(f, import.meta.url), 'utf8')
const h = s => s.replace(/&/g, '&amp;').replace(/</g, '&lt;')
export const nom = 'LM Resizer'
export const couleurs = { encre: '#13202b', encre2: '#33454f', gris: '#627682', trait: '#d3dde3', fond: '#eef2f4', accent: '#d92d20', sombre: '#13202b', clair: '#c9d6de' }
// Both columns use the same type size, so the areas compare fairly.
const micro = (texte, marque) => h(texte.trimEnd()).replace(marque, m => `<mark>${m}</mark>`)
const longue = micro(lire('../../../fixtures/json-synthetic/json-jobs.txt'), /  \{\n    "id": "JOB-0167"[\s\S]*?\n  \}/)
const courte = micro(lire('sortie-courte.txt'), /JOB-0167 .*/)
export const css = `
.duel{margin-top:auto;display:grid;grid-template-columns:151mm 1fr;gap:5mm}
.micro{font:400 1.74pt/.715mm Code;height:143mm;white-space:pre;color:#4d626f;overflow:hidden}
.long .micro,.court .micro{white-space:pre-wrap;overflow-wrap:anywhere}.long .micro{columns:10;column-gap:.9mm;column-fill:auto}.court .micro{columns:2;column-gap:1.2mm;column-fill:auto;color:var(--encre)}
.micro mark{background:linear-gradient(var(--accent),var(--accent)) center/100% .73mm no-repeat;color:#fff}
.duel h3{font-size:9.4pt;font-weight:600;border-top:.7mm solid var(--gris);padding:1.6mm 0 2.4mm;color:var(--gris)}.duel .court h3{border-color:var(--encre);color:var(--encre)}
.duel .nb{font-size:23pt;font-weight:760;letter-spacing:-.015em;line-height:1;margin-top:3mm;white-space:nowrap;word-spacing:.08em;color:var(--gris);font-variation-settings:'opsz' 96}.duel .court .nb{color:var(--encre)}.nb small{font-size:9.4pt;font-weight:500;letter-spacing:0;display:block;margin-top:1mm}
.loupe{margin-top:6mm;border-left:1.4mm solid var(--accent);padding:.6mm 0 .6mm 4.5mm}.loupe code{font-size:9.1pt;font-weight:700;color:var(--accent);display:block;white-space:nowrap}.loupe p{margin-top:1.2mm;font-size:9.4pt;color:var(--encre2)}`
const heros = t => `<div class="duel"><div class="long"><h3>${t.sans}</h3><div class="micro" aria-hidden="true">${longue}</div><p class="nb">${t.n1}<small>${t.j}</small></p></div><div class="court"><h3>${t.avec}</h3><div class="micro" aria-hidden="true">${courte}</div><p class="nb">${t.n2}<small>${t.j}</small></p></div></div>
<div class="loupe"><code>JOB-0167 status=failed duration_ms=9876 retries=3 message="E_BILLING_7391 invoice rejected"</code><p>${t.loupe}</p></div>`
const install = 'cargo install --locked --git \\\n  https://github.com/phuetz/lm-resizer \\\n  lm-resizer'
export const langues = [{
  lang: 'fr', fichier: 'lm-resizer.fr.pdf', titre: 'LM Resizer : la sortie utile, sans le reste', etiquette: 'Logiciel libre, licence Apache-2.0',
  h1: 'Votre agent lit 240 tâches pour en trouver une seule en échec.',
  chapo: 'Les agents de code lisent de longues sorties de commandes, et chaque ligne consomme des jetons. LM Resizer leur montre une version courte et garde l’original sur votre ordinateur.',
  heros: heros({ sans: 'La sortie d’origine', avec: 'LM Resizer', n1: '12 735', n2: '1 340', j: 'jetons', loupe: 'La tâche en échec, en rouge dans les deux versions. Les deux sorties sont entières et à la même taille.' }),
  depot: 'github.com/phuetz/lm-resizer',
  verso: `<div class="large"><h2>Comment ça marche</h2><ol class="etapes"><li>Votre agent lance une commande, comme d’habitude.</li><li>LM Resizer enregistre la sortie complète sur votre ordinateur et n’en montre qu’une version courte.</li><li>S’il manque un détail, l’agent rouvre l’original, à l’octet près, avec <code>lm-resizer tee read</code>.</li></ol></div>
<div><h2>Ce que nous avons mesuré</h2><table><tr><th>Sortie</th><th class="n">Avant</th><th class="n">Après</th></tr><tr><td>240 tâches en JSON (exemple)</td><td class="n">12 735</td><td class="n">1 340</td></tr><tr><td><code>cargo metadata</code></td><td class="n">9 075</td><td class="n">3 322</td></tr><tr><td>Tags de l’API GitHub</td><td class="n">1 585</td><td class="n">967</td></tr><tr><td><code>cargo test</code> avec un échec</td><td class="n">792</td><td class="n">792</td></tr></table><p style="margin-top:2.4mm;font-size:8.6pt;color:var(--gris)">En jetons <code>o200k_base</code>. Les résultats de tests restent entiers, c’est voulu.</p></div>
<div><h2>À savoir avant de l’adopter</h2><ul class="pts"><li>Les sorties courtes ou irrégulières restent souvent telles quelles.</li><li>Une version courte peut omettre un détail. Pour un contrôle de sécurité, lisez l’original.</li><li>Ces mesures portent sur des sorties de commandes, pas sur des sessions d’agent entières. Votre facture ne baissera pas forcément autant.</li></ul></div>
<div><h2>Installer</h2><p>Il faut Rust 1.91 ou plus récent et un compilateur C/C++. L’outil tourne en local, sans compte ni modèle de langage.</p><pre>${install}</pre></div>
<div><h2>Connecter votre agent</h2><p>Pour Claude Code, depuis le dossier du projet. Remplacez <code>claude</code> par <code>codex</code>, <code>gemini</code>, <code>copilot</code> ou <code>cursor</code>.</p><pre>lm-resizer init --client claude \\\n  --project-dir .</pre></div>`,
  offre: { h2: 'Des agents d’IA branchés sur vos outils', texte: '<p>Agile Up conçoit des agents et des automatisations reliés à vos documents, à votre code et à vos processus métier. Le travail se fait sur devis, après un échange sur votre besoin.</p><p><a href="https://www.agile-up.com/services/ai">agile-up.com/services/ai</a> &nbsp;·&nbsp; <a href="mailto:contact@agile-up.com">contact@agile-up.com</a></p>', qr: 'Le code et la documentation' },
  pied: '<span>LM Resizer est édité par Agile Up, à Vincennes.</span><span>Décembre 2026</span>',
}, {
  lang: 'en', fichier: 'lm-resizer.en.pdf', titre: 'LM Resizer: the output that matters', etiquette: 'Open source, Apache-2.0 license',
  h1: 'Your agent reads 240 jobs to find the one that failed.',
  chapo: 'Coding agents read long command outputs, and every line takes up tokens. LM Resizer shows them a shorter version and keeps the original on your computer.',
  heros: heros({ sans: 'The original output', avec: 'LM Resizer', n1: '12,735', n2: '1,340', j: 'tokens', loupe: 'The failed job, in red in both versions. Both outputs are complete and printed at the same size.' }),
  depot: 'github.com/phuetz/lm-resizer',
  verso: `<div class="large"><h2>How it works</h2><ol class="etapes"><li>Your agent runs a command, as usual.</li><li>LM Resizer saves the full output on your computer and shows only a short version.</li><li>If a detail is missing, the agent reopens the original, byte for byte, with <code>lm-resizer tee read</code>.</li></ol></div>
<div><h2>What we measured</h2><table><tr><th>Output</th><th class="n">Before</th><th class="n">After</th></tr><tr><td>240 jobs as JSON (sample)</td><td class="n">12,735</td><td class="n">1,340</td></tr><tr><td><code>cargo metadata</code></td><td class="n">9,075</td><td class="n">3,322</td></tr><tr><td>Tags from the GitHub API</td><td class="n">1,585</td><td class="n">967</td></tr><tr><td><code>cargo test</code> with a failure</td><td class="n">792</td><td class="n">792</td></tr></table><p style="margin-top:2.4mm;font-size:8.6pt;color:var(--gris)">In <code>o200k_base</code> tokens. Test results are left whole on purpose.</p></div>
<div><h2>Before you adopt it</h2><ul class="pts"><li>Short or irregular outputs often stay as they are.</li><li>A short version can leave out a detail. For a security review, read the original.</li><li>These figures cover command outputs, not whole agent sessions. Your bill may not drop by as much.</li></ul></div>
<div><h2>Install</h2><p>You need Rust 1.91 or newer and a C/C++ compiler. The tool runs locally, with no account and no language model.</p><pre>${install}</pre></div>
<div><h2>Connect your agent</h2><p>For Claude Code, from the project folder. Replace <code>claude</code> with <code>codex</code>, <code>gemini</code>, <code>copilot</code> or <code>cursor</code>.</p><pre>lm-resizer init --client claude \\\n  --project-dir .</pre></div>`,
  offre: { h2: 'AI agents connected to your tools', texte: '<p>Agile Up builds agents and automations connected to your documents, your code and your business processes. Work is quoted after a conversation about what you need.</p><p><a href="https://www.agile-up.com/en/services/ai-integration">agile-up.com/en/services/ai-integration</a> &nbsp;·&nbsp; <a href="mailto:contact@agile-up.com">contact@agile-up.com</a></p>', qr: 'Code and documentation' },
  pied: '<span>LM Resizer is published by Agile Up, in Vincennes, France.</span><span>December 2026</span>',
}]
