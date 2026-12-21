// Builds the two-page product sheets (PDF) next to this file.
// Usage: node plaquette.mjs <folder with contenu.mjs> [output folder]
// Needs Playwright with Chrome. FONTS = folder holding Bricolage Grotesque and JetBrains Mono (woff2, OFL).
import { readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import { pathToFileURL } from 'node:url'
const dir = resolve(process.argv[2] ?? '.'), out = resolve(process.argv[3] ?? dir)
const { chromium } = createRequire(import.meta.url)(process.env.PLAYWRIGHT ?? 'playwright')
const { nom, couleurs, langues, css: extra } = await import(pathToFileURL(dir + '/contenu.mjs'))
const fonts = process.env.FONTS ?? dir
const b64 = f => readFileSync(`${fonts}/${f}`).toString('base64')
const face = (n, f, w) => `@font-face{font-family:${n};src:url(data:font/woff2;base64,${b64(f)}) format('woff2');font-weight:${w}}`
const css = `${face('Titre', 'bricolage-grotesque-latin-standard-normal.woff2', '200 800')}${face('Code', 'jetbrains-mono-latin-400-normal.woff2', 400)}${face('Code', 'jetbrains-mono-latin-700-normal.woff2', 700)}
@page{size:A4;margin:0}*{box-sizing:border-box;margin:0;padding:0}
:root{${Object.entries(couleurs).map(([k, v]) => `--${k}:${v}`).join(';')}}
body{font:400 10.4pt/1.48 Titre;color:var(--encre);-webkit-print-color-adjust:exact;font-variation-settings:'opsz' 12}
.page{width:210mm;height:297mm;padding:13mm 14mm 11mm;display:flex;flex-direction:column;break-after:page;overflow:hidden;position:relative}
.haut{display:flex;justify-content:space-between;align-items:baseline;font-size:9pt;color:var(--gris)}
.haut b{font-size:13pt;font-weight:750;color:var(--encre);letter-spacing:-.01em}
h1{font-size:33pt;line-height:1.04;font-weight:760;letter-spacing:-.028em;margin:8mm 0 4.5mm;text-wrap:balance;font-variation-settings:'opsz' 96}
.chapo{font-size:12.2pt;line-height:1.42;max-width:158mm;color:var(--encre2)}
h2{font-size:15.5pt;line-height:1.15;font-weight:720;letter-spacing:-.015em;margin-bottom:2.6mm;font-variation-settings:'opsz' 30}
p+p{margin-top:2.2mm}code,pre{font-family:Code;font-size:.86em;font-variant-ligatures:none}p code,li code{white-space:nowrap}
pre{background:var(--fond);border-radius:1.6mm;padding:3mm 3.4mm;font-size:7.6pt;line-height:1.6;white-space:pre-wrap;overflow-wrap:anywhere;margin:1.8mm 0}
table{border-collapse:collapse;width:100%}td,th{text-align:left;padding:1.75mm 2.5mm 1.75mm 0;border-bottom:.25mm solid var(--trait);vertical-align:top;font-weight:400}th{color:var(--gris);font-size:9pt}td.n,th.n{text-align:right;font-variant-numeric:tabular-nums;white-space:nowrap}td code{white-space:nowrap}
.grille{display:grid;grid-template-columns:1fr 1fr;gap:11mm 10mm;margin-top:10mm}.large{grid-column:1/-1}
.etapes{display:grid;grid-template-columns:repeat(3,1fr);gap:7mm;list-style:none;counter-reset:e}.etapes li{counter-increment:e;border-top:.7mm solid var(--encre);padding-top:2.4mm}.etapes li::before{content:counter(e);font-weight:760;font-size:15pt;line-height:1;display:block;margin-bottom:1.4mm;color:var(--accent)}
ul.pts{list-style:none}ul.pts li+li{margin-top:1.7mm}
.offre{margin-top:auto;background:var(--sombre);color:#fff;border-radius:2.4mm;padding:6.2mm 7mm;display:grid;grid-template-columns:1fr auto;gap:8mm;align-items:center}
.offre h2{font-size:18pt}.offre p{color:var(--clair)}.offre a{color:#fff;font-weight:650;text-decoration:none;white-space:nowrap}.offre .qr{width:25mm;text-align:center;font-size:7.4pt;line-height:1.25;color:var(--clair)}.offre .qr svg{display:block;width:25mm;height:25mm;background:#fff;border-radius:1mm;margin-bottom:1.4mm}
.pied{margin-top:4mm;display:flex;justify-content:space-between;gap:8mm;font-size:8pt;color:var(--gris)}a{color:inherit}
${extra}`
const qr = readFileSync(dir + '/qr.svg', 'utf8').replace(/<\?xml[^>]*>|<!DOCTYPE[^>]*>/g, '')
const page = l => `<!doctype html><html lang="${l.lang}"><meta charset="utf-8"><title>${l.titre}</title><style>${css}</style>
<section class="page"><div class="haut"><b>${nom}</b><span>${l.etiquette}</span></div><h1>${l.h1}</h1><p class="chapo">${l.chapo}</p>${l.heros}</section>
<section class="page"><div class="haut"><b>${nom}</b><span>${l.depot}</span></div><div class="grille">${l.verso}</div><div class="offre"><div><h2>${l.offre.h2}</h2>${l.offre.texte}</div><div class="qr">${qr}${l.offre.qr}</div></div><div class="pied">${l.pied}</div></section></html>`
const browser = await chromium.launch({ channel: 'chrome', chromiumSandbox: true, headless: true })
for (const l of langues) {
  const p = await browser.newPage({ viewport: { width: 794, height: 1123 } })
  await p.setContent(page(l), { waitUntil: 'load' }); await p.evaluate(() => document.fonts.ready)
  const trop = await p.evaluate(() => [...document.querySelectorAll('.page')].flatMap((s, i) => { const r = s.getBoundingClientRect(); return [s.scrollHeight > s.clientHeight + 1 ? `page ${i + 1}: ${s.scrollHeight - s.clientHeight}px too tall` : 0, ...[...s.querySelectorAll('*')].filter(e => { const q = e.getBoundingClientRect(); return q.width && !e.closest('svg,.micro,.graphe') && (q.right > r.right - 40 || q.left < r.left + 40) }).slice(0, 4).map(e => `page ${i + 1}: ${e.tagName}.${e.className} in the margin`)].filter(Boolean) }))
  if (trop.length) { console.error(l.fichier, trop.join(' | ')); process.exitCode = 1 }
  await p.pdf({ path: `${out}/${l.fichier}`, preferCSSPageSize: true, printBackground: true, tagged: true }); await p.close(); console.log(l.fichier)
}
await browser.close()
