// Times the console's rows in Edge, old way and new way, with 6,800 rows already there. One new line per event, auto-scroll on, as the launcher does.
import { spawnSync } from 'node:child_process'
import { readFileSync, writeFileSync, mkdtempSync } from 'node:fs'
import { stripTypeScriptTypes } from 'node:module'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
const root = process.argv[2]
const css = ['theme.css', 'style.css', 'shell.css'].map(f => readFileSync(join(root, 'launcher/src', f), 'utf8')).join('\n')
const rows = stripTypeScriptTypes(readFileSync(join(root, 'launcher/src/logRows.ts'), 'utf8')).replaceAll('export ', '')
const page = `<!doctype html><meta charset=utf8><style>${css}</style><body style="height:800px;width:1200px"><div class="console-surface" style="height:600px"><div class="console-output" id=o></div></div><pre id=r></pre><script>
${rows}
const line = n => ({ t: '11:36:2' + n % 10, s: 'INFO', m: '2026-12-29T01:36:24.429634Z  INFO shiraz::render::start: PC renderer: a line of the usual length, number ' + n + (n % 3 ? '' : ', and what a longer one says goes on for a while, over the edge of the row: ' + 'compiled '.repeat(18)) })
const row = l => { const r = document.createElement('div'); r.className = 'log-row'; for (const [c, x] of [['log-time', l.t], ['log-src', l.s], ['log-msg', l.m]]) { const e = document.createElement('span'); e.className = c; e.textContent = x; r.append(e) } return r }
const o = document.getElementById('o'), many = 6800, extra = 60
const lines = Array.from({ length: many + extra }, (_, n) => line(n))
function run(add) {
  o.replaceChildren(); add(lines.slice(0, many)); o.scrollTop = o.scrollHeight
  const began = performance.now()
  for (const l of lines.slice(many)) { add([l]); o.scrollTop = o.scrollHeight; o.getBoundingClientRect() }
  return (performance.now() - began) / extra
}
const out = {}
const old = ls => { const f = document.createDocumentFragment(); for (const l of ls) f.append(row(l)); o.append(f) }
out.oldMs = run(old)
let r; out.newMs = (r = null, run(ls => { r ??= new LogRows(o, row, 9000); r.add(ls) }))
out.bottom = Math.round(o.scrollHeight - o.scrollTop - o.clientHeight); out.rows = o.querySelectorAll('.log-row').length
document.getElementById('r').textContent = 'RESULT ' + JSON.stringify(out)
</script>`
const at = mkdtempSync(join(tmpdir(), 'console-'))
const file = join(at, 'page.html'); writeFileSync(file, page)
const edge = 'C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe'
const got = spawnSync(edge, ['--headless=new', '--disable-gpu', '--no-first-run', '--user-data-dir=' + join(at, 'p'), '--dump-dom', 'file:///' + file.replaceAll('\\', '/')], { encoding: 'utf8', timeout: 180000, maxBuffer: 1 << 28 })
console.log((got.stdout ?? '').match(/RESULT \{[^<]*\}/)?.[0] ?? 'nothing: ' + got.status + ' ' + (got.stderr ?? '').slice(0, 800))
