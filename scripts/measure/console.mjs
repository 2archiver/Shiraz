// Times the console's rows in Edge, old way and new way, with 6,800 rows already there. One new line per event, auto-scroll on, as the launcher does.
import { readFileSync, mkdtempSync } from 'node:fs'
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
const frame = () => new Promise(r => requestAnimationFrame(r)), after = () => new Promise(r => { const c = new MessageChannel(); c.port1.onmessage = r; c.port2.postMessage(0) })
async function run(add) {
  o.replaceChildren(); add(lines.slice(0, many)); o.scrollTop = o.scrollHeight
  for (let n = 0; n < 10; n++) { o.scrollTop = o.scrollHeight; await frame() }
  const each = []
  for (const l of lines.slice(many)) { await frame(); const began = performance.now(); add([l]); o.scrollTop = o.scrollHeight; await after(); each.push(performance.now() - began) }
  each.sort((a, b) => a - b); return [each[extra >> 1], each[extra - 3]].map(v => +v.toFixed(2))
}
;(async () => {
  const out = {}
  out.oldMs = await run(ls => { const f = document.createDocumentFragment(); for (const l of ls) f.append(row(l)); o.append(f) })
  let r; out.newMs = await run(ls => { r ??= new LogRows(o, row, 9000); r.add(ls) })
  out.bottom = Math.round(o.scrollHeight - o.scrollTop - o.clientHeight); out.rows = o.querySelectorAll('.log-row').length
  const last = o.lastElementChild.lastElementChild.getBoundingClientRect(), box = o.getBoundingClientRect(); out.lastInView = last.height > 0 && last.bottom <= box.bottom + 1
  o.scrollTop = 0; for (let n = 0; n < 5; n++) await frame(); const first = o.querySelector('.log-row').getBoundingClientRect(); out.firstInView = first.height > 0 && first.top >= box.top - 1
  await fetch('/done', { method: 'POST', body: JSON.stringify(out) })
})().catch(e => fetch('/done', { method: 'POST', body: 'failed: ' + e }))
</script>`
const { createServer } = await import('node:http'); const { spawn } = await import('node:child_process')
const server = createServer((q, a) => {
  if (q.method !== 'POST') { a.setHeader('content-type', 'text/html'); a.end(q.url === '/' ? page : ''); return }
  let t = ''; q.on('data', d => t += d); q.on('end', () => { a.end(); console.log('RESULT ' + t); child.kill(); process.exit(0) })
}).listen(0, '127.0.0.1')
await new Promise(r => server.on('listening', r))
const at = mkdtempSync(join(tmpdir(), 'console-'))
const child = spawn('C:/Program Files (x86)/Microsoft/Edge/Application/msedge.exe', ['--headless=new', '--no-first-run', '--window-size=1200,800', '--user-data-dir=' + join(at, 'p'), 'http://127.0.0.1:' + server.address().port + '/'])
setTimeout(() => { console.log('nothing: no answer in 90 s'); child.kill(); process.exit(1) }, 90000)
